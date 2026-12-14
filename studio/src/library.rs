//! Clip library: the Medal folder, the user's bookmarked folders, recent
//! projects and autosaved drafts. Shares Classic's data folder.
use serde::{Deserialize, Serialize};
use sl_envy_engine::{import, media, storage};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

fn read_json<T: for<'a> Deserialize<'a> + Default>(name: &str) -> T {
    std::fs::read(storage::data_dir().join(name)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
fn write_json<T: Serialize>(name: &str, value: &T) -> Result<(), String> {
    let dir = storage::data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    storage::write_atomic(&dir.join(name), &serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?)
}

fn medal_candidates() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        for f in ["Videos/Medal/Clips", "Videos/Medal", "Movies/Medal", "Medal/Clips", "Medal", "Videos/Medal.tv", "Documents/Medal"] { roots.push(Path::new(&home).join(f)); }
    }
    for name in ["OneDrive", "OneDriveConsumer"] {
        if let Some(base) = std::env::var_os(name) { for d in ["Videos/Medal/Clips", "Videos/Medal"] { roots.push(Path::new(&base).join(d)); } }
    }
    for drive in ['C', 'D', 'E', 'F', 'G'] { for d in ["Medal/Clips", "Medal", "Videos/Medal"] { roots.push(format!("{drive}:/{d}").into()); } }
    roots
}

/// True when a folder (or its subfolders) holds at least one video.
fn has_video(dir: &Path, depth: u32) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else { return false };
    let mut subdirs = Vec::new();
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() { subdirs.push(p); } else if kind_of(&p) == Some("video") { return true; }
    }
    depth < 6 && subdirs.iter().any(|d| has_video(d, depth + 1))
}

/// Where Medal keeps clips: the folder chosen in Classic or Studio, else the
/// first usual place that actually holds videos (as Classic looks).
pub fn medal_folder() -> Option<PathBuf> {
    if let Ok(bytes) = std::fs::read(storage::data_dir().join("medal-folder.json")) {
        if let Ok(p) = serde_json::from_slice::<PathBuf>(&bytes) { if p.is_dir() { return Some(p); } }
    }
    let existing: Vec<PathBuf> = medal_candidates().into_iter().filter(|p| p.is_dir()).collect();
    existing.iter().find(|p| has_video(p, 0)).cloned().or_else(|| existing.into_iter().next()).map(medal_root)
}

/// Medal keeps clips in `Clips` and edits, reels and Video Editor exports in
/// sibling folders. List from the Medal folder itself so none are missed.
fn medal_root(found: PathBuf) -> PathBuf {
    let is_clips = found.file_name().is_some_and(|n| n.eq_ignore_ascii_case("clips"));
    match found.parent() {
        Some(parent) if is_clips && parent.file_name().is_some_and(|n| n.to_string_lossy().to_ascii_lowercase().contains("medal")) => parent.to_path_buf(),
        _ => found,
    }
}

/// Folders apps keep for themselves (Medal's thumbnail caches, temp files).
fn skipped_folder(name: &str) -> bool {
    name.starts_with('.') || ["thumbnails", "temp", "databases", "cache", "$recycle.bin"].iter().any(|w| name.eq_ignore_ascii_case(w))
}

/// Poster images Medal writes beside clips (`thumbnail-…jpg`).
fn generated_thumbnail(path: &Path, kind: &str) -> bool {
    kind == "image" && path.file_stem().is_some_and(|s| s.to_string_lossy().to_ascii_lowercase().starts_with("thumbnail"))
}

