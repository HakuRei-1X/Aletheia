//! Still preview frames as JPEG, for front ends that draw pictures in a web
//! view rather than uploading textures. The frame goes through the same
//! preview graph as the egui viewer, so captions and effects match export.
use crate::{media, model::{Clip, Project}, render};
use std::{
    borrow::Cow,
    collections::HashMap,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime},
};

const FRAME_TIMEOUT: Duration = Duration::from_secs(12);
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

/// Once every picture is in the past, retain the timeline (including beats
/// and subtitles) but don't reopen or seek through the old video inputs.
fn picture_at(project: &Project, at: f64, rate: f64) -> Cow<'_, Project> {
    if !project.show_video || project.clips.is_empty() || !project.slows.is_empty()
        || project.motion_blur || project.adjustments_active()
        || !project.video_effects.filters(project.export_width, project.export_height).is_empty()
        || project.clips.iter().any(|c| c.chroma_key.is_some())
    {
        return Cow::Borrowed(project);
    }
    // A concatenated clip's actual end may differ by a frame. Keep a
    // conservative margin including accumulated rounding at previous cuts.
    let margin = (project.clips.len() + 2) as f64 / rate.max(1.0);
    if at < project.video_duration() + margin { return Cow::Borrowed(project); }
    let mut tail = project.clone();
    tail.show_video = false;
    Cow::Owned(tail)
}

/// Renders the picture at `at` seconds as a JPEG of about `width`×`height`.
/// A spot with no video (a gap between clips, past the last cut) is black,
/// like the export, instead of an error.
pub fn still_jpeg(project: &Project, width: u32, height: u32, at: f64) -> Result<Vec<u8>, String> {
    still_jpeg_until(project,width,height,at,||false)
}

