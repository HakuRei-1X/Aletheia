use crate::model::Project;
use std::{collections::VecDeque, fs, io::Write, path::{Path,PathBuf}, time::{Duration,Instant}};

pub fn write_atomic(path: &Path, data: &[u8]) -> Result<(),String> {
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    file.write_all(data).and_then(|_| file.as_file().sync_all()).map_err(|e| e.to_string())?;
    file.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("ALETHEIA_DATA_DIR") { return PathBuf::from(dir); }
    // Test builds (this crate's tests, and the Studio and Classic test
    // builds through the dev-only `isolated-data` feature) never touch the
    // user's preferences or Recovery list.
    if cfg!(any(test, feature = "isolated-data")) {
        return std::env::temp_dir().join("aletheia-test-data").join(std::process::id().to_string());
    }
    let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("XDG_DATA_HOME")).map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("Sl-Envy Native")
}

static AUTOSAVE_SECONDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(60);
pub fn set_autosave_seconds(seconds: u64) { AUTOSAVE_SECONDS.store(seconds.clamp(5, 3600), std::sync::atomic::Ordering::Relaxed); }
#[allow(non_snake_case)]
fn AUTOSAVE_INTERVAL() -> Duration { Duration::from_secs(AUTOSAVE_SECONDS.load(std::sync::atomic::Ordering::Relaxed)) }

pub struct History {
    pub draft: Option<PathBuf>,
    previous: VecDeque<(u64,Vec<u8>)>,
    next: Vec<(u64,Vec<u8>)>,
    checkpoint: u64,
    sequence: u64,
    current: Vec<u8>,
    saved: Vec<u8>,
    last_draft: Vec<u8>,
    last_checkpoint: Option<Instant>,
    last_sync: Instant,
}

impl History {
    pub fn new(project: &Project) -> Self {
        let state = serde_json::to_vec(project).unwrap_or_default();
        Self { checkpoint: 0, sequence: 0, draft: None, previous: VecDeque::new(), next: Vec::new(), saved: state.clone(),
            current: state, last_draft: Vec::new(), last_checkpoint: None, last_sync: Instant::now() }
    }

    pub fn changed(&mut self, p: &Project, merge: bool) {
        let Ok(state) = serde_json::to_vec(p) else { return };
        if state == self.current { return; }
        let old = std::mem::replace(&mut self.current, state);
        if !merge || self.last_checkpoint.is_none_or(|t| t.elapsed() > Duration::from_millis(450)) {
            self.previous.push_back((self.checkpoint,old));
            if self.previous.len() > 60 { self.previous.pop_front(); }
        }
        self.sequence += 1;
        self.checkpoint = self.sequence;
        self.last_checkpoint = merge.then(Instant::now);
        self.next.clear();
    }

    pub fn undo(&mut self, redo: bool) -> Option<Project> {
        let (checkpoint,state) = if redo { self.next.pop()? } else { self.previous.pop_back()? };
        let project = serde_json::from_slice(&state).ok()?;
        let old = std::mem::replace(&mut self.current, state);
        let prior = (self.checkpoint,old);
        self.checkpoint = checkpoint;
        if redo { self.previous.push_back(prior); } else { self.next.push(prior); }
        self.last_checkpoint = None;
        Some(project)
    }

    /// Session-local identity. Recreating the same bytes on a new branch
    /// must not resurrect a previously undone assistant edit.
    pub fn checkpoint(&self) -> u64 { self.checkpoint }
    pub fn contains_checkpoint(&self,id:u64) -> bool {
        self.checkpoint==id || self.previous.iter().any(|(key,_)|*key==id)
    }

    /// True when the project on disk matches the editor: nothing to recover.
    pub fn is_saved(&self) -> bool { self.current == self.saved }
    pub fn can_undo(&self) -> bool { !self.previous.is_empty() }
    pub fn can_redo(&self) -> bool { !self.next.is_empty() }
    pub fn save_status(&self, named_file: bool) -> &'static str {
        if self.current == self.saved {
            if named_file { "Saved locally" } else { "Local project" }
        } else if self.current == self.last_draft {
            "Autosaved draft"
        } else {
            "Unsaved changes"
        }
    }
    pub fn saved(&mut self) {
        self.saved.clone_from(&self.current);
        self.last_draft.clear();
        if let Some(path) = self.draft.take() { let _ = fs::remove_file(path); }
    }

    pub fn next_autosave(&self) -> Option<Duration> {
        let unsaved = if self.current == self.saved {
            self.draft.is_some()
        } else {
            self.current != self.last_draft
        };
        unsaved.then(|| AUTOSAVE_INTERVAL().saturating_sub(self.last_sync.elapsed()))
    }

    pub fn sync(&mut self, force: bool) -> Result<(),String> {
        if !force && self.last_sync.elapsed() < AUTOSAVE_INTERVAL() { return Ok(()); }
        self.last_sync = Instant::now();
        if self.current == self.saved {
            self.saved();
            return Ok(());
        }
        // A forced save (Force close, Retry) rewrites a draft that went missing.
        if self.current == self.last_draft
            && (!force || self.draft.as_ref().is_some_and(|path| path.is_file())) { return Ok(()); }
        if self.draft.is_none() {
            let dir = data_dir().join("Recovery");
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let file = tempfile::Builder::new().prefix("Edit-").suffix(".json").tempfile_in(dir).map_err(|e| e.to_string())?;
            let (_, path) = file.keep().map_err(|e| e.to_string())?;
            self.draft = Some(path);
        }
        write_atomic(self.draft.as_ref().unwrap(), &self.current)?;
        self.last_draft.clone_from(&self.current);
        Ok(())
    }

    pub fn recovered(&mut self, p: &Project) {
        self.current = serde_json::to_vec(p).unwrap_or_default();
        self.saved.clear();
    }
}

impl Drop for History {
    fn drop(&mut self) { let _ = self.sync(true); }
}


#[test]
fn forced_sync_recreates_a_missing_draft() {
    let mut p = Project::default();
    let mut h = History::new(&p);
    p.fps = 24.0;
    h.changed(&p, false);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Edit-test.json");
    h.draft = Some(path.clone());
    h.sync(true).unwrap();
    assert!(path.is_file());
    fs::remove_file(&path).unwrap();
    h.sync(false).unwrap();
    h.sync(true).unwrap();
    assert!(path.is_file(), "Retry must write the draft again");
    let saved: Project = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved.fps, 24.0);
    h.draft = None;
}

#[test]
fn checkpoint_follows_undo_redo_and_branch_replacement() {
    let mut p=Project::default();
    let mut h=History::new(&p);
    p.name="One".into();
    h.changed(&p,false);
    let id=h.checkpoint();
    p.fps=48.;
    h.changed(&p,true);
    assert!(h.contains_checkpoint(id));
    let old=h.undo(false).unwrap();
    assert_eq!(h.checkpoint(),id);
    h.undo(false).unwrap();
    assert!(!h.contains_checkpoint(id));
    h.undo(true).unwrap();
    assert!(h.contains_checkpoint(id));
    h.undo(false).unwrap();
    h.changed(&old,false);
    assert!(!h.contains_checkpoint(id));
    assert!(!h.can_redo());
    h.saved();
}
