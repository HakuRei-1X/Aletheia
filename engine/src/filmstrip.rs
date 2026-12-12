//! Source-wide RGB filmstrips shared by Classic and Studio.
use crate::media;
use std::{path::Path, process::Stdio};

pub const FRAMES: usize = 12;
pub const WIDTH: usize = 128;
pub const HEIGHT: usize = 72;
const BYTES: usize = WIDTH * HEIGHT * 3;
const SIZE: &str =
    "scale=128:72:force_original_aspect_ratio=decrease,pad=128:72:(ow-iw)/2:(oh-ih)/2";

fn decode(path: &Path, seek: Option<f64>, count: usize, filters: &str) -> Option<Vec<u8>> {
    let mut cmd = media::background_ffmpeg();
    cmd.args(["-v", "error", "-nostdin", "-threads", "1"]);
    if let Some(at) = seek {
        cmd.arg("-ss").arg(format!("{at:.6}"));
    }
    let result = cmd
        .arg("-i")
        .arg(path)
        .args(["-map", "0:v:0", "-an", "-sn", "-dn", "-frames:v"])
        .arg(count.to_string())
        .args([
            "-filter_threads",
            "1",
            "-vf",
            filters,
            "-fps_mode",
            "passthrough",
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
    (result.status.success() && result.stdout.len() == BYTES * count).then_some(result.stdout)
}

fn put_frame(atlas: &mut [u8], index: usize, pixels: &[u8]) {
    for (y, row) in pixels.chunks_exact(WIDTH * 3).enumerate() {
        let offset = (y * FRAMES + index) * WIDTH * 3;
        atlas[offset..offset + row.len()].copy_from_slice(row);
    }
}

/// Returns a row-major RGB atlas and the source duration. Check for cancellation between seeks.
pub fn sample(path: &Path, current: impl Fn() -> bool) -> Option<(Vec<u8>, f64)> {
    if !current() {
        return None;
    }
    let source = media::probe(path).ok()?;
    let duration = source.source_end;
    let mut atlas = vec![0; BYTES * FRAMES];
    // Avoid twelve process launches for short clips. Pick the first frame at or
    // after each midpoint, as input seeking does. Bound decode work on large files.
    let pixels = source.width as f64 * source.height as f64 * source.fps * duration;
    if duration <= 30.0
        && pixels <= 1.5e9
        && duration * source.fps >= 2.0 * FRAMES as f64
        && current()
    {
        let step = duration / FRAMES as f64;
        let last = (duration - 0.1).max(0.0);
        let filters = format!("select='gte(t,min((selected_n+0.5)*{step:.9},{last:.9}))',{SIZE}");
        if let Some(rgb) = decode(path, None, FRAMES, &filters) {
            for (i, pixels) in rgb.chunks_exact(BYTES).enumerate() {
                put_frame(&mut atlas, i, pixels);
            }
            return Some((atlas, duration));
        }
    }
    // Long footage and sources with missing timestamps use sparse seeks.
    let mut last = None;
    for i in 0..FRAMES {
        if !current() {
            return None;
        }
        let at = (duration * (i as f64 + 0.5) / FRAMES as f64).min((duration - 0.1).max(0.0));
        if let Some(pixels) = decode(path, Some(at), 1, SIZE) {
            last = Some(pixels);
        }
        if let Some(pixels) = &last {
            put_frame(&mut atlas, i, pixels);
        }
    }
    last.map(|_| (atlas, duration))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_jobs_stop_before_probe() {
        assert!(sample(Path::new("unused"), || false).is_none());
    }

    #[test]
    fn tiles_preserve_rgb_and_row_order() {
        let mut atlas = vec![0; BYTES * FRAMES];
        for i in 0..FRAMES {
            let mut pixels = vec![i as u8; BYTES];
            pixels[WIDTH * 3] = 30 + i as u8;
            put_frame(&mut atlas, i, &pixels);
        }
        for i in 0..FRAMES {
            assert_eq!(atlas[i * WIDTH * 3], i as u8);
            assert_eq!(atlas[(FRAMES + i) * WIDTH * 3], 30 + i as u8);
            assert_eq!(atlas[(FRAMES + i) * WIDTH * 3 + 1], i as u8);
        }
    }
}
