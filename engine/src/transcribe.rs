//! Whisper captions: decode the audio, run whisper-cli, turn its words into
//! caption lines. Shared by Classic and Studio.
use crate::{media, model::{AudioTrack, Lyric, Project}, render};
use crate::speech::WHISPER_MODELS;
use serde::Deserialize;
use std::{
    io::{Read, Seek, SeekFrom}, path::{Path, PathBuf}, process::Command,
    sync::mpsc::Receiver,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode { Impact, Word, Line }

#[derive(Deserialize)]
struct Offsets { from: u64, to: u64 }

#[derive(Deserialize)]
struct Segment { offsets: Offsets, text: String, tokens: Vec<Token> }

#[derive(Deserialize)]
struct Token { text: String, p: f64, #[serde(default)] t_dtw: Option<f64> }

#[derive(Deserialize)]
pub struct Transcript { transcription: Vec<Segment> }

struct Chunk {
    start: f64, end: f64, text: String, probabilities: Vec<f64>, held: bool,
}

impl Chunk {
    fn punctuated(&self) -> bool { self.text.ends_with([',', '.', '?', '!', ';', ':']) }
    fn merge(&mut self, mut next: Self) {
        self.end = self.end.max(next.end);
        self.text.push(' ');
        self.text.push_str(&next.text);
        self.probabilities.append(&mut next.probabilities);
        self.held |= next.held;
    }
    fn cue(&self, start: f64, end: f64) -> Lyric {
        let mean = self.probabilities.iter().sum::<f64>() / self.probabilities.len() as f64;
        let weakest = self.probabilities.iter().copied().fold(1.0, f64::min);
        Lyric {
            start: (start*1000.0).round()/1000.0, end: (end*1000.0).round()/1000.0,
            text: self.text.clone(), confidence: Some(((0.6*mean + 0.4*weakest)*100.0).round_ties_even() as u8),
            estimated: None,
            reviewed: false, color: None, look: None, look_overrides: Default::default(), keyframes: Vec::new(), row: None,
        }
    }
}

/// whisper.cpp's DTW places a word about 0.12-0.19 s after its onset (measured
/// against synthetic speech with known onsets); sung words drift later still.
const DTW_LAG: f64 = 0.12;

pub fn build_cues(transcript: Transcript, mode: Mode, lead: f64) -> Vec<Lyric> {
    let (limit, chars) = if mode == Mode::Word { (1, 40) } else { (3, 22) };
    let mut chunks: Vec<Chunk> = Vec::new();
    for segment in transcript.transcription {
        let text = segment.text.trim();
        if text.is_empty() { continue; }
        let tokens: Vec<_> = segment.tokens.iter().filter(|t| !t.text.starts_with("[_")).collect();
        // DTW positions use 10 ms units; segment boundaries can precede the spoken word by seconds.
        let aligned = tokens.iter().filter(|token| token.text.chars().any(char::is_alphanumeric))
            .filter_map(|token| token.t_dtw).find(|time| time.is_finite() && *time >= 0.0);
        let start = aligned.map_or(segment.offsets.from as f64/1000.0,|time| (time/100.0-DTW_LAG).max(0.0));
        let (from, to) = (segment.offsets.from as f64/1000.0, segment.offsets.to as f64/1000.0);
        // A first word's segment often begins at 0 s and spans the whole intro;
        // measured from there it would look held for seconds and never join.
        let from = match aligned { Some(time) if time/100.0 - from > 1.0 => (time/100.0).min(to), _ => from };
        let end = start+(to-from).max(0.04);
        let p = if tokens.is_empty() { 0.5 } else {
            tokens.iter().map(|t| t.p.clamp(0.0,1.0)).sum::<f64>()/tokens.len() as f64
        };
        let next = Chunk { start, end, text: text.to_owned(), probabilities: vec![p], held: end - start > 0.7 };
        if let Some(prev) = chunks.last_mut() {
            let length = prev.text.chars().count() + 1 + text.chars().count();
            let join = match mode {
                Mode::Line => start-prev.end <= 0.8 && end.max(prev.end)-prev.start <= 6.0 && length <= 84
                    && !(prev.text.ends_with([',','.','?','!',';']) && prev.text.chars().count()>28),
                _ => prev.probabilities.len() < limit && start-prev.end <= 0.4 && length <= chars
                    && !prev.held && !prev.punctuated() && !next.held,
            };
            if join { prev.merge(next); continue; }
        }
        chunks.push(next);
    }
    if mode == Mode::Line {
        // Apply the same lead as word and impact captions. Long quiet gaps
        // sometimes get assigned to the last word by Whisper.
        let mut lines: Vec<Lyric> = Vec::new();
        for chunk in chunks {
            let start = (chunk.start - lead).max(0.0);
            let end = chunk.end.min(chunk.start + 6.0);
            let line = chunk.cue(start, end);
            if let Some(prev) = lines.last_mut() {
                if line.start <= prev.start {
                    prev.text.push(' ');
                    prev.text.push_str(&line.text);
                    prev.end = prev.end.max(line.end);
                    continue;
                }
                prev.end = prev.end.min(line.start);
            }
            if line.end > line.start { lines.push(line); }
        }
        return lines;
    }
    let mut merged: Vec<Chunk> = Vec::new();
    for chunk in chunks {
        if let Some(prev) = merged.last_mut().filter(|_| mode != Mode::Word) {
            let need = (prev.text.chars().count() as f64/18.0).max(0.30);
            if !prev.held && !prev.punctuated() && chunk.start-prev.start < need
                && prev.probabilities.len()+chunk.probabilities.len() <= 2*limit
                && prev.text.chars().count()+1+chunk.text.chars().count() <= 2*chars {
                prev.merge(chunk);
                continue;
            }
        }
        merged.push(chunk);
    }
    let mut starts: Vec<f64> = Vec::new();
    for chunk in &merged {
        let mut start = (chunk.start-lead).max(0.0);
        if let Some(&last) = starts.last() { start = start.max(chunk.start.min(last+0.12)); }
        starts.push(start);
    }
    let mut cues = Vec::new();
    for (i, chunk) in merged.iter().enumerate() {
        let start = starts[i];
        let mut end = chunk.end.max(start+(chunk.text.chars().count() as f64/18.0).max(0.30))+0.2;
        if let Some(next) = merged.get(i+1) {
            end = if next.start-chunk.end < 0.4 { starts[i+1] } else { end.min(starts[i+1]) };
        }
        if end > start+0.02 { cues.push(chunk.cue(start,end)); }
    }
    cues
}

#[derive(Clone)]
pub enum AudioSource {
    File(PathBuf),
    Timeline(Project),
    Track { clip: AudioTrack, start: f64, end: f64 },
}

/// One audible source on a timeline, paired with its user-facing label.
#[derive(Clone)]
pub struct TimelineSource {
    pub label: String,
    pub source: AudioSource,
}

/// Break a timeline into its individual audible sources: the video's own sound
/// (when enabled, unmuted, and present), the unmuted main song (if any), and
/// every unmuted audio clip with a playable range.
pub fn timeline_sources(project: &Project) -> Vec<TimelineSource> {
    let mut sources = Vec::new();
    let duration = project.duration();

    if project.source_audio_enabled()
        && project
            .clips
            .iter()
            .any(|c| c.has_audio && !c.muted && c.duration() >= 0.01)
    {
        let mut video = project.clone();
        video.song = None;
        video.song_duration = None;
        video.audio_tracks.clear();
        video.mix_game_audio = true;
        video.lyrics.clear();
        video.end_at_audio = false;
        video.ducking.enabled = false;
        sources.push(TimelineSource {
            label: "video audio".into(),
            source: AudioSource::Timeline(video),
        });
    }

    if project.music_enabled() {
        if let Some(path) = &project.song {
            let end = project.song_duration.unwrap_or(duration).min(duration);
            if end >= 0.01 {
                let label = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "main song".into());
                sources.push(TimelineSource {
                    label,
                    source: AudioSource::Track {
                        clip: AudioTrack {
                            path: path.clone(),
                            ..AudioTrack::default()
                        },
                        start: 0.0,
                        end,
                    },
                });
            }
        }

        for (i, track) in project.audio_tracks.iter().enumerate() {
            if track.muted {
                continue;
            }
            let Some((start, end)) = track.range(duration) else {
                continue;
            };
            let trimmed = track.name.trim();
            let label = if !trimmed.is_empty() {
                trimmed.to_owned()
            } else {
                track
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| format!("Audio {}", i + 1))
            };
            sources.push(TimelineSource {
                label,
                source: AudioSource::Track {
                    clip: track.clone(),
                    start,
                    end,
                },
            });
        }
    }

    sources
}

/// Merge cues from multiple timeline sources in time order, removing
/// overlapping duplicate lines (same normalized text overlapping in time).
pub fn merge_cues(mut cues: Vec<Lyric>) -> Vec<Lyric> {
    cues.retain(|c| {
        c.start.is_finite()
            && c.end.is_finite()
            && c.end > c.start
            && !c.text.trim().is_empty()
    });
    cues.sort_by(|a, b| {
        a.start
            .total_cmp(&b.start)
            .then_with(|| a.end.total_cmp(&b.end))
            .then_with(|| b.confidence.cmp(&a.confidence))
            .then_with(|| a.text.cmp(&b.text))
    });
    let mut out: Vec<Lyric> = Vec::with_capacity(cues.len());
    let mut norms: Vec<String> = Vec::with_capacity(cues.len());
    for cue in cues {
        let norm = {
            let n = normalize_name(&cue.text);
            if n.is_empty() {
                cue.text.trim().to_lowercase()
            } else {
                n
            }
        };
        let duplicate = out
            .iter()
            .zip(&norms)
            .rev()
            .any(|(prev, prev_norm)| prev.end > cue.start + 1e-6 && *prev_norm == norm);
        if !duplicate {
            norms.push(norm);
            out.push(cue);
        }
    }
    out
}

