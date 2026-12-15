//! Downloads the larger Whisper models on request. The installer carries
//! Small; Medium and Large come from whisper.cpp's official model repository
//! at a pinned revision, and each file must match its published SHA-256
//! before it is used.
use crate::speech;
use serde::Serialize;
use sl_envy_engine::{media::background_command, transcribe};
use std::{path::{Path, PathBuf}, process::{Child, Stdio}, sync::Mutex, time::Duration};
use tauri::{AppHandle, Emitter};

const REVISION: &str = "5359861c739e955e79d9a303bcbc70fb988958b1";

/// (preference id, file, bytes, sha256)
const DOWNLOADS: &[(&str, &str, u64, &str)] = &[
    ("small", "ggml-small-q5_1.bin", 190_085_487, "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb"),
    ("medium", "ggml-medium-q5_0.bin", 539_212_467, "19fea4b380c3a618ec4723c3eef2eb785ffba0d0538cf43f8f235e7b3b34220f"),
    ("large-v3-turbo", "ggml-large-v3-turbo-q5_0.bin", 574_041_195, "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2"),
    ("large-v3", "ggml-large-v3-q5_0.bin", 1_081_140_203, "d75795ecff3f83b5faa89d1900604ad8c780abd5739fae406de19f23ecd98ad1"),
];

pub(crate) const ALREADY_RUNNING: &str = "Another model is downloading.";
pub(crate) const CANCELLED: &str = "Download cancelled.";

enum ActiveDownload {
    Downloading(Child),
    Finalizing,
}

static RUNNING: Mutex<Option<ActiveDownload>> = Mutex::new(None);

