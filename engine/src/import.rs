//! Bringing files into a project: video clips go on the video track,
//! sounds become audio tracks at the playhead, pictures become overlays.
//! Probing runs before the project is touched, so it can run off the UI thread.
use crate::{media, model::{AudioTrack, Clip, ImageOverlay, Project}};
use std::path::{Path, PathBuf};

pub enum Imported { Video(Clip), Audio(AudioTrack), Image(ImageOverlay) }

pub const VIDEO: &[&str] = &["mp4", "mov", "mkv", "avi", "webm"];
pub const AUDIO: &[&str] = &["mp3", "wav", "m4a", "flac", "ogg", "aac"];
pub const IMAGE: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "gif"];

/// Width and height of a PNG, JPEG, GIF, BMP or WebP picture, read from its
/// header only.
pub fn picture_size(path: &std::path::Path) -> Option<(u32, u32)> {
    use std::io::Read;
    let mut head = Vec::new();
    std::fs::File::open(path).ok()?.take(256 * 1024).read_to_end(&mut head).ok()?;
    let b = &head;
    let be16 = |i: usize| Some(u16::from_be_bytes([*b.get(i)?, *b.get(i + 1)?]) as u32);
    let le16 = |i: usize| Some(u16::from_le_bytes([*b.get(i)?, *b.get(i + 1)?]) as u32);
    let be32 = |i: usize| Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?));
    let le32 = |i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?));
    let size = if b.starts_with(b"\x89PNG") { (be32(16)?, be32(20)?) }
    else if b.starts_with(b"GIF8") { (le16(6)?, le16(8)?) }
    else if b.starts_with(b"BM") { (le32(18)?, (le32(22)? as i32).unsigned_abs()) }
    else if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
        match b.get(12..16)? {
            b"VP8 " => (le16(26)? & 0x3fff, le16(28)? & 0x3fff),
            b"VP8L" => { let v = le32(21)?; ((v & 0x3fff) + 1, ((v >> 14) & 0x3fff) + 1) }
            b"VP8X" => (1 + (le32(24)? & 0xff_ffff), 1 + (le32(27)? & 0xff_ffff)),
            _ => return None,
        }
    } else if b.starts_with(&[0xff, 0xd8]) {
        let mut i = 2;
        loop {
            while *b.get(i)? != 0xff { i += 1; }
            while *b.get(i)? == 0xff { i += 1; }
            let marker = *b.get(i)?;
            if matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
                break (be16(i + 6)?, be16(i + 4)?);
            }
            i += 1 + be16(i + 1)? as usize;
        }
    } else { return None };
    (size.0 > 0 && size.1 > 0).then_some(size)
}

fn ext(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Reads each file. Returns what could be imported and one line per failure.
pub fn prepare(paths: &[PathBuf], at: f64) -> (Vec<Imported>, Vec<String>) {
    let mut out = Vec::new();
    let mut errors = Vec::new();
    for path in paths {
        let e = ext(path);
        let result = if VIDEO.contains(&e.as_str()) {
            media::probe(path).map(Imported::Video)
        } else if AUDIO.contains(&e.as_str()) {
            media::probe_audio_duration(path).map(|length| Imported::Audio(AudioTrack {
                path: path.clone(), name: name(path), start: at, length, media_duration: Some(length), ..Default::default() }))
        } else if IMAGE.contains(&e.as_str()) {
            if path.is_file() {
                Ok(Imported::Image(ImageOverlay { path: path.clone(), name: name(path), start: at, end: at + 3.0, ..Default::default() }))
            } else {
                Err("picture file is missing or inaccessible".into())
            }
        } else {
            Err("not a video, sound or picture".into())
        };
        match result { Ok(item) => out.push(item), Err(error) => errors.push(format!("{}: {error}", name(path))) }
    }
    (out, errors)
}

/// Adds prepared items. Returns how many were added.
pub fn add(p: &mut Project, items: Vec<Imported>) -> usize {
    let count = items.len();
    for item in items {
        match item {
            Imported::Video(clip) => {
                if p.clips.is_empty() { p.fps = clip.fps.clamp(24.0, 240.0); }
                p.clips.push(clip);
            }
            Imported::Audio(track) => p.audio_tracks.push(track),
            Imported::Image(mut image) => {
                let total = p.duration();
                if total > image.start + 0.1 { image.end = image.end.min(total); }
                p.images.push(image);
            }
        }
    }
    count
}

#[cfg(test)]
mod picture_size_tests {
    #[test]
    fn missing_pictures_and_directories_are_reported_before_import() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing.png");
        let folder = dir.path().join("folder.jpg");
        std::fs::create_dir(&folder).unwrap();
        let (items, errors) = super::prepare(&[missing, folder], 0.0);
        assert!(items.is_empty());
        assert_eq!(errors.len(), 2);
        assert!(errors[0].starts_with("missing.png:"));
        assert!(errors[1].starts_with("folder.jpg:"));
    }
    #[test]
    fn reads_common_picture_headers() {
        let dir = tempfile::tempdir().unwrap();
        for ext in ["png", "jpg", "gif", "bmp", "webp"] {
            let path = dir.path().join(format!("p.{ext}"));
            let ok = crate::media::background_ffmpeg().args(["-v", "error", "-y", "-f", "lavfi", "-i", "color=c=red:s=320x180", "-frames:v", "1"])
                .arg(&path).status().is_ok_and(|s| s.success());
            if !ok { continue; }
            assert_eq!(super::picture_size(&path), Some((320, 180)), "{ext}");
        }
    }
}
