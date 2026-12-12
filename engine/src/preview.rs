//! Still preview frames as JPEG, for front ends that draw pictures in a web
//! view rather than uploading textures. The frame goes through the same
//! preview graph as the egui viewer, so captions and effects match export.
use crate::{media, model::{Clip, Project}, render};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::Stdio,
    sync::Mutex,
    time::SystemTime,
};

/// JPEG quality on FFmpeg's 2 (best) to 31 scale.
const QUALITY: &str = "2";

/// The decoded source can stand in for a draft only where the render graph
/// would show that source without compositing or picture effects.
pub fn native_draft_source(project: &Project, at: f64) -> Option<(&Clip, f64)> {
    let duration = project.duration();
    if !at.is_finite() || at < 0.0 || at >= duration { return None; }
    let visible = |start: f64, end: f64| start - 0.02 <= at && at < end + 0.02;
    let output = (project.export_width, project.export_height);
    if !project.show_video || project.motion_blur || !project.slows.is_empty()
        || (project.show_images && project.images.iter().any(|image| visible(image.start, image.end)))
        || (project.show_lyrics && project.lyrics.iter().any(|line| visible(line.start, line.end)))
        || (project.show_adjustments && project.adjustments.iter().any(|layer| {
            layer.filter_range().is_some_and(|(start, end)| {
                // The graph rounds bounds to milliseconds and can display the next FPS tick.
                start - 0.0005 <= at + 1.0 / project.fps.max(1.0) && at <= end + 0.0005
                    && !layer.filters(output.0, output.1).is_empty()
            })
        }))
        || project.cinema_layers().any(|bars| bars.range(duration).is_some_and(|(a, b)| visible(a, b)))
        || !project.video_effects.filters(output.0, output.1).is_empty()
    { return None; }
    let (index, source_time) = project.clip_at(at)?;
    let clip = &project.clips[index];
    (clip.chroma_key.is_none() && clip.fade_in <= 0.01 && clip.fade_out <= 0.01
        && clip.width > 0 && clip.height > 0 && source_time.is_finite()).then_some((clip, source_time))
}

/// Renders the picture at `at` seconds as a JPEG of about `width`×`height`.
/// A spot with no video (a gap between clips, past the last cut) is black,
/// like the export, instead of an error.
pub fn still_jpeg(project: &Project, width: u32, height: u32, at: f64) -> Result<Vec<u8>, String> {
    still_jpeg_until(project,width,height,at,||false)
}

pub fn still_jpeg_until(project:&Project,width:u32,height:u32,at:f64,cancel:impl Fn()->bool)->Result<Vec<u8>,String>{
    match render_still(project, width, height, at, cancel) {
        Err(error) if error.contains("no picture") => black_jpeg(width, height),
        other => other,
    }
}

fn black_jpeg(width: u32, height: u32) -> Result<Vec<u8>, String> {
    let (width, height) = (even(width).max(2), even(height).max(2));
    let output = media::background_ffmpeg()
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-f", "lavfi", "-i"])
        .arg(format!("color=c=black:s={width}x{height}:d=0.1"))
        .args(["-frames:v", "1", "-pix_fmt", "yuvj420p", "-c:v", "mjpeg", "-q:v", QUALITY, "-f", "image2pipe", "-"])
        .stdout(Stdio::piped()).stderr(Stdio::piped())
        .output().map_err(|e| format!("Could not start FFmpeg: {e}"))?;
    if output.stdout.starts_with(&[0xFF, 0xD8]) { Ok(output.stdout) } else { Err("FFmpeg returned no picture.".into()) }
}

