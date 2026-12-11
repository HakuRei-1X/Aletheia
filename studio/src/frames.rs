//! The preview worker: renders the newest requested time as a JPEG on its own
//! thread, keeps the latest picture for the `slenvy://frame` protocol, and
//! tells the page when one is ready. Older requests are dropped, so scrubbing
//! never queues up stale frames.
use serde::Serialize;
use sl_envy_engine::{model::Project, preview};
use std::{
    collections::VecDeque,
    sync::{Arc, Condvar, Mutex},
    thread,
    time::Instant,
};
use tauri::{AppHandle, Emitter};

const CACHE_FRAMES: usize = 64;
const CACHE_BYTES: usize = 24 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq)]
struct Request {
    at: f64,
    width: u32,
    height: u32,
}

#[derive(Default)]
struct FrameCache {
    entries: VecDeque<(Request, Arc<Vec<u8>>)>,
    bytes: usize,
}

impl FrameCache {
    fn get(&mut self, request: Request) -> Option<Arc<Vec<u8>>> {
        let index = self.entries.iter().position(|(key, _)| *key == request)?;
        let entry = self.entries.remove(index)?;
        let image = Arc::clone(&entry.1);
        self.entries.push_back(entry);
        Some(image)
    }

    fn insert(&mut self, request: Request, image: Arc<Vec<u8>>) {
        if image.len() > CACHE_BYTES { return; }
        if let Some(index) = self.entries.iter().position(|(key, _)| *key == request) {
            self.bytes -= self.entries.remove(index).unwrap().1.len();
        }
        while self.entries.len() >= CACHE_FRAMES || self.bytes + image.len() > CACHE_BYTES {
            self.bytes -= self.entries.pop_front().unwrap().1.len();
        }
        self.bytes += image.len();
        self.entries.push_back((request, image));
    }
}

#[derive(Default)]
struct Shared {
    project: Option<Arc<Project>>,
    /// Bumped whenever the project changes, so the same time renders again.
    revision: u64,
    wanted: Option<(Request, u64)>,
    next_request: u64,
    published_request: u64,
    cache: FrameCache,
    latest: Option<Arc<Vec<u8>>>,
    /// Numbers every picture the page hears about, from either source.
    shown: u64,
    playback: Option<u32>,
}

impl Shared {
    fn publish_still(&mut self, ticket: u64, image: Option<Arc<Vec<u8>>>) -> Option<u64> {
        if ticket < self.published_request { return None; }
        self.published_request = ticket;
        self.shown += 1;
        if let Some(image) = image { self.latest = Some(image); }
        Some(self.shown)
    }
}

/// What the page hears when a picture is ready (or failed).
#[derive(Clone, Serialize)]
struct FrameEvent {
    id: u64,
    at: f64,
    ms: u64,
    error: Option<String>,
    run_id: Option<u32>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    cached: bool,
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
        let _ = self.app.emit("frame", FrameEvent { id, at, ms: 0, error: None, run_id: Some(run_id), cached: false });
    }

    pub fn set_project(&self, project: Project) {
        let (lock, wake) = &*self.shared;
        let mut shared = lock.lock().unwrap();
        shared.project = Some(Arc::new(project));
        shared.revision += 1;
        shared.latest = None;
        shared.cache = FrameCache::default();
        shared.wanted = None;
        wake.notify_one();
    }

    pub fn request(&self, at: f64, width: u32, height: u32) {
        if !at.is_finite() || width < 2 || height < 2 { return; }
        let (lock, wake) = &*self.shared;
        let mut shared = lock.lock().unwrap();
        if shared.playback.is_some() { return; }
        let request = Request { at, width: width & !1, height: height & !1 };
        shared.next_request += 1;
        let ticket = shared.next_request;
        if let Some(image) = shared.cache.get(request) {
            shared.wanted = None;
            let id = shared.publish_still(ticket, Some(image)).expect("latest request is publishable");
            drop(shared);
            self.news.notify_all();
            let _ = self.app.emit("frame", FrameEvent { id, at, ms: 0, error: None, run_id: None, cached: true });
        } else {
            shared.wanted = Some((request, ticket));
            wake.notify_one();
        }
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
    loop {
        let (request, ticket, project, revision) = {
            let mut state = lock.lock().unwrap();
            loop {
                match (state.wanted, state.project.clone()) {
                    (Some((request, ticket)), Some(project)) => {
                        state.wanted = None;
                        break (request, ticket, project, state.revision);
                    }
                    _ => state = wake.wait(state).unwrap(),
                }
            }
        };
        let began = Instant::now();
        let result = preview::still_jpeg(&project, request.width, request.height, request.at);
        let (id, error) = {
            let mut state = lock.lock().unwrap();
            if state.revision != revision { continue; }
            let (image, error) = match result {
                Ok(jpeg) => {
                    let image = Arc::new(jpeg);
                    state.cache.insert(request, Arc::clone(&image));
                    (Some(image), None)
                }
                Err(error) => (None, Some(error)),
            };
            let Some(id) = state.publish_still(ticket, image) else { continue; };
            (id, error)
        };
        news.notify_all();
        let _ = app.emit("frame", FrameEvent { id, at: request.at, ms: began.elapsed().as_millis() as u64, error, run_id: None, cached: false });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(at: f64) -> Request { Request { at, width: 640, height: 360 } }
    fn bytes(value: u8) -> Arc<Vec<u8>> { Arc::new(vec![value]) }

    #[test]
    fn cache_evicts_the_oldest_unused_frame_and_separates_sizes() {
        let mut cache = FrameCache::default();
        for time in 0..CACHE_FRAMES {
            cache.insert(frame(time as f64), bytes(1));
        }
        assert!(cache.get(frame(0.0)).is_some());
        cache.insert(frame(CACHE_FRAMES as f64), bytes(2));
        assert!(cache.get(frame(0.0)).is_some());
        assert!(cache.get(frame(1.0)).is_none());
        assert!(cache.get(Request { width: 320, ..frame(0.0) }).is_none());
        assert_eq!(cache.entries.len(), CACHE_FRAMES);
    }

    #[test]
    fn an_older_render_cannot_replace_a_newer_cache_hit() {
        let mut shared = Shared::default();
        assert_eq!(shared.publish_still(2, Some(bytes(9))), Some(1));
        assert_eq!(shared.publish_still(1, Some(bytes(2))), None);
        assert_eq!(shared.latest.unwrap()[0], 9);
    }
}
