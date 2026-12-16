//! Update check: asks GitHub for the newest release on every launch (and on
//! request), downloads its installer, verifies it (always the release SHA-256;
//! when signed, also an Authenticode signature from the pinned publisher), and
//! runs it in passive mode, which
//! closes Aletheia, installs over it and starts the new version.
use serde::{Deserialize, Serialize};
use sl_envy_engine::{media::background_command, storage::data_dir};
use std::{
    path::{Component, Path, PathBuf},
    process::{Child, ExitStatus, Stdio},
    sync::{Mutex, MutexGuard},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, Manager};

const FEED: &str = "https://api.github.com/repos/HakuRei-1X/Aletheia/releases/latest";
const ASSET: &str = "Aletheia-Setup.exe";
/// Common name of the certificate Aletheia's installers are signed with. A
/// valid signature from anyone else is not counted as a verification.
const SIGNER_CN: &str = "HakuRei-1X";

static RUNNING: DownloadSlot = DownloadSlot::new();
static FOUND: Mutex<Option<(Release, Option<PathBuf>)>> = Mutex::new(None);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

enum DownloadState {
    Idle,
    Starting,
    Running(Child),
    Verifying,
    Cancelled,
}

enum PollOutcome {
    Running,
    Finished(ExitStatus),
    Cancelled,
}

struct DownloadSlot(Mutex<DownloadState>);

impl DownloadSlot {
    const fn new() -> Self {
        Self(Mutex::new(DownloadState::Idle))
    }

    /// Holds the lock across the busy check and state transition so two clicks
    /// cannot start concurrent downloads.
    fn acquire(&self) -> Result<DownloadGuard<'_>, String> {
        let mut state = lock(&self.0);
        if !matches!(*state, DownloadState::Idle) {
            return Err("The update is already downloading.".into());
        }
        *state = DownloadState::Starting;
        Ok(DownloadGuard { slot: self, part: None })
    }

    fn attach_child(&self, mut child: Child) -> Result<(), String> {
        {
            let mut state = lock(&self.0);
            if !matches!(*state, DownloadState::Cancelled) {
                *state = DownloadState::Running(child);
                return Ok(());
            }
        }
        let _ = child.kill();
        let _ = child.wait();
        Err("Update cancelled.".into())
    }

    fn poll_child(&self) -> Result<PollOutcome, String> {
        let mut state = lock(&self.0);
        match &mut *state {
            DownloadState::Running(child) => match child.try_wait() {
                Ok(Some(status)) => {
                    *state = DownloadState::Verifying;
                    Ok(PollOutcome::Finished(status))
                }
                Ok(None) => Ok(PollOutcome::Running),
                Err(error) => Err(error.to_string()),
            },
            DownloadState::Cancelled | DownloadState::Idle | DownloadState::Starting | DownloadState::Verifying => {
                Ok(PollOutcome::Cancelled)
            }
        }
    }

    fn is_cancelled(&self) -> bool {
        matches!(*lock(&self.0), DownloadState::Cancelled)
    }

    fn cancel(&self) {
        let child = {
            let mut state = lock(&self.0);
            match std::mem::replace(&mut *state, DownloadState::Idle) {
                DownloadState::Idle => None,
                DownloadState::Starting | DownloadState::Verifying | DownloadState::Cancelled => {
                    *state = DownloadState::Cancelled;
                    None
                }
                DownloadState::Running(child) => {
                    *state = DownloadState::Cancelled;
                    Some(child)
                }
            }
        };
        if let Some(mut child) = child {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Resets the download slot to idle and removes any uncommitted `.part` file
/// on every exit path (error, cancel, or panic).
struct DownloadGuard<'a> {
    slot: &'a DownloadSlot,
    part: Option<PathBuf>,
}

impl DownloadGuard<'_> {
    fn track_part(&mut self, path: PathBuf) {
        self.part = Some(path);
    }

    fn keep_part(&mut self) {
        self.part = None;
    }
}

