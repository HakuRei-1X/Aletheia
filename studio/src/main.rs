#![cfg_attr(windows, windows_subsystem = "windows")]
//! Aletheia: the Tauri front end. The page asks for things through
//! commands; pictures come back over the `slenvy://` protocol.
mod celine;
mod safety_report;
mod references;
mod deliver;
mod drafts;
mod edit;
mod frames;
mod exact;
mod gameplay;
mod library;
mod stream;
mod native;
#[cfg(windows)]
mod native_draft;
mod player;
mod speech;
mod tracks;
mod view;
mod whisper_models;
mod updater;
mod crash;
mod terms;
mod discord;

use edit::{update, DragRequest, DragResult, Edit, Session, Update};
use frames::Frames;
use player::{Player, Started};
use std::{path::{Path, PathBuf}, sync::{Arc, Mutex}};
use tauri::{http, Manager, State};

// Studio's general and AI settings update different keys in the same file.
static PREFERENCE_WRITES: Mutex<()> = Mutex::new(());

struct App {
    session: Mutex<Option<Session>>,
    frames: Arc<Frames>,
    exact: exact::Exact,
    player: Player,
    drafts: Mutex<drafts::Drafts>,
    deliver: deliver::Deliver,
    stream: stream::Stream,
    captions: speech::Job,
    chat: Mutex<Option<ActiveTurn>>,
    gameplay_mask: gameplay::Job,
    lyrics_draft: Mutex<Option<speech::Draft>>,
}

/// Locks even after a panic poisoned the mutex: crash.rs lets the user keep
/// working, so a recovered panic must not take every later command down.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn with_session<T>(app: &App, f: impl FnOnce(&mut Session) -> Result<T, String>) -> Result<T, String> {
    let mut session = lock(&app.session);
    f(session.as_mut().ok_or("Open a project first.")?)
}

fn with_same_session<T>(
    app: &App, id: u64, f: impl FnOnce(&mut Session) -> Result<T, String>,
) -> Result<T, String> {
    with_session(app, |session| {
        if session.id() != id { return Err("The project changed while this operation was running.".into()); }
        f(session)
    })
}

fn refresh_project(app: &App, session: &Session) {
    app.exact.invalidate();
    app.player.pause();
    app.player.set_project(&session.project);
    app.frames.set_project(session.project.clone());
}

fn replace_session(app: &App, session: Session) -> Update {
    install_session(app, &mut lock(&app.session), session)
}

// Lock order: session, then chat (see `celine`).
fn install_session(app: &App, current: &mut Option<Session>, session: Session) -> Update {
    app.captions.cancel();
    app.gameplay_mask.cancel();
    stop_turn(&app.chat);
    *app.lyrics_draft.lock().unwrap() = None;
    app.drafts.lock().unwrap().clear();
    let opened = update(&session);
    refresh_project(app, &session);
    *current = Some(session);
    opened
}

/// Opens a project file: the path given, or one picked in a dialog.
#[tauri::command]
fn ai_settings() -> celine::AiStatus { celine::status() }

#[tauri::command]
fn set_ai_settings(prefs: sl_envy_engine::assistant::AiPrefs) -> Result<celine::AiStatus, String> {
    let _write = PREFERENCE_WRITES.lock().unwrap();
    sl_envy_engine::assistant::save_ai_prefs(&prefs)?;
    Ok(celine::status())
}

/// Picks the runtime folder (kind "folder") or a GGUF model file.
#[tauri::command]
fn pick_ai_path(kind: String) -> Option<String> {
    let dialog = rfd::FileDialog::new();
    let picked = if kind == "folder" { dialog.set_title("Folder with llama-completion.exe and model.gguf").pick_folder() }
        else { dialog.add_filter("GGUF model", &["gguf"]).pick_file() };
    picked.map(|p| p.display().to_string())
}

#[tauri::command]
fn open_project(app: State<'_, App>, path: Option<String>) -> Result<Option<Update>, String> {
    let path = match path {
        Some(path) => PathBuf::from(path),
        None => match rfd::FileDialog::new().add_filter("Aletheia project", &["json", "lyricsproj"]).pick_file() {
            Some(path) => path,
            None => return Ok(None),
        },
    };
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lyricsproj")) {
        // Old web-editor archives open as a new, unsaved project; the
        // .lyricsproj itself is never written to.
        let report = sl_envy_engine::legacy::import(&path)?;
        let legacy_report = edit::LegacyReport {
            archive: path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            notices: report.notices,
            media_directory: report.media_directory.map(|folder| folder.display().to_string()),
            clips: report.project.clips.len(),
            captions: report.project.lyrics.len(),
        };
        let mut session = Session::new_project();
        session.adopt(report.project);
        let mut opened = replace_session(&app, session);
        opened.legacy_report = Some(legacy_report);
        return Ok(Some(opened));
    }
    let session = Session::open(path.clone())?;
    library::remember(&path, &session.project.name);
    Ok(Some(replace_session(&app, session)))
}

/// Starts a new, empty project.
#[tauri::command]
fn new_project(app: State<'_, App>) -> Update {
    replace_session(&app, Session::new_project())
}

fn is_audio_file(path: &Path) -> bool {
    path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext|
        sl_envy_engine::import::AUDIO.iter().any(|audio| ext.eq_ignore_ascii_case(audio)))
}

fn prepare_media(
    paths: Vec<PathBuf>, at: f64, audio_only: bool,
) -> (Vec<sl_envy_engine::import::Imported>, Vec<String>) {
    use sl_envy_engine::import;
    if !audio_only { return import::prepare(&paths, at); }

    let (audio, other): (Vec<_>, Vec<_>) = paths.into_iter().partition(|path| is_audio_file(path));
    let (items, mut errors) = import::prepare(&audio, at);
    errors.extend(other.iter().map(|path| format!("{}: not a supported audio file", path.display())));
    (items, errors)
}

/// Picks videos, sounds or pictures and adds them (sounds and pictures at
/// the playhead). The Audio page can restrict the picker to sounds.
#[tauri::command]
async fn import_media(app: State<'_, App>, at: f64, audio_only: Option<bool>) -> Result<Option<serde_json::Value>, String> {
    use sl_envy_engine::import;
    let id = with_session(&app, |session| Ok(session.id()))?;
    let audio_only = audio_only.unwrap_or(false);
    let dialog = rfd::AsyncFileDialog::new();
    let dialog = if audio_only {
        dialog.set_title("Add audio tracks").add_filter("Audio", import::AUDIO)
    } else {
        let dialog = match library::medal_folder() {
            Some(medal) => dialog.set_directory(medal),
            None => dialog,
        };
        let all: Vec<&str> = [import::VIDEO, import::AUDIO, import::IMAGE].concat();
        dialog.add_filter("Media", &all).add_filter("Video", import::VIDEO)
            .add_filter("Audio", import::AUDIO).add_filter("Pictures", import::IMAGE)
    };
    let Some(paths) = dialog.pick_files().await else { return Ok(None) };
    let paths: Vec<PathBuf> = paths.into_iter().map(|f| f.path().to_path_buf()).collect();
    let (items, errors) = tauri::async_runtime::spawn_blocking(move || prepare_media(paths, at, audio_only))
        .await.map_err(|e| e.to_string())?;
    with_same_session(&app, id, |session| {
        let added = session.import(items);
        if added > 0 { refresh_project(&app, session); }
        Ok(Some(serde_json::json!({ "update": update(session), "added": added, "errors": errors })))
    })
}

