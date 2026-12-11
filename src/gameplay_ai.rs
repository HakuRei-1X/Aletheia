use crate::NativeEditor;
use eframe::egui;
use sl_envy_engine::gameplay_matte::{self, MaskFile, Sampling, Subject};
use std::{path::PathBuf, sync::{Arc, atomic::{AtomicBool, AtomicUsize, Ordering}, mpsc},
    thread, time::Duration};

pub(super) struct Job {
    clip_index: usize,
    uid: u64,
    path: PathBuf,
    range: [f64; 2],
    generation: u64,
    cancel: Arc<AtomicBool>,
    progress: Arc<AtomicUsize>,
    frames: usize,
    result: mpsc::Receiver<Result<MaskFile, String>>,
}

impl Drop for Job {
    fn drop(&mut self) { self.cancel.store(true, Ordering::Release); }
}

impl NativeEditor {
    pub(super) fn gameplay_controls(&mut self, ui: &mut egui::Ui, index: usize) -> bool {
        ui.label("AI foreground mask");
        ui.small("Detect a character anywhere in the picture or isolate first-person weapons and hands. Runs on this PC.");
        if let Some(job) = &self.gameplay_job {
            let fraction = job.progress.load(Ordering::Acquire) as f32 / job.frames as f32;
            ui.add(egui::ProgressBar::new(fraction).show_percentage());
            if ui.button("Cancel analysis").clicked() { job.cancel.store(true, Ordering::Release); }
        } else {
            ui.checkbox(&mut self.ai_full_rate,"Analyze every frame (up to 60 fps)");
            let character=ui.button("Detect moving character").clicked();
            let weapon=ui.button("Detect weapon and hands").clicked();
            if weapon || character {
                let clip = self.project.clips[index].clone();
                let sampling = match Sampling::for_clip(&clip, self.ai_full_rate) {
                    Ok(sampling) => sampling,
                    Err(error) => { self.status = error; return false; }
                };
                let (tx,result) = mpsc::sync_channel(1);
                let job = Job { clip_index:index, uid:clip.uid, path:clip.path.clone(), range:[clip.source_start,clip.source_end],
                    generation:self.import_generation, cancel:Default::default(),progress:Default::default(),frames:sampling.frames,result };
                let cancel = job.cancel.clone();
                let progress = job.progress.clone();
                let ctx = ui.ctx().clone();
                thread::spawn(move || {
                    let subject = if character { Subject::Character } else { Subject::FirstPerson };
                    let result = gameplay_matte::runtime_dir().and_then(|dir| gameplay_matte::analyze(&clip,sampling,&dir,subject,&cancel,progress));
                    let _ = tx.send(result);
                    ctx.request_repaint();
                });
                self.gameplay_job = Some(job);
                self.status = "Analyzing gameplay on this PC…".into();
            }
            if let Some(key) = &mut self.project.clips[index].chroma_key {
                if let Some(ai) = &key.ai {
                    ui.small(format!("Saved mask · {:.1} fps · source {:.2}–{:.2} s",ai.fps,ai.source_start,ai.source_end));
                    if ui.button("Remove AI mask").clicked() {
                        key.ai = None;
                        return true;
                    }
                }
            }
        }
        false
    }

    pub(super) fn poll_gameplay(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.gameplay_job else { return };
        let valid = job.generation == self.import_generation && self.project.clips.get(job.clip_index).is_some_and(|clip|
            clip.uid == job.uid && clip.path == job.path && [clip.source_start,clip.source_end] == job.range);
        if !valid { job.cancel.store(true, Ordering::Release); }
        let result = match job.result.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => { ctx.request_repaint_after(Duration::from_millis(200)); return; }
            Err(mpsc::TryRecvError::Disconnected) => Err("AI analysis stopped unexpectedly.".into())
        };
        let job = self.gameplay_job.take().unwrap();
        if !valid || job.cancel.load(Ordering::Acquire) { self.status = "AI analysis canceled.".into(); return; }
        match result.and_then(|file| file.install(&mut self.project.clips[job.clip_index])) {
            Ok(()) => {
                self.key_view = None;
                self.modified(ctx);
                self.status = "Gameplay cutout applied. Use Matte to inspect the edges.".into();
            }
            Err(error) => self.status = error,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{media, model::Project, render::{self, RenderTarget}};
    use std::path::Path;

    #[test]
    #[ignore = "requires bundled AI engine, FFmpeg and gameplay sample"]
    fn recorded_gameplay_generates_a_reopenable_composite() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("recording.mkv");
        let mut clip = media::probe(Path::new(&std::env::var("SL_GAMEPLAY_SAMPLE").unwrap())).unwrap();
        let offset = std::env::var("SL_GAMEPLAY_TIME").unwrap();
        let copy = media::background_ffmpeg().args(["-v","error","-ss",&offset,"-i"]).arg(&clip.path)
            .args(["-t","1","-map","0:v:0","-an","-vf","fps=24,scale=640:360","-c:v","ffv1"]).arg(&source).status().unwrap();
        assert!(copy.success());
        clip = media::probe(&source).unwrap();
        clip.source_start = 0.25; clip.source_end = 0.75;
        let engine = PathBuf::from(std::env::var_os("SL_GAMEPLAY_ENGINE").unwrap());
        let sampling = Sampling::for_clip(&clip, false).unwrap();
        let file = gameplay_matte::analyze(&clip,sampling,&engine,Subject::FirstPerson,&AtomicBool::new(false),Default::default()).unwrap();
        file.install(&mut clip).unwrap();
        let mut project = Project {fps:24.,export_width:320,export_height:180,..Default::default()};
        project.clips.push(clip);
        let disk = serde_json::to_vec(&project).unwrap();
        let mut project: Project = serde_json::from_slice(&disk).unwrap();
        // Extend both source edges. Only the analyzed interval should survive.
        project.clips[0].source_start=0.;
        project.clips[0].source_end=1.;
        let raw = |project: &Project, target| {
            let job=render::prepare(project,target,false).unwrap();
            let mut cmd=media::background_ffmpeg();
            cmd.args(["-v","error"]); render::add_inputs(&mut cmd,project);
            let r=cmd.arg(media::graph_file_option()).arg(job.script.as_path())
                .args(["-map","[vout]","-an","-f","rawvideo","-pix_fmt","rgb24","pipe:1"]).output().unwrap();
            assert!(r.status.success(),"{}",String::from_utf8_lossy(&r.stderr));
            r.stdout
        };
        for target in [RenderTarget::Preview{width:320,height:180},RenderTarget::Export] {
            let data=raw(&project,target);
            let size=320*180*3;
            assert_eq!(data.len(),24*size);
            for (i,pixels) in data.chunks_exact(size).enumerate() {
                let count=pixels.chunks_exact(3).filter(|c|c.iter().any(|&v| v>20)).count();
                if (6..18).contains(&i) {assert!(count>300 && count<320*180/2, "frame {i}: {count}");}
                else {assert!(count<10,"frame {i}: {count}");}
            }
        }
        let clip=&mut project.clips[0];
        clip.source_start=0.5;
        clip.source_end=0.75;
        clip.speed=0.5;
        assert_eq!(raw(&project,RenderTarget::Export).len(),12*320*180*3);
    }
}