/// The game a Medal clip belongs to: its folder under Clips, else the name
/// Medal puts before the date in flat folders ("MedalTVValorant2026…").
fn game_for(relative: &Path, name: &str) -> String {
    let mut parents = relative.parent().into_iter().flat_map(|p| p.iter()).filter_map(|p| p.to_str()).map(str::trim).filter(|p| !p.is_empty());
    if let Some(first) = parents.next() {
        if !["clips", "medal", "videos"].iter().any(|w| first.eq_ignore_ascii_case(w)) { return first.into(); }
        if let Some(game) = parents.next() { return game.into(); }
    }
    let name = ["medaltv", "medal tv"].iter().find_map(|prefix| name.get(..prefix.len()).filter(|s| s.eq_ignore_ascii_case(prefix)).map(|_| &name[prefix.len()..]))
        .unwrap_or(name).trim_start_matches([' ', '_', '-']);
    if let Some(year) = name.as_bytes().windows(4).position(|w| (&w[..2] == b"19" || &w[..2] == b"20") && w[2..].iter().all(u8::is_ascii_digit)) {
        let game = name[..year].trim_end_matches([' ', '_', '-']);
        if game.len() > 1 && game.starts_with(|c: char| c.is_ascii_alphabetic()) {
            let mut spaced = String::new();
            let mut lower = false;
            for c in game.chars() { if lower && c.is_ascii_uppercase() { spaced.push(' '); } spaced.push(c); lower = c.is_ascii_lowercase(); }
            return spaced;
        }
    }
    String::new()
}

pub fn set_medal_folder(path: &Path) -> Result<(), String> { write_json("medal-folder.json", &path) }

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Bookmark { pub name: String, pub path: String }

#[derive(Serialize)]
pub struct Places { pub medal: Option<String>, pub bookmarks: Vec<Bookmark> }

pub fn places() -> Places {
    Places { medal: medal_folder().map(|p| p.display().to_string()), bookmarks: read_json("studio-bookmarks.json") }
}

pub fn add_bookmark(path: &Path) -> Result<Places, String> {
    let mut list: Vec<Bookmark> = read_json("studio-bookmarks.json");
    let text = path.display().to_string();
    if !list.iter().any(|b| b.path == text) {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| text.clone());
        list.push(Bookmark { name, path: text });
        write_json("studio-bookmarks.json", &list)?;
    }
    Ok(places())
}

pub fn remove_bookmark(path: &str) -> Result<Places, String> {
    let mut list: Vec<Bookmark> = read_json("studio-bookmarks.json");
    list.retain(|b| b.path != path);
    write_json("studio-bookmarks.json", &list)?;
    Ok(places())
}

#[derive(Serialize)]
pub struct Clip { pub path: String, pub name: String, pub game: String, pub kind: &'static str, pub bytes: u64, pub modified: u64 }

fn kind_of(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    if import::VIDEO.contains(&ext.as_str()) || ext == "m4v" { Some("video") }
    else if import::AUDIO.contains(&ext.as_str()) { Some("audio") }
    else if import::IMAGE.contains(&ext.as_str()) { Some("image") }
    else { None }
}

/// Media in `folder` and its subfolders (three levels), newest first. The
/// game is the first subfolder under `folder`, as Medal sorts clips.
pub fn list(folder: &Path) -> Vec<Clip> {
    fn walk(root: &Path, dir: &Path, depth: u32, out: &mut Vec<Clip>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let path = e.path();
            if path.is_dir() {
                let skip = path.file_name().is_some_and(|n| skipped_folder(&n.to_string_lossy()));
                if depth < 6 && !skip { walk(root, &path, depth + 1, out); }
                continue;
            }
            let Some(kind) = kind_of(&path) else { continue };
            if generated_thumbnail(&path, kind) { continue; }
            let meta = e.metadata().ok();
            let modified = meta.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
            let rel = path.strip_prefix(root).unwrap_or(&path);
            let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let game = game_for(rel, &stem);
            out.push(Clip { path: path.display().to_string(), name: path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
                game, kind, bytes: meta.map_or(0, |m| m.len()), modified });
        }
    }
    let mut out = Vec::new();
    walk(folder, folder, 0, &mut out);
    out.sort_by(|a, b| b.modified.cmp(&a.modified));
    out
}