pub fn still_jpeg_until(project:&Project,width:u32,height:u32,at:f64,cancel:impl Fn()->bool)->Result<Vec<u8>,String>{
    match render_still(project, width, height, at, cancel, Skip::Exact) {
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

/// How a still may skip decoding before its time.
#[derive(Clone, Copy, PartialEq)]
#[cfg_attr(not(test), allow(dead_code))]
enum Skip { Never, Exact, Draft }

/// A quick scrub picture when the source decoder cannot draw one: the same
/// graph at no more than the requested size, allowed to skip frames even
/// under temporal noise. The settled Exact frame replaces it.
pub fn draft_jpeg_until(project: &Project, width: u32, height: u32, at: f64, cancel: impl Fn() -> bool) -> Result<Vec<u8>, String> {
    let mut small = project.clone();
    let fit = (width as f64 / small.export_width.max(1) as f64).min(height as f64 / small.export_height.max(1) as f64).min(1.0);
    if fit < 0.99 {
        small.export_width = (((small.export_width as f64 * fit) / 2.0).round() as u32 * 2).max(64);
        small.export_height = (((small.export_height as f64 * fit) / 2.0).round() as u32 * 2).max(64);
    }
    match render_still(&small, width, height, at, cancel, Skip::Draft) {
        Err(error) if error.contains("no picture") => black_jpeg(width, height),
        other => other,
    }
}

fn render_still(project: &Project, width: u32, height: u32, at: f64, cancel:impl Fn()->bool, skip: Skip) -> Result<Vec<u8>, String> {
    if project.duration() <= 0.0 {
        return Err("The project has no timeline yet.".into());
    }
    let (width, height) = (even(width), even(height));
    let at = at.clamp(0.0, (project.duration() - 0.001).max(0.0));
    let picture = if skip == Skip::Never { Cow::Borrowed(project) } else { picture_at(project, at, project.fps) };
    let project = picture.as_ref();
    // Start each clip's decode about a second before the frame, keeping its
    // timestamps. Otherwise seek the input near the frame when the source starts
    // at zero and the cut allows it (the same rule as the egui viewer).
    let seeks = match skip {
        Skip::Never => Vec::new(),
        _ => clip_seeks_for(project, at, project.fps, skip == Skip::Exact, false, &cancel),
    };
    let input_seek = if seeks.iter().any(Option::is_some) { None } else {
        render::paused_preview_input_seek(project, at).filter(|_| {
            let clip = &project.clips[0];
            source_duration(&clip.path, &cancel).is_some_and(|duration| (duration - clip.source_end).abs() < 0.001)
        })
    };
    let job = render::prepare_preview_seeking(project, width, height, at, input_seek, &seeks)?;
    let mut cmd = media::background_ffmpeg();
    cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-filter_complex_threads"]).arg(media::filter_threads());
    render::add_preview_inputs_seeking(&mut cmd, project, input_seek, &seeks);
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
    #[cfg(windows)]
    let _ = contain_preview(&child);
    let mut jpeg = Vec::new();
    let mut log = String::new();
    // Drain both pipes concurrently, even when the decoder logs many errors.
    // Retire obsolete renders before they can block a newer playhead position.
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let status = std::thread::scope(|scope| -> Result<_,String> {
        scope.spawn(|| { let _=stdout.read_to_end(&mut jpeg); });
        scope.spawn(|| { let _=stderr.read_to_string(&mut log); });
        let started = Instant::now();
        loop {
            if started.elapsed() >= FRAME_TIMEOUT {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Preview stopped after 12 seconds without a frame.".into());
            }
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

/// Clip inputs a preview at `at` can start decoding later, each with the
/// timestamp of the clip's first frame (see `render::ClipSeek`). A clip whose
/// first frame cannot be read keeps its normal input.
/// `rate` is the frame rate of the preview graph (the project rate for stills).
pub fn clip_seeks(project: &Project, at: f64, rate: f64) -> Vec<Option<render::ClipSeek>> {
    clip_seeks_for(project, at, rate, true, true, &|| false)
}

fn clip_seeks_for(project: &Project, at: f64, rate: f64, exact: bool, ahead: bool, outer: &dyn Fn() -> bool) -> Vec<Option<render::ClipSeek>> {
    // The caller's cancel check stays on this thread; the probe threads
    // watch a flag it sets.
    let stop = std::sync::atomic::AtomicBool::new(false);
    let cancelled = &|| stop.load(std::sync::atomic::Ordering::Relaxed);
    let key = |clip: &crate::model::Clip| (clip.path.clone(), format!("{:.6}", clip.source_start));
    // This request's probe results, failures included, so a failed origin is
    // never probed twice (failures are not kept beyond this request).
    let mut origins: HashMap<(PathBuf, String), Option<i64>> = HashMap::new();
    if outer() { return vec![None; project.clips.len()]; }
    let points = render::clip_seek_points_for(project, at, exact, ahead);
    let todo: Vec<usize> = (0..points.len()).filter(|&i| points[i].is_some()).collect();
    // Uncached origins each need a short FFmpeg probe: a few at a time, and
    // once per file and cut start (repeated cuts share one probe).
    let mut seen = std::collections::HashSet::new();
    let unique: Vec<usize> = todo.iter().copied()
        .filter(|&i| points[i] != Some(render::SeekPoint::Later))
        .filter(|&i| seen.insert(key(&project.clips[i]))).collect();
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 6);
    for (i, origin) in bounded(&unique, workers, &stop, outer, &|i| clip_origin(&project.clips[i].path, project.clips[i].source_start, cancelled)) {
        origins.insert(key(&project.clips[i]), origin);
    }
    if outer() { return vec![None; project.clips.len()]; }
    let concat_multi = project.clips.len() > 1
        && !project.clips.iter().any(|c| c.timeline_start.is_some() || c.chroma_key.is_some());
    let from = |seconds: f64, clip: &crate::model::Clip| Some(render::ClipSeek::From { seconds, origin_pts: (*origins.get(&key(clip))?)? });
    let plan = |point: Option<render::SeekPoint>, clip: &crate::model::Clip| match point? {
        render::SeekPoint::From(seconds) => from(seconds, clip),
        render::SeekPoint::Later => Some(render::ClipSeek::StandIn { frames: 1 }),
        // In a multi-clip concat timeline, `render.rs` quantizes every clip's
        // length onto the output frame grid (`concat_frames`), so stand-in
        // clips need no full-decode frame count at all.
        render::SeekPoint::StandIn if concat_multi => Some(render::ClipSeek::StandIn { frames: 0 }),
        // Never count frames while someone waits: use a count the warm-up
        // already made, else decode the whole clip, starting just before it
        // (never from the top of a long file).
        render::SeekPoint::StandIn => clip_frames(clip, rate, false, cancelled)
            .map(|frames| render::ClipSeek::StandIn { frames })
            .or_else(|| (clip.source_start > 1.25).then(|| from(clip.source_start - 0.25, clip)).flatten()),
    };
    // Origins are known now, so planning only reads caches.
    let mut seeks = vec![None; project.clips.len()];
    for &i in &todo {
        if outer() { return vec![None; project.clips.len()]; }
        seeks[i] = plan(points[i], &project.clips[i]);
    }
    seeks
}

/// Runs `work` for each job on at most `workers` threads, in order. No job
/// starts once `stop` is set; `outer` (the caller's cancel check) sets it.
fn bounded<T: Send>(jobs: &[usize], workers: usize, stop: &std::sync::atomic::AtomicBool, outer: &dyn Fn() -> bool,
    work: &(dyn Fn(usize) -> T + Sync)) -> Vec<(usize, T)> {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    let next = AtomicUsize::new(0);
    let results = Mutex::new(Vec::with_capacity(jobs.len()));
    std::thread::scope(|scope| {
        let (next, results) = (&next, &results);
        let pool: Vec<_> = (0..workers.min(jobs.len())).map(|_| scope.spawn(move || loop {
            if stop.load(Relaxed) { break; }
            let Some(&job) = jobs.get(next.fetch_add(1, Relaxed)) else { break };
            let value = work(job);
            results.lock().unwrap().push((job, value));
        })).collect();
        while !pool.iter().all(|worker| worker.is_finished()) {
            if outer() { stop.store(true, Relaxed); }
            std::thread::sleep(Duration::from_millis(2));
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort_by_key(|(job, _)| *job);
    results
}

/// Metadata probes and frame counts can also be mid-decode when an edit
/// changes. A file avoids pipe backpressure while the worker checks for Undo.
fn probe_output(cmd: &mut Command, progress: bool, cancelled: &dyn Fn() -> bool) -> Option<String> {
    if cancelled() { return None; }
    let mut log = tempfile::tempfile().ok()?;
    let writer = log.try_clone().ok()?;
    if progress {
        cmd.stdout(writer).stderr(Stdio::null());
    } else {
        cmd.stdout(Stdio::null()).stderr(writer);
    }
    let mut child = cmd.spawn().ok()?;
    #[cfg(windows)]
    let _ = contain_preview(&child);
    let started = Instant::now();
    let timeout = if progress { Duration::from_secs(120) } else { FRAME_TIMEOUT };
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return None,
            Ok(None) if !cancelled() && started.elapsed() < timeout => {
                std::thread::sleep(Duration::from_millis(if progress { 25 } else { 4 }));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let start = log.metadata().ok()?.len().saturating_sub(64 * 1024);
    log.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    log.read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// How many frames a clip's chain gives the graph's `concat` at `rate`: the
/// same trim, timestamps and FPS conversion as the render graph, counted
/// after a full decode. Probed once per file version, cut and rate.
fn clip_frames(clip: &crate::model::Clip, rate: f64, count: bool, cancelled: &dyn Fn() -> bool) -> Option<u64> {
    type Key = (PathBuf, SystemTime, u64, String);
    static CACHE: Mutex<Option<HashMap<Key, Option<u64>>>> = Mutex::new(None);
    let metadata = std::fs::metadata(&clip.path).ok()?;
    let chain = format!("trim=start={:.6}:end={:.6},setpts=(PTS-STARTPTS)/{:.6},fps={rate:.6}",
        clip.source_start, clip.source_end, clip.effective_speed());
    let key = (clip.path.clone(), metadata.modified().ok()?, metadata.len(), chain.clone());
    if let Some(known) = CACHE.lock().unwrap().get_or_insert_with(HashMap::new).get(&key) {
        return *known;
    }
    if !count || cancelled() { return None; }
    // Counting needs a full decode (a 2-minute 144 fps HEVC clip: about 25 s
    // of CPU). Prefer the GPU decoder, which keeps the same timestamps, and
    // stay at idle priority either way.
    let count_with = |hardware: bool| -> Option<u64> {
        let mut cmd = media::background_ffmpeg();
        media::idle_priority(&mut cmd);
        cmd.args(["-hide_banner", "-nostdin", "-loglevel", "error", "-threads", "2"]);
        if hardware { cmd.args(["-hwaccel", "d3d11va", "-hwaccel_output_format", "d3d11"]); }
        cmd.arg("-i").arg(&clip.path).args(["-map", "0:v:0", "-an", "-vf"]).arg(&chain);
        if media::graph_file_option() == "-/filter_complex" { cmd.args(["-fps_mode", "passthrough"]); } else { cmd.args(["-vsync", "0"]); }
        cmd.args(["-f", "null", "-progress", "pipe:1", "-"]);
        probe_output(&mut cmd, true, cancelled)?.lines()
            .filter_map(|line| line.strip_prefix("frame=")?.trim().parse::<u64>().ok()).last()
    };
    let frames = (if cfg!(windows) { count_with(true) } else { None }).or_else(|| count_with(false));
    if frames.is_some() { CACHE.lock().unwrap().get_or_insert_with(HashMap::new).insert(key, frames); }
    frames
}

/// Probes the first frame of every clip that a later preview could seek past,
/// so the first still after opening a project does not pay for it.
pub fn warm_up(project: &Project) {
    warm_up_until(project, || false);
}

pub fn warm_up_until(project: &Project, cancelled: impl Fn() -> bool) {
    // Every edit starts a warm-up; one at a time, so a slow count never runs
    // twice. The newest waits for an older one to notice it was superseded
    // and stop, instead of giving up; superseded waiters leave at once.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if cancelled() { return; }
    let _ = media::graph_file_option();
    if !project.show_video { return; }
    if let [clip] = project.clips.as_slice() { let _ = source_duration(&clip.path, &cancelled); }
    let mut seen = std::collections::HashSet::new();
    let unique: Vec<usize> = project.clips.iter().enumerate()
        .filter(|(_, clip)| clip.source_start > 0.0 || clip.duration() > 2.0)
        .filter(|(_, clip)| seen.insert((clip.path.clone(), format!("{:.6}", clip.source_start))))
        .map(|(i, _)| i)
        .collect();
    if !unique.is_empty() {
        let stop = std::sync::atomic::AtomicBool::new(false);
        let probe_cancelled = &|| stop.load(std::sync::atomic::Ordering::Relaxed);
        let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 6);
        let _ = bounded(&unique, workers, &stop, &cancelled, &|i| {
            clip_origin(&project.clips[i].path, project.clips[i].source_start, probe_cancelled)
        });
    }
}

/// The timestamp (in the stream's time base) of the first frame that
/// `trim=start=<source_start>` keeps, read the same way the render graph
/// reads it. Probed once per file version and start.
fn clip_origin(path: &Path, source_start: f64, cancelled: &dyn Fn() -> bool) -> Option<i64> {
    type Key = (PathBuf, SystemTime, u64, String);
    static CACHE: Mutex<Option<HashMap<Key, Option<i64>>>> = Mutex::new(None);
    let metadata = std::fs::metadata(path).ok()?;
    let start = format!("{source_start:.6}");
    let key = (path.to_owned(), metadata.modified().ok()?, metadata.len(), start.clone());
    if let Some(known) = CACHE.lock().unwrap().get_or_insert_with(HashMap::new).get(&key) {
        return *known;
    }
    let mut cmd = media::background_ffmpeg();
    cmd.args(["-hide_banner", "-nostdin", "-loglevel", "info"]);
    let seek = source_start - 1.0;
    if seek > 0.0 {
        let seek = format!("{seek:.6}");
        cmd.arg("-ss").arg(&seek).arg("-noaccurate_seek").arg("-itsoffset").arg(&seek);
    }
    cmd.arg("-i").arg(path)
        .args(["-map", "0:v:0", "-an", "-vf"]).arg(format!("trim=start={start},showinfo@clip_origin=checksum=0"))
        .args(["-frames:v", "1", "-f", "null", "-"]);
    let origin = first_shown_pts(&probe_output(&mut cmd, false, cancelled)?, "showinfo@clip_origin");
    CACHE.lock().unwrap().get_or_insert_with(HashMap::new).insert(key, origin);
    origin
}

fn first_shown_pts(log: &str, name: &str) -> Option<i64> {
    log.lines().find(|line| line.contains(name) && line.contains("] n:"))?
        .split_once("pts:")?.1.split_whitespace().next()?.parse().ok()
}

/// The duration of a source whose video starts at time zero, probed once per file version.
fn source_duration(path: &Path, cancelled: &dyn Fn() -> bool) -> Option<f64> {
    static CACHE: Mutex<Option<HashMap<SourceKey, Option<f64>>>> = Mutex::new(None);
    let metadata = std::fs::metadata(path).ok()?;
    let key = (path.to_owned(), metadata.modified().ok()?, metadata.len());
    if let Some(known) = CACHE.lock().unwrap().get_or_insert_with(HashMap::new).get(&key) {
        return *known;
    }
    let mut cmd = media::background_ffmpeg();
    cmd.args(["-hide_banner", "-nostdin", "-loglevel", "info", "-copyts", "-threads", "2", "-i"])
        .arg(path)
        .args(["-map", "0:v:0", "-an", "-vf", "showinfo@preview_origin=checksum=0", "-frames:v", "1", "-f", "null", "-"]);
    let duration = media::zero_origin_video_duration(&probe_output(&mut cmd, false, cancelled)?);
    CACHE.lock().unwrap().get_or_insert_with(HashMap::new).insert(key, duration);
    duration
}

/// Simultaneous preview decoders and audio mixes share a Windows commit budget.
/// Closing the editor also closes the job, including on forced exit.
#[cfg(windows)]
pub(crate) fn contain_preview(child: &std::process::Child) -> Option<()> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows::{core::PCWSTR, Win32::{Foundation::HANDLE, System::JobObjects::*}};
    static JOB: std::sync::OnceLock<Option<OwnedHandle>> = std::sync::OnceLock::new();
    // SAFETY: the owned handle outlives each assignment and the limit
    // structure is initialized and valid for the duration of the call.
    unsafe {
        let job = JOB.get_or_init(|| {
            let handle = CreateJobObjectW(None, PCWSTR::null()).ok()?;
            let owned = OwnedHandle::from_raw_handle(handle.0);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags =
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_JOB_MEMORY;
            limits.JobMemoryLimit = 2 * 1024 * 1024 * 1024;
            SetInformationJobObject(handle, JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&limits).cast(), std::mem::size_of_val(&limits) as u32).ok()?;
            Some(owned)
        }).as_ref()?;
        AssignProcessToJobObject(HANDLE(job.as_raw_handle()), HANDLE(child.as_raw_handle())).ok()
    }
}

struct Decoder {
    child: std::process::Child,
    reading: Option<Instant>,
    cancel: Option<Box<dyn Fn() -> bool + Send>>,
    timed_out: bool,
}

impl Decoder {
    fn interrupted(&self) -> bool {
        self.cancel.as_ref().is_some_and(|cancel| cancel())
    }
}

/// A running picture stream for playback: JPEGs at `rate` per second from `at`,
/// through the live preview graph. FFmpeg stops when this is dropped.
pub struct Stream {
    decoder: Arc<Mutex<Decoder>>,
    reader: BufReader<std::process::ChildStdout>,
    _job: render::RenderJob,
}

impl Stream {
    pub fn start(project: &Project, width: u32, height: u32, at: f64, rate: f64) -> Result<Self, String> {
        Self::start_until(project, width, height, at, rate, || false)
    }

    pub fn start_until(project: &Project, width: u32, height: u32, at: f64, rate: f64, cancelled: impl Fn() -> bool) -> Result<Self, String> {
        if project.duration() <= 0.0 {
            return Err("The project has no timeline yet.".into());
        }
        let (width, height) = (even(width), even(height));
        let graph_rate = if project.slows.is_empty() { project.fps.min(rate) } else { project.fps };
        let picture = picture_at(project, at, graph_rate);
        let project = picture.as_ref();
        let seeks = clip_seeks_for(project, at, graph_rate, true, true, &cancelled);
        if cancelled() { return Err("Preview superseded".into()); }
        let job = render::prepare_live_preview_seeking(project, width, height, at, rate, &seeks)?;
        let mut cmd = media::background_ffmpeg();
        cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-filter_complex_threads"]).arg(media::filter_threads());
        render::add_preview_inputs_seeking(&mut cmd, project, None, &seeks);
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
        if cancelled() { return Err("Preview superseded".into()); }
        let mut child = cmd.spawn().map_err(|e| format!("Could not start FFmpeg: {e}"))?;
        let reader = BufReader::with_capacity(1 << 20, child.stdout.take().unwrap());
        #[cfg(windows)]
        let _ = contain_preview(&child);
        let decoder = Arc::new(Mutex::new(Decoder {
            child, reading: None, cancel: None, timed_out: false,
        }));
        // A pipe read can block before the first frame, so checking a stop
        // flag only between frames cannot cancel a slow startup or Undo.
        let weak = Arc::downgrade(&decoder);
        let stream = Self { decoder, reader, _job: job };
        std::thread::Builder::new().name("preview-watch".into()).spawn(move || loop {
            std::thread::sleep(Duration::from_millis(40));
            let Some(handle) = weak.upgrade() else { break; };
            let mut state = handle.lock().unwrap();
            state.timed_out = state.reading.is_some_and(|at| at.elapsed() >= FRAME_TIMEOUT);
            if state.timed_out || state.interrupted() {
                let _ = state.child.kill();
                break;
            }
        }).map_err(|e| format!("Could not watch the preview decoder: {e}"))?;
        Ok(stream)
    }

    pub fn cancel_when(&self, cancel: impl Fn() -> bool + Send + 'static) {
        self.decoder.lock().unwrap().cancel = Some(Box::new(cancel));
    }

    /// The next picture, or None at the end of the stream.
    pub fn next_jpeg(&mut self) -> Result<Option<Vec<u8>>, String> {
        self.decoder.lock().unwrap().reading = Some(Instant::now());
        let picture = next_jpeg(&mut self.reader);
        loop {
            let mut state = self.decoder.lock().unwrap();
            if state.timed_out {
                return Err("Preview stopped after 12 seconds without a frame. Try a smaller preview.".into());
            }
            if matches!(picture, Ok(None)) {
                match state.child.try_wait() {
                    Ok(None) => {
                        // Keep the watchdog free to stop a child that closed stdout but is stuck exiting.
                        drop(state);
                        std::thread::sleep(Duration::from_millis(4));
                        continue;
                    }
                    Ok(Some(exit)) if exit.success() => {}
                    _ => return Err("The preview decoder stopped. Try a smaller preview.".into()),
                }
            }
            state.reading = None;
            return picture;
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        let mut state = self.decoder.lock().unwrap();
        let _ = state.child.kill();
        let _ = state.child.wait();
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
    /// A 1.00 s clip followed by music: playing through the cut and seeking
    /// to the same frame must agree. The last clip frame stays visible, and
    /// the background (not a held picture) shows after the video ends, with
    /// and without an explicit timeline start.
    #[test]
    fn playback_and_seek_agree_at_a_cut_to_music() {
        use super::{media, Project, Stream, still_jpeg};
        let dir = tempfile::tempdir().unwrap();
        let video = dir.path().join("white.mp4");
        let song = dir.path().join("song.wav");
        let made = media::background_ffmpeg().args(["-v", "error", "-y", "-f", "lavfi", "-i", "color=c=white:s=160x90:r=30:d=1"])
            .args(["-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p"]).arg(&video).status();
        if !made.is_ok_and(|s| s.success()) { eprintln!("ffmpeg unavailable; skipped"); return; }
        assert!(media::background_ffmpeg().args(["-v", "error", "-y", "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=3.854"])
            .arg(&song).status().unwrap().success());
        let brightness = |jpeg: &[u8]| -> f64 {
            let mut decode = media::background_ffmpeg();
            decode.args(["-v", "error", "-f", "mjpeg", "-i", "-"]);
            let mut child = decode.args(["-vf", "format=gray,scale=1:1", "-f", "rawvideo", "-"])
                .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
            use std::io::Write;
            child.stdin.take().unwrap().write_all(jpeg).unwrap();
            child.wait_with_output().unwrap().stdout.first().copied().unwrap_or(0) as f64
        };
        for timeline_start in [None, Some(0.0)] {
            let p: Project = serde_json::from_value(serde_json::json!({
                "fps": 30, "export_width": 160, "export_height": 90, "motion_blur": false,
                "song": song, "song_duration": 3.854,
                "clips": [{ "path": video, "name": "white", "source_start": 0, "source_end": 1.0, "media_duration": 1.0,
                    "width": 160, "height": 90, "fps": 30, "has_audio": false, "timeline_start": timeline_start }]
            })).unwrap();
            assert!((p.duration() - 3.854).abs() < 1e-9);
            let mut stream = Stream::start(&p, 160, 90, 0.0, 30.0).unwrap();
            let mut played = Vec::new();
            for _ in 0..=40 { played.push(stream.next_jpeg().unwrap().expect("a frame through the music tail")); }
            for frame in [28usize, 29, 30, 33, 37, 40] {
                let play = brightness(&played[frame]);
                let seek = brightness(&still_jpeg(&p, 160, 90, frame as f64 / 30.0).unwrap());
                let inside = frame < 30;
                assert!((play > 128.0) == inside && (seek > 128.0) == inside,
                    "{timeline_start:?} frame {frame}: played {play}, seek {seek} (the clip ends after frame 29)");
                assert!((play - seek).abs() < 24.0, "{timeline_start:?} frame {frame}: played {play} but seek {seek}");
            }
        }
    }

    #[test]
    fn origin_probes_are_bounded_ordered_and_stop_when_cancelled() {
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
        let jobs: Vec<usize> = (0..48).collect();
        let (live, peak) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let stop = AtomicBool::new(false);
        let out = super::bounded(&jobs, 4, &stop, &|| false, &|job| {
            let now = live.fetch_add(1, SeqCst) + 1;
            peak.fetch_max(now, SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(3));
            live.fetch_sub(1, SeqCst);
            job * 2
        });
        assert!(peak.load(SeqCst) <= 4);
        assert_eq!(out, jobs.iter().map(|&j| (j, j * 2)).collect::<Vec<_>>());
        let started = AtomicUsize::new(0);
        let stop = AtomicBool::new(true);
        let out = super::bounded(&jobs, 4, &stop, &|| true, &|_| { started.fetch_add(1, SeqCst); });
        assert!(out.is_empty() && started.load(SeqCst) == 0);
    }

    use super::*;

    #[cfg(windows)]
    #[test]
    #[ignore = "requires FFmpeg"]
    fn windows_attaches_preview_to_a_limited_job() {
        let mut cmd = media::background_ffmpeg();
        let mut child = cmd.args(["-v","error","-re","-f","lavfi","-i","color=s=64x64:d=2","-f","null","-"])
            .spawn().unwrap();
        let attached = contain_preview(&child);
        let _ = child.kill();
        child.wait().unwrap();
        assert!(attached.is_some());
    }

    #[test]
    #[ignore = "requires FFmpeg"]
    fn undo_interrupts_a_running_frame_count() {
        let mut cmd = media::background_ffmpeg();
        cmd.args(["-v", "error", "-re", "-f", "lavfi", "-i", "color=s=64x64:r=10:d=10",
            "-f", "null", "-progress", "pipe:1", "-"]);
        let start = Instant::now();
        assert!(probe_output(&mut cmd, true, &|| start.elapsed() >= Duration::from_millis(150)).is_none());
        assert!(start.elapsed() < Duration::from_secs(3));
    }

    #[test]
    #[ignore = "requires FFmpeg"]
    fn watchdog_stops_a_stalled_picture_reader() {
        let p = Project { song: Some("unused.wav".into()), song_duration: Some(60.0), ..Project::default() };
        let stream = Stream::start(&p, 640, 360, 0.0, 30.0).unwrap();
        let start = Instant::now();
        stream.decoder.lock().unwrap().reading = Some(start - FRAME_TIMEOUT);
        while !stream.decoder.lock().unwrap().timed_out {
            assert!(start.elapsed() < Duration::from_secs(2));
            std::thread::sleep(Duration::from_millis(10));
        }
        let mut decoder = stream.decoder.lock().unwrap();
        assert!(!decoder.child.wait().unwrap().success());
    }

    #[test]
    fn caption_tail_retires_only_ended_sources() {
        let mut p: Project = serde_json::from_value(serde_json::json!({
            "fps":30, "clips":[{"path":"old.mp4","name":"old","source_start":0,"source_end":4,
                "width":320,"height":180,"has_audio":true,"fps":30}],
            "lyrics":[{"start":21,"end":25,"text":"check"}], "end_at_audio":false
        })).unwrap();
        assert!(picture_at(&p, 3.5, 30.0).show_video);
        let tail = picture_at(&p, 20.0, 30.0);
        assert!(!tail.show_video);
        assert_eq!(tail.duration(), p.duration());
        assert_eq!(tail.lyrics[0].start, 21.0);
        p.clips[0].timeline_start = Some(22.0);
        assert!(picture_at(&p, 20.0, 30.0).show_video);
    }

    #[test]
    #[ignore = "requires FFmpeg with libass"]
    fn caption_tail_keeps_the_same_pixels_and_clock() {
        let mut p: Project = serde_json::from_value(serde_json::json!({
            "fps":24, "export_width":320, "export_height":180, "end_at_audio":false,
            "lyrics":[{"start":12,"end":14,"text":"check"},{"start":17,"end":19,"text":"end"}]
        })).unwrap();
        let reference = |at| {
            let mut full = p.clone();
            // Prepare without a preview start, so all earlier frames are rendered.
            full.show_video = false;
            let job = render::prepare(&full, render::RenderTarget::Preview {width:320,height:180}, false).unwrap();
            let output = media::background_ffmpeg()
                .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-filter_complex_threads"])
                .arg(media::filter_threads()).arg(media::graph_file_option()).arg(&job.script)
                .args(["-map", "[vout]", "-an", "-ss"]).arg(format!("{at:.6}"))
                .args(["-frames:v","1","-pix_fmt","yuvj420p","-c:v","mjpeg","-q:v",QUALITY,"-f","image2pipe","-"])
                .output().unwrap();
            assert!(output.status.success());
            output.stdout
        };
        for at in [11.75, 12.0, 12.5, 14.3, 17.5] {
            let jpeg = still_jpeg(&p, 320, 180, at).unwrap();
            assert!(jpeg == reference(at), "caption canvas differs at {at}");
        }
        let blank = still_jpeg(&p, 320, 180, 11.75).unwrap();
        let shown = still_jpeg(&p, 320, 180, 12.5).unwrap();
        assert!(blank != shown);
        p.clips.push(serde_json::from_value(serde_json::json!({
            "path":"no-longer-needed.mp4","name":"gone","source_start":0,"source_end":3,
            "width":320,"height":180,"has_audio":false,"fps":24
        })).unwrap());
        let mut stream = Stream::start(&p,320,180,11.75,24.0).unwrap();
        let before = stream.next_jpeg().unwrap().unwrap();
        for _ in 0..10 { stream.next_jpeg().unwrap().unwrap(); }
        let after = stream.next_jpeg().unwrap().unwrap();
        assert_ne!(before.len(), after.len());
    }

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

    /// Seeking clip inputs must not change a single pixel: compare against a
    /// full decode on trimmed, sped-up, faded, B-frame and mixed-rate clips,
    /// both through concat and through positioned (overlay) clips.
    #[test]
    #[ignore = "requires FFmpeg with libx264"]
    fn clip_seeks_render_the_same_pixels_as_a_full_decode() {
        let folder = tempfile::tempdir().unwrap();
        let make = |name: &str, rate: u32, gop: u32| {
            let path = folder.path().join(name);
            let status = media::background_ffmpeg()
                .args(["-v", "error", "-f", "lavfi", "-i"]).arg(format!("testsrc2=s=320x180:r={rate}:d=14"))
                .args(["-c:v", "libx264", "-preset", "ultrafast", "-bf", "3", "-g"]).arg(gop.to_string())
                .args(["-pix_fmt", "yuv420p"]).arg(&path).status().unwrap();
            assert!(status.success());
            path
        };
        let a = make("a30.mp4", 30, 45);
        let b = make("b25.mp4", 25, 50);
        let clip = |path: &PathBuf, fps: f64, start: f64, end: f64| serde_json::json!({
            "path": path, "name": "c", "source_start": start, "source_end": end, "width": 320, "height": 180,
            "fps": fps, "has_audio": false });
        let mut concat: Project = serde_json::from_value(serde_json::json!({
            "fps": 24, "export_width": 320, "export_height": 180,
            "clips": [clip(&a, 30.0, 1.317, 5.1), clip(&b, 25.0, 6.02, 12.7), clip(&a, 30.0, 2.0, 13.5)],
            "lyrics": [{"start": 3.0, "end": 9.0, "text": "Seek check"}]
        })).unwrap();
        concat.clips[1].speed = 2.0;
        concat.clips[2].fade_in = 0.5;
        concat.fps = 60.0;
        let mut single = concat.clone();
        single.clips.truncate(1);
        single.clips[0].source_start = 0.5;
        single.clips[0].source_end = 13.0;
        let mut blurred = concat.clone();
        blurred.motion_blur = true;
        blurred.fps = 30.0;
        let mut looks = concat.clone();
        looks.video_effects.glow = 60.0;
        looks.video_effects.tilt_shift = 50.0;
        looks.video_effects.sketch = 40.0;
        looks.video_effects.mirror_h = true;
        let mut echo = concat.clone();
        echo.video_effects.echo = 100.0;
        echo.video_effects.grain = 60.0;
        echo.video_effects.vhs = 50.0;
        echo.video_effects.auto_enhance = true;
        echo.video_effects.s_curve = 40.0;
        echo.video_effects.fade = 30.0;
        let mut positioned = concat.clone();
        positioned.fps = 30.0;
        positioned.clips[1].timeline_start = Some(4.5);
        positioned.clips[2].timeline_start = Some(7.25);
        let mut checked = 0;
        let mut failures = Vec::new();
        let mut stand_ins = 0;
        for project in [&concat, &positioned, &single, &blurred, &looks, &echo] {
            warm_up(project);
            let duration = project.duration();
            let starts: Vec<f64> = project.clip_starts().collect();
            let mut times = vec![3.1, 4.9, 6.66, 9.03, 11.4, duration - 0.2, duration * 0.77];
            let tick = 1.0 / project.fps;
            for start in starts { times.extend([start - 3.0 * tick, start - 2.0 * tick, start - tick, start, start + tick, start + 2.6]); }
            for at in times.into_iter().filter(|t| *t > 0.0 && *t < duration) {
                let seeks = clip_seeks(project, at, project.fps);
                if seeks.iter().all(Option::is_none) { continue; }
                stand_ins += seeks.iter().filter(|s| matches!(s, Some(render::ClipSeek::StandIn { .. }))).count();
                let skipped = render_still(project, 320, 180, at, || false, Skip::Exact).unwrap();
                let full = render_still(project, 320, 180, at, || false, Skip::Never).unwrap();
                if skipped != full { failures.push((project.clips.len(), at)); }
                checked += 1;
            }
        }
        assert!(failures.is_empty(), "seeked stills differ at {failures:?}");
        assert!(checked >= 10, "only {checked} seeked times were compared");
        assert!(stand_ins >= 4, "only {stand_ins} stand-in clips were compared");
    }

    #[test]
    fn concat_stand_ins_need_no_warmup_and_match_full_decode() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.mp4");
        let b = dir.path().join("b.mp4");
        let make = |path: &PathBuf, color: &str| {
            media::background_ffmpeg()
                .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
                .arg(format!("color=c={color}:s=160x90:r=30:d=2"))
                .args(["-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p"])
                .arg(path).status()
        };
        if !make(&a, "red").is_ok_and(|s| s.success()) { eprintln!("ffmpeg unavailable; skipped"); return; }
        assert!(make(&b, "blue").unwrap().success());
        let p: Project = serde_json::from_value(serde_json::json!({
            "fps": 30, "export_width": 160, "export_height": 90, "motion_blur": false,
            "clips": [
                { "path": a, "name": "a", "source_start": 0, "source_end": 2.0, "media_duration": 2.0, "width": 160, "height": 90, "fps": 30, "has_audio": false },
                { "path": b, "name": "b", "source_start": 0, "source_end": 2.0, "media_duration": 2.0, "width": 160, "height": 90, "fps": 30, "has_audio": false }
            ]
        })).unwrap();
        // Without calling warm_up, seeking into clip 2 must still stand in clip 1 immediately.
        let seeks = clip_seeks_for(&p, 3.0, 30.0, true, false, &|| false);
        assert!(matches!(seeks[0], Some(render::ClipSeek::StandIn { frames: 0 })), "got {seeks:?}");
        let fast = render_still(&p, 160, 90, 3.0, || false, Skip::Exact).unwrap();
        let full = render_still(&p, 160, 90, 3.0, || false, Skip::Never).unwrap();
        assert_eq!(fast, full, "cold stand-in still must match full decode byte-for-byte");

        // At the cut we still need the last real picture, but decoding the
        // entire outgoing clip makes long recordings time out.
        for at in [2.0 - 1.0 / 30.0, 2.0, 2.025] {
            let seeks = clip_seeks_for(&p, at, 30.0, true, false, &|| false);
            assert!(matches!(seeks[0], Some(render::ClipSeek::From { .. })), "{at}: {seeks:?}");
            let fast = render_still(&p, 160, 90, at, || false, Skip::Exact).unwrap();
            let full = render_still(&p, 160, 90, at, || false, Skip::Never).unwrap();
            assert!(fast == full, "seek differs from full decode at {at}");
        }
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