fn render_still(project: &Project, width: u32, height: u32, at: f64, cancel:impl Fn()->bool) -> Result<Vec<u8>, String> {
    if project.duration() <= 0.0 {
        return Err("The project has no timeline yet.".into());
    }
    let (width, height) = (even(width), even(height));
    let at = at.clamp(0.0, (project.duration() - 0.001).max(0.0));
    // Seek the input near the frame instead of decoding from the start, when the
    // source starts at zero and the cut allows it (the same rule as the egui viewer).
    let input_seek = render::paused_preview_input_seek(project, at).filter(|_| {
        let clip = &project.clips[0];
        source_duration(&clip.path).is_some_and(|duration| (duration - clip.source_end).abs() < 0.001)
    });
    let job = render::prepare_preview(project, width, height, at, input_seek)?;
    let mut cmd = media::background_ffmpeg();
    cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-filter_complex_threads", "4"]);
    render::add_preview_inputs(&mut cmd, project, input_seek);
    cmd.arg(media::graph_file_option()).arg(&job.script)
        .args(["-map", "[vout]", "-an", "-ss"]).arg(format!("{at:.6}"))
        .args(["-frames:v", "1"]);
    if media::graph_file_option() == "-/filter_complex" {
        cmd.args(["-fps_mode", "passthrough"]);
    } else {
        cmd.args(["-vsync", "0"]);
    }
    cmd.args(["-pix_fmt", "yuvj420p", "-c:v", "mjpeg", "-q:v", QUALITY, "-f", "image2pipe", "-"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if cancel() { return Err("Preview superseded".into()); }
    let mut child = cmd.spawn().map_err(|e| format!("Could not start FFmpeg: {e}"))?;
    let mut jpeg = Vec::new();
    let mut log = String::new();
    // Drain both pipes concurrently, even when the decoder logs many errors.
    // Retire obsolete renders before they can block a newer playhead position.
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let status = std::thread::scope(|scope| -> Result<_,String> {
        scope.spawn(|| { let _=stdout.read_to_end(&mut jpeg); });
        scope.spawn(|| { let _=stderr.read_to_string(&mut log); });
        loop {
            if cancel() {
                let _=child.kill();
                let _=child.wait();
                return Err("Preview superseded".into());
            }
            match child.try_wait() {
                Ok(Some(status))=>return Ok(status),
                Ok(None)=>std::thread::sleep(std::time::Duration::from_millis(4)),
                Err(e)=>{let _=child.kill();let _=child.wait();return Err(e.to_string());}
            }
        }
    })?;
    if !status.success() || !jpeg.starts_with(&[0xFF, 0xD8]) {
        let log = log.trim();
        return Err(if log.is_empty() { "FFmpeg returned no picture.".into() } else { log.to_owned() });
    }
    Ok(jpeg)
}

type SourceKey = (PathBuf, SystemTime, u64);

/// The duration of a source whose video starts at time zero, probed once per file version.
fn source_duration(path: &Path) -> Option<f64> {
    static CACHE: Mutex<Option<HashMap<SourceKey, Option<f64>>>> = Mutex::new(None);
    let metadata = std::fs::metadata(path).ok()?;
    let key = (path.to_owned(), metadata.modified().ok()?, metadata.len());
    if let Some(known) = CACHE.lock().unwrap().get_or_insert_with(HashMap::new).get(&key) {
        return *known;
    }
    let output = media::background_ffmpeg()
        .args(["-hide_banner", "-nostdin", "-loglevel", "info", "-copyts", "-threads", "2", "-i"])
        .arg(path)
        .args(["-map", "0:v:0", "-an", "-vf", "showinfo@preview_origin=checksum=0", "-frames:v", "1", "-f", "null", "-"])
        .stdout(Stdio::null())
        .output()
        .ok()?;
    let duration = output.status.success()
        .then(|| media::zero_origin_video_duration(&String::from_utf8_lossy(&output.stderr)))
        .flatten();
    CACHE.lock().unwrap().get_or_insert_with(HashMap::new).insert(key, duration);
    duration
}

/// A running picture stream for playback: JPEGs at `rate` per second from `at`,
/// through the live preview graph. FFmpeg stops when this is dropped.
pub struct Stream {
    child: std::process::Child,
    reader: BufReader<std::process::ChildStdout>,
    _job: render::RenderJob,
}

impl Stream {
    pub fn start(project: &Project, width: u32, height: u32, at: f64, rate: f64) -> Result<Self, String> {
        if project.duration() <= 0.0 {
            return Err("The project has no timeline yet.".into());
        }
        let (width, height) = (even(width), even(height));
        let job = render::prepare_live_preview(project, width, height, at, rate)?;
        let mut cmd = media::background_ffmpeg();
        cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-filter_complex_threads", "4"]);
        render::add_preview_inputs(&mut cmd, project, None);
        cmd.arg(media::graph_file_option()).arg(&job.script)
            .args(["-map", "[vout]", "-an", "-ss"]).arg(format!("{at:.6}"));
        if media::graph_file_option() == "-/filter_complex" {
            cmd.args(["-fps_mode", "passthrough"]);
        } else {
            cmd.args(["-vsync", "0"]);
        }
        cmd.args(["-pix_fmt", "yuvj420p", "-c:v", "mjpeg", "-q:v", "2", "-f", "image2pipe", "-"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = cmd.spawn().map_err(|e| format!("Could not start FFmpeg: {e}"))?;
        let reader = BufReader::with_capacity(1 << 20, child.stdout.take().unwrap());
        Ok(Self { child, reader, _job: job })
    }

    /// The next picture, or None at the end of the stream.
    pub fn next_jpeg(&mut self) -> Result<Option<Vec<u8>>, String> {
        next_jpeg(&mut self.reader)
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Reads one JPEG from an MJPEG pipe, from its start marker to its end marker.
/// Inside the compressed data 0xFF is always followed by 0x00 or a restart
/// marker, so the first end marker ends the picture.
fn next_jpeg(reader: &mut impl BufRead) -> Result<Option<Vec<u8>>, String> {
    // Scan buffered slices and copy once per block. In particular, never
    // dispatch a Read call and push a Vec element for every compressed byte.
    let mut jpeg = Vec::with_capacity(64 * 1024);
    loop {
        let block = reader.fill_buf().map_err(|e|e.to_string())?;
        if block.is_empty() { return Ok(None); }
        let split = jpeg.last()==Some(&0xff) && block[0]==0xd9;
        let end = if split {Some(1)} else {block.windows(2).position(|v| v==[0xff,0xd9]).map(|i|i+2)};
        let n=end.unwrap_or(block.len());
        jpeg.extend_from_slice(&block[..n]);
        reader.consume(n);
        if end.is_some() {
            if let Some(start)=jpeg.windows(2).position(|v|v==[0xff,0xd8]) {
                jpeg.drain(..start);
                return Ok(Some(jpeg));
            }
            jpeg.clear();
        } else if jpeg.len()>64*1024*1024 {
            return Err("Invalid preview image size.".into());
        }
    }
}

fn even(v: u32) -> u32 {
    (v.clamp(64, 3840) / 2) * 2
}

#[test]
fn jpeg_boundaries_survive_all_buffer_splits() {
    let bytes=[0,0xff,0xd8,1,0xff,0,0xd9,0xff,0xd9,0xff,0xd8,2,0xff,0xd9,0xff,0xd8];
    for capacity in 1..=bytes.len() {
        let mut input=BufReader::with_capacity(capacity,&bytes[..]);
        assert_eq!(next_jpeg(&mut input).unwrap().unwrap(),bytes[1..9]);
        assert_eq!(next_jpeg(&mut input).unwrap().unwrap(),bytes[9..14]);
        assert_eq!(next_jpeg(&mut input).unwrap(),None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_draft_routes_only_uncomposited_source_times() {
        let mut project: Project = serde_json::from_value(serde_json::json!({
            "fps":24, "export_width":320, "export_height":180,
            "clips":[{"path":"video.mp4", "name":"Video", "source_start":1.0, "source_end":7.0,
                "timeline_start":0.5, "speed":2.0, "fps":24.0, "width":640, "height":360, "has_audio":false}],
            "lyrics":[{"text":"Caption", "start":2.0, "end":3.0}],
            "images":[{"path":"overlay.png", "start":3.0, "end":3.4}]
        })).unwrap();
        assert!(native_draft_source(&project, 0.25).is_none());
        assert_eq!(native_draft_source(&project, 1.0).unwrap().1, 2.0);
        assert!(native_draft_source(&project, 2.5).is_none());
        assert!(native_draft_source(&project, 3.25).is_none());
        project.show_lyrics = false;
        project.show_images = false;
        assert!(native_draft_source(&project, 2.5).is_some());
        project.video_effects.gamma = 125.0;
        assert!(native_draft_source(&project, 1.0).is_none());
        project.video_effects.gamma = 100.0;
        project.clips[0].chroma_key = Some(Default::default());
        assert!(native_draft_source(&project, 1.0).is_none());
    }

    #[test]
    #[ignore = "requires FFmpeg with libass"]
    fn renders_a_captioned_still_as_jpeg() {
        let folder = tempfile::tempdir().unwrap();
        let clip = folder.path().join("clip.mp4");
        let status = media::background_ffmpeg()
            .args(["-v", "error", "-f", "lavfi", "-i", "testsrc2=s=320x180:r=30:d=2", "-pix_fmt", "yuv420p"])
            .arg(&clip)
            .status()
            .unwrap();
        assert!(status.success());
        let mut project = Project::default();
        project.clips.push(media::probe(&clip).unwrap());
        project.export_width = 320;
        project.export_height = 180;
        project.lyrics.push(serde_json::from_value(serde_json::json!({"start":0.0,"end":2.0,"text":"HELLO"})).unwrap());
        let jpeg = still_jpeg(&project, 320, 180, 1.0).unwrap();
        assert!(jpeg.starts_with(&[0xFF, 0xD8]) && jpeg.ends_with(&[0xFF, 0xD9]), "{} bytes", jpeg.len());
        assert!(still_jpeg(&Project::default(), 320, 180, 0.0).is_err());

        let mut stream = Stream::start(&project, 320, 180, 1.0, 10.0).unwrap();
        let mut count = 0;
        while let Some(jpeg) = stream.next_jpeg().unwrap() {
            assert!(jpeg.starts_with(&[0xFF, 0xD8]) && jpeg.ends_with(&[0xFF, 0xD9]));
            count += 1;
        }
        assert!((9..=11).contains(&count), "one second at 10 fps gave {count} pictures");
    }

    #[test]
    #[ignore = "requires FFmpeg"]
    fn previews_an_audio_only_timeline() {
        let folder = tempfile::tempdir().unwrap();
        let music = folder.path().join("music.wav");
        let status = media::background_ffmpeg()
            .args(["-v", "error", "-f", "lavfi", "-i", "sine=d=0.5"])
            .arg(&music).status().unwrap();
        assert!(status.success());
        let project = Project {
            song: Some(music), song_duration: Some(0.5), export_width: 96, export_height: 64,
            ..Project::default()
        };

        let still = still_jpeg(&project, 96, 64, 0.1).unwrap();
        assert!(still.starts_with(&[0xFF, 0xD8]));
        let mut playback = Stream::start(&project, 96, 64, 0.1, 10.0).unwrap();
        let frame = playback.next_jpeg().unwrap().expect("video frame for an audio-only timeline");
        assert!(frame.starts_with(&[0xFF, 0xD8]));
    }

    #[test]
    fn splits_concatenated_jpegs() {
        let data = [0x00, 0xFF, 0xD8, 0x01, 0xFF, 0x00, 0xFF, 0xD9, 0xFF, 0xD8, 0x02, 0xFF, 0xD9, 0x07];
        let mut reader = &data[..];
        assert_eq!(next_jpeg(&mut reader).unwrap().unwrap(), [0xFF, 0xD8, 0x01, 0xFF, 0x00, 0xFF, 0xD9]);
        assert_eq!(next_jpeg(&mut reader).unwrap().unwrap(), [0xFF, 0xD8, 0x02, 0xFF, 0xD9]);
        assert_eq!(next_jpeg(&mut reader).unwrap(), None);
    }
}
