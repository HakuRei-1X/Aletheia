//! Read-only checks for Céline's project and draft review.
use crate::{
    items::Item,
    model::{Lyric, Project},
    srt::short_timecode,
};
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Check {
    pub name: &'static str,
    pub outcome: Outcome,
    pub detail: String,
    pub target: Option<Target>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Passed,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Target {
    Time {
        time: f64,
    },
    Item {
        item: Item,
        time: f64,
    },
    Control {
        page: &'static str,
        control: &'static str,
    },
}

#[derive(Default)]
pub struct Context<'a> {
    pub target_seconds: Option<f64>,
    pub opening: Option<Opening<'a>>,
    pub vertical: bool,
    /// The speech lines placed on the draft's timeline after any edit.
    pub speech: Option<&'a [Lyric]>,
}

pub struct Opening<'a> {
    pub quote: &'a Lyric,
    /// The first segment's range in the original timeline.
    pub first_source_range: [f64; 2],
}

fn check(
    name: &'static str,
    passed: bool,
    detail: impl Into<String>,
    target: Option<Target>,
) -> Check {
    Check {
        name,
        outcome: if passed {
            Outcome::Passed
        } else {
            Outcome::Failed
        },
        detail: detail.into(),
        target,
    }
}

pub fn review(project: &Project, context: Context<'_>) -> Vec<Check> {
    let mut checks = Vec::with_capacity(8);
    let video_end = project.video_duration();
    if let Some(seconds) = context
        .target_seconds
        .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
    {
        checks.push(check(
            "Cut length",
            video_end <= seconds + 2.5,
            format!(
                "The cut runs {}. Target {:.1} s.",
                short_timecode(video_end),
                seconds
            ),
            Some(Target::Time { time: 0.0 }),
        ));
    }

    if let Some(Opening {
        quote,
        first_source_range: [start, end],
    }) = context.opening
    {
        let quote_is_first = start <= quote.start + 0.2 && end >= quote.end - 0.2;
        let excerpt: String = quote.text.trim().chars().take(48).collect();
        let detail = if quote_is_first {
            format!("The cut opens with “{excerpt}”.")
        } else {
            format!("The opening doesn't include the full quote “{excerpt}”.")
        };
        checks.push(check(
            "Opening quote",
            quote_is_first,
            detail,
            Some(Target::Time {
                time: video_end.min(0.2),
            }),
        ));
    }

    if context.vertical {
        checks.push(check(
            "Vertical output",
            project.export_width > 0 && project.export_height > project.export_width,
            format!(
                "Output is {}×{}.",
                project.export_width, project.export_height
            ),
            Some(Target::Control {
                page: "Deliver",
                control: "Output",
            }),
        ));
    }

    if let Some(speech) = context.speech.filter(|speech| !speech.is_empty()) {
        let mut uncovered = speech.iter().filter(|line| {
            !project
                .lyrics
                .iter()
                .any(|caption| caption.start < line.end && caption.end > line.start)
        });
        let first_gap = uncovered.next();
        let missed = usize::from(first_gap.is_some()) + uncovered.count();
        let target = first_gap
            .map(|line| Target::Time {
                time: line.start.max(0.0),
            })
            .or_else(|| {
                project.lyrics.first().map(|line| Target::Item {
                    item: Item::Lyric(0),
                    time: line.start.max(0.0),
                })
            });
        checks.push(check(
            "Caption coverage",
            missed == 0,
            format!(
                "Captions cover {} of {} spoken lines.",
                speech.len() - missed,
                speech.len()
            ),
            target,
        ));
    }

    if !project.lyrics.is_empty() {
        // When there is a cut, captions should end with its footage. A project
        // without footage can still have audio, images, or captions to export.
        let end = if video_end > 0.0 {
            video_end
        } else {
            project.duration()
        };
        let mut late = project
            .lyrics
            .iter()
            .enumerate()
            .filter(|(_, line)| line.end > end + 0.05);
        let first = late.next();
        let count = usize::from(first.is_some()) + late.count();
        let detail = match count {
            0 => "No captions run past the end.".into(),
            1 => "One caption runs past the end.".into(),
            count => format!("{count} captions run past the end."),
        };
        checks.push(check(
            "Caption timing",
            count == 0,
            detail,
            first.map(|(index, line)| Target::Item {
                item: Item::Lyric(index),
                time: line.start.max(0.0),
            }),
        ));
    }

    if project.ducking.enabled {
        check_ducking(project, &mut checks);
    }

    let mut short = project
        .clips
        .iter()
        .zip(project.clip_starts())
        .enumerate()
        .filter(|(_, (clip, _))| clip.duration() < 0.3);
    let first = short.next();
    let count = usize::from(first.is_some()) + short.count();
    let detail = match count {
        0 => "No clips are shorter than 0.3 s.".into(),
        1 => "One clip is shorter than 0.3 s.".into(),
        count => format!("{count} clips are shorter than 0.3 s."),
    };
    checks.push(check(
        "Flash frames",
        count == 0,
        detail,
        first.map(|(index, (_, time))| Target::Item {
            item: Item::Clip(index),
            time,
        }),
    ));
    checks
}

