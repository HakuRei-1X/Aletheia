//! Céline's workers, shared by every front end: it turns a plain request into
//! steps (the planner Classic's Céline uses), and runs the steps against a
//! draft copy of the project. Whisper and beat detection come in through the
//! `Tools` trait, so a step that needs them really runs them.
use crate::{
    celine_review::{self, Check, Context, Opening},
    model::{AudioTrack, Clip, Lyric, Project},
};

/// One timeline piece of a cut: original timeline range and its new start.
#[derive(Clone, Debug)]
pub struct Seg { pub a: f64, pub b: f64, pub at: f64, pub label: String }

pub fn tc(t: f64) -> String {
    let t = t.max(0.0);
    let m = (t / 60.0).floor();
    format!("{:02}:{:04.1}", m as u32, t - m * 60.0)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Lyrics from the music itself: Whisper on the song or music track.
    MusicLyrics,
    ReflowLyrics(usize),
    NeedMedia,
    Transcript { why: &'static str },
    FindQuote,
    PickMoments,
    AssembleCut,
    Reframe { w: u32, h: u32 },
    CaptionsFromTranscript { vertical: bool },
    DuckUnderDialogue,
    FitMusic,
    Review,
    Search(String),
    RemoveRange(f64, f64),
    Filler,
    Split(f64),
    Speed(Option<usize>, f64),
    Mute(Option<usize>, bool),
    DeleteClip(usize),
    MotionBlur(bool),
    BlurLevel(&'static str),
    SlowRange(f64, f64),
    Fades(Option<usize>, f64, f64),
    Format(u32, u32),
    Grade { saturation: Option<f64>, contrast: Option<f64>, brightness: Option<f64>, clip: Option<usize> },
    CaptionStyle(StyleChange),
    MusicVolume(f32),
    CloseGaps,
    Seek(f64),
    NeedBeats,
    Look(&'static str),
    NeonEdges { color: Option<&'static str>, rainbow: bool, pulse: bool },
    Isolate(&'static str),
    Impact(&'static str, bool),
    VelocityRamp(f64),
    BeatCut(u8),
    TextFx(&'static str),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct StyleChange { pub scale: Option<f32>, pub bold: Option<bool>, pub italic: Option<bool>, pub uppercase: Option<bool>, pub color: Option<String> }

pub fn words(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !(c.is_alphanumeric() || c == ':' || c == '.' || c == '%' || c == '×' || c == '\''))
        .filter(|w| !w.is_empty()).map(|w| w.trim_matches('.').to_owned()).filter(|w| !w.is_empty()).collect()
}

pub fn has(text: &str, any: &[&str]) -> bool { any.iter().any(|k| text.contains(k)) }

/// A color named in the request, as (name, hex), for neon edges and color isolation.
pub(crate) fn color_named(text: &str) -> Option<(&'static str, &'static str)> {
    const COLORS: [(&str, &str); 10] = [("red", "#e0102a"), ("pink", "#ff2fd0"), ("magenta", "#ff2fd0"), ("purple", "#9b30ff"),
        ("blue", "#1e6bff"), ("cyan", "#00e5ff"), ("teal", "#00b3a4"), ("green", "#22dd55"), ("yellow", "#ffd400"), ("orange", "#ff7a00")];
    text.split(|c: char| !c.is_alphanumeric()).find_map(|word| COLORS.iter().copied().find(|(name, _)| *name == word))
}

/// Times written as 00:08.2, 1:02, 8.2s, 8 seconds, 30-second.
pub fn times(text: &str) -> Vec<f64> {
    let t = text.to_lowercase().replace(['–', '—'], " - ").replace(" to ", " - ");
    let tokens: Vec<&str> = t.split_whitespace().collect();
    let mut out = Vec::new();
    for (i, raw) in tokens.iter().enumerate() {
        let token = raw.trim_matches(|c: char| matches!(c, ',' | '(' | ')' | '"' | '“' | '”' | '?' | '!'));
        let token = token.trim_end_matches('.');
        if token.contains(':') {
            let parts: Vec<&str> = token.split(':').collect();
            let nums: Option<Vec<f64>> = parts.iter().map(|p| p.parse::<f64>().ok()).collect();
            if let Some(n) = nums {
                let v = match n.len() { 2 => n[0] * 60.0 + n[1], 3 => n[0] * 3600.0 + n[1] * 60.0 + n[2], _ => continue };
                out.push(v);
            }
            continue;
        }
        let (num, unit) = match token.find(|c: char| !(c.is_ascii_digit() || c == '.')) {
            Some(pos) => (&token[..pos], token[pos..].trim_start_matches('-')),
            None => (token, ""),
        };
        let Ok(value) = num.parse::<f64>() else { continue };
        let next = tokens.get(i + 1).map(|s| s.trim_matches(|c: char| !c.is_alphanumeric())).unwrap_or("");
        let unit = if unit.is_empty() { next } else { unit };
        if matches!(unit, "s" | "sec" | "secs" | "second" | "seconds") { out.push(value); }
        else if matches!(unit, "min" | "mins" | "minute" | "minutes" | "m") { out.push(value * 60.0); }
    }
    out
}

fn percent(text: &str) -> Option<f64> {
    words(text).iter().find_map(|w| w.strip_suffix('%').and_then(|n| n.parse::<f64>().ok()))
}

fn factor(text: &str) -> Option<f64> {
    words(text).iter().find_map(|w| w.strip_suffix(['x', '×']).and_then(|n| n.parse::<f64>().ok()))
        .or_else(|| percent(text).map(|p| p / 100.0))
        // Spoken amounts: "half speed", "double", "twice as fast", "a quarter".
        .or_else(|| {
            let w = words(text);
            let any = |names: &[&str]| w.iter().any(|x| names.contains(&x.as_str()));
            if any(&["half"]) { Some(0.5) } else if any(&["quarter"]) { Some(0.25) } else if any(&["double", "twice", "2x"]) { Some(2.0) } else { None }
        })
}

fn clip_index(text: &str, count: usize) -> Option<usize> {
    let w = words(text);
    for (i, word) in w.iter().enumerate() {
        if word == "clip" || word == "scene" || word == "shot" || word == "cut" {
            if let Some(n) = w.get(i + 1).and_then(|n| n.parse::<usize>().ok()) { return n.checked_sub(1); }
        }
    }
    let ordinals = [("first", 0usize), ("second", 1), ("third", 2), ("fourth", 3), ("fifth", 4)];
    for (i, word) in w.iter().enumerate() {
        if matches!(w.get(i + 1).map(String::as_str), Some("clip" | "scene" | "shot" | "cut")) {
            if word == "last" { return count.checked_sub(1); }
            if let Some((_, n)) = ordinals.iter().find(|(o, _)| o == word) { return Some(*n); }
            for suffix in ["st", "nd", "rd", "th"] {
                if let Some(digits) = word.strip_suffix(suffix) {
                    if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
                        if let Some(n) = digits.parse::<usize>().ok().and_then(|n| n.checked_sub(1)) { return Some(n); }
                    }
                }
            }
        }
    }
    None
}

fn bulk(text: &str) -> bool { has(text, &["all clips", "every clip", "each clip", "all scenes", "every scene", "each scene", "all shots", "whole video", "everything"]) }

const STRONG: &[&str] = &["never", "always", "best", "worst", "love", "hate", "believe", "changed", "change", "everything",
    "nothing", "truth", "real", "biggest", "first", "only", "must", "need", "dream", "fear", "proud", "important",
    "secret", "honestly", "matters", "matter", "life", "world", "future", "because", "why", "every", "impossible",
    "incredible", "amazing", "will", "can't", "won't", "together", "power", "free", "win", "built", "started", "anyone"];
const FILLER: &[&str] = &["um", "uh", "erm", "hmm", "uhm", "ah", "er", "mm", "like", "you know", "so", "okay"];

/// How quotable a transcript line is, 0..~1.6.
pub fn quote_score(line: &Lyric) -> f64 {
    let text = line.text.to_lowercase();
    let w: Vec<&str> = text.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|s| !s.is_empty()).collect();
    if w.is_empty() { return 0.0; }
    let n = w.len() as f64;
    let length = (1.0 - (n - 14.0).abs() / 14.0).clamp(0.0, 1.0);
    let strong = w.iter().filter(|x| STRONG.contains(x)).count() as f64;
    let filler = w.iter().filter(|x| FILLER.contains(x)).count() as f64;
    let mut score = 0.45 * length + 0.35 * (strong * 0.3).min(1.0) - 0.08 * filler;
    if line.text.contains('!') { score += 0.15; }
    if matches!(w[0], "i" | "we" | "you" | "this" | "if" | "nobody" | "everyone" | "the") { score += 0.08; }
    if has(&text, &["thanks for having", "hi ", "hello", "welcome", "my name is", "nice to"]) { score -= 0.35; }
    let seconds = line.end - line.start;
    if !(1.2..=14.0).contains(&seconds) { score -= 0.25; }
    if let Some(c) = line.confidence { score += f64::from(c.min(100)) / 100.0 * 0.15; }
    score
}

// ───────────────────────────── Cut building ─────────────────────────────


/// Flattens the kept timeline ranges into one sequential track.
///
/// Each returned [`Seg`] covers one stretch of the original timeline that
/// plays continuously in the cut. A kept range that crosses a gap between
/// clips (or a dropped sliver) therefore yields several segments, so
/// captions after the gap land where their picture lands.
pub fn assemble(project: &Project, ranges: &[(f64, f64, String)]) -> (Vec<Clip>, Vec<Seg>) {
    let mut clips = Vec::new();
    let mut segs: Vec<Seg> = Vec::new();
    let mut at = 0.0;
    let starts: Vec<f64> = project.clip_starts().collect();
    // Every time the visible clip can change: each clip's start and end.
    let mut edges: Vec<f64> = project.clips.iter().zip(&starts)
        .flat_map(|(clip, &start)| [start, start + clip.duration()])
        .filter(|e| e.is_finite()).collect();
    edges.sort_by(f64::total_cmp);
    edges.dedup();
    let next_edge = |t: f64| edges.iter().copied().find(|&e| e > t + 1e-9);
    let duration = project.video_duration();
    for (a, b, label) in ranges {
        let (a, b) = (a.max(0.0), b.min(duration));
        if b - a < 0.08 { continue; }
        // Whether the last segment ends exactly where the next piece starts.
        let mut open = false;
        let mut t = a;
        while t < b - 0.04 {
            let Some((index, _)) = project.clip_at(t + 0.001) else {
                open = false;
                match next_edge(t) { Some(e) if e < b => { t = e; continue } _ => break }
            };
            let clip = &project.clips[index];
            let start = starts[index];
            let source = clip.source_start + (t - start).max(0.0) * clip.effective_speed();
            let mut end = (start + clip.duration()).min(b);
            // A clip that paints over this one mid-way ends the piece there.
            let mut probe = t;
            while let Some(edge) = next_edge(probe) {
                if edge >= end - 1e-9 { break; }
                if project.clip_at(edge + 0.001).map(|(i, _)| i) != Some(index) { end = edge; break; }
                probe = edge;
            }
            let mut piece = clip.clone();
            piece.source_start = source.max(clip.source_start);
            piece.source_end = (clip.source_start + (end - start) * clip.effective_speed()).min(clip.source_end);
            piece.timeline_start = None;
            piece.track = 0;
            piece.fade_in = 0.0;
            piece.fade_out = 0.0;
            piece.timeline_color = None;
            if piece.source_end - piece.source_start > 0.04 {
                let from = t.max(start);
                match segs.last_mut() {
                    Some(seg) if open && (seg.b - from).abs() < 1e-6 => seg.b = end,
                    _ => segs.push(Seg { a: from, b: end, at, label: label.clone() }),
                }
                open = true;
                at += piece.duration();
                clips.push(piece);
            } else {
                open = false;
            }
            t = end;
        }
    }
    (clips, segs)
}

/// Maps an original timeline time into the cut, if it is kept.
pub fn map_time(segs: &[Seg], t: f64) -> Option<f64> {
    segs.iter().find(|s| t >= s.a - 1e-6 && t <= s.b + 1e-6).map(|s| s.at + (t - s.a))
}

/// Moves captions into the cut: keeps the parts inside kept ranges.
pub fn remap_lines(lines: &[Lyric], segs: &[Seg]) -> Vec<Lyric> {
    let mut out = Vec::new();
    for seg in segs {
        for line in lines {
            let (a, b) = (line.start.max(seg.a), line.end.min(seg.b));
            if b - a < 0.12 { continue; }
            let mut copy = line.clone();
            copy.start = seg.at + (a - seg.a);
            copy.end = seg.at + (b - seg.a);
            copy.keyframes.clear();
            out.push(copy);
        }
    }
    out.sort_by(|x, y| x.start.total_cmp(&y.start));
    out
}

/// Short-form captions: up to four words a card, timed by characters.
pub fn chunk_lines(lines: &[Lyric]) -> Vec<Lyric> {
    let mut out = Vec::new();
    for line in lines {
        let w: Vec<&str> = line.text.split_whitespace().collect();
        if w.len() <= 4 { out.push(line.clone()); continue; }
        let groups: Vec<String> = w.chunks(if w.len() % 4 == 1 { 3 } else { 4 }).map(|g| g.join(" ")).collect();
        let total: usize = groups.iter().map(|g| g.chars().count().max(1)).sum();
        let mut t = line.start;
        for g in groups {
            let share = (line.end - line.start) * g.chars().count().max(1) as f64 / total as f64;
            let mut piece = line.clone();
            piece.text = g;
            piece.start = t;
            piece.end = (t + share).min(line.end);
            piece.keyframes.clear();
            t += share;
            out.push(piece);
        }
    }
    out
}

fn speech_ranges(lines: &[Lyric]) -> Vec<[f64; 2]> {
    lines.iter().filter(|l| l.end > l.start).map(|l| [l.start, l.end]).collect()
}

/// "Write down the lyrics from my song" asks for recorded words, even
/// before a source is loaded. Never let that request become songwriting.
pub fn recorded_lyrics(text: &str) -> bool {
    let words = words(text);
    let any = |terms: &[&str]| words.iter().any(|w| terms.contains(&w.as_str()));
    let phrase = words.join(" ");
    let source = any(&["music", "song", "track", "audio", "soundtrack", "vocals", "singing", "recording", "whisper"]);
    let words_requested = any(&["lyrics", "lyric", "words", "transcript", "subtitles", "captions"]);
    let creative = any(&["compose", "invent", "rewrite", "about", "inspired"])
        || has(&phrase, &["new lyrics", "original lyrics", "make up", "new song", "original song"]);
    let action = any(&["write", "generate", "extract", "create", "pull", "make", "get", "copy", "find", "give", "add", "type"]);
    source && !creative && !any(&["bigger", "smaller", "font", "bold", "italic", "style", "color", "colour", "louder", "quieter"])
        && !has(&phrase, &["don't ", "do not ", "never ", "instead of ", "without "])
        && (any(&["transcribe"]) || (words_requested && action &&
            (any(&["from", "in", "whisper"]) || has(&phrase, &["write down", "write out", "my song lyrics", "my music lyrics"]))))
}

/// Return a sequence of editing steps for a supported request.
pub fn plan(t: &str, project: &Project, playhead: f64) -> Option<(Vec<Step>, f64, String)> {
    if let Some(limit) = crate::reflow::requested(t) {
        return Some((vec![Step::ReflowLyrics(limit)],0.0,"shorter lyric lines".into()));
    }
    let mut steps = Vec::new();
    let ts = times(t);
    let count = project.clips.len();
    let vertical = has(t, &["vertical", "portrait", "9:16", "tiktok", "reels", "shorts", "story"]);
    let square = has(t, &["square", "1:1"]);
    let landscape = has(t, &["landscape", "16:9", "horizontal", "widescreen"]);
    let wants_captions = has(t, &["caption", "subtitle", "transcribe"]);
    let wants_duck = has(t, &["music", "song", "background"]) && has(t, &["under dialogue", "under the dialogue", "under voice", "under the voice", "under speech", "under the speech", "duck", "under talking", "while they talk", "when they talk", "under the interview"]);
    // A promo can mention captions, an interview source and backing
    // music in different clauses. Preserve the complete dialogue plan.
    let promo = has(t, &["promo", "highlight", "teaser", "trailer", "reel", "recap", "short version", "sizzle", "best moments", "-second", " second cut", "second edit"])
        && has(t, &["make", "create", "build", "cut", "turn", "edit"]);
    if promo {
        let seconds = ts.first().copied().filter(|s| (3.0..=600.0).contains(s)).unwrap_or(30.0);
        steps.push(Step::NeedMedia);
        steps.push(Step::Transcript { why: "to find quotes and dialogue" });
        steps.push(Step::FindQuote);
        steps.push(Step::PickMoments);
        steps.push(Step::AssembleCut);
        if vertical { steps.push(Step::Reframe { w: 1080, h: 1920 }); }
        else if square { steps.push(Step::Reframe { w: 1080, h: 1080 }); }
        if wants_captions { steps.push(Step::CaptionsFromTranscript { vertical }); }
        if wants_duck || has(t, &["lower the music", "lower music", "duck"]) { steps.push(Step::DuckUnderDialogue); }
        steps.push(Step::FitMusic);
        steps.push(Step::Review);
        let summary = format!("a {}-second{} promo", seconds.round(), if vertical { " vertical" } else { "" });
        return Some((steps, seconds, summary));
    }
    let has_music = project.song.is_some() || !project.audio_tracks.is_empty();
    let sung = has(t, &["music", "song", "track", "audio", "soundtrack", "vocals", "singing"]);
    let lyric_word = has(t, &["lyric", "transcribe", "transcript", "caption", "subtitle", "words", "whisper"]);
    let writing = has(t, &["write", "original", "about ", "make up", "compose", "invent", "new lyrics", "bigger", "smaller", "slanted", "tilted", "shrink", "enlarge", "thicker", "thinner", "outline", "glow", "shadow", "bold", "italic", "color", "colour", "font", "style", "volume", "quieter", "louder", "under dialogue", "duck", "lower the", "turn down", "turn up"]);
    let picked_audio = has_music && !writing && !wants_duck && crate::transcribe::mentions_audio_clip(project, t);
    let use_audio = picked_audio
        && words(t).iter().any(|w| matches!(w.as_str(), "use" | "pick" | "choose"))
        && !has(t, &["chroma", "key", "look", "grade", "effect", "fade", "speed", "mute", "unmute", "delete", "remove", "split", "trim", "cut", "beat", "reframe", "vertical", "square", "landscape", "zoom", "seek", "jump", "go to", "playhead"]);
    if !wants_duck && (recorded_lyrics(t) || use_audio || has_music && lyric_word && !writing
        && ((sung && has(t, &["lyric", "transcribe", "transcript", "words", "whisper", "caption", "subtitle"]))
            || picked_audio
            || (has(t, &["lyric"]) && has(t, &["generate", "get", "create", "extract", "pull", "grab", "add", "make", "from", "for"]))
            || (has(t, &["whisper"]) && has(t, &["use", "run", "try", "with"])))) {
        return Some((vec![Step::MusicLyrics], 0.0, "transcribe your music with Whisper".into()));
    }
    let mut summary = Vec::new();
    // Footage search
    if has(t, &["find", "search", "where does", "where do", "where did", "locate", "show me where", "jump to where"]) && has(t, &["say", "said", "says", "talk", "mention", "word", "find", "search", "about", "moment"]) {
        let topic = t.split_once(" about ").map(|(_, r)| r)
            .or_else(|| t.split_once(" says ").map(|(_, r)| r))
            .or_else(|| t.split_once(" say ").map(|(_, r)| r))
            .or_else(|| t.split_once(" said ").map(|(_, r)| r))
            .or_else(|| t.split_once(" mention ").map(|(_, r)| r))
            .or_else(|| t.split_once(" mentions ").map(|(_, r)| r))
            .or_else(|| t.split_once("find ").map(|(_, r)| r))
            .unwrap_or(t).trim_matches(|c: char| !c.is_alphanumeric() && c != ' ').to_owned();
        steps.push(Step::NeedMedia);
        steps.push(Step::Transcript { why: "to search what is said" });
        steps.push(Step::Search(topic.clone()));
        return Some((steps, 0.0, format!("find “{topic}”")));
    }
    if has(t, &["go to", "jump to", "seek to", "move playhead"]) && !ts.is_empty() {
        return Some((vec![Step::Seek(ts[0])], 0.0, format!("jump to {}", tc(ts[0]))));
    }
    // Timeline edits
    if has(t, &["filler", " ums", " um ", "uhs"]) && has(t, &["remove", "cut", "delete", "clean"]) {
        steps.push(Step::Filler); summary.push("remove filler words".to_owned());
    }
    if has(t, &["close gap", "close the gap", "remove gaps", "close gaps"]) { steps.push(Step::CloseGaps); summary.push("close gaps".into()); }
    let cut_verb = has(t, &["cut ", "remove ", "delete ", "trim ", "chop ", "drop ", "snip ", "lose ", "get rid of", "take off", "take out", "ditch "]);
    if cut_verb && ts.len() >= 2 && !has(t, &["clip "]) {
        let (a, b) = (ts[0].min(ts[1]), ts[0].max(ts[1]));
        steps.push(Step::RemoveRange(a, b)); summary.push(format!("cut {}–{}", tc(a), tc(b)));
    } else if cut_verb && ts.len() == 1 && has(t, &["first", "start", "beginning", "intro", "opening"]) {
        steps.push(Step::RemoveRange(0.0, ts[0])); summary.push(format!("trim the first {:.1} s", ts[0]));
    } else if cut_verb && ts.len() == 1 && has(t, &["last", "final", "end", "ending", "outro"]) {
        let end = project.video_duration();
        steps.push(Step::RemoveRange((end - ts[0]).max(0.0), end)); summary.push(format!("trim the last {:.1} s", ts[0]));
    }
    if has(t, &["blur"]) && has(t, &["motion", "move", "moving", "movement", "smooth", "smoother", "fast action"]) {
        let on = !has(t, &["remove", "turn off", "disable", "get rid", "without", "no ", "stop", "off", "take the", "take away"]);
        if on && has(t, &["stronger", "heavier", "heavy", "more blur", "a lot", "strong", "maximum", "max "]) {
            steps.push(Step::BlurLevel("high")); summary.push("stronger motion blur".into());
        } else if on && has(t, &["subtle", "lighter", "softer", "slight", "a little", "less blur", "light "]) {
            steps.push(Step::BlurLevel("low")); summary.push("lighter motion blur".into());
        } else {
            steps.push(Step::MotionBlur(on)); summary.push(if on { "motion blur on".into() } else { "motion blur off".into() });
        }
    }
    if has(t, &["split"]) || (has(t, &["cut at", "cut it at", "cut the video at", "cut right at"]) && !ts.is_empty() && !has(t, &["first", "last"])) {
        let at = if has(t, &["playhead", "here", "current"]) || ts.is_empty() { playhead } else { ts[0] };
        steps.push(Step::Split(at)); summary.push(format!("split at {}", tc(at)));
    }
    if has(t, &["delete clip", "remove clip", "delete the clip", "remove the clip", "delete scene", "remove scene", "get rid of clip", "get rid of the clip", "drop clip", "drop the clip", "ditch clip", "ditch the clip", "kill clip", "kill the clip", "lose clip", "lose the clip"]) {
        if let Some(i) = clip_index(t, count) { steps.push(Step::DeleteClip(i)); summary.push(format!("delete clip {}", i + 1)); }
    } else if has(t, &["delete ", "remove "]) && has(t, &["first clip", "second clip", "third clip", "fourth clip", "last clip", "first scene", "second scene", "first shot", "second shot"]) {
        if let Some(i) = clip_index(t, count) { steps.push(Step::DeleteClip(i)); summary.push(format!("delete clip {}", i + 1)); }
    }
    // "slow motion at 5 seconds": a slow stretch at a time, not a change to whole clips.
    let timed_slow = has(t, &["slow motion", "slow-mo", "slow mo", "slowmo", "slow down the part", "slow down the moment", "slow down the bit", "slow down the section", "slow the part", "slow the moment"])
        && !ts.is_empty() && !has(t, &["clip", "scene", "shot", "everything", "whole video"]);
    if timed_slow {
        steps.push(Step::SlowRange(ts[0], 0.5)); summary.push(format!("slow motion at {}", tc(ts[0])));
    }
    let has_factor = words(t).iter().any(|w| w.strip_suffix(['x', '×']).map_or(false, |n| n.parse::<f64>().is_ok()));
    if !timed_slow && ((has(t, &["bump", "run at", "play at", "play it at", "set it to", "set clip"]) && has_factor && has(t, &["clip", "scene", "shot", "video"])) || has(t, &["speed", "slow down", "faster", "slower", "go slower", "go faster", "quicker", "run faster", "run slower", "slow-mo", "slow mo", "as fast", "slow the", "slow clip", "slow it", "slow this", "make it slow", "twice as"]) && !has(t, &["timed speed"])) {
        let target = if bulk(t) { None } else { clip_index(t, count) };
        // "slow clip 3 to 0.5": a bare number right after "to"/"at" is the speed.
        let bare = { let w = words(t); (0..w.len()).find_map(|i| (w[i] == "to").then(|| w.get(i + 1).and_then(|n| n.parse::<f64>().ok()).filter(|n| (0.1..=8.0).contains(n)).filter(|_| !w.get(i + 2).is_some_and(|u| matches!(u.as_str(), "s" | "sec" | "secs" | "second" | "seconds" | "min" | "minute" | "minutes")))).flatten()) };
        let value = factor(t).or(bare).unwrap_or(if has(t, &["slow", "slower"]) { 0.75 } else { 1.25 });
        steps.push(Step::Speed(target, value.clamp(0.25, 2.0)));
        summary.push(format!("speed {value}×"));
    }
    if has(t, &["mute", "unmute", "silence", "sound off", "audio off", "no sound", "volume off", "shut off", "turn off the sound", "turn off the audio", "turn the sound off", "turn the audio off", "kill the sound", "kill the audio", "sound back", "audio back", "sound on", "audio on", "restore the sound", "restore the audio", "bring back the sound", "bring back the audio"]) && has(t, &["clip", "scene", "shot", "video"]) && (!has(t, &["music"]) || has(t,&["mute clip ", "mute the clip ", "mute video ", "mute the video "])) {
        let on = !(t.contains("unmute") || has(t, &["sound back", "audio back", "sound on", "audio on", "restore the sound", "restore the audio", "bring back the sound", "bring back the audio", "turn on the sound", "turn on the audio", "turn the sound on", "turn the audio on"]));
        let target = if bulk(t) { None } else { clip_index(t, count) };
        steps.push(Step::Mute(target, on)); summary.push(if on { "mute clip audio".into() } else { "unmute clip audio".into() });
    }
    if has(t, &["fade"]) && !has(t, &["music", "caption", "lyric", "text"]) {
        let secs = ts.first().copied().unwrap_or(0.5).clamp(0.0, 10.0);
        let (fin, fout) = (has(t, &["fade in", "fade-in", "fades"]) || !has(t, &["fade out", "fade-out"]),
            has(t, &["fade out", "fade-out", "fades"]) || !has(t, &["fade in", "fade-in"]));
        let target = if bulk(t) || clip_index(t, count).is_none() { None } else { clip_index(t, count) };
        steps.push(Step::Fades(target, if fin { secs } else { -1.0 }, if fout { secs } else { -1.0 }));
        summary.push("fades".into());
    }
    // Format and look
    if !promo && (vertical || square || landscape) && (has(t, &["make", "set", "change", "switch", "turn", "convert", "reframe", "format", "export", "it ", "video", "please", "plz", "version", "need", "want", "give me", "like a", "i would like"]) || t.split_whitespace().count() <= 3) {
        let (w, h) = if vertical { (1080, 1920) } else if square { (1080, 1080) } else { (1920, 1080) };
        steps.push(Step::Reframe { w, h }); summary.push(format!("{w}×{h}"));
    }
    if has(t, &["black and white", "black & white", "grayscale", "greyscale", "monochrome", "b&w"]) {
        let clip = if bulk(t) { None } else { clip_index(t, count) };
        let restore = has(t, &["undo", "revert", "reset", "cancel", "remove the", "get rid of the", "turn off the", "back to colo", "no more", "stop the"]);
        steps.push(Step::Grade { saturation: Some(if restore { 100.0 } else { 0.0 }), contrast: None, brightness: None, clip }); summary.push(if restore { "restore colour".into() } else if clip.is_some() { "black and white clip".into() } else { "black and white".into() });
    } else if has(t, &["contrast", "saturation", "brighter", "darker", "brightness", "more color", "more colour", "punchier", "desaturate", "washed out", "too dark", "too bright", "vibrant", "tone down", "less colorful", "less colourful", "muted colors", "muted colours", "colors pop", "colours pop", "pop more", "dull", "faded", "looks flat", "too flat", "flat"]) {
        let p = percent(t);
        let up = !has(t, &["less", "lower", "reduce", "decrease", "darker", "desaturate", "too bright", "tone down", "less colorful", "less colourful", "muted"]);
        let contrast = has(t, &["contrast", "punchier", "washed out", "faded", "looks flat", "too flat", "flat"]).then(|| p.unwrap_or(if up { 120.0 } else { 85.0 }));
        let saturation = has(t, &["saturation", "more color", "more colour", "punchier", "desaturate", "tone down", "less colorful", "less colourful", "muted colors", "muted colours", "vibrant", "colors pop", "colours pop", "pop more", "dull", "washed out"]).then(|| p.unwrap_or(if up { 125.0 } else { 75.0 }));
        let brightness = has(t, &["brighter", "darker", "brightness", "too dark", "too bright"]).then(|| if up { 12.0 } else { -12.0 });
        let clip = if bulk(t) { None } else { clip_index(t, count) };
        steps.push(Step::Grade { saturation, contrast, brightness, clip }); summary.push(if clip.is_some() { "color grade clip".into() } else { "color grade".into() });
    }
    // Captions
    let caption_target = has(t, &["caption", "subtitle", "lyric", "text"]);
    let mut style = StyleChange::default();
    if caption_target {
        if has(t, &["bigger", "larger", "increase", "enlarge", "huge", "grow", "make them big"]) { style.scale = Some(1.25); }
        if has(t, &["smaller", "decrease", "shrink", "tiny", "reduce the size", "less big"]) { style.scale = Some(0.8); }
        if has(t, &["not bold", "unbold", "no bold"]) { style.bold = Some(false); } else if has(t, &["bold"]) { style.bold = Some(true); }
        if has(t, &["not italic", "no italic"]) { style.italic = Some(false); } else if has(t, &["italic", "slanted", "slant", "tilted", "oblique"]) { style.italic = Some(true); }
        if has(t, &["uppercase", "all caps", "capital"]) { style.uppercase = Some(true); }
        if has(t, &["lowercase", "sentence case"]) { style.uppercase = Some(false); }
        for (name, hex) in [("yellow", "#FFD60A"), ("white", "#FFFFFF"), ("red", "#FF3B30"), ("blue", "#3A86FF"), ("green", "#34C759"),
            ("pink", "#FF5FA2"), ("orange", "#FF9F0A"), ("black", "#000000"), ("purple", "#AF52DE"), ("wine", "#6E263D")] {
            if t.contains(name) && !t.contains("black and white") { style.color = Some(hex.into()); }
        }
    }
    if style != StyleChange::default() { steps.push(Step::CaptionStyle(style)); summary.push("caption style".into()); }
    else if wants_captions && has(t, &["add", "generate", "create", "make", "transcribe", "auto"]) {
        if !project.clips.is_empty() || !has_music { steps.push(Step::NeedMedia); }
        steps.push(Step::Transcript { why: "to write the captions" });
        steps.push(Step::CaptionsFromTranscript { vertical: project.export_height > project.export_width });
        summary.push("add captions".into());
    }
    // Audio
    if wants_duck || (has(t, &["duck"]) && has(t, &["music"])) {
        steps.push(Step::NeedMedia);
        steps.push(Step::Transcript { why: "to find the dialogue" });
        steps.push(Step::DuckUnderDialogue);
        summary.push("lower music under dialogue".into());
    } else if has(t, &["music", "song", "background track","selected audio","selected track","this track"]) && has(t, &["volume", "lower", "quieter", "louder", "raise", "turn down", "turn up", "%", "music up", "music down", "up the music", "down the music", "turn it up", "turn it down"]) {
        let current = project.audio_tracks.first().map(|a| a.volume).unwrap_or(project.song_volume);
        let v = percent(t).map(|p| (p / 100.0) as f32)
            .unwrap_or(if has(t, &["louder", "raise", "turn up", "music up", "up the music", "turn it up"]) { (current * 1.3).min(2.0) } else { current * 0.6 });
        steps.push(Step::MusicVolume(v.clamp(0.0, 2.0))); summary.push(format!("music volume {:.0}%", v * 100.0));
    }
    // Research effects: looks, neon edges, impacts, velocity ramps, beat cuts, text effects.
    for (keys, look) in [(&["4k", "high contrast", "crisp"][..], "4K contrast"), (&["purple neon", "pink neon", "purple and pink", "neon grade", "neon look"][..], "Purple neon"),
        (&["teal and orange", "teal & orange", "teal orange", "orange and teal", "cinematic grade"][..], "Teal & orange"),
        (&["red and black", "red & black", "red black"][..], "Red & black"), (&["color pop", "colour pop", "keep only", "color isolation", "colour isolation", "one color"][..], "Color pop")] {
        if has(t, keys) && !has(t, &["text", "caption", "lyric"]) { steps.push(Step::Look(look)); summary.push(format!("{look} look")); break; }
    }
    let named_color = color_named(t);
    if has(t, &["neon edge", "neon outline", "glowing edges", "neon trace"]) {
        let rainbow = has(t, &["rainbow", "cycling", "color cycle", "colour cycle"]);
        let pulse = has(t, &["pulse", "on the beat", "on beat", "with the beat", "to the beat"]);
        if pulse { steps.push(Step::NeedBeats); }
        steps.push(Step::NeonEdges { color: named_color.map(|c| c.1), rainbow, pulse });
        summary.push(format!("{}{}neon edges{}", named_color.map(|c| format!("{} ", c.0)).unwrap_or_default(),
            if rainbow { "rainbow " } else { "" }, if pulse { " pulsing on the beat" } else { "" }));
    }
    if let Some((name, hex)) = named_color.filter(|_| has(t, &["keep only", "only the", "color pop", "colour pop", "isolate", "everything else gray", "everything else grey", "everything else black and white"])) {
        steps.retain(|s| !matches!(s, Step::Look("Color pop")));
        summary.retain(|s| s != "Color pop look");
        steps.push(Step::Isolate(hex)); summary.push(format!("keep only {name}"));
    }
    if has(t, &["remove the grade", "reset the grade", "clear the grade", "clean look", "remove the look", "reset the look", "no grade"]) {
        steps.push(Step::Look("Clean")); summary.push("clean grade".into());
    }
    let beaty = has(t, &["on the beat", "on every beat", "on beat", "each beat", "to the beat", "with the beat"]);
    let terms = words(t);
    let text_or_negation = terms.iter().any(|s| matches!(s.as_str(),
        "text"|"caption"|"captions"|"subtitle"|"subtitles"|"lyric"|"lyrics"|"line"|"lines"|"font"|
        "no"|"not"|"don't"|"dont"|"never"|"without"|"remove"|"undo"|"instead"));
    for (keys, name) in [(&["impact", "hit effect"][..], "Impact hit"), (&["flash"][..], "Flash"), (&["zoom punch", "punch zoom", "punch in", "zoom hit"][..], "Zoom punch"), (&["camera shake", "shake effect", "add shake", "screen shake"][..], "Shake")] {
        if has(t, keys) && !text_or_negation && (name != "Impact hit" || terms.iter().any(|w| w == "impact") || t.contains("hit effect")) {
            if beaty { steps.push(Step::NeedBeats); }
            steps.push(Step::Impact(name, beaty)); summary.push(format!("{}{}", name.to_lowercase(), if beaty { " on the beat" } else { "" }));
        }
    }
    if has(t, &["velocity", "speed ramp", "ramp the speed", "ramp it"]) {
        let at = ts.first().copied().unwrap_or(playhead);
        steps.push(Step::VelocityRamp(at)); summary.push(format!("velocity ramp at {}", tc(at)));
    }
    if has(t, &["beat sync", "beat-sync", "sync to the beat", "sync cuts", "cut on the beat", "cut to the beat", "cut on every beat", "cut on beat", "cuts to the beat", "cut every 2 beats", "cut every two beats", "snap cuts", "snap the cuts"]) {
        let kind = if has(t, &["snap"]) { 3 } else if has(t, &["2 beats", "two beats", "other beat"]) { 2 } else { 1 };
        if !project.clips.is_empty() { steps.push(Step::NeedBeats); }
        steps.push(Step::BeatCut(kind)); summary.push("beat-synced cuts".into());
    }
    let text_target = has(t, &["text", "caption", "lyric", "subtitle", "title", "words"]);
    for (keys, preset) in [(&["karaoke"][..], "Karaoke"), (&["glitch"][..], "Glitch"), (&["chrome", "metallic"][..], "Chrome"),
        (&["gradient"][..], "Gradient"), (&["video in text", "video inside", "footage inside", "through the letters", "hollow"][..], "Video in text"),
        (&["blur in", "blur-in"][..], "Blur in"), (&["scale pop", "pop in", "pop-in"][..], "Scale pop"), (&["typewriter", "type on", "type-on"][..], "Typewriter"),
        (&["word pop", "word by word", "each word"][..], "Word pop"), (&["3d", "drift"][..], "3D drift"), (&["neon text", "neon caption", "neon sign", "neon lyric", "glowing text"][..], "Neon sign")] {
        if has(t, keys) && (text_target || matches!(preset, "Karaoke" | "Typewriter" | "Video in text")) {
            steps.push(Step::TextFx(preset)); summary.push(format!("{} text", preset.to_lowercase()));
        }
    }
    if has(t, &["clear text effects", "remove text effects", "no text effects"]) { steps.push(Step::TextFx("Clear effects")); summary.push("clear text effects".into()); }
    if steps.is_empty() { return None; }
    steps.dedup();
    if steps.iter().filter(|s| matches!(s, Step::Transcript { .. })).count() > 1 {
        let mut seen = false;
        steps.retain(|s| if matches!(s, Step::Transcript { .. }) { !std::mem::replace(&mut seen, true) } else { true });
    }
    if steps.iter().filter(|s| **s == Step::NeedMedia).count() > 1 {
        let mut seen = false;
        steps.retain(|s| if *s == Step::NeedMedia { !std::mem::replace(&mut seen, true) } else { true });
    }
    if steps.len() > 1 { steps.push(Step::Review); }
    Some((steps, 0.0, summary.join(", ")))
}

/// Resolve factual questions about a numbered, named, selected, or current clip.
pub fn answer_clip_question(text: &str, project: &Project, playhead: f64, selected: Option<usize>) -> Option<String> {
    let text = text.trim().to_lowercase();
    let question = [
        "how long", "what ", "what's ", "where ", "when ", "which ", "is ", "does ", "has ",
        "tell me about ", "can you tell me ", "can you check ",
    ];
    if !question.iter().any(|start| text.starts_with(start)) { return None; }

    let query_words = words(&text);
    let numbered = query_words.windows(2).find_map(|pair| {
        if matches!(pair[0].as_str(), "clip" | "scene" | "shot") { pair[1].parse::<usize>().ok() } else { None }
    });
    let by_selection = has(&text, &["selected clip", "clip i selected", "selected video", "selected shot"]);
    let by_playhead = has(&text, &["current clip", "this clip", "clip at the playhead", "clip under the playhead",
        "clip under my playhead", "current shot", "this shot", "current scene", "this scene", "which clip is at",
        "which clip am i", "which clip is under"]);
    let index = if let Some(number) = numbered {
        match number.checked_sub(1).filter(|index| *index < project.clips.len()) {
            Some(index) => index,
            None => return Some(format!("Clip {number} is outside the timeline's {} clips.", project.clips.len())),
        }
    } else if let Some(index) = clip_index(&text, project.clips.len()) {
        index
    } else if by_selection {
        let Some(index) = selected.filter(|index| *index < project.clips.len()) else {
            return Some("Select a video clip on the timeline first.".into());
        };
        index
    } else if by_playhead {
        let Some((index, _)) = project.clip_at(playhead) else {
            return Some("There is no video clip at the playhead.".into());
        };
        index
    } else {
        let mut titles = project.clips.iter().enumerate().filter(|(_, clip)| {
            let name = clip.name.trim().to_lowercase();
            let file = clip.path.file_name().map(|name| name.to_string_lossy().to_lowercase());
            (!name.is_empty() && (text.contains(&format!("“{name}”")) || text.contains(&format!("\"{name}\""))))
                || file.as_deref().is_some_and(|name| !name.is_empty() && text.contains(name))
        });
        let (index, _) = titles.next()?;
        if titles.next().is_some() {
            return Some("Several clips share that name. Give me the clip number or select the clip on the timeline.".into());
        }
        index
    };

    let Some(clip) = project.clips.get(index) else {
        return Some(format!("Clip {} is outside the timeline's {} clips.", index + 1, project.clips.len()));
    };
    let name = if clip.name.trim().is_empty() {
        clip.path.file_name().map(|name| name.to_string_lossy()).unwrap_or_else(|| "Untitled clip".into())
    } else {
        std::borrow::Cow::Borrowed(clip.name.as_str())
    };
    let title = format!("Clip {} (“{name}”)", index + 1);
    let start = project.clip_starts().nth(index).unwrap_or(0.0);
    let length = clip.duration();
    let end = start + length;
    let audio = if !clip.has_audio { "has no source audio" }
        else if clip.muted { "has its audio muted" }
        else { "has source audio enabled" };

    Some(if has(&text, &["how long", "duration", "length", "runtime"]) {
        format!("{title} runs {:.2} s, from {} to {} on the timeline.", length, tc(start), tc(end))
    } else if has(&text, &["source range", "source in", "source out", "in point", "out point", "trimmed"]) {
        format!("{title} uses {} to {} of the source.", tc(clip.source_start), tc(clip.source_end))
    } else if has(&text, &["speed", "playing at"]) {
        format!("{title} plays at {:.2}× normal speed.", clip.effective_speed())
    } else if has(&text, &["muted", "audio", "sound"]) {
        format!("{title} {audio}.")
    } else if has(&text, &["resolution", "fps", "frame rate", "size", "format"]) {
        format!("{title} source is {}×{} at {:.3} fps.", clip.width, clip.height, clip.fps)
    } else if has(&text, &["fade", "fading"]) {
        format!("{title} has a {:.2} s fade in and a {:.2} s fade out.", clip.fade_in, clip.fade_out)
    } else if has(&text, &["where", "start", "end", "which track", "what track", "position"]) {
        format!("{title} is on V{}, from {} to {}.", clip.track.saturating_add(1), tc(start), tc(end))
    } else {
        format!("{title} is {:.2} s long on V{}, from {} to {}, at {:.2}× speed.", length,
            clip.track.saturating_add(1), tc(start), tc(end), clip.effective_speed())
    })
}

pub fn answer_project(t: &str, p: &Project, playhead: f64, selected_clip: Option<usize>) -> String {
    let dur = p.duration();
    let music = p.song.as_ref().and_then(|s| s.file_name()).map(|n| n.to_string_lossy().into_owned())
        .into_iter().chain(p.audio_tracks.iter().map(|a| a.name.clone())).collect::<Vec<_>>();
    if p.clips.is_empty() && p.lyrics.is_empty() && music.is_empty() {
        return "Your project is empty. Import media to start (File > Import media), or drop a video onto the editor.".into();
    }
    if has(t, &["how long", "duration", "length", "runtime"]) {
        return format!("Your edit runs {} ({:.1} s) with {} clip{}.", tc(dur), dur, p.clips.len(), if p.clips.len() == 1 { "" } else { "s" });
    }
    if has(t, &["resolution", "format", "aspect", "size", "frame rate", "fps", "vertical", "portrait"]) {
        let shape = if p.export_height > p.export_width { "vertical" } else if p.export_height == p.export_width { "square" } else { "landscape" };
        return format!("Output is {}×{} ({shape}) at {:.0} fps.", p.export_width, p.export_height, p.fps);
    }
    if has(t, &["caption", "lyric", "subtitle"]) {
        if p.lyrics.is_empty() { return "There are no captions yet. Ask me to “add captions” and I'll transcribe the dialogue.".into(); }
        let review = p.lyrics.iter().filter(|l| !l.reviewed && l.confidence.is_some_and(|c| c < 75)).count();
        return format!("{} caption line{}{}{}. Size {:.0} px{}.", p.lyrics.len(), if p.lyrics.len() == 1 { "" } else { "s" },
            if review > 0 { format!(", {review} need review") } else { String::new() },
            if p.lock_lyrics { ", locked" } else { "" }, p.style.size, if p.style.bold { ", bold" } else { "" });
    }
    if has(t, &["music", "song", "audio"]) {
        if music.is_empty() { return "No music yet. Use File > Add audio, then I can lower it under dialogue.".into(); }
        return format!("Music: {}. Ducking under dialogue is {}.", music.join(", "),
            if p.ducking.enabled { format!("on ({} ranges, {:.0}% level)", p.ducking.merged().len(), p.ducking.level * 100.0) } else { "off".into() });
    }
    if has(t, &["playhead", "where am i"]) {
        let clip = p.clip_at(playhead).map(|(i, _)| format!(" on clip {} ({})", i + 1, p.clips[i].name)).unwrap_or_default();
        return format!("The playhead is at {}{clip}.", tc(playhead));
    }
    if has(t, &["selected"]) {
        return selected_clip.and_then(|i| p.clips.get(i).map(|c| format!("Clip {} is selected: {} ({:.1} s).", i + 1, c.name, c.duration())))
            .unwrap_or_else(|| "Nothing is selected on the timeline.".into());
    }
    if has(t, &["clips", "how many"]) {
        let list = p.clips.iter().zip(p.clip_starts()).enumerate().take(8)
            .map(|(i, (c, s))| format!("{}. {} at {} ({:.1} s)", i + 1, c.name, tc(s), c.duration())).collect::<Vec<_>>().join("\n");
        return format!("{} clip{}:\n{list}", p.clips.len(), if p.clips.len() == 1 { "" } else { "s" });
    }
    format!("“{}”: {} clip{}, {} long, {}×{}, {} caption line{}, music: {}.", p.name, p.clips.len(),
        if p.clips.len() == 1 { "" } else { "s" }, tc(dur), p.export_width, p.export_height, p.lyrics.len(),
        if p.lyrics.len() == 1 { "" } else { "s" }, if music.is_empty() { "none".into() } else { music.join(", ") })
}

// ───────────────────────────── Editor side ─────────────────────────────


// ───────────────────────────── Intent ─────────────────────────────

#[derive(Debug, PartialEq)]
pub enum Intent {
    Greeting,
    Project(String),
    Plan(Vec<Step>, f64, String),
    Undo(bool),
    OffTopic,
    /// Open-ended: hand it to the language model.
    Llm,
    Refused(crate::safety::Concern),
}

pub const OFF_TOPIC: &str = "I can help with editing and tools in this app.";

fn project_question(t: &str) -> bool {
    let asks = [
        "how long", "how many", "what is", "what's", "whats", "which", "is ", "are ", "does ",
        "do i have", "tell me about", "summary", "summarize", "overview", "where is the playhead", "where am i",
    ].iter().any(|start| t.starts_with(start));
    asks && has(t, &["my project", "this project", "the project", "my video", "this video", "timeline", "my edit", "this edit",
        "clips", "duration", "length", "resolution", "format", "captions", "lyrics", "music", "song", "audio tracks",
        "playhead", "how long", "frame rate", "fps", "selected"])
}

/// Explicit dialogue searches can be phrased as questions. Avoid treating
/// requests to locate interface controls as transcript searches.
pub fn asks_for_speech(text: &str) -> bool {
    let t = text.to_lowercase();
    has(&t, &["where ", "find ", "locate ", "search "]) &&
        has(&t, &[" says ", " say ", " said ", " mentions ", " mention ", " talk about ", " talks about ", " talking about "])
}

/// Turns one request into an intent. Pure, so it is unit tested.
pub fn understand(text: &str, project: &Project, playhead: f64) -> Intent {
    // Common typos of the words the workers listen for.
    let t = text.trim().to_lowercase().split_whitespace().map(|word| match word {
        "clp" | "clpi" | "clipp" | "cilp" => "clip", "clps" => "clips", "vedio" | "vidoe" | "viedo" => "video",
        "captons" | "captoins" | "capions" | "cpations" => "captions", "speeed" | "sped" => "speed", "mutee" | "mut" => "mute",
        "contrst" | "contrats" => "contrast", "saturaton" | "satuation" => "saturation", "brigther" | "brighter" => "brighter", _ => word,
    }).collect::<Vec<_>>().join(" ");
    let w = words(&t);
    if w.is_empty() { return Intent::OffTopic; }
    if let Some(concern) = crate::safety::screen_request(text) { return Intent::Refused(concern); }
    let greeting = ["hi", "hello", "hey", "thanks", "thank", "yo", "bonjour", "salut", "merci"];
    if w.len() <= 3 && w.iter().all(|x| greeting.contains(&x.as_str()) || matches!(x.as_str(), "you" | "céline" | "celine" | "there")) {
        return Intent::Greeting;
    }
    if matches!(t.as_str(), "undo" | "undo that" | "undo it" | "revert" | "revert that") { return Intent::Undo(false); }
    if matches!(t.as_str(), "redo" | "redo that") { return Intent::Undo(true); }
    let question = t.ends_with('?') || has(&t, &["how do i", "how to", "how can i", "what does", "where is", "where do i", "where can i", "what is the", "explain", "help me with", "what can you do", "can you"]);
    if project_question(&t) && !has(&t, &["how do i", "how to", "how can i"]) { return Intent::Project(t); }
    // "can you transcribe the music?" is a request, not a question about abilities.
    if asks_for_speech(&t) {
        if let Some((steps, seconds, summary)) = plan(&t, project, playhead) {
            if matches!(steps.last(), Some(Step::Search(_))) { return Intent::Plan(steps, seconds, summary); }
        }
    }
    if !question || has(&t, &["can you", "can u", "could you", "would you", "will you"]) && !has(&t, &["what can you", "how can you"]) {
        if let Some((steps, seconds, summary)) = plan(&t, project, playhead) { return Intent::Plan(steps, seconds, summary); }
    }
    // Let Studio interpret unfamiliar wording with its configured model.
    Intent::Llm
}

// ───────────────────────────── Workers ─────────────────────────────

/// What the workers need from the machine they run on.
pub trait Tools {
    /// Whisper on the dialogue (the video's own sound).
    fn dialogue(&mut self, project: &Project) -> Result<Vec<Lyric>, String>;
    /// Whisper on the music: the song, or the first music track.
    fn music(&mut self, project: &Project) -> Result<Vec<Lyric>, String>;
    /// Beat times (seconds in the source file) of the music that plays.
    fn beats(&mut self, project: &Project) -> Result<Vec<f64>, String>;
    /// A short note shown while a long step runs.
    fn working(&mut self, _what: &str) {}
}

/// The result order is shared with Classic. Match more distinct query words
/// first, keeping the original transcript order for ties.
pub fn spoken_matches(transcript: &[Lyric], query: &str) -> Vec<usize> {
    let mut terms = words(query);
    terms.retain(|word| word.len() > 2 && !["the", "and", "they", "them", "that", "this", "where", "about"].contains(&word.as_str()));
    terms.sort();
    terms.dedup();
    let mut hits: Vec<_> = transcript.iter().enumerate().filter_map(|(index, line)| {
        let text = line.text.to_lowercase();
        let count = terms.iter().filter(|term| text.contains(term.as_str())).count();
        (count > 0).then_some((index, count))
    }).collect();
    hits.sort_by_key(|&(_, count)| std::cmp::Reverse(count));
    hits.into_iter().map(|(index, _)| index).collect()
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct SpokenMatch {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

/// The draft the workers build up, and what they found along the way.
#[derive(Clone)]
pub struct Run {
    pub draft: Project,
    pub transcript: Vec<Lyric>,
    pub segments: Vec<Seg>,
    pub seconds: f64,
    pub review: Vec<Check>,
    pub seek: Option<f64>,
    pub matches: Vec<SpokenMatch>,
    quote: Option<usize>,
    picks: Vec<usize>,
    vertical_requested: bool,
}

impl Run {
    pub fn new(project: &Project, seconds: f64) -> Self {
        Self {
            draft: project.clone(), transcript: Vec::new(), segments: Vec::new(), seconds,
            review: Vec::new(), seek: None, matches: Vec::new(), quote: None, picks: Vec::new(), vertical_requested: false,
        }
    }

    pub fn opening_quote(&self) -> Option<&Lyric> {
        self.quote.and_then(|i| self.transcript.get(i))
    }

    fn review_checks(&self) -> Vec<Check> {
        let opening = self.opening_quote()
            .zip(self.segments.first()).map(|(quote, first)| Opening {
                quote, first_source_range: [first.a, first.b],
            });
        let remapped;
        let speech = if self.segments.is_empty() {
            self.transcript.as_slice()
        } else {
            remapped = remap_lines(&self.transcript, &self.segments);
            remapped.as_slice()
        };
        celine_review::review(&self.draft, Context {
            target_seconds: (self.seconds > 0.0).then_some(self.seconds),
            opening,
            vertical: self.vertical_requested,
            speech: Some(speech),
        })
    }
}

fn clips_do(run: &mut Run, target: Option<usize>, change: impl Fn(&mut Clip)) -> Result<String, String> {
    let n = run.draft.clips.len();
    if n == 0 { return Err("there are no clips: import a video first".into()); }
    if let Some(i) = target.filter(|i| *i >= n) { return Err(format!("there is no clip {} (the timeline has {n})", i + 1)); }
    let indices: Vec<usize> = match target { Some(i) => vec![i], None => (0..n).collect() };
    for &i in &indices { change(&mut run.draft.clips[i]); }
    Ok(if indices.len() == 1 { format!("clip {}", indices[0] + 1) } else { format!("all {} clips", indices.len()) })
}

/// Runs one step on the draft. Ok is the line to show ("added 12 captions");
/// Err is why the step couldn't run, in plain words.
pub fn execute(step: &Step, run: &mut Run, playhead: f64, tools: &mut dyn Tools) -> Result<String, String> {
    match step {
        Step::ReflowLyrics(limit) => crate::reflow::apply(&mut run.draft, *limit),
        Step::NeedMedia => {
            if run.draft.clips.is_empty() { return Err("there is no footage on the timeline. Import a video first".into()); }
            let n = run.draft.clips.len();
            Ok(format!("found {n} clip{} on the timeline, {}", if n == 1 { "" } else { "s" }, tc(run.draft.video_duration())))
        }
        Step::MusicLyrics => {
            if run.draft.lock_lyrics { return Err("the captions are locked. Unlock the Lyrics track first".into()); }
            if run.draft.song.is_none() && run.draft.audio_tracks.is_empty() { return Err("there is no music on the timeline to transcribe. Add a song first".into()); }
            tools.working("Whisper is listening to your music");
            let lines = tools.music(&run.draft)?;
            if lines.is_empty() { return Err("Whisper didn't hear any words in the music (it may be instrumental)".into()); }
            let n = lines.len();
            run.draft.lyrics = lines.clone();
            run.draft.show_lyrics = true;
            run.transcript = lines;
            Ok(format!("wrote {n} timed lyric line{} from your music with Whisper", if n == 1 { "" } else { "s" }))
        }
        Step::Transcript { .. } => {
            let reuse = !run.draft.lyrics.is_empty() && run.draft.lyrics.iter().map(|l| l.text.split_whitespace().count()).sum::<usize>() >= 6;
            if reuse {
                run.transcript = run.draft.lyrics.clone();
                return Ok(format!("using the existing transcript: {} lines", run.transcript.len()));
            }
            let mut source = run.draft.clone();
            source.mix_game_audio = true;
            source.lyrics.clear();
            let sources = crate::transcribe::timeline_sources(&source);
            if sources.is_empty() {
                return Err("Whisper didn't hear any speech (no unmuted audio sources on the timeline)".into());
            }
            tools.working("Whisper is transcribing the timeline");
            run.transcript = crate::transcribe::merge_cues(tools.dialogue(&source)?);
            if run.transcript.is_empty() {
                let checked = sources.iter().map(|s| s.label.as_str()).collect::<Vec<_>>().join(", ");
                return Err(format!("Whisper didn't hear any speech (checked {checked})"));
            }
            Ok(format!("transcribed {} lines of dialogue with Whisper", run.transcript.len()))
        }
        Step::FindQuote => {
            let best = run.transcript.iter().enumerate()
                .filter(|(_, l)| l.end - l.start >= 0.8 && l.end - l.start <= run.seconds.max(4.0))
                .map(|(i, l)| (i, quote_score(l))).max_by(|a, b| a.1.total_cmp(&b.1));
            let (i, score) = best.ok_or("no usable quote in the transcript")?;
            run.quote = Some(i);
            let l = &run.transcript[i];
            Ok(format!("strongest quote: “{}” at {}–{} (score {:.2})", l.text.trim(), tc(l.start), tc(l.end), score))
        }
        Step::PickMoments => {
            let quote = run.quote.unwrap_or(0);
            let pad = 0.25;
            let q = run.transcript.get(quote).ok_or("no quote to build around")?;
            let mut used = (q.end - q.start) + pad;
            let mut ranked: Vec<(usize, f64)> = run.transcript.iter().enumerate().filter(|(i, _)| *i != quote).map(|(i, l)| (i, quote_score(l))).collect();
            ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
            let mut picks = Vec::new();
            for (i, _) in ranked {
                let l = &run.transcript[i];
                let len = l.end - l.start + pad;
                if used + len <= run.seconds + 0.05 { picks.push(i); used += len; }
            }
            picks.sort();
            run.picks = picks;
            Ok(format!("picked {} supporting moment{} ({:.1} s with the quote)", run.picks.len(), if run.picks.len() == 1 { "" } else { "s" }, used.min(run.seconds)))
        }
        Step::AssembleCut => {
            let quote = run.quote.ok_or("no quote to open with")?;
            let line = |l: &Lyric| (l.start - 0.1, l.end + 0.15);
            let mut ranges: Vec<(f64, f64, String)> = Vec::new();
            let (qa, qb) = line(&run.transcript[quote]);
            ranges.push((qa, qb, "opening quote".into()));
            for &i in &run.picks {
                let (a, b) = line(&run.transcript[i]);
                let multi = ranges.len() > 1;
                match ranges.last_mut() {
                    Some(last) if multi && a - last.1 < 0.5 => last.1 = b,
                    _ => ranges.push((a, b, "moment".into())),
                }
            }
            for r in ranges.iter_mut().skip(1) {
                if r.0 < qb && r.1 > qa { if r.0 < qa { r.1 = qa; } else { r.0 = qb; } }
            }
            ranges.retain(|r| r.1 - r.0 > 0.3);
            let before = run.draft.clone();
            let (clips, segs) = assemble(&before, &ranges);
            if clips.is_empty() { return Err("the cut came out empty: the chosen ranges are outside the video".into()); }
            run.draft.clips = clips;
            run.draft.lyrics = remap_lines(&before.lyrics, &segs);
            // A take split by a gap is still one take.
            let n = ranges.iter().filter(|r| segs.iter().any(|s| s.a >= r.0.max(0.0) - 1e-6 && s.b <= r.1 + 1e-6)).count();
            run.segments = segs;
            Ok(format!("built a {} cut from {n} takes, opening with the quote", tc(run.draft.video_duration())))
        }
        Step::Reframe { w, h } => {
            run.vertical_requested |= h > w;
            run.draft.export_width = *w;
            run.draft.export_height = *h;
            let zoom = run.draft.clips.first().map(|c| {
                let source = c.width.max(1) as f64 / c.height.max(1) as f64;
                let frame = *w as f64 / *h as f64;
                let ratio = if source > frame { source / frame } else { frame / source };
                (ratio * 100.0).clamp(100.0, 400.0).ceil()
            }).unwrap_or(100.0);
            run.draft.video_effects.zoom = zoom;
            Ok(format!("set {w}×{h} with a centered {zoom:.0}% reframe"))
        }
        Step::Format(w, h) => {
            run.vertical_requested |= h > w;
            (run.draft.export_width, run.draft.export_height) = (*w, *h);
            Ok(format!("set the output to {w}×{h}"))
        }
        Step::CaptionsFromTranscript { vertical } => {
            if run.draft.lock_lyrics { return Err("the captions are locked. Unlock the Lyrics track first".into()); }
            let lines = if run.segments.is_empty() { run.transcript.clone() } else { remap_lines(&run.transcript, &run.segments) };
            if lines.is_empty() { return Err("there is no dialogue to caption".into()); }
            let mut captions = chunk_lines(&lines);
            for c in &mut captions { c.confidence = None; c.reviewed = true; c.look = None; c.color = None; }
            run.draft.lyrics = captions;
            run.draft.show_lyrics = true;
            if *vertical || run.draft.export_height > run.draft.export_width {
                run.draft.style.size = run.draft.style.size.max(64.0);
                run.draft.style.bold = true;
                run.draft.style.text_position_pct = Some([50.0, 70.0]);
            }
            Ok(format!("wrote {} captions, up to four words each, timed to the dialogue", run.draft.lyrics.len()))
        }
        Step::DuckUnderDialogue => {
            let ranges = if !run.transcript.is_empty() {
                if run.segments.is_empty() { speech_ranges(&run.transcript) } else { speech_ranges(&remap_lines(&run.transcript, &run.segments)) }
            } else { speech_ranges(&run.draft.lyrics) };
            if ranges.is_empty() { return Err("there is no dialogue to duck under".into()); }
            run.draft.ducking.enabled = true;
            run.draft.ducking.level = 0.25;
            run.draft.ducking.ramp = 0.25;
            run.draft.ducking.ranges = ranges;
            run.draft.mix_game_audio = true;
            Ok(format!("lowered the music −12 dB under {} dialogue range{}", run.draft.ducking.merged().len(), if run.draft.ducking.merged().len() == 1 { "" } else { "s" }))
        }
        Step::FitMusic => {
            let length = run.draft.video_duration();
            if let Some(song) = run.draft.song.take() {
                let name = song.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Music".into());
                run.draft.audio_tracks.insert(0, AudioTrack { path: song, name, start: 0.0, source_start: 0.0, length,
                    media_duration: run.draft.song_duration.take(), volume: run.draft.song_volume.min(1.0), fade_out: 1.5, ..AudioTrack::default() });
            }
            for track in &mut run.draft.audio_tracks {
                if track.start >= length { track.muted = true; continue; }
                if track.length <= 0.0 || track.start + track.length > length { track.length = length - track.start; track.fade_out = track.fade_out.max(1.5); }
            }
            if run.draft.audio_tracks.is_empty() { return Ok("no music to fit".into()); }
            Ok(format!("trimmed the music to {} with a 1.5 s fade out", tc(length)))
        }
        Step::Review => {
            run.review = run.review_checks();
            Ok(celine_review::summary(&run.review))
        }
        Step::Search(q) => {
            let hits = spoken_matches(&run.transcript, q);
            run.matches = hits.iter().take(6).map(|&i| {
                let line = &run.transcript[i];
                SpokenMatch {
                    start: line.start, end: line.end, text: line.text.trim().to_owned(),
                }
            }).collect();
            run.seek = run.matches.first().map(|hit| hit.start);
            if hits.is_empty() { return Ok(format!("No spoken match for “{q}”. Try other words.")); }
            Ok(format!("Found {} match{} for “{q}”.", hits.len(), if hits.len() == 1 { "" } else { "es" }))
        }
        Step::RemoveRange(a, b) => {
            if run.draft.clips.iter().any(|c| c.timeline_start.is_some()) { return Err("can't ripple-cut a layered timeline. Use Cut on the timeline instead".into()); }
            let end = run.draft.video_duration();
            let (a, b) = (a.clamp(0.0, end), b.clamp(0.0, end));
            if b - a < 0.05 { return Err(format!("that range is outside the video (it runs {})", tc(end))); }
            let before = run.draft.clone();
            let (clips, segs) = assemble(&before, &[(0.0, a, "before".into()), (b, end, "after".into())]);
            run.draft.clips = clips;
            run.draft.lyrics = remap_lines(&before.lyrics, &segs);
            run.segments = segs;
            Ok(format!("cut {}–{} ({:.1} s) and closed the gap; captions after it move up", tc(a), tc(b), b - a))
        }
        Step::Filler => {
            let mut fillers: Vec<(f64, f64)> = run.draft.lyrics.iter().filter(|l| { let w = words(&l.text); !w.is_empty() && w.iter().all(|x| FILLER.contains(&x.as_str())) }).map(|l| (l.start, l.end)).collect();
            // Captions can be stored out of time order (rows, manual edits).
            fillers.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.total_cmp(&y.1)));
            if fillers.is_empty() { return Ok("no filler-only captions found. Generate captions in Word mode first for finer cleanup".into()); }
            let end = run.draft.video_duration();
            let mut keep = Vec::new();
            let mut t = 0.0;
            for &(a, b) in &fillers { if a > t { keep.push((t, a, "keep".to_owned())); } t = t.max(b); }
            if end > t { keep.push((t, end, "keep".into())); }
            let before = run.draft.clone();
            let (clips, segs) = assemble(&before, &keep);
            if clips.is_empty() { return Err("removing the filler would leave no video, so nothing was changed".into()); }
            run.draft.clips = clips;
            run.draft.lyrics = remap_lines(&before.lyrics, &segs);
            Ok(format!("removed {} filler moments", fillers.len()))
        }
        Step::Split(at) => {
            if !run.draft.split_at(*at) { return Err(format!("can't split at {}: no clip there, or too close to an edge", tc(*at))); }
            Ok(format!("split at {}", tc(*at)))
        }
        Step::Speed(target, value) => { let v = *value; let s = clips_do(run, *target, |c| c.speed = v)?; Ok(format!("set speed {value}× on {s}")) }
        Step::Mute(target, on) => { let on = *on; let s = clips_do(run, *target, |c| c.muted = on)?; Ok(format!("{} the sound of {s}", if on { "muted" } else { "unmuted" })) }
        Step::Fades(target, fin, fout) => {
            let (fin, fout) = (*fin, *fout);
            let s = clips_do(run, *target, |c| { let len = c.duration() / 2.0; if fin >= 0.0 { c.fade_in = fin.min(len); } if fout >= 0.0 { c.fade_out = fout.min(len); } })?;
            Ok(format!("added fades on {s}"))
        }
        Step::BlurLevel(level) => {
            run.draft.motion_blur = true;
            run.draft.motion_samples = if *level == "low" { 3 } else { 10 };
            Ok(format!("motion blur on, {level} strength"))
        }
        Step::SlowRange(at, speed) => {
            if !crate::slow::add_range(&mut run.draft, *at) { return Err(format!("there is no video at {} to slow down", tc(*at))); }
            if let Some(range) = run.draft.slows.iter_mut().find(|r| r.start <= *at && *at < r.end) { range.speed = *speed; }
            Ok(format!("slow motion {speed}× at {}", tc(*at)))
        }
        Step::MotionBlur(on) => {
            run.draft.motion_blur = *on;
            Ok(format!("motion blur {}", if *on { "on" } else { "off" }))
        }
        Step::DeleteClip(i) => {
            if *i >= run.draft.clips.len() { return Err(format!("there is no clip {} (the timeline has {})", i + 1, run.draft.clips.len())); }
            let name = run.draft.clips.remove(*i).name;
            Ok(format!("deleted clip {} ({name})", i + 1))
        }
        Step::Grade { saturation, contrast, brightness, clip: Some(i) } => {
            // One clip only: a time-ranged adjustment over that clip, so the rest of the timeline keeps its look.
            let starts: Vec<f64> = run.draft.clip_starts().collect();
            let (Some(&start), Some(c)) = (starts.get(*i), run.draft.clips.get(*i)) else { return Err("That clip does not exist.".into()); };
            let end = start + c.duration();
            let existing = run.draft.adjustments.iter().position(|a| (a.start - start).abs() < 1e-6 && (a.end - end).abs() < 1e-6 && a.shake == 0.0 && a.flash == 0.0 && a.punch == 0.0);
            let mut adj = existing.map(|n| run.draft.adjustments[n].clone()).unwrap_or(crate::effects::Adjustment { start, end, ..Default::default() });
            if let Some(v) = saturation { adj.saturation = v.clamp(0.0, 300.0); }
            if let Some(v) = contrast { adj.contrast = v.clamp(50.0, 200.0); }
            if let Some(v) = brightness { adj.brightness = (adj.brightness + v).clamp(-50.0, 50.0); }
            let (adj_saturation, adj_contrast) = (adj.saturation, adj.contrast);
            match existing { Some(n) => run.draft.adjustments[n] = adj, None => run.draft.adjustments.push(adj) }
            run.draft.show_adjustments = true;
            Ok(format!("graded clip {} only: saturation {:.0}%, contrast {:.0}%", i + 1, adj_saturation, adj_contrast))
        }
        Step::Grade { saturation, contrast, brightness, clip: None } => {
            let fx = &mut run.draft.video_effects;
            if let Some(v) = saturation { fx.saturation = v.clamp(0.0, 300.0); }
            if let Some(v) = contrast { fx.contrast = v.clamp(50.0, 200.0); }
            if let Some(v) = brightness { fx.brightness = (fx.brightness + v).clamp(-50.0, 50.0); }
            Ok(format!("set saturation {:.0}%, contrast {:.0}%, brightness {:+.0}", fx.saturation, fx.contrast, fx.brightness))
        }
        Step::CaptionStyle(change) => {
            if run.draft.lock_lyrics { return Err("the captions are locked".into()); }
            if run.draft.lyrics.is_empty() { return Err("there are no captions to restyle yet. Ask me to add captions first".into()); }
            let s = &mut run.draft.style;
            let mut parts = Vec::new();
            if let Some(k) = change.scale { s.size = (s.size * k).clamp(12.0, 200.0); parts.push(format!("size {:.0} px", s.size)); }
            if let Some(v) = change.bold { s.bold = v; parts.push(if v { "bold".into() } else { "regular weight".into() }); }
            if let Some(v) = change.italic { s.italic = v; parts.push(if v { "italic".into() } else { "upright".into() }); }
            if let Some(v) = change.uppercase { s.uppercase = v; parts.push(if v { "uppercase".into() } else { "sentence case".into() }); }
            if let Some(c) = &change.color { s.text_color = c.clone(); parts.push(format!("color {c}")); for l in &mut run.draft.lyrics { l.color = None; } }
            Ok(format!("captions: {}", parts.join(", ")))
        }
        Step::MusicVolume(v) => {
            if run.draft.song.is_none() && run.draft.audio_tracks.is_empty() { return Err("there is no music in the project".into()); }
            run.draft.song_volume = *v;
            for t in &mut run.draft.audio_tracks { t.volume = *v; }
            Ok(format!("music volume {:.0}%", v * 100.0))
        }
        Step::CloseGaps => {
            let gaps = run.draft.video_gaps();
            if gaps.is_empty() { return Ok("no video gaps to close".into()); }
            run.draft.close_gaps(&gaps, false);
            Ok(format!("closed {} gap{}", gaps.len(), if gaps.len() == 1 { "" } else { "s" }))
        }
        Step::Seek(t) => {
            if !t.is_finite() { return Err("Enter a valid time.".into()); }
            let at = t.clamp(0.0, run.draft.full_duration());
            run.seek = Some(at);
            Ok(format!("Moved the playhead to {}.", tc(at)))
        }
        Step::NeedBeats => {
            let have = crate::beats::timeline_beats(&run.draft).len();
            if have > 0 { return Ok(format!("found {have} beats on the timeline")); }
            let path = crate::beats::Source::active(&run.draft, None).map(|s| s.path.to_owned()).ok_or("there is no music to find beats in. Add a song first")?;
            tools.working("finding the beats in your music");
            let times = tools.beats(&run.draft)?;
            if times.is_empty() { return Err("I couldn't find a beat in that music".into()); }
            let n = times.len();
            run.draft.detected_beats.insert(path, times);
            Ok(format!("detected {n} beats in your music"))
        }
        Step::Look(name) => { run.draft.video_effects.apply_look(name); Ok(format!("applied the {name} look (the grade sliders stay editable)")) }
        Step::Isolate(hex) => {
            run.draft.video_effects.apply_look("Color pop");
            run.draft.video_effects.isolate_color = (*hex).into();
            Ok("kept one colour and grayed the rest".into())
        }
        Step::NeonEdges { color, rainbow, pulse } => {
            let beats = crate::beats::timeline_beats(&run.draft);
            let fx = &mut run.draft.video_effects;
            fx.edge_outline = true;
            if let Some(hex) = color { fx.neon_color = (*hex).into(); }
            if *rainbow { fx.neon_rainbow = true; }
            if *pulse && !beats.is_empty() { fx.neon_pulse = fx.neon_pulse.max(60.0); }
            Ok("added neon edges: wide, medium and core glow".into())
        }
        Step::Impact(name, on_beats) => {
            let beats = crate::beats::timeline_beats(&run.draft);
            let n = crate::effects::add_impacts(&mut run.draft, name, playhead, *on_beats, &beats);
            if n == 0 { return Err("nothing to place the impact on: move the playhead onto the video".into()); }
            Ok(format!("added {n} {} from {}", name.to_lowercase(), tc(playhead)))
        }
        Step::VelocityRamp(at) => {
            if !crate::slow::velocity_ramp(&mut run.draft, *at) { return Err("can't ramp here: there is no video at that time".into()); }
            Ok(format!("added a velocity ramp at {}: fast in, slow motion, fast out", tc(*at)))
        }
        Step::BeatCut(kind) => {
            if run.draft.clips.is_empty() {
                return Err("add a video clip before cutting on beats. Your audio will stay in place".into());
            }
            let n = match kind { 3 => crate::beats::snap_cuts_to_beats(&mut run.draft), k => crate::beats::cut_on_beats(&mut run.draft, *k as usize, 0.0) };
            if n == 0 { return Ok("the cuts already sit on the beat".into()); }
            Ok(format!("made {n} cut{} on the beat", if n == 1 { "" } else { "s" }))
        }
        Step::TextFx(name) => {
            if run.draft.lyrics.is_empty() && *name != "Clear effects" { return Err("there are no captions to style yet. Ask me to add captions first".into()); }
            run.draft.style.apply_text_fx(name);
            Ok(format!("applied the {} effect to all captions", name.to_lowercase()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_mute_and_music_volume_are_separate_targets() {
        let (steps,_,_)=plan("mute clip 1 and set the music volume to 40%", &with_music(),0.).unwrap();
        assert!(steps.contains(&Step::Mute(Some(0),true)));
        assert!(steps.contains(&Step::MusicVolume(0.4)));
    }

    #[test]
    fn unfamiliar_wording_reaches_the_model_after_direct_routes() {
        let p=with_music();
        for request in ["make it pop","more energy","make it hype","give it a moody look",
            "make it bigger","try another","undo the second one","a softer atmosphere please"] {
            assert_eq!(understand(request,&p,0.),Intent::Llm,"{request}");
        }
        assert_eq!(understand("hey",&p,0.),Intent::Greeting);
        assert_eq!(understand("undo",&p,0.),Intent::Undo(false));
        assert!(matches!(understand("split at 2s",&p,0.),Intent::Plan(..)));
    }

    fn with_music() -> Project {
        let mut p = Project::default();
        p.song = Some("song.mp3".into());
        p.clips.push(clip(10.0));
        p
    }

    fn clip(seconds: f64) -> Clip {
        Clip { path: "a.mp4".into(), name: "a.mp4".into(), source_start: 0.0, source_end: seconds, media_duration: Some(seconds), chroma_key: None, fps: 30.0, width: 1920, height: 1080, has_audio: true,
            timeline_start: None, track: 0, uid: 1, timeline_color: None, fade_in: 0.0, fade_out: 0.0, speed: 1.0, muted: false }
    }

    fn line(start: f64, end: f64, text: &str) -> Lyric {
        Lyric { start, end, text: text.into(), confidence: None, estimated: None, reviewed: false, color: None, keyframes: vec![], look: None, look_overrides: Default::default(), row: None }
    }

    #[test]
    fn music_lyrics_requests_run_whisper_instead_of_inventing_words() {
        let p = with_music();
        for ask in ["Write the lyrics from my music", "Write down the words in my song", "Can you write out the lyrics from my audio?", "can u generate lyrics from the timeline music", "can u transcribe the music audio", "use the whisper engine", "get the lyrics from my song"] {
            match understand(ask, &p, 0.0) {
                Intent::Plan(steps, _, _) => assert_eq!(steps, vec![Step::MusicLyrics], "{ask}"),
                other => panic!("{ask}: {other:?}"),
            }
        }
        let empty = Project::default();
        let Intent::Plan(steps, _, _) = understand("Write the lyrics from my music", &empty, 0.0) else {
            panic!("A missing source must not turn a transcription request into songwriting");
        };
        assert_eq!(steps, [Step::MusicLyrics]);
        let mut run = Run::new(&empty, 0.0);
        assert!(execute(&steps[0], &mut run, 0.0, &mut Fake).is_err());
        assert!(run.draft.lyrics.is_empty());
        assert!(!recorded_lyrics("write original lyrics inspired by my music"));
        assert!(!recorded_lyrics("write a song about music"));
        assert!(!recorded_lyrics("make the lyrics in my song bigger"));
        // Original songwriting still goes to the model.
        assert_eq!(understand("write original lyrics about the sea", &p, 0.0), Intent::Llm);
    }

    #[test]
    fn interview_captions_and_music_ducking_do_not_transcribe_the_song() {
        for p in [Project::default(), with_music()] {
            let request = "Make a 30-second vertical promo from this interview. Open with the strongest quote, add captions, and lower the music under dialogue.";
            let Intent::Plan(steps, seconds, _) = understand(request, &p, 0.0) else { panic!() };
            assert_eq!(seconds, 30.0);
            assert!(steps.contains(&Step::AssembleCut));
            assert!(steps.contains(&Step::DuckUnderDialogue));
            assert!(steps.contains(&Step::CaptionsFromTranscript { vertical: true }));
            assert!(!steps.contains(&Step::MusicLyrics));
        }
    }

    #[test]
    fn everyday_edits_plan_real_steps() {
        let p = with_music();
        assert!(matches!(understand("add captions to the video", &p, 0.0), Intent::Plan(..)));
        assert!(matches!(understand("cut on the beat", &p, 0.0), Intent::Plan(..)));
        assert!(matches!(understand("make it black and white", &p, 0.0), Intent::Plan(..)));
        assert!(matches!(understand("make the music quieter", &p, 0.0), Intent::Plan(..)));
    }

    struct Fake;
    impl Tools for Fake {
        fn dialogue(&mut self, _: &Project) -> Result<Vec<Lyric>, String> { Ok(vec![]) }
        fn music(&mut self, _: &Project) -> Result<Vec<Lyric>, String> {
            Ok(vec![line(1.0, 2.0, "hello world"), line(2.5, 4.0, "second line")])
        }
        fn beats(&mut self, _: &Project) -> Result<Vec<f64>, String> { Ok((1..20).map(|i| i as f64 * 0.5).collect()) }
    }

    #[test]
    fn speech_search_ranks_six_jump_targets_and_never_edits() {
        let mut p = with_music();
        p.lyrics = (0..8).map(|n| line(n as f64, n as f64 + 0.8,
            if n == 4 { "Deep blue ocean" } else { "Ocean" })).collect();
        for prompt in ["Find where they talk about blue ocean", "Show me where they mention blue ocean?",
            "Where do they say blue ocean?"] {
            let Intent::Plan(steps, seconds, _) = understand(prompt, &p, 0.0) else { panic!("{prompt}"); };
            let mut run = Run::new(&p, seconds);
            for step in &steps { execute(step, &mut run, 0.0, &mut Fake).unwrap(); }
            assert_eq!(run.seek, Some(4.0));
            assert_eq!(run.matches.len(), 6);
            assert_eq!(run.matches[1].start, 0.0);
            assert_eq!(run.matches[2].start, 1.0);
            assert_eq!(serde_json::to_value(&run.draft).unwrap(), serde_json::to_value(&p).unwrap());
            execute(&Step::Search("rainfall".into()), &mut run, 0.0, &mut Fake).unwrap();
            assert_eq!(run.seek, None);
            assert!(run.matches.is_empty());
        }
        assert!(!asks_for_speech("Show me where Find a spoken moment is"));
    }

    #[test]
    fn seek_returns_a_clamped_time_even_at_zero() {
        let mut run = Run::new(&with_music(), 0.0);
        for (request, expected) in [(15.0, 10.0), (2.3, 2.3), (-1.0, 0.0)] {
            execute(&Step::Seek(request), &mut run, 0.0, &mut Fake).unwrap();
            assert_eq!(run.seek, Some(expected));
        }
        assert!(execute(&Step::Seek(f64::NAN), &mut run, 0.0, &mut Fake).is_err());
    }

    #[test]
    fn music_lyrics_land_in_the_draft() {
        let p = with_music();
        let mut run = Run::new(&p, 0.0);
        let line = execute(&Step::MusicLyrics, &mut run, 0.0, &mut Fake).unwrap();
        assert!(line.contains("2 timed lyric lines"), "{line}");
        assert_eq!(run.draft.lyrics.len(), 2);
    }

    fn placed(seconds: f64, at: f64, track: u32, uid: u64) -> Clip {
        Clip { timeline_start: Some(at), track, uid, ..clip(seconds) }
    }

    #[test]
    fn assemble_keeps_captions_in_sync_across_gaps_and_overlaps() {
        // A kept range crossing a 3 s gap: captions after it move up with the picture.
        let mut p = Project::default();
        p.clips = vec![placed(2.0, 0.0, 0, 1), placed(2.0, 5.0, 0, 2)];
        let (clips, segs) = assemble(&p, &[(0.0, 7.0, "take".into())]);
        assert_eq!(clips.len(), 2);
        assert_eq!(segs.len(), 2);
        assert!((segs[1].a - 5.0).abs() < 1e-9 && (segs[1].at - 2.0).abs() < 1e-9);
        let moved = remap_lines(&[line(5.5, 6.5, "after the gap")], &segs);
        assert_eq!(moved.len(), 1);
        assert!((moved[0].start - 2.5).abs() < 1e-9 && (moved[0].end - 3.5).abs() < 1e-9);
        assert_eq!(map_time(&segs, 6.0).map(|t| (t * 1e6).round() / 1e6), Some(3.0));
        assert_eq!(map_time(&segs, 3.0), None);

        // A higher-priority clip starting mid-way through another takes over there.
        let mut p = Project::default();
        p.clips = vec![placed(4.0, 0.0, 1, 1), Clip { path: "b.mp4".into(), ..placed(1.0, 1.0, 0, 2) }];
        let (clips, segs) = assemble(&p, &[(0.0, 4.0, "take".into())]);
        let pieces: Vec<(&str, f64, f64)> = clips.iter()
            .map(|c| (c.path.to_str().unwrap(), c.source_start, c.source_end)).collect();
        assert_eq!(pieces.len(), 3, "{pieces:?}");
        assert_eq!(pieces[0].0, "a.mp4");
        assert_eq!(pieces[1].0, "b.mp4");
        assert_eq!(pieces[2].0, "a.mp4");
        assert!((pieces[0].2 - 1.0).abs() < 1e-9 && (pieces[2].1 - 2.0).abs() < 1e-9);
        assert_eq!(segs.len(), 1, "a seamless stretch stays one segment");
        let total: f64 = clips.iter().map(Clip::duration).sum();
        assert!((total - 4.0).abs() < 1e-9);

        // A plain sequential timeline is unchanged: one segment per range.
        let mut p = Project::default();
        p.clips = vec![clip(3.0), clip(3.0)];
        let (clips, segs) = assemble(&p, &[(0.5, 5.0, "take".into())]);
        assert_eq!(clips.len(), 2);
        assert_eq!(segs.len(), 1);
        assert!((segs[0].a - 0.5).abs() < 1e-9 && (segs[0].b - 5.0).abs() < 1e-9 && segs[0].at == 0.0);
    }

    #[test]
    fn filler_removal_sorts_fillers_and_never_empties_the_draft() {
        let mut p = Project::default();
        p.clips = vec![clip(10.0)];
        // Stored out of time order.
        p.lyrics = vec![line(3.0, 3.5, "um"), line(5.0, 6.0, "keep this line"), line(1.0, 1.5, "uh")];
        let mut run = Run::new(&p, 0.0);
        execute(&Step::Filler, &mut run, 0.0, &mut Fake).unwrap();
        assert!((run.draft.video_duration() - 9.0).abs() < 1e-6, "{}", run.draft.video_duration());
        let kept = run.draft.lyrics.iter().find(|l| l.text == "keep this line").unwrap();
        assert!((kept.start - 4.0).abs() < 1e-6);

        // Filler covering the whole video: refuse instead of wiping clips and lyrics.
        let mut p = Project::default();
        p.clips = vec![clip(10.0)];
        p.lyrics = vec![line(0.0, 10.0, "um uh")];
        let mut run = Run::new(&p, 0.0);
        assert!(execute(&Step::Filler, &mut run, 0.0, &mut Fake).is_err());
        assert_eq!(run.draft.clips.len(), 1);
        assert_eq!(run.draft.lyrics.len(), 1);
    }

    #[test]
    fn audio_only_beat_cuts_ask_for_video_before_scanning_or_proposing_changes() {
        let mut p = with_music();
        p.song_duration = Some(10.0);
        p.clips.clear();
        for request in ["cut on the beat", "cut every two beats", "snap cuts"] {
            let (steps, _, _) = plan(request, &p, 0.0).unwrap();
            assert!(!steps.contains(&Step::NeedBeats));
            let cut = steps.iter().find(|s| matches!(s, Step::BeatCut(_))).unwrap();
            let mut run = Run::new(&p, 0.0);
            let message = execute(cut, &mut run, 0.0, &mut Fake).unwrap_err();
            assert!(message.contains("add a video clip"), "{message}");
            assert_eq!(serde_json::to_vec(&run.draft).unwrap(), serde_json::to_vec(&p).unwrap());
        }
    }

    #[test]
    fn beat_cuts_detect_beats_first() {
        let p = with_music();
        let mut run = Run::new(&p, 0.0);
        execute(&Step::NeedBeats, &mut run, 0.0, &mut Fake).unwrap();
        assert!(!run.draft.detected_beats.is_empty());
        execute(&Step::BeatCut(1), &mut run, 0.0, &mut Fake).unwrap();
        assert!(run.draft.clips.len() > 1);
    }
}

#[cfg(test)]
mod request_tests {
    use super::*;

    fn project() -> Project {
        let mut p = Project::default();
        p.song = Some("song.mp3".into());
        p.song_duration = Some(60.0);
        p.clips.push(Clip { path: "a.mp4".into(), name: "a.mp4".into(), source_start: 0.0, source_end: 20.0, media_duration: Some(20.0), chroma_key: None, fps: 30.0, width: 1920, height: 1080, has_audio: true,
            timeline_start: None, track: 0, uid: 1, timeline_color: None, fade_in: 0.0, fade_out: 0.0, speed: 1.0, muted: false });
        p.lyrics.push(Lyric { start: 1.0, end: 3.0, text: "line".into(), confidence: None, estimated: None, reviewed: false, color: None, keyframes: vec![], look: None, look_overrides: Default::default(), row: None });
        p
    }

    #[test]
    fn lyric_impact_never_adds_a_video_hit() {
        let mut p=project();
        let line=&mut p.lyrics[0];
        line.text="Keep these original words, café and all!".into();
        line.color=Some("#112233".into());
        for ask in ["can u make it impact the lines are too long","not that impact lyric impact i want it to be shorter each line","Can u make these captions shorter?"] {
            let Intent::Plan(steps,_,_)=understand(ask,&p,0.0) else {panic!("{ask}")};
            assert_eq!(steps,[Step::ReflowLyrics(3)]);
            let mut run=Run::new(&p,0.0);
            execute(&steps[0],&mut run,0.0,&mut Quiet).unwrap();
            let cues=&run.draft.lyrics;
            assert_eq!(cues.len(),3);
            assert_eq!(cues.first().unwrap().start,1.0);
            assert_eq!(cues.last().unwrap().end,3.0);
            assert!(cues.windows(2).all(|pair|pair[0].end==pair[1].start));
            assert!(cues.iter().all(|l|l.color==p.lyrics[0].color && l.text.split_whitespace().count()<=3));
            assert_eq!(cues.iter().map(|l|l.text.as_str()).collect::<Vec<_>>().join(" "),p.lyrics[0].text);
            assert_eq!(p.lyrics.len(),1);
        }
        for ask in ["not that impact","don't add an impact","remove impact","impactful colors","impact font on lyrics","don't shorten my lyrics"] {
            if let Intent::Plan(steps,_,_)=understand(ask,&p,0.0) {
                assert!(!steps.iter().any(|s|matches!(s,Step::Impact(..)|Step::ReflowLyrics(_))),"{ask}");
            }
        }
        assert!(matches!(understand("add an impact hit",&p,0.0),Intent::Plan(s,_,_) if s.contains(&Step::Impact("Impact hit",false))));
    }

    #[test]
    fn validated_lyric_tool_rejects_invalid_or_lossy_changes() {
        let mut p=project();
        p.lyrics[0].text="one two three four five six".into();
        let draft:crate::assistant::Draft=serde_json::from_str(r#"{"title":"Pairs","edits":[{"kind":"reflow_lyrics","max_words":2}]}"#).unwrap();
        let (changed,_)=draft.preview(&p).unwrap();
        assert_eq!(changed.lyrics.len(),3);
        assert_eq!(changed.lyrics[1].text,"three four");
        assert!(crate::reflow::apply(&mut p,0).is_err());
        assert!(crate::reflow::apply(&mut p,9).is_err());
        p.lock_lyrics=true;
        assert!(draft.preview(&p).is_err());
        p.lock_lyrics=false;
        p.lyrics[0].keyframes.push(Default::default());
        assert!(draft.preview(&p).is_err());
        p.lyrics[0].keyframes.clear();
        p.lyrics[0].end=1.01;
        assert!(draft.preview(&p).is_err());
        p.lyrics.clear();
        assert!(draft.preview(&p).is_err());
    }

    struct Quiet;
    impl Tools for Quiet {
        fn dialogue(&mut self, _: &Project) -> Result<Vec<Lyric>, String> { Err("no whisper".into()) }
        fn music(&mut self, _: &Project) -> Result<Vec<Lyric>, String> { Err("no whisper".into()) }
        fn beats(&mut self, _: &Project) -> Result<Vec<f64>, String> { Ok((1..40).map(|i| i as f64 * 0.5).collect()) }
    }

    /// Runs a whole request the way Studio does and returns the lines and the draft.
    fn run(ask: &str) -> (Vec<String>, Project, Option<String>) {
        let p = project();
        let Intent::Plan(steps, seconds, _) = understand(ask, &p, 5.0) else { panic!("{ask} wasn't planned") };
        let mut run = Run::new(&p, seconds);
        let mut lines = Vec::new();
        let mut err = None;
        for step in &steps {
            match execute(step, &mut run, 5.0, &mut Quiet) { Ok(l) => lines.push(l), Err(e) => { err = Some(e); break; } }
        }
        (lines, run.draft, err)
    }

    #[test]
    fn cut_to_the_beat() {
        let (lines, draft, err) = run("cut to the beat");
        assert!(err.is_none(), "{err:?}");
        assert!(draft.clips.len() > 5, "{lines:?}");
    }
    #[test]
    fn change_the_look() {
        let (_, draft, err) = run("give it a teal and orange look");
        assert!(err.is_none());
        assert!(draft.video_effects.temperature != 0.0 || draft.video_effects.split_tone > 0.0 || draft.video_effects.saturation != 100.0);
        let (_, draft, _) = run("make it black and white");
        assert_eq!(draft.video_effects.saturation, 0.0);
    }
    #[test]
    fn grading_one_clip_leaves_the_rest_of_the_timeline_alone() {
        let mut p = project();
        let mut second = p.clips[0].clone();
        second.uid = 2;
        p.clips.push(second);
        let Intent::Plan(steps, seconds, _) = understand("make the first cut black and white", &p, 5.0) else { panic!("not planned") };
        let mut run = Run::new(&p, seconds);
        for step in &steps { execute(step, &mut run, 5.0, &mut Quiet).unwrap(); }
        let draft = run.draft;
        assert_eq!(draft.video_effects.saturation, p.video_effects.saturation, "the whole-project grade must not change");
        let starts: Vec<f64> = draft.clip_starts().collect();
        let adj = draft.adjustments.iter().find(|a| a.saturation == 0.0).expect("a range grade for the first clip");
        assert!((adj.start - starts[0]).abs() < 1e-6);
        assert!((adj.end - starts[1]).abs() < 1e-6, "must stop exactly at the cut");
        // The whole-video wording still grades everything.
        let Intent::Plan(steps, seconds, _) = understand("make it black and white", &p, 5.0) else { panic!() };
        let mut run = Run::new(&p, seconds);
        for step in &steps { execute(step, &mut run, 5.0, &mut Quiet).unwrap(); }
        assert_eq!(run.draft.video_effects.saturation, 0.0);
    }
    #[test]
    fn restyle_captions_and_volume() {
        let (_, draft, err) = run("make the captions bold and bigger");
        assert!(err.is_none() && draft.style.bold);
        let (_, draft, err) = run("make the music quieter");
        assert!(err.is_none() && draft.song_volume < 1.0);
    }
    #[test]
    fn clip_edits() {
        let (_, draft, _) = run("speed up all clips 1.5x");
        assert_eq!(draft.clips[0].speed, 1.5);
        let (_, draft, _) = run("split at the playhead");
        assert_eq!(draft.clips.len(), 2);
        let (_, draft, _) = run("add a camera shake");
        assert_eq!(draft.adjustments.len(), 1);
    }
    #[test]
    fn missing_whisper_is_said_plainly() {
        let (_, _, err) = run("transcribe the music");
        assert_eq!(err.as_deref(), Some("no whisper"));
    }

    #[test]
    fn named_numbered_and_role_audio_requests_plan_music_lyrics() {
        let mut p = project();
        p.song = None;
        p.song_duration = None;
        p.audio_tracks = vec![
            AudioTrack { name: "circles.mp3".into(), path: "circles.mp3".into(), start: 0.0, length: 60.0, media_duration: Some(60.0), ..Default::default() },
            AudioTrack { name: "bart-crashout.mp3".into(), path: "bart-crashout.mp3".into(), start: 5.0, length: 8.0, media_duration: Some(8.0), ..Default::default() },
        ];
        for ask in [
            "transcribe the second audio",
            "transcribe audio 2",
            "transcribe 2nd audio",
            "use the music",
            "use the song",
            "use the voice",
            "transcribe the voice",
            "transcribe bart-crashout",
            "transcribe CRASHOUT",
            "use bart-crashout",
        ] {
            match understand(ask, &p, 0.0) {
                Intent::Plan(steps, _, _) => assert_eq!(steps, vec![Step::MusicLyrics], "{ask}"),
                other => panic!("{ask}: {other:?}"),
            }
        }
        // Songwriting and non-transcription requests must not be hijacked.
        assert_eq!(understand("write original lyrics about bart-crashout", &p, 0.0), Intent::Llm);
        assert!(matches!(understand("make the music quieter", &p, 0.0), Intent::Plan(s, _, _) if s.iter().any(|st| matches!(st, Step::MusicVolume(_)))));
        assert!(matches!(understand("use the music to cut on the beat", &p, 0.0), Intent::Plan(s, _, _) if s.iter().any(|st| matches!(st, Step::BeatCut(_)))));
        assert!(matches!(understand("add captions to the video", &p, 0.0), Intent::Plan(s, _, _) if s.iter().any(|st| matches!(st, Step::CaptionsFromTranscript { .. }))));
        // Video clip ordinals support 1st/2nd/3rd as well.
        assert_eq!(clip_index("mute the 2nd clip", 3), Some(1));
        assert_eq!(clip_index("delete 1st shot", 3), Some(0));
    }

    struct TimelineMock {
        cues_by_path: Vec<(String, Vec<Lyric>)>,
        video_cues: Vec<Lyric>,
        seen_sources: Vec<String>,
    }

    impl Tools for TimelineMock {
        fn dialogue(&mut self, project: &Project) -> Result<Vec<Lyric>, String> {
            let (_tx, rx) = std::sync::mpsc::channel();
            crate::transcribe::recognize_timeline_with(project, &rx, |src, _| match src {
                crate::transcribe::AudioSource::Timeline(_) => {
                    self.seen_sources.push("video audio".into());
                    Ok(self.video_cues.clone())
                }
                crate::transcribe::AudioSource::Track { clip, start, end } => {
                    let key = clip.path.to_string_lossy().into_owned();
                    self.seen_sources.push(key.clone());
                    let found = self
                        .cues_by_path
                        .iter()
                        .find(|(k, _)| *k == key)
                        .map(|(_, v)| v.clone())
                        .unwrap_or_default();
                    Ok(found
                        .into_iter()
                        .map(|mut l| {
                            l.start += start;
                            l.end = (start + l.end).min(end);
                            l
                        })
                        .filter(|l| l.end > l.start)
                        .collect())
                }
                crate::transcribe::AudioSource::File(_) => Ok(vec![]),
            })
        }
        fn music(&mut self, _: &Project) -> Result<Vec<Lyric>, String> { Ok(vec![]) }
        fn beats(&mut self, _: &Project) -> Result<Vec<f64>, String> { Ok(vec![]) }
    }

    fn cue(start: f64, end: f64, text: &str) -> Lyric {
        Lyric { start, end, text: text.into(), confidence: Some(90), estimated: None, reviewed: false, color: None, keyframes: vec![], look: None, look_overrides: Default::default(), row: None }
    }

    #[test]
    fn transcribe_timeline_includes_audio_clip_with_speechless_video() {
        let mut p = Project::default();
        p.clips.push(Clip {
            path: "gameplay.mp4".into(), name: "gameplay.mp4".into(),
            source_start: 0.0, source_end: 20.0, media_duration: Some(20.0),
            chroma_key: None, fps: 30.0, width: 1920, height: 1080, has_audio: true,
            timeline_start: None, track: 0, uid: 1, timeline_color: None,
            fade_in: 0.0, fade_out: 0.0, speed: 1.0, muted: false,
        });
        p.audio_tracks.push(AudioTrack {
            name: "voiceover.wav".into(), path: "voiceover.wav".into(),
            start: 4.0, source_start: 1.5, length: 8.0, media_duration: Some(20.0),
            speed: 1.25, muted: false, ..AudioTrack::default()
        });

        let Intent::Plan(steps, seconds, _) = understand("transcribe this timeline", &p, 0.0) else {
            panic!("expected timeline transcription plan");
        };
        assert!(steps.iter().any(|s| matches!(s, Step::Transcript { .. })));

        let mut run = Run::new(&p, seconds);
        let mut tools = TimelineMock {
            cues_by_path: vec![("voiceover.wav".into(), vec![cue(0.5, 2.5, "hello from voiceover")])],
            video_cues: vec![],
            seen_sources: vec![],
        };
        for step in &steps {
            execute(step, &mut run, 0.0, &mut tools).unwrap();
        }
        assert_eq!(tools.seen_sources, vec!["video audio", "voiceover.wav"]);
        assert_eq!(run.draft.lyrics.len(), 1);
        assert_eq!((run.draft.lyrics[0].start, run.draft.lyrics[0].end, run.draft.lyrics[0].text.as_str()), (4.5, 6.5, "hello from voiceover"));
    }

    #[test]
    fn transcribe_timeline_merges_two_audio_clips_in_time_order_without_duplicates() {
        let mut p = Project::default();
        p.audio_tracks = vec![
            AudioTrack {
                name: "second.wav".into(), path: "second.wav".into(),
                start: 10.0, length: 6.0, media_duration: Some(6.0), ..AudioTrack::default()
            },
            AudioTrack {
                name: "first.wav".into(), path: "first.wav".into(),
                start: 1.0, length: 12.0, media_duration: Some(12.0), ..AudioTrack::default()
            },
        ];

        let Intent::Plan(steps, seconds, _) = understand("transcribe this timeline", &p, 0.0) else {
            panic!("expected timeline transcription plan");
        };
        assert!(!steps.contains(&Step::NeedMedia));

        let mut run = Run::new(&p, seconds);
        let mut tools = TimelineMock {
            cues_by_path: vec![
                ("second.wav".into(), vec![
                    cue(0.5, 2.0, "shared phrase"),
                    cue(2.5, 4.0, "second clip line"),
                ]),
                ("first.wav".into(), vec![
                    cue(0.5, 2.0, "first clip line"),
                    cue(9.5, 11.0, "Shared phrase!"),
                ]),
            ],
            video_cues: vec![],
            seen_sources: vec![],
        };
        for step in &steps {
            execute(step, &mut run, 0.0, &mut tools).unwrap();
        }
        let items: Vec<(f64, &str)> = run.transcript.iter().map(|l| (l.start, l.text.as_str())).collect();
        assert_eq!(items, vec![(1.5, "first clip line"), (10.5, "Shared phrase!"), (12.5, "second clip line")]);
    }

    #[test]
    fn transcribe_timeline_skips_muted_clip_and_names_checked_sources_when_silent() {
        let mut p = Project::default();
        p.clips.push(Clip {
            path: "a.mp4".into(), name: "a.mp4".into(),
            source_start: 0.0, source_end: 10.0, media_duration: Some(10.0),
            chroma_key: None, fps: 30.0, width: 1920, height: 1080, has_audio: true,
            timeline_start: None, track: 0, uid: 1, timeline_color: None,
            fade_in: 0.0, fade_out: 0.0, speed: 1.0, muted: false,
        });
        p.audio_tracks = vec![
            AudioTrack {
                name: "muted-track.wav".into(), path: "muted-track.wav".into(),
                start: 0.0, length: 8.0, media_duration: Some(8.0), muted: true, ..AudioTrack::default()
            },
            AudioTrack {
                name: "narration.wav".into(), path: "narration.wav".into(),
                start: 2.0, length: 6.0, media_duration: Some(6.0), muted: false, ..AudioTrack::default()
            },
        ];

        // When silent, the error names the checked sources and excludes the muted clip.
        let mut run = Run::new(&p, 0.0);
        let mut silent = TimelineMock { cues_by_path: vec![], video_cues: vec![], seen_sources: vec![] };
        let err = execute(&Step::Transcript { why: "to write the captions" }, &mut run, 0.0, &mut silent).unwrap_err();
        assert!(err.contains("Whisper didn't hear any speech"), "{err}");
        assert!(err.contains("video audio"), "{err}");
        assert!(err.contains("narration.wav"), "{err}");
        assert!(!err.contains("muted-track.wav"), "{err}");
        assert_eq!(silent.seen_sources, vec!["video audio", "narration.wav"]);

        // When every source is muted, no Whisper call is made and the message explains why.
        p.clips[0].muted = true;
        p.audio_tracks[1].muted = true;
        let mut run_muted = Run::new(&p, 0.0);
        let mut never = TimelineMock { cues_by_path: vec![], video_cues: vec![], seen_sources: vec![] };
        let err_muted = execute(&Step::Transcript { why: "to write the captions" }, &mut run_muted, 0.0, &mut never).unwrap_err();
        assert!(err_muted.contains("Whisper didn't hear any speech"), "{err_muted}");
        assert!(never.seen_sources.is_empty());
    }
}