fn is_cancelled(cancel: &Receiver<()>) -> bool {
    !matches!(cancel.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty))
}

/// Transcribe every audible timeline source in turn, checking cancellation
/// across all sources and merging the resulting cues in time order.
pub fn recognize_timeline_with<F>(
    project: &Project,
    cancel: &Receiver<()>,
    mut transcribe_one: F,
) -> Result<Vec<Lyric>, String>
where
    F: FnMut(AudioSource, &Receiver<()>) -> Result<Vec<Lyric>, String>,
{
    let sources = timeline_sources(project);
    let mut all = Vec::new();
    for item in sources {
        if is_cancelled(cancel) {
            return Err("Transcription cancelled.".into());
        }
        crate::assistant::check_turn()?;
        let cues = transcribe_one(item.source, cancel)?;
        all.extend(cues);
    }
    if is_cancelled(cancel) {
        return Err("Transcription cancelled.".into());
    }
    crate::assistant::check_turn()?;
    Ok(merge_cues(all))
}

/// Which timeline audio item a request resolves to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioTarget {
    MainSong,
    Track(usize),
}

#[derive(Clone, Debug)]
struct AudioCandidate {
    target: AudioTarget,
    row: u32,
    start: f64,
    length: f64,
    muted: bool,
    display_name: String,
    search_names: Vec<String>,
    stems: Vec<String>,
    order_key: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AudioOrdinal {
    Index(usize),
    Zero,
    Last,
}

fn normalize_name(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = true;
    for ch in s.to_lowercase().chars() {
        if ch.is_alphanumeric() {
            out.push(ch);
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

fn contains_whole_phrase(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let mut from = 0;
    while let Some(pos) = haystack[from..].find(needle) {
        let start = from + pos;
        let end = start + needle.len();
        let before_ok = start == 0 || haystack.as_bytes()[start - 1] == b' ';
        let after_ok = end == haystack.len() || haystack.as_bytes()[end] == b' ';
        if before_ok && after_ok {
            return true;
        }
        let step = haystack[start..].chars().next().map_or(1, char::len_utf8);
        from = start + step;
    }
    false
}

fn extract_quoted(request: &str) -> Option<&str> {
    for (open, close) in [('"', '"'), ('\u{201C}', '\u{201D}')] {
        if let Some(start) = request.find(open) {
            let rest = &request[start + open.len_utf8()..];
            if let Some(end) = rest.find(close) {
                let inner = rest[..end].trim();
                if !inner.is_empty() {
                    return Some(inner);
                }
            }
        }
    }
    None
}

fn push_unique(list: &mut Vec<String>, raw: &str) {
    let norm = normalize_name(raw);
    if !norm.is_empty() && !list.contains(&norm) {
        list.push(norm);
    }
}

fn timeline_audio_candidates(project: &Project) -> Vec<AudioCandidate> {
    let full = project.full_duration();
    let rows = crate::session::audio_rows(project);
    let off = u32::from(project.song.is_some());
    let mut candidates = Vec::new();

    if let Some(path) = &project.song {
        let end = project.song_duration.unwrap_or(full).min(full);
        if end >= 0.01 {
            let file_name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Main song".into());
            let stem = path
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let mut search_names = Vec::new();
            let mut stems = Vec::new();
            push_unique(&mut search_names, &file_name);
            push_unique(&mut search_names, &stem);
            push_unique(&mut stems, &stem);
            candidates.push(AudioCandidate {
                target: AudioTarget::MainSong,
                row: 0,
                start: 0.0,
                length: end,
                muted: project.mute_audio,
                display_name: file_name,
                search_names,
                stems,
                order_key: 0,
            });
        }
    }

    for (i, track) in project.audio_tracks.iter().enumerate() {
        let Some((start, end)) = track.range(full) else {
            continue;
        };
        let file_name = track
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let file_stem = track
            .path
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let trimmed = track.name.trim();
        let display_name = if !trimmed.is_empty() {
            trimmed.to_owned()
        } else if !file_name.is_empty() {
            file_name.clone()
        } else {
            format!("Audio {}", i + 1)
        };
        let name_stem = Path::new(trimmed)
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut search_names = Vec::new();
        let mut stems = Vec::new();
        push_unique(&mut search_names, trimmed);
        push_unique(&mut search_names, &name_stem);
        push_unique(&mut search_names, &file_name);
        push_unique(&mut search_names, &file_stem);
        push_unique(&mut stems, &name_stem);
        push_unique(&mut stems, &file_stem);
        candidates.push(AudioCandidate {
            target: AudioTarget::Track(i),
            row: rows[i] + off,
            start,
            length: end - start,
            muted: track.muted,
            display_name,
            search_names,
            stems,
            order_key: i + 1,
        });
    }

    candidates.sort_by(|a, b| {
        a.row
            .cmp(&b.row)
            .then_with(|| a.start.total_cmp(&b.start))
            .then_with(|| a.order_key.cmp(&b.order_key))
    });
    candidates
}

fn parse_ordinal_word(word: &str) -> Option<usize> {
    match word {
        "first" => return Some(0),
        "second" => return Some(1),
        "third" => return Some(2),
        "fourth" => return Some(3),
        "fifth" => return Some(4),
        "sixth" => return Some(5),
        "seventh" => return Some(6),
        "eighth" => return Some(7),
        "ninth" => return Some(8),
        "tenth" => return Some(9),
        _ => {}
    }
    for suffix in ["st", "nd", "rd", "th"] {
        if let Some(digits) = word.strip_suffix(suffix) {
            if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
                return digits.parse::<usize>().ok().and_then(|n| n.checked_sub(1));
            }
        }
    }
    None
}

fn parse_audio_ordinal(request: &str) -> Option<AudioOrdinal> {
    let norm = normalize_name(request);
    let tokens: Vec<&str> = norm.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }
    let video_action = tokens.iter().any(|&w| {
        matches!(
            w,
            "mute"
                | "unmute"
                | "speed"
                | "slower"
                | "faster"
                | "fade"
                | "fades"
                | "delete"
                | "remove"
                | "split"
                | "trim"
                | "cut"
        )
    });
    let audio_context = !video_action
        && tokens.iter().any(|&w| {
            matches!(
                w,
                "transcribe"
                    | "transcript"
                    | "lyrics"
                    | "lyric"
                    | "whisper"
                    | "audio"
                    | "track"
                    | "song"
                    | "music"
                    | "sound"
                    | "voice"
                    | "use"
                    | "pick"
                    | "choose"
            )
        });
    let is_audio_noun = |w: &str| {
        matches!(
            w,
            "audio" | "track" | "song" | "music" | "sound" | "voice" | "row" | "lane" | "file"
        ) || (audio_context && matches!(w, "clip" | "one"))
    };
    let is_numbered_noun = |w: &str| {
        matches!(w, "audio" | "track" | "song" | "row" | "lane")
            || (audio_context && w == "clip")
    };

    for i in 0..tokens.len() {
        let word = tokens[i];
        // Ignore durations like "30 second" / "1 second".
        if word == "second" && i > 0 && tokens[i - 1].bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let ord = if word == "last" {
            Some(AudioOrdinal::Last)
        } else {
            parse_ordinal_word(word).map(AudioOrdinal::Index)
        };
        let Some(ord) = ord else { continue };
        let next = tokens.get(i + 1).copied();
        let next2 = tokens.get(i + 2).copied();
        let followed_by_noun = next.is_some_and(is_audio_noun)
            || (next.is_some_and(|w| {
                matches!(w, "background" | "muted" | "unmuted" | "main" | "audio")
            }) && next2.is_some_and(is_audio_noun));
        let trailing_the_ordinal =
            audio_context && i > 0 && tokens[i - 1] == "the" && next.is_none();
        if followed_by_noun || trailing_the_ordinal {
            return Some(ord);
        }
    }

    for i in 0..tokens.len() {
        if !is_numbered_noun(tokens[i]) {
            continue;
        }
        let mut j = i + 1;
        if tokens
            .get(j)
            .copied()
            .is_some_and(|w| matches!(w, "clip" | "track" | "number" | "no" | "num"))
        {
            j += 1;
        }
        if tokens
            .get(j)
            .copied()
            .is_some_and(|w| matches!(w, "number" | "no" | "num"))
        {
            j += 1;
        }
        if let Some(num_tok) = tokens.get(j).copied() {
            if num_tok.bytes().all(|b| b.is_ascii_digit()) {
                if let Ok(n) = num_tok.parse::<usize>() {
                    return Some(if n == 0 {
                        AudioOrdinal::Zero
                    } else {
                        AudioOrdinal::Index(n - 1)
                    });
                }
            }
        }
    }

    None
}

fn ambiguous_audio_message(matches: &[&AudioCandidate]) -> String {
    let list = matches
        .iter()
        .map(|c| format!("\u{201C}{}\u{201D}", c.display_name))
        .collect::<Vec<_>>()
        .join(", ");
    format!("More than one audio clip matches ({list}). Which one should I use?")
}

const AUDIO_STOP_WORDS: &[&str] = &[
    "a", "an", "the", "my", "this", "that", "these", "those",
    "please", "can", "could", "would", "will", "you", "u", "me", "i",
    "for", "from", "of", "in", "on", "to", "with", "at", "by", "into",
    "using", "use", "pick", "choose", "select", "just", "only", "instead",
    "transcribe", "transcript", "transcription", "whisper", "engine",
    "lyrics", "lyric", "captions", "caption", "subtitles", "subtitle", "words",
    "write", "down", "out", "get", "generate", "extract", "pull", "grab",
    "create", "make", "add", "run", "try", "do", "give", "copy", "find",
    "audio", "clip", "clips", "track", "tracks", "file", "files",
    "sound", "recording", "timeline", "it", "one", "celine", "céline",
];

const AUDIO_ROLE_WORDS: &[&str] = &[
    "music", "song", "soundtrack", "voice", "vocals", "vocal",
    "speech", "dialogue", "dialog", "voiceover", "narration", "singing",
];

const VOICE_NAME_HINTS: &[&str] = &[
    "voice", "vocal", "speech", "dialog", "dialogue", "narration",
    "narrator", "voiceover", "mic", "talk", "interview", "commentary",
];

const MUSIC_NAME_HINTS: &[&str] = &["music", "song", "bgm", "soundtrack", "instrumental"];

fn has_name_hint(candidate: &AudioCandidate, hints: &[&str], word_hints: &[&str]) -> bool {
    candidate.search_names.iter().any(|name| {
        hints.iter().any(|h| name.contains(h))
            || word_hints.iter().any(|w| contains_whole_phrase(name, w))
    })
}

/// Pick an audio clip from a natural-language request (ordinal, partial name,
/// or role such as "the music" / "the song" / "the voice") in timeline visual
/// order (top row first, then by start time).
///
/// - When `selected` is `Some(_)`, keeps that exact selection unchanged.
/// - Skips muted clips unless explicitly named.
/// - Returns `Err(...)` asking which one when more than one clip matches.
/// - Returns `Ok(None)` when the request does not single out a specific clip.
pub fn pick_audio_target(
    project: &Project,
    request: &str,
    selected: Option<usize>,
) -> Result<Option<AudioTarget>, String> {
    if let Some(index) = selected {
        return Ok(Some(AudioTarget::Track(index)));
    }
    let candidates = timeline_audio_candidates(project);
    if candidates.is_empty() {
        return Ok(None);
    }
    let active: Vec<&AudioCandidate> = candidates.iter().filter(|c| !c.muted).collect();
    let norm = normalize_name(request);
    let tokens: Vec<&str> = norm.split_whitespace().collect();

    // 1. Ordinals and numbered audio references (skip muted clips).
    if let Some(ord) = parse_audio_ordinal(request) {
        if active.is_empty() {
            return Err("Every audio track is muted or has no playable range.".into());
        }
        return match ord {
            AudioOrdinal::Zero => Err("Audio clip numbers start at 1.".into()),
            AudioOrdinal::Last => Ok(Some(active.last().unwrap().target)),
            AudioOrdinal::Index(idx) => match active.get(idx) {
                Some(entry) => Ok(Some(entry.target)),
                None => Err(format!(
                    "Audio {} is out of range (there {} {} unmuted audio {}).",
                    idx + 1,
                    if active.len() == 1 { "is" } else { "are" },
                    active.len(),
                    if active.len() == 1 { "clip" } else { "clips" }
                )),
            },
        };
    }

    // 2. Explicit "main song".
    if contains_whole_phrase(&norm, "main song") {
        if project.song.is_none() {
            return Err("There is no main song.".into());
        }
        return candidates
            .iter()
            .find(|c| c.target == AudioTarget::MainSong)
            .map(|c| Some(c.target))
            .ok_or_else(|| "The main song has no playable duration.".into());
    }

    // 3. Explicit quoted clip name (includes muted clips).
    if let Some(raw_quote) = extract_quoted(request) {
        let q = normalize_name(raw_quote);
        if !q.is_empty() {
            let matches: Vec<&AudioCandidate> = candidates
                .iter()
                .filter(|c| c.search_names.iter().any(|n| n.contains(&q)))
                .collect();
            return match matches.as_slice() {
                [only] => Ok(Some(only.target)),
                [] => Err(format!("I couldn't find an audio clip matching \u{201C}{raw_quote}\u{201D}.")),
                many => Err(ambiguous_audio_message(many)),
            };
        }
    }

    // 4. Unquoted partial/full clip name (case-insensitive, includes muted clips).
    let query_tokens: Vec<&str> = tokens
        .iter()
        .copied()
        .filter(|w| !AUDIO_STOP_WORDS.contains(w))
        .collect();
    let only_role_words = !query_tokens.is_empty()
        && query_tokens.iter().all(|w| AUDIO_ROLE_WORDS.contains(w));

    if !query_tokens.is_empty() && !only_role_words {
        let query_phrase = query_tokens.join(" ");
        let mut name_matches: Vec<&AudioCandidate> = candidates
            .iter()
            .filter(|c| {
                c.search_names.iter().any(|n| {
                    (query_phrase.len() >= 2 && n.contains(&query_phrase))
                        || query_tokens
                            .iter()
                            .all(|tok| tok.len() >= 2 && n.contains(tok))
                })
            })
            .collect();
        if name_matches.is_empty() {
            name_matches = candidates
                .iter()
                .filter(|c| {
                    c.stems.iter().any(|stem| {
                        stem.len() >= 3
                            && !AUDIO_STOP_WORDS.contains(&stem.as_str())
                            && !AUDIO_ROLE_WORDS.contains(&stem.as_str())
                            && contains_whole_phrase(&norm, stem)
                    })
                })
                .collect();
        }
        match name_matches.as_slice() {
            [only] => return Ok(Some(only.target)),
            [] => {}
            many => return Err(ambiguous_audio_message(many)),
        }
    }

    // 5. Role phrases: "the music" / "the song" / "the voice" (skip muted clips).
    let under_voice = contains_whole_phrase(&norm, "under dialogue")
        || contains_whole_phrase(&norm, "under the dialogue")
        || contains_whole_phrase(&norm, "under voice")
        || contains_whole_phrase(&norm, "under the voice")
        || contains_whole_phrase(&norm, "under speech")
        || contains_whole_phrase(&norm, "under the speech");
    let wants_voice = !under_voice
        && tokens.iter().any(|&w| {
            matches!(
                w,
                "voice" | "vocals" | "vocal" | "speech" | "dialogue" | "dialog" | "voiceover" | "narration"
            )
        });
    let wants_music = tokens
        .iter()
        .any(|&w| matches!(w, "music" | "song" | "soundtrack"));

    if wants_voice && !wants_music {
        if active.is_empty() {
            return Err("Every audio track is muted or has no playable range.".into());
        }
        let voice_named: Vec<&AudioCandidate> = active
            .iter()
            .copied()
            .filter(|c| has_name_hint(c, VOICE_NAME_HINTS, &["vo"]))
            .collect();
        match voice_named.as_slice() {
            [only] => return Ok(Some(only.target)),
            [] => {}
            many => return Err(ambiguous_audio_message(many)),
        }
        if active.len() == 1 {
            return Ok(Some(active[0].target));
        }
        let non_song: Vec<&AudioCandidate> = active
            .iter()
            .copied()
            .filter(|c| c.target != AudioTarget::MainSong)
            .collect();
        let mut pool = if non_song.is_empty() { active } else { non_song };
        if pool.len() == 1 {
            return Ok(Some(pool[0].target));
        }
        pool.sort_by(|a, b| a.length.total_cmp(&b.length));
        if pool[0].length + 0.5 < pool[1].length {
            return Ok(Some(pool[0].target));
        }
        return Err(ambiguous_audio_message(&pool));
    }

    if wants_music {
        if active.is_empty() {
            return Err("Every audio track is muted or has no playable range.".into());
        }
        if let Some(main) = active.iter().find(|c| c.target == AudioTarget::MainSong) {
            return Ok(Some(main.target));
        }
        let music_named: Vec<&AudioCandidate> = active
            .iter()
            .copied()
            .filter(|c| has_name_hint(c, MUSIC_NAME_HINTS, &[]))
            .collect();
        match music_named.as_slice() {
            [only] => return Ok(Some(only.target)),
            [] => {}
            many => return Err(ambiguous_audio_message(many)),
        }
        if active.len() == 1 {
            return Ok(Some(active[0].target));
        }
        let mut by_len = active;
        by_len.sort_by(|a, b| b.length.total_cmp(&a.length));
        if by_len[0].length > by_len[1].length + 0.5 {
            return Ok(Some(by_len[0].target));
        }
        return Err(ambiguous_audio_message(&by_len));
    }

    Ok(None)
}

/// True when the request names, numbers, or specifies an audio clip on the project.
pub fn mentions_audio_clip(project: &Project, request: &str) -> bool {
    !matches!(pick_audio_target(project, request, None), Ok(None))
}

/// Build an `AudioSource` for a resolved `AudioTarget`.
pub fn music_input_for_target(project: &Project, target: AudioTarget) -> Result<AudioSource, String> {
    let duration = project.full_duration();
    match target {
        AudioTarget::MainSong => {
            let path = project.song.clone().ok_or("There is no main song.")?;
            let end = project.song_duration.unwrap_or(duration).min(duration);
            if end < 0.01 {
                return Err("The main song has no playable duration.".into());
            }
            Ok(AudioSource::Track {
                clip: AudioTrack { path, ..AudioTrack::default() },
                start: 0.0,
                end,
            })
        }
        AudioTarget::Track(index) => {
            let clip = project.audio_tracks.get(index).ok_or("That audio track is gone.")?;
            let (start, end) = clip.range(duration).ok_or("That track has no playable range.")?;
            Ok(AudioSource::Track { clip: clip.clone(), start, end })
        }
    }
}

/// Clone `project` so `music_input(&source, None)` (and `Some(index)` for Track)
/// resolves strictly to `target` with its original timeline span preserved.
pub fn isolated_audio_project(project: &Project, target: AudioTarget) -> Result<Project, String> {
    let duration = project.full_duration();
    let mut source = project.clone();
    match target {
        AudioTarget::MainSong => {
            let path = project.song.clone().ok_or("There is no main song.")?;
            let end = project.song_duration.unwrap_or(duration).min(duration);
            if end < 0.01 {
                return Err("The main song has no playable duration.".into());
            }
            source.song = Some(path);
            source.song_duration = Some(end);
            source.mute_audio = false;
            source.audio_tracks.clear();
        }
        AudioTarget::Track(index) => {
            let (start, end) = project
                .audio_tracks
                .get(index)
                .ok_or("That audio track is gone.")?
                .range(duration)
                .ok_or("That track has no playable range.")?;
            source.song = None;
            source.song_duration = None;
            for (i, track) in source.audio_tracks.iter_mut().enumerate() {
                if i == index {
                    track.muted = false;
                    track.start = start;
                    track.length = end - start;
                } else {
                    track.muted = true;
                }
            }
        }
    }
    Ok(source)
}

/// The question to ask when "the lyrics" could come from several recordings and
/// nothing says which. Whisper cannot hear sung words through gameplay sound, so
/// the mix is never picked silently. `include_video` also counts the clips' own
/// sound (the route that would otherwise listen to the whole timeline mix).
/// None when only one recording is possible.
pub fn lyrics_source_question(project: &Project, include_video: bool) -> Option<String> {
    let music: Vec<AudioCandidate> = timeline_audio_candidates(project).into_iter().filter(|c| !c.muted).collect();
    let video = include_video && project.source_audio_enabled() && project.clips.iter().any(|c| c.has_audio && !c.muted);
    if music.len() + usize::from(video) < 2 { return None; }
    // "audio N" counts the unmuted clips in order, the same way pick_audio_target reads it.
    let mut options: Vec<String> = music.iter().enumerate().map(|(i, c)| match c.target {
        AudioTarget::MainSong => format!("“use the main song” ({})", c.display_name),
        AudioTarget::Track(_) => format!("“use audio {}” ({})", i + 1, c.display_name),
    }).collect();
    if video { options.push("“transcribe the video audio” (voices in the clips)".into()); }
    Some(format!(
        "Which audio should I write the lyrics from? Whisper can’t hear sung words through gameplay sound, so I won’t mix them without asking. Reply with one: {}.",
        options.join(", ")
    ))
}

/// Resolve recorded music for a natural-language request. Keeps existing
/// behaviour unchanged when an audio clip is already selected.
pub fn music_input_for_request(
    project: &Project,
    request: &str,
    selected: Option<usize>,
) -> Result<AudioSource, String> {
    if selected.is_some() {
        return music_input(project, selected);
    }
    match pick_audio_target(project, request, None)? {
        Some(target) => music_input_for_target(project, target),
        None => music_input(project, None),
    }
}

/// Resolve recorded music consistently for both editors. A selected track
/// keeps its timeline offset and source trim, even if it shares the song file.
pub fn music_input(project: &Project, selected: Option<usize>) -> Result<AudioSource, String> {
    let duration = project.full_duration();
    let index = match selected {
        Some(index) => index,
        None if project.song.is_some() => {
            let path = project.song.clone().unwrap();
            let end = project.song_duration.unwrap_or(duration).min(duration);
            if end < 0.01 { return Err("The main song has no playable duration.".into()); }
            return Ok(AudioSource::Track { clip: AudioTrack { path, ..AudioTrack::default() }, start: 0.0, end });
        }
        None if project.audio_tracks.len() == 1 => 0,
        None if project.audio_tracks.is_empty() => return Err("Add a main song or audio track first.".into()),
        // Several clips and none selected: use the longest one (the song, not a short effect or voice clip).
        None => project.audio_tracks.iter().enumerate()
            .filter(|(_, clip)| !clip.muted)
            .filter_map(|(i, clip)| clip.range(duration).map(|(s, e)| (i, e - s)))
            .max_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
            .ok_or("Every audio track is muted or has no playable range.")?,
    };
    let clip = project.audio_tracks.get(index).ok_or("That audio track is gone.")?;
    let (start, end) = clip.range(duration).ok_or("That track has no playable range.")?;
    Ok(AudioSource::Track { clip: clip.clone(), start, end })
}

pub fn external_source(path: PathBuf, project: &Project, selected: Option<usize>) -> Result<AudioSource, String> {
    let canonical = path.canonicalize().ok();
    let matches_file = |source: &Path| {
        source == path || canonical.as_ref().is_some_and(|target| source.canonicalize().as_ref().is_ok_and(|source| source == target))
    };
    let duration = project.full_duration();
    let mut matches = project.audio_tracks.iter().enumerate().filter_map(|(index, clip)| {
        if !matches_file(&clip.path) { return None; }
        let (start, end) = clip.range(duration)?;
        Some((index, clip, start, end))
    });
    let track_source = |(_, clip, start, end): (usize, &AudioTrack, f64, f64)| {
        AudioSource::Track { clip: clip.clone(), start, end }
    };
    if let Some(span) = matches.clone().find(|(index, _, _, _)| Some(*index) == selected) {
        return Ok(track_source(span));
    }
    if let Some(span) = matches.next() {
        if matches.next().is_none() { return Ok(track_source(span)); }
        return Err("This file is used in several clips. Select the clip you want to transcribe.".into());
    }
    if project.song.as_deref().is_some_and(matches_file) {
        let end = project.song_duration.unwrap_or(duration).min(duration);
        if end > 0.0 {
            return Ok(AudioSource::Track { clip: AudioTrack { path, ..Default::default() }, start: 0.0, end });
        }
    }
    if project.media_end() <= 0.0 { return Ok(AudioSource::File(path)); }
    Err("Add this file as an audio clip and trim it to the section you want to transcribe.".into())
}

pub fn checked(cmd: &mut Command, tool: &str, cancel: &Receiver<()>) -> Result<(), String> {
    media::run_cancellable(cmd, tool, cancel, "Transcription cancelled.", |_| {})
}

pub fn dtw_preset(model: &Path) -> Option<&'static str> {
    let stem = model.file_stem()?.to_str()?.strip_prefix("ggml-")?;
    let family = stem.split("-q").next()?;
    Some(match family {
        "tiny" => "tiny", "tiny.en" => "tiny.en", "base" => "base", "base.en" => "base.en",
        "small" => "small", "small.en" => "small.en", "medium" => "medium", "medium.en" => "medium.en",
        "large-v1" => "large.v1", "large-v2" => "large.v2", "large-v3" => "large.v3",
        "large-v3-turbo" => "large.v3.turbo", _ => return None,
    })
}

/// The words of a transcript, lower-cased and stripped to letters and digits.
fn spoken_words(transcript: &Transcript) -> Vec<String> {
    transcript.transcription.iter()
        .flat_map(|segment| segment.text.split_whitespace())
        .map(|word| word.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>())
        .filter(|word| !word.is_empty())
        .collect()
}

/// Whether two passes over the same audio heard (nearly) the same words in the
/// same order: the longest common run of words, against the longer of the two.
fn hear_the_same_words(plain: &Transcript, aligned: &Transcript) -> bool {
    let (a, b) = (spoken_words(plain), spoken_words(aligned));
    if a.is_empty() || b.is_empty() { return false; }
    let mut row = vec![0usize; b.len() + 1];
    for word in &a {
        let mut diagonal = 0;
        for (j, other) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = if word == other { diagonal + 1 } else { row[j + 1].max(row[j]) };
            diagonal = above;
        }
    }
    row[b.len()] as f64 / a.len().max(b.len()) as f64 >= 0.75
}

