//! Update check: asks GitHub for the newest release at most once a day (or on
//! request), downloads its installer, checks it against the SHA-256 GitHub
//! publishes for the file, and runs it in passive mode, which closes
//! Aletheia, installs over it and starts the new version.
use serde::{Deserialize, Serialize};
use sl_envy_engine::{media::background_command, storage::data_dir};
use std::{path::{Path, PathBuf}, process::{Child, Stdio}, sync::Mutex, time::{Duration, SystemTime, UNIX_EPOCH}};
use tauri::{AppHandle, Emitter, Manager};

const FEED: &str = "https://api.github.com/repos/HakuRei-1X/Aletheia/releases/latest";
const ASSET: &str = "Aletheia-Setup.exe";
const DAY: u64 = 24 * 60 * 60;

static RUNNING: Mutex<Option<Child>> = Mutex::new(None);
static FOUND: Mutex<Option<(Release, Option<PathBuf>)>> = Mutex::new(None);

#[derive(Serialize, Deserialize, Default)]
struct Settings {
    #[serde(default = "yes")]
    check: bool,
    #[serde(default)]
    last: u64,
    #[serde(default)]
    later: Option<String>,
}
fn yes() -> bool { true }

#[derive(Serialize, Clone)]
pub struct Release {
    pub version: String,
    pub page: String,
    pub bytes: u64,
    #[serde(skip)]
    url: String,
    #[serde(skip)]
    sha256: String,
    /// Installed copies update in place; a portable exe only links to the page.
    pub installable: bool,
}

#[derive(Serialize, Clone)]
struct Progress { done: u64, total: u64, stage: &'static str }

#[derive(Serialize)]
pub struct UpdateSettings { check: bool, current: &'static str }

fn folder() -> PathBuf { data_dir().join("updates") }
fn settings_path() -> PathBuf { folder().join("settings.json") }
fn load() -> Settings {
    std::fs::read(settings_path()).ok().and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or(Settings { check: true, ..Default::default() })
}
fn store(settings: &Settings) {
    let _ = std::fs::create_dir_all(folder());
    if let Ok(data) = serde_json::to_vec_pretty(settings) { let _ = std::fs::write(settings_path(), data); }
}
fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) }

/// Test hook: a feed URL (https or file) instead of GitHub's.
fn feed() -> (String, bool) {
    match std::env::var("ALETHEIA_UPDATE_FEED") { Ok(url) if !url.is_empty() => (url, true), _ => (FEED.into(), false) }
}

fn curl() -> PathBuf {
    #[cfg(windows)]
    { PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32").join("curl.exe") }
    #[cfg(not(windows))]
    { PathBuf::from("curl") }
}

fn protocols(test: bool) -> &'static str { if test { "=https,file" } else { "=https" } }

fn parse_version(text: &str) -> Option<Vec<u64>> {
    let core = text.trim().trim_start_matches(['v', 'V']).split(['-', '+']).next()?;
    core.split('.').map(|part| part.parse().ok()).collect()
}

fn newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(mut a), Some(mut b)) => { let n = a.len().max(b.len()); a.resize(n, 0); b.resize(n, 0); a > b }
        _ => false,
    }
}

fn installed() -> bool {
    std::env::current_exe().ok().and_then(|exe| exe.parent().map(|dir| dir.join("uninstall.exe").is_file())).unwrap_or(false)
}

fn hex64(text: &str) -> Option<String> {
    text.split(|c: char| !c.is_ascii_hexdigit()).find(|word| word.len() == 64).map(str::to_ascii_lowercase)
}

