//! Playback: sound from the engine's audio player (the master clock) and a
//! picture stream from FFmpeg, paced to that clock. Frames that fall behind
//! are dropped instead of slowing the sound down.
use crate::frames::Frames;
use serde::Serialize;
use sl_envy_engine::{audio::AudioPreview, model::Project, preview};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::{self, Sender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};

const MAX_FPS: f64 = 120.0;

// Fit, rather than cropping one axis or squeezing portrait previews.
pub fn fit_preview(width:u32,height:u32)->(u32,u32) {
    let scale = (2560.0 / width.max(height).max(1) as f64)
        .min(1440.0 / width.min(height).max(1) as f64).min(1.0);
    let even = |v:u32| (((v as f64 * scale).round() as u32) & !1).max(2);
    (even(width),even(height))
}

enum AudioCmd {
    Refresh(Project),
    Wave(Sender<Option<std::path::PathBuf>>),
    Play { at: f64, stop: Arc<AtomicBool>, reply: Sender<Option<bool>> },
    Mute(bool),
    Volume(f32),
    Pause,
    Rebuffer(Arc<AtomicBool>),
    Position(Sender<Option<f64>>),
}

/// The audio device lives on its own thread; this is how to reach it.
#[derive(Clone)]
struct Audio(Sender<AudioCmd>);

