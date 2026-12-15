//! Crash and freeze safety nets.
//!
//! A panic anywhere writes a report to `crashes/` in the app's data folder
//! and tells the window, which offers Copy error details, Force close and
//! Keep working. A crash that ends the process is shown on the next launch.
//! While the window is visible it sends a heartbeat; once the first heartbeat
//! has arrived, if none arrives for 20 seconds while it is the active window,
//! or Windows marks it "Not Responding" for 20 seconds, or the window never
//! sends a first heartbeat within 90 seconds of launch, a native Windows box
//! offers to close Aletheia, so a frozen window never needs Task Manager. If
//! the window cannot show the crash dialog, a native box offers the same
//! choices.
//! Reports stay on this PC; they are only copied when the user asks.
use serde::Serialize;
use sl_envy_engine::storage::data_dir;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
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
/// Longer limit for a window that has never sent a first heartbeat, so a slow
/// webview startup does not trigger a false "not responding" box.
const NEVER_STARTED_AFTER: u64 = 90;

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

fn millis() -> u128 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis()) }

/// A new report file. Names are milliseconds plus a counter, created
/// exclusively, so two reports in the same second never overwrite each
/// other, and they sort after the older seconds-only names.
fn write(report_text: &str) -> Result<PathBuf, String> { write_in(&folder(), report_text) }

