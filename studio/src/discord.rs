//! Discord Rich Presence over Discord's local named pipe (no extra crates).
//! Shows the Aletheia icon, what the editor is doing, a fun note and how long
//! the session has run. Never sends project names, paths or media.
use std::io::{self, Read, Write};
use std::sync::{mpsc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Discord application ID. Override with the ALETHEIA_DISCORD_ID environment variable.
const APP_ID: &str = "1582399347495149658";
/// The large icon. Discord shows nothing for an art-asset key the application hasn't uploaded
/// (the "aletheia" key was never uploaded), but it fetches and proxies a public image link, so
/// this points at the icon in the public repository, pinned to a release tag so it can't move.
const ICON: &str = "https://raw.githubusercontent.com/HakuRei-1X/Aletheia/v1.0.6/studio/icons/icon.png";
const IO_TIMEOUT: Duration = Duration::from_secs(2);
const ROTATE_INTERVAL: Duration = Duration::from_secs(150);
const RECONNECT_INTERVAL: Duration = Duration::from_secs(10);
const MAX_REPLY_BYTES: usize = 1 << 16;

static TX: OnceLock<mpsc::Sender<Event>> = OnceLock::new();

#[derive(Debug, Clone, PartialEq, Eq)]
enum Event {
    Activity(String),
    Prefs { enabled: bool, reset_timer: bool },
    Tick,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    None,
    Send,
    Clear,
}

fn canonical_kind(kind: &str) -> &'static str {
    match kind {
        "playing" => "playing",
        "lyrics" => "lyrics",
        "celine" => "celine",
        "exporting" => "exporting",
        "inspector" => "inspector",
        "editing" => "editing",
        _ => "idle",
    }
}

