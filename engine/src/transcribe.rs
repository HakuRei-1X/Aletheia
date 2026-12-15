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
            reviewed: false, color: None, look: None, look_overrides: Default::default(), keyframes: Vec::new(),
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

pub enum AudioSource {
    File(PathBuf),
    Timeline(Project),
    Track { clip: AudioTrack, start: f64, end: f64 },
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
            .filter_map(|(i, clip)| clip.range(duration).map(|(s, e)| (i, e - s)))
            .max_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
            .ok_or("None of the audio tracks has a playable range.")?,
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

// A tag like "[ Inaudible ]" can be split across multiple word segments.
// It is not a sung lyric and must not hide a missing intro from the retry.
fn strip_music_tags(transcript: &mut Transcript) {
    let segments = &transcript.transcription;
    let mut remove = vec![false; segments.len()];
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
                if sound.iter().any(|word| name.contains(word)) {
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

pub fn recognize(mut source: AudioSource, cli: &Path, model: &Path, language: &str, mode: Mode, lead: f64, align: bool,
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
    let listen = |path: &Path, name: &str| -> Result<Transcript, String> {
        let base = dir.path().join(name);
        let mut command = media::background_command(cli);
        command.arg("-m").arg(model).arg("-f").arg(path)
            .args(["-l",language,"-ml","1","-sow","-ojf","-of"]).arg(&base);
        if let Some(preset) = dtw_preset(model).filter(|_| align) {
            command.args(["-dtw",preset,"-nfa"]);
        }
        checked(&mut command, "whisper-cli", cancel)?;
        let data = std::fs::read(base.with_extension("json")).map_err(|e| e.to_string())?;
        serde_json::from_slice(&data).map_err(|e| format!("Invalid Whisper transcript: {e}"))
    };
    let mut transcript = listen(&audio, "result")?;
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
                listen(&prefix, "opening_result")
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