#[derive(Clone, Copy, PartialEq)]
struct Fingerprint { bytes: u64, modified: SystemTime }

type DurationCache = HashMap<PathBuf, (Fingerprint, f64)>;

fn cached_duration(cache: &mut DurationCache, path: &Path, probe: impl FnOnce() -> Option<f64>) -> Option<f64> {
    let metadata = std::fs::metadata(path).ok()?;
    if !metadata.is_file() { return None; }
    let fingerprint = Fingerprint { bytes: metadata.len(), modified: metadata.modified().ok()? };
    if let Some(&(known, seconds)) = cache.get(path) {
        if known == fingerprint { return Some(seconds); }
    }
    let seconds = probe().filter(|value| value.is_finite() && *value > 0.0)?;
    if cache.len() >= 8192 { cache.clear(); }
    cache.insert(path.to_path_buf(), (fingerprint, seconds));
    Some(seconds)
}

pub fn durations(paths: Vec<String>) -> Vec<(String, Option<f64>)> {
    static CACHE: LazyLock<Mutex<DurationCache>> = LazyLock::new(|| Mutex::new(HashMap::new()));
    paths.into_iter().take(12).map(|path| {
        let source = Path::new(&path);
        let seconds = if kind_of(source) == Some("video") {
            // Keep duration probing serial, including during a folder switch.
            cached_duration(&mut CACHE.lock().unwrap(), source, || media::probe(source).ok().map(|clip| clip.duration()))
        } else { None };
        (path, seconds)
    }).collect()
}

