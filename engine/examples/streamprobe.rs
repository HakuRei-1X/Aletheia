//! Probe playback pieces: `streamprobe <project.json> <at>`.
use sl_envy_engine::{audio::AudioPreview, model::Project, preview};
use std::time::{Duration, Instant};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let project: Project = serde_json::from_str(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let at: f64 = a[2].parse().unwrap();
    println!("duration {}", project.duration());
    let t = Instant::now();
    match preview::Stream::start(&project, 960, 540, at, project.fps.clamp(1.0, 120.0)) {
        Ok(mut s) => { for i in 0..400 { match s.next_jpeg() { Ok(Some(j)) => if i % 50 == 0 || i < 3 { println!("frame {i} {} bytes at {:?}", j.len(), t.elapsed()) }, Ok(None) => { println!("stream ended at frame {i}"); break } Err(e) => { println!("stream error {e}"); break } } } }
        Err(e) => println!("stream start error {e}"),
    }
    let mut audio = AudioPreview::new();
    audio.refresh_with(&project, || {});
    let t = Instant::now();
    while audio.preparing() && t.elapsed() < Duration::from_secs(20) { if let Some(e) = audio.poll() { println!("audio poll error {e}"); } std::thread::sleep(Duration::from_millis(50)); }
    println!("audio preparing={} after {:?}", audio.preparing(), t.elapsed());
    println!("play {:?} has_sound {}", audio.play(at), audio.has_sound());
}
