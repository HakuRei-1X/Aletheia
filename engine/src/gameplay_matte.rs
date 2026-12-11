//! Local foreground segmentation for gameplay clips.
use crate::{media, model::{Clip, GameplayMatte}};
use serde::Deserialize;
use std::{fs, io::{BufRead, BufReader, Read, Seek, SeekFrom}, path::{Path, PathBuf},
    process::{Child, Stdio}, sync::{Arc, atomic::{AtomicBool, AtomicUsize, Ordering}},
    thread, time::{Duration, SystemTime}};

// Reap even on partial startup, cancellation or encoder failure.
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); }
}

pub struct MaskFile {
    temp: tempfile::TempPath,
    matte: GameplayMatte,
}

impl MaskFile {
    pub fn install(self, clip: &mut Clip) -> Result<(), String> {
        self.temp.keep().map_err(|error| error.to_string())?;
        let key = clip.chroma_key.get_or_insert_with(Default::default);
        key.ai = Some(self.matte);
        key.use_color = false;
        Ok(())
    }
}

/// The bundled vision model receives frames and a fixed segmentation mode.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Subject { Character, FirstPerson }

#[derive(Clone, Copy)]
pub struct Sampling { pub rate: f64, pub frames: usize }

impl Sampling {
    pub fn for_clip(clip: &Clip, full_rate: bool) -> Result<Self, String> {
        let duration = clip.source_duration();
        if !clip.source_start.is_finite() || !clip.source_end.is_finite() || !clip.fps.is_finite()
            || clip.source_end <= clip.source_start || !duration.is_finite() {
            return Err("The clip has an invalid source range or frame rate.".into());
        }
        let rate = clip.fps.clamp(1.0, if full_rate { 60.0 } else { 12.0 });
        let frames = (duration * rate - 1e-7).ceil().max(1.0) as usize;
        Ok(Self { rate, frames })
    }
}

const RUNTIME_MISSING: &str = "Foreground AI is unavailable. Keep the foreground-ai folder from Sl-Envy beside the editor, or run Sl-Envy Offline once so it unpacks.";

fn is_runtime(folder: &Path) -> bool {
    ["gameplay-matte.exe", "clipseg.onnx", "onnxruntime.dll"].iter().all(|name| folder.join(name).is_file())
}

pub fn runtime_dir() -> Result<PathBuf, String> {
    let beside = std::env::current_exe().ok().map(|exe| exe.with_file_name("foreground-ai"));
    if let Some(folder) = beside.filter(|path| is_runtime(path)) { return Ok(folder); }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        let newest = fs::read_dir(local.join("SL Envy").join("Offline")).into_iter().flatten().flatten()
            .filter_map(|entry| {
                let engine = entry.path().join("foreground-ai");
                is_runtime(&engine).then(|| (entry.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH), engine))
            }).max_by_key(|(modified, _)| *modified);
        if let Some((_, folder)) = newest { return Ok(folder); }
    }
    Err(RUNTIME_MISSING.into())
}

