//! First-launch terms. The installer shows TERMS.md too, but the portable exe
//! and updates skip the installer, so the app asks once per version of the
//! terms and remembers the answer in `terms-accepted.json` in the data folder.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const TEXT: &str = include_str!("../../TERMS.md");
const FILE: &str = "terms-accepted.json";

#[derive(Serialize, Deserialize, Default)]
struct Record {
    version: String,
    accepted_at: u64,
}

#[derive(Serialize)]
pub struct TermsStatus {
    pub text: String,
    pub version: String,
    pub accepted: bool,
}

/// A short, stable id of the terms text (line endings and trailing space ignored).
fn version_of(text: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for line in text.lines() {
        for byte in line.trim_end().bytes().chain(std::iter::once(b'\n')) {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
    }
    format!("{:08x}", (hash >> 32) as u32 ^ hash as u32)
}

fn accepted_in(dir: &Path, version: &str) -> bool {
    std::fs::read(dir.join(FILE)).ok()
        .and_then(|bytes| serde_json::from_slice::<Record>(&bytes).ok())
        .is_some_and(|record| record.version == version)
}

fn remember_in(dir: &Path, version: &str) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Could not save your answer: {e}"))?;
    let record = Record {
        version: version.to_owned(),
        accepted_at: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
    };
    let path: PathBuf = dir.join(FILE);
    let temp = dir.join(format!("{FILE}.part"));
    std::fs::write(&temp, serde_json::to_vec_pretty(&record).map_err(|e| e.to_string())?)
        .and_then(|()| std::fs::rename(&temp, &path))
        .map_err(|e| format!("Could not save your answer: {e}"))
}

#[tauri::command]
pub fn terms_status() -> TermsStatus {
    let version = version_of(TEXT);
    let accepted = accepted_in(&sl_envy_engine::storage::data_dir(), &version);
    TermsStatus { text: TEXT.replace("\r\n", "\n"), version, accepted }
}

#[tauri::command]
pub fn accept_terms() -> Result<(), String> {
    remember_in(&sl_envy_engine::storage::data_dir(), &version_of(TEXT))
}

/// The user declined: nothing was saved, so the screen returns next launch.
#[tauri::command]
pub fn decline_terms(app: tauri::AppHandle) {
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_ignores_line_endings_and_trailing_space() {
        assert_eq!(version_of("a  \r\nb\r\n"), version_of("a\nb\n"));
        assert_ne!(version_of("a\nb\n"), version_of("a\nc\n"));
    }

    #[test]
    fn answer_is_remembered_only_for_the_same_version() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!accepted_in(dir.path(), "v1"));
        remember_in(dir.path(), "v1").unwrap();
        assert!(accepted_in(dir.path(), "v1"));
        assert!(!accepted_in(dir.path(), "v2"), "changed terms are asked again");
    }

    #[test]
    fn a_damaged_file_counts_as_not_accepted() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE), b"{ not json").unwrap();
        assert!(!accepted_in(dir.path(), "v1"));
    }

    #[test]
    fn bundled_terms_are_not_empty() {
        assert!(TEXT.contains("Terms of Use"));
    }
}