fn parse_release(json: &serde_json::Value) -> Result<Release, String> {
    let version = json["tag_name"].as_str().ok_or("The release has no version.")?.trim_start_matches(['v', 'V']).to_string();
    let page = json["html_url"].as_str().unwrap_or("https://github.com/HakuRei-1X/Aletheia/releases/latest").to_string();
    let asset = json["assets"].as_array().into_iter().flatten()
        .find(|asset| asset["name"].as_str() == Some(ASSET)).ok_or("The release has no installer.")?;
    // GitHub publishes each asset's digest; the release notes carry it too.
    let sha256 = asset["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).and_then(hex64)
        .or_else(|| json["body"].as_str().and_then(|body| body.lines().find(|l| l.contains("SHA-256")).and_then(hex64)))
        .ok_or("The release has no checksum for its installer.")?;
    Ok(Release {
        version, page, sha256,
        bytes: asset["size"].as_u64().unwrap_or(0),
        url: asset["browser_download_url"].as_str().ok_or("The installer has no download link.")?.to_string(),
        installable: installed(),
    })
}

fn fetch_release() -> Result<Release, String> {
    let (url, test) = feed();
    let output = background_command(curl())
        .args(["--disable", "--silent", "--show-error", "--fail", "--location", "--max-time", "15", "--proto", protocols(test),
            "-H", "Accept: application/vnd.github+json", "-A", "Aletheia-updater"])
        .arg(&url).stdin(Stdio::null()).stderr(Stdio::null()).output()
        .map_err(|e| format!("Could not check for updates: {e}"))?;
    if !output.status.success() { return Err("Could not reach GitHub to check for updates.".into()); }
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).map_err(|_| "GitHub sent an unreadable answer.")?;
    parse_release(&json)
}

/// The newest release if it is newer than this copy. Without `force` this
/// asks at most once a day, never when turned off, and stays quiet about a
/// version the user put off.
#[tauri::command]
pub async fn check_update(force: bool) -> Result<Option<Release>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        clean_installed();
        let mut settings = load();
        if !force && (!settings.check || now().saturating_sub(settings.last) < DAY) { return Ok(None); }
        let release = fetch_release();
        settings.last = now();
        store(&settings);
        let release = release?;
        if !newer(&release.version, env!("CARGO_PKG_VERSION")) { return Ok(None); }
        if !force && settings.later.as_deref() == Some(release.version.as_str()) { return Ok(None); }
        *FOUND.lock().unwrap() = Some((release.clone(), None));
        Ok(Some(release))
    }).await.map_err(|e| e.to_string())?
}

/// Deletes downloaded installers for this version or older: once an update
/// is installed, its 1.4 GB installer is no longer needed.
fn clean_installed() {
    for entry in std::fs::read_dir(folder()).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(version) = name.strip_prefix("Aletheia-").and_then(|rest| rest.strip_suffix("-Setup.exe")) else { continue };
        if !newer(version, env!("CARGO_PKG_VERSION")) { let _ = std::fs::remove_file(entry.path()); }
    }
}

#[tauri::command]
pub fn update_settings() -> UpdateSettings { UpdateSettings { check: load().check, current: env!("CARGO_PKG_VERSION") } }

#[tauri::command]
pub fn set_update_check(check: bool) -> UpdateSettings {
    let mut settings = load();
    settings.check = check;
    store(&settings);
    update_settings()
}

/// "Later": no reminder for this version on the daily check.
#[tauri::command]
pub fn later_update(version: String) {
    let mut settings = load();
    settings.later = Some(version);
    store(&settings);
}

#[tauri::command]
pub fn cancel_update_download() {
    if let Some(mut child) = RUNNING.lock().unwrap().take() { let _ = child.kill(); }
}

/// Downloads the installer found by the last check and verifies it.
#[tauri::command]
pub async fn download_update(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || download(&app)).await.map_err(|e| e.to_string())?
}

