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
    draft: bool,
}

#[derive(Clone)]
struct Picture {
    jpeg: Arc<Vec<u8>>,
    native_draft: bool,
}

#[derive(Default)]
struct FrameCache {
    entries: VecDeque<(Request, Picture)>,
    bytes: usize,
}

impl FrameCache {
    fn get(&mut self, request: Request) -> Option<Picture> {
        let index = self.entries.iter().position(|(key, _)| same_picture(*key, request))?;
        let entry = self.entries.remove(index)?;
        let image = entry.1.clone();
        self.entries.push_back(entry);
        Some(image)
    }

    fn insert(&mut self, request: Request, image: Picture) {
        let bytes = image.jpeg.len();
        if bytes > CACHE_BYTES { return; }
        if let Some(index) = self.entries.iter().position(|(key, _)| same_picture(*key, request)) {
            self.bytes -= self.entries.remove(index).unwrap().1.jpeg.len();
        }
        while self.entries.len() >= CACHE_FRAMES || self.bytes + bytes > CACHE_BYTES {
            self.bytes -= self.entries.pop_front().unwrap().1.jpeg.len();
        }
        self.bytes += bytes;
        self.entries.push_back((request, image));
    }
}

// The viewer snaps scrubbing to project ticks. Predict at most one
// adjacent tick and only after a short forward move, never on a random seek.
fn predict(prev:Request, now:Request, fps:f64)->Option<Request>{
    if !now.draft || !prev.draft || now.width!=prev.width || now.height!=prev.height
        || now.width.max(now.height)>640 || !(1.0..=240.0).contains(&fps) {return None;}
    let tick=now.at*fps;
    let delta=(now.at-prev.at)*fps;
    if (tick-tick.round()).abs()>1e-7 || !(0.99..=4.01).contains(&delta) {return None;}
    Some(Request{at:(tick.round()+1.)/fps,..now})
}

fn same_picture(a:Request,b:Request)->bool{
    a==b || (a.draft && b.draft && a.width==b.width && a.height==b.height && (a.at-b.at).abs()<1e-10)
}

#[derive(Default)]
struct Shared {
    project: Option<Arc<Project>>,
    /// Bumped whenever the project changes, so the same time renders again.
    revision: u64,
    reader_epoch: u64,
    wanted: Option<(Request, u64)>,
    last_scrub: Option<(Request,u64)>,
    ahead: Option<(Request,Request,u64)>,
    next_request: u64,
    last_exact: u64,
    published_request: u64,
    cache: FrameCache,
    latest: Option<Arc<Vec<u8>>>,
    /// Numbers every picture the page hears about, from either source.
    shown: u64,
    playback: Option<u32>,
    black_from: f64,
}

impl Shared {
    fn retire_readers(&mut self) {
        self.last_scrub=None;
        self.ahead=None;
        self.reader_epoch += 1;
        self.revision += 1;
        self.wanted = None;
    }

    // Both workers share a single newest request. A slow Exact render
    // must never hold the native scrub reader or replace a newer draft.
    fn take_request(&mut self, draft: bool) -> Option<(Request, u64)> {
        if self.wanted?.0.draft != draft { return None; }
        self.wanted.take()
    }

    // Any newer request, draft or settled, makes a render stale, so an
    // FFmpeg scrub render stops instead of publishing an old time.
    fn superseded(&self, ticket: u64, revision: u64) -> bool {
        self.revision != revision || self.published_request > ticket || self.next_request > ticket
    }

