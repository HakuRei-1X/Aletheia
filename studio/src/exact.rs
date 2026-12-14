//! Give WebView2 a continuous video track when it already contains the
//! complete edit, or prepare one with the shared export graph on request.
use crate::{App, Session};
use serde::Serialize;
use sl_envy_engine::{
    encoding::Settings,
    export::{self, ExportEvent, ExportRequest},
    model::Project,
};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
};
use tauri::{Emitter, State};

type Key = (u64, u64);
struct Cache {
    key: Key,
    path: PathBuf,
    _dir: tempfile::TempDir,
}

#[derive(Default)]
struct Slot {
    active: Option<(Key, Arc<AtomicBool>)>,
    ready: Option<Cache>,
}

#[derive(Default)]
pub struct Exact(Mutex<Slot>);

impl Exact {
    pub fn invalidate(&self) {
        let mut slot = self.0.lock().unwrap();
        if let Some((_, cancel)) = slot.active.take() {
            cancel.store(true, Ordering::Release);
        }
        slot.ready = None;
    }
}

#[derive(Serialize)]
pub struct Source {
    path: PathBuf,
    offset: f64,
    silent: bool,
    prepared: bool,
    mix: Option<PathBuf>,
}

pub(crate) fn needs_mix(p: &Project) -> bool {
    p.song.is_some() || !p.audio_tracks.is_empty() || p.ducking.enabled
}

pub(crate) fn direct(p: &Project) -> Option<Source> {
    let [c] = p.clips.as_slice() else { return None };
    let ext = c.path.extension()?.to_str()?.to_ascii_lowercase();
    // Check the whole timeline, including layers that begin after the playhead.
    if !matches!(ext.as_str(), "mp4" | "m4v" | "webm" | "mov")
        || c.timeline_start.unwrap_or(0.0) != 0.0
        || c.speed != 1.0
        || c.source_start < 0.0
        || !p.show_video
        || c.chroma_key.is_some()
        || c.fade_in != 0.0
        || c.fade_out != 0.0
        || p.motion_blur
        || !p.slows.is_empty()

        || p.show_lyrics && !p.lyrics.is_empty()
        || !p.frame.is_default()
        || p.show_images && !p.images.is_empty()
        || p.show_adjustments && !p.adjustments.is_empty()

        || p.cinema_layers().any(|b| b.range(p.duration()).is_some())
        || !p
            .video_effects
            .filters(p.export_width, p.export_height)
            .is_empty()
        || p.duration() > c.duration() + 0.0001
        || c.width == 0
        || c.height == 0
        || !c.fps.is_finite()
        || c.fps <= 0.0
        // Source cadence is independent of the Deliver preset.
        || c.fps > 1000.0
        || (c.width as f64 / c.height as f64 - p.export_width as f64 / p.export_height as f64).abs()
            > 0.001
    {
        return None;
    }
    Some(Source {
        path: c.path.clone(),
        offset: c.source_start,
        silent: !p.source_audio_enabled() || c.muted || !c.has_audio,
        prepared: false,
        mix: None,
    })
}

fn required_space(p: &Project, settings: Settings) -> u64 {
    let bytes = (settings.rate(p) + 1.0) * 125_000.0 * p.duration();
    (bytes.ceil() as u64).saturating_add(512 * 1024 * 1024)
}

