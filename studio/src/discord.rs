//! Discord Rich Presence over Discord's local named pipe (no extra crates).
//! Shows the Aletheia icon, what the editor is doing, a fun note and how long
//! the session has run. Never sends project names, paths or media.
use std::io::{Read, Write};
use std::sync::{mpsc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Discord application ID. Its "aletheia" art asset is the large icon.
/// Override with the ALETHEIA_DISCORD_ID environment variable.
const APP_ID: &str = "1582399347495149658";
const ICON: &str = "aletheia";

static TX: OnceLock<mpsc::Sender<String>> = OnceLock::new();

fn notes(kind: &str) -> (&'static str, &'static [&'static str]) {
    match kind {
        "playing" => ("Watching the cut back", &["Vibing to the rough cut", "Checking if the drop lands", "Pressing play for the 40th time"]),
        "lyrics" => ("Syncing lyrics", &["Teaching the words to dance", "Chasing syllables", "Karaoke, but make it frames"]),
        "celine" => ("Chatting with Céline", &["Asking Céline for drafts", "Letting Céline cook (drafts first)", "Pair-editing with a very polite assistant"]),
        "exporting" => ("Exporting a video", &["Rendering, snacks recommended", "Frames go brrr", "Cooking the final cut"]),
        "inspector" => ("Fine-tuning a clip", &["Nudging pixels with intent", "Tweaking one more slider", "Sliders, sliders everywhere"]),
        "editing" => ("Editing a video", &["Scribbling in my sandbox", "Doodling on the timeline", "Rearranging clips like furniture", "Cutting things at suspicious moments"]),
        _ => ("Idle in the editor", &["Staring at an empty timeline", "Scribbling in my sandbox", "Plotting the next edit"]),
    }
}

fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

#[cfg(windows)]
fn open_pipe() -> Option<std::fs::File> {
    (0..10).find_map(|i| std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{i}")).ok())
}
#[cfg(not(windows))]
fn open_pipe() -> Option<std::fs::File> { None }

fn frame(pipe: &mut std::fs::File, op: u32, body: &str) -> std::io::Result<()> {
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend(op.to_le_bytes());
    out.extend((body.len() as u32).to_le_bytes());
    out.extend(body.as_bytes());
    pipe.write_all(&out)
}

fn drain(pipe: &mut std::fs::File) -> std::io::Result<()> {
    let mut head = [0u8; 8];
    pipe.read_exact(&mut head)?;
    let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
    let mut body = vec![0u8; len.min(1 << 16)];
    pipe.read_exact(&mut body)?;
    Ok(())
}

fn connect(id: &str) -> Option<std::fs::File> {
    let mut pipe = open_pipe()?;
    frame(&mut pipe, 0, &serde_json::json!({ "v": 1, "client_id": id }).to_string()).ok()?;
    drain(&mut pipe).ok()?;
    Some(pipe)
}

fn send(pipe: &mut std::fs::File, kind: &str, started: u64, turn: usize) -> std::io::Result<()> {
    let (details, lines) = notes(kind);
    let payload = serde_json::json!({
        "cmd": "SET_ACTIVITY",
        "nonce": format!("{}-{turn}", now()),
        "args": { "pid": std::process::id(), "activity": {
            "details": details,
            "state": lines[turn % lines.len()],
            "timestamps": { "start": started },
            "assets": { "large_image": ICON, "large_text": "Aletheia" },
        } },
    });
    frame(pipe, 1, &payload.to_string())?;
    drain(pipe)
}

/// Starts the presence thread. Silent if Discord isn't running.
pub fn start() {
    let id = std::env::var("ALETHEIA_DISCORD_ID").unwrap_or_else(|_| APP_ID.to_string());
    if id.is_empty() || id.starts_with("PASTE") { return; }
    let (tx, rx) = mpsc::channel::<String>();
    let _ = TX.set(tx);
    std::thread::spawn(move || {
        let started = now();
        let (mut kind, mut turn) = ("idle".to_string(), 0usize);
        let mut pipe: Option<std::fs::File> = None;
        loop {
            match rx.recv_timeout(Duration::from_secs(150)) {
                Ok(next) => { if next != kind { kind = next; turn = turn.wrapping_add(1); } }
                Err(mpsc::RecvTimeoutError::Timeout) => turn = turn.wrapping_add(1),
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
            if pipe.is_none() { pipe = connect(&id); }
            if let Some(p) = pipe.as_mut() {
                if send(p, &kind, started, turn).is_err() { pipe = None; }
            }
        }
    });
}

#[tauri::command]
pub fn set_activity(kind: String) {
    if let Some(tx) = TX.get() { let _ = tx.send(kind); }
}