// A tag like "[ Inaudible ]" can be split across multiple word segments.
// It is not a sung lyric and must not hide a missing intro from the retry.
fn strip_music_tags(transcript: &mut Transcript) {
    let segments = &transcript.transcription;
    let mut remove = vec![false; segments.len()];
    // A scream or noise often comes back as "A A A A A…": a run of the same single letter.
    let single = |i: usize| -> Option<char> {
        let mut chars = segments[i].text.split_whitespace().flat_map(|w| w.chars());
        let first = chars.next()?;
        first.is_alphabetic().then_some(())?;
        chars.all(|c| c.to_lowercase().eq(first.to_lowercase())).then_some(first.to_lowercase().next()?)
    };
    let mut i = 0;
    while i < segments.len() {
        if let Some(letter) = single(i) {
            let mut j = i;
            while j < segments.len() && single(j) == Some(letter) { j += 1; }
            let letters: usize = segments[i..j].iter().map(|s| s.text.chars().filter(|c| c.is_alphabetic()).count()).sum();
            if letters >= 4 && segments[i..j].iter().all(|s| s.text.split_whitespace().all(|w| w.chars().count() <= 1) || s.text.trim().chars().count() >= 4) {
                remove[i..j].fill(true);
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    for (i, segment) in segments.iter().enumerate() {
        let text = segment.text.trim();
        if text.chars().all(|c| matches!(c, '♪' | '♫' | ' ')) {
            remove[i] = true;
            continue;
        }
        if !text.starts_with(['[', '(']) { continue; }
        // Don't swallow a sung parenthetical or the rest of an unmatched tag.
        let mut label = String::new();
        for (j, part) in segments.iter().enumerate().skip(i).take(8) {
            label.push_str(&part.text);
            if label.trim_end().ends_with([']', ')']) {
                let whole = label.trim();
                let name = whole.trim_matches(['[', ']', '(', ')']).trim().to_lowercase();
                // Whisper writes non-speech in square brackets, in any language
                // ("[끝]", "[Musik]"); lyrics never come that way.
                if whole.starts_with('[') && whole.ends_with(']') {
                    remove[i..=j].fill(true);
                    break;
                }
                // Whisper words these many ways: "(soft music)", "[upbeat music playing]".
                let sound = ["music", "instrumental", "inaudible", "silence", "applause", "blank_audio",
                    "no speech", "laughter", "laughs", "cheering", "beeping", "static", "drums", "guitar"];
                // Short tags only, so a sung "(I'm screaming)" survives: "(Buzzing)", "(Laughing)", "(Gunshots)".
                let noise = ["buzzing", "buzz", "laughing", "laughter", "screaming", "screams", "crying", "coughing", "sighing", "sighs",
                    "sneezing", "gasping", "gasps", "gunshot", "gunshots", "gunfire", "explosion", "footsteps", "ringing", "barking",
                    "whistling", "clapping", "panting", "breathing", "groaning", "growling", "grunting", "yelling", "beep", "noise",
                    "crash", "bang", "sfx", "sound effects", "cheers", "chatter", "speaking", "talking", "static", "humming"];
                let short = name.split_whitespace().count() <= 2;
                if sound.iter().any(|word| name.contains(word)) || (short && noise.iter().any(|word| name == *word || name.split_whitespace().all(|part| noise.contains(&part)))) {
                    remove[i..=j].fill(true);
                }
                break;
            }
        }
    }
    let mut flags = remove.into_iter();
    transcript.transcription.retain(|_| !flags.next().unwrap());
}

fn opening_gap(cues: &[Lyric], duration: f64) -> Option<f64> {
    let limit = duration.min(cues.first().map_or(duration, |c| c.start)).min(30.0);
    (limit >= 8.0).then_some(limit)
}

fn prepend_opening(cues: &mut Vec<Lyric>, mut extra: Transcript, mode: Mode, lead: f64, limit: f64) {
    strip_music_tags(&mut extra);
    extra.transcription.retain(|part| (part.offsets.from as f64) < limit * 1000.0);
    // Music alone can produce boilerplate or repeated words. Require several
    // distinct, confident words within the gap before using any retry.
    let mut words = std::collections::HashSet::new();
    let mut count = 0;
    for segment in &extra.transcription {
        for token in &segment.tokens {
            if token.text.starts_with("[_") || token.p < 0.60 { continue; }
            let word = token.text.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
            if word.is_empty() { continue; }
            count += 1;
            words.insert(word);
        }
    }
    if words.len() < 3 || words.len() * 4 < count { return; }
    let mut recovered = build_cues(extra, mode, lead);
    recovered.retain_mut(|line| {
        line.end = line.end.min(limit);
        line.end - line.start >= 0.04 && line.confidence.unwrap_or(0) >= 45
    });
    recovered.append(cues);
    *cues = recovered;
}

/// The decoder always writes mono, signed 16-bit PCM at 16 kHz. Inspect only
/// the leading quiet blocks. A header or metadata chunk isn't audio. Don't
/// treat an unfamiliar WAV layout as silence.
fn first_signal(wav: &mut (impl Read + Seek)) -> std::io::Result<f64> {
    let mut header = [0; 12];
    wav.read_exact(&mut header)?;
    if &header[..4] != b"RIFF" || &header[8..] != b"WAVE" { return Ok(0.0); }
    let mut remaining = loop {
        let mut chunk = [0; 8];
        wav.read_exact(&mut chunk)?;
        let size = u32::from_le_bytes(chunk[4..].try_into().unwrap()) as u64;
        if &chunk[..4] == b"data" { break size; }
        wav.seek(SeekFrom::Current((size + size % 2) as i64))?;
    };
    let mut block = [0; 3200]; // 100 ms
    let mut elapsed = 0u64;
    while remaining > 0 {
        let n = remaining.min(block.len() as u64) as usize;
        wav.read_exact(&mut block[..n])?;
        if block[..n].chunks_exact(2)
            .filter(|p| i16::from_le_bytes([p[0], p[1]]).unsigned_abs() > 2)
            .take(8).count() == 8
        {
            return Ok(elapsed as f64 / 32_000.0);
        }
        remaining -= n as u64;
        elapsed += n as u64;
    }
    Ok(f64::INFINITY)
}

pub fn recognize(source: AudioSource, cli: &Path, model: &Path, language: &str, mode: Mode, lead: f64, align: bool,
             cancel: &Receiver<()>) -> Result<Vec<Lyric>,String> {
    if let AudioSource::Timeline(project) = source {
        return recognize_timeline_with(&project, cancel, |part, cancel| {
            recognize_single(part, cli, model, language, mode, lead, align, cancel)
        });
    }
    recognize_single(source, cli, model, language, mode, lead, align, cancel)
}

fn recognize_single(mut source: AudioSource, cli: &Path, model: &Path, language: &str, mode: Mode, lead: f64, align: bool,
             cancel: &Receiver<()>) -> Result<Vec<Lyric>,String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let audio = dir.path().join("input.wav");
    let mut decode = media::background_ffmpeg();
    decode.args(["-v", "error", "-nostdin", "-y"]);
    let _graph;
    let mut timeline_range = None;
    if let AudioSource::Timeline(project) = &mut source {
        if project.music_enabled() && !project.source_audio_enabled() {
            timeline_range = Some((0.0, project.duration()));
        }
        render::compact_audio_inputs(project);
    }
    match &source {
        AudioSource::File(path) => { decode.arg("-i").arg(path).args(["-map","0:a:0"]); }
        AudioSource::Timeline(project) => {
            _graph = render::prepare_audio(project)?;
            render::add_audio_inputs(&mut decode, project);
            decode.arg(media::graph_file_option()).arg(&_graph.script).args(["-map","[aout]"]);
        }
        AudioSource::Track { clip, start, end } => {
            let length = end - start;
            let speed = clip.effective_speed();
            let source_start = clip.source_start.max(0.0);
            let source_length = length * speed;
            let tempo = render::speed_audio_filters(speed);
            decode.arg("-ss").arg(format!("{source_start:.6}"))
                .arg("-i").arg(&clip.path).args(["-map", "0:a:0", "-af"])
                .arg(format!("atrim=duration={source_length:.6},asetpts=PTS-STARTPTS{tempo}"))
                .arg("-t").arg(format!("{length:.6}"));
            timeline_range = Some((*start, *end));
        }
    }
    checked(decode.args(["-vn","-ar","16000","-ac","1","-c:a","pcm_s16le"]).arg(&audio), "FFmpeg", cancel)?;
    let onset = std::fs::File::open(&audio).and_then(|mut file| first_signal(&mut file)).unwrap_or(0.0);
    if onset.is_infinite() { return Ok(Vec::new()); }
    let language = if language.trim().is_empty() { "auto" } else { language.trim() };
    // Whisper's Auto guesses from the first 30 s, often an instrumental intro
    // (it called Post Malone's "Circles" Khmer). Guess from sung parts instead.
    let detected = if language == "auto" { detect_language(cli, model, &audio, dir.path(), cancel)? } else { None };
    let language = detected.as_deref().unwrap_or(language);
    let listen = |path: &Path, name: &str, aligned: bool| -> Result<Transcript, String> {
        let base = dir.path().join(name);
        let mut command = media::background_command(cli);
        command.arg("-m").arg(model).arg("-f").arg(path)
            .args(["-l",language,"-ml","1","-sow","-ojf","-of"]).arg(&base);
        if let Some(preset) = dtw_preset(model).filter(|_| aligned) {
            command.args(["-dtw",preset,"-nfa"]);
        }
        checked(&mut command, "whisper-cli", cancel)?;
        let data = std::fs::read(base.with_extension("json")).map_err(|e| e.to_string())?;
        serde_json::from_slice(&data).map_err(|e| format!("Invalid Whisper transcript: {e}"))
    };
    // The plain pass is the reliable one. Word alignment has to switch flash
    // attention off, and on some songs that makes Whisper skip the intro and loop
    // on one phrase ("I'm the man you're talking about" for two minutes), losing
    // most of the lyrics. Use the aligned timings only when they hear the same words.
    let mut transcript = listen(&audio, "result", false)?;
    if align && dtw_preset(model).is_some() {
        match listen(&audio, "aligned", true) {
            Ok(aligned) if hear_the_same_words(&transcript, &aligned) => transcript = aligned,
            Err(e) if e == "Transcription cancelled." => return Err(e),
            _ => {}
        }
    }
    strip_music_tags(&mut transcript);
    let mut cues = build_cues(transcript, mode, lead);
    if let Some((start, end)) = timeline_range {
        if let Some(limit) = opening_gap(&cues, end - start).filter(|limit| onset + 0.5 < *limit) {
            // One local, bounded retry. Only normalize the unrecognized prefix
            // so loud vocals later in the song cannot drown it out again.
            let retry = || -> Result<Transcript, String> {
                let prefix = dir.path().join("opening.wav");
                let mut cmd = media::background_ffmpeg();
                cmd.args(["-v", "error", "-nostdin", "-y", "-i"]).arg(&audio)
                    .arg("-t").arg(format!("{limit:.3}"))
                    .args(["-af", "highpass=f=100,lowpass=f=7500,dynaudnorm=f=150:g=9:m=50"])
                    .arg(&prefix);
                checked(&mut cmd, "FFmpeg", cancel)?;
                listen(&prefix, "opening_result", false)
            };
            match retry() {
                Ok(extra) => prepend_opening(&mut cues, extra, mode, lead, limit),
                Err(e) if e == "Transcription cancelled." => return Err(e),
                Err(_) => {} // Keep a successful first pass if the optional retry fails.
            }
        }
    }
    if let Some((start, end)) = timeline_range {
        for cue in &mut cues {
            cue.start += start;
            cue.end = (start + cue.end).min(end);
        }
        cues.retain(|cue| cue.end > cue.start);
    }
    Ok(cues)
}

/// The language of the audio, judged from three 30 s slices spread over it
/// rather than its start. None when the audio is short or no guess is sure.
fn detect_language(cli: &Path, model: &Path, audio: &Path, dir: &Path, cancel: &Receiver<()>) -> Result<Option<String>, String> {
    // 16 kHz mono 16-bit WAV: 32 000 bytes a second after the header.
    let seconds = std::fs::metadata(audio).map(|m| m.len().saturating_sub(44) as f64 / 32000.0).unwrap_or(0.0);
    if seconds < 45.0 { return Ok(None); }
    let mut votes: Vec<(String, f64)> = Vec::new();
    for share in [0.25, 0.5, 0.75] {
        let slice = dir.join(format!("language-{}.wav", (share * 100.0) as u32));
        let at = (seconds * share - 15.0).max(0.0);
        let mut cut = media::background_ffmpeg();
        cut.args(["-v", "error", "-nostdin", "-y", "-ss", &format!("{at:.3}"), "-t", "30", "-i"]).arg(audio).arg(&slice);
        checked(&mut cut, "FFmpeg", cancel)?;
        // Cancellable: Cancel stops the detector at once, not after the slice.
        let mut detect = media::background_command(cli);
        detect.arg("-m").arg(model).arg("-f").arg(&slice).args(["-l", "auto", "-dl"]);
        let Some(text) = media::output_cancellable(&mut detect, cancel, "Transcription cancelled.")? else { continue };
        if let Some((code, p)) = parse_detected(&text) {
            match votes.iter_mut().find(|(c, _)| *c == code) { Some(v) => v.1 += p, None => votes.push((code, p)) }
        }
    }
    votes.sort_by(|a, b| b.1.total_cmp(&a.1));
    Ok(votes.into_iter().next().filter(|(_, total)| *total >= 1.0).map(|(code, _)| code))
}

/// "auto-detected language: en (p = 0.92)" -> ("en", 0.92)
fn parse_detected(text: &str) -> Option<(String, f64)> {
    let rest = &text[text.find("auto-detected language:")? + "auto-detected language:".len()..];
    let code = rest.split_whitespace().next()?.to_owned();
    let p = rest.split("p =").nth(1)?.trim_start().split(|c: char| c != '.' && !c.is_ascii_digit()).next()?.parse().ok()?;
    code.chars().all(|c| c.is_ascii_lowercase()).then_some((code, p))
}

pub fn model_label(path: &Path) -> &str {
    let stem = path.file_stem().and_then(|name| name.to_str()).unwrap_or("Choose model");
    let key = stem.strip_prefix("ggml-").unwrap_or(stem);
    let family = key.split("-q").next().unwrap_or(key);
    WHISPER_MODELS.iter().find(|(_, id)| *id == family).map_or(stem, |(label,_)| *label)
}

pub fn installed_models(dir: &Path) -> Vec<PathBuf> {
    let mut models: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("bin"))
            && path.file_name().is_some_and(|name| name.to_string_lossy().starts_with("ggml-"))
            && path.is_file())
        .collect();
    models.sort_by(|left, right| {
        let rank = |path: &Path| {
            WHISPER_MODELS.iter().position(|(label, _)| *label == model_label(path))
                .unwrap_or(WHISPER_MODELS.len())
        };
        rank(left).cmp(&rank(right)).then_with(|| left.cmp(right))
    });
    models
}


