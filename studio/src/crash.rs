//! Crash and freeze safety nets.
//!
//! A panic anywhere writes a report to `crashes/` in the app's data folder
//! and tells the window, which offers Copy error details, Force close and
//! Keep working. A crash that ends the process is shown on the next launch.
//! While the window is visible it sends a heartbeat; if none arrives for 20
//! seconds while it is the active window, or Windows marks it "Not
//! Responding" for 20 seconds, a native Windows box offers to close
//! Aletheia, so a frozen window never needs Task Manager. If the window
//! cannot show the crash dialog, a native box offers the same choices.
//! Reports stay on this PC; they are only copied when the user asks.
use serde::Serialize;
use sl_envy_engine::storage::data_dir;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Serialize, Clone)]
pub struct Report { pub code: String, pub summary: String, pub details: String, pub file: String }

static APP: OnceLock<AppHandle> = OnceLock::new();
/// The main window's handle, read without its thread (which may be frozen).
static WINDOW: AtomicU64 = AtomicU64::new(0);
/// Seconds since 1970 of the last heartbeat from a visible page.
static BEAT: AtomicU64 = AtomicU64::new(0);
/// Seconds since 1970 of the last heartbeat of any kind: the page is alive.
static ALIVE: AtomicU64 = AtomicU64::new(0);
/// Set when the user chose No ("keep waiting") in the not-responding box.
static WAITING: AtomicBool = AtomicBool::new(false);
/// Last resort: frozen this long after the box appeared, with no answer,
/// Aletheia closes itself (the box may be hidden or the PC barely usable).
const AUTO_CLOSE: u64 = 120;
/// After "keep waiting", ask again this much later if still frozen.
const WAIT_AGAIN: u64 = 180;
static ASKING: AtomicBool = AtomicBool::new(false);
/// Set when the window shows the crash dialog it was sent.
static SHOWN: AtomicBool = AtomicBool::new(false);

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn GetForegroundWindow() -> isize;
    fn IsIconic(window: isize) -> i32;
    fn IsHungAppWindow(window: isize) -> i32;
}
const FROZEN_AFTER: u64 = 20;

fn folder() -> PathBuf { data_dir().join("crashes") }
fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) }

/// A short code that stays the same for the same fault: "ALE-" and six hex
/// digits of a hash of where it happened and what it said, digits removed
/// so addresses and sizes do not change it.
pub fn code(place: &str, message: &str) -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in place.bytes().chain(message.bytes().filter(|b| !b.is_ascii_digit())) {
        hash = (hash ^ byte as u32).wrapping_mul(0x0100_0193);
    }
    format!("ALE-{:06X}", hash & 0xFF_FFFF)
}

fn write(report_text: &str, stamp: u64) -> PathBuf {
    let dir = folder();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("crash-{stamp}.txt"));
    let _ = std::fs::write(&path, report_text);
    // Keep the newest 20 reports.
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "txt")).collect();
        files.sort();
        let extra = files.len().saturating_sub(20);
        for old in files.into_iter().take(extra) { let _ = std::fs::remove_file(old); }
    }
    path
}

fn details(code: &str, summary: &str, body: &str) -> String {
    format!("Aletheia {} crash report\nCode: {code}\nTime (Unix): {}\nSystem: Windows {}\n\n{summary}\n\n{body}\n",
        env!("CARGO_PKG_VERSION"), now(), std::env::consts::ARCH)
}

/// Installs the panic hook. Call once, first thing in `setup`.
pub fn install(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = info.payload().downcast_ref::<&str>().map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "Unknown error".into());
        let place = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
        let code = code(&place, &message);
        let summary = format!("The {thread} thread stopped: {message}");
        let body = format!("Place: {place}\n\nBacktrace:\n{}", std::backtrace::Backtrace::force_capture());
        let text = details(&code, &summary, &body);
        let file = write(&text, now());
        SHOWN.store(false, Ordering::SeqCst);
        if let Some(app) = APP.get() {
            let _ = app.emit("crash", Report { code: code.clone(), summary: summary.clone(), details: text.clone(), file: file.display().to_string() });
        }
        if thread == "main" {
            // The editor cannot continue: say so in a Windows box before it closes.
            native_box(&code, &summary, &text, true);
        } else {
            // If the window has not shown its dialog within 5 s, Windows shows one.
            let _ = std::thread::Builder::new().name("crash-fallback".into()).spawn(move || {
                std::thread::sleep(Duration::from_secs(5));
                if !SHOWN.load(Ordering::SeqCst) { native_box(&code, &summary, &text, false); }
            });
        }
        previous(info);
    }));
    #[cfg(windows)]
    if let Some(window) = app.get_webview_window("main") {
        if let Ok(handle) = window.hwnd() { WINDOW.store(handle.0 as isize as u64, Ordering::SeqCst); }
    }
    std::thread::Builder::new().name("freeze-watchdog".into()).spawn(watch).ok();
    // Test hooks, like ALETHEIA_UPDATE_FEED: a background thread fails on purpose.
    if let Some(after) = std::env::var("ALETHEIA_TEST_PANIC").ok().map(|v| v.parse::<u64>().unwrap_or(8)) {
        std::thread::Builder::new().name("crash-test".into()).spawn(move || {
            std::thread::sleep(Duration::from_secs(after));
            panic!("Test crash requested by ALETHEIA_TEST_PANIC");
        }).ok();
    }
}