fn notes(kind: &str) -> (&'static str, &'static [&'static str]) {
    match canonical_kind(kind) {
        "playing" => ("Watching the cut back", &["Vibing to the rough cut", "Checking if the drop lands", "Pressing play for the 40th time"]),
        "lyrics" => ("Syncing lyrics", &["Teaching the words to dance", "Chasing syllables", "Karaoke, but make it frames"]),
        "celine" => ("Chatting with Céline", &["Asking Céline for drafts", "Letting Céline cook (drafts first)", "Pair-editing with a very polite assistant"]),
        "exporting" => ("Exporting a video", &["Rendering, snacks recommended", "Frames go brrr", "Cooking the final cut"]),
        "inspector" => ("Fine-tuning a clip", &["Nudging pixels with intent", "Tweaking one more slider", "Sliders, sliders everywhere"]),
        "editing" => ("Editing a video", &["Scribbling in my sandbox", "Doodling on the timeline", "Rearranging clips like furniture", "Cutting things at suspicious moments"]),
        _ => ("Idle in the editor", &["Staring at an empty timeline", "Scribbling in my sandbox", "Plotting the next edit"]),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PresenceState {
    enabled: bool,
    reset_timer: bool,
    kind: &'static str,
    turn: usize,
    started: u64,
}

impl PresenceState {
    fn new(enabled: bool, reset_timer: bool, started: u64) -> Self {
        Self { enabled, reset_timer, kind: "idle", turn: 0, started }
    }

    fn current_note(&self) -> (&'static str, &'static str) {
        let (details, lines) = notes(self.kind);
        (details, lines[self.turn % lines.len()])
    }

    fn activity_payload(&self, nonce_time: u64, pid: u32) -> serde_json::Value {
        let (details, state) = self.current_note();
        serde_json::json!({
            "cmd": "SET_ACTIVITY",
            "nonce": format!("{nonce_time}-{}", self.turn),
            "args": { "pid": pid, "activity": {
                "details": details,
                "state": state,
                "timestamps": { "start": self.started },
                "assets": { "large_image": ICON, "large_text": "Aletheia" },
            } },
        })
    }

    fn clear_payload(nonce_time: u64, pid: u32) -> serde_json::Value {
        serde_json::json!({
            "cmd": "SET_ACTIVITY",
            "nonce": format!("{nonce_time}-clear"),
            "args": { "pid": pid, "activity": serde_json::Value::Null },
        })
    }

    fn apply(&mut self, event: Event, connected: bool, now: u64) -> Action {
        match event {
            Event::Activity(raw) => {
                let next = canonical_kind(&raw);
                let changed = next != self.kind;
                if changed {
                    self.kind = next;
                    self.turn = self.turn.wrapping_add(1);
                    if self.reset_timer {
                        self.started = now;
                    }
                }
                if self.enabled && (changed || !connected) { Action::Send } else { Action::None }
            }
            Event::Prefs { enabled, reset_timer } => {
                let was_enabled = self.enabled;
                self.enabled = enabled;
                self.reset_timer = reset_timer;
                if was_enabled && !enabled {
                    Action::Clear
                } else if !was_enabled && enabled {
                    self.started = now;
                    Action::Send
                } else {
                    Action::None
                }
            }
            Event::Tick => {
                if !self.enabled {
                    return Action::None;
                }
                if connected {
                    self.turn = self.turn.wrapping_add(1);
                }
                Action::Send
            }
        }
    }
}

fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

fn encode_frame(op: u32, body: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend(op.to_le_bytes());
    out.extend((body.len() as u32).to_le_bytes());
    out.extend(body.as_bytes());
    out
}

fn decode_header(head: [u8; 8]) -> io::Result<(u32, usize)> {
    let op = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
    let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
    if len > MAX_REPLY_BYTES {
        return Err(io::Error::other("oversized Discord reply"));
    }
    Ok((op, len))
}

trait Transport {
    fn write_frame(&mut self, op: u32, body: &str) -> io::Result<()>;
    fn read_frame(&mut self, timeout: Duration) -> io::Result<(u32, Vec<u8>)>;
}

struct PipeTransport(std::fs::File);

#[cfg(windows)]
fn open_pipe() -> Option<PipeTransport> {
    (0..10).find_map(|i| {
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(format!(r"\\.\pipe\discord-ipc-{i}"))
            .ok()
            .map(PipeTransport)
    })
}

#[cfg(not(windows))]
fn open_pipe() -> Option<PipeTransport> { None }

#[cfg(windows)]
fn read_exact_timeout(pipe: &mut std::fs::File, buf: &mut [u8], timeout: Duration) -> io::Result<()> {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    use std::time::Instant;

    extern "system" {
        fn PeekNamedPipe(
            hNamedPipe: *mut c_void,
            lpBuffer: *mut c_void,
            nBufferSize: u32,
            lpBytesRead: *mut u32,
            lpTotalBytesAvail: *mut u32,
            lpBytesLeftThisMessage: *mut u32,
        ) -> i32;
    }

    let deadline = Instant::now() + timeout;
    let mut offset = 0;
    while offset < buf.len() {
        let mut avail: u32 = 0;
        // PeekNamedPipe never blocks: it reports available bytes or immediately
        // returns 0 (e.g. ERROR_BROKEN_PIPE) if Discord closed or restarted.
        let ok = unsafe {
            PeekNamedPipe(
                pipe.as_raw_handle(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut avail,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        if avail > 0 {
            let chunk = (buf.len() - offset).min(avail as usize);
            let read = pipe.read(&mut buf[offset..offset + chunk])?;
            if read == 0 {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "Discord pipe closed"));
            }
            offset += read;
        } else {
            if Instant::now() >= deadline {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "Discord pipe read timed out"));
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn read_exact_timeout(pipe: &mut std::fs::File, buf: &mut [u8], _timeout: Duration) -> io::Result<()> {
    pipe.read_exact(buf)
}

impl Transport for PipeTransport {
    fn write_frame(&mut self, op: u32, body: &str) -> io::Result<()> {
        self.0.write_all(&encode_frame(op, body))
    }

    fn read_frame(&mut self, timeout: Duration) -> io::Result<(u32, Vec<u8>)> {
        let mut head = [0u8; 8];
        read_exact_timeout(&mut self.0, &mut head, timeout)?;
        let (op, len) = decode_header(head)?;
        let mut body = vec![0u8; len];
        read_exact_timeout(&mut self.0, &mut body, timeout)?;
        Ok((op, body))
    }
}

fn handshake<T: Transport>(mut pipe: T, id: &str) -> Option<T> {
    pipe.write_frame(0, &serde_json::json!({ "v": 1, "client_id": id }).to_string()).ok()?;
    // Opcode 2 is Discord closing the connection (for example a bad client id).
    if pipe.read_frame(IO_TIMEOUT).ok()?.0 == 2 { return None; }
    Some(pipe)
}

fn connect(id: &str) -> Option<PipeTransport> {
    handshake(open_pipe()?, id)
}

fn send_activity<T: Transport>(pipe: &mut T, state: &PresenceState, nonce_time: u64, pid: u32) -> io::Result<()> {
    let payload = state.activity_payload(nonce_time, pid);
    pipe.write_frame(1, &payload.to_string())?;
    let (op, _) = pipe.read_frame(IO_TIMEOUT)?;
    if op == 2 {
        return Err(io::Error::new(io::ErrorKind::ConnectionReset, "Discord closed IPC"));
    }
    Ok(())
}

fn clear_activity<T: Transport>(pipe: &mut T, nonce_time: u64, pid: u32) -> io::Result<()> {
    let payload = PresenceState::clear_payload(nonce_time, pid);
    pipe.write_frame(1, &payload.to_string())?;
    let _ = pipe.read_frame(Duration::from_millis(500));
    Ok(())
}

fn step<T: Transport>(
    state: &mut PresenceState,
    pipe: &mut Option<T>,
    event: Event,
    now: u64,
    pid: u32,
    mut connect_fn: impl FnMut() -> Option<T>,
) {
    match state.apply(event, pipe.is_some(), now) {
        Action::None => {}
        Action::Clear => {
            if let Some(p) = pipe.as_mut() {
                let _ = clear_activity(p, now, pid);
            }
            *pipe = None;
        }
        Action::Send => {
            if pipe.is_none() {
                *pipe = connect_fn();
            }
            if let Some(p) = pipe.as_mut() {
                if send_activity(p, state, now, pid).is_err() {
                    *pipe = None;
                    // If Discord restarted, reconnect immediately instead of waiting a full tick.
                    if let Some(mut fresh) = connect_fn() {
                        if send_activity(&mut fresh, state, now, pid).is_ok() {
                            *pipe = Some(fresh);
                        }
                    }
                }
            }
        }
    }
}

/// Starts the presence thread. Silent if Discord isn't running or disabled in preferences.
pub fn start() {
    let id = std::env::var("ALETHEIA_DISCORD_ID").unwrap_or_else(|_| APP_ID.to_string());
    if id.is_empty() || id.starts_with("PASTE") { return; }
    let initial = crate::speech::prefs();
    let (tx, rx) = mpsc::channel::<Event>();
    let _ = TX.set(tx);
    std::thread::spawn(move || {
        let pid = std::process::id();
        let mut state = PresenceState::new(initial.discord_presence, initial.discord_reset_timer, now());
        let mut pipe: Option<PipeTransport> = None;
        loop {
            let wait = if !state.enabled {
                None
            } else if pipe.is_some() {
                Some(ROTATE_INTERVAL)
            } else {
                Some(RECONNECT_INTERVAL)
            };
            let event = match wait {
                None => match rx.recv() {
                    Ok(event) => event,
                    Err(_) => return,
                },
                Some(timeout) => match rx.recv_timeout(timeout) {
                    Ok(event) => event,
                    Err(mpsc::RecvTimeoutError::Timeout) => Event::Tick,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                },
            };
            step(&mut state, &mut pipe, event, now(), pid, || connect(&id));
        }
    });
}

/// Applies updated Discord preferences from the Preferences dialog.
pub fn apply_prefs(enabled: bool, reset_timer: bool) {
    if let Some(tx) = TX.get() {
        let _ = tx.send(Event::Prefs { enabled, reset_timer });
    }
}

#[tauri::command]
pub fn set_activity(kind: String) {
    if let Some(tx) = TX.get() {
        let _ = tx.send(Event::Activity(kind));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;

    #[derive(Default)]
    struct MockLog {
        sent: Vec<(u32, serde_json::Value)>,
        replies: VecDeque<io::Result<(u32, Vec<u8>)>>,
        fail_writes: bool,
        dropped: usize,
    }

    struct MockTransport(Rc<RefCell<MockLog>>);

    impl MockTransport {
        fn new(log: Rc<RefCell<MockLog>>) -> Self { Self(log) }
    }

    impl Drop for MockTransport {
        fn drop(&mut self) {
            self.0.borrow_mut().dropped += 1;
        }
    }

    impl Transport for MockTransport {
        fn write_frame(&mut self, op: u32, body: &str) -> io::Result<()> {
            let mut log = self.0.borrow_mut();
            if log.fail_writes {
                return Err(io::Error::new(io::ErrorKind::BrokenPipe, "Discord restarted"));
            }
            let parsed = serde_json::from_str(body).expect("valid JSON frame");
            log.sent.push((op, parsed));
            Ok(())
        }

        fn read_frame(&mut self, _timeout: Duration) -> io::Result<(u32, Vec<u8>)> {
            let mut log = self.0.borrow_mut();
            log.replies.pop_front().unwrap_or_else(|| Ok((1, b"{}".to_vec())))
        }
    }

    #[test]
    fn the_large_icon_is_a_public_image_link_pinned_to_a_tag() {
        let payload = PresenceState::new(true, false, 100).activity_payload(1, 42);
        let image = payload["args"]["activity"]["assets"]["large_image"].as_str().unwrap();
        assert!(image.starts_with("https://raw.githubusercontent.com/HakuRei-1X/Aletheia/v"), "{image}");
        assert!(image.ends_with(".png") && !image.contains("/main/") && !image.contains("studio-0.9"));
    }

    #[test]
    fn notes_rotate_and_never_expose_unknown_or_private_strings() {
        let mut state = PresenceState::new(true, false, 100);
        let first = state.current_note();
        assert_eq!(first.0, "Idle in the editor");

        // Rotating ticks cycles through every note for the activity.
        let (_, idle_lines) = notes("idle");
        let mut seen = vec![first.1];
        for step_index in 1..=idle_lines.len() {
            assert_eq!(state.apply(Event::Tick, true, 100 + step_index as u64), Action::Send);
            seen.push(state.current_note().1);
        }
        assert_eq!(seen.first(), seen.last());
        assert_eq!(&seen[..idle_lines.len()], idle_lines);

        // Arbitrary strings (like project names or file paths) are mapped to generic "idle".
        assert_eq!(state.apply(Event::Activity(r"C:\Secret\MyEdit.json".into()), true, 200), Action::None);
        let payload = state.activity_payload(200, 42).to_string();
        assert!(!payload.contains("Secret"));
        assert!(!payload.contains("MyEdit"));
        assert_eq!(state.kind, "idle");

        // Known activities advance the note and switch details.
        assert_eq!(state.apply(Event::Activity("lyrics".into()), true, 210), Action::Send);
        assert_eq!(state.current_note().0, "Syncing lyrics");
        assert_eq!(state.started, 100, "timer stays fixed when reset_timer is false");
    }

    #[test]
    fn reset_timer_preference_restarts_elapsed_time_on_activity_change() {
        let mut state = PresenceState::new(true, true, 500);
        assert_eq!(state.apply(Event::Activity("editing".into()), true, 550), Action::Send);
        assert_eq!(state.started, 550);
        // Repeating the same activity keeps the timestamp intact.
        assert_eq!(state.apply(Event::Activity("editing".into()), true, 600), Action::None);
        assert_eq!(state.started, 550);
        // Switching to a different activity restarts the timer.
        assert_eq!(state.apply(Event::Activity("exporting".into()), true, 700), Action::Send);
        assert_eq!(state.started, 700);
    }

    #[test]
    fn disabling_presence_clears_discord_and_stops_connecting_until_reenabled() {
        let log = Rc::new(RefCell::new(MockLog::default()));
        let mut connects = 0usize;
        let mut state = PresenceState::new(true, false, 1_000);
        let mut pipe: Option<MockTransport> = None;

        // Initial activity connects and sends presence.
        step(&mut state, &mut pipe, Event::Activity("editing".into()), 1_010, 99, || {
            connects += 1;
            Some(MockTransport::new(Rc::clone(&log)))
        });
        assert!(pipe.is_some());
        assert_eq!(connects, 1);
        assert_eq!(log.borrow().sent.len(), 1);
        assert_eq!(log.borrow().sent[0].1["args"]["activity"]["details"], "Editing a video");

        // Turning the switch off clears activity with null and drops the pipe.
        step(&mut state, &mut pipe, Event::Prefs { enabled: false, reset_timer: false }, 1_020, 99, || {
            connects += 1;
            Some(MockTransport::new(Rc::clone(&log)))
        });
        assert!(pipe.is_none());
        assert_eq!(log.borrow().dropped, 1);
        assert_eq!(log.borrow().sent.len(), 2);
        assert_eq!(log.borrow().sent[1].1["cmd"], "SET_ACTIVITY");
        assert!(log.borrow().sent[1].1["args"]["activity"].is_null());

        // Further activities and ticks while disabled do not connect or send.
        step(&mut state, &mut pipe, Event::Activity("playing".into()), 1_030, 99, || {
            connects += 1;
            Some(MockTransport::new(Rc::clone(&log)))
        });
        step(&mut state, &mut pipe, Event::Tick, 1_040, 99, || {
            connects += 1;
            Some(MockTransport::new(Rc::clone(&log)))
        });
        assert!(pipe.is_none());
        assert_eq!(connects, 1);
        assert_eq!(state.kind, "playing", "tracks latest activity for when presence is re-enabled");

        // Re-enabling connects, starts a fresh timestamp, and sends the latest activity.
        step(&mut state, &mut pipe, Event::Prefs { enabled: true, reset_timer: false }, 2_000, 99, || {
            connects += 1;
            Some(MockTransport::new(Rc::clone(&log)))
        });
        assert!(pipe.is_some());
        assert_eq!(connects, 2);
        let latest = &log.borrow().sent[2].1;
        assert_eq!(latest["args"]["activity"]["details"], "Watching the cut back");
        assert_eq!(latest["args"]["activity"]["timestamps"]["start"], 2_000);
    }

    #[test]
    fn reconnects_automatically_after_timeout_or_discord_restart() {
        let stale = Rc::new(RefCell::new(MockLog::default()));
        stale.borrow_mut().replies.push_back(Err(io::Error::new(io::ErrorKind::TimedOut, "timed out")));
        let fresh = Rc::new(RefCell::new(MockLog::default()));

        let mut state = PresenceState::new(true, false, 100);
        let mut pipe = Some(MockTransport::new(Rc::clone(&stale)));
        let mut attempts = 0usize;

        // First send times out on the stale pipe; step drops it and immediately reconnects.
        step(&mut state, &mut pipe, Event::Activity("celine".into()), 120, 7, || {
            attempts += 1;
            Some(MockTransport::new(Rc::clone(&fresh)))
        });
        assert_eq!(attempts, 1);
        assert_eq!(stale.borrow().dropped, 1);
        assert!(pipe.is_some());
        assert_eq!(fresh.borrow().sent.len(), 1);
        assert_eq!(fresh.borrow().sent[0].1["args"]["activity"]["details"], "Chatting with Céline");

        // Handshake rejects Discord CLOSE opcode (2) and accepts READY (1).
        let rejected = Rc::new(RefCell::new(MockLog::default()));
        rejected.borrow_mut().replies.push_back(Ok((2, b"{}".to_vec())));
        assert!(handshake(MockTransport::new(rejected), "bad-id").is_none());

        let accepted = Rc::new(RefCell::new(MockLog::default()));
        accepted.borrow_mut().replies.push_back(Ok((1, b"{}".to_vec())));
        assert!(handshake(MockTransport::new(accepted), "good-id").is_some());
    }

    #[test]
    fn frame_encoding_and_header_validation_reject_oversized_replies() {
        let encoded = encode_frame(1, r#"{"ok":true}"#);
        let head: [u8; 8] = encoded[..8].try_into().unwrap();
        assert_eq!(decode_header(head).unwrap(), (1, 11));
        assert_eq!(&encoded[8..], br#"{"ok":true}"#);

        let mut oversized = [0u8; 8];
        oversized[0..4].copy_from_slice(&1u32.to_le_bytes());
        oversized[4..8].copy_from_slice(&((MAX_REPLY_BYTES as u32) + 1).to_le_bytes());
        assert!(decode_header(oversized).is_err());
    }
}