impl Drop for DownloadGuard<'_> {
    fn drop(&mut self) {
        let child = {
            let mut state = lock(&self.slot.0);
            match std::mem::replace(&mut *state, DownloadState::Idle) {
                DownloadState::Running(child) => Some(child),
                _ => None,
            }
        };
        if let Some(mut child) = child {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(part) = self.part.take() {
            let _ = std::fs::remove_file(part);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verification {
    /// The release SHA-256 matched and the installer carries a valid
    /// Authenticode signature from the pinned publisher.
    Sha256AndAuthenticode,
    /// The release SHA-256 matched; there was no signature from the pinned
    /// publisher to check.
    Sha256,
}

impl Verification {
    fn message(self) -> &'static str {
        match self {
            Self::Sha256AndAuthenticode => "Verified with release SHA-256 checksum and Authenticode signature.",
            Self::Sha256 => "Verified with release SHA-256 checksum.",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Authenticode {
    /// Valid signature; carries the signer certificate's subject.
    Valid(String),
    Unsigned,
    Invalid(String),
}

/// The CN of an X.500 subject such as `CN=Name, O=Org, C=US`.
fn subject_cn(subject: &str) -> Option<&str> {
    subject.split(',').map(str::trim).find_map(|part| {
        let (key, value) = part.split_once('=')?;
        key.trim().eq_ignore_ascii_case("CN").then(|| value.trim().trim_matches('"'))
    })
}

fn parse_authenticode(line: &str) -> Authenticode {
    let line = line.trim();
    if let Some(subject) = line.strip_prefix("valid:") {
        Authenticode::Valid(subject.trim().to_string())
    } else if let Some(status) = line.strip_prefix("invalid:") {
        Authenticode::Invalid(status.to_string())
    } else {
        Authenticode::Unsigned
    }
}

/// The SHA-256 is always required; a signature is only an extra check.
fn decide_verification(sha256_matches: bool, signature: Authenticode) -> Result<Verification, String> {
    if !sha256_matches {
        return Err("The installer didn't match the release SHA-256 checksum.".into());
    }
    match signature {
        Authenticode::Invalid(status) => Err(format!(
            "The installer's Authenticode signature is invalid ({status}), so it will not be run."
        )),
        Authenticode::Valid(subject) if subject_cn(&subject) == Some(SIGNER_CN) => Ok(Verification::Sha256AndAuthenticode),
        Authenticode::Valid(_) | Authenticode::Unsigned => Ok(Verification::Sha256),
    }
}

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
struct Progress {
    done: u64,
    total: u64,
    stage: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    verification: Option<&'static str>,
}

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

/// Test hook (debug builds only): a feed URL (https or file) instead of GitHub's.
fn feed() -> (String, bool) {
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("ALETHEIA_UPDATE_FEED") {
        if !url.is_empty() {
            return (url, true);
        }
    }
    (FEED.into(), false)
}

fn curl() -> PathBuf {
    #[cfg(windows)]
    { PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32").join("curl.exe") }
    #[cfg(not(windows))]
    { PathBuf::from("curl") }
}

fn protocols(test: bool) -> &'static str { if test { "=https,file" } else { "=https" } }

fn validate_safe_name(value: &str, what: &str) -> Result<(), String> {
    if value.is_empty()
        || value.contains('/')
        || value.contains('\\')
        || value.contains("..")
        || value.contains('\0')
    {
        return Err(format!("The {what} is not valid."));
    }
    let mut components = Path::new(value).components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(_)), None) => Ok(()),
        _ => Err(format!("The {what} is not valid.")),
    }
}

fn installer_path(dir: &Path, version: &str) -> Result<PathBuf, String> {
    validate_safe_name(version, "release version")?;
    let filename = format!("Aletheia-{version}-Setup.exe");
    validate_safe_name(&filename, "installer file name")?;
    Ok(dir.join(filename))
}

#[cfg(windows)]
fn check_authenticode(path: &Path) -> Result<Authenticode, String> {
    let ps = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()))
        .join("System32")
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe");
    let script = concat!(
        "$s = Get-AuthenticodeSignature -LiteralPath $env:ALETHEIA_VERIFY_PATH; ",
        "if ($null -eq $s) { Write-Output 'unsigned' } ",
        "elseif ($s.Status -eq 'Valid' -and $null -ne $s.SignerCertificate) { Write-Output ('valid:' + $s.SignerCertificate.Subject) } ",
        "elseif ($null -ne $s.SignerCertificate) { Write-Output ('invalid:' + $s.Status) } ",
        "else { Write-Output 'unsigned' }"
    );
    let output = background_command(ps)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("ALETHEIA_VERIFY_PATH", path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .map_err(|e| format!("Could not check the installer signature: {e}"))?;
    if !output.status.success() {
        return Ok(Authenticode::Unsigned);
    }
    Ok(parse_authenticode(&String::from_utf8_lossy(&output.stdout)))
}

#[cfg(not(windows))]
fn check_authenticode(_path: &Path) -> Result<Authenticode, String> {
    Ok(Authenticode::Unsigned)
}

fn verify_installer(path: &Path, expected_sha256: &str) -> Result<Verification, String> {
    let sha256_matches = !expected_sha256.is_empty()
        && crate::whisper_models::sha256(path).ok().is_some_and(|actual| actual.eq_ignore_ascii_case(expected_sha256));
    if !sha256_matches {
        return decide_verification(false, Authenticode::Unsigned);
    }
    decide_verification(true, check_authenticode(path)?)
}

fn verify_and_commit(
    guard: &mut DownloadGuard<'_>,
    part: &Path,
    target: &Path,
    expected_sha256: &str,
) -> Result<Verification, String> {
    let check = verify_installer(part, expected_sha256)?;
    if guard.slot.is_cancelled() {
        return Err("Update cancelled.".into());
    }
    std::fs::rename(part, target).map_err(|e| format!("Could not keep the installer: {e}"))?;
    guard.keep_part();
    Ok(check)
}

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
    let raw_version = json["tag_name"].as_str().ok_or("The release has no version.")?;
    validate_safe_name(raw_version, "release version")?;
    let version = raw_version.trim_start_matches(['v', 'V']).to_string();
    validate_safe_name(&version, "release version")?;
    let page = json["html_url"].as_str().unwrap_or("https://github.com/HakuRei-1X/Aletheia/releases/latest").to_string();
    // Installers are named by version (Aletheia-1.0.10-Setup.exe). The plain
    // name is still accepted because earlier releases and copies use it.
    let versioned = format!("Aletheia-{version}-Setup.exe");
    let asset = json["assets"].as_array().into_iter().flatten()
        .find(|asset| {
            asset["name"].as_str().is_some_and(|name| validate_safe_name(name, "installer file name").is_ok() && name == versioned)
        })
        .or_else(|| json["assets"].as_array().into_iter().flatten().find(|asset| {
            asset["name"].as_str().is_some_and(|name| validate_safe_name(name, "installer file name").is_ok() && name == ASSET)
        }))
        .ok_or("The release has no installer.")?;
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
/// asks on every launch (and every few hours while open), but never when the
/// user turned checking off. A newer version is always reported, even one the
/// user put off before, so the update arrow never goes missing.
#[tauri::command]
pub async fn check_update(force: bool) -> Result<Option<Release>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        clean_installed();
        let mut settings = load();
        if !force && !settings.check { return Ok(None); }
        let release = fetch_release();
        settings.last = now();
        store(&settings);
        let release = release?;
        if !newer(&release.version, env!("CARGO_PKG_VERSION")) { return Ok(None); }
        // A finished download of this same version stays usable after a re-check.
        let mut found = lock(&FOUND);
        let kept = found.as_ref().filter(|(known, _)| known.version == release.version).and_then(|(_, path)| path.clone());
        *found = Some((release.clone(), kept));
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
    if validate_safe_name(&version, "release version").is_err() { return; }
    let mut settings = load();
    settings.later = Some(version);
    store(&settings);
}

#[tauri::command]
pub fn cancel_update_download() {
    RUNNING.cancel();
}

/// Downloads the installer found by the last check and verifies it.
#[tauri::command]
pub async fn download_update(app: AppHandle) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || download(&app)).await.map_err(|e| e.to_string())?
}

