//! Published lyrics, timed to the audio. The words come from the lyrics
//! database (LRCLIB); the timing comes from where Whisper heard them. Lines
//! Whisper missed take the published timestamp, shifted (and stretched, for
//! slowed or sped-up edits) to fit the lines it did hear, or failing that a
//! place between their neighbours. Nothing here needs a connection.
use crate::model::Lyric;
use crate::transcribe::Mode;

/// One published line, with its timestamp when the lyrics were synced.
#[derive(Clone, Debug, PartialEq)]
pub struct Line { pub at: Option<f64>, pub text: String }

/// What the sync was based on, for the review note.
#[derive(serde::Serialize, Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// Lines placed where Whisper heard their first word.
    pub heard: usize,
    /// Lines placed from the published timestamp, fitted to the audio.
    pub published: usize,
    /// Lines placed between their neighbours.
    pub estimated: usize,
    /// Published lines outside this audio (another part of the song).
    pub skipped: usize,
    /// Words placed where Whisper directly heard them.
    pub heard_words: usize,
    /// Words whose timing was interpolated or estimated.
    pub estimated_words: usize,
}

/// Published lines in order. Synced lyrics keep their timestamps (a line can
/// carry several, for a repeated chorus); plain lyrics have none.
pub fn parse(plain: Option<&str>, synced: Option<&str>) -> Vec<Line> {
    if let Some(synced) = synced.filter(|s| !s.trim().is_empty()) {
        let mut lines = Vec::new();
        for raw in synced.lines() {
            let mut rest = raw.trim();
            let mut times = Vec::new();
            while let Some(tag) = rest.strip_prefix('[') {
                let Some((stamp, after)) = tag.split_once(']') else { break };
                let Some(time) = stamp_seconds(stamp) else { break };
                times.push(time);
                rest = after.trim_start();
            }
            if rest.is_empty() || (times.is_empty() && rest.starts_with('[') && rest.ends_with(']')) { continue; }
            if times.is_empty() { lines.push(Line { at: None, text: rest.to_owned() }); }
            for at in times { lines.push(Line { at: Some(at), text: rest.to_owned() }); }
        }
        lines.sort_by(|a, b| a.at.unwrap_or(f64::MAX).total_cmp(&b.at.unwrap_or(f64::MAX)));
        if !lines.is_empty() { return lines; }
    }
    plain.unwrap_or_default().lines().map(str::trim)
        .filter(|l| !l.is_empty() && !(l.starts_with('[') && l.ends_with(']')))
        .map(|l| Line { at: None, text: l.to_owned() }).collect()
}

fn stamp_seconds(stamp: &str) -> Option<f64> {
    let (m, s) = stamp.split_once(':')?;
    let (m, s): (f64, f64) = (m.trim().parse().ok()?, s.trim().parse().ok()?);
    (m >= 0.0 && (0.0..60.0).contains(&s)).then_some(m * 60.0 + s)
}

fn normalize(word: &str) -> String {
    word.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

const PAIR_CACHE_LIMIT: usize = 65_536;
const TRACE_DIAG_ANCHOR: u8 = 0;
const TRACE_DIAG_SKIP: u8 = 1;
const TRACE_UP: u8 = 2;
const TRACE_LEFT: u8 = 3;

fn likeness_chars(a: &[char], b: &[char], row: &mut Vec<usize>) -> f64 {
    if a == b { return 1.0; }
    // Keep the shorter word as `b` so the scratch row and inner loop stay compact.
    let (a, b) = if a.len() < b.len() { (b, a) } else { (a, b) };
    row.clear();
    row.extend(0..=b.len());
    for (i, &ac) in a.iter().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, &bc) in b.iter().enumerate() {
            let keep = row[j + 1];
            row[j + 1] = (keep + 1).min(row[j] + 1).min(prev + usize::from(ac != bc));
            prev = keep;
        }
    }
    1.0 - row[b.len()] as f64 / a.len().max(b.len()).max(1) as f64
}