impl Audio {
    fn start(app: AppHandle) -> Self {
        let (tx, rx) = mpsc::channel::<AudioCmd>();
        thread::Builder::new().name("studio-audio".into()).spawn(move || {
            let mut audio = AudioPreview::new();
            loop {
                match rx.recv_timeout(Duration::from_millis(100)) {
                    Ok(AudioCmd::Wave(reply)) => {
                        if let Some(error) = audio.poll() { let _ = app.emit("notice", error); }
                        let _ = reply.send(audio.prepared_wave());
                    }
                    Ok(AudioCmd::Refresh(project)) => audio.refresh_with(&project, || {}),
                    Ok(AudioCmd::Play { at, stop, reply }) => {
                        if stop.load(Ordering::SeqCst) { continue; }
                        if let Some(error) = audio.poll() { let _ = app.emit("notice", error); }
                        let result = if audio.preparing() {
                            None
                        } else {
                            Some(match audio.play(at) {
                                Ok(()) => audio.has_sound(),
                                Err(error) => { let _ = app.emit("notice", error); false }
                            })
                        };
                        let _ = reply.send(result);
                    }
                    Ok(AudioCmd::Mute(muted)) => audio.set_muted(muted),
                    Ok(AudioCmd::Volume(volume)) => audio.set_volume(volume),
                    Ok(AudioCmd::Pause) => audio.pause(),
                    Ok(AudioCmd::Rebuffer(stop)) => { if !stop.load(Ordering::SeqCst) { audio.pause(); } }
                    Ok(AudioCmd::Position(reply)) => {
                        // Clock requests can keep recv_timeout from ever firing.
                        if let Some(error) = audio.poll() { let _ = app.emit("notice", error); }
                        let _ = reply.send(audio.position());
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if let Some(error) = audio.poll() { let _ = app.emit("notice", error); }
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        }).expect("start the audio thread");
        Self(tx)
    }

    // A new run can be paused while FFmpeg is still making its first
    // picture or mixing the preview WAV. Never revive a cancelled run.
    fn play_when_ready(&self, at: f64, stop: &Arc<AtomicBool>) -> Result<bool, String> {
        while !stop.load(Ordering::SeqCst) {
            let (tx, rx) = mpsc::channel();
            self.0.send(AudioCmd::Play { at, stop: Arc::clone(stop), reply: tx })
                .map_err(|_| "The audio thread stopped.")?;
            match rx.recv_timeout(Duration::from_secs(5)) {
                Ok(Some(sound)) => return Ok(sound),
                Ok(None) => thread::sleep(Duration::from_millis(20)),
                Err(_) if stop.load(Ordering::SeqCst) => break,
                Err(_) => return Err("Preview audio did not start.".into()),
            }
        }
        Ok(false)
    }

    fn position(&self) -> Option<f64> {
        let (tx, rx) = mpsc::channel();
        self.0.send(AudioCmd::Position(tx)).ok()?;
        rx.recv_timeout(Duration::from_millis(200)).ok().flatten()
    }
}

#[derive(Clone, Serialize)]
pub struct Started {
    pub run_id: u32,
}

#[derive(Clone, Serialize)]
struct Stopped {
    run_id: u32,
    at: f64,
    error: Option<String>,
}

struct Run {
    id: u32,
    frames: Arc<Frames>,
    stop: Arc<AtomicBool>,
    position: Arc<Mutex<f64>>,
}

/// Playback already started while paused: FFmpeg has launched, decoded and
/// drawn the first picture, and waits on its full pipe until Play.
struct PreRoll {
    project: Arc<Project>,
    at: f64,
    size: (u32, u32),
    rate: f64,
    stream: preview::Stream,
    first: Vec<u8>,
}

impl PreRoll {
    fn matches(&self, project: &Arc<Project>, at: f64, size: (u32, u32), rate: f64) -> bool {
        Arc::ptr_eq(&self.project, project) && (self.at - at).abs() < 1e-9 && self.size == size && self.rate == rate
    }
}

pub struct Player {
    app: AppHandle,
    audio: Audio,
    next_id: AtomicU32,
    run: Arc<Mutex<Option<Run>>>,
    preroll: Arc<Mutex<Option<PreRoll>>>,
    preroll_wanted: Arc<AtomicU32>,
}

fn start_at(project: &Project, at: f64) -> f64 {
    if at >= project.duration() - 0.05 { 0.0 } else { at.max(0.0) }
}

/// Only bypass the picture renderer once the entire remaining timeline
/// is black. A gap before a later clip or caption still needs the renderer.
pub(crate) fn black_from(project: &Project) -> f64 {
    if project.motion_blur || !project.slows.is_empty()
        || project.adjustments_active()
        || !project.video_effects.filters(project.export_width, project.export_height).is_empty()
        || project.cinema_layers().any(|b| b.range(project.duration()).is_some())
    {
        return f64::INFINITY;
    }
    let mut end = if project.show_video { project.video_duration() } else { 0.0 };
    if project.show_images {
        for image in &project.images { end = end.max(image.end); }
    }
    if project.show_lyrics {
        for line in &project.lyrics { end = end.max(line.end); }
    }
    // At the end of a video, a paused seek should still show its last picture.
    if end > 0.0 && end >= project.duration() { f64::INFINITY } else { end }
}

impl Player {
    pub fn start(app: AppHandle) -> Self {
        Self { audio: Audio::start(app.clone()), app, next_id: AtomicU32::new(1), run: Arc::default(),
            preroll: Arc::default(), preroll_wanted: Arc::default() }
    }

    /// Call after every project change so the sound is ready by the time Play is pressed.
    pub fn set_project(&self, project: &Project) {
        self.retire_preroll();
        let mut compact = project.clone();
        sl_envy_engine::render::coalesce_cuts(&mut compact);
        let project = &compact;
        // A clean movie includes its own soundtrack. Avoid rendering the
        // entire recording to a WAV unless the decoder actually falls back.
        if crate::exact::needs_mix(project) || crate::exact::direct(project).is_none() {
            let _ = self.audio.0.send(AudioCmd::Refresh(compact));
        } else {
            let _ = self.audio.0.send(AudioCmd::Refresh(Project::default()));
        }
    }

    pub fn retire_preroll(&self) {
        self.preroll_wanted.fetch_add(1, Ordering::SeqCst);
        let old = self.preroll.lock().unwrap().take();
        // Child shutdown may involve pending disk I/O. Don't hold a lock
        // or wait on the window thread while Windows cleans it up.
        if let Some(old) = old {
            let _ = thread::Builder::new().name("close-preroll".into()).spawn(move || drop(old));
        }
    }

    pub fn ready_mix(&self)->Option<std::path::PathBuf>{
        let (tx,rx)=mpsc::channel();
        self.audio.0.send(AudioCmd::Wave(tx)).ok()?;
        rx.recv_timeout(Duration::from_millis(40)).ok().flatten()
    }

    /// Changes output volume without stopping the audio device's playback clock.
    pub fn set_muted(&self, muted: bool) {
        let _ = self.audio.0.send(AudioCmd::Mute(muted));
    }

    pub fn set_volume(&self, volume: f32) {
        let _ = self.audio.0.send(AudioCmd::Volume(volume));
    }

    /// While paused on `at`, starts the playback stream in the background so
    /// Play shows motion at once. Waits briefly so a paused picture or the
    /// next seek goes first; a newer request or Play replaces it.
    pub fn preroll(&self, project: Arc<Project>, at: f64, width: u32, height: u32) {
        if project.duration() <= 0.0 || !at.is_finite() { return; }
        let wanted = self.preroll_wanted.fetch_add(1, Ordering::SeqCst) + 1;
        let (slot, latest, run) = (Arc::clone(&self.preroll), Arc::clone(&self.preroll_wanted), Arc::clone(&self.run));
        let _ = thread::Builder::new().name("studio-preroll".into()).spawn(move || {
            thread::sleep(Duration::from_millis(250));
            let current = || latest.load(Ordering::SeqCst) == wanted && run.lock().unwrap().is_none();
            if !current() { return; }
            let at = start_at(&project, at);
            if at >= black_from(&project) || crate::exact::direct(&project).is_some() { return; }
            let size = fit_preview(width, height);
            let rate = project.fps.clamp(1.0, MAX_FPS);
            if slot.lock().unwrap().as_ref().is_some_and(|ready| ready.matches(&project, at, size, rate)) { return; }
            // Close an outdated one first: one waiting FFmpeg at a time.
            slot.lock().unwrap().take();
            let Ok(mut stream) = preview::Stream::start_until(&project, size.0, size.1, at, rate, || !current()) else { return };
            let pending = Arc::clone(&latest);
            stream.cancel_when(move || pending.load(Ordering::SeqCst) != wanted);
            let Ok(Some(first)) = stream.next_jpeg() else { return };
            // A ready stream is now owned by the slot or the player.
            stream.cancel_when(|| false);
            if !current() { return; }
            let mut ready = slot.lock().unwrap();
            if latest.load(Ordering::SeqCst) == wanted {
                *ready = Some(PreRoll { project, at, size, rate, stream, first });
            }
        });
    }

    pub fn play(&self, viewer: Arc<Project>, frames: Arc<Frames>, at: f64, width: u32, height: u32, muted: bool, volume: f32) -> Result<Started, String> {
        let project = (*viewer).clone();
        let duration = project.duration();
        if duration <= 0.0 { return Err("The project has no timeline yet.".into()); }
        let mut slot = self.run.lock().unwrap();
        if let Some(run) = slot.take() { self.stop(run); }
        let at = start_at(&project, at);
        self.preroll_wanted.fetch_add(1, Ordering::SeqCst);
        let ready = self.preroll.lock().unwrap().take()
            .filter(|ready| ready.matches(&viewer, at, fit_preview(width, height), project.fps.clamp(1.0, MAX_FPS)));
        let _ = self.audio.0.send(AudioCmd::Refresh(project.clone()));
        self.set_muted(muted);
        self.set_volume(volume);
        let stop = Arc::new(AtomicBool::new(false));
        let position = Arc::new(Mutex::new(at));
        let run_id = self.next_id.fetch_add(1, Ordering::Relaxed);
        frames.start_playback(run_id);
        *slot = Some(Run { id: run_id, frames: Arc::clone(&frames), stop: Arc::clone(&stop), position: Arc::clone(&position) });
        let (app, audio) = (self.app.clone(), self.audio.clone());
        let live = Arc::clone(&self.run);
        if let Err(error) = thread::Builder::new().name("studio-playback".into()).spawn(move || {
            let error = stream(&project, &frames, &audio, at, width, height, &stop, &position, run_id, ready).err();
            let mut live = live.lock().unwrap();
            if live.as_ref().is_some_and(|run| run.id == run_id) {
                let run = live.take().unwrap();
                run.frames.stop_playback(run_id);
                let _ = audio.0.send(AudioCmd::Pause);
                let _ = app.emit("stopped", Stopped { run_id, at: *position.lock().unwrap(), error });
            }
        }) {
            if let Some(run) = slot.take() { self.stop(run); }
            return Err(error.to_string());
        }
        Ok(Started { run_id })
    }

    /// Stops playback and returns where it stopped.
    pub fn pause(&self) -> Option<f64> {
        let mut slot = self.run.lock().unwrap();
        slot.take().map(|run| self.stop(run))
    }

    fn stop(&self, run: Run) -> f64 {
        run.stop.store(true, Ordering::SeqCst);
        run.frames.stop_playback(run.id);
        let _ = self.audio.0.send(AudioCmd::Pause);
        let at = *run.position.lock().unwrap();
        at
    }
}

#[allow(clippy::too_many_arguments)]
fn stream(project: &Project, frames: &Frames, audio: &Audio, at: f64, width: u32, height: u32,
          stop: &Arc<AtomicBool>, position: &Mutex<f64>, run_id: u32, mut ready: Option<PreRoll>) -> Result<(), String> {
    let mut rate = project.fps.clamp(1.0, MAX_FPS);
    let mut at = at;
    let (width,height)=fit_preview(width,height);
    let blank = black_from(project);
    let duration = project.duration();
    'render: loop {
        let mut stream = if at >= blank {
            frames.black(at, run_id);
            None
        } else {
            let (stream, first) = match ready.take() {
                Some(ready) => {
                    let stopped = Arc::clone(stop);
                    ready.stream.cancel_when(move || stopped.load(Ordering::SeqCst));
                    (ready.stream, ready.first)
                }
                None => {
                    let mut stream = preview::Stream::start_until(project, width, height, at, rate, || stop.load(Ordering::SeqCst))?;
                    let stopped = Arc::clone(stop);
                    stream.cancel_when(move || stopped.load(Ordering::SeqCst));
                    let first = stream.next_jpeg()?.ok_or("Could not render the first preview frame.")?;
                    (stream, first)
                }
            };
            if stop.load(Ordering::SeqCst) { return Ok(()); }
            frames.show(first, at, run_id);
            Some(stream)
        };
        let sound = audio.play_when_ready(at, stop)?;
        if stop.load(Ordering::SeqCst) { return Ok(()); }
        let began = Instant::now();
        let clock = || if sound { audio.position().unwrap_or(at + began.elapsed().as_secs_f64()) }
                       else { at + began.elapsed().as_secs_f64() };
        let mut index = 1u64;
        while let Some(pictures) = stream.as_mut() {
            let Some(jpeg) = pictures.next_jpeg()? else { break; };
            if stop.load(Ordering::SeqCst) { return Ok(()); }
            let time = at + index as f64 / rate;
            index += 1;
            if time > duration { break; }
            // Wait for the clock to reach this frame; skip it if the clock already passed it.
            loop {
                if stop.load(Ordering::SeqCst) { return Ok(()); }
                let now = clock();
                if now + (0.25 / rate).min(0.004) >= time { break; }
                if began.elapsed().as_secs_f64() > duration - at + 1.0 { break; }
                thread::sleep(Duration::from_secs_f64((time - now).min(0.02)));
            }
            let now = clock();
            if now >= duration || began.elapsed().as_secs_f64() > duration - at + 1.0 { break; }
            if now >= blank { break; }
            // A late renderer used to discard every remaining frame while the
            // soundtrack continued. Resync from the master clock at a sustainable
            // display rate. The graph still evaluates the project at its own FPS.
            if now - time > 0.25 && duration - now > 0.25 {
                let Some(next) = reduced_rate(rate) else {
                    return Err("Live preview is falling behind. Use Preview settings → Prepare Exact preview.".into());
                };
                let _ = audio.0.send(AudioCmd::Rebuffer(Arc::clone(stop)));
                *position.lock().unwrap() = now;
                at = now;
                rate = next;
                continue 'render;
            }
            if now - time > 1.5 / rate { continue; }
            *position.lock().unwrap() = time;
            frames.show(jpeg, time, run_id);
        }
        drop(stream);
        // Keep publishing the audio clock even when the picture stream ends early.
        while !stop.load(Ordering::SeqCst) && began.elapsed().as_secs_f64() < duration - at + 1.0 {
            let now = clock();
            if now >= duration { break; }
            *position.lock().unwrap() = now;
            if now >= blank { frames.black(now, run_id); }
            thread::sleep(Duration::from_millis(16));
        }
        if !stop.load(Ordering::SeqCst) { *position.lock().unwrap() = duration; }
        return Ok(());
    }
}

fn reduced_rate(rate: f64) -> Option<f64> {
    (rate > 15.0).then_some((rate / 2.0).max(15.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_can_skip_pictures_only_after_the_last_visible_item() {
        let mut p = Project { song: Some("song.mp3".into()), song_duration: Some(180.0), ..Project::default() };
        assert_eq!(black_from(&p), 0.0);
        p.clips.push(serde_json::from_value(serde_json::json!({
            "path":"test.mp4", "name":"test", "source_start":0.0, "source_end":11.05,
            "fps":60, "width":1920, "height":1080, "has_audio":false
        })).unwrap());
        assert_eq!(black_from(&p), 11.05);
        p.song_duration = Some(10.0);
        assert!(black_from(&p).is_infinite());
        p.song_duration = Some(180.0);
        p.lyrics.push(serde_json::from_value(serde_json::json!({
            "text":"later", "start":28, "end":30
        })).unwrap());
        assert_eq!(black_from(&p), 30.0);
        p.show_lyrics = false;
        p.clips[0].timeline_start = Some(60.0);
        assert_eq!(black_from(&p), 71.05);
        p.video_effects.grain = 50.0;
        assert!(black_from(&p).is_infinite());
    }

    #[test]
    fn overloaded_playback_has_bounded_resync_attempts() {
        assert_eq!(reduced_rate(120.0), Some(60.0));
        assert_eq!(reduced_rate(24.0), Some(15.0));
        assert_eq!(reduced_rate(15.0), None);
    }

    #[test]
    fn preview_retains_1440p_and_fits_larger_or_vertical_viewports() {
        assert_eq!(fit_preview(2560,1440),(2560,1440));
        assert_eq!(fit_preview(2160,3840),(1440,2560));
        assert_eq!(fit_preview(2560,2560),(1440,1440));
        assert_eq!(fit_preview(3840,2160),(2560,1440));
    }
    #[test]
    fn audio_waits_for_the_mix_and_reuses_the_requested_start() {
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let worker = thread::spawn(move || Audio(tx).play_when_ready(1.25, &stop));
        for ready in [None, Some(true)] {
            let AudioCmd::Play { at, reply, .. } = rx.recv_timeout(Duration::from_secs(2)).unwrap() else { panic!() };
            assert_eq!(at, 1.25);
            reply.send(ready).unwrap();
        }
        assert!(worker.join().unwrap().unwrap());
    }

    #[test]
    fn pause_during_mix_prevents_a_late_start() {
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let worker = thread::spawn(move || Audio(tx).play_when_ready(2.0, &stop));
        let AudioCmd::Play { stop, reply, .. } = rx.recv_timeout(Duration::from_secs(2)).unwrap() else { panic!() };
        stop.store(true, Ordering::SeqCst);
        reply.send(None).unwrap();
        assert!(!worker.join().unwrap().unwrap());
        assert!(rx.try_recv().is_err());
    }
}