fn check_ducking(project: &Project, checks: &mut Vec<Check>) {
    let duration = project.duration();
    let ranges = project
        .ducking
        .merged()
        .into_iter()
        .filter(|[start, end]| *start < duration && *end > 0.0)
        .count();
    let ducks = ranges > 0 && project.ducking.level < 1.0;
    let detail = if ranges == 0 {
        "Ducking has no dialogue ranges on the timeline.".into()
    } else if !ducks {
        "Music stays at full volume during dialogue.".into()
    } else if ranges == 1 {
        "Music dips under one dialogue range.".into()
    } else {
        format!("Music dips under {ranges} dialogue ranges.")
    };
    checks.push(check(
        "Music ducking",
        ducks,
        detail,
        Some(Target::Control {
            page: "Audio",
            control: "Music ducking",
        }),
    ));

    let music = project.music_enabled()
        && (project.song.is_some() && project.song_volume != 0.0
            || project.audio_tracks.iter().any(|track| {
                !track.muted && track.volume != 0.0 && track.range(duration).is_some()
            }));
    let dialogue = project.source_audio_enabled()
        && project
            .clips
            .iter()
            .zip(project.audible_intervals())
            .any(|(clip, spans)| clip.has_audio && !clip.muted && !spans.is_empty());
    let detail = if !music {
        "There is no audible music in the mix."
    } else if !dialogue {
        "The video dialogue is silent or excluded from the mix."
    } else {
        "Dialogue plays with the music."
    };
    checks.push(check(
        "Dialogue and music",
        music && dialogue,
        detail,
        Some(Target::Control {
            page: "Audio",
            control: "Project audio mix",
        }),
    ));
}