fn download(app: &AppHandle) -> Result<(), String> {
    let release = FOUND.lock().unwrap().as_ref().map(|(release, _)| release.clone()).ok_or("Check for updates first.")?;
    if !release.installable { return Err("This copy isn't installed. Download the new version from GitHub.".into()); }
    if RUNNING.lock().unwrap().is_some() { return Err("The update is already downloading.".into()); }
    std::fs::create_dir_all(folder()).map_err(|e| e.to_string())?;
    // Older downloaded installers are no longer needed.
    for entry in std::fs::read_dir(folder()).into_iter().flatten().flatten() {
        if entry.path().extension().is_some_and(|ext| ext == "exe" || ext == "part") { let _ = std::fs::remove_file(entry.path()); }
    }
    let target = folder().join(format!("Aletheia-{}-Setup.exe", release.version));
    let part = target.with_extension("part");
    let (_, test) = feed();
    let child = background_command(curl())
        .args(["--disable", "--silent", "--show-error", "--fail", "--location", "--retry", "3", "--proto", protocols(test), "-A", "Aletheia-updater", "--output"])
        .arg(&part).arg(&release.url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()
        .map_err(|e| format!("Could not start the download: {e}"))?;
    *RUNNING.lock().unwrap() = Some(child);
    let status = loop {
        let done = std::fs::metadata(&part).map_or(0, |m| m.len());
        let _ = app.emit("update-download", Progress { done, total: release.bytes, stage: "download" });
        let mut running = RUNNING.lock().unwrap();
        let Some(child) = running.as_mut() else { break None };
        match child.try_wait() {
            Ok(Some(status)) => { running.take(); break Some(status); }
            Ok(None) => {}
            Err(error) => { running.take(); return Err(error.to_string()); }
        }
        drop(running);
        std::thread::sleep(Duration::from_millis(250));
    };
    let Some(_) = status.filter(|status| status.success()) else {
        let _ = std::fs::remove_file(&part);
        return Err(if status.is_none() { "Update cancelled.".into() } else { "The download failed. Check the internet connection and try again.".into() });
    };
    let _ = app.emit("update-download", Progress { done: release.bytes, total: release.bytes, stage: "verify" });
    if crate::whisper_models::sha256(&part).ok().as_deref() != Some(release.sha256.as_str()) {
        let _ = std::fs::remove_file(&part);
        return Err("The download didn't match GitHub's checksum, so it was deleted. Try again.".into());
    }
    std::fs::rename(&part, &target).map_err(|e| format!("Could not keep the installer: {e}"))?;
    if let Some(found) = FOUND.lock().unwrap().as_mut() { found.1 = Some(target); }
    Ok(())
}

/// Saves a recovery copy of the open project, starts the verified installer
/// (passive: progress only, then it opens the new version) and quits.
#[tauri::command]
pub fn install_update(app: AppHandle) -> Result<(), String> {
    let installer = FOUND.lock().unwrap().as_ref().and_then(|(_, path)| path.clone())
        .filter(|path| path.is_file()).ok_or("Download the update first.")?;
    if let Some(session) = app.state::<crate::App>().session.lock().unwrap().as_mut() {
        session.history.sync(true).map_err(|e| format!("Could not save a recovery copy first: {e}"))?;
    }
    launch(&installer)?;
    app.exit(0);
    Ok(())
}

/// Opens the release page in the default browser (only Aletheia's own releases).
#[tauri::command]
pub fn open_release_page() -> Result<(), String> {
    let page = FOUND.lock().unwrap().as_ref().map(|(release, _)| release.page.clone())
        .unwrap_or_else(|| "https://github.com/HakuRei-1X/Aletheia/releases/latest".into());
    if !page.starts_with("https://github.com/HakuRei-1X/Aletheia/") { return Err("That isn't an Aletheia release page.".into()); }
    sl_envy_engine::process_job::spawn_outside("rundll32.exe", ["url.dll,FileProtocolHandler", page.as_str()])
        .map(|_| ()).map_err(|e| e.to_string())
}

fn launch(installer: &Path) -> Result<(), String> {
    sl_envy_engine::process_job::spawn_outside(installer, ["/P", "/UPDATE", "/R"])
        .map(|_| ()).map_err(|e| format!("Could not start the installer: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        assert!(newer("0.9.74", "0.9.73"));
        assert!(newer("v0.10.0", "0.9.73"));
        assert!(newer("1.0", "0.9.99"));
        assert!(!newer("0.9.73", "0.9.73"));
        assert!(!newer("0.9.9", "0.9.73"));
        assert!(!newer("latest", "0.9.73"));
    }

    #[test]
    fn release_needs_the_installer_and_its_checksum() {
        let sha = "cad30a958f90dcbb2d7afa751d0d7850bad1d292f14ab8fc8cd9816a8811b4e1";
        let mut json = serde_json::json!({
            "tag_name": "v0.9.74", "html_url": "https://github.com/HakuRei-1X/Aletheia/releases/tag/v0.9.74",
            "assets": [{ "name": "Aletheia-Setup.exe", "size": 5, "browser_download_url": "https://example.invalid/a.exe", "digest": format!("sha256:{sha}") }]
        });
        let release = parse_release(&json).unwrap();
        assert_eq!((release.version.as_str(), release.sha256.as_str(), release.bytes), ("0.9.74", sha, 5));
        json["assets"][0]["digest"] = serde_json::Value::Null;
        assert!(parse_release(&json).is_err());
        json["body"] = format!("Notes\n- SHA-256: `{}`", sha.to_uppercase()).into();
        assert_eq!(parse_release(&json).unwrap().sha256, sha);
        json["assets"][0]["name"] = "Other.exe".into();
        assert!(parse_release(&json).is_err());
    }
}