/// The window's heartbeat, every 2 s. Only beats from a visible page count:
/// a hidden page's timers may slow down.
#[tauri::command]
pub fn heartbeat(visible: bool) {
    let t = now();
    ALIVE.store(t, Ordering::SeqCst);
    if visible { BEAT.store(t, Ordering::SeqCst); }
}

/// The window showed the crash dialog, so no Windows box is needed.
#[tauri::command]
pub fn crash_shown() { SHOWN.store(true, Ordering::SeqCst); }

/// True once the window has been frozen for `FROZEN_AFTER` seconds: either
/// Windows marks it "Not Responding", or it is the active window and its
/// page has sent no heartbeat (counting from when it became active).
#[cfg(windows)]
fn frozen(hung_since: &mut Option<u64>, active_since: &mut Option<u64>) -> bool {
    let window = WINDOW.load(Ordering::SeqCst) as isize;
    if window == 0 { return false; }
    let t = now();
    let (hung, active, minimised) = unsafe { (IsHungAppWindow(window) != 0, GetForegroundWindow() == window, IsIconic(window) != 0) };
    *hung_since = if hung { Some(hung_since.unwrap_or(t)) } else { None };
    *active_since = if active && !minimised { Some(active_since.unwrap_or(t)) } else { None };
    let quiet = active_since.is_some_and(|since| t.saturating_sub(since.max(BEAT.load(Ordering::SeqCst))) >= FROZEN_AFTER);
    hung_since.is_some_and(|since| t.saturating_sub(since) >= FROZEN_AFTER) || quiet
}
#[cfg(not(windows))]
fn frozen(_: &mut Option<u64>, _: &mut Option<u64>) -> bool { false }

fn watch() {
    let (mut hung_since, mut active_since) = (None, None);
    // When the current freeze was noticed (the box appeared), if any.
    let mut since: Option<u64> = None;
    loop {
        std::thread::sleep(Duration::from_secs(2));
        let t = now();
        let detected = frozen(&mut hung_since, &mut active_since);
        match since {
            None if detected => {
                since = Some(t);
                WAITING.store(false, Ordering::SeqCst);
                ask();
            }
            Some(start) => {
                // Recovered: the page is beating again and Windows is not
                // marking the window "Not Responding".
                if ALIVE.load(Ordering::SeqCst) > start && !detected {
                    since = None;
                    continue;
                }
                let waited = t.saturating_sub(start);
                if WAITING.load(Ordering::SeqCst) {
                    if waited >= WAIT_AGAIN { since = Some(t); WAITING.store(false, Ordering::SeqCst); ask(); }
                } else if waited >= AUTO_CLOSE {
                    close("Closed automatically: Aletheia stayed frozen for 2 minutes after asking, with no answer.", 3);
                }
            }
            None => {}
        }
    }
}

/// Shows the not-responding box on its own thread, so the watchdog keeps
/// counting while it is open.
fn ask() {
    if ASKING.swap(true, Ordering::SeqCst) { return; }
    let _ = std::thread::Builder::new().name("freeze-box".into()).spawn(|| {
        let answer = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Warning)
            .set_title("Aletheia is not responding")
            .set_description("Aletheia has not responded for 20 seconds.\n\nYes: close it now.\nNo: keep waiting.\n\nIf nothing is chosen, Aletheia closes itself in 2 minutes. Your latest autosave can be reopened from File → Recovery.")
            .set_buttons(rfd::MessageButtons::YesNo)
            .show();
        if answer == rfd::MessageDialogResult::Yes {
            close("Closed by the user after the window stopped responding.", 2);
        }
        WAITING.store(true, Ordering::SeqCst);
        ASKING.store(false, Ordering::SeqCst);
    });
}

/// Records why, saves a recovery copy if the project is free, and exits.
fn close(summary: &str, exit_code: i32) -> ! {
    let code = code("freeze", summary);
    let _ = write(&details(&code, summary, ""), now());
    if let Some(app) = APP.get() { save_recovery(app); }
    std::process::exit(exit_code);
}

