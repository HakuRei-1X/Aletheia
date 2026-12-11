//! The preview worker: renders the newest requested time as a JPEG on its own
//! thread, keeps the latest picture for the `slenvy://frame` protocol, and
//! tells the page when one is ready. Older requests are dropped, so scrubbing
//! never queues up stale frames.
use serde::Serialize;
use sl_envy_engine::{model::Project, preview};
use std::{
    sync::{Arc, Condvar, Mutex},
    thread,
    time::Instant,
};
use tauri::{AppHandle, Emitter};

#[derive(Clone, Copy, PartialEq)]
struct Request {
    at: f64,
    width: u32,
    height: u32,
}

#[derive(Default)]
struct Shared {
    project: Option<Arc<Project>>,
    /// Bumped whenever the project changes, so the same time renders again.
    revision: u64,
    wanted: Option<Request>,
    latest: Option<Arc<Vec<u8>>>,
    /// Numbers every picture the page hears about, from either source.
    shown: u64,
    playback: Option<u32>,
}

/// What the page hears when a picture is ready (or failed).
#[derive(Clone, Serialize)]
struct FrameEvent {
    id: u64,
    at: f64,
    ms: u64,
    error: Option<String>,
    run_id: Option<u32>,
}

pub struct Frames {
    app: AppHandle,
    shared: Arc<(Mutex<Shared>, Condvar)>,
    /// Woken whenever a new picture is kept, for the MJPEG stream.
    news: Arc<Condvar>,
}

impl Frames {
    pub fn start(app: AppHandle) -> Self {
        let shared = Arc::new((Mutex::new(Shared::default()), Condvar::new()));
        let worker = Arc::clone(&shared);
        let news = Arc::new(Condvar::new());
        let notify = Arc::clone(&news);
        let handle = app.clone();
        thread::Builder::new()
            .name("studio-preview".into())
            .spawn(move || run(handle, worker, notify))
            .expect("start the preview worker");
        Self { app, shared, news }
    }

    pub fn start_playback(&self, run_id: u32) {
        let mut shared = self.shared.0.lock().unwrap();
        shared.playback = Some(run_id);
        // Invalidate a still already rendering before playback began.
        shared.revision += 1;
        shared.wanted = None;
    }

    pub fn stop_playback(&self, run_id: u32) {
        let mut shared = self.shared.0.lock().unwrap();
        if shared.playback == Some(run_id) { shared.playback = None; }
    }

    /// Shows a picture from the current playback right away.
    pub fn show(&self, jpeg: Vec<u8>, at: f64, run_id: u32) {
        let id = {
            let mut shared = self.shared.0.lock().unwrap();
            if shared.playback != Some(run_id) { return; }
            shared.latest = Some(Arc::new(jpeg));
            shared.shown += 1;
            shared.shown
        };
        self.news.notify_all();
        // The page only needs the time from playback pictures; the stream
        // carries the picture itself.
        let _ = self.app.emit("frame", FrameEvent { id, at, ms: 0, error: None, run_id: Some(run_id) });
    }

    pub fn set_project(&self, project: Project) {
        let (lock, wake) = &*self.shared;
        let mut shared = lock.lock().unwrap();
        shared.project = Some(Arc::new(project));
        shared.revision += 1;
        shared.latest = None;
        wake.notify_one();
    }

    pub fn request(&self, at: f64, width: u32, height: u32) {
        let (lock, wake) = &*self.shared;
        let mut shared = lock.lock().unwrap();
        if shared.playback.is_some() { return; }
        shared.wanted = Some(Request { at, width, height });
        wake.notify_one();
    }

    pub fn latest(&self) -> Option<Arc<Vec<u8>>> {
        self.shared.0.lock().unwrap().latest.clone()
    }

    /// Waits (up to `wait`) for a picture newer than `after`.
    pub fn newer(&self, after: u64, wait: std::time::Duration) -> Option<(u64, Arc<Vec<u8>>)> {
        let state = self.shared.0.lock().unwrap();
        let (state, _) = self.news.wait_timeout_while(state, wait, |s| s.shown <= after || s.latest.is_none()).unwrap();
        (state.shown > after).then(|| state.latest.clone().map(|l| (state.shown, l))).flatten()
    }
}

fn run(app: AppHandle, shared: Arc<(Mutex<Shared>, Condvar)>, news: Arc<Condvar>) {
    let (lock, wake) = &*shared;
    let mut done: Option<(Request, u64)> = None;
    loop {
        let (request, project, revision) = {
            let mut state = lock.lock().unwrap();
            loop {
                let pending = state.wanted.filter(|r| done != Some((*r, state.revision)));
                match (pending, &state.project) {
                    (Some(request), Some(project)) => break (request, Arc::clone(project), state.revision),
                    _ => state = wake.wait(state).unwrap(),
                }
            }
        };
        let began = Instant::now();
        let result = preview::still_jpeg(&project, request.width, request.height, request.at);
        done = Some((request, revision));
        let (id, error) = {
            let mut state = lock.lock().unwrap();
            if state.revision != revision { continue; }
            state.shown += 1;
            match result {
                Ok(jpeg) => { state.latest = Some(Arc::new(jpeg)); (state.shown, None) }
                Err(error) => (state.shown, Some(error)),
            }
        };
        news.notify_all();
        let _ = app.emit("frame", FrameEvent { id, at: request.at, ms: began.elapsed().as_millis() as u64, error, run_id: None });
    }
}