/// Where whisper-cli and its models live: `speech` beside the exe, one folder
/// up, beside a sibling editor, or in the copy SL-Envy-Offline.exe unpacked.
pub fn speech_dir() -> Option<PathBuf> {
    let name = if cfg!(windows) { "whisper-cli.exe" } else { "whisper-cli" };
    let mut places: Vec<PathBuf> = Vec::new();
    if let Some(here) = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)) {
        places.push(here.join("speech"));
        if let Some(up) = here.parent() {
            places.push(up.join("speech"));
            places.extend(std::fs::read_dir(up).into_iter().flatten().flatten().map(|e| e.path().join("speech")));
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        let mut extracted: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(local.join("SL Envy").join("Offline"))
            .into_iter().flatten().flatten()
            .map(|e| (e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), e.path().join("speech"))).collect();
        extracted.sort_by(|a, b| b.0.cmp(&a.0));
        places.extend(extracted.into_iter().map(|(_, p)| p));
    }
    places.into_iter().find(|d| d.join(name).is_file())
}

#[cfg(test)]
mod timing_tests {
    use super::*;

    fn said(text: &str) -> Transcript {
        let items: Vec<(&str, u64, f64)> = text.split_whitespace().enumerate().map(|(i, w)| (w, i as u64 * 500, 0.9)).collect();
        words(&items)
    }