/// Saves a recovery copy if the project is free, then ends the process.
#[tauri::command]
pub fn force_close(app: AppHandle) {
    save_recovery(&app);
    std::process::exit(1);
}

fn save_recovery(app: &AppHandle) {
    if let Ok(mut session) = app.state::<crate::App>().session.try_lock() {
        if let Some(session) = session.as_mut() { let _ = session.history.sync(true); }
    }
}

/// Puts text on the clipboard with Windows' own clip.exe (UTF-16 with a BOM).
fn copy_text(text: &str) {
    use std::io::Write;
    let clip = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32").join("clip.exe");
    if let Ok(mut child) = sl_envy_engine::media::background_command(clip).stdin(std::process::Stdio::piped()).spawn() {
        if let Some(mut input) = child.stdin.take() {
            let mut bytes = vec![0xFF, 0xFE];
            bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
            let _ = input.write_all(&bytes);
        }
        let _ = child.wait();
    }
}

/// The Windows fallback when the window cannot show the crash dialog.
/// Standard Yes/No/Cancel buttons, described in the text.
fn native_box(code: &str, summary: &str, details: &str, fatal: bool) {
    let shown: String = summary.chars().take(300).collect();
    let choice = if fatal {
        rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("Aletheia has to close")
            .set_description(format!("Aletheia hit a problem it cannot recover from.\n\nError code: {code}\n{shown}\n\nYes: copy the error details, then close.\nNo: close.\n\nYour latest autosave can be reopened from File → Recovery."))
            .set_buttons(rfd::MessageButtons::YesNo).show()
    } else {
        rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("Aletheia hit a problem")
            .set_description(format!("Error code: {code}\n{shown}\n\nYes: copy the error details and close Aletheia.\nNo: close Aletheia.\nCancel: keep working (save soon).\n\nClosing saves a recovery copy first when it can."))
            .set_buttons(rfd::MessageButtons::YesNoCancel).show()
    };
    if choice == rfd::MessageDialogResult::Yes { copy_text(details); }
    if fatal || matches!(choice, rfd::MessageDialogResult::Yes | rfd::MessageDialogResult::No) {
        if let Some(app) = APP.get() { save_recovery(app); }
        std::process::exit(1);
    }
}

/// Records an error the window caught, so it is in the crash folder too.
#[tauri::command]
pub fn record_crash(code: String, summary: String, details: String) -> String {
    let code: String = code.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(16).collect();
    write(&self::details(&code, &summary.chars().take(500).collect::<String>(), &details.chars().take(20_000).collect::<String>()), now())
        .display().to_string()
}

/// The newest report not yet shown, for "closed unexpectedly last time".
#[tauri::command]
pub fn last_crash() -> Option<Report> {
    let dir = folder();
    let seen = std::fs::read_to_string(dir.join("seen")).unwrap_or_default();
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).ok()?.flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "txt")).collect();
    files.sort();
    let newest = files.pop()?;
    let name = newest.file_name()?.to_string_lossy().to_string();
    if seen.trim() == name { return None; }
    let text = std::fs::read_to_string(&newest).ok()?;
    let code = text.lines().find_map(|l| l.strip_prefix("Code: ")).unwrap_or("ALE-000000").to_string();
    let summary = text.lines().skip(4).find(|l| !l.trim().is_empty()).unwrap_or("").to_string();
    Some(Report { code, summary, details: text, file: newest.display().to_string() })
}

/// Marks the newest report as shown.
#[tauri::command]
pub fn dismiss_crash(file: String) {
    if let Some(name) = std::path::Path::new(&file).file_name() {
        let _ = std::fs::write(folder().join("seen"), name.to_string_lossy().as_bytes());
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn codes_are_stable_and_ignore_numbers() {
        let a = super::code("src/a.rs:10", "index 5 out of range for length 3");
        assert_eq!(a, super::code("src/a.rs:10", "index 7 out of range for length 2"));
        assert_ne!(a, super::code("src/b.rs:10", "index 5 out of range for length 3"));
        assert!(a.starts_with("ALE-") && a.len() == 10);
    }
}

/// Test hook: with ALETHEIA_TEST_FREEZE set (seconds, default 40), blocks the
/// window's thread so the "not responding" box can be checked. Does nothing otherwise.
#[tauri::command]
pub fn test_freeze(app: AppHandle) {
    if let Some(seconds) = std::env::var("ALETHEIA_TEST_FREEZE").ok().map(|v| v.parse::<u64>().unwrap_or(40)) {
        let _ = app.run_on_main_thread(move || std::thread::sleep(Duration::from_secs(seconds.min(600))));
    }
}