fn download(app: &AppHandle) -> Result<String, String> {
    let release = lock(&FOUND).as_ref().map(|(release, _)| release.clone()).ok_or("Check for updates first.")?;
    if !release.installable { return Err("This copy isn't installed. Download the new version from GitHub.".into()); }
    let mut guard = RUNNING.acquire()?;
    let dir = folder();
    let target = installer_path(&dir, &release.version)?;
    let part = target.with_extension("part");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // Older downloaded installers are no longer needed.
    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        if entry.path().extension().is_some_and(|ext| ext == "exe" || ext == "part") { let _ = std::fs::remove_file(entry.path()); }
    }
    guard.track_part(part.clone());
    let (_, test) = feed();
    let child = background_command(curl())
        .args(["--disable", "--silent", "--show-error", "--fail", "--location", "--retry", "3", "--proto", protocols(test), "-A", "Aletheia-updater", "--output"])
        .arg(&part).arg(&release.url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()
        .map_err(|e| format!("Could not start the download: {e}"))?;
    RUNNING.attach_child(child)?;
    let status = loop {
        let done = std::fs::metadata(&part).map_or(0, |m| m.len());
        let _ = app.emit("update-download", Progress { done, total: release.bytes, stage: "download", verification: None });
        match RUNNING.poll_child()? {
            PollOutcome::Running => std::thread::sleep(Duration::from_millis(250)),
            PollOutcome::Finished(status) => break Some(status),
            PollOutcome::Cancelled => break None,
        }
    };
    let Some(_) = status.filter(|status| status.success()) else {
        return Err(if status.is_none() { "Update cancelled.".into() } else { "The download failed. Check the internet connection and try again.".into() });
    };
    let _ = app.emit("update-download", Progress { done: release.bytes, total: release.bytes, stage: "verify", verification: None });
    let check = verify_and_commit(&mut guard, &part, &target, &release.sha256)?;
    let _ = app.emit("update-download", Progress { done: release.bytes, total: release.bytes, stage: "verify", verification: Some(check.message()) });
    if let Some(found) = lock(&FOUND).as_mut() { found.1 = Some(target); }
    Ok(check.message().into())
}

