//! MP4 output uses the exact same `render::prepare()` graph as live preview.
//! Only the final destination differs: H.264/AAC instead of RGB display frames.
use crate::{media::background_ffmpeg, model::Project, render::{self, RenderTarget}};
use std::{io::{BufRead, BufReader}, path::{Path, PathBuf}, process::Stdio,
          sync::{mpsc::Sender, Arc, atomic::{AtomicBool, Ordering}}, thread, time::Duration};

#[derive(Debug)]
pub enum ExportEvent { Progress(f32), Done(PathBuf), Cancelled, Error(String) }

#[derive(Clone)]
pub struct ExportRequest {
    pub project: Project,
    pub path: PathBuf,
    pub hardware: bool,
    pub settings: crate::encoding::Settings,
}

pub fn start_export(request: ExportRequest, send: Sender<ExportEvent>) -> Arc<AtomicBool> {
    let cancel = Arc::new(AtomicBool::new(false));
    let worker_cancel = cancel.clone();
    thread::spawn(move || {
        let result = export(&request, &send, &worker_cancel);
        let event = match result {
            Ok(true) => ExportEvent::Done(request.path),
            Ok(false) => ExportEvent::Cancelled,
            Err(error) => ExportEvent::Error(error),
        };
        let _ = send.send(event);
    });
    cancel
}

fn export(request: &ExportRequest, tx: &Sender<ExportEvent>, cancel: &AtomicBool) -> Result<bool, String> {
    let project = &request.project;
    let nvenc = request.hardware;
    let duration = project.duration();
    if duration <= 0.0 {
        return Err("The timeline is empty".into());
    }
    let parent = request.path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let staged = tempfile::Builder::new().prefix(".sl-envy-").suffix(".mp4")
        .tempfile_in(parent).map_err(|e| format!("Cannot create export file: {e}"))?.into_temp_path();
    let job = render::prepare(project, RenderTarget::Export, true)?;
    let mut last_error = "Unknown export failure".to_string();
    for gpu in [nvenc, false].into_iter().take(if nvenc { 2 } else { 1 }) {
        if cancel.load(Ordering::Acquire) { return Ok(false); }
        let mut cmd = background_ffmpeg();
        cmd.args(["-hide_banner", "-loglevel", "error", "-stats_period", "0.3",
                  "-progress", "pipe:2", "-nostdin", "-y"]);
        render::add_inputs(&mut cmd, project);
        cmd.arg(crate::media::graph_file_option()).arg(&job.script)
            .args(["-map", "[vout]", "-map", "[aout]"]);
        request.settings.configure(&mut cmd,project,gpu);
        cmd.arg("-r").arg(project.fps.to_string())
            .args(["-movflags", "+faststart"])
            .arg("-t").arg(format!("{:.5}", project.duration()))
            .arg(&*staged).stdout(Stdio::null()).stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| format!("FFmpeg could not start: {e}"))?;
        let stderr = child.stderr.take().expect("piped FFmpeg stderr");
        let progress = tx.clone();
        let reader = thread::spawn(move || {
            let mut log = String::new();
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if let Some(raw) = line.strip_prefix("out_time_us=").or_else(|| line.strip_prefix("out_time_ms=")) {
                    if let Ok(us) = raw.parse::<u64>() {
                        let fraction = (us as f64 / 1_000_000.0 / duration).clamp(0.0, 1.0) as f32;
                        let _ = progress.send(ExportEvent::Progress(fraction));
                    }
                } else if !line.contains('=') && log.len() < 4000 {
                    log.push_str(&line);
                    log.push('\n');
                }
            }
            log
        });
        let status = loop {
            if cancel.load(Ordering::Acquire) {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                return Ok(false);
            }
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? { break status; }
            thread::sleep(Duration::from_millis(50));
        };
        let log = reader.join().unwrap_or_default();
        if cancel.load(Ordering::Acquire) { return Ok(false); }
        if status.success() {
            staged.persist(&request.path).map_err(|e| format!("Cannot save completed export: {e}"))?;
            return Ok(true);
        }
        last_error = format!("FFmpeg export failed ({status}): {}", log.trim());
    }
    Err(last_error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{process::Command, sync::mpsc};

    #[test]
    #[ignore = "requires FFmpeg and FFprobe; checks NVIDIA when available"]
    fn hardware_request_uses_nvenc_or_falls_back_to_cpu() {
        let directory = tempfile::tempdir().unwrap();
        let audio = directory.path().join("song.wav");
        let generated = background_ffmpeg()
            .args(["-v", "error", "-f", "lavfi", "-i", "sine=frequency=440:duration=0.5"])
            .arg(&audio).output().unwrap();
        assert!(generated.status.success(), "{}", String::from_utf8_lossy(&generated.stderr));

        for (width, height) in [(1280, 720), (128, 128)] {
            let project = Project {
                song: Some(audio.clone()), song_duration: Some(0.5), fps: 48.0,
                export_width: width, export_height: height, ..Project::default()
            };
            let settings = crate::encoding::Settings::default();
            let picture = format!("color=size={width}x{height}:rate=48:duration=0.25");
            let mut hardware_probe = background_ffmpeg();
            hardware_probe.args(["-v", "error", "-f", "lavfi", "-i", &picture]);
            settings.configure(&mut hardware_probe, &project, true);
            let nvenc_works = hardware_probe.args(["-an", "-f", "null", "-"]).output().unwrap().status.success();

            let path = directory.path().join(format!("{width}x{height}.mp4"));
            let request = ExportRequest { project, path: path.clone(), hardware: true, settings };
            let (tx, rx) = mpsc::channel();
            let cancel = start_export(request, tx);
            loop {
                match rx.recv_timeout(Duration::from_secs(30)) {
                    Ok(ExportEvent::Done(saved)) => { assert_eq!(saved, path); break; }
                    Ok(ExportEvent::Progress(_)) => (),
                    Ok(event) => panic!("Unexpected export outcome: {event:?}"),
                    Err(failure) => {
                        cancel.store(true, Ordering::Release);
                        panic!("Export did not signal completion: {failure}");
                    }
                }
            }

            let output = Command::new("ffprobe").args(["-v", "error", "-show_streams", "-of", "json"])
                .arg(&path).output().unwrap();
            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
            let probe: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            let streams = probe["streams"].as_array().unwrap();
            let video = streams.iter().find(|stream| stream["codec_type"] == "video").unwrap();
            assert_eq!(video["codec_name"], "h264");
            assert_eq!(video["width"], width);
            assert_eq!(video["height"], height);
            assert_eq!(video["r_frame_rate"], "48/1");
            assert!(streams.iter().any(|stream| stream["codec_name"] == "aac"));
            let encoder = video["tags"]["encoder"].as_str().unwrap_or_default();
            let expected = if nvenc_works { "h264_nvenc" } else { "libx264" };
            assert!(encoder.contains(expected), "expected {expected} for {width}×{height}, got {encoder}");
            println!("{width}×{height}, 48 fps: {encoder}");
        }
    }
}
