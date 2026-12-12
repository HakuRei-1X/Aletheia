//! Source-wide RGB filmstrips shared by Classic and Studio.
use crate::media;
use std::{path::Path, process::Stdio};

pub const FRAMES: usize = 12;
pub const WIDTH: usize = 128;
pub const HEIGHT: usize = 72;

/// Returns a row-major RGB atlas and the source duration. Check for cancellation between seeks.
pub fn sample(path: &Path, current: impl Fn() -> bool) -> Option<(Vec<u8>, f64)> {
    let duration = media::probe(path).ok()?.source_end;
    let mut atlas = vec![0; WIDTH * FRAMES * HEIGHT * 3];
    let mut last = None;
    for i in 0..FRAMES {
        if !current() {
            return None;
        }
        let at = (duration * (i as f64 + 0.5) / FRAMES as f64).min((duration - 0.1).max(0.0));
        let result = media::background_ffmpeg()
            .args(["-v", "error", "-nostdin", "-threads", "1", "-ss"])
            .arg(format!("{at:.6}"))
            .arg("-i")
            .arg(path)
            .args([
                "-map",
                "0:v:0",
                "-an",
                "-sn",
                "-dn",
                "-frames:v",
                "1",
                "-filter_threads",
                "1",
                "-vf",
                "scale=128:72:force_original_aspect_ratio=decrease,pad=128:72:(ow-iw)/2:(oh-ih)/2",
                "-pix_fmt",
                "rgb24",
                "-threads",
                "1",
                "-f",
                "rawvideo",
                "-",
            ])
            .stderr(Stdio::null())
            .output()
            .ok()?;
        if result.status.success() && result.stdout.len() == WIDTH * HEIGHT * 3 {
            last = Some(result.stdout);
        }
        if let Some(pixels) = &last {
            for (y, row) in pixels.chunks_exact(WIDTH * 3).enumerate() {
                let offset = (y * FRAMES + i) * WIDTH * 3;
                atlas[offset..offset + row.len()].copy_from_slice(row);
            }
        }
    }
    last.map(|_| (atlas, duration))
}