    #[test]
    fn aligned_pass_is_used_only_when_it_hears_the_same_words() {
        let song = "hey girls just wanna dance hey girls just wanna have fun i dont know your plans";
        let plain = said(song);
        assert!(hear_the_same_words(&plain, &said(song)));
        // Case, punctuation and a word or two of difference are fine.
        assert!(hear_the_same_words(&plain, &said("Hey girls, just WANNA danced hey girls just wanna have fun I don't know your plans")));
        // The loop seen on a real song: the intro is skipped and one phrase repeats.
        let looping = format!("i dont know your plans {}", "youre talking about im the man ".repeat(12));
        assert!(!hear_the_same_words(&plain, &said(&looping)));
        assert!(!hear_the_same_words(&plain, &said("")));
    }

    fn words(items: &[(&str, u64, f64)]) -> Transcript {
        Transcript {
            transcription: items.iter().map(|&(text, from, p)| Segment {
                text: text.into(),
                offsets: Offsets { from, to: from + 400 },
                tokens: vec![Token { text: text.into(), p, t_dtw: None }],
            }).collect(),
        }
    }

    #[test]
    fn silence_is_not_a_lyric_and_quiet_openings_survive() {
        let mut wav = b"RIFF\0\0\0\0WAVEJUNK\x03\0\0\0abc\0data".to_vec();
        wav.extend(6400u32.to_le_bytes());
        let start = wav.len();
        wav.resize(start + 6400, 0);
        assert!(first_signal(&mut std::io::Cursor::new(&wav)).unwrap().is_infinite());
        // A quiet recorded voice can be only a few quantization levels high.
        for i in 0..8 { wav[start + 3200 + i * 2] = 4; }
        assert_eq!(first_signal(&mut std::io::Cursor::new(&wav)).unwrap(), 0.1);
    }