    // The native scrub reader decodes forward in tens of milliseconds and is
    // not restarted by every newer scrub position, so continuous scrubbing
    // keeps painting. Only a settled request or a newer picture stops it.
    fn native_superseded(&self, request: Request, ticket: u64, revision: u64) -> bool {
        if !request.draft { return self.superseded(ticket, revision); }
        self.revision != revision || self.published_request > ticket || self.last_exact > ticket
    }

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
    black: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    cached: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    native_draft: bool,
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
        let news = Arc::new(Condvar::new());
        for (name, draft) in [("studio-preview", false), ("studio-scrub", true)] {
            let worker = Arc::clone(&shared);
            let notify = Arc::clone(&news);
            let handle = app.clone();
            thread::Builder::new()
                .name(name.into())
                .spawn(move || run(handle, worker, notify, draft))
                .expect("start the preview worker");
        }
        Self { app, shared, news }
    }

    // WebView2 owns the source stream while playing a continuous movie.
    // Release decoder surfaces on their owning worker threads and invalidate
    // pending stills, including an FFmpeg render from before Play was pressed.
    pub fn begin_movie(&self) {
        let mut shared = self.shared.0.lock().unwrap();
        shared.retire_readers();
        self.shared.1.notify_all();
    }

    pub fn start_playback(&self, run_id: u32) {
        let mut shared = self.shared.0.lock().unwrap();
        shared.playback = Some(run_id);
        shared.retire_readers();
        self.shared.1.notify_all();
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
        let _ = self.app.emit("frame", FrameEvent { black: false, id, at, ms: 0, error: None, run_id: Some(run_id), cached: false, native_draft: false });
    }

    /// The monitor already has a black background. No JPEG or decoder needed.
    pub fn black(&self, at: f64, run_id: u32) {
        let id = {
            let mut shared = self.shared.0.lock().unwrap();
            if shared.playback != Some(run_id) { return; }
            shared.latest = None;
            shared.shown += 1;
            shared.shown
        };
        let _ = self.app.emit("frame", FrameEvent { black: true, id, at, ms: 0, error: None,
            run_id: Some(run_id), cached: false, native_draft: false });
    }

    // Includes a Céline draft while its preview is active.
    pub fn viewer_project(&self) -> Option<Arc<Project>> {
        self.shared.0.lock().unwrap().project.clone()
    }

    pub fn set_project(&self, mut project: Project) {
        sl_envy_engine::render::coalesce_cuts(&mut project);
        // Read clip start frames and FFmpeg's options off the preview path, once per file.
        let project = Arc::new(project);
        let warm = Arc::downgrade(&project);
        let (lock, wake) = &*self.shared;
        let mut shared = lock.lock().unwrap();
        shared.black_from = crate::player::black_from(&project);
        shared.project = Some(project);
        shared.revision += 1;
        shared.latest = None;
        shared.cache = FrameCache::default();
        shared.last_scrub=None;
        shared.ahead=None;
        shared.wanted = None;
        wake.notify_all();
        drop(shared);
        let _ = thread::Builder::new().name("preview-warm-up".into()).spawn(move || {
            // Let a rapid series of edits settle. Never queue full decodes for
            // superseded projects behind the warm-up lock.
            thread::sleep(std::time::Duration::from_millis(150));
            if let Some(project) = warm.upgrade() {
                preview::warm_up_until(&project, || warm.strong_count() <= 1);
            }
        });
    }

    pub fn request(&self, at: f64, width: u32, height: u32, draft: bool) {
        if !at.is_finite() || width < 2 || height < 2 { return; }
        let (lock, wake) = &*self.shared;
        let mut shared = lock.lock().unwrap();
        if shared.playback.is_some() { return; }
        let request = Request { at, width: width & !1, height: height & !1, draft };
        shared.next_request += 1;
        let ticket = shared.next_request;
        if !draft { shared.last_exact = ticket; }
        #[cfg(windows)]
        if draft {
            shared.ahead = shared.last_scrub.and_then(|(prev,_)| {
                let next=predict(prev,request,shared.project.as_ref()?.fps)?;
                (!shared.cache.entries.iter().any(|(k,_)| same_picture(*k,next))).then_some((request,next,ticket))
            });
            shared.last_scrub=Some((request,ticket));
        }
        if shared.project.is_some() && at >= shared.black_from {
            shared.wanted = None;
            shared.ahead = None;
            shared.latest = None;
            let id = shared.publish_still(ticket, None).expect("latest request is publishable");
            drop(shared);
            let _ = self.app.emit("frame", FrameEvent { black: true, id, at, ms: 0, error: None,
                run_id: None, cached: false, native_draft: false });
        } else if let Some(image) = shared.cache.get(request) {
            shared.wanted = None;
            let id = shared.publish_still(ticket, Some(image.jpeg)).expect("latest request is publishable");
            drop(shared);
            if draft {wake.notify_all();}
            self.news.notify_all();
            let _ = self.app.emit("frame", FrameEvent { black: false, id, at, ms: 0, error: None, run_id: None, cached: true, native_draft: image.native_draft });
        } else {
            shared.wanted = Some((request, ticket));
            wake.notify_all();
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

fn run(app: AppHandle, shared: Arc<(Mutex<Shared>, Condvar)>, news: Arc<Condvar>, draft: bool) {
    let (lock, wake) = &*shared;
    #[cfg(windows)]
    let mut native = crate::native_draft::NativeDraft::default();
    #[cfg(windows)]
    let mut reader_epoch = 0;
    loop {
        let (request, ticket, project, revision) = {
            let mut state = lock.lock().unwrap();
            loop {
                #[cfg(windows)]
                if reader_epoch != state.reader_epoch {
                    reader_epoch = state.reader_epoch;
                    drop(state);
                    native = Default::default();
                    state = lock.lock().unwrap();
                    continue;
                }
                // Run only on the existing draft thread. A speculative picture
                // never publishes a frame or starts an FFmpeg fallback.
                #[cfg(windows)]
                if draft && !state.wanted.is_some_and(|(r,_)|r.draft) {
                    if let (Some((from,next,ticket)),Some(project))=(state.ahead.take(),state.project.clone()) {
                        let revision=state.revision;
                        drop(state);
                        let obsolete=|s:&Shared| s.revision!=revision || s.last_scrub!=Some((from,ticket));
                        let same_source=preview::native_draft_source(&project,from.at)
                            .zip(preview::native_draft_source(&project,next.at))
                            .is_some_and(|((a,t),(b,u))|std::ptr::eq(a,b) && u>=t && u-t<=0.28);
                        let image=if same_source {
                            native.jpeg(&project,next.at,next.width,next.height,true,||obsolete(&lock.lock().unwrap()))
                        } else {None};
                        state=lock.lock().unwrap();
                        if !obsolete(&state) {
                            if let Some(bytes)=image {
                                state.cache.insert(next,Picture{jpeg:Arc::new(bytes),native_draft:true});
                            }
                        }
                        continue;
                    }
                }
                match (state.take_request(draft), state.project.clone()) {
                    (Some((request, ticket)), Some(project)) => {
                        break (request, ticket, project, state.revision);
                    }
                    _ => state = wake.wait(state).unwrap(),
                }
            }
        };
        let began = Instant::now();
        let superseded = |state: &Shared| state.superseded(ticket, revision);
        let native_superseded = |state: &Shared| state.native_superseded(request, ticket, revision);
        #[cfg(windows)]
        let native_jpeg = native.jpeg(&project, request.at, request.width, request.height, request.draft, || native_superseded(&lock.lock().unwrap()));
        #[cfg(not(windows))]
        let native_jpeg: Option<Vec<u8>> = None;
        let from_native = native_jpeg.is_some();
        let stale = |state: &Shared| if from_native { native_superseded(state) } else { superseded(state) };
        if stale(&lock.lock().unwrap()) { continue; }
        let native_draft = request.draft && native_jpeg.is_some();
        let result = native_jpeg.map_or_else(|| if request.draft {
            preview::draft_jpeg_until(&project, request.width, request.height, request.at, || superseded(&lock.lock().unwrap()))
        } else {
            preview::still_jpeg_until(&project, request.width, request.height, request.at, || superseded(&lock.lock().unwrap()))
        }, Ok);
        let (id, error) = {
            let mut state = lock.lock().unwrap();
            if stale(&state) { continue; }
            let (image, error) = match result {
                Ok(jpeg) => {
                    let image = Arc::new(jpeg);
                    state.cache.insert(request, Picture { jpeg: Arc::clone(&image), native_draft });
                    (Some(image), None)
                }
                Err(error) => (None, Some(error)),
            };
            let Some(id) = state.publish_still(ticket, image) else { continue; };
            (id, error)
        };
        news.notify_all();
        let _ = app.emit("frame", FrameEvent { black: false, id, at: request.at, ms: began.elapsed().as_millis() as u64, error, run_id: None, cached: false, native_draft });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(at: f64) -> Request { Request { at, width: 640, height: 360, draft: false } }
    fn bytes(value: u8) -> Arc<Vec<u8>> { Arc::new(vec![value]) }
    fn picture(value: u8) -> Picture { Picture { jpeg: bytes(value), native_draft: false } }

    #[test]
    fn cache_evicts_the_oldest_unused_frame_and_separates_sizes() {
        let mut cache = FrameCache::default();
        for time in 0..CACHE_FRAMES {
            cache.insert(frame(time as f64), picture(1));
        }
        assert!(cache.get(frame(0.0)).is_some());
        cache.insert(frame(CACHE_FRAMES as f64), picture(2));
        assert!(cache.get(frame(0.0)).is_some());
        assert!(cache.get(frame(1.0)).is_none());
        assert!(cache.get(Request { width: 320, ..frame(0.0) }).is_none());
        assert_eq!(cache.entries.len(), CACHE_FRAMES);
    }

    #[test]
    fn lookahead_is_bounded_to_forward_scrubs_and_dies_on_playback(){
        let scrub=|at| Request{draft:true,width:640,height:360,..frame(at)};
        let next=predict(scrub(1.),scrub(1.+1./30.),30.).unwrap();
        assert!(same_picture(next,scrub(32./30.)));
        assert!(!same_picture(next,Request{draft:false,..next}));
        assert!(!same_picture(next,scrub(next.at+0.001)));
        assert!(predict(next,scrub(1.),30.).is_none());
        assert!(predict(next,scrub(9.),30.).is_none());
        assert!(predict(next,scrub(1.11),30.).is_none());
        let mut s=Shared{last_scrub:Some((next,2)),ahead:Some((scrub(1.),next,2)),..Default::default()};
        s.retire_readers();
        assert!(s.ahead.is_none() && s.last_scrub.is_none());
    }

    #[test]
    fn settled_frames_have_their_own_cache_entries() {
        let mut cache = FrameCache::default();
        let draft = Request { draft: true, ..frame(1.0) };
        cache.insert(draft, Picture { jpeg: bytes(7), native_draft: true });
        assert!(cache.get(frame(1.0)).is_none());
        cache.insert(frame(1.0), picture(9));
        assert_eq!(cache.get(draft).unwrap().jpeg[0], 7);
        assert!(!cache.get(frame(1.0)).unwrap().native_draft);
    }

    #[test]
    fn starting_movie_supersedes_stills_without_changing_the_project() {
        let mut s=Shared::default();
        let request=frame(1.0);
        s.wanted=Some((request,1));
        s.retire_readers();
        assert!(s.wanted.is_none() && s.superseded(1,0) && s.native_superseded(request,1,0));
        assert_eq!(s.reader_epoch,1);
    }

    #[test]
    fn scrub_does_not_queue_behind_a_settled_render() {
        let mut state = Shared::default();
        let still = frame(2.0);
        let draft = Request { draft:true, ..frame(3.0) };
        state.next_request = 1;
        state.wanted = Some((still, 1));
        assert!(state.take_request(true).is_none());
        assert_eq!(state.take_request(false).unwrap().1, 1);
        state.next_request = 2;
        state.wanted = Some((draft, 2));
        assert_eq!(state.take_request(true).unwrap().1, 2);
        assert!(state.superseded(1, 0));
        assert!(!state.superseded(2, 0));
        assert!(!state.native_superseded(draft, 2, 0));
        state.next_request = 3;
        state.last_exact = 3;
        assert!(state.superseded(2, 0));
        assert!(state.native_superseded(draft, 2, 0));
        state.revision += 1;
        assert!(state.superseded(3, 0));
        assert!(state.native_superseded(still, 3, 0));
    }

    #[test]
    fn a_newer_scrub_supersedes_an_ffmpeg_scrub_render() {
        let mut state = Shared::default();
        let draft = |at| Request { draft: true, ..frame(at) };
        // Scrub to 1 s; the draft worker takes it and falls back to FFmpeg.
        state.next_request = 1;
        state.wanted = Some((draft(1.0), 1));
        let (request, ticket) = state.take_request(true).unwrap();
        assert!(!state.superseded(ticket, 0));
        // The user keeps scrubbing to 2 s: the FFmpeg render is now stale.
        state.next_request = 2;
        state.wanted = Some((draft(2.0), 2));
        assert!(state.superseded(ticket, 0), "a newer draft must supersede an FFmpeg draft render");
        // The fast native reader keeps painting during a continuous scrub...
        assert!(!state.native_superseded(request, ticket, 0));
        // ...until a settled request or a newer picture arrives.
        state.last_exact = 3;
        state.next_request = 3;
        assert!(state.native_superseded(request, ticket, 0));
        let mut published = Shared { next_request: 2, published_request: 2, ..Default::default() };
        assert!(published.native_superseded(request, 1, 0));
        assert!(published.publish_still(1, Some(bytes(1))).is_none());
        // A newer settled request supersedes a scrub render as before.
        let exact_after = Shared { next_request: 2, last_exact: 2, ..Default::default() };
        assert!(exact_after.superseded(1, 0) && exact_after.native_superseded(request, 1, 0));
    }

    #[test]
    fn an_older_render_cannot_replace_a_newer_cache_hit() {
        let mut shared = Shared::default();
        assert_eq!(shared.publish_still(2, Some(bytes(9))), Some(1));
        assert_eq!(shared.publish_still(1, Some(bytes(2))), None);
        assert_eq!(shared.latest.unwrap()[0], 9);
    }
}
