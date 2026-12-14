//! `lyrictiming <audio> <whisper-cli> <model> <mode: impact|word|line> <lead> <align 0|1>` prints the cues.
use sl_envy_engine::transcribe::{self, AudioSource, Mode};
use std::path::PathBuf;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mode = match a[4].as_str() { "line" => Mode::Line, "word" => Mode::Word, _ => Mode::Impact };
    let (_tx, rx) = std::sync::mpsc::channel();
    let cues = transcribe::recognize(AudioSource::File(PathBuf::from(&a[1])), &PathBuf::from(&a[2]), &PathBuf::from(&a[3]),
        "en", mode, a[5].parse().unwrap(), a[6] == "1", &rx).unwrap();
    for c in cues { println!("{:7.3} {:7.3}  {}", c.start, c.end, c.text); }
}
