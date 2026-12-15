//! `lyricsync <whisper-words.json> <lrclib.json> <seconds> <plain|synced>`: places the
//! published lyrics on Whisper's words (from lyricbench in word mode, lead 0) and
//! prints the line cues as JSON, plus the report on stderr.
use sl_envy_engine::{lyric_sync, model::Lyric, transcribe::Mode};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let words: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let heard: Vec<Lyric> = words.iter().map(|w| Lyric { start: w["start"].as_f64().unwrap(), end: w["end"].as_f64().unwrap(),
        text: w["text"].as_str().unwrap().into(), confidence: None, estimated: None, reviewed: false, color: None, keyframes: Vec::new(), look: None, look_overrides: Default::default(), row: None }).collect();
    let lrc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&a[2]).unwrap()).unwrap();
    let synced = lrc["syncedLyrics"].as_str();
    let plain = lrc["plainLyrics"].as_str().map(str::to_owned).or_else(|| synced.map(|s| s.lines().map(|l| l.split_once(']').map_or(l, |x| x.1).trim()).collect::<Vec<_>>().join("\n")));
    let published = lyric_sync::parse(plain.as_deref(), if a[4] == "synced" { synced } else { None });
    match lyric_sync::sync(&heard, &published, (0.0, a[3].parse().unwrap()), Mode::Line, 0.0) {
        Ok((cues, report)) => {
            eprintln!("{}", serde_json::to_string(&report).unwrap());
            let rows: Vec<_> = cues.iter().map(|c| serde_json::json!({ "start": c.start, "end": c.end, "text": c.text })).collect();
            println!("{}", serde_json::Value::Array(rows));
        }
        Err(e) => { eprintln!("{e}"); println!("[]"); }
    }
}