/// A small JPEG poster for a video, cached in the data folder.
pub fn thumbnail(path: &Path) -> Result<Vec<u8>, String> {
    use std::hash::{Hash, Hasher};
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (path, meta.len(), meta.modified().ok()).hash(&mut h);
    let dir = storage::data_dir().join("Studio thumbnails");
    let cached = dir.join(format!("{:016x}.jpg", h.finish()));
    if let Ok(bytes) = std::fs::read(&cached) { return Ok(bytes); }
    if kind_of(path) == Some("image") { return std::fs::read(path).map_err(|e| e.to_string()); }
    // At most three FFmpeg posters at a time, so a big library can't swamp the PC.
    static SLOTS: (std::sync::Mutex<u32>, std::sync::Condvar) = (std::sync::Mutex::new(0), std::sync::Condvar::new());
    let mut busy = SLOTS.1.wait_while(SLOTS.0.lock().unwrap(), |n| *n >= 3).unwrap();
    *busy += 1;
    drop(busy);
    struct Release;
    impl Drop for Release { fn drop(&mut self) { *SLOTS.0.lock().unwrap() -= 1; SLOTS.1.notify_one(); } }
    let _release = Release;
    if let Ok(bytes) = std::fs::read(&cached) { return Ok(bytes); }
    let out = media::background_command(media::ffmpeg_path())
        .args(["-v", "error", "-ss", "1", "-i"]).arg(path)
        .args(["-frames:v", "1", "-vf", "scale=320:-2", "-q:v", "5", "-f", "image2pipe", "-vcodec", "mjpeg", "-"])
        .output().map_err(|e| e.to_string())?;
    if out.stdout.is_empty() { return Err("No picture".into()); }
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(&cached, &out.stdout);
    Ok(out.stdout)
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Recent { pub name: String, pub path: String }

pub fn recent() -> Vec<Recent> {
    let list: Vec<Recent> = read_json("studio-recent.json");
    list.into_iter().filter(|r| Path::new(&r.path).is_file()).collect()
}

pub fn remember(path: &Path, name: &str) {
    let mut list: Vec<Recent> = read_json("studio-recent.json");
    let text = path.display().to_string();
    list.retain(|r| r.path != text);
    list.insert(0, Recent { name: name.into(), path: text });
    list.truncate(12);
    let _ = write_json("studio-recent.json", &list);
}

#[derive(Serialize)]
pub struct Draft {
    pub path: String,
    pub name: String,
    pub file_name: String,
    pub modified: u64,
    pub bytes: u64,
    pub active: bool,
}

pub fn recovery_path(root: &Path, path: &Path) -> Result<PathBuf, String> {
    let directory = root.join("Recovery").canonicalize().map_err(|e| e.to_string())?;
    let path = path.canonicalize().map_err(|e| e.to_string())?;
    if path.parent() != Some(directory.as_path()) || path.extension().is_none_or(|ext| ext != "json") || !path.is_file() {
        return Err("Choose a JSON draft in the Recovery folder.".into());
    }
    Ok(path)
}

pub enum RecoveryAction<'a> {
    List,
    Rename { path: &'a Path, name: &'a str },
    Remove { path: &'a Path },
}

/// Classic and Studio share both recovery snapshots and their separate display labels.
pub fn recovery(root: &Path, action: RecoveryAction<'_>, protected: &[&Path]) -> Result<Vec<Draft>, String> {
    let active: Vec<_> = protected.iter().filter_map(|path| path.canonicalize().ok()).collect();
    let labels_path = root.join("Recovery labels.json");
    let mut labels: BTreeMap<String, String> = match fs::read(&labels_path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("Could not read recovery labels. {e}"))?,
        Err(e) if e.kind() == ErrorKind::NotFound => BTreeMap::new(),
        Err(e) => return Err(e.to_string()),
    };
    let save_labels = |labels: &BTreeMap<String, String>| {
        storage::write_atomic(&labels_path, &serde_json::to_vec(labels).map_err(|e| e.to_string())?)
    };
    match action {
        RecoveryAction::List => {}
        RecoveryAction::Rename { path, name } => {
            let path = recovery_path(root, path)?;
            let key = path.file_name().unwrap().to_string_lossy();
            let name = name.trim();
            if name.is_empty() {
                labels.remove(key.as_ref());
            } else {
                labels.insert(key.into_owned(), name.to_owned());
            }
            save_labels(&labels)?;
        }
        RecoveryAction::Remove { path } => {
            let path = recovery_path(root, path)?;
            if active.contains(&path) {
                return Err("Save or close this project before removing its autosave.".into());
            }
            fs::remove_file(&path).map_err(|e| e.to_string())?;
            if labels.remove(path.file_name().unwrap().to_string_lossy().as_ref()).is_some() {
                save_labels(&labels)?;
            }
        }
    }
    let files = match fs::read_dir(root.join("Recovery")) {
        Ok(files) => files,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    let mut drafts = Vec::new();
    for entry in files.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|ext| ext != "json") || !entry.file_type().is_ok_and(|kind| kind.is_file()) {
            continue;
        }
        let Ok(metadata) = entry.metadata() else { continue };
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let name = labels.get(&file_name).cloned().or_else(|| {
            let value: serde_json::Value = serde_json::from_slice(&fs::read(&path).ok()?).ok()?;
            value["name"].as_str().filter(|name| !name.trim().is_empty()).map(str::to_owned)
        }).unwrap_or_else(|| file_name.clone());
        let modified = metadata.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        let active = path.canonicalize().is_ok_and(|file| active.contains(&file));
        drafts.push(Draft { path: path.display().to_string(), name, file_name, modified, bytes: metadata.len(), active });
    }
    drafts.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.file_name.cmp(&b.file_name)));
    Ok(drafts)
}

