//! MP4 output uses the exact same `render::prepare()` graph as live preview.
//! Only the final destination differs: H.264/AAC instead of RGB display frames.
use crate::{encoding::Encoder, media::background_ffmpeg, model::Project, render::{self, RenderTarget}};
use std::{io::{BufRead, BufReader}, path::{Path, PathBuf}, process::Stdio,
          sync::{mpsc::Sender, Arc, atomic::{AtomicBool, Ordering}}, thread, time::Duration};

#[derive(Debug)]
pub enum ExportEvent { Encoding(Encoder), Progress(f32), Done(PathBuf), Cancelled, Error(String) }

#[derive(Clone)]
pub struct ExportRequest {
    pub project: Project,
    pub path: PathBuf,
    pub hardware: bool,
    pub settings: crate::encoding::Settings,
}

pub fn start_export(mut request: ExportRequest, send: Sender<ExportEvent>) -> Arc<AtomicBool> {
    let cancel = Arc::new(AtomicBool::new(false));
    let worker_cancel = cancel.clone();
    thread::spawn(move || {
        render::coalesce_cuts(&mut request.project);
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

/// A compiled-in FFmpeg encoder can still be unusable without a matching
/// device, driver, or supported output size. Probe without reading media.
fn available(request: &ExportRequest, encoder: Encoder, cancel: &AtomicBool) -> bool {
    if encoder == Encoder::Cpu { return true; }
    let p = &request.project;
    let mut cmd = background_ffmpeg();
    let picture = format!("color=size={}x{}:rate={}", p.export_width, p.export_height, p.fps);
    cmd.args(["-nostdin", "-v", "error", "-f", "lavfi", "-i", &picture]);
    request.settings.configure(&mut cmd, p, encoder);
    // The same encoder options on the same FFmpeg give the same answer for
    // the life of the app; a cancelled or timed-out probe is not remembered.
    static KNOWN: std::sync::Mutex<Vec<(String, bool)>> = std::sync::Mutex::new(Vec::new());
    let key = format!("{:?}", cmd);
    if let Some(&(_, known)) = KNOWN.lock().unwrap().iter().find(|(k, _)| *k == key) { return known; }
    let result = probe_encoder(cmd, cancel);
    if let Some(answer) = result { KNOWN.lock().unwrap().push((key, answer)); }
    result.unwrap_or(false)
}

fn probe_encoder(mut cmd: std::process::Command, cancel: &AtomicBool) -> Option<bool> {
    let Ok(mut child) = cmd.args(["-an", "-frames:v", "1", "-f", "null", "-"])
        .stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { return Some(false) };
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status.success()),
            Ok(None) if !cancel.load(Ordering::Acquire) && started.elapsed() < Duration::from_secs(8) =>
                thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

fn export(request: &ExportRequest, tx: &Sender<ExportEvent>, cancel: &AtomicBool) -> Result<bool, String> {
    let project = &request.project;
    let duration = project.duration();
    if duration <= 0.0 {
        return Err("The timeline is empty".into());
    }
    let parent = request.path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let staged = tempfile::Builder::new().prefix(".sl-envy-").suffix(".mp4")
        .tempfile_in(parent).map_err(|e| format!("Cannot create export file: {e}"))?.into_temp_path();
    let job = render::prepare(project, RenderTarget::Export, true)?;
    let mut last_error = "Unknown export failure".to_string();
    // Ask every hardware encoder at once instead of one after another; the
    // preference order below is unchanged.
    let candidates = Encoder::candidates(request.hardware);
    let usable: Vec<bool> = thread::scope(|scope| {
        let probes: Vec<_> = candidates.iter().map(|&encoder| scope.spawn(move || available(request, encoder, cancel))).collect();
        probes.into_iter().map(|probe| probe.join().unwrap_or(false)).collect()
    });
    for (&encoder, usable) in candidates.iter().zip(usable) {
        if !usable { continue; }
        if cancel.load(Ordering::Acquire) { return Ok(false); }
        let mut cmd = background_ffmpeg();
        cmd.args(["-hide_banner", "-loglevel", "error", "-stats_period", "0.3",
                  "-progress", "pipe:2", "-nostdin", "-y"]);
        render::add_inputs(&mut cmd, project);
        cmd.arg(crate::media::graph_file_option()).arg(&job.script)
            .args(["-map", "[vout]", "-map", "[aout]"]);
        request.settings.configure(&mut cmd, project, encoder);
        let _ = tx.send(ExportEvent::Encoding(encoder));
        cmd.arg("-r").arg(project.fps.to_string())
            .args(["-movflags", "+faststart"])
            .arg("-t").arg(format!("{:.5}", project.duration()))
            .arg(&*staged).stdout(Stdio::null()).stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| format!("FFmpeg could not start: {e}"))?;
        let stderr = child.stderr.take().expect("piped FFmpeg stderr");
        let progress = tx.clone();
        let reader = thread::spawn(move || read_diagnostics(BufReader::new(stderr), duration, &progress));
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

fn read_diagnostics(mut reader: impl BufRead, duration: f64, progress: &Sender<ExportEvent>) -> String {
    let mut log = String::new();
    let mut bytes = Vec::new();
    // FFmpeg can write filenames and driver messages in a legacy encoding.
    // Drain the pipe even if a diagnostic is not valid UTF-8.
    while let Ok(1..) = reader.read_until(b'\n', &mut bytes) {
        let decoded = String::from_utf8_lossy(&bytes);
        let line = decoded.trim_end_matches(['\r', '\n']);
        let key = line.split_once('=').map(|(key, _)| key);
        if let Some(raw) = line.strip_prefix("out_time_us=").or_else(|| line.strip_prefix("out_time_ms=")) {
            if let Ok(us) = raw.parse::<u64>() {
                let fraction = (us as f64 / 1_000_000.0 / duration).clamp(0.0, 1.0) as f32;
                let _ = progress.send(ExportEvent::Progress(fraction));
            }
        } else if log.len() < 4000 && !key.is_some_and(is_progress_key) {
            log.push_str(line);
            log.push('\n');
        }
        bytes.clear();
    }
    log
}

fn is_progress_key(key: &str) -> bool {
    matches!(key, "frame" | "fps" | "bitrate" | "total_size" | "out_time" | "dup_frames"
        | "drop_frames" | "speed" | "progress")
        || key.starts_with("stream_") && key.ends_with("_q")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{process::Command, sync::mpsc};

    #[test]
    fn diagnostics_keep_legacy_bytes_and_equals_signs_and_continue_reading_progress() {
        let (tx, rx) = mpsc::channel();
        let stderr = &b"frame=1\r\ncodec rejected preset=slow for caf\xe9.mp4\r\nout_time_us=500000\r\nprogress=end\r\n"[..];
        let log = read_diagnostics(stderr, 2.0, &tx);
        assert_eq!(log, "codec rejected preset=slow for caf\u{fffd}.mp4\n");
        assert!(matches!(rx.try_recv(), Ok(ExportEvent::Progress(0.25))));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    #[ignore = "requires FFmpeg and FFprobe; checks available H.264 encoders"]
    fn hardware_request_uses_available_encoder_or_falls_back_to_cpu() {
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
            let expected = Encoder::candidates(true).iter().copied().find(|&candidate| {
                let mut probe = background_ffmpeg();
                probe.args(["-v", "error", "-f", "lavfi", "-i", &picture]);
                settings.configure(&mut probe, &project, candidate);
                probe.args(["-an", "-f", "null", "-"]).output().unwrap().status.success()
            }).expect("a working encoder");

            let path = directory.path().join(format!("{width}x{height}.mp4"));
            let request = ExportRequest { project, path: path.clone(), hardware: true, settings };
            let (tx, rx) = mpsc::channel();
            let cancel = start_export(request, tx);
            let mut reported = None;
            loop {
                match rx.recv_timeout(Duration::from_secs(30)) {
                    Ok(ExportEvent::Done(saved)) => { assert_eq!(saved, path); break; }
                    Ok(ExportEvent::Progress(_)) => (),
                    Ok(ExportEvent::Encoding(codec)) => reported = Some(codec),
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
            assert_eq!(reported, Some(expected));
            let expected = expected.codec();
            assert!(encoder.contains(expected), "expected {expected} for {width}×{height}, got {encoder}");
            println!("{width}×{height}, 48 fps: {encoder}");
        }
    }
}
