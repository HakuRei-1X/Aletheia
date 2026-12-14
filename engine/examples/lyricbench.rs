//! `lyricbench <audio> <whisper-cli> <model> <seconds> <word|line> [lead] [game-audio] [game-volume]`
//! Transcribes a song the way Aletheia does for a music track (opening retry
//! included) and prints the cues as JSON. With a game-audio file, the song is
//! first mixed with it (looped) to mimic a Timeline mix with a Valorant clip.
use sl_envy_engine::{model::AudioTrack, transcribe::{self, AudioSource, Mode}};
use std::path::PathBuf;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let len: f64 = a[4].parse().unwrap();
    let mode = if a[5] == "word" { Mode::Word } else { Mode::Line };
    let lead: f64 = a.get(6).and_then(|v| v.parse().ok()).unwrap_or(0.1);
    let mut audio = PathBuf::from(&a[1]);
    let _tmp;
    if let Some(game) = a.get(7) {
        let volume = a.get(8).map(String::as_str).unwrap_or("1.0");
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("mix.wav");
        let status = sl_envy_engine::media::background_ffmpeg()
            .args(["-v", "error", "-y", "-i"]).arg(&audio)
            .args(["-stream_loop", "-1", "-i"]).arg(game)
            .args(["-filter_complex", &format!("[1:a]volume={volume}[g];[0:a][g]amix=inputs=2:duration=first:normalize=0[a]"), "-map", "[a]", "-ac", "2", "-ar", "44100"])
            .arg(&out).status().unwrap();
        assert!(status.success(), "mix failed");
        audio = out;
        _tmp = dir;
    }
    let clip = AudioTrack { path: audio, length: len, media_duration: Some(len), ..AudioTrack::default() };
    let (_tx, rx) = std::sync::mpsc::channel();
    let cues = transcribe::recognize(AudioSource::Track { clip, start: 0.0, end: len }, &PathBuf::from(&a[2]), &PathBuf::from(&a[3]),
        "auto", mode, lead, true, &rx).unwrap();
    let rows: Vec<_> = cues.iter().map(|c| serde_json::json!({ "start": c.start, "end": c.end, "text": c.text })).collect();
    println!("{}", serde_json::Value::Array(rows));
}