/// Reads the shared autosave interval from Preferences.
pub fn autosave_seconds() -> u64 {
    #[derive(Deserialize, Default)] #[serde(default)] struct P { autosave_seconds: u64 }
    let p: P = read_json("preferences.json");
    if p.autosave_seconds == 0 { 60 } else { p.autosave_seconds }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_shares_classic_labels_and_protects_active_and_saved_projects() {
        let root = std::env::temp_dir().join(format!(
            "sl-envy-recovery-{}-{}", std::process::id(),
            SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos(),
        ));
        fs::create_dir(&root).unwrap();
        struct RemoveOnDrop(PathBuf);
        impl Drop for RemoveOnDrop {
            fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
        }
        let _cleanup = RemoveOnDrop(root.clone());

        let directory = root.join("Recovery");
        fs::create_dir(&directory).unwrap();
        let draft = directory.join("draft.json");
        let saved = root.join("project.json");
        let nested = directory.join("nested.json");
        let original = br#"{"name":"Interview edit"}"#;
        fs::write(&draft, original).unwrap();
        fs::write(&saved, original).unwrap();
        fs::create_dir(&nested).unwrap();
        let labels = root.join("Recovery labels.json");
        fs::write(&labels, br#"{"draft.json":"Classic label"}"#).unwrap();

        let list = recovery(&root, RecoveryAction::List, &[&draft]).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "Classic label");
        assert_eq!(list[0].file_name, "draft.json");
        assert!(list[0].active);
        assert!(recovery(&root, RecoveryAction::Remove { path: &draft }, &[&draft]).is_err());
        assert!(recovery(&root, RecoveryAction::Remove { path: &saved }, &[]).is_err());
        assert!(recovery_path(&root, &saved).is_err());
        assert!(recovery_path(&root, &nested).is_err());
        assert_eq!(fs::read(&saved).unwrap(), original);

        let renamed = recovery(&root, RecoveryAction::Rename { path: &draft, name: " Studio label " }, &[]).unwrap();
        assert_eq!(renamed[0].name, "Studio label");
        assert_eq!(fs::read(&draft).unwrap(), original);
        let restored = recovery(&root, RecoveryAction::Rename { path: &draft, name: "" }, &[]).unwrap();
        assert_eq!(restored[0].name, "Interview edit");
        recovery(&root, RecoveryAction::Rename { path: &draft, name: "Before export" }, &[]).unwrap();
        assert!(recovery(&root, RecoveryAction::Remove { path: &draft }, &[]).unwrap().is_empty());
        assert!(!draft.exists());
        assert_eq!(fs::read(&saved).unwrap(), original);
        assert_eq!(fs::read_to_string(&labels).unwrap(), "{}");
    }

    #[test]
    fn medal_lists_from_its_root_without_thumbnail_caches() {
        let root = std::env::temp_dir().join(format!("aletheia-medal-{}", std::process::id()));
        let medal = root.join("Medal");
        for dir in ["Clips/Valorant", "Edits", "Thumbnails", ".Thumbnails", "Video-Editor", "Screenshots"] { fs::create_dir_all(medal.join(dir)).unwrap(); }
        for file in ["Clips/Valorant/MedalTVValorant20261201.mp4", "Edits/edit.mp4", "Thumbnails/a.jpg", ".Thumbnails/b.jpg",
            "Video-Editor/render.mp4", "Video-Editor/thumbnail-1795533985056.jpg", "Screenshots/shot.png"] { fs::write(medal.join(file), b"x").unwrap(); }
        assert_eq!(medal_root(medal.join("Clips")), medal);
        assert_eq!(medal_root(root.join("Videos")), root.join("Videos"));
        let mut names: Vec<String> = list(&medal).into_iter().map(|c| c.name).collect();
        names.sort();
        assert_eq!(names, ["MedalTVValorant20261201", "edit", "render", "shot"]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn duration_cache_reuses_only_matching_file_fingerprints() {
        let path = std::env::current_exe().unwrap();
        let mut cache = DurationCache::new();
        assert_eq!(cached_duration(&mut cache, &path, || Some(5.0)), Some(5.0));
        assert_eq!(cached_duration(&mut cache, &path, || panic!("Cache should be used")), Some(5.0));
        cache.get_mut(&path).unwrap().0.bytes += 1;
        assert_eq!(cached_duration(&mut cache, &path, || Some(18.0)), Some(18.0));
    }
}