/// For each published word, the Whisper word it lines up with, when they
/// are close enough to trust. Skipping words on either side is allowed.
fn anchors(heard: &[String], published: &[String]) -> Vec<Option<usize>> {
    use std::collections::HashMap;
    let (n, m) = (heard.len(), published.len());
    let mut out = vec![None; m];
    if n == 0 || m == 0 { return out; }

    // Intern words once so character arrays are allocated per unique word rather than per pair.
    let mut vocab: HashMap<&str, u32> = HashMap::new();
    let mut vocab_chars: Vec<Vec<char>> = Vec::new();
    fn intern<'a>(vocab: &mut HashMap<&'a str, u32>, vocab_chars: &mut Vec<Vec<char>>, word: &'a str) -> u32 {
        if let Some(&id) = vocab.get(word) { return id; }
        let id = vocab_chars.len() as u32;
        vocab.insert(word, id);
        vocab_chars.push(word.chars().collect());
        id
    }
    let heard_ids: Vec<u32> = heard.iter().map(|w| intern(&mut vocab, &mut vocab_chars, w.as_str())).collect();
    let pub_ids: Vec<u32> = published.iter().map(|w| intern(&mut vocab, &mut vocab_chars, w.as_str())).collect();
    let unique = vocab_chars.len();

    // Cache pairwise substitution costs up to PAIR_CACHE_LIMIT unique pairs.
    let use_flat = unique.checked_mul(unique).is_some_and(|cells| cells <= PAIR_CACHE_LIMIT);
    let mut flat_cache = if use_flat { vec![f64::NAN; unique * unique] } else { Vec::new() };
    let mut map_cache: HashMap<u64, f64> = if use_flat { HashMap::new() } else { HashMap::with_capacity(1024) };
    let mut scratch: Vec<usize> = Vec::new();

    let mut sub = |hi: u32, pj: u32| -> f64 {
        if hi == pj { return 0.0; }
        let (lo, hi_id) = if hi < pj { (hi, pj) } else { (pj, hi) };
        if use_flat {
            let idx = lo as usize * unique + hi_id as usize;
            let cached = flat_cache[idx];
            if !cached.is_nan() { return cached; }
            let l = likeness_chars(&vocab_chars[lo as usize], &vocab_chars[hi_id as usize], &mut scratch);
            let s = if l >= 0.999 { 0.0 } else { (1.0 - l).max(0.3) };
            flat_cache[idx] = s;
            return s;
        }
        let key = ((lo as u64) << 32) | (hi_id as u64);
        if let Some(&cached) = map_cache.get(&key) { return cached; }
        let l = likeness_chars(&vocab_chars[lo as usize], &vocab_chars[hi_id as usize], &mut scratch);
        let s = if l >= 0.999 { 0.0 } else { (1.0 - l).max(0.3) };
        if map_cache.len() < PAIR_CACHE_LIMIT { map_cache.insert(key, s); }
        s
    };

    // Skips cost less than a poor match, so only real matches pair up.
    let skip = 0.6;
    let mut prev_row: Vec<f64> = (0..=m).map(|j| j as f64 * skip).collect();
    let mut curr_row = vec![0.0f64; m + 1];
    let mut trace = vec![0u8; n * m];

    for i in 1..=n {
        let hi = heard_ids[i - 1];
        curr_row[0] = i as f64 * skip;
        let row_offset = (i - 1) * m;
        for j in 1..=m {
            let s = sub(hi, pub_ids[j - 1]);
            let diag = prev_row[j - 1] + s;
            let up = prev_row[j] + skip;
            let left = curr_row[j - 1] + skip;
            let best = diag.min(up).min(left);
            curr_row[j] = best;
            trace[row_offset + j - 1] = if (best - diag).abs() < 1e-9 {
                if s <= 0.34 { TRACE_DIAG_ANCHOR } else { TRACE_DIAG_SKIP }
            } else if (best - up).abs() < 1e-9 {
                TRACE_UP
            } else {
                TRACE_LEFT
            };
        }
        std::mem::swap(&mut prev_row, &mut curr_row);
    }

    let (mut i, mut j) = (n, m);
    while i > 0 && j > 0 {
        match trace[(i - 1) * m + (j - 1)] {
            TRACE_DIAG_ANCHOR => { out[j - 1] = Some(i - 1); i -= 1; j -= 1; }
            TRACE_DIAG_SKIP => { i -= 1; j -= 1; }
            TRACE_UP => { i -= 1; }
            _ => { j -= 1; }
        }
    }
    out
}