#[cfg(windows)]
fn available_space(dir: &std::path::Path) -> Result<u64, String> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            path: *const u16,
            free: *mut u64,
            total: *mut u64,
            unused: *mut u64,
        ) -> i32;
    }
    let path: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut free = 0;
    // Valid NUL-terminated path and one writable output. Totals are optional.
    if unsafe {
        GetDiskFreeSpaceExW(
            path.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(free)
}

fn key(s: &Session) -> Key {
    (s.id(), s.revision())
}

#[tauri::command]
pub fn exact_source(app: State<'_, App>, session_id: u64, revision: u64) -> Option<Source> {
    let session = app.session.lock().unwrap();
    let s = session.as_ref()?;
    if key(s) != (session_id, revision) {
        return None;
    }
    let slot = app.exact.0.lock().unwrap();
    if let Some(c) = slot
        .ready
        .as_ref()
        .filter(|c| c.key == key(s) && c.path.is_file())
    {
        app.player.retire_preroll();
        app.frames.begin_movie();
        return Some(Source {
            path: c.path.clone(),
            offset: 0.0,
            silent: false,
            prepared: true,
            mix: None,
        });
    }
    let p = app.frames.viewer_project()?;
    let mut source = direct(&p)?;
    if needs_mix(&p) {
        // Only substitute the picture. Keep the engine-rendered project mix.
        source.mix = Some(app.player.ready_mix()?);
        source.silent = true;
    }
    app.frames.begin_movie();
    Some(source)
}

#[tauri::command]
pub fn discard_exact(app: State<'_, App>) {
    app.exact.invalidate();
}

#[tauri::command]
pub async fn prepare_exact(
    app: State<'_, App>,
    handle: tauri::AppHandle,
    session_id: u64,
    revision: u64,
    hardware: bool,
) -> Result<(), String> {
    let wanted = (session_id, revision);
    let (cancel, events, dir, path) = {
        let session = app.session.lock().unwrap();
        session
            .as_ref()
            .filter(|s| key(s) == wanted)
            .ok_or("The edit changed.")?;
        let project = (*app.frames.viewer_project().ok_or("Open a project first.")?).clone();
        if project.duration() <= 0.0 {
            return Err("Add media first.".into());
        }
        let mut slot = app.exact.0.lock().unwrap();
        if slot.active.is_some() {
            return Err("A preview is already rendering.".into());
        }
        let dir = tempfile::Builder::new()
            .prefix("studio-exact-")
            .tempdir()
            .map_err(|e| e.to_string())?;
        let path = dir.path().join("preview.mp4");
        let (sender, events) = mpsc::channel();
        let settings = Settings {
            multiplier: 1.5,
            ..Settings::default()
        };
        #[cfg(windows)]
        {
            let need = required_space(&project, settings);
            if available_space(dir.path())? < need {
                return Err(format!("Free up space on the temporary drive. This preview needs about {:.1} GB including a safety margin.",need as f64 / 1e9));
            }
        }
        let cancel = export::start_export(
            ExportRequest {
                project,
                path: path.clone(),
                hardware,
                settings,
            },
            sender,
        );
        slot.active = Some((wanted, cancel.clone()));
        (cancel, events, dir, path)
    };
    let result = tauri::async_runtime::spawn_blocking(move || {
        for event in events {
            match event {
                ExportEvent::Progress(fraction) => {
                    let _ = handle.emit("exact-progress", (session_id, revision, fraction));
                }
                ExportEvent::Done(_) => return Ok(()),
                ExportEvent::Cancelled => return Err("Preview cancelled.".to_owned()),
                ExportEvent::Error(e) => return Err(e),
                ExportEvent::Encoding(_) => {}
            }
        }
        Err("Preview worker stopped.".into())
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    let session = app.session.lock().unwrap();
    let mut slot = app.exact.0.lock().unwrap();
    if !slot
        .active
        .as_ref()
        .is_some_and(|(_, token)| Arc::ptr_eq(token, &cancel))
    {
        return Err("Preview cancelled.".into());
    }
    slot.active = None;
    result?;
    if session.as_ref().map(key) != Some(wanted) {
        return Err("The edit changed.".into());
    }
    slot.ready = Some(Cache {
        key: wanted,
        path,
        _dir: dir,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn clean() -> Project {
        serde_json::from_value(
            serde_json::json!({"fps":120,"export_width":2560,"export_height":1440,
            "clips":[{"path":"sample.mp4","name":"sample","source_start":1,"source_end":8,
                "fps":120,"width":2560,"height":1440,"has_audio":true}]}),
        )
        .unwrap()
    }
    #[test]
    fn clean_source_keeps_trim_and_mute_but_never_skips_edits() {
        let mut p = clean();
        assert_eq!(direct(&p).unwrap().offset, 1.0);
        p.mute_video = true;
        assert!(direct(&p).unwrap().silent);
        p.fps = 60.0;
        p.clips[0].fps = 141.45;
        assert!(direct(&p).is_some());
        assert!(!needs_mix(&p));
        p.song = Some("music.mp3".into());
        assert!(needs_mix(&p));
        p.clips[0].fps = f64::NAN;
        assert!(direct(&p).is_none());
        let edits: [fn(&mut Project); 8] = [
            |p| p.frame.blurred = true,
            |p: &mut Project| p.motion_blur = true,
            |p| p.clips[0].speed = 0.5,
            |p| p.export_height = 1920,
            |p| p.clips[0].fade_out = 0.1,
            |p| p.video_effects.contrast = 130.0,
            |p| p.clips.push(p.clips[0].clone()),
            |p| p.lyrics = serde_json::from_str(r#"[{"text":"later","start":5,"end":6}]"#).unwrap(),
        ];
        for edit in edits {
            let mut p = clean();
            edit(&mut p);
            assert!(direct(&p).is_none());
        }
    }
    #[test]
    fn space_estimate_includes_peak_video_audio_and_free_space_reserve() {
        let mut p = clean();
        let settings = Settings::default();
        let required = required_space(&p, settings);
        assert!(required > 512 * 1024 * 1024 + 7 * 94 * 125_000);
        p.fps = 60.0;
        assert!(required_space(&p, settings) < required);
    }
    #[test]
    fn change_cancels_in_flight_render_and_releases_cache() {
        let cache = Exact::default();
        let token = Arc::new(AtomicBool::new(false));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preview.mp4");
        std::fs::write(&path, b"test").unwrap();
        cache.0.lock().unwrap().active = Some(((1, 0), token.clone()));
        cache.0.lock().unwrap().ready = Some(Cache {
            key: (1, 0),
            path: path.clone(),
            _dir: dir,
        });
        cache.invalidate();
        assert!(token.load(Ordering::Acquire) && !path.exists());
    }
}
