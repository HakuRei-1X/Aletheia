//! `lyrictrack <audio> <whisper-cli> <model> <seconds>` transcribes it as a music track (with the opening retry).
use sl_envy_engine::{model::AudioTrack, transcribe::{self, AudioSource, Mode}};
use std::path::PathBuf;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let len: f64 = a[4].parse().unwrap();
    let clip = AudioTrack { path: PathBuf::from(&a[1]), length: len, media_duration: Some(len), ..AudioTrack::default() };
    let (_tx, rx) = std::sync::mpsc::channel();
    let cues = transcribe::recognize(AudioSource::Track { clip, start: 0.0, end: len }, &PathBuf::from(&a[2]), &PathBuf::from(&a[3]),
        "auto", Mode::Line, 0.08, true, &rx).unwrap();
    for c in cues { println!("{:7.3} {:7.3} c{:3} {}", c.start, c.end, c.confidence.unwrap_or(0), c.text); }
}