pub fn analyze(clip: &Clip, sampling: Sampling, engine: &Path, subject: Subject,
               cancel: &AtomicBool, progress: Arc<AtomicUsize>) -> Result<MaskFile, String> {
    if cancel.load(Ordering::Acquire) { return Err("AI analysis canceled.".into()); }
    let Sampling { rate, frames } = sampling;
    let io_error = |e: std::io::Error| e.to_string();
    let helper = engine.join("gameplay-matte.exe");
    let model = engine.join("clipseg.onnx");
    if !is_runtime(engine) {
        return Err(RUNTIME_MISSING.into());
    }
    let folder = clip.path.with_file_name("Sl-Envy Masks");
    fs::create_dir_all(&folder).map_err(|e| format!("Cannot save the AI mask beside the source clip: {e}"))?;
    let output = tempfile::Builder::new().prefix("gameplay-").suffix(".mkv").tempfile_in(folder)
        .map_err(io_error)?.into_temp_path();
    let mut errors = tempfile::tempfile().map_err(io_error)?;
    let error_pipe = || errors.try_clone().map(Stdio::from).map_err(io_error);
    let mut decode = Process(media::background_ffmpeg().args(["-nostdin","-loglevel","error","-ss"])
        .arg(format!("{:.9}",clip.source_start)).arg("-i").arg(&clip.path)
        .args(["-map","0:v:0","-an","-sn","-vf"])
        .arg(format!("trim=duration={:.9},setpts=PTS-STARTPTS,tpad=stop_mode=clone:stop_duration=1,fps={rate:.8}:start_time=0,scale=352:352:flags=bilinear",clip.source_duration()))
        .arg("-frames:v").arg(frames.to_string()).args(["-pix_fmt","rgb24","-f","rawvideo","pipe:1"])
        .stderr(error_pipe()?).stdout(Stdio::piped()).spawn().map_err(io_error)?);
    let mut inference = Process(media::background_command(helper).arg(model).args(matches!(subject, Subject::Character).then_some("character"))
        .stdin(Stdio::from(decode.0.stdout.take().unwrap())).stdout(Stdio::piped()).stderr(error_pipe()?)
        .spawn().map_err(io_error)?);
    let factor = 512.0 / f64::from(clip.width.max(clip.height).max(1));
    let raster = |v: u32| ((f64::from(v)*factor/2.0).round() as u32).max(1)*2;
    let mut encode = Process(media::background_ffmpeg().args(["-nostdin","-loglevel","error","-y","-f","rawvideo",
            "-pixel_format","gray","-video_size","352x352","-framerate"]).arg(format!("{rate:.8}"))
        .args(["-i","pipe:0","-vf"]).arg(format!("scale={}:{}:flags=bilinear,setsar=1",raster(clip.width),raster(clip.height)))
        .args(["-pix_fmt","gray","-c:v","ffv1","-g","1","-progress","pipe:1","-nostats"])
        .arg(&*output).stdin(Stdio::from(inference.0.stdout.take().unwrap())).stderr(error_pipe()?)
        .stdout(Stdio::piped()).spawn().map_err(io_error)?);
    let pipe = encode.0.stdout.take().unwrap();
    let counter = progress.clone();
    let reporter = thread::spawn(move || {
        for line in BufReader::new(pipe).lines().map_while(Result::ok) {
            if let Some(n) = line.strip_prefix("frame=").and_then(|s| s.trim().parse().ok()) {
                counter.store(n, Ordering::Release);
            }
        }
    });
    loop {
        if cancel.load(Ordering::Acquire) { return Err("AI analysis canceled.".into()); }
        let states = [decode.0.try_wait(), inference.0.try_wait(), encode.0.try_wait()];
        let mut finished = 0;
        for state in states {
            if let Some(status) = state.map_err(io_error)? {
                if !status.success() {
                    let mut message = String::new();
                    let _ = errors.seek(SeekFrom::Start(0));
                    let _ = (&mut errors).take(4096).read_to_string(&mut message);
                    return Err(format!("AI analysis failed. {}",message.trim()));
                }
                finished += 1;
            }
        }
        if finished == 3 { break; }
        thread::sleep(Duration::from_millis(60));
    }
    let _ = reporter.join();
    if progress.load(Ordering::Acquire) != frames { return Err("The source ended before the full mask was generated.".into()); }
    let matte = GameplayMatte { file_name: output.file_name().unwrap().to_string_lossy().into_owned(),
        source_start: clip.source_start, source_end: clip.source_end, fps: rate };
    Ok(MaskFile { temp: output, matte })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sampling_uses_source_time_and_classic_frame_rate_limits() {
        let mut clip: Clip = serde_json::from_value(serde_json::json!({
            "path":"recording.mp4", "name":"Recording", "source_start":4.25, "source_end":4.75,
            "fps":120.0, "width":1920, "height":1080, "has_audio":false, "speed":2.0
        })).unwrap();
        let draft = Sampling::for_clip(&clip, false).unwrap();
        let full = Sampling::for_clip(&clip, true).unwrap();
        assert_eq!((draft.rate, draft.frames), (12.0, 6));
        assert_eq!((full.rate, full.frames), (60.0, 30));
        clip.source_end = clip.source_start;
        assert!(Sampling::for_clip(&clip, false).is_err());
    }
}