    #[test]
    fn lines_use_aligned_onsets_and_respect_lead_and_boundaries() {
        let mut input = words(&[("one", 0, 0.9), ("two", 1000, 0.9), ("three", 3000, 0.9)]);
        input.transcription[1].tokens[0].t_dtw = Some(160.0);
        input.transcription[1].offsets.to = 28000;
        let cues = build_cues(input, Mode::Line, 0.25);
        assert_eq!(cues.len(), 3);
        assert_eq!(cues[0].start, 0.0);
        // 1.60 s DTW onset, less the measured DTW lag (0.12) and the lead (0.25).
        assert_eq!((cues[1].start, cues[1].end), (1.23, 2.75));
        assert_eq!(cues[2].start, 2.75);
        assert_eq!(build_cues(words(&[("one", 500, 0.8)]), Mode::Line, 0.0)[0].start, 0.5);
    }

    #[test]
    fn reads_whisper_language_guess() {
        assert_eq!(parse_detected("whisper_full_with_state: auto-detected language: en (p = 0.899294)\n"), Some(("en".into(), 0.899294)));
        assert_eq!(parse_detected("nothing here"), None);
    }

    #[test]
    fn any_square_bracket_tag_is_removed_so_the_opening_retry_still_runs() {
        // "Be My Baby": Whisper put "[끝]" at 0:01, which hid the 30 s intro gap.
        let mut input = words(&[("[끝]", 940, 0.92), ("Be", 30180, 0.8), ("my", 30500, 0.8)]);
        strip_music_tags(&mut input);
        let cues = build_cues(input, Mode::Line, 0.1);
        assert!(cues[0].text.starts_with("Be"));
        assert!(opening_gap(&cues, 217.0).is_some());
    }

    #[test]
    fn noise_tags_and_runs_of_one_letter_are_not_lyrics() {
        let mut input = words(&[("(Buzzing)", 460, 0.9), ("(Laughing)", 14020, 0.9), ("A", 15100, 0.8), ("A", 15300, 0.8), ("A", 15500, 0.8),
            ("A", 15700, 0.8), ("A", 15900, 0.8), ("Hello", 20000, 0.9), ("(I'm", 21000, 0.9), ("screaming)", 21400, 0.9), ("a", 22000, 0.9)]);
        strip_music_tags(&mut input);
        let kept: Vec<_> = input.transcription.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(kept, ["Hello", "(I'm", "screaming)", "a"]);
        let mut spaced = words(&[("A A A A A A", 100, 0.5), ("la", 5400, 0.9), ("la", 5800, 0.9), ("la", 6200, 0.9)]);
        strip_music_tags(&mut spaced);
        assert_eq!(spaced.transcription.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), ["la", "la", "la"]);
    }

    #[test]
    fn tags_do_not_hide_the_opening_or_remove_parenthetical_lyrics() {
        let mut input = words(&[("[", 500, 1.0), ("Inaudible", 2000, 1.0), ("]", 2100, 1.0),
            ("(sing)", 28000, 0.9), ("[", 28100, 0.9), ("along", 28200, 0.9)]);
        strip_music_tags(&mut input);
        let mut cues = build_cues(input, Mode::Line, 0.25);
        assert_eq!(cues[0].text, "(sing) [ along");
        let gap = opening_gap(&cues, 180.0).unwrap();
        assert_eq!(gap, 27.75);
        let extra = words(&[("I", 500, 0.8), ("can", 900, 0.9), ("sing", 1350, 0.95), ("late", 27900, 0.8)]);
        prepend_opening(&mut cues, extra, Mode::Line, 0.25, gap);
        assert_eq!(cues.len(), 2);
        assert_eq!((cues[0].text.as_str(), cues[0].start), ("I can sing", 0.25));
        assert_eq!(cues[1].start, 27.75);
        assert!(opening_gap(&cues, 180.0).is_none());
    }

    #[test]
    fn retry_is_bounded_and_rejects_weak_or_repetitive_words() {
        assert_eq!(opening_gap(&[], 7.5), None);
        assert_eq!(opening_gap(&[], 300.0), Some(30.0));
        let mut cues = Vec::new();
        for extra in [
            words(&[("na", 100, 0.9), ("na", 500, 0.9), ("na", 900, 0.9)]),
            words(&[("I", 100, 0.2), ("can", 500, 0.2), ("sing", 900, 0.2)]),
        ] {
            prepend_opening(&mut cues, extra, Mode::Impact, 0.25, 28.0);
            assert!(cues.is_empty());
        }
    }
}

