//! Split existing lyrics into timed phrases without changing their words.
use crate::model::Project;

fn count(s: &str) -> Option<usize> {
    [
        "one", "two", "three", "four", "five", "six", "seven", "eight",
    ]
    .iter()
    .position(|&w| w == s)
    .map(|i| i + 1)
    .or_else(|| s.parse().ok())
}

pub(crate) fn explicit_limit(request: &str) -> Option<usize> {
    let w = crate::swarm::words(request);
    w.windows(2).find_map(|pair| {
        matches!(pair[1].as_str(), "word" | "words")
            .then(|| count(&pair[0]))
            .flatten()
    }).or_else(|| w.windows(3).any(|t| t == ["pairs", "of", "words"]).then_some(2))
}

#[test]
fn explicit_phrase_lengths() {
    assert_eq!(requested("Regroup my captions into pairs of words"), Some(2));
    assert_eq!(explicit_limit("four words per line"), Some(4));
    assert_eq!(explicit_limit("shorter lines"), None);
}

/// An explicit request to regroup existing text takes precedence over
/// "impact" in the video effects list. A question or a negation is not an edit.
pub fn requested(t: &str) -> Option<usize> {
    let w = crate::swarm::words(t);
    let has = |s: &str| w.iter().any(|v| v == s);
    let mentions = |list: &[&str]| list.iter().any(|s| has(s));
    let text = mentions(&[
        "lyrics",
        "lyric",
        "subtitles",
        "subtitle",
        "captions",
        "caption",
        "lines",
        "line",
    ]);
    if !text
        || crate::swarm::has(
            t,
            &[
                "timeline",
                "video clip",
                "audio track",
                "draw a line",
                "not the lines",
                "not the captions",
                "not the words",
            ],
        )
        || mentions(&[
            "transcribe",
            "whisper",
            "font",
            "duration",
            "seconds",
            "start",
            "end",
            "rewrite",
            "compose",
            "generate",
            "write",
            "selected",
        ])
        || matches!(
            w.first()?.as_str(),
            "where" | "why" | "what" | "how" | "which" | "explain"
        )
        || crate::swarm::has(
            t,
            &[
                "don't",
                "do not",
                "dont",
                "not shorter",
                "not shorten",
                "not split",
                "not impact",
                "no impact",
                "don't want",
                "without splitting",
                "remove impact",
                "not the lyrics",
                "not lyrics",
            ],
        )
        || w.windows(2).any(|a| {
            matches!(a[0].as_str(), "line" | "caption" | "lyric") && count(&a[1]).is_some()
        })
    {
        return None;
    }
    let limit = explicit_limit(t);
    let short = mentions(&["shorter", "shorten", "reflow", "regroup"])
        || crate::swarm::has(
            t,
            &[
                "too long",
                "fewer words",
                "short lines",
                "short phrases",
                "bite sized",
                "bite-sized",
            ],
        );
    let impact =
        has("impact") && !mentions(&["hit", "effect", "flash", "shake", "video", "zoom", "beat"]);
    if !short && !impact && limit.is_none() {
        return None;
    }
    Some(limit.unwrap_or(3))
}

pub fn apply(p: &mut Project, max_words: usize) -> Result<String, String> {
    if !(1..=8).contains(&max_words) {
        return Err("Choose between 1 and 8 words per line".into());
    }
    if p.lock_lyrics {
        return Err("Unlock the Lyrics track first".into());
    }
    if p.lyrics.is_empty() {
        return Err("Add or transcribe lyrics first, then ask me to shorten the lines".into());
    }
    let mut next = Vec::new();
    let mut changed = 0;
    for line in &p.lyrics {
        let words: Vec<_> = line.text.split_whitespace().collect();
        if words.len() <= max_words {
            next.push(line.clone());
            continue;
        }
        if !line.keyframes.is_empty() {
            return Err(
                "A long line has animation keyframes. I left the lyrics unchanged to preserve them"
                    .into(),
            );
        }
        let groups = words.len().div_ceil(max_words);
        let duration = line.end - line.start;
        let minimum = 0.05_f64.max(1.0 / p.fps.max(1.0));
        if !duration.is_finite() || duration < minimum * groups as f64 {
            return Err(
                "A line is too short in time to split safely. Extend its timing first".into(),
            );
        }
        if next.len() + groups > 50_000 {
            return Err("This would create too many lyric lines".into());
        }
        // Balance the groups to avoid single-word tails. Allocate at least
        // one frame per group, and share the rest by visible character count.
        let total: usize = words.iter().map(|w| w.chars().count()).sum();
        let mut from = 0;
        let mut start = line.start;
        let mut seen = 0;
        for i in 0..groups {
            let to = from + (words.len() - from).div_ceil(groups - i);
            let mut part = line.clone();
            part.text = words[from..to].join(" ");
            seen += words[from..to]
                .iter()
                .map(|w| w.chars().count())
                .sum::<usize>();
            part.start = start;
            part.end = if i + 1 == groups {
                line.end
            } else {
                line.start
                    + minimum * (i + 1) as f64
                    + (duration - minimum * groups as f64) * seen as f64 / total as f64
            };
            start = part.end;
            from = to;
            next.push(part);
        }
        changed += 1;
    }
    if changed == 0 {
        return Ok(format!("Every line already has at most {max_words} words"));
    }
    let before = p.lyrics.len();
    p.lyrics = next;
    Ok(format!("{before} → {} timed lines · {max_words} words max · original words and cue boundaries preserved",p.lyrics.len()))
}
