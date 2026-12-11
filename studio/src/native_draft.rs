//! A reusable source decoder for short, unfinished viewer requests on Windows.
use image::{codecs::jpeg::JpegEncoder, ExtendedColorType};
use sl_envy_engine::{model::Project, preview::native_draft_source, source_preview::{MediaFoundation, SourceReader}};
use std::{path::PathBuf, time::SystemTime};

#[derive(PartialEq)]
struct Source {
    path: PathBuf,
    size: [usize; 2],
    modified: SystemTime,
    bytes: u64,
}

#[derive(Default)]
pub struct NativeDraft {
    // Drop samples before shutting down Media Foundation on this worker.
    reader: Option<(Source, Option<SourceReader>)>,
    platform: Option<Option<MediaFoundation>>,
}

fn fit([width, height]: [usize; 2], [out_w, out_h]: [usize; 2]) -> [usize; 2] {
    if width * out_h >= height * out_w {
        [out_w, ((height * out_w + width / 2) / width).max(1)]
    } else {
        [((width * out_h + height / 2) / height).max(1), out_h]
    }
}

fn letterbox(pixels: Vec<[u8; 3]>, content: [usize; 2], output: [usize; 2]) -> Vec<[u8; 3]> {
    if content == output { return pixels; }
    let [width, height] = content;
    let [out_w, out_h] = output;
    let (left, top) = ((out_w - width) / 2, (out_h - height) / 2);
    let mut framed = vec![[0; 3]; out_w * out_h];
    for (y, row) in pixels.chunks_exact(width).enumerate() {
        let start = (top + y) * out_w + left;
        framed[start..start + width].copy_from_slice(row);
    }
    framed
}

impl NativeDraft {
    pub fn jpeg(&mut self, project: &Project, at: f64, width: u32, height: u32,
                cancelled: impl Fn() -> bool) -> Option<Vec<u8>> {
        let (clip, source_time) = native_draft_source(project, at)?;
        if cancelled() || width > 1920 || height > 1080 || clip.width > 16384 || clip.height > 16384 { return None; }
        let metadata = std::fs::metadata(&clip.path).ok()?;
        let size = [clip.width as usize, clip.height as usize];
        let output = [width as usize, height as usize];
        let content = fit(size, output);
        let platform = self.platform.get_or_insert_with(MediaFoundation::init).as_ref()?;
        let source = Source { path: clip.path.clone(), size, modified: metadata.modified().ok()?, bytes: metadata.len() };
        if self.reader.as_ref().is_none_or(|(key, _)| *key != source) {
            let reader = SourceReader::open_draft(platform, &source.path, size, content).ok();
            self.reader = Some((source, reader));
        }
        let (_, reader) = self.reader.as_mut()?;
        let rgb = |r, g, b| [r, g, b];
        let draft = reader.as_mut()?;
        let mut frame = draft.supports_size(content).then(|| draft.timed_frame(source_time, content, &cancelled, rgb)).flatten();
        if frame.is_none() && draft.uses_nv12() && !cancelled() {
            *reader = SourceReader::open(platform, &clip.path, size).ok();
            frame = reader.as_mut()?.timed_frame(source_time, content, &cancelled, rgb);
        }
        let (stamp, pixels) = frame?;
        if cancelled() || stamp + 0.000_001 < clip.source_start || stamp >= clip.source_end { return None; }
        let pixels = letterbox(pixels, content, output);
        let mut jpeg = Vec::new();
        JpegEncoder::new_with_quality(&mut jpeg, 92)
            .encode(pixels.as_flattened(), width, height, ExtendedColorType::Rgb8).ok()?;
        Some(jpeg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draft_letterbox_centers_portrait_and_landscape_sources() {
        assert_eq!(fit([1080, 1920], [640, 360]), [203, 360]);
        assert_eq!(fit([1920, 1080], [360, 640]), [360, 203]);
        let marker = [20, 40, 80];
        let framed = letterbox(vec![marker; 4], [2, 2], [4, 2]);
        assert_eq!(framed, [[0; 3], marker, marker, [0; 3], [0; 3], marker, marker, [0; 3]]);
    }
}