struct DownloadGuard;
impl Drop for DownloadGuard {
    fn drop(&mut self) {
        let mut running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ActiveDownload::Downloading(mut child)) = running.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[derive(Serialize, Clone)]
pub(crate) struct Progress {
    pub id: String,
    pub done: u64,
    pub total: u64,
    pub stage: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Progress {
    pub(crate) fn terminal(id: &str, total: u64, stage: &'static str, error: Option<String>) -> Self {
        Self { id: id.into(), done: if stage == "done" { total } else { 0 }, total, stage, error }
    }
}

fn curl() -> PathBuf {
    #[cfg(windows)]
    { PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32").join("curl.exe") }
    #[cfg(not(windows))]
    { PathBuf::from("curl") }
}

pub(crate) fn sha256(path: &Path) -> Result<String, String> {
    let output = background_command("certutil").arg("-hashfile").arg(path).arg("SHA256")
        .stdout(Stdio::piped()).stderr(Stdio::null()).output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines().map(|line| line.trim().replace(' ', "").to_ascii_lowercase())
        .find(|line| line.len() == 64 && line.chars().all(|c| c.is_ascii_hexdigit()))
        .ok_or_else(|| "Could not check the downloaded file.".into())
}

/// Downloads one model into the speech folder; returns the refreshed settings.
#[tauri::command]
pub async fn download_whisper_model(app: AppHandle, id: String) -> Result<speech::PrefsView, String> {
    tauri::async_runtime::spawn_blocking(move || download(&app, &id)).await.map_err(|e| e.to_string())??;
    Ok(speech::view())
}

#[tauri::command]
pub fn cancel_whisper_download() {
    let mut running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    if matches!(running.as_ref(), Some(ActiveDownload::Downloading(_))) {
        if let Some(ActiveDownload::Downloading(mut child)) = running.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn download(app: &AppHandle, id: &str) -> Result<(), String> {
    let &(_, file, bytes, expected) = DOWNLOADS.iter().find(|(known, ..)| *known == id)
        .ok_or("That Whisper model cannot be downloaded.")?;
    let dir = transcribe::speech_dir().ok_or("Whisper isn't installed. Reinstall Aletheia to add it.")?;
    let url = format!("https://huggingface.co/ggerganov/whisper.cpp/resolve/{REVISION}/{file}");
    fetch(app, "whisper-download", id, &url, &dir.join(file), bytes, expected)
}

pub(crate) fn replace_file(part: &Path, target: &Path) -> Result<(), String> {
    if target.exists() {
        if let Ok(meta) = std::fs::metadata(target) {
            let mut perms = meta.permissions();
            if perms.readonly() {
                perms.set_readonly(false);
                let _ = std::fs::set_permissions(target, perms);
            }
        }
        std::fs::remove_file(target).map_err(|e| format!("Could not replace the existing model: {e}"))?;
    }
    std::fs::rename(part, target).map_err(|e| format!("Could not save the model: {e}"))
}

/// Downloads `url` to `target` through a `.part` file, reporting progress
/// as `event`, and keeps it only when its SHA-256 matches. One at a time.
pub(crate) fn fetch(app: &AppHandle, event: &str, id: &str, url: &str, target: &Path, bytes: u64, expected: &str) -> Result<(), String> {
    if std::fs::metadata(target).is_ok_and(|m| m.len() == bytes) { return Ok(()); }
    {
        let mut running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
        if running.is_some() { return Err(ALREADY_RUNNING.into()); }
        *running = Some(ActiveDownload::Finalizing);
    }
    let _guard = DownloadGuard;
    let name = target.file_name().ok_or("Bad download path.")?.to_string_lossy();
    let part = target.with_file_name(format!("{name}.part"));
    let child = background_command(curl())
        .args(["--disable", "--silent", "--show-error", "--fail", "--location", "--proto", "=https", "--retry", "3", "--output"])
        .arg(&part).arg(url).stdout(Stdio::null()).stderr(Stdio::piped()).spawn()
        .map_err(|e| format!("Could not start the download: {e}"))?;
    *RUNNING.lock().unwrap_or_else(|e| e.into_inner()) = Some(ActiveDownload::Downloading(child));
    let status = loop {
        let done = std::fs::metadata(&part).map_or(0, |m| m.len());
        let _ = app.emit(event, Progress { id: id.into(), done, total: bytes, stage: "download", error: None });
        let mut running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
        let Some(ActiveDownload::Downloading(child)) = running.as_mut() else { break None };
        match child.try_wait() {
            Ok(Some(status)) => {
                *running = Some(ActiveDownload::Finalizing);
                break Some(status);
            }
            Ok(None) => {}
            Err(error) => return Err(error.to_string()),
        }
        drop(running);
        std::thread::sleep(Duration::from_millis(250));
    };
    let Some(_) = status.filter(|status| status.success()) else {
        let _ = std::fs::remove_file(&part);
        return Err(if status.is_none() { CANCELLED.into() } else { "The download failed. Check the internet connection and try again.".into() });
    };
    let _ = app.emit(event, Progress { id: id.into(), done: bytes, total: bytes, stage: "verify", error: None });
    let actual = sha256(&part);
    if actual.as_deref() != Ok(expected) {
        let _ = std::fs::remove_file(&part);
        return Err("The downloaded model did not match its checksum, so it was removed. Try again.".into());
    }
    replace_file(&part, target)
}

/// Model ids that can be downloaded and are not installed yet.
pub fn missing(installed: &[String]) -> Vec<(&'static str, u64)> {
    DOWNLOADS.iter().filter(|(id, ..)| {
        let label = sl_envy_engine::speech::WHISPER_MODELS.iter().find(|(_, known)| known == id).map(|(label, _)| *label);
        label.is_some_and(|label| !installed.iter().any(|have| have == label))
    }).map(|(id, _, bytes, _)| (*id, *bytes)).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_download_is_a_known_model_with_a_full_hash() {
        for (id, file, bytes, sha) in super::DOWNLOADS {
            assert!(sl_envy_engine::speech::WHISPER_MODELS.iter().any(|(_, known)| known == id), "{id}");
            assert!(file.starts_with("ggml-") && *bytes > 1_000_000 && sha.len() == 64);
        }
        assert_eq!(super::missing(&["Small".into()]).iter().map(|(id, _)| *id).collect::<Vec<_>>(), ["medium", "large-v3-turbo", "large-v3"]);
    }

    #[test]
    fn replace_file_overwrites_stale_target() {
        let dir = std::env::temp_dir().join(format!("aletheia-replace-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("model.gguf");
        let part = dir.join("model.gguf.part");
        std::fs::write(&target, b"stale").unwrap();
        std::fs::write(&part, b"fresh-verified-model").unwrap();
        super::replace_file(&part, &target).unwrap();
        assert!(!part.exists());
        assert_eq!(std::fs::read(&target).unwrap(), b"fresh-verified-model");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