#[tauri::command]
async fn import_song(app: State<'_, App>) -> Result<Option<Update>, String> {
    use sl_envy_engine::{import, media};
    let (id, previous_song) = with_session(&app, |session| Ok((session.id(), session.project.song.clone())))?;
    let Some(file) = rfd::AsyncFileDialog::new().set_title("Choose the main song")
        .add_filter("Audio", import::AUDIO).pick_file().await else { return Ok(None) };
    let path = file.path().to_path_buf();
    if !is_audio_file(&path) { return Err("Choose a supported audio file.".into()); }
    let (path, duration) = tauri::async_runtime::spawn_blocking(move || {
        media::probe_audio_duration(&path).map(|duration| (path, duration))
    }).await.map_err(|e| e.to_string())??;
    with_same_session(&app, id, |session| {
        if session.project.song != previous_song { return Err("The main song changed while this file was loading.".into()); }
        if !session.import_song(path, duration) { return Ok(None); }
        refresh_project(&app, session);
        Ok(Some(update(session)))
    })
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 3 <= bytes.len() {
            out.push(u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?, 16).ok()?);
            i += 3;
        } else {
            out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// What the page needs to play the edit with its own video decoder.
#[tauri::command]
fn native_plan(app: State<'_, App>) -> Result<native::Plan, String> { with_session(&app, |s| Ok(native::plan(&s.project))) }

/// Where the viewer's picture stream is served.
#[tauri::command]
fn stream_url(app: State<'_, App>) -> String { app.stream.url.clone() }

#[tauri::command]
fn places() -> library::Places { library::places() }

/// Bookmarks a folder: the one given, or one picked in a dialog.
#[tauri::command]
fn add_bookmark(path: Option<String>) -> Result<Option<library::Places>, String> {
    let path = match path { Some(p) => PathBuf::from(p), None => match rfd::FileDialog::new().set_title("Bookmark a folder").pick_folder() { Some(p) => p, None => return Ok(None) } };
    library::add_bookmark(&path).map(Some)
}

#[tauri::command]
fn remove_bookmark(path: String) -> Result<library::Places, String> { library::remove_bookmark(&path) }

#[tauri::command]
fn choose_medal_folder() -> Result<Option<library::Places>, String> {
    let mut dialog = rfd::FileDialog::new().set_title("Folder where Medal saves your clips");
    if let Some(medal) = library::medal_folder() { dialog = dialog.set_directory(medal); }
    let Some(path) = dialog.pick_folder() else { return Ok(None) };
    library::set_medal_folder(&path)?;
    Ok(Some(library::places()))
}

#[tauri::command]
async fn list_folder(path: String) -> Result<Vec<library::Clip>, String> {
    tauri::async_runtime::spawn_blocking(move || library::list(std::path::Path::new(&path))).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn clip_durations(paths: Vec<String>) -> Result<Vec<(String, Option<f64>)>, String> {
    tauri::async_runtime::spawn_blocking(move || library::durations(paths)).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn pick_videos() -> Option<Vec<String>> {
    rfd::AsyncFileDialog::new().set_title("Open video")
        .add_filter("Video", sl_envy_engine::import::VIDEO).pick_files().await
        .map(|files| files.iter().map(|f| f.path().display().to_string()).collect())
}

/// Probe outside the session lock. A delayed import must never target a different project.
#[tauri::command]
async fn import_paths(app: State<'_, App>, paths: Vec<String>, at: f64,
    replace: Option<bool>, session_id: Option<u64>, revision: Option<u64>) -> Result<serde_json::Value, String> {
    use sl_envy_engine::import;
    let replace = replace.unwrap_or(false);
    let initial = app.session.lock().unwrap().as_ref().map(Session::id);
    if session_id.is_some() && session_id != initial { return Err("The open project changed.".into()); }
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    let (items, errors) = tauri::async_runtime::spawn_blocking(move || import::prepare(&paths, at))
        .await.map_err(|e| e.to_string())?;
    let mut current = app.session.lock().unwrap();
    if current.as_ref().map(Session::id) != initial { return Err("The open project changed.".into()); }
    if replace {
        if !errors.is_empty() { return Err(errors.join("; ")); }
        let mut next = video_project(items)?;
        if let Some(previous) = current.as_mut() {
            if revision != Some(previous.revision()) || session_id != initial {
                return Err("The project changed. Choose the video again.".into());
            }
            previous.history.sync(true)?;
        }
        next.history.sync(true)?;
        let added = next.project.clips.len();
        let opened = install_session(&app, &mut current, next);
        return Ok(serde_json::json!({ "update": opened, "added": added, "errors": errors }));
    }
    let session = current.get_or_insert_with(Session::new_project);
    let added = session.import(items);
    if added > 0 { refresh_project(&app, session); }
    Ok(serde_json::json!({ "update": update(session), "added": added, "errors": errors }))
}

fn video_project(items: Vec<sl_envy_engine::import::Imported>) -> Result<Session, String> {
    use sl_envy_engine::import::{add, Imported};
    let Some(Imported::Video(first)) = items.first() else { return Err("Choose a video file.".into()); };
    if items.iter().any(|item| !matches!(item, Imported::Video(_))) {
        return Err("Choose only video files for a new video project.".into());
    }
    let mut project = sl_envy_engine::model::Project {
        name: first.path.file_stem().map(|s| s.to_string_lossy().into_owned())
            .filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "New video project".into()),
        ..Default::default()
    };
    add(&mut project, items);
    let mut next = Session::new_project();
    next.adopt(project);
    Ok(next)
}

#[test]
fn new_video_project_keeps_duplicate_sources_independently_selectable() {
    use sl_envy_engine::{import::Imported, model::Clip, items::Item};
    assert!(video_project(vec![]).is_err());
    let clip: Clip = serde_json::from_value(serde_json::json!({
        "path":"Evening.mp4", "name":"Evening", "source_start":0, "source_end":3, "fps":30,
        "width":1280, "height":720, "has_audio":false
    })).unwrap();
    let session = video_project(vec![Imported::Video(clip.clone()), Imported::Video(clip)]).unwrap();
    assert_eq!(session.project.name, "Evening");
    let view = view::ProjectView::new(&session.project, None);
    assert_eq!(view.media.len(), 2);
    assert!(matches!(view.media[1].id, Some(Item::Clip(1))));
}

fn pick_srt() -> Result<Option<Vec<sl_envy_engine::model::Lyric>>,String> {
    let Some(path) = rfd::FileDialog::new().add_filter("Subtitles", &["srt"]).pick_file() else { return Ok(None) };
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let lines = sl_envy_engine::srt::parse_srt(&text);
    if lines.is_empty() { return Err("That file has no captions in it.".into()); }
    Ok(Some(lines))
}

#[derive(serde::Deserialize)]
struct WrittenLine { start: f64, end: f64, text: String }

/// Lyrics the user wrote and timed by hand (no AI), as one undoable step.
#[tauri::command]
fn set_lyrics(app: State<'_, App>, lines: Vec<WrittenLine>) -> Result<Update, String> {
    let mut cues = Vec::new();
    for line in lines {
        let text = line.text.trim();
        if text.is_empty() || !line.start.is_finite() || !line.end.is_finite() { continue; }
        let start = line.start.max(0.0);
        let end = line.end.max(start + 0.05);
        cues.push(serde_json::from_value::<sl_envy_engine::model::Lyric>(serde_json::json!({ "start": start, "end": end, "text": text }))
            .map_err(|e| e.to_string())?);
    }
    if cues.is_empty() { return Err("Write at least one line.".into()); }
    cues.sort_by(|a, b| a.start.total_cmp(&b.start));
    with_session(&app, |session| {
        if session.project.lock_lyrics { return Err("The lyrics are locked.".into()); }
        let cues = fit_written(cues, lyric_bound(&session.project));
        if cues.is_empty() { return Err("Those lines don't fit inside the video.".into()); }
        replace_lyrics(session, cues);
        refresh_project(&app, session);
        Ok(update(session))
    })
}

/// Where written lyrics must end: the timeline without its current lyrics,
/// so old lines past the video never stretch the limit. 0 when unknown.
fn lyric_bound(project: &sl_envy_engine::model::Project) -> f64 {
    let mut bare = project.clone();
    bare.lyrics.clear();
    bare.duration()
}

/// Sorted lines clamped inside `bound` (when known), each ending by the
/// next start; lines with no room left are dropped.
fn fit_written(mut cues: Vec<sl_envy_engine::model::Lyric>, bound: f64) -> Vec<sl_envy_engine::model::Lyric> {
    if bound > 0.0 { for cue in &mut cues { cue.start = cue.start.min(bound); cue.end = cue.end.min(bound); } }
    for i in 1..cues.len() { let next = cues[i].start; if cues[i - 1].end > next { cues[i - 1].end = next; } }
    cues.retain(|c| c.end - c.start >= 0.05 - 1e-9);
    cues
}

#[test]
fn written_lyrics_stay_inside_the_video_even_past_old_lyrics() {
    use sl_envy_engine::model::{Lyric, Project};
    let cue = |start: f64, end: f64| serde_json::from_value::<Lyric>(serde_json::json!({ "start": start, "end": end, "text": "line" })).unwrap();
    let mut project: Project = serde_json::from_value(serde_json::json!({
        "fps": 30, "clips": [{ "path": "a.mp4", "name": "a", "source_start": 0, "source_end": 10, "width": 320, "height": 180, "fps": 30, "has_audio": false }]
    })).unwrap();
    // An older line past the video must not widen the limit.
    project.lyrics.push(cue(11.0, 14.0));
    assert_eq!(project.full_duration(), 14.0);
    assert_eq!(lyric_bound(&project), 10.0);
    // Spread evenly's eight lines from 8.80 s all fit and keep their times.
    let spread: Vec<Lyric> = (0..8).map(|i| cue(8.8 + 0.15 * i as f64, 8.8 + 0.15 * (i + 1) as f64)).collect();
    let kept = fit_written(spread, lyric_bound(&project));
    assert_eq!(kept.len(), 8);
    assert!(kept.iter().all(|c| c.start >= 8.8 - 1e-9 && c.end <= 10.0 + 1e-9 && c.end > c.start));
    // The old 1.0 spread (10.00-10.20, 10.20-10.25) is clamped or dropped, never saved past the end.
    let old = vec![cue(9.8, 10.0), cue(10.0, 10.2), cue(10.2, 10.25)];
    let kept = fit_written(old, lyric_bound(&project));
    assert_eq!(kept.len(), 1);
    assert!(kept.iter().all(|c| c.end <= 10.0));
}

/// Replaces the captions with an .srt file, as one undoable step.
#[tauri::command]
fn import_srt(app: State<'_, App>) -> Result<Option<Update>, String> {
    let id = with_session(&app, |session| {
        if session.project.lock_lyrics { return Err("The lyrics are locked.".into()); }
        Ok(session.id())
    })?;
    let Some(lines) = pick_srt()? else { return Ok(None) };
    with_same_session(&app, id, |session| {
        if session.project.lock_lyrics { return Err("The lyrics are locked.".into()); }
        replace_lyrics(session, lines);
        refresh_project(&app, session);
        Ok(Some(update(session)))
    })
}

/// Writes the captions to an .srt file.
#[tauri::command]
fn export_srt(app: State<'_, App>) -> Result<Option<String>, String> {
    let (name, text) = with_session(&app, |s| Ok((s.project.name.clone(), sl_envy_engine::srt::to_srt(&s.project.lyrics))))?;
    let Some(path) = rfd::FileDialog::new().add_filter("Subtitles", &["srt"]).set_file_name(format!("{name}.srt")).save_file() else { return Ok(None) };
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
fn recent_projects() -> Vec<library::Recent> { library::recent() }

fn recovery_action(app: &App, action: library::RecoveryAction<'_>) -> Result<Vec<library::Draft>, String> {
    let current = app.session.lock().unwrap();
    let protected = current.as_ref().into_iter()
        .flat_map(|session| [session.history.draft.as_deref(), session.path.as_deref()])
        .flatten().collect::<Vec<_>>();
    library::recovery(&sl_envy_engine::storage::data_dir(), action, &protected)
}

#[tauri::command]
fn autosaves(app: State<'_, App>) -> Result<Vec<library::Draft>, String> {
    recovery_action(&app, library::RecoveryAction::List)
}

#[tauri::command]
fn rename_autosave(app: State<'_, App>, path: String, name: String) -> Result<Vec<library::Draft>, String> {
    recovery_action(&app, library::RecoveryAction::Rename { path: Path::new(&path), name: &name })
}

#[tauri::command]
fn remove_autosave(app: State<'_, App>, path: String) -> Result<Vec<library::Draft>, String> {
    recovery_action(&app, library::RecoveryAction::Remove { path: Path::new(&path) })
}

/// Reopens an autosaved draft as an unsaved project; later autosaves keep
/// writing to the same draft.
#[tauri::command]
fn open_autosave(app: State<'_, App>, path: String) -> Result<Update, String> {
    let draft = library::recovery_path(&sl_envy_engine::storage::data_dir(), Path::new(&path))?;
    let mut session = Session::open(draft.clone())?;
    session.path = None;
    let project = session.project.clone();
    session.history.recovered(&project);
    session.history.draft = Some(draft);
    Ok(replace_session(&app, session))
}

/// The native project or legacy archive named on the command line.
#[tauri::command]
fn startup_project(app: State<'_, App>) -> Result<Option<Update>, String> {
    match std::env::args().nth(1).filter(|arg| Path::new(arg).extension().is_some_and(|ext|
        ext.eq_ignore_ascii_case("json") || ext.eq_ignore_ascii_case("lyricsproj"))) {
        Some(path) => open_project(app, Some(path)),
        None => Ok(None),
    }
}

/// Asks for the picture at `at`. Only the newest request is rendered; the page
/// hears a `frame` event when it is ready.
#[tauri::command]
fn request_frame(app: State<'_, App>, at: f64, width: u32, height: u32, draft: Option<bool>) {
    app.player.retire_preroll();
    app.frames.request(at, width, height, draft.unwrap_or(false));
}

/// Gives Céline's own window the system acrylic backdrop, so the desktop
/// behind it is genuinely blurred (a CSS blur cannot see outside the page).
/// Returns false where Windows cannot do it; the page then stays opaque.
#[tauri::command]
fn celine_glass(window: tauri::WebviewWindow) -> bool {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct Margins { left: i32, right: i32, top: i32, bottom: i32 }
        #[link(name = "dwmapi")]
        extern "system" {
            fn DwmSetWindowAttribute(hwnd: isize, attribute: u32, value: *const core::ffi::c_void, size: u32) -> i32;
            fn DwmExtendFrameIntoClientArea(hwnd: isize, margins: *const Margins) -> i32;
        }
        if window.label() != "celine" { return false; }
        let Ok(hwnd) = window.hwnd() else { return false };
        let hwnd = hwnd.0 as isize;
        let dark: i32 = 1;
        let acrylic: i32 = 3; // DWMSBT_TRANSIENTWINDOW
        let all = Margins { left: -1, right: -1, top: -1, bottom: -1 };
        // SAFETY: plain DWM calls on this window's own live handle with correctly sized values.
        unsafe {
            DwmSetWindowAttribute(hwnd, 20, &dark as *const i32 as *const _, 4);
            if DwmExtendFrameIntoClientArea(hwnd, &all) != 0 { return false; }
            DwmSetWindowAttribute(hwnd, 38, &acrylic as *const i32 as *const _, 4) == 0
        }
    }
    #[cfg(not(windows))]
    { let _ = window; false }
}

/// Where an item lands while it is dragged (nothing changes until `edit`).
#[tauri::command]
fn drag(app: State<'_, App>, request: DragRequest) -> Result<DragResult, String> {
    with_session(&app, |session| session.drag(&request))
}

#[tauri::command]
fn copy_clip(app: State<'_, App>, index: usize, session_id: u64) -> Result<(), String> {
    with_same_session(&app, session_id, |session| session.copy_clip(index))
}

/// The inspector's properties for one item, or None when it is gone.
#[tauri::command]
fn inspect(app: State<'_, App>, item: sl_envy_engine::items::Item) -> Result<Option<sl_envy_engine::inspect::Inspection>, String> {
    with_session(&app, |session| Ok(sl_envy_engine::inspect::inspect(&session.project, item)))
}

/// Return little-endian duration, frame count, tile width and height, then RGB24 pixels.
/// Only project video paths are sampled. A project switch cancels outstanding seeks.
#[tauri::command]
async fn filmstrip(app: tauri::AppHandle, path: String) -> Result<tauri::ipc::Response, String> {
    use sl_envy_engine::filmstrip::{self, FRAMES, WIDTH, HEIGHT};
    let path = PathBuf::from(path);
    let session_id = with_session(&app.state::<App>(), |s| {
        if !s.project.clips.iter().any(|clip| clip.path == path) {
            return Err("That video is no longer in this project.".into());
        }
        Ok(s.id())
    })?;
    tauri::async_runtime::spawn_blocking(move || {
        let current = || with_session(&app.state::<App>(), |s| Ok(s.id() == session_id)).unwrap_or(false);
        let (rgb, duration) = filmstrip::sample(&path, current).ok_or("No video samples available.")?;
        let mut data = Vec::with_capacity(20 + rgb.len());
        data.extend(duration.to_le_bytes());
        for n in [FRAMES, WIDTH, HEIGHT] { data.extend((n as u32).to_le_bytes()); }
        data.extend(rgb);
        Ok(tauri::ipc::Response::new(data))
    }).await.map_err(|error| error.to_string())?
}

/// The waveform of one of the project's sound sources, decoded once.
#[tauri::command]
async fn waveform(app: State<'_, App>, path: String) -> Result<Option<serde_json::Value>, String> {
    let path = PathBuf::from(path);
    let known = with_session(&app, |s| {
        let p = &s.project;
        Ok(p.clips.iter().map(|c| &c.path).chain(p.audio_tracks.iter().map(|t| &t.path)).chain(p.song.iter()).any(|x| *x == path))
    })?;
    if !known { return Err("That file is not part of this project.".into()); }
    // Studio's timeline owns the bounded, session-scoped source cache.
    let wave = tauri::async_runtime::spawn_blocking(move || sl_envy_engine::waveform::decode(&path))
        .await.map_err(|e| e.to_string())?;
    Ok(wave.map(|w| serde_json::json!({ "peaks": w.peaks, "pps": w.pps })))
}

#[derive(Clone, Default)]
struct ActiveTurn {
    id: u64,
    stop: Arc<std::sync::atomic::AtomicBool>,
    speech: speech::Job,
}

struct TurnGuard<'a> {
    slot: &'a Mutex<Option<ActiveTurn>>,
    stop: Arc<std::sync::atomic::AtomicBool>,
}

impl Drop for TurnGuard<'_> {
    // Frees the slot only if it still holds this turn: a project switch may
    // already have stopped it and a new turn may be running.
    fn drop(&mut self) {
        let mut slot = lock(self.slot);
        if slot.as_ref().is_some_and(|turn| Arc::ptr_eq(&turn.stop, &self.stop)) { slot.take(); }
    }
}

/// Stops and cancels the running Céline turn (if any) and frees the slot.
fn stop_turn(slot: &Mutex<Option<ActiveTurn>>) {
    if let Some(turn) = lock(slot).take() {
        turn.stop.store(true, std::sync::atomic::Ordering::Release);
        turn.speech.cancel();
    }
}

#[tauri::command]
fn cancel_celine(app: State<'_, App>, turn_id: u64) -> bool {
    let active = lock(&app.chat);
    if let Some(turn) = active.as_ref().filter(|t| t.id == turn_id) {
        turn.stop.store(true, std::sync::atomic::Ordering::Release);
        turn.speech.cancel();
        return true;
    }
    false
}

/// One chat turn with Céline. Drafts stay here until kept or dropped.
#[tauri::command]
async fn celine(handle: tauri::AppHandle, app: State<'_, App>, request: String, history: Vec<String>, playhead: f64,
    selected_clip: Option<usize>, selected_audio: Option<usize>, selection: Option<sl_envy_engine::items::Item>, options:Option<celine::commands::Options>, turn_id: Option<u64>) -> Result<celine::Answer, String> {
    let active = ActiveTurn { id: turn_id.unwrap_or_default(), ..Default::default() };
    {
        let mut slot = lock(&app.chat);
        if slot.is_some() { return Err("Céline is already working.".into()); }
        *slot = Some(active.clone());
    }
    let _guard = TurnGuard { slot: &app.chat, stop: active.stop.clone() };
    use sl_envy_engine::items::Item;
    let selection=selection.or_else(||selected_clip.map(Item::Clip)).or_else(||selected_audio.map(Item::Audio));
    if let Some(follow)=drafts::FollowUp::parse(&request) {
        // Lock order: session, then chat, as in `install_session`.
        let mut session = lock(&app.session);
        let _publish = lock(&app.chat);
        if active.stop.load(std::sync::atomic::Ordering::Acquire) { return Err("Request cancelled.".into()); }
        let s = session.as_mut().ok_or("Open a project first.")?;
        return lock(&app.drafts).follow(s,follow,&request);
    }
    let (base,project,context)=with_session(&app,|s|{
        if selection.is_some_and(|item|!item.exists(&s.project)){return Err("Select the item again.".into());}
        Ok((drafts::Base::from(&*s),s.project.clone(),app.drafts.lock().unwrap().context(selection,s)))
    })?;
    let stop = active.stop.clone();
    let (mut turn, patches) = tauri::async_runtime::spawn_blocking(move ||
        sl_envy_engine::assistant::with_turn(active.id, active.stop, || {
            sl_envy_engine::assistant::check_turn()?;
            celine::step(&handle, "Reading your project");
            let turn = celine::ask(&handle, &active.speech, &request, &history, &project, playhead, &context,&options.unwrap_or_default())?;
            let patches = turn.drafts.iter().map(|d| drafts::Patch::between(&project, &d.project, &turn.steps).map(|p|p.depending_on(&project,&turn.dependencies).with_targets(&turn.steps,turn.targets).traced(d.writes.clone())))
                .collect::<Result<Vec<_>,String>>()?;
            Ok::<_,String>((turn, patches))
        })
    ).await.map_err(|e| e.to_string())??;
    // Lock order: session, then chat, as in `install_session`.
    let mut session = lock(&app.session);
    let _publish = lock(&app.chat);
    if stop.load(std::sync::atomic::Ordering::Acquire) { return Err("Request cancelled.".into()); }
    let s = session.as_mut().ok_or("Open a project first.")?;
    {
        if s.id() != base.session { return Err("The open project changed. Ask again.".into()); }
        if s.revision() != base.revision {
            if patches.is_empty() { return Err("The project changed while Céline was working. Ask again.".into()); }
            for patch in &patches { patch.check(&s.project)?; }
            // Review targets refer to the old timeline.
            turn.review.clear();
        }
        let mut held = lock(&app.drafts);
        let group = held.next_group();
        if turn.drafts.len()>1 {held.mark_choices(group);}
        let views = turn.drafts.into_iter().zip(patches).map(|(draft,patch)| {
            let step_numbers=patch.step_numbers();
            let id = held.store(s.id(),group,patch,&draft.title,&draft.lines);
            celine::DraftView { id, group, step_numbers, title: draft.title, lines: draft.lines, review: std::mem::take(&mut turn.review) }
        }).collect();
        Ok(celine::Answer { reply: turn.reply, drafts: views, action: turn.action, spotlight: turn.spotlight,
            seek: turn.seek, matches: turn.matches })
    }
}

/// Shows a draft in the viewer without changing the project (None: stop).
#[tauri::command]
fn preview_draft(app: State<'_, App>, id: Option<u32>) -> Result<(), String> {
    with_session(&app, |session| {
        let project = match id {
            Some(id) => app.drafts.lock().unwrap().get(session, id)?,
            None => session.project.clone(),
        };
        app.player.pause();
        app.exact.invalidate();
        app.player.set_project(&project);
        app.frames.set_project(project);
        Ok(())
    })
}

/// Keeps a draft as one undoable edit.
#[tauri::command]
fn keep_draft(app: State<'_, App>, id: u32) -> Result<Update, String> {
    with_session(&app, |session| {
        let project = app.drafts.lock().unwrap().get(session, id)?;
        session.adopt(project);
        app.drafts.lock().unwrap().kept(id,session.history.checkpoint());
        refresh_project(&app, session);
        Ok(update(session))
    })
}

/// The song's artist and title from its tags or file name.
#[tauri::command]
fn lyric_guess(app: State<'_, App>) -> Result<serde_json::Value, String> {
    let (query, seconds) = with_session(&app, |s| Ok((sl_envy_engine::lyric_check::guess(&s.project), s.project.song_duration)))?;
    Ok(serde_json::json!({ "query": query, "seconds": seconds }))
}

/// Searches the online lyrics database and marks the likeliest match.
#[tauri::command]
async fn lyric_search(query: String, title: String, seconds: Option<f64>) -> Result<serde_json::Value, String> {
    use sl_envy_engine::lyric_check as lc;
    let found = tauri::async_runtime::spawn_blocking(move || lc::search(&query)).await.map_err(|e| e.to_string())??;
    let best = lc::best(&found, &lc::Query { artist: String::new(), title }, seconds);
    Ok(serde_json::json!({ "found": found, "best": best }))
}

/// Lines a published lyric up with the project's lyric lines.
#[tauri::command]
fn lyric_check(app: State<'_, App>, plain: Option<String>, synced: Option<String>) -> Result<serde_json::Value, String> {
    use sl_envy_engine::lyric_check as lc;
    let candidate = lc::Candidate { id: 0, title: String::new(), artist: String::new(), album: None, duration: None, plain, synced, instrumental: false };
    let published = lc::lines(&candidate);
    let transcript = with_session(&app, |s| Ok(s.project.lyrics.iter().map(|l| l.text.clone()).collect::<Vec<_>>()))?;
    let check = lc::check(&transcript, &published);
    Ok(serde_json::json!({ "check": check, "published": published }))
}

/// Freezes the current project and settings into a queued MP4 export.
#[tauri::command]
async fn export_video(
    handle: tauri::AppHandle, app: State<'_, App>, platform: String, quality: String, multiplier: f64, hardware: bool,
) -> Result<Option<deliver::Snapshot>, String> {
    let settings = deliver::settings(&platform, &quality, multiplier)?;
    let mut project = with_session(&app, |s| Ok(s.project.clone()))?;
    if let (true, Some(song), None) = (project.end_at_audio, &project.song, project.song_duration) {
        let song = song.clone();
        let seconds = tauri::async_runtime::spawn_blocking(move || sl_envy_engine::media::probe_audio_duration(&song))
            .await.map_err(|e| e.to_string())?
            .map_err(|e| format!("Could not read main song length: {e}"))?;
        project.song_duration = Some(seconds);
    }
    if project.duration() <= 0.0 { return Err("There's nothing on the timeline to export.".into()); }
    let name = if project.name.trim().is_empty() { "Aletheia export".to_owned() } else { project.name.clone() };
    let Some(file) = rfd::AsyncFileDialog::new().set_title("Save export").add_filter("MP4", &["mp4"])
        .set_file_name(format!("{name}.mp4")).save_file().await else { return Ok(None) };
    let path = file.path().to_path_buf();
    if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("mp4")) {
        return Err("Choose a file name ending in .mp4.".into());
    }
    let request = sl_envy_engine::export::ExportRequest { project, path, hardware, settings };
    app.deliver.enqueue(&handle, request).map(Some)
}

#[tauri::command]
fn export_queue(app: State<'_, App>) -> deliver::Snapshot { app.deliver.snapshot() }

#[tauri::command]
fn cancel_export(app: State<'_, App>, handle: tauri::AppHandle, id: u64) -> Result<deliver::Snapshot, String> {
    app.deliver.cancel(&handle, id)
}

#[tauri::command]
fn remove_export(app: State<'_, App>, handle: tauri::AppHandle, id: u64) -> Result<deliver::Snapshot, String> {
    app.deliver.remove(&handle, id)
}

#[tauri::command]
fn retry_export(app: State<'_, App>, handle: tauri::AppHandle, id: u64) -> Result<deliver::Snapshot, String> {
    app.deliver.retry(&handle, id)
}

/// Shows an exported file in Explorer.
#[tauri::command]
fn reveal(path: String) {
    #[cfg(windows)]
    { let _ = sl_envy_engine::process_job::spawn_outside("explorer", [format!("/select,{path}")]); }
    #[cfg(not(windows))]
    { let _ = path; }
}

/// The Look page's settings for the whole video.
#[tauri::command]
fn look(app: State<'_, App>) -> Result<sl_envy_engine::inspect::Inspection, String> {
    with_session(&app, |s| Ok(sl_envy_engine::inspect::look(&s.project)))
}

#[tauri::command]
fn text_look(app: State<'_, App>, selected: Option<sl_envy_engine::items::Item>) -> Result<sl_envy_engine::text_look::View, String> {
    with_session(&app, |s| Ok(sl_envy_engine::text_look::view(&s.project, selected)))
}

#[tauri::command]
async fn pick_text_fill() -> Option<String> {
    rfd::AsyncFileDialog::new().set_title("Choose a video for text fill")
        .add_filter("Video", sl_envy_engine::import::VIDEO).pick_file().await
        .map(|file| file.path().display().to_string())
}

#[tauri::command]
fn video_look(app: State<'_, App>, selected: Option<sl_envy_engine::items::Item>) -> Result<sl_envy_engine::video_look::View, String> {
    with_session(&app, |s| Ok(sl_envy_engine::video_look::view(&s.project, selected)))
}

#[tauri::command]
fn motion_look(app: State<'_, App>, selected: Option<sl_envy_engine::items::Item>) -> Result<sl_envy_engine::motion_look::View, String> {
    with_session(&app, |s| Ok(sl_envy_engine::motion_look::view(&s.project, selected)))
}

#[tauri::command]
async fn motion_frame(
    app: State<'_, App>, clip: usize, mode: sl_envy_engine::motion_look::PreviewMode, at: f64, width: u32, height: u32,
) -> Result<tauri::ipc::Response, String> {
    let (project, at) = with_session(&app, |s| sl_envy_engine::motion_look::preview_project(&s.project, clip, mode, at))?;
    tauri::async_runtime::spawn_blocking(move ||
        sl_envy_engine::preview::still_jpeg(&project, width.clamp(64, 800), height.clamp(64, 800), at)
            .map(tauri::ipc::Response::new))
        .await.map_err(|failure| failure.to_string())?
}

/// The preferences panel's settings and the Whisper models on this PC.
#[tauri::command]
fn preferences() -> speech::PrefsView { speech::view() }

#[tauri::command]
fn set_preferences(changes: speech::PrefChanges) -> Result<speech::PrefsView, String> {
    persist_preferences(Some(changes))
}

#[tauri::command]
fn restore_preferences() -> Result<speech::PrefsView, String> {
    persist_preferences(None)
}

fn persist_preferences(changes: Option<speech::PrefChanges>) -> Result<speech::PrefsView, String> {
    let _write = PREFERENCE_WRITES.lock().unwrap();
    let view = speech::save(changes)?;
    sl_envy_engine::storage::set_autosave_seconds(view.prefs.autosave_seconds);
    Ok(view)
}

fn replace_lyrics(session: &mut Session, lines: Vec<sl_envy_engine::model::Lyric>) {
    let mut next = session.project.clone();
    next.lyrics = lines;
    session.adopt(next);
}

async fn transcribe_into<T>(
    app: &App, source: speech::Source, lyrics: bool, published: Option<Published>,
    use_draft: impl FnOnce(&mut Session, speech::Draft) -> Result<T, String>,
) -> Result<T, String> {
    let mut prefs = speech::prefs();
    // Published lyrics are placed on Whisper's single words, heard without lead-in.
    let output = published.as_ref().map(|_| (prefs.caption_mode.clone(), prefs.lead_in));
    if published.is_some() { prefs.caption_mode = "word".into(); prefs.lead_in = 0.0; }
    let (base, audio, run) = with_session(app, |session| {
        let base = speech::ReviewBase::capture(session.id(), &session.project)?;
        let audio = if lyrics { source.lyrics_input(&session.project)? } else { source.input(&session.project)? };
        let run = app.captions.begin();
        *app.lyrics_draft.lock().unwrap() = None;
        Ok((base, audio, run))
    })?;
    let range = match &audio {
        sl_envy_engine::transcribe::AudioSource::Track { start, end, .. } => (*start, *end),
        sl_envy_engine::transcribe::AudioSource::Timeline(project) => (0.0, project.duration()),
        sl_envy_engine::transcribe::AudioSource::File(_) => (0.0, f64::MAX),
    };
    let (run, lines) = tauri::async_runtime::spawn_blocking(move || {
        let lines = speech::recognize(audio, &run, &prefs, false);
        let lines = match (published, output) {
            (Some(published), Some((mode, lead))) => lines.and_then(|heard| sync_published(&heard, &published, range, &mode, lead)),
            _ => lines.map(|cues| (cues, 0)),
        };
        (run, lines)
    }).await.map_err(|error| error.to_string())?;
    with_session(app, |session| {
        let id = run.complete()?;
        let (lines, skipped) = lines?;
        if lines.is_empty() { return Err("Whisper didn't hear any words.".into()); }
        base.validate(session.id(), &session.project)?;
        use_draft(session, speech::Draft { id, base, lines, skipped })
    })
}

/// Published lyrics (from the lyrics database) to time to the audio instead
/// of using Whisper's own words.
#[derive(serde::Deserialize)]
struct Published { plain: Option<String>, synced: Option<String> }

/// Times published lyrics on Whisper's words inside `range`, returning the
/// cues and how many published lines fell outside the audio (shown for review).
fn sync_published(heard: &[sl_envy_engine::model::Lyric], published: &Published, range: (f64, f64), mode: &str, lead: f64)
    -> Result<(Vec<sl_envy_engine::model::Lyric>, usize), String> {
    if heard.is_empty() { return Err("Whisper didn't hear any words.".to_string()); }
    use sl_envy_engine::{lyric_sync, transcribe::Mode};
    let lines = lyric_sync::parse(published.plain.as_deref(), published.synced.as_deref());
    let mode = match mode { "word" => Mode::Word, "line" => Mode::Line, _ => Mode::Impact };
    // Use the real audio bounds when they are known (a track or the
    // timeline); only a file of unknown length is capped near the last heard word.
    let end = if range.1.is_finite() && range.1 < f64::MAX { range.1 } else {
        heard.iter().map(|w| w.end).fold(range.0, f64::max).max(range.0 + 1.0) + 30.0
    };
    lyric_sync::sync(heard, &lines, (range.0, end), mode, lead).map(|(cues, report)| (cues, report.skipped))
}

#[test]
fn published_timing_uses_the_known_track_end_and_reports_skipped_lines() {
    use sl_envy_engine::model::Lyric;
    // Four lines heard exactly; the last heard word ends at 5.76 s. A fifth
    // published line is timed at 49 s in a 60 s track.
    let words = ["alpha", "beta", "gamma", "delta", "echo", "foxtrot", "golf", "hotel", "india", "juliet", "kilo", "lima"];
    let heard: Vec<Lyric> = words.iter().enumerate().map(|(i, w)| serde_json::from_value(serde_json::json!({
        "start": 1.0 + 0.4 * i as f64, "end": 1.0 + 0.4 * i as f64 + 0.36, "text": w })).unwrap()).collect();
    assert!((heard.last().unwrap().end - 5.76).abs() < 1e-9);
    let published = Published { plain: None, synced: Some("[00:01.00] alpha beta gamma\n[00:02.20] delta echo foxtrot\n[00:03.40] golf hotel india\n[00:04.60] juliet kilo lima\n[00:49.00] mike november oscar".into()) };
    let (cues, skipped) = sync_published(&heard, &published, (0.0, 60.0), "line", 0.0).unwrap();
    assert_eq!((cues.len(), skipped), (5, 0), "{:?}", cues.iter().map(|c| (c.start, c.end, c.text.as_str())).collect::<Vec<_>>());
    assert!((cues[4].start - 49.0).abs() < 0.5 && cues[4].end <= 60.0, "{:?}", (cues[4].start, cues[4].end));
    // A file of unknown length is capped near the last heard word, and the
    // left-out line is reported instead of vanishing.
    let (cues, skipped) = sync_published(&heard, &published, (0.0, f64::MAX), "line", 0.0).unwrap();
    assert_eq!((cues.len(), skipped), (4, 1));
    // A line past the track's real end stays out, and is counted.
    let (cues, skipped) = sync_published(&heard, &published, (0.0, 30.0), "line", 0.0).unwrap();
    assert_eq!((cues.len(), skipped), (4, 1));
    assert!(cues.iter().all(|c| c.end <= 30.0));
}

/// Tools still generates captions immediately, as one undoable change.
#[tauri::command]
async fn generate_captions(app: State<'_, App>) -> Result<Update, String> {
    transcribe_into(&app, speech::Source::Timeline, false, None, |session, draft| {
        replace_lyrics(session, draft.lines);
        refresh_project(&app, session);
        Ok(update(session))
    }).await
}

/// The Lyrics page reviews all lines before replacing the current lyrics.
#[tauri::command]
async fn transcribe_lyrics(app: State<'_, App>, source: speech::Source, published: Option<Published>) -> Result<speech::Review, String> {
    transcribe_into(&app, source, true, published, |_, draft| {
        let review = draft.review();
        *app.lyrics_draft.lock().unwrap() = Some(draft);
        Ok(review)
    }).await
}

#[tauri::command]
fn apply_lyrics_draft(app: State<'_, App>, id: u64) -> Result<Update, String> {
    with_session(&app, |session| {
        let draft = {
            let mut held = app.lyrics_draft.lock().unwrap();
            let draft = held.as_ref().filter(|draft| draft.id == id)
                .ok_or("That transcription draft is gone. Transcribe again.")?;
            draft.base.validate(session.id(), &session.project)?;
            held.take().expect("validated transcription draft")
        };
        replace_lyrics(session, draft.lines);
        refresh_project(&app, session);
        Ok(update(session))
    })
}

#[tauri::command]
fn discard_lyrics_draft(app: State<'_, App>, id: u64) {
    let mut held = app.lyrics_draft.lock().unwrap();
    if held.as_ref().is_some_and(|draft| draft.id == id) {
        *held = None;
    }
}

#[tauri::command]
fn cancel_captions(app: State<'_, App>) { app.captions.cancel(); }

/// Finds the beats of the song so cuts can snap to them.
#[tauri::command]
async fn detect_beats(app: State<'_, App>, track: Option<usize>) -> Result<Update, String> {
    let (id, path) = with_session(&app, |s| {
        let path = speech::beat_source(&s.project, track).ok_or("Choose a playable track or add a song first.")?;
        Ok((s.id(), path))
    })?;
    let found = path.clone();
    let times = tauri::async_runtime::spawn_blocking(move || sl_envy_engine::beats::detect(&found)).await.map_err(|e| e.to_string())??;
    if times.is_empty() { return Err("No beats found in that source.".into()); }
    with_same_session(&app, id, |session| {
        if speech::beat_source(&session.project, track).as_deref() != Some(path.as_path()) {
            return Err("The audio source changed while beat detection was running.".into());
        }
        let mut next = session.project.clone();
        next.detected_beats.insert(path, times);
        session.adopt(next);
        app.exact.invalidate();
        app.frames.set_project(session.project.clone());
        app.player.set_project(&session.project);
        Ok(update(session))
    })
}

/// Applies an edit and returns the new project, or None when nothing changed.
#[tauri::command]
fn edit(app: State<'_, App>, edit: Edit) -> Result<Option<Update>, String> {
    with_session(&app, |session| {
        app.player.pause();
        if !session.apply(edit)? { return Ok(None); }
        app.player.set_project(&session.project);
        app.exact.invalidate();
        app.frames.set_project(session.project.clone());
        Ok(Some(update(session)))
    })
}

/// Plays from `at` with sound. Pictures arrive as `frame` events; `stopped`
/// comes when playback reaches the end.
#[tauri::command]
fn play(app: State<'_, App>, at: f64, width: u32, height: u32, muted: Option<bool>, volume: Option<f32>) -> Result<Started, String> {
    let project = app.frames.viewer_project().ok_or("Open a project first.")?;
    app.player.play(project, Arc::clone(&app.frames), at, width, height, muted.unwrap_or(false), volume.filter(|v| v.is_finite()).unwrap_or(0.9))
}

/// Paused on `at`: get playback from there ready in the background.
#[tauri::command]
fn preroll(app: State<'_, App>, at: f64, width: u32, height: u32) {
    if let Some(project) = app.frames.viewer_project() { app.player.preroll(project, at, width, height); }
}

#[tauri::command]
fn set_preview_muted(app: State<'_, App>, muted: bool) { app.player.set_muted(muted); }

#[tauri::command]
fn set_preview_volume(app: State<'_, App>, volume: f32) -> Result<(), String> {
    if !volume.is_finite() { return Err("Enter a valid preview volume.".into()); }
    app.player.set_volume(volume);
    Ok(())
}

/// Stops playback; returns where it stopped.
#[tauri::command]
fn pause(app: State<'_, App>) -> Option<f64> {
    app.player.pause()
}

/// What `save` needs before any dialog opens: the session it saves (so a
/// project opened meanwhile is never written to the old path) and whether it
/// must ask for a file.
fn save_plan(open: Option<(u64, bool)>, save_as: bool) -> Result<(u64, bool), String> {
    let (id, has_path) = open.ok_or("Open a project first.")?;
    Ok((id, save_as || !has_path))
}

/// Saves the project; `save_as` asks for a new file and keeps the old one.
#[tauri::command]
fn save(app: State<'_, App>, save_as: bool) -> Result<Option<Update>, String> {
    let open = lock(&app.session).as_ref().map(|s| (s.id(), s.path.is_some()));
    let (id, ask) = save_plan(open, save_as)?;
    let target = if ask {
        match rfd::FileDialog::new().add_filter("Aletheia project", &["json"])
            .set_file_name("Aletheia Project.json").save_file() {
            Some(path) => Some(path),
            None => return Ok(None),
        }
    } else { None };
    with_same_session(&app, id, |session| {
        session.save(target)?;
        if let Some(path) = &session.path { library::remember(path, &session.project.name); }
        Ok(Some(update(session)))
    })
}

fn main() {
    // Every helper (FFmpeg, Whisper, Céline's model, the browser view) joins
    // Aletheia's job: it shows under Aletheia in Task Manager and closes with it.
    let _ = sl_envy_engine::process_job::contain_children();
    tauri::Builder::default()
        .setup(|tauri_app| {
            discord::start();
            crash::install(tauri_app.handle());
            let handle = tauri_app.handle().clone();
            let frames = Arc::new(Frames::start(handle.clone()));
            let stream = stream::start(Arc::clone(&frames));
            tauri_app.manage(App {
                stream,
                session: Mutex::default(),
                frames,
                exact: exact::Exact::default(),
                player: Player::start(handle),
                drafts: Mutex::new(drafts::Drafts::default()),
                deliver: deliver::Deliver::default(),
                captions: speech::Job::default(),
                chat: Mutex::default(),
                gameplay_mask: gameplay::Job::default(),
                lyrics_draft: Mutex::default(),
            });
            // Autosave: drafts go to the shared Recovery folder on Classic's interval.
            sl_envy_engine::storage::set_autosave_seconds(library::autosave_seconds());
            let saver = tauri_app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_secs(5));
                if let Some(session) = lock(&saver.state::<App>().session).as_mut() { let _ = session.history.sync(false); }
            });
            Ok(())
        })
        .register_asynchronous_uri_scheme_protocol("slenvy", |ctx, request, responder| {
            let ok = |mime: &str, body: Vec<u8>, cache: &str| http::Response::builder()
                .header("Content-Type", mime).header("Cache-Control", cache)
                .header("Access-Control-Allow-Origin", "*").body(body).unwrap();
            let missing = || http::Response::builder().status(404).body(Vec::new()).unwrap();
            match request.uri().path() {
                "/frame" => {
                    let app = ctx.app_handle().state::<App>();
                    responder.respond(match app.frames.latest() { Some(jpeg) => ok("image/jpeg", jpeg.to_vec(), "no-store"), None => missing() });
                }
                "/thumb" => {
                    let query = request.uri().query().unwrap_or("").to_string();
                    std::thread::spawn(move || {
                        let path = query.split('&').find_map(|kv| kv.strip_prefix("path="))
                            .and_then(|v| percent_decode(v));
                        responder.respond(match path.map(|p| library::thumbnail(std::path::Path::new(&p))) {
                            Some(Ok(jpeg)) => ok("image/jpeg", jpeg, "max-age=86400"),
                            _ => missing(),
                        });
                    });
                }
                _ => responder.respond(missing()),
            }
        })
        .invoke_handler(tauri::generate_handler![exact::prepare_exact, exact::discard_exact, exact::exact_source, references::lookup_reference, references::has_web_search, safety_report::report_host, safety_report::send_safety_report, tracks::apply_tracks, preferences, set_preferences, restore_preferences, generate_captions, transcribe_lyrics, apply_lyrics_draft, discard_lyrics_draft, cancel_captions, cancel_celine, detect_beats, native_plan, stream_url, import_srt, export_srt, places, add_bookmark, remove_bookmark, choose_medal_folder, list_folder, clip_durations, pick_videos, import_paths, recent_projects, autosaves, rename_autosave, remove_autosave, open_autosave, ai_settings, set_ai_settings, pick_ai_path, celine::download_celine_model, open_project, startup_project, request_frame, preroll, set_lyrics, whisper_models::download_whisper_model, whisper_models::cancel_whisper_download, updater::check_update, updater::update_settings, updater::set_update_check, updater::later_update, updater::download_update, updater::cancel_update_download, updater::install_update, updater::open_release_page, crash::heartbeat, terms::terms_status, terms::accept_terms, terms::decline_terms, discord::set_activity, crash::force_close, crash::record_crash, crash::last_crash, crash::dismiss_crash, crash::crash_shown, crash::test_freeze, celine_glass, drag, edit, copy_clip, inspect, waveform, filmstrip, celine, preview_draft, keep_draft, new_project, import_media, import_song, lyric_guess, lyric_search, lyric_check, export_queue, export_video, cancel_export, remove_export, retry_export, reveal, look, text_look, pick_text_fill, video_look, motion_look, motion_frame, gameplay::generate_gameplay_mask, gameplay::gameplay_mask_progress, gameplay::cancel_gameplay_mask, save, play, pause, set_preview_muted, set_preview_volume])
        .run(tauri::generate_context!())
        .expect("Aletheia could not start");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_picker_rejects_pictures_the_general_picker_accepts() {
        // A picture has to exist: missing files are reported as unreadable.
        let dir = tempfile::tempdir().unwrap();
        let picture = dir.path().join("picture.png");
        std::fs::write(&picture, b"png").unwrap();
        let (items, errors) = prepare_media(vec![picture.clone()], 0.0, true);
        assert!(items.is_empty());
        assert_eq!(errors.len(), 1);
        let (items, errors) = prepare_media(vec![picture], 0.0, false);
        assert_eq!(items.len(), 1);
        assert!(errors.is_empty());
        assert!(is_audio_file(Path::new("song.WAV")));
    }

    #[test]
    fn reviewed_transcript_replacement_is_one_undo_step() {
        use sl_envy_engine::srt::parse_srt;

        let mut session = Session::new_project();
        replace_lyrics(&mut session, parse_srt("1\n00:00:01,000 --> 00:00:02,000\nOriginal\n"));
        replace_lyrics(&mut session, parse_srt(
            "1\n00:00:02,000 --> 00:00:03,000\nFirst\n\n2\n00:00:03,000 --> 00:00:04,000\nSecond\n",
        ));
        assert_eq!(session.project.lyrics.len(), 2);
        assert!(session.apply(Edit::Undo).unwrap());
        assert_eq!(session.project.lyrics.len(), 1);
        assert_eq!(session.project.lyrics[0].text, "Original");
        assert!(session.apply(Edit::Undo).unwrap());
        assert!(session.project.lyrics.is_empty());
    }

    #[test]
    fn switching_projects_stops_the_running_celine_turn() {
        use std::sync::atomic::Ordering;
        let slot = Mutex::new(None);
        let old = ActiveTurn { id: 1, ..Default::default() };
        let speech = old.speech.begin();
        *slot.lock().unwrap() = Some(old.clone());
        let old_guard = TurnGuard { slot: &slot, stop: old.stop.clone() };

        stop_turn(&slot);
        assert!(old.stop.load(Ordering::Acquire), "the old turn must be told to stop");
        assert!(speech.complete().is_err(), "the old turn's speech job must be cancelled");
        assert!(slot.lock().unwrap().is_none(), "a new project's turn must be able to start");

        // A new turn starts; the old one finishing must not free its slot.
        let new = ActiveTurn { id: 2, ..Default::default() };
        *slot.lock().unwrap() = Some(new.clone());
        drop(old_guard);
        assert_eq!(slot.lock().unwrap().as_ref().map(|t| t.id), Some(2));
        drop(TurnGuard { slot: &slot, stop: new.stop.clone() });
        assert!(slot.lock().unwrap().is_none());
        stop_turn(&slot);
    }

    #[test]
    fn save_captures_the_session_before_any_dialog() {
        assert_eq!(save_plan(None, false), Err("Open a project first.".into()));
        assert_eq!(save_plan(None, true), Err("Open a project first.".into()));
        assert_eq!(save_plan(Some((7, true)), false), Ok((7, false)));
        assert_eq!(save_plan(Some((7, true)), true), Ok((7, true)));
        assert_eq!(save_plan(Some((8, false)), false), Ok((8, true)));
        // The captured id refuses a project opened while the dialog was up.
        let app_session: Mutex<Option<Session>> = Mutex::new(Some(Session::new_project()));
        let (id, _) = save_plan(lock(&app_session).as_ref().map(|s| (s.id(), s.path.is_some())), false).unwrap();
        *lock(&app_session) = Some(Session::new_project());
        assert_ne!(lock(&app_session).as_ref().unwrap().id(), id);
    }

    #[test]
    fn locks_survive_a_recovered_panic() {
        let slot: Arc<Mutex<Option<ActiveTurn>>> = Arc::new(Mutex::new(Some(ActiveTurn::default())));
        let stop = slot.lock().unwrap().as_ref().unwrap().stop.clone();
        let poisoned = Arc::clone(&slot);
        let _ = std::thread::spawn(move || {
            let _held = poisoned.lock().unwrap();
            panic!("intentional poison");
        }).join();
        assert!(slot.is_poisoned());
        // TurnGuard::drop and stop_turn must not panic (which would abort
        // while unwinding) on the poisoned chat slot.
        drop(TurnGuard { slot: &slot, stop });
        assert!(lock(&slot).is_none());
        stop_turn(&slot);
        let session: Mutex<Option<u32>> = Mutex::new(Some(1));
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _held = session.lock().unwrap();
            panic!("intentional poison");
        }));
        assert_eq!(*lock(&session), Some(1));
    }
}