/// Computes honest confidence (0..=95) and whether timing was estimated for a cue,
/// based on how many of its words were directly anchored to heard Whisper words.
fn cue_confidence(anchored: &[bool], line_how: u8, cue_starts_line: bool) -> (u8, bool) {
    let total = anchored.len().max(1);
    let heard = anchored.iter().filter(|&&a| a).count();
    let start_heard = anchored.first().copied().unwrap_or(false);
    if heard == total {
        return (95, false);
    }
    if heard == 0 {
        let conf = if line_how == 2 && cue_starts_line { 65 } else { 50 };
        return (conf, true);
    }
    let ratio = heard as f64 / total as f64;
    let base = if start_heard { 50.0 } else if line_how == 2 && cue_starts_line { 52.0 } else { 45.0 };
    let cap = if start_heard { 90.0 } else { 80.0 };
    let conf = (base + (cap - base) * ratio).round().clamp(50.0, 94.0) as u8;
    let estimated = !start_heard || heard * 2 < total;
    (conf, estimated)
}

/// Least-squares line through (published time, heard time) pairs, refitted
/// without outliers. One or two pairs give a plain shift.
fn fit(pairs: &[(f64, f64)]) -> Option<(f64, f64)> {
    let shift = |p: &[(f64, f64)]| {
        let mut d: Vec<f64> = p.iter().map(|(x, y)| y - x).collect();
        d.sort_by(f64::total_cmp);
        (1.0, d[d.len() / 2])
    };
    let line = |p: &[(f64, f64)]| -> (f64, f64) {
        if p.len() < 4 { return shift(p); }
        let n = p.len() as f64;
        let (mx, my) = (p.iter().map(|q| q.0).sum::<f64>() / n, p.iter().map(|q| q.1).sum::<f64>() / n);
        let (sxy, sxx) = p.iter().fold((0.0, 0.0), |(a, b), (x, y)| (a + (x - mx) * (y - my), b + (x - mx).powi(2)));
        if sxx < 1.0 { return shift(p); }
        let a = (sxy / sxx).clamp(0.5, 2.0);
        (a, my - a * mx)
    };
    if pairs.is_empty() { return None; }
    let (a, b) = shift(pairs);
    // Drop pairs far from the median shift first (a chorus matched to the
    // wrong repeat), then fit the rest.
    let near: Vec<_> = pairs.iter().copied().filter(|(x, y)| (y - (a * x + b)).abs() < 4.0).collect();
    let (a, b) = line(if near.len() >= 2 { &near } else { pairs });
    let close: Vec<_> = pairs.iter().copied().filter(|(x, y)| (y - (a * x + b)).abs() < 1.0).collect();
    Some(if close.len() >= 2 { line(&close) } else { (a, b) })
}

