use crate::model::Project;
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Range {
    pub start: f64,
    pub end: f64,
    pub speed: f64,
    /// Timeline row chosen by dragging; None lets the timeline pack it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row: Option<u32>,
}

pub fn available_interval(project: &Project, at: f64) -> Option<(f64, f64)> {
    if project.clips.is_empty() || !at.is_finite() {
        return None;
    }
    let duration = project.video_duration().min(project.duration());
    if at > duration + 0.000001 {
        return None;
    }
    let mut start = at.clamp(0.0, (duration - 0.3).max(0.0));
    let mut end = duration;
    let mut ranges: Vec<_> = project.slows.iter().collect();
    ranges.sort_by(|a, b| a.start.total_cmp(&b.start));
    for r in ranges {
        if r.start > start + 0.000001 {
            end = end.min(r.start);
            break;
        }
        start = start.max(r.end);
    }
    end = end.min(start + 3.0);
    (end - start >= 0.3 - 0.000001 && spans_video(project, start, end)).then_some((start, end))
}

pub fn spans_video(project: &Project, start: f64, end: f64) -> bool {
    project
        .clips
        .iter()
        .zip(project.clip_starts())
        .any(|(clip, at)| end > at && start < at + clip.duration())
}

pub fn add_range(project: &mut Project, at: f64) -> bool {
    let Some((start, end)) = available_interval(project, at) else {
        return false;
    };
    project.slows.push(Range {
        start,
        end,
        speed: 0.5,
        row: None,
    });
    project.slows.sort_by(|a, b| a.start.total_cmp(&b.start));
    true
}

/// Velocity edit around a moment: rush in fast, hang in slow motion on the
/// hit, rush out. Replaces timed-speed ranges it overlaps. Returns false
/// when there is no video at that point.
pub fn velocity_ramp(project: &mut Project, at: f64) -> bool {
    let end = project.video_duration().min(project.duration());
    if !at.is_finite() || end < 1.0 || at > end + 0.000001 {
        return false;
    }
    let at = at.clamp(0.5, (end - 1.0).max(0.5));
    let pieces = [
        (at - 0.5, at - 0.15, 2.5),
        (at - 0.15, at + 0.6, 0.4),
        (at + 0.6, at + 1.0, 2.0),
    ];
    let (a, b) = (pieces[0].0.max(0.0), pieces[2].1.min(end));
    if !spans_video(project, a, b) {
        return false;
    }
    let mut next: Vec<_> = project
        .slows
        .iter()
        .filter(|r| r.end <= a || r.start >= b)
        .cloned()
        .collect();
    for (start, stop, speed) in pieces {
        let (start, stop) = (start.max(0.0), stop.min(end));
        if stop - start > 0.1 {
            next.push(Range {
                start,
                end: stop,
                speed,
                row: None,
            });
        }
    }
    next.sort_by(|a, b| a.start.total_cmp(&b.start));
    project.slows = next;
    true
}

/// Map timed speed onto the export frame grid for one clip.
fn pieces(project: &Project, at: f64, length: f64) -> Vec<(i64, f64)> {
    let fps = project.fps;
    let total = (length * fps).round_ties_even() as i64;
    let frame = |t: f64| ((t - at) * fps).round_ties_even().clamp(0.0, total as f64) as i64;
    let mut ranges: Vec<_> = project
        .slows
        .iter()
        .filter(|r| {
            r.speed.is_finite()
                && (r.speed - 1.0).abs() > 0.005
                && r.end > at
                && r.start < at + length
        })
        .collect();
    ranges.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut cursor = 0;
    let mut pieces = Vec::new();
    for r in ranges {
        let a = frame(r.start).max(cursor);
        let b = frame(r.end);
        if b - a < 4 {
            continue;
        }
        if a > cursor {
            pieces.push((a - cursor, 1.0));
        }
        pieces.push((b - a, r.speed.clamp(0.1, 4.0)));
        cursor = b;
    }
    if !pieces.is_empty() && total > cursor {
        pieces.push((total - cursor, 1.0));
    }
    pieces
}

pub fn affects_picture(project: &Project) -> bool {
    project.show_video
        && !project.slows.is_empty()
        && project
            .clips
            .iter()
            .zip(project.clip_starts())
            .any(|(clip, at)| !pieces(project, at, clip.duration()).is_empty())
}