#[cfg(test)]
mod audio_pick_tests {
    use super::*;

    fn track(name: &str, path: &str, start: f64, length: f64) -> AudioTrack {
        AudioTrack {
            name: name.into(),
            path: path.into(),
            start,
            length,
            media_duration: Some(length.max(60.0)),
            ..AudioTrack::default()
        }
    }

    fn multi_track_project() -> Project {
        Project {
            audio_tracks: vec![
                track("circles.mp3", "C:/audio/circles.mp3", 0.0, 120.0),
                track("bart-crashout.mp3", "C:/audio/bart-crashout.mp3", 5.0, 8.0),
                track("outro-tag.wav", "C:/audio/outro-tag.wav", 15.0, 4.0),
            ],
            ..Project::default()
        }
    }

    #[test]
    fn picks_by_ordinals_and_numbers() {
        let p = multi_track_project();
        for ask in [
            "transcribe the first audio",
            "transcribe 1st audio",
            "transcribe audio 1",
            "use the first track",
        ] {
            assert_eq!(pick_audio_target(&p, ask, None).unwrap(), Some(AudioTarget::Track(0)), "{ask}");
        }
        for ask in [
            "transcribe the second audio",
            "transcribe 2nd audio",
            "transcribe audio 2",
            "transcribe audio #2",
            "transcribe audio clip 2",
            "use the second one",
        ] {
            assert_eq!(pick_audio_target(&p, ask, None).unwrap(), Some(AudioTarget::Track(1)), "{ask}");
        }
        for ask in [
            "transcribe the third audio",
            "transcribe 3rd track",
            "transcribe audio 3",
            "transcribe the last audio",
        ] {
            assert_eq!(pick_audio_target(&p, ask, None).unwrap(), Some(AudioTarget::Track(2)), "{ask}");
        }
        assert!(pick_audio_target(&p, "transcribe audio 4", None).is_err());
        assert!(pick_audio_target(&p, "transcribe audio 0", None).is_err());
        // Duration words must not be confused with ordinals.
        assert_eq!(pick_audio_target(&p, "make a 30-second vertical promo", None).unwrap(), None);
        assert_eq!(pick_audio_target(&p, "mute clip 1", None).unwrap(), None);
    }

    #[test]
    fn order_matches_timeline_rows_then_start_time() {
        // Track 0 is dragged to row 1; Track 1 is dragged to row 0 (top row).
        let mut t0 = track("bottom-song.mp3", "bottom.mp3", 0.0, 40.0);
        t0.row = Some(1);
        let mut t1 = track("top-voice.mp3", "top.mp3", 5.0, 10.0);
        t1.row = Some(0);
        let p = Project { audio_tracks: vec![t0, t1], ..Project::default() };
        assert_eq!(pick_audio_target(&p, "transcribe the first audio", None).unwrap(), Some(AudioTarget::Track(1)));
        assert_eq!(pick_audio_target(&p, "transcribe the second audio", None).unwrap(), Some(AudioTarget::Track(0)));

        // Non-overlapping clips on the same row are ordered by start time.
        let p_same_row = Project {
            audio_tracks: vec![
                track("later.mp3", "later.mp3", 20.0, 5.0),
                track("earlier.mp3", "earlier.mp3", 2.0, 5.0),
            ],
            ..Project::default()
        };
        assert_eq!(pick_audio_target(&p_same_row, "transcribe the first audio", None).unwrap(), Some(AudioTarget::Track(1)));
        assert_eq!(pick_audio_target(&p_same_row, "transcribe the second audio", None).unwrap(), Some(AudioTarget::Track(0)));
    }

    #[test]
    fn picks_by_partial_case_insensitive_name_and_asks_when_ambiguous() {
        let p = multi_track_project();
        for ask in [
            "transcribe bart-crashout",
            "transcribe BART-CRASHOUT",
            "transcribe crashout",
            "transcribe bart crashout",
            "use bart-crashout",
            "transcribe \"bart-crashout\"",
        ] {
            assert_eq!(pick_audio_target(&p, ask, None).unwrap(), Some(AudioTarget::Track(1)), "{ask}");
        }

        // Ambiguous partial name asks which one instead of guessing.
        let amb = Project {
            audio_tracks: vec![
                track("bart-crashout.mp3", "bart-crashout.mp3", 0.0, 8.0),
                track("bart-laugh.mp3", "bart-laugh.mp3", 10.0, 6.0),
            ],
            ..Project::default()
        };
        let err = pick_audio_target(&amb, "transcribe bart", None).unwrap_err();
        assert!(err.contains("bart-crashout.mp3") && err.contains("bart-laugh.mp3"), "{err}");
        assert!(err.contains("Which one"), "{err}");
        // Specific name still resolves cleanly.
        assert_eq!(pick_audio_target(&amb, "transcribe crashout", None).unwrap(), Some(AudioTarget::Track(0)));
    }

    #[test]
    fn picks_music_song_and_voice_roles() {
        let p = Project {
            audio_tracks: vec![
                track("circles.mp3", "circles.mp3", 0.0, 120.0),
                track("bart-crashout.mp3", "bart-crashout.mp3", 5.0, 8.0),
            ],
            ..Project::default()
        };
        assert_eq!(pick_audio_target(&p, "use the music", None).unwrap(), Some(AudioTarget::Track(0)));
        assert_eq!(pick_audio_target(&p, "transcribe the song", None).unwrap(), Some(AudioTarget::Track(0)));
        assert_eq!(pick_audio_target(&p, "transcribe the voice", None).unwrap(), Some(AudioTarget::Track(1)));

        // Voice-named clip wins over shorter SFX clip.
        let p_named_voice = Project {
            audio_tracks: vec![
                track("voiceover.wav", "voiceover.wav", 0.0, 45.0),
                track("whoosh.wav", "whoosh.wav", 2.0, 1.5),
            ],
            ..Project::default()
        };
        assert_eq!(pick_audio_target(&p_named_voice, "transcribe the voice", None).unwrap(), Some(AudioTarget::Track(0)));

        // Two equally long unnamed clips are ambiguous for "the music".
        let tied = Project {
            audio_tracks: vec![
                track("alpha.mp3", "alpha.mp3", 0.0, 30.0),
                track("beta.mp3", "beta.mp3", 30.0, 30.0),
            ],
            ..Project::default()
        };
        assert!(pick_audio_target(&tied, "use the music", None).is_err());
    }

    #[test]
    fn skips_muted_clips_unless_explicitly_named() {
        let mut muted = track("intro-muted.mp3", "intro-muted.mp3", 0.0, 90.0);
        muted.muted = true;
        let p = Project {
            audio_tracks: vec![
                muted,
                track("circles.mp3", "circles.mp3", 0.0, 60.0),
                track("bart-crashout.mp3", "bart-crashout.mp3", 5.0, 8.0),
            ],
            ..Project::default()
        };
        assert_eq!(pick_audio_target(&p, "transcribe the first audio", None).unwrap(), Some(AudioTarget::Track(1)));
        assert_eq!(pick_audio_target(&p, "transcribe the second audio", None).unwrap(), Some(AudioTarget::Track(2)));
        assert!(pick_audio_target(&p, "transcribe the third audio", None).is_err());
        assert_eq!(pick_audio_target(&p, "use the music", None).unwrap(), Some(AudioTarget::Track(1)));
        assert_eq!(pick_audio_target(&p, "transcribe the voice", None).unwrap(), Some(AudioTarget::Track(2)));
        // Explicitly named muted clip is still picked.
        assert_eq!(pick_audio_target(&p, "transcribe intro-muted", None).unwrap(), Some(AudioTarget::Track(0)));
    }

    #[test]
    fn lyrics_ask_which_audio_instead_of_mixing() {
        let mut p = Project {
            song: Some("C:/music/GIRLS.mp3".into()),
            song_duration: Some(120.0),
            audio_tracks: vec![track("bart-crashout.mp3", "C:/audio/bart-crashout.mp3", 5.0, 8.0)],
            ..Project::default()
        };
        let question = lyrics_source_question(&p, false).expect("two recordings, so ask");
        assert!(question.contains("“use the main song” (GIRLS.mp3)"), "{question}");
        // The number it offers is the number pick_audio_target understands.
        assert!(question.contains("“use audio 2” (bart-crashout.mp3)"), "{question}");
        assert_eq!(pick_audio_target(&p, "use audio 2", None).unwrap(), Some(AudioTarget::Track(0)));
        assert_eq!(pick_audio_target(&p, "use the main song", None).unwrap(), Some(AudioTarget::MainSong));
        // A muted recording is not offered, and a single one is not worth a question.
        p.audio_tracks[0].muted = true;
        assert_eq!(lyrics_source_question(&p, false), None);
        p.audio_tracks.clear();
        assert_eq!(lyrics_source_question(&p, false), None);
        assert_eq!(lyrics_source_question(&Project::default(), true), None);
    }

