//! Times each video effect's filter chain at a given size, without FFmpeg's
//! launch cost: `fxcost [width height threads]`. Uses the FFmpeg the app finds.
use sl_envy_engine::effects::VideoEffects;
use std::process::Command;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (w, h): (u32, u32) = (args.get(1).and_then(|v| v.parse().ok()).unwrap_or(1920), args.get(2).and_then(|v| v.parse().ok()).unwrap_or(1080));
    let threads = args.get(3).cloned().unwrap_or_else(|| "4".into());
    let cases: &[(&str, serde_json::Value)] = &[
        ("none", serde_json::json!({})),
        ("blur", serde_json::json!({"blur": 8.0})),
        ("contrast+sat", serde_json::json!({"contrast": 120.0, "saturation": 130.0})),
        ("brightness", serde_json::json!({"brightness": 20.0})),
        ("vibrance", serde_json::json!({"vibrance": 40.0})),
        ("temperature", serde_json::json!({"temperature": 30.0})),
        ("sepia", serde_json::json!({"sepia": 60.0})),
        ("invert", serde_json::json!({"invert": 100.0})),
        ("split_tone", serde_json::json!({"split_tone": 60.0})),
        ("isolate", serde_json::json!({"isolate": true})),
        ("gamma", serde_json::json!({"gamma": 120.0})),
        ("hue", serde_json::json!({"hue": 40.0})),
        ("grayscale", serde_json::json!({"grayscale": 100.0})),
        ("auto_enhance", serde_json::json!({"auto_enhance": true})),
        ("s_curve", serde_json::json!({"s_curve": 60.0})),
        ("fade", serde_json::json!({"fade": 60.0})),
        ("rotation", serde_json::json!({"rotation": 8.0, "fill_corners": true})),
        ("zoom", serde_json::json!({"zoom": 130.0})),
        ("posterize", serde_json::json!({"posterize": 60.0})),
        ("duotone", serde_json::json!({"duotone": true})),
        ("pixelate", serde_json::json!({"pixelate": 40.0})),
        ("neon edges", serde_json::json!({"edge_outline": true})),
        ("dir_blur", serde_json::json!({"dir_blur": 30.0})),
        ("tilt_shift", serde_json::json!({"tilt_shift": 50.0})),
        ("glow", serde_json::json!({"glow": 50.0})),
        ("sketch", serde_json::json!({"sketch": 50.0})),
        ("echo", serde_json::json!({"echo": 60.0})),
        ("vhs", serde_json::json!({"vhs": 50.0})),
        ("mirror_h", serde_json::json!({"mirror_h": true})),
        ("flicker", serde_json::json!({"flicker": 50.0})),
        ("shake", serde_json::json!({"shake": 4.0})),
        ("rgb_split", serde_json::json!({"rgb_split": 50.0})),
        ("sharpen", serde_json::json!({"sharpen": 50.0})),
        ("grain", serde_json::json!({"grain": 50.0})),
        ("vignette", serde_json::json!({"vignette": 50.0})),
    ];
    let ffmpeg = sl_envy_engine::media::ffmpeg_path();
    let frames = 60;
    let base = time(&ffmpeg, w, h, &threads, frames, "null");
    println!("{:<14} {:>8}", "effect", "ms/frame");
    for (name, json) in cases {
        let fx: VideoEffects = serde_json::from_value(json.clone()).unwrap();
        let mut chain = fx.filters(w, h); sl_envy_engine::effects::merge_rgb_runs(&mut chain);
        let graph = if chain.is_empty() { "null".to_string() } else { chain.join(",") };
        let ms = time(&ffmpeg, w, h, &threads, frames, &graph);
        println!("{name:<14} {:>8.1}", (ms - base).max(0.0) / frames as f64);
    }
}

fn time(ffmpeg: &std::path::Path, w: u32, h: u32, threads: &str, frames: u32, graph: &str) -> f64 {
    let source = format!("testsrc2=s={w}x{h}:r=30,format=yuv420p,trim=end_frame={frames}[s];[s]{graph}[o]");
    let started = std::time::Instant::now();
    let status = Command::new(ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-filter_complex_threads", threads, "-filter_complex", &source, "-map", "[o]", "-f", "null", "-"])
        .status().unwrap();
    assert!(status.success(), "failed: {graph}");
    started.elapsed().as_secs_f64() * 1000.0
}