/// The report's path, only once its text is on disk.
fn write_in(dir: &std::path::Path, report_text: &str) -> Result<PathBuf, String> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    std::fs::create_dir_all(dir).map_err(|e| format!("Could not create the crash folder: {e}"))?;
    let stamp = millis();
    let mut written = None;
    for _ in 0..1000 {
        let path = dir.join(format!("crash-{stamp:013}-{:03}.txt", NEXT.fetch_add(1, Ordering::SeqCst) % 1000));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                use std::io::Write;
                if let Err(e) = file.write_all(report_text.as_bytes()) {
                    drop(file);
                    let _ = std::fs::remove_file(&path);
                    return Err(format!("Could not write the crash report: {e}"));
                }
                written = Some(path);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Could not write the crash report: {e}")),
        }
    }
    let path = written.ok_or("Could not find a free crash report name.")?;
    // Keep the newest 20 reports.
    if let Ok(entries) = std::fs::read_dir(dir) {
        let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "txt")).collect();
        files.sort();
        let extra = files.len().saturating_sub(20);
        for old in files.into_iter().take(extra) { let _ = std::fs::remove_file(old); }
    }
    Ok(path)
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
        let file = write(&text).map(|p| p.display().to_string()).unwrap_or_default();
        SHOWN.store(false, Ordering::SeqCst);
        if let Some(app) = APP.get() {
            let _ = app.emit("crash", Report { code: code.clone(), summary: summary.clone(), details: text.clone(), file });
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

#[cfg_attr(not(windows), allow(dead_code))]
struct FreezeState {
    started_at: u64,
    first_beat: Option<u64>,
    hung_since: Option<u64>,
    active_since: Option<u64>,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl FreezeState {
    fn new(started_at: u64) -> Self {
        Self { started_at, first_beat: None, hung_since: None, active_since: None }
    }

    /// True once the window has been frozen for `FROZEN_AFTER` seconds: either
    /// Windows marks it "Not Responding", or (once the page has sent its first
    /// heartbeat) it is the active window and has sent no visible heartbeat.
    /// Before the first heartbeat arrives, a separate longer limit
    /// (`NEVER_STARTED_AFTER`) catches a webview that never started.
    fn check(&mut self, t: u64, hung: bool, active: bool, minimised: bool, alive: u64, beat: u64) -> bool {
        if self.first_beat.is_none() && alive > 0 {
            self.first_beat = Some(alive);
        }
        self.hung_since = if hung { Some(self.hung_since.unwrap_or(t)) } else { None };
        self.active_since = if active && !minimised { Some(self.active_since.unwrap_or(t)) } else { None };

        let hung_too_long = self.hung_since.is_some_and(|since| t.saturating_sub(since) >= FROZEN_AFTER);
        let quiet = match self.first_beat {
            Some(first) => self.active_since.is_some_and(|since| {
                t.saturating_sub(since.max(beat).max(first)) >= FROZEN_AFTER
            }),
            None => t.saturating_sub(self.started_at) >= NEVER_STARTED_AFTER,
        };
        hung_too_long || quiet
    }
}

#[cfg(windows)]
fn frozen(state: &mut FreezeState, t: u64) -> bool {
    let window = WINDOW.load(Ordering::SeqCst) as isize;
    if window == 0 { return false; }
    let (hung, active, minimised) = unsafe { (IsHungAppWindow(window) != 0, GetForegroundWindow() == window, IsIconic(window) != 0) };
    state.check(t, hung, active, minimised, ALIVE.load(Ordering::SeqCst), BEAT.load(Ordering::SeqCst))
}
#[cfg(not(windows))]
fn frozen(_: &mut FreezeState, _: u64) -> bool { false }

fn watch() {
    let mut state = FreezeState::new(now());
    // When the current freeze was noticed (the box appeared), if any.
    let mut since: Option<u64> = None;
    loop {
        std::thread::sleep(Duration::from_secs(2));
        let t = now();
        let detected = frozen(&mut state, t);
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

/// Tries to save a recovery copy, records exactly what happened, and exits.
/// Unattended, so it never waits long: the report names the newest autosave
/// when no new copy could be written.
fn close(summary: &str, exit_code: i32) -> ! {
    let outcome = APP.get().map_or(Recovery::Failed("the app was not ready".into()), |app| save_recovery(app, Duration::from_secs(2)));
    let code = code("freeze", summary);
    let _ = write(&details(&code, summary, &outcome.describe()));
    std::process::exit(exit_code);
}

/// What a save attempt achieved, so no message claims a copy that isn't there.
enum Recovery { NothingUnsaved, Saved(PathBuf), Busy, Failed(String) }

impl Recovery {
    fn ok(&self) -> bool { matches!(self, Recovery::NothingUnsaved | Recovery::Saved(_)) }
    fn why(&self) -> String {
        match self {
            Recovery::Busy => "the project was still busy".into(),
            Recovery::Failed(e) => e.clone(),
            _ => String::new(),
        }
    }
    fn describe(&self) -> String {
        match self {
            Recovery::NothingUnsaved => "The project had no unsaved changes.".into(),
            Recovery::Saved(path) => format!("Recovery copy saved: {}", path.display()),
            _ => format!("No new recovery copy could be saved ({}). {}", self.why(), last_autosave_note()),
        }
    }
}

/// The newest file in Recovery, for messages after a failed save.
fn last_autosave_note() -> String {
    let newest = std::fs::read_dir(data_dir().join("Recovery")).ok().and_then(|entries| entries.flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).max());
    match newest {
        Some((_, path)) => format!("Last successful autosave: {}", path.display()),
        None => "There is no earlier autosave.".into(),
    }
}

/// Saves a recovery copy, waiting up to `wait` for the project lock.
fn save_recovery(app: &AppHandle, wait: Duration) -> Recovery {
    let state = app.state::<crate::App>();
    save_locked(&state.session, wait, |session| &mut session.history)
}

/// The save itself, for any lock holding an optional project: Saved only
/// once the copy is on disk, Busy when the lock stayed taken for `wait`.
fn save_locked<S>(lock: &std::sync::Mutex<Option<S>>, wait: Duration,
                  history: impl Fn(&mut S) -> &mut sl_envy_engine::storage::History) -> Recovery {
    let deadline = Instant::now() + wait;
    loop {
        let guard = match lock.try_lock() {
            Ok(guard) => Some(guard),
            // A panic while editing poisons the lock; the project is still there.
            Err(std::sync::TryLockError::Poisoned(poisoned)) => Some(poisoned.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) => None,
        };
        if let Some(mut guard) = guard {
            let Some(session) = guard.as_mut() else { return Recovery::NothingUnsaved };
            let history = history(session);
            return match history.sync(true) {
                Err(e) => Recovery::Failed(e),
                Ok(()) if history.is_saved() => Recovery::NothingUnsaved,
                Ok(()) => match history.draft.clone() {
                    Some(path) if path.is_file() => Recovery::Saved(path),
                    _ => Recovery::Failed("the recovery file is missing".into()),
                },
            };
        }
        if Instant::now() >= deadline { return Recovery::Busy; }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Force close from the crash dialog. Exits only after a recovery copy is
/// verified, or when `discard` is set; otherwise returns why it could not
/// save, so the dialog can offer Retry or Close without saving.
#[tauri::command]
pub async fn force_close(app: AppHandle, discard: Option<bool>) -> Result<(), String> {
    if !discard.unwrap_or(false) {
        let outcome = tauri::async_runtime::spawn_blocking(move || save_recovery(&app, Duration::from_secs(3)))
            .await.map_err(|e| e.to_string())?;
        if !outcome.ok() {
            return Err(format!("No recovery copy was saved: {}. {}", outcome.why(), last_autosave_note()));
        }
    }
    std::process::exit(1);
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
        let outcome = APP.get().map_or(Recovery::Failed("the app was not ready".into()), |app| save_recovery(app, Duration::from_secs(2)));
        if !outcome.ok() && !fatal {
            // Say so before closing, and let the user keep working instead.
            let answer = rfd::MessageDialog::new().set_level(rfd::MessageLevel::Warning).set_title("No recovery copy saved")
                .set_description(format!("{}\n\nYes: close without saving.\nNo: keep working and save from File.", outcome.describe()))
                .set_buttons(rfd::MessageButtons::YesNo).show();
            if answer != rfd::MessageDialogResult::Yes { return; }
        }
        let _ = write(&self::details(code, "Closed after an error.", &outcome.describe()));
        std::process::exit(1);
    }
}

/// Records an error the window caught, so it is in the crash folder too.
#[tauri::command]
pub fn record_crash(code: String, summary: String, details: String) -> Result<String, String> {
    let code: String = code.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(16).collect();
    write(&self::details(&code, &summary.chars().take(500).collect::<String>(), &details.chars().take(20_000).collect::<String>()))
        .map(|path| path.display().to_string())
}

/// The newest report not yet shown, for "closed unexpectedly last time".
#[tauri::command]
pub fn last_crash() -> Option<Report> {
    let dir = folder();
    let seen = std::fs::read_to_string(dir.join("seen")).unwrap_or_default();
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).ok()?.flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "txt")).collect();
    files.sort();
    // Only the newest report: older ones were from earlier sessions.
    let newest = files.pop()?;
    let name = newest.file_name()?.to_string_lossy().to_string();
    if seen.lines().any(|line| line.trim() == name) { return None; }
    let text = std::fs::read_to_string(&newest).ok()?;
    let code = text.lines().find_map(|l| l.strip_prefix("Code: ")).unwrap_or("ALE-000000").to_string();
    let summary = text.lines().skip(4).find(|l| !l.trim().is_empty()).unwrap_or("").to_string();
    Some(Report { code, summary, details: text, file: newest.display().to_string() })
}

/// Marks a report as shown. Each report is recorded on its own line, so
/// dismissing one never hides another.
#[tauri::command]
pub fn dismiss_crash(file: String) {
    let Some(name) = std::path::Path::new(&file).file_name().map(|n| n.to_string_lossy().to_string()) else { return };
    let path = folder().join("seen");
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let mut names: Vec<&str> = old.lines().map(str::trim).filter(|l| !l.is_empty() && *l != name).collect();
    names.push(&name);
    let keep = names.len().saturating_sub(50);
    let _ = std::fs::write(&path, names[keep..].join("\n"));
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

    #[test]
    fn reports_in_the_same_second_both_survive_and_sort_after_old_names() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("crash-1765780000.txt"), "old").unwrap();
        let first = super::write_in(dir.path(), "first").unwrap();
        let second = super::write_in(dir.path(), "second").unwrap();
        assert_ne!(first, second);
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "first");
        assert_eq!(std::fs::read_to_string(&second).unwrap(), "second");
        let mut names: Vec<_> = std::fs::read_dir(dir.path()).unwrap().flatten().map(|e| e.file_name()).collect();
        names.sort();
        assert_eq!(names[0], "crash-1765780000.txt");
        assert_eq!(names.last().unwrap(), second.file_name().unwrap());
        // A file where the folder should be: an error, never a missing path.
        let blocked = dir.path().join("blocked");
        std::fs::write(&blocked, "").unwrap();
        assert!(super::write_in(&blocked, "lost").is_err());
    }

    fn edited() -> sl_envy_engine::storage::History {
        let mut project = sl_envy_engine::model::Project::default();
        let mut history = sl_envy_engine::storage::History::new(&project);
        project.fps = 24.0;
        history.changed(&project, false);
        history
    }

    #[test]
    fn force_close_saves_only_a_verified_copy_and_reports_failed_or_busy_saves() {
        use super::{save_locked, Recovery};
        use std::sync::{Arc, Mutex};
        use std::time::Duration;
        let dir = tempfile::tempdir().unwrap();
        let wait = Duration::from_millis(150);

        // Writable: the copy exists and holds the unsaved edit.
        let path = dir.path().join("Edit-writable.json");
        let mut history = edited();
        history.draft = Some(path.clone());
        let lock = Mutex::new(Some(history));
        let outcome = save_locked(&lock, wait, |h| h);
        assert!(matches!(&outcome, Recovery::Saved(p) if *p == path), "{}", outcome.describe());
        assert!(outcome.ok());
        let saved: sl_envy_engine::model::Project = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved.fps, 24.0);
        lock.lock().unwrap().as_mut().unwrap().saved();

        // Nothing unsaved, or no project open: nothing to write, safe to close.
        let clean = Mutex::new(Some(sl_envy_engine::storage::History::new(&Default::default())));
        assert!(matches!(save_locked(&clean, wait, |h| h), Recovery::NothingUnsaved));
        let none: Mutex<Option<sl_envy_engine::storage::History>> = Mutex::new(None);
        assert!(matches!(save_locked(&none, wait, |h| h), Recovery::NothingUnsaved));

        // Failed: a file where the recovery folder should be. Never "saved".
        let blocked = dir.path().join("Recovery");
        std::fs::write(&blocked, "").unwrap();
        let mut history = edited();
        history.draft = Some(blocked.join("Edit-failed.json"));
        let lock = Mutex::new(Some(history));
        let outcome = save_locked(&lock, wait, |h| h);
        assert!(matches!(outcome, Recovery::Failed(_)), "{}", outcome.describe());
        assert!(!outcome.ok());
        assert!(outcome.describe().starts_with("No new recovery copy could be saved"));
        assert!(!blocked.join("Edit-failed.json").exists());
        lock.lock().unwrap().as_mut().unwrap().draft = None;
        lock.lock().unwrap().as_mut().unwrap().saved();

        // Busy: another thread holds the project past the wait.
        let busy_path = dir.path().join("Edit-busy.json");
        let mut history = edited();
        history.draft = Some(busy_path.clone());
        let lock = Arc::new(Mutex::new(Some(history)));
        let (held, release) = (std::sync::mpsc::channel::<()>(), std::sync::mpsc::channel::<()>());
        let holder = {
            let lock = lock.clone();
            std::thread::spawn(move || {
                let _guard = lock.lock().unwrap();
                held.0.send(()).unwrap();
                let _ = release.1.recv();
            })
        };
        held.1.recv().unwrap();
        let outcome = save_locked(&lock, wait, |h| h);
        assert!(matches!(outcome, Recovery::Busy), "{}", outcome.describe());
        assert!(!outcome.ok() && !busy_path.exists());
        release.0.send(()).unwrap();
        holder.join().unwrap();
        // Once free (Retry), the same project is saved.
        assert!(matches!(save_locked(&lock, wait, |h| h), Recovery::Saved(_)));
        assert!(busy_path.is_file());
        lock.lock().unwrap().as_mut().unwrap().saved();

        // A panic while editing poisons the lock; the edit is still saved.
        let poisoned_path = dir.path().join("Edit-poisoned.json");
        let mut history = edited();
        history.draft = Some(poisoned_path.clone());
        let lock = Arc::new(Mutex::new(Some(history)));
        let poisoner = lock.clone();
        let _ = std::thread::spawn(move || { let _guard = poisoner.lock().unwrap(); panic!("poison the lock"); }).join();
        assert!(lock.is_poisoned());
        assert!(matches!(save_locked(&lock, wait, |h| h), Recovery::Saved(_)));
        assert!(poisoned_path.is_file());
        lock.lock().unwrap_or_else(|p| p.into_inner()).as_mut().unwrap().saved();
    }

    #[test]
    fn slow_start_waits_for_first_heartbeat_then_enforces_never_started_limit() {
        let mut state = super::FreezeState::new(1_000);
        // Over 20 s without a first heartbeat while active must not false-fire.
        for t in (1_000..1_000 + super::NEVER_STARTED_AFTER).step_by(2) {
            assert!(!state.check(t, false, true, false, 0, 0), "false freeze at t={t}");
        }
        // Once the first heartbeat arrives after a slow start, the window is healthy.
        let mut recovered = super::FreezeState::new(1_000);
        assert!(!recovered.check(1_035, false, true, false, 0, 0));
        assert!(!recovered.check(1_036, false, true, false, 1_036, 1_036));
        assert!(!recovered.check(1_055, false, true, false, 1_036, 1_036));
        assert!(recovered.check(1_056, false, true, false, 1_036, 1_036));

        // If no heartbeat ever arrives, the separate longer limit eventually fires.
        assert!(state.check(1_000 + super::NEVER_STARTED_AFTER, false, true, false, 0, 0));
    }

    #[test]
    fn normal_start_stays_healthy_while_beating_or_inactive() {
        let mut state = super::FreezeState::new(1_000);
        // Heartbeat arrives promptly and continues every 2 s while active.
        for t in (1_002..=1_060).step_by(2) {
            assert!(!state.check(t, false, true, false, t, t));
        }
        // Inactive or minimised windows do not trigger a quiet freeze.
        assert!(!state.check(1_120, false, false, false, 1_060, 1_060));
        assert!(!state.check(1_180, false, true, true, 1_060, 1_060));
        // Returning to foreground gives a full FROZEN_AFTER window before firing.
        assert!(!state.check(1_200, false, true, false, 1_060, 1_060));
        assert!(!state.check(1_200 + super::FROZEN_AFTER - 1, false, true, false, 1_060, 1_060));
    }

    #[test]
    fn real_freeze_triggers_after_quiet_limit_or_hung_window() {
        // Quiet freeze: started normally, then heartbeats stop while active.
        let mut state = super::FreezeState::new(1_000);
        assert!(!state.check(1_002, false, true, false, 1_002, 1_002));
        assert!(!state.check(1_010, false, true, false, 1_010, 1_010));
        assert!(!state.check(1_010 + super::FROZEN_AFTER - 1, false, true, false, 1_010, 1_010));
        assert!(state.check(1_010 + super::FROZEN_AFTER, false, true, false, 1_010, 1_010));
        // A new heartbeat clears the freeze.
        assert!(!state.check(1_040, false, true, false, 1_040, 1_040));

        // OS-reported "Not Responding" still triggers after FROZEN_AFTER even before first beat.
        let mut hung = super::FreezeState::new(2_000);
        assert!(!hung.check(2_002, true, false, false, 0, 0));
        assert!(!hung.check(2_002 + super::FROZEN_AFTER - 1, true, false, false, 0, 0));
        assert!(hung.check(2_002 + super::FROZEN_AFTER, true, false, false, 0, 0));
        // Clearing the hung flag recovers.
        assert!(!hung.check(2_030, false, false, false, 0, 0));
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