/// Places the published lines on the audio. `heard` are Whisper's words
/// (Word mode, no lead) in timeline seconds; `range` is the audio that was
/// transcribed. Fails when too little of the published text was heard to
/// trust that it is the same song.
pub fn sync(heard: &[Lyric], published: &[Line], range: (f64, f64), mode: Mode, lead: f64) -> Result<(Vec<Lyric>, Report), String> {
    let words: Vec<(usize, String)> = published.iter().enumerate()
        .flat_map(|(l, line)| line.text.split_whitespace().map(move |w| (l, w.to_owned()))).collect();
    let heard_words: Vec<&Lyric> = heard.iter().filter(|w| !normalize(&w.text).is_empty()).collect();
    let pn: Vec<String> = words.iter().map(|w| normalize(&w.1)).collect();
    let hn: Vec<String> = heard_words.iter().map(|w| normalize(&w.text)).collect();
    let link = anchors(&hn, &pn);
    let matched = link.iter().flatten().count();
    if matched < 6 || (matched as f64) < 0.25 * hn.len().min(pn.len()) as f64 {
        return Err("These published lyrics don't match what's heard in the audio. Pick another match, or use Whisper's own words.".into());
    }
    // Start of each word: heard, or None for now.
    let mut at: Vec<Option<f64>> = link.iter().map(|o| o.map(|i| heard_words[i].start)).collect();
    let first_word: Vec<usize> = {
        let mut f = vec![usize::MAX; published.len()];
        for (k, (l, _)) in words.iter().enumerate().rev() { f[*l] = k; }
        f
    };
    let line_words = |l: usize| -> std::ops::Range<usize> {
        let s = first_word[l];
        if s == usize::MAX { return 0..0; }
        s..(s..words.len()).find(|&k| words[k].0 != l).unwrap_or(words.len())
    };
    // Fit published timestamps to the audio, using lines whose first word was heard.
    let pairs: Vec<(f64, f64)> = (0..published.len()).filter_map(|l| {
        let r = line_words(l);
        Some((published[l].at?, at[*r.clone().next().as_ref()?]?))
    }).collect();
    let map = fit(&pairs);
    let mut report = Report::default();
    let mut starts: Vec<Option<f64>> = vec![None; published.len()];
    let mut how: Vec<u8> = vec![0; published.len()];
    for l in 0..published.len() {
        let r = line_words(l);
        if r.is_empty() { continue; }
        if let Some(t) = at[r.start] { starts[l] = Some(t); how[l] = 1; continue; }
        // A later word was heard: back off from it by a short word each.
        let later = r.clone().find_map(|k| at[k].map(|t| (k - r.start, t)));
        let mapped = published[l].at.zip(map).map(|(x, (a, b))| a * x + b);
        starts[l] = match (mapped, later) {
            (Some(m), Some((_, t))) if m <= t && t - m < 4.0 => Some(m),
            (_, Some((n, t))) => Some(t - 0.25 * n as f64),
            (Some(m), None) => Some(m),
            (None, None) => None,
        };
        how[l] = if starts[l].is_some() { 2 } else { 0 };
    }
    // Lines still unplaced sit between their placed neighbours, by word count.
    let mut l = 0;
    while l < published.len() {
        if starts[l].is_some() || line_words(l).is_empty() { l += 1; continue; }
        let before = (0..l).rev().find(|&p| starts[p].is_some());
        let after = (l + 1..published.len()).find(|&p| starts[p].is_some());
        let (Some(b), Some(a)) = (before, after) else { l += 1; continue };
        let span: Vec<usize> = (b..a).collect();
        let weight: Vec<f64> = span.iter().map(|&p| line_words(p).len().max(1) as f64).collect();
        let total: f64 = weight.iter().sum();
        let (t0, t1) = (starts[b].unwrap(), starts[a].unwrap());
        let mut acc = 0.0;
        for (i, &p) in span.iter().enumerate() {
            if p != b && starts[p].is_none() { starts[p] = Some(t0 + (t1 - t0) * acc / total); how[p] = 3; }
            acc += weight[i];
        }
        l = a;
    }
    // Keep lines in order and inside the audio.
    let mut last = f64::MIN;
    for l in 0..published.len() {
        let Some(s) = starts[l] else { continue };
        if s < range.0 - 0.5 || s >= range.1 - 0.05 || s < last + 0.05 && how[l] != 1 { starts[l] = None; continue; }
        starts[l] = Some(s.max(last + 0.05).max(range.0));
        last = starts[l].unwrap();
    }
    // Word times inside each line: heard words keep theirs, the rest spread out.
    let placed: Vec<usize> = (0..published.len()).filter(|&l| starts[l].is_some()).collect();
    let mut out = Vec::new();
    for (pi, &l) in placed.iter().enumerate() {
        let r = line_words(l);
        let start = starts[l].unwrap();
        let next = placed.get(pi + 1).map_or(range.1, |&n| starts[n].unwrap());
        let n = r.len() as f64;
        // A line's natural length: heard end of its last word, else ~0.45 s a word.
        let heard_end = r.clone().rev().find_map(|k| link[k].map(|i| heard_words[i].end)).filter(|e| *e > start);
        let end = heard_end.unwrap_or(start + 0.45 * n + 0.3).max(start + 0.3).min(next).min(range.1);
        for k in r.clone() {
            if at[k].is_some_and(|t| t < start || t > end) { at[k] = None; }
        }
        let anchored: Vec<bool> = r.clone().map(|k| at[k].is_some()).collect();
        let line_heard_words = anchored.iter().filter(|&&a| a).count();
        report.heard_words += line_heard_words;
        report.estimated_words += anchored.len() - line_heard_words;
        at[r.start] = Some(start);
        let mut times = Vec::with_capacity(r.len());
        for k in r.clone() {
            let t = at[k].unwrap_or_else(|| {
                let (p, tp) = (r.start..k).rev().find_map(|q| at[q].map(|t| (q, t))).unwrap();
                let (q, tq) = (k + 1..r.end).find_map(|q| at[q].map(|t| (q, t))).unwrap_or((r.end, end));
                tp + (tq - tp) * (k - p) as f64 / (q - p) as f64
            });
            times.push(t);
        }
        match how[l] { 1 => report.heard += 1, 2 => report.published += 1, _ => report.estimated += 1 }
        let group = match mode { Mode::Line => usize::MAX, Mode::Word => 1, Mode::Impact => 3 };
        let line_words: Vec<&str> = r.clone().map(|k| words[k].1.as_str()).collect();
        let mut i = 0;
        while i < line_words.len() {
            let mut j = i + 1;
            if group > 1 {
                let mut chars = line_words[i].chars().count();
                while j < line_words.len() && j - i < group && (group == usize::MAX || chars + 1 + line_words[j].chars().count() <= 22) {
                    chars += 1 + line_words[j].chars().count();
                    j += 1;
                }
            }
            let s = (times[i] - lead).max(range.0);
            let e = if j < line_words.len() { times[j] } else { end };
            let (conf, est) = cue_confidence(&anchored[i..j], how[l], i == 0);
            out.push(Lyric {
                start: (s * 1000.0).round() / 1000.0,
                end: (e.max(s + 0.1) * 1000.0).round() / 1000.0,
                text: line_words[i..j].join(" "),
                confidence: Some(conf), estimated: est.then_some(true), reviewed: false, color: None, keyframes: Vec::new(), look: None, look_overrides: Default::default(), row: None,
            });
            i = j;
        }
    }
    bound_cues(&mut out, range);
    report.skipped = published.iter().filter(|l| !l.text.trim().is_empty()).count() - placed.len();
    if out.is_empty() { return Err("None of the published lines fall inside this audio.".into()); }
    Ok((out, report))
}