/// The source cursor advances at the chosen rate while the output clock stays fixed.
pub fn append(
    graph: &mut Vec<String>,
    project: &Project,
    i: impl std::fmt::Display,
    at: f64,
    length: f64,
) -> String {
    let input = format!("base{i}");
    let pieces = pieces(project, at, length);
    if pieces.is_empty() {
        return input;
    }
    let fps = project.fps;
    let last_frame = (length * fps).round_ties_even() as i64 - 1;
    // A fast range can use up every source frame early. Ensure the final
    // reference exists for all pieces, then hold it to the end of the clip.
    let padded_input = format!("sl{i}pad");
    graph.push(format!(
        "[{input}]tpad=stop_mode=clone:stop=2[{padded_input}]"
    ));
    let labels: String = (0..pieces.len()).map(|n| format!("[sl{i}s{n}]")).collect();
    graph.push(format!("[{padded_input}]split={}{labels}", pieces.len()));
    let mut source = 0.0_f64;
    let mut outputs = String::new();
    for (n, (frames, rate)) in pieces.iter().copied().enumerate() {
        let first = (source.round_ties_even() as i64).min(last_frame);
        let source_exhausted = source >= (last_frame + 1) as f64;
        source += frames as f64 * rate;
        let last = (source.round_ties_even() as i64).clamp(first + 1, last_frame + 1);
        let mut filters =
            format!("trim=start_frame={first}:end_frame={last},setpts=(PTS-STARTPTS)/{rate:.8}");
        if rate < 1.0 && !source_exhausted {
            let interpolate=match (project.slow_mode.as_str(),last-first>=2) {
                ("blend",true)=>format!("minterpolate=fps={fps}:mi_mode=blend:scd=none"),
                ("flow",true)=>format!("minterpolate=fps={fps}:mi_mode=mci:mc_mode=aobmc:me_mode=bidir:me=epzs:mb_size=16:search_param=32:vsbmc=1:scd=none"),
                _=>format!("fps={fps}"),
            };
            // Give interpolators a trailing reference even for a two-frame excerpt.
            filters.push_str(&format!(
                ",tpad=stop_mode=clone:stop_duration=1,{interpolate}"
            ));
        } else if rate > 1.0 && last - first > 1 {
            filters.push_str(&format!(",fps={fps}"));
        }
        filters.push_str(&format!(",tpad=stop_mode=clone:stop={frames}"));
        graph.push(format!(
            "[sl{i}s{n}]{filters},trim=end_frame={frames},setpts=N/({fps}*TB)[sl{i}p{n}]"
        ));
        outputs.push_str(&format!("[sl{i}p{n}]"));
    }
    let output = format!("slow{i}");
    graph.push(format!(
        "{outputs}concat=n={}:v=1:a=0,fps={fps}[{output}]",
        pieces.len()
    ));
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> Project {
        serde_json::from_value(serde_json::json!({
            "fps": 24.0,
            "clips": [
                {"path":"example.mp4", "name":"Fixture", "source_start":0.0, "source_end":3.0,
                 "timeline_start":0.0,"fps":24.0,"width":64,"height":64,"has_audio":false}
            ],
            "song":"song.wav","song_duration":15.0
        }))
        .unwrap()
    }

    #[test]
    fn picture_guard_checks_rendered_ranges_and_ignores_the_audio_tail() {
        let mut p = project();
        assert!(!add_range(&mut p, 8.0));
        assert!(!velocity_ramp(&mut p, 8.0));
        assert!(p.slows.is_empty());
        p.slows.push(Range {
            start: 0.0,
            end: 0.01,
            speed: 0.5,
            row: None,
        });
        p.slows.push(Range {
            start: 0.1,
            end: 0.7,
            speed: 1.0,
            row: None,
        });
        p.slows.push(Range {
            start: 5.0,
            end: 6.0,
            speed: 0.5,
            row: None,
        });
        assert!(!affects_picture(&p));
        assert!(add_range(&mut p, 1.0));
        assert!(affects_picture(&p));
        p.show_video = false;
        assert!(!affects_picture(&p));
    }

    #[test]
    #[ignore = "requires FFmpeg with minterpolate"]
    fn ffmpeg_speed_ranges_keep_the_clip_duration_and_render_three_frame_modes() {
        let mut p = project();
        let render = |p: &Project| {
            let mut graph = vec!["[0:v]fps=24,format=yuv420p[base0]".to_owned()];
            let label = append(&mut graph, p, 0, 0.0, 3.0);
            let result = crate::media::background_ffmpeg()
                .args([
                    "-v",
                    "error",
                    "-filter_complex_threads",
                    "1",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc2=size=64x64:rate=24:duration=3",
                    "-filter_complex",
                ])
                .arg(graph.join(";"))
                .args([
                    "-map",
                    &format!("[{label}]"),
                    "-threads",
                    "1",
                    "-f",
                    "rawvideo",
                    "-",
                ])
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            assert_eq!(result.stdout.len(), 72 * 64 * 64 * 3 / 2);
            result.stdout
        };
        p.slows = vec![Range {
            start: 0.0,
            end: 2.0,
            speed: 4.0,
            row: None,
        }];
        let fast = render(&p);
        let frames: Vec<_> = fast.chunks_exact(64 * 64 * 3 / 2).collect();
        assert_eq!(frames[48], frames[71]);
        assert!(frames[71][..4096].iter().any(|&y| y > 32));

        p.slows[0].speed = 0.5;
        p.slow_mode = "frames".into();
        let repeated = render(&p);
        p.slow_mode = "blend".into();
        let blended = render(&p);
        p.slow_mode = "flow".into();
        let flowed = render(&p);
        assert_ne!(repeated, blended);
        assert_ne!(repeated, flowed);
    }
}