    #[test]
    fn project_with_main_song_orders_main_song_first_and_respects_mute() {
        let mut p = Project {
            song: Some("C:/music/Moonlight.mp3".into()),
            song_duration: Some(120.0),
            audio_tracks: vec![
                track("bart-crashout.mp3", "C:/audio/bart-crashout.mp3", 5.0, 8.0),
                track("outro.wav", "C:/audio/outro.wav", 20.0, 10.0),
            ],
            ..Project::default()
        };
        assert_eq!(pick_audio_target(&p, "transcribe the first audio", None).unwrap(), Some(AudioTarget::MainSong));
        assert_eq!(pick_audio_target(&p, "transcribe the second audio", None).unwrap(), Some(AudioTarget::Track(0)));
        assert_eq!(pick_audio_target(&p, "transcribe the third audio", None).unwrap(), Some(AudioTarget::Track(1)));
        assert_eq!(pick_audio_target(&p, "use the music", None).unwrap(), Some(AudioTarget::MainSong));
        assert_eq!(pick_audio_target(&p, "transcribe the song", None).unwrap(), Some(AudioTarget::MainSong));
        assert_eq!(pick_audio_target(&p, "transcribe moonlight", None).unwrap(), Some(AudioTarget::MainSong));
        assert_eq!(pick_audio_target(&p, "transcribe the voice", None).unwrap(), Some(AudioTarget::Track(0)));

        // Muted main song is skipped for ordinals and role, but still picked by name.
        p.mute_audio = true;
        assert_eq!(pick_audio_target(&p, "transcribe the first audio", None).unwrap(), Some(AudioTarget::Track(0)));
        assert_eq!(pick_audio_target(&p, "use the music", None).unwrap(), Some(AudioTarget::Track(1)));
        assert_eq!(pick_audio_target(&p, "transcribe moonlight", None).unwrap(), Some(AudioTarget::MainSong));
        assert_eq!(pick_audio_target(&p, "transcribe the main song", None).unwrap(), Some(AudioTarget::MainSong));
    }

    #[test]
    fn existing_selection_is_unchanged_and_isolation_preserves_range() {
        let p = multi_track_project();
        assert_eq!(pick_audio_target(&p, "transcribe the second audio", Some(0)).unwrap(), Some(AudioTarget::Track(0)));
        let AudioSource::Track { clip, start, end } = music_input_for_request(&p, "transcribe the second audio", Some(0)).unwrap() else {
            panic!("expected Track");
        };
        assert_eq!((clip.name.as_str(), start, end), ("circles.mp3", 0.0, 120.0));

        // Without selection, request picks Track(1).
        let AudioSource::Track { clip, start, end } = music_input_for_request(&p, "transcribe bart-crashout", None).unwrap() else {
            panic!("expected Track");
        };
        assert_eq!((clip.name.as_str(), start, end), ("bart-crashout.mp3", 5.0, 13.0));

        // isolated_audio_project works for both None and Some(index).
        let iso = isolated_audio_project(&p, AudioTarget::Track(1)).unwrap();
        for sel in [None, Some(1)] {
            let AudioSource::Track { clip, start, end } = music_input(&iso, sel).unwrap() else {
                panic!("expected Track");
            };
            assert_eq!((clip.name.as_str(), start, end), ("bart-crashout.mp3", 5.0, 13.0));
        }
    }
}

#[cfg(test)]
mod timeline_transcription_tests {
    use super::*;
    use crate::model::Clip;

    fn video_clip(seconds: f64, has_audio: bool, muted: bool) -> Clip {
        Clip {
            path: "video.mp4".into(),
            name: "video.mp4".into(),
            source_start: 0.0,
            source_end: seconds,
            media_duration: Some(seconds),
            chroma_key: None,
            fps: 30.0,
            width: 1920,
            height: 1080,
            has_audio,
            timeline_start: None,
            track: 0,
            uid: 1,
            timeline_color: None,
            fade_in: 0.0,
            fade_out: 0.0,
            speed: 1.0,
            muted,
        }
    }

    fn cue(start: f64, end: f64, text: &str, confidence: Option<u8>) -> Lyric {
        Lyric {
            start,
            end,
            text: text.into(),
            confidence,
            estimated: None,
            reviewed: false,
            color: None,
            look: None,
            look_overrides: Default::default(),
            keyframes: Vec::new(),
            row: None,
        }
    }

    #[test]
    fn speechless_video_plus_audio_clip_preserves_offset_trim_and_speed() {
        let project = Project {
            clips: vec![video_clip(20.0, false, false)],
            mix_game_audio: true,
            audio_tracks: vec![AudioTrack {
                name: "voiceover.wav".into(),
                path: "voiceover.wav".into(),
                start: 5.0,
                source_start: 2.5,
                length: 6.0,
                media_duration: Some(30.0),
                speed: 1.5,
                muted: false,
                ..AudioTrack::default()
            }],
            ..Project::default()
        };

        let sources = timeline_sources(&project);
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].label, "voiceover.wav");
        let AudioSource::Track { clip, start, end } = &sources[0].source else {
            panic!("expected Track source for audio clip");
        };
        assert_eq!((*start, *end, clip.source_start, clip.speed), (5.0, 11.0, 2.5, 1.5));

        let (_tx, rx) = std::sync::mpsc::channel();
        let cues = recognize_timeline_with(&project, &rx, |src, _| match src {
            AudioSource::Track { start, end, .. } => {
                Ok(vec![cue(start + 1.0, (start + 3.0).min(end), "hello from voiceover", Some(90))])
            }
            _ => panic!("speechless video must not be transcribed"),
        })
        .unwrap();
        assert_eq!(cues.len(), 1);
        assert_eq!((cues[0].start, cues[0].end, cues[0].text.as_str()), (6.0, 8.0, "hello from voiceover"));
    }

    #[test]
    fn two_audio_clips_merge_in_time_order_without_overlapping_duplicates() {
        let project = Project {
            clips: vec![video_clip(30.0, true, false)],
            mix_game_audio: true,
            audio_tracks: vec![
                AudioTrack {
                    name: "late.wav".into(),
                    path: "late.wav".into(),
                    start: 12.0,
                    length: 8.0,
                    media_duration: Some(8.0),
                    ..AudioTrack::default()
                },
                AudioTrack {
                    name: "early.wav".into(),
                    path: "early.wav".into(),
                    start: 2.0,
                    length: 14.0,
                    media_duration: Some(14.0),
                    ..AudioTrack::default()
                },
            ],
            ..Project::default()
        };

        let sources = timeline_sources(&project);
        let labels: Vec<&str> = sources.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(labels, vec!["video audio", "late.wav", "early.wav"]);

        let (_tx, rx) = std::sync::mpsc::channel();
        let cues = recognize_timeline_with(&project, &rx, |src, _| match src {
            AudioSource::Timeline(_) => Ok(vec![
                cue(0.5, 1.5, "video intro", Some(85)),
                // Overlapping duplicate with early.wav (lower confidence).
                cue(3.0, 4.5, "shared line", Some(60)),
            ]),
            AudioSource::Track { clip, start, .. } if clip.name == "late.wav" => Ok(vec![
                cue(start + 1.0, start + 3.0, "late clip line", Some(88)),
                // Same text as an earlier line, but non-overlapping: must be kept.
                cue(start + 4.0, start + 5.0, "shared line", Some(80)),
            ]),
            AudioSource::Track { clip, start, .. } if clip.name == "early.wav" => Ok(vec![
                cue(start + 1.0, start + 2.5, "Shared line!", Some(95)),
                cue(start + 6.0, start + 8.0, "early clip line", Some(90)),
            ]),
            _ => unreachable!(),
        })
        .unwrap();

        let summary: Vec<(f64, &str)> = cues.iter().map(|c| (c.start, c.text.as_str())).collect();
        assert_eq!(
            summary,
            vec![
                (0.5, "video intro"),
                (3.0, "Shared line!"),
                (8.0, "early clip line"),
                (13.0, "late clip line"),
                (16.0, "shared line"),
            ]
        );
    }

    #[test]
    fn muted_clips_and_muted_audio_are_skipped_and_main_song_is_included() {
        let mut project = Project {
            clips: vec![video_clip(20.0, true, true)],
            song: Some("C:/music/theme.mp3".into()),
            song_duration: Some(15.0),
            mix_game_audio: true,
            audio_tracks: vec![
                AudioTrack {
                    name: "muted.wav".into(),
                    path: "muted.wav".into(),
                    start: 1.0,
                    length: 5.0,
                    muted: true,
                    ..AudioTrack::default()
                },
                AudioTrack {
                    name: "active.wav".into(),
                    path: "active.wav".into(),
                    start: 4.0,
                    length: 5.0,
                    muted: false,
                    ..AudioTrack::default()
                },
            ],
            ..Project::default()
        };

        let labels: Vec<String> = timeline_sources(&project).into_iter().map(|s| s.label).collect();
        assert_eq!(labels, vec!["theme.mp3", "active.wav"]);

        // Muting the whole audio lane skips both main song and audio tracks.
        project.mute_audio = true;
        assert!(timeline_sources(&project).is_empty());
    }

    #[test]
    fn cancellation_stops_remaining_sources() {
        let project = Project {
            clips: vec![video_clip(15.0, true, false)],
            mix_game_audio: true,
            audio_tracks: vec![
                AudioTrack { name: "first.wav".into(), path: "first.wav".into(), start: 1.0, length: 4.0, ..Default::default() },
                AudioTrack { name: "second.wav".into(), path: "second.wav".into(), start: 6.0, length: 4.0, ..Default::default() },
            ],
            ..Project::default()
        };

        let (tx, rx) = std::sync::mpsc::channel();
        let mut visited = 0usize;
        let result = recognize_timeline_with(&project, &rx, |_, _| {
            visited += 1;
            if visited == 1 {
                let _ = tx.send(());
            }
            Ok(vec![cue(0.0, 1.0, "partial", Some(90))])
        });
        assert_eq!(result.err().as_deref(), Some("Transcription cancelled."));
        assert_eq!(visited, 1);
    }
}