/// Every cue ends by the next cue's start (after its lead) and by the end of
/// the audio, also after rounding to milliseconds. A cue with no room left
/// joins the next one instead of overlapping it.
fn bound_cues(out: &mut Vec<Lyric>, range: (f64, f64)) {
    let ms = |x: f64| (x * 1000.0).round() / 1000.0;
    let floor_ms = |x: f64| (x * 1000.0 + 1e-6).floor() / 1000.0;
    // Round the track start up, so no cue starts before a trimmed track does.
    let first = (range.0 * 1000.0 - 1e-6).ceil() / 1000.0;
    for cue in out.iter_mut() { cue.start = ms(cue.start).max(first); }
    out.sort_by(|a, b| a.start.total_cmp(&b.start));
    let audio_end = floor_ms(range.1);
    let mut i = 0;
    while i < out.len() {
        let limit = out.get(i + 1).map_or(audio_end, |next| next.start.min(audio_end));
        let end = floor_ms(out[i].end.max(out[i].start + 0.1).min(limit));
        if end - out[i].start >= 0.05 - 1e-9 { out[i].end = end; i += 1; continue; }
        if i + 1 < out.len() {
            let cue = out.remove(i);
            out[i].text = format!("{} {}", cue.text, out[i].text);
            out[i].start = cue.start;
            // The joined cue starts on the first one's time: keep the lower
            // confidence so an estimated start still shows as low confidence.
            out[i].confidence = match (cue.confidence, out[i].confidence) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
            if cue.estimated == Some(true) {
                out[i].estimated = Some(true);
            }
        } else if end > out[i].start {
            out[i].end = end;
            i += 1;
        } else {
            out.remove(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(words: &[(&str, f64)]) -> Vec<Lyric> {
        words.iter().map(|(w, t)| Lyric { start: *t, end: t + 0.3, text: (*w).into(), confidence: None, estimated: None, reviewed: false, color: None, keyframes: Vec::new(), look: None, look_overrides: Default::default(), row: None }).collect()
    }

    #[test]
    fn merged_cues_keep_the_lower_confidence() {
        let cue = |start: f64, end: f64, text: &str, confidence: u8, estimated: Option<bool>| Lyric { start, end, text: text.into(), confidence: Some(confidence), estimated, reviewed: false, color: None, keyframes: Vec::new(), look: None, look_overrides: Default::default(), row: None };
        let mut out = vec![cue(1.0, 1.4, "guessed", 50, Some(true)), cue(1.03, 1.5, "heard", 95, None)];
        bound_cues(&mut out, (0.0, 10.0));
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].text, "guessed heard");
        assert_eq!(out[0].confidence, Some(50));
        assert_eq!(out[0].estimated, Some(true));
    }

    #[test]
    fn cues_never_overlap_or_leave_the_audio_at_any_lead() {
        let names = ["one","two","three","four","five","six","seven","eight","nine","ten","eleven","twelve"];
        let words: Vec<(&str, f64)> = names.iter().enumerate().map(|(i, w)| (*w, 1.0 + 0.4 * i as f64)).collect();
        let lines = vec![Line { at: None, text: names[..6].join(" ") }, Line { at: None, text: names[6..].join(" ") }];
        for (label, mode) in [("line", Mode::Line), ("word", Mode::Word), ("impact", Mode::Impact)] {
            for lead in [0.0, 0.1, 0.3] {
                for range in [(0.0, 60.0), (0.0, 5.505), (1.0004, 60.0)] {
                    let (cues, _) = sync(&heard(&words), &lines, range, mode, lead).expect("this fixture should sync");
                    for pair in cues.windows(2) {
                        assert!(pair[0].end <= pair[1].start + 1e-9, "{} lead {lead}: {:?} overlaps {:?}", label, (pair[0].start, pair[0].end), (pair[1].start, pair[1].end));
                    }
                    for cue in &cues {
                        assert!(cue.end > cue.start && cue.start >= range.0 && cue.end <= range.1 + 1e-9, "{} lead {lead}: {:?}", label, (cue.start, cue.end));
                    }
                }
            }
        }
    }

    #[test]
    fn parses_synced_and_plain_lyrics() {
        let lines = parse(None, Some("[00:05.63] Yeah, baby\n[00:09.04]\n[01:02.50][00:12.84] Chorus line"));
        assert_eq!(lines, [
            Line { at: Some(5.63), text: "Yeah, baby".into() },
            Line { at: Some(12.84), text: "Chorus line".into() },
            Line { at: Some(62.5), text: "Chorus line".into() },
        ]);
        assert_eq!(parse(Some("One\n\n[Chorus]\nTwo"), None).iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["One", "Two"]);
    }

    #[test]
    fn heard_lines_keep_their_time_and_missed_ones_use_the_fitted_timestamp() {
        // The song starts 2 s into the timeline; Whisper missed the first line
        // and misheard one word in the third.
        let published = parse(None, Some("[00:05.00] yeah baby\n[00:10.00] if you know how to be my lover\n[00:15.00] maybe you can be my baby\n[00:20.00] hold me close under the covers"));
        let whisper = heard(&[("If", 12.1), ("you", 12.3), ("know", 12.5), ("how", 12.7), ("to", 12.9), ("be", 13.1), ("my", 13.3), ("love", 13.5),
            ("Baby", 17.0), ("you", 17.3), ("can", 17.5), ("be", 17.7), ("my", 17.9), ("baby", 18.1),
            ("hold", 22.05), ("me", 22.3), ("close", 22.5), ("under", 22.8), ("the", 23.0), ("covers", 23.2)]);
        let (cues, report) = sync(&whisper, &published, (0.0, 60.0), Mode::Line, 0.0).unwrap();
        let starts: Vec<_> = cues.iter().map(|c| (c.start, c.text.as_str())).collect();
        assert_eq!(starts[0].1, "yeah baby");
        assert!((starts[0].0 - 7.0).abs() < 0.2, "{starts:?}");
        assert_eq!(starts[1], (12.1, "if you know how to be my lover"));
        assert!((starts[2].0 - 17.0).abs() < 0.3, "{starts:?}");
        assert_eq!(starts[3], (22.05, "hold me close under the covers"));
        assert_eq!((report.heard, report.published), (2, 2));
    }

    #[test]
    fn a_different_song_is_refused() {
        let published = parse(Some("never gonna give you up\nnever gonna let you down"), None);
        let whisper = heard(&[("hello", 1.0), ("darkness", 1.4), ("my", 1.8), ("old", 2.0), ("friend", 2.3), ("again", 3.0), ("today", 3.5)]);
        assert!(sync(&whisper, &published, (0.0, 30.0), Mode::Line, 0.0).is_err());
    }

    #[test]
    fn plain_lyrics_fill_gaps_between_heard_lines_and_split_by_mode() {
        let published = parse(Some("one two three four\nfive six\nseven eight nine ten"), None);
        let whisper = heard(&[("one", 1.0), ("two", 1.5), ("three", 2.0), ("four", 2.5), ("seven", 7.0), ("eight", 7.5), ("nine", 8.0), ("ten", 8.5)]);
        let (cues, report) = sync(&whisper, &published, (0.0, 20.0), Mode::Word, 0.1).unwrap();
        assert_eq!(cues.len(), 10);
        assert_eq!((cues[0].start, cues[1].start), (0.9, 1.4));
        assert!(cues[4].start > 2.5 && cues[4].start < 7.0 && cues[4].text == "five");
        assert_eq!(report.estimated, 1);
        let (impact, _) = sync(&whisper, &published, (0.0, 20.0), Mode::Impact, 0.0).unwrap();
        assert_eq!(impact.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["one two three", "four", "five six", "seven eight nine", "ten"]);
    }

    #[test]
    fn lines_outside_the_audio_are_left_out() {
        let published = parse(None, Some("[00:05.00] alpha beta gamma\n[00:10.00] delta epsilon zeta\n[00:15.00] eta theta iota\n[01:30.00] kappa lambda mu"));
        let whisper = heard(&[("alpha", 5.0), ("beta", 5.3), ("gamma", 5.6), ("delta", 10.0), ("epsilon", 10.3), ("zeta", 10.6), ("eta", 15.0), ("theta", 15.3)]);
        let (cues, report) = sync(&whisper, &published, (0.0, 20.0), Mode::Line, 0.0).unwrap();
        assert_eq!(cues.len(), 3);
        assert_eq!(report.skipped, 1);
    }

    #[test]
    fn honest_confidence_reflects_heard_vs_estimated_words() {
        // Line 1: all 4 words heard -> 95%, not estimated.
        // Line 2: only 1 of 4 words heard (the first word!) -> low confidence (< 70%), marked estimated.
        // Line 3: 0 of 2 words heard (placed between neighbours) -> 50%, marked estimated.
        // Line 4: all 4 words heard -> 95%, not estimated.
        let published = parse(Some("alpha beta gamma delta\necho foxtrot golf hotel\nindia juliet\nkilo lima mike november"), None);
        let whisper = heard(&[
            ("alpha", 1.0), ("beta", 1.3), ("gamma", 1.6), ("delta", 1.9),
            ("echo", 3.0),
            ("kilo", 7.0), ("lima", 7.3), ("mike", 7.6), ("november", 7.9),
        ]);
        let (cues, report) = sync(&whisper, &published, (0.0, 20.0), Mode::Line, 0.0).unwrap();
        assert_eq!(cues.len(), 4);
        assert_eq!((cues[0].confidence, cues[0].estimated), (Some(95), None));
        assert!(cues[1].confidence.unwrap() < 70, "1/4 matched line should not be high confidence: {:?}", cues[1].confidence);
        assert_eq!(cues[1].estimated, Some(true));
        assert_eq!((cues[2].confidence, cues[2].estimated), (Some(50), Some(true)));
        assert_eq!((cues[3].confidence, cues[3].estimated), (Some(95), None));
        assert_eq!((report.heard_words, report.estimated_words), (9, 5));
    }

    // Kept reference implementation of the original algorithm for differential testing and benchmarking.
    fn likeness_ref(a: &str, b: &str) -> f64 {
        if a == b { return 1.0; }
        let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
        let mut row: Vec<usize> = (0..=b.len()).collect();
        for i in 1..=a.len() {
            let mut prev = row[0];
            row[0] = i;
            for j in 1..=b.len() {
                let keep = row[j];
                row[j] = (row[j] + 1).min(row[j - 1] + 1).min(prev + usize::from(a[i - 1] != b[j - 1]));
                prev = keep;
            }
        }
        1.0 - row[b.len()] as f64 / a.len().max(b.len()).max(1) as f64
    }

    fn anchors_ref(heard: &[String], published: &[String]) -> Vec<Option<usize>> {
        let (n, m) = (heard.len(), published.len());
        let mut out = vec![None; m];
        if n == 0 || m == 0 { return out; }
        let sub = |i: usize, j: usize| { let l = likeness_ref(&heard[i], &published[j]); if l >= 0.999 { 0.0 } else { (1.0 - l).max(0.3) } };
        let skip = 0.6;
        let mut cost = vec![vec![0.0f64; m + 1]; n + 1];
        for (i, row) in cost.iter_mut().enumerate() { row[0] = i as f64 * skip; }
        for j in 0..=m { cost[0][j] = j as f64 * skip; }
        for i in 1..=n {
            for j in 1..=m {
                cost[i][j] = (cost[i - 1][j - 1] + sub(i - 1, j - 1)).min(cost[i - 1][j] + skip).min(cost[i][j - 1] + skip);
            }
        }
        let (mut i, mut j) = (n, m);
        while i > 0 && j > 0 {
            let s = sub(i - 1, j - 1);
            if (cost[i][j] - (cost[i - 1][j - 1] + s)).abs() < 1e-9 {
                if s <= 0.34 { out[j - 1] = Some(i - 1); }
                i -= 1; j -= 1;
            } else if (cost[i][j] - (cost[i - 1][j] + skip)).abs() < 1e-9 { i -= 1; } else { j -= 1; }
        }
        out
    }

    #[test]
    fn fast_anchors_matches_reference_on_ties_repeats_and_mixed_scripts() {
        let s = |list: &[&str]| -> Vec<String> { list.iter().map(|w| (*w).to_owned()).collect() };
        let cases: Vec<(&str, Vec<String>, Vec<String>)> = vec![
            ("empty_left", s(&[]), s(&["one", "two"])),
            ("empty_right", s(&["one", "two"]), s(&[])),
            ("ties_equal_distance", s(&["cat", "bat", "hat", "mat", "sat"]), s(&["bat", "cat", "rat", "sat", "hat"])),
            ("ties_skip_vs_sub", s(&["ab", "cd", "ef", "gh", "ab", "cd"]), s(&["ac", "ce", "eg", "ab", "cd", "ef"])),
            ("repeated_chorus", s(&["la", "la", "yeah", "la", "la", "oh", "la", "la", "baby", "la"]), s(&["la", "yeah", "la", "la", "la", "oh", "la", "baby", "la", "la"])),
            ("mixed_scripts", s(&["夜に", "駆ける", "café", "naïve", "привет", "мир", "사랑해", "glow", "123", ""]),
                              s(&["夜に", "駈ける", "cafe", "naive", "привт", "мир", "사랑", "glows", "123", "extra"])),
        ];
        for (name, h, p) in cases {
            assert_eq!(anchors(&h, &p), anchors_ref(&h, &p), "mismatch on case {name}");
        }

        // Also exercise the HashMap cache fallback (> 256 unique words).
        let h_large: Vec<String> = (0..280).map(|i| format!("word{i:03}")).collect();
        let p_large: Vec<String> = (0..280).map(|i| if i % 7 == 0 { format!("wrod{i:03}") } else { format!("word{i:03}") }).collect();
        assert_eq!(anchors(&h_large, &p_large), anchors_ref(&h_large, &p_large), "mismatch on >256 unique words");
    }

    #[test]
    #[ignore]
    fn bench_anchors_before_and_after() {
        let vocab: Vec<String> = (0..180).map(|i| format!("lyric{i:03}word")).collect();
        for size in [200usize, 600, 1200] {
            let published: Vec<String> = (0..size).map(|i| vocab[(i * 37 + (i / 16) * 5) % vocab.len()].clone()).collect();
            let heard: Vec<String> = (0..size).map(|i| {
                let w = &published[(i + (i / 40)) % size];
                if i % 11 == 0 { format!("{w}s") } else { w.clone() }
            }).collect();

            let t0 = std::time::Instant::now();
            let expected = anchors_ref(&heard, &published);
            let ref_ms = t0.elapsed().as_secs_f64() * 1000.0;

            let t1 = std::time::Instant::now();
            let actual = anchors(&heard, &published);
            let fast_ms = t1.elapsed().as_secs_f64() * 1000.0;

            assert_eq!(actual, expected, "differential mismatch at {size} words");
            eprintln!("anchors({size}x{size}): ref={ref_ms:.1}ms fast={fast_ms:.1}ms speedup={:.2}x", ref_ms / fast_ms.max(0.001));
        }
    }
}