pub fn summary(checks: &[Check]) -> String {
    let passed = checks
        .iter()
        .filter(|check| check.outcome == Outcome::Passed)
        .count();
    format!(
        "checked the draft: {passed} of {} checks pass",
        checks.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, to_value, to_vec};

    fn project() -> Project {
        serde_json::from_value(json!({
            "clips": [
                {"path":"opening.mp4","name":"Opening","source_start":0,"source_end":4,"has_audio":true,"width":1920,"height":1080,"fps":60},
                {"path":"flash.mp4","name":"Flash","source_start":0,"source_end":0.25,"has_audio":false,"width":1920,"height":1080,"fps":60}
            ],
            "lyrics": [
                {"start":0.3,"end":1.4,"text":"Opening words"},
                {"start":4.0,"end":5.0,"text":"The last line"}
            ],
            "song":"music.wav",
            "song_duration":4.25,
            "ducking":{"enabled":true,"ranges":[[0.3,1.4]]}
        })).unwrap()
    }

    fn find<'a>(checks: &'a [Check], name: &str) -> &'a Check {
        checks.iter().find(|check| check.name == name).unwrap()
    }

    #[test]
    fn vertical_check_accepts_720p_portrait() {
        let mut project = project();
        project.export_width = 720;
        project.export_height = 1280;
        let context = Context {
            target_seconds: None,
            opening: None,
            vertical: true,
            speech: None,
        };
        assert_eq!(find(&review(&project, context), "Vertical output").outcome, Outcome::Passed);
    }

    #[test]
    fn evaluates_classic_review_checks_with_targets_and_keeps_the_draft_untouched() {
        let project = project();
        let before = to_vec(&project).unwrap();
        let speech = serde_json::from_value::<Vec<Lyric>>(json!([
            {"start":0.3,"end":1.0,"text":"Covered"},
            {"start":2.0,"end":3.0,"text":"Missing"}
        ]))
        .unwrap();
        let checks = review(
            &project,
            Context {
                target_seconds: Some(2.0),
                opening: Some(Opening {
                    quote: &speech[0],
                    first_source_range: [0.0, 0.45],
                }),
                vertical: true,
                speech: Some(&speech),
            },
        );
        assert_eq!(checks.len(), 8);
        assert_eq!(find(&checks, "Cut length").outcome, Outcome::Passed);
        assert_eq!(find(&checks, "Opening quote").outcome, Outcome::Failed);
        assert_eq!(
            find(&checks, "Vertical output").target,
            Some(Target::Control {
                page: "Deliver",
                control: "Output"
            })
        );
        assert_eq!(
            find(&checks, "Caption coverage").target,
            Some(Target::Time { time: 2.0 })
        );
        assert_eq!(
            find(&checks, "Caption timing").target,
            Some(Target::Item {
                item: Item::Lyric(1),
                time: 4.0
            })
        );
        assert_eq!(find(&checks, "Music ducking").outcome, Outcome::Passed);
        assert_eq!(find(&checks, "Dialogue and music").outcome, Outcome::Failed);
        assert_eq!(
            find(&checks, "Flash frames").target,
            Some(Target::Item {
                item: Item::Clip(1),
                time: 4.0
            })
        );
        assert_eq!(summary(&checks), "checked the draft: 2 of 8 checks pass");
        assert_eq!(to_vec(&project).unwrap(), before);
    }

    #[test]
    fn catches_silent_dialogue_and_ducking_that_cannot_apply() {
        let mut project = project();
        project.mix_game_audio = true;
        project.ducking.level = 1.0;
        let checks = review(&project, Context::default());
        assert_eq!(find(&checks, "Dialogue and music").outcome, Outcome::Passed);
        assert_eq!(find(&checks, "Music ducking").outcome, Outcome::Failed);
        project.clips[0].muted = true;
        let checks = review(&project, Context::default());
        assert_eq!(find(&checks, "Dialogue and music").outcome, Outcome::Failed);
        assert_eq!(
            to_value(find(&checks, "Flash frames")).unwrap(),
            json!({
                "name":"Flash frames","outcome":"failed","detail":"One clip is shorter than 0.3 s.",
                "target":{"kind":"item","item":{"kind":"clip","index":1},"time":4.0}
            })
        );
    }

    #[test]
    fn missing_captions_fail_coverage_even_if_there_are_no_caption_rows() {
        let mut project = project();
        let speech = std::mem::take(&mut project.lyrics);
        let checks = review(
            &project,
            Context {
                speech: Some(&speech),
                ..Context::default()
            },
        );
        let coverage = find(&checks, "Caption coverage");
        assert_eq!(coverage.outcome, Outcome::Failed);
        assert_eq!(coverage.detail, "Captions cover 0 of 2 spoken lines.");
        assert_eq!(coverage.target, Some(Target::Time { time: 0.3 }));
    }
}