/// Verifies the installer, saves a recovery copy of the open project, starts
/// the installer (passive: progress only, then it opens the new version) and
/// quits.
#[tauri::command]
pub fn install_update(app: AppHandle) -> Result<String, String> {
    let (release, installer) = {
        let found = lock(&FOUND);
        let (release, path) = found.as_ref().ok_or("Download the update first.")?;
        let installer = path.clone().filter(|path| path.is_file()).ok_or("Download the update first.")?;
        (release.clone(), installer)
    };
    let check = verify_installer(&installer, &release.sha256)?;
    let _ = app.emit("update-download", Progress { done: release.bytes, total: release.bytes, stage: "verify", verification: Some(check.message()) });
    if let Some(session) = lock(&app.state::<crate::App>().session).as_mut() {
        session.history.sync(true).map_err(|e| format!("Could not save a recovery copy first: {e}"))?;
    }
    launch(&installer)?;
    app.exit(0);
    Ok(check.message().into())
}

/// Opens the release page in the default browser (only Aletheia's own releases).
#[tauri::command]
pub fn open_release_page() -> Result<(), String> {
    let page = lock(&FOUND).as_ref().map(|(release, _)| release.page.clone())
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
    use std::sync::{Arc, Barrier};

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

    #[test]
    fn release_finds_the_version_named_installer_and_ignores_the_portable_exe() {
        let sha = "30282e20ad30b92a06054b4d0455bf2e5390d370bcde5759fd19e1f791d3ee74";
        let other = "99f53ca2ff895925b74d99bcd02de05e7a91dc992902ed298ce951aceb914d29";
        let json = serde_json::json!({
            "tag_name": "v1.0.10", "html_url": "https://github.com/HakuRei-1X/Aletheia/releases/tag/v1.0.10",
            "assets": [
                { "name": "Aletheia-1.0.10.exe", "size": 9, "browser_download_url": "https://example.invalid/p.exe", "digest": format!("sha256:{other}") },
                { "name": "Aletheia-1.0.10-Setup.exe", "size": 5, "browser_download_url": "https://example.invalid/s.exe", "digest": format!("sha256:{sha}") }
            ]
        });
        let release = parse_release(&json).unwrap();
        assert_eq!((release.version.as_str(), release.sha256.as_str(), release.bytes), ("1.0.10", sha, 5));
        // The installer of another version is not this release's installer.
        let mut wrong = json.clone();
        wrong["assets"][1]["name"] = "Aletheia-1.0.9-Setup.exe".into();
        assert!(parse_release(&wrong).is_err());
    }

    #[test]
    fn rejects_bad_versions_and_filenames() {
        let sha = "cad30a958f90dcbb2d7afa751d0d7850bad1d292f14ab8fc8cd9816a8811b4e1";
        let bad_values = [
            "",
            ".",
            "..",
            "../1.0.0",
            "1.0/2",
            "1.0\\2",
            "1..2",
            "v1.0/evil",
            "v..\\evil",
            "1.0\0.0",
        ];
        for bad in bad_values {
            let json = serde_json::json!({
                "tag_name": bad,
                "html_url": "https://github.com/HakuRei-1X/Aletheia/releases/tag/v1.0.0",
                "assets": [{ "name": "Aletheia-Setup.exe", "size": 5, "browser_download_url": "https://example.invalid/a.exe", "digest": format!("sha256:{sha}") }]
            });
            assert!(parse_release(&json).is_err(), "expected release version {bad:?} to be rejected");
            assert!(validate_safe_name(bad, "installer file name").is_err(), "expected file name {bad:?} to be rejected");
            assert!(installer_path(Path::new("updates"), bad).is_err(), "expected installer_path({bad:?}) to fail");
        }
        assert!(validate_safe_name("Aletheia-Setup.exe", "installer file name").is_ok());
        assert!(installer_path(Path::new("updates"), "0.9.74-beta.1").is_ok());
    }

    #[test]
    fn concurrent_download_guard_allows_only_one() {
        let slot = Arc::new(DownloadSlot::new());
        let first = slot.acquire().unwrap();
        assert!(slot.acquire().is_err());
        drop(first);

        let threads = 8;
        let start = Arc::new(Barrier::new(threads));
        let finished = Arc::new(Barrier::new(threads));
        let mut handles = Vec::with_capacity(threads);
        for _ in 0..threads {
            let slot = Arc::clone(&slot);
            let start = Arc::clone(&start);
            let finished = Arc::clone(&finished);
            handles.push(std::thread::spawn(move || {
                start.wait();
                let acquired = slot.acquire();
                let ok = acquired.is_ok();
                finished.wait();
                drop(acquired);
                ok
            }));
        }
        let winners = handles.into_iter().map(|h| h.join().unwrap()).filter(|&ok| ok).count();
        assert_eq!(winners, 1);
        assert!(slot.acquire().is_ok());
    }

    #[test]
    fn hash_mismatch_fails_and_cleans_up_part() {
        let dir = tempfile::tempdir().unwrap();
        let target = installer_path(dir.path(), "0.9.74").unwrap();
        let part = target.with_extension("part");
        std::fs::write(&part, b"unsigned installer bytes").unwrap();
        let good_sha = crate::whisper_models::sha256(&part).unwrap();
        let bad_sha = "0".repeat(64);

        let slot = DownloadSlot::new();
        {
            let mut guard = slot.acquire().unwrap();
            guard.track_part(part.clone());
            let err = verify_and_commit(&mut guard, &part, &target, &bad_sha).unwrap_err();
            assert!(err.contains("SHA-256"), "unexpected error: {err}");
        }
        assert!(!part.exists(), ".part file should be deleted on hash mismatch");
        assert!(!target.exists(), "target should not be created on hash mismatch");

        std::fs::write(&part, b"unsigned installer bytes").unwrap();
        {
            let mut guard = slot.acquire().unwrap();
            guard.track_part(part.clone());
            let check = verify_and_commit(&mut guard, &part, &target, &good_sha).unwrap();
            assert_eq!(check, Verification::Sha256);
            assert!(check.message().contains("SHA-256"));
        }
        assert!(!part.exists(), ".part file should have been renamed to target");
        assert!(target.is_file(), "target should exist after verification succeeds");
    }

    #[test]
    fn sha256_is_required_even_with_a_valid_signature() {
        let ours = Authenticode::Valid(format!("CN={SIGNER_CN}, O=Aletheia"));
        let theirs = Authenticode::Valid("CN=Someone Else, O=Evil".into());
        assert!(decide_verification(false, Authenticode::Valid(format!("CN={SIGNER_CN}"))).unwrap_err().contains("SHA-256"));
        assert!(decide_verification(false, Authenticode::Unsigned).is_err());
        assert_eq!(decide_verification(true, ours), Ok(Verification::Sha256AndAuthenticode));
        // A valid signature from another publisher is not counted.
        assert_eq!(decide_verification(true, theirs), Ok(Verification::Sha256));
        assert_eq!(decide_verification(true, Authenticode::Unsigned), Ok(Verification::Sha256));
        assert!(decide_verification(true, Authenticode::Invalid("HashMismatch".into())).is_err());
        assert!(Verification::Sha256AndAuthenticode.message().contains("SHA-256"));
        assert_eq!(parse_authenticode("valid:CN=HakuRei-1X\r\n"), Authenticode::Valid("CN=HakuRei-1X".into()));
        assert_eq!(parse_authenticode("invalid:NotTrusted"), Authenticode::Invalid("NotTrusted".into()));
        assert_eq!(parse_authenticode("valid"), Authenticode::Unsigned);
        assert_eq!(subject_cn("O=Org, CN=\"HakuRei-1X\", C=US"), Some("HakuRei-1X"));
        assert_eq!(subject_cn("O=Org"), None);
    }

    #[test]
    fn cancel_stops_download_and_cleans_up_part() {
        fn spawn_sleeper() -> Child {
            #[cfg(windows)]
            {
                background_command("ping")
                    .args(["-n", "10", "127.0.0.1"])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap()
            }
            #[cfg(not(windows))]
            {
                background_command("sleep")
                    .arg("10")
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap()
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join("Aletheia-0.9.74-Setup.part");
        let slot = DownloadSlot::new();

        // Cancel while running.
        std::fs::write(&part, b"partial").unwrap();
        {
            let mut guard = slot.acquire().unwrap();
            guard.track_part(part.clone());
            slot.attach_child(spawn_sleeper()).unwrap();
            assert!(matches!(slot.poll_child(), Ok(PollOutcome::Running)));
            slot.cancel();
            assert!(matches!(slot.poll_child(), Ok(PollOutcome::Cancelled)));
        }
        assert!(!part.exists(), ".part file should be deleted on cancel");
        assert!(slot.acquire().is_ok(), "slot should be idle after cancel");

        // Cancel before child is attached.
        std::fs::write(&part, b"partial").unwrap();
        {
            let mut guard = slot.acquire().unwrap();
            guard.track_part(part.clone());
            slot.cancel();
            let err = slot.attach_child(spawn_sleeper()).unwrap_err();
            assert!(err.contains("cancelled"), "unexpected error: {err}");
        }
        assert!(!part.exists(), ".part file should be deleted when cancelled before attach");
        assert!(slot.acquire().is_ok(), "slot should be idle after early cancel");
    }

    #[test]
    fn poison_safe_lock_recovers_after_panic() {
        let mutex = Arc::new(Mutex::new(42u32));
        let poisoned = Arc::clone(&mutex);
        let _ = std::thread::spawn(move || {
            let mut guard = poisoned.lock().unwrap();
            *guard = 99;
            panic!("intentional poison");
        }).join();
        assert!(mutex.is_poisoned());
        assert_eq!(*lock(&mutex), 99);
    }
}
