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

/// The highest picture rate the stream asks for; the viewer rarely needs more.
const MAX_FPS: f64 = 30.0;

enum AudioCmd {
    Refresh(Project),
    Play { at: f64, stop: Arc<AtomicBool>, reply: Sender<Option<bool>> },
    Mute(bool),
    Volume(f32),
    Pause,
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
                    Ok(AudioCmd::Position(reply)) => { let _ = reply.send(audio.position()); }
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

pub struct Player {
    app: AppHandle,
    audio: Audio,
    next_id: AtomicU32,
    run: Arc<Mutex<Option<Run>>>,
}

impl Player {
    pub fn start(app: AppHandle) -> Self {
        Self { audio: Audio::start(app.clone()), app, next_id: AtomicU32::new(1), run: Arc::default() }
    }

    /// Call after every project change so the sound is ready by the time Play is pressed.
    pub fn set_project(&self, project: &Project) {
        let _ = self.audio.0.send(AudioCmd::Refresh(project.clone()));
    }

    /// Changes output volume without stopping the audio device's playback clock.
    pub fn set_muted(&self, muted: bool) {
        let _ = self.audio.0.send(AudioCmd::Mute(muted));
    }

    pub fn set_volume(&self, volume: f32) {
        let _ = self.audio.0.send(AudioCmd::Volume(volume));
    }

    pub fn play(&self, project: Project, frames: Arc<Frames>, at: f64, width: u32, height: u32, muted: bool, volume: f32) -> Result<Started, String> {
        let duration = project.duration();
        if duration <= 0.0 { return Err("The project has no timeline yet.".into()); }
        let mut slot = self.run.lock().unwrap();
        if let Some(run) = slot.take() { self.stop(run); }
        let at = if at >= duration - 0.05 { 0.0 } else { at.max(0.0) };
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
            let error = stream(&project, &frames, &audio, at, width, height, &stop, &position, run_id).err();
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
          stop: &Arc<AtomicBool>, position: &Mutex<f64>, run_id: u32) -> Result<(), String> {
    let rate = project.fps.clamp(1.0, MAX_FPS);
    let mut stream = preview::Stream::start(project, width.min(1920), height.min(1080), at, rate)?;
    let duration = project.duration();
    let first = stream.next_jpeg()?.ok_or("Could not render the first preview frame.")?;
    if stop.load(Ordering::SeqCst) { return Ok(()); }
    frames.show(first, at, run_id);
    let sound = audio.play_when_ready(at, stop)?;
    if stop.load(Ordering::SeqCst) { return Ok(()); }
    let began = Instant::now();
    let clock = || if sound { audio.position().unwrap_or(at + began.elapsed().as_secs_f64()) }
                   else { at + began.elapsed().as_secs_f64() };
    let mut index = 1u64;
    while let Some(jpeg) = stream.next_jpeg()? {
        if stop.load(Ordering::SeqCst) { return Ok(()); }
        let time = at + index as f64 / rate;
        index += 1;
        if time > duration { break; }
        // Wait for the clock to reach this frame; skip it if the clock already passed it.
        loop {
            if stop.load(Ordering::SeqCst) { return Ok(()); }
            let now = clock();
            if now + 0.004 >= time { break; }
            thread::sleep(Duration::from_secs_f64((time - now).min(0.02)));
        }
        if clock() - time > 1.5 / rate { continue; }
        *position.lock().unwrap() = time;
        frames.show(jpeg, time, run_id);
    }
    // Let the sound reach the end of the timeline before stopping.
    while !stop.load(Ordering::SeqCst) && clock() < duration - 0.02 && began.elapsed().as_secs_f64() < duration - at + 1.0 {
        *position.lock().unwrap() = clock().min(duration);
        thread::sleep(Duration::from_millis(20));
    }
    if !stop.load(Ordering::SeqCst) { *position.lock().unwrap() = duration; }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
