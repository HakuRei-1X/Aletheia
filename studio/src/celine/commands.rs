//! Direct user requests only. Untrusted model responses never enter this table.
use super::{plain, Turn};
use serde_json::Value;
use sl_envy_engine::{
    assistant::Drafted,
    assistant_context::Context,
    model::Project,
    project_parts::Trace,
    session::{Edit, LyricEdit, Session, TimelineAction},
    text_look,
};

#[derive(Default, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Options {
    pub lines: Vec<usize>,
    pub snap_beats: bool,
    pub busy: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Command {
    Ui,
    Tool(&'static str),
    Split,
    Delete,
    Reset,
    Detect,
    Duplicate,
    Raise,
    Lower,
    Detach,
    Mute,
    Merge,
    MarkReviewed,
    MarkPending,
}

use Command::*;
type Entry = (&'static str, Command, &'static [&'static str]);

const COMMANDS: &[Entry] = &[
    ("Fullscreen", Ui, &["full screen", "full-screen"]),
    (
        "Focus viewer",
        Ui,
        &["focus mode", "focus the viewer", "distraction free"],
    ),
    (
        "Preferences",
        Ui,
        &[
            "open preferences",
            "open the preferences",
            "app settings",
            "open settings",
            "open the settings",
            "preferences window",
        ],
    ),
    (
        "Import media",
        Ui,
        &[
            "import a video",
            "import video",
            "add a video",
            "add footage",
            "add media",
            "import footage",
        ],
    ),
    ("Save as", Ui, &[]),
    (
        "Save project",
        Ui,
        &["save the project", "save my project", "save it now"],
    ),
    (
        "Open project",
        Ui,
        &["open a project", "open my project", "load a project"],
    ),
    ("New project", Ui, &["start a new project", "start over"]),
    (
        "Go to start",
        Ui,
        &["go to the start", "jump to the start", "back to the start"],
    ),
    ("Go to end", Ui, &["go to the end", "jump to the end"]),
    (
        "Inspector",
        Ui,
        &["open the inspector", "show the inspector"],
    ),
    ("Undo edit", Ui, &[]),
    ("Redo edit", Ui, &[]),
    (
        "Join clips",
        Tool("join"),
        &["join the clips", "join these clips", "merge the clips"],
    ),
    (
        "Cinematic bars",
        Tool("bars"),
        &[
            "letterbox",
            "add bars",
            "black bars",
            "add cinematic bars",
            "add cinematic bars here",
        ],
    ),
    ("Close gaps", Tool("close_gaps"), &["close video gaps"]),
    (
        "Detect beats",
        Detect,
        &["find the beats", "detect the beats", "find beats"],
    ),
    ("Cut on beats", Tool("cut_beats"), &["cut on every beat"]),
    (
        "Snap cuts to beats",
        Tool("snap_cuts"),
        &["snap cuts to the beat"],
    ),
    ("Split at playhead", Split, &["split at the playhead"]),
    (
        "Delete selected",
        Delete,
        &["delete selection", "delete the selected item"],
    ),
    (
        "Reset caption position",
        Reset,
        &["reset caption positions"],
    ),
    (
        "Duplicate selected",
        Duplicate,
        &["duplicate selected clip", "duplicate clip"],
    ),
    (
        "Raise clip",
        Raise,
        &["raise selected clip", "move clip up"],
    ),
    (
        "Lower clip",
        Lower,
        &["lower selected clip", "move clip down"],
    ),
    (
        "Detach audio",
        Detach,
        &["detach clip audio", "detach selected audio"],
    ),
    ("Toggle clip mute", Mute, &["toggle selected clip mute"]),
    (
        "Merge selected lyrics",
        Merge,
        &["merge selected lines", "merge selected captions"],
    ),
    (
        "Mark selected lyrics reviewed",
        MarkReviewed,
        &["mark selected lines reviewed"],
    ),
    (
        "Mark selected lyrics unreviewed",
        MarkPending,
        &["mark selected lines unreviewed"],
    ),
    ("Toggle video track", Tool("show_video"), &[]),
    ("Toggle video sound", Tool("mute_video"), &[]),
    ("Toggle audio tracks", Tool("show_audio"), &[]),
    ("Toggle audio sound", Tool("mute_audio"), &[]),
    ("Toggle captions", Tool("show_lyrics"), &[]),
    ("Toggle caption lock", Tool("lock_lyrics"), &[]),
    ("Toggle images", Tool("show_images"), &[]),
    ("Toggle game audio mix", Tool("mix_game_audio"), &[]),
    ("Dark title bar", Ui, &[]),
    ("Light title bar", Ui, &[]),
    ("Select all lyrics", Ui, &["select all captions"]),
    ("Play", Ui, &["play video", "play the video"]),
    ("Pause", Ui, &["pause video", "pause the video"]),
    ("Fit timeline", Ui, &["fit the timeline"]),
    ("Select tool", Ui, &["use select tool"]),
    ("Blade tool", Ui, &["use blade tool"]),
    ("Turn snapping off", Ui, &["disable snapping"]),
    ("Turn snapping on", Ui, &["enable snapping"]),
    ("Stop snapping to beats", Ui, &[]),
    ("Snap to beats", Ui, &[]),
    ("Track settings", Ui, &["open track settings"]),
    ("Keyboard shortcuts", Ui, &["show keyboard shortcuts"]),
    ("Leave focus viewer", Ui, &["exit focus viewer"]),
    ("Fullscreen viewer", Ui, &["fullscreen preview"]),
    ("Exit fullscreen viewer", Ui, &["exit fullscreen preview"]),
    ("Stop generating captions", Ui, &[]),
    ("Cancel foreground analysis", Ui, &[]),
    ("Céline", Ui, &["open céline", "open celine"]),
    ("Media page", Ui, &["open media", "go to media"]),
    ("Edit page", Ui, &["open edit", "go to edit"]),
    ("Audio page", Ui, &["open audio", "go to audio"]),
    ("Lyrics page", Ui, &["open lyrics", "go to lyrics"]),
    ("Look page", Ui, &["open look", "go to look"]),
    ("Deliver page", Ui, &["open deliver", "go to deliver"]),
];

fn lookup(command: &str) -> Option<&'static Entry> {
    COMMANDS
        .iter()
        .find(|(name, _, aliases)| name.to_lowercase() == command || aliases.contains(&command))
}

#[cfg(test)]
pub(super) fn ui_action(command: &str) -> Option<&'static str> {
    lookup(command)
        .filter(|(_, cmd, _)| *cmd == Ui)
        .map(|entry| entry.0)
}

pub fn route(
    command: &str,
    p: &Project,
    at: f64,
    ctx: &Context,
    options: &Options,
) -> Result<Option<Turn>, String> {
    let Some(&(name, cmd, _)) = lookup(command) else {
        return Ok(None);
    };
    if cmd == Ui {
        return Ok(Some(Turn {
            action: Some(name.into()),
            ..plain(format!("Requested {name}."))
        }));
    }
    if !at.is_finite() || at < 0. {
        return Err("Choose a valid time on the timeline.".into());
    }
    let selected = || {
        ctx.selection
            .filter(|item| item.exists(p))
            .ok_or("Select a timeline item first.")
    };
    let lines = || -> Result<Vec<usize>, String> {
        let Some(i) = ctx.lyric() else {
            return Err("Select lyrics first.".into());
        };
        if options.lines.is_empty() {
            return Ok(vec![i]);
        }
        if !options.lines.contains(&i) || options.lines.iter().any(|&j| j >= p.lyrics.len()) {
            return Err("Select the lyric lines again.".into());
        }
        let mut ids = options.lines.clone();
        ids.sort_unstable();
        ids.dedup();
        Ok(ids)
    };
    let mut dependencies = Vec::new();
    use sl_envy_engine::project_parts::Part;
    let (next, detail) = if cmd == Detect {
        if options.busy {
            return Err("Wait for the current media job to finish.".into());
        }
        let source = crate::speech::beat_source(p, ctx.audio())
            .ok_or("Choose a song or audio track first.")?;
        let markers = sl_envy_engine::beats::detect(&source)?;
        if markers.is_empty() {
            return Err("No beats found in that source.".into());
        }
        let detail = format!(
            "Use {} detected beats on {}.",
            markers.len(),
            ctx.audio()
                .map(|i| format!("audio track {}", i + 1))
                .unwrap_or_else(|| "the active music source".into())
        );
        if p.detected_beats.get(&source) == Some(&markers) {
            return Ok(Some(plain("The beat markers already match.")));
        }
        let mut q = p.clone();
        q.detected_beats.insert(source, markers);
        (q, detail)
    } else {
        let (edit, detail) = match cmd {
            Tool(key) => {
                match key {
                    "bars" => {
                        if at >= p.full_duration() {
                            return Err("Place the playhead inside the project first.".into());
                        }
                        dependencies.extend([Part::Clips, Part::Audio, Part::Lyrics, Part::Images]);
                    }
                    "cut_beats" | "snap_cuts" => {
                        if sl_envy_engine::beats::timeline_beats(p).is_empty() {
                            return Err("Detect beats first.".into());
                        }
                        dependencies.extend([Part::Beats, Part::Audio]);
                    }
                    _ => {}
                }
                let state = match key {
                    "show_video" => Some(p.show_video),
                    "mute_video" => Some(p.mute_video),
                    "show_audio" => Some(p.show_audio),
                    "mute_audio" => Some(p.mute_audio),
                    "show_lyrics" => Some(p.show_lyrics),
                    "lock_lyrics" => Some(p.lock_lyrics),
                    "show_images" => Some(p.show_images),
                    "mix_game_audio" => Some(p.mix_game_audio),
                    _ => None,
                };
                let detail = match state {
                    Some(v) => format!(
                        "{} will be {}.",
                        name.trim_start_matches("Toggle "),
                        if v == key.starts_with("mute_") {
                            "on"
                        } else {
                            "off"
                        }
                    ),
                    None if key == "bars" => format!(
                        "Add 10% bars from {at:.2}s to {:.2}s.",
                        (at + 3.).min(p.full_duration()).max(at + 0.1)
                    ),
                    None => format!("{name} at {at:.2}s."),
                };
                (
                    Edit::Tool {
                        name: key.into(),
                        at,
                        value: Value::Null,
                    },
                    detail,
                )
            }
            Split => {
                if options.snap_beats {
                    dependencies.extend([Part::Beats, Part::Audio]);
                }
                (
                    Edit::Split {
                        at,
                        snap_beats: options.snap_beats,
                        beat_track: ctx.audio(),
                    },
                    format!("Split near {at:.2}s."),
                )
            }
            Reset => {
                if p.lock_lyrics || p.lyrics.is_empty() {
                    return Err("Add lyrics and unlock the Lyrics track first.".into());
                }
                dependencies.extend([Part::Lyrics, Part::Style, Part::Lock]);
                (
                    Edit::TextLook {
                        action: text_look::Edit::ResetCaptionPositions,
                    },
                    "Restore caption alignment across the project.".into(),
                )
            }
            Delete if ctx.lyric().is_some() => {
                let indices = lines()?;
                let detail = format!("Delete {} selected lyric lines.", indices.len());
                (
                    Edit::Lyrics {
                        action: LyricEdit::Delete { indices },
                    },
                    detail,
                )
            }
            Delete => {
                let item = selected()?;
                let (start, end) = item.times(p);
                (
                    Edit::Delete { item },
                    format!("Remove the selected item from {start:.2}s to {end:.2}s."),
                )
            }
            Merge | MarkReviewed | MarkPending => {
                let indices = lines()?;
                let detail = format!("{name} ({} lines).", indices.len());
                let action = if cmd == Merge {
                    LyricEdit::Merge { indices }
                } else {
                    LyricEdit::Review {
                        indices,
                        reviewed: cmd == MarkReviewed,
                    }
                };
                (Edit::Lyrics { action }, detail)
            }
            Duplicate | Raise | Lower | Detach | Mute => {
                let item = selected()?;
                let action = match cmd {
                    Duplicate => TimelineAction::Duplicate,
                    Raise => TimelineAction::Raise,
                    Lower => TimelineAction::Lower,
                    Detach => TimelineAction::Detach,
                    _ => TimelineAction::Mute,
                };
                let (start, end) = item.times(p);
                (
                    Edit::Timeline { item, action },
                    format!("{name} on the selection at {start:.2}–{end:.2}s."),
                )
            }
            Detect | Ui => unreachable!(),
        };
        let Some(next) = Session::preview_edit(p, edit)? else {
            return Ok(Some(plain(format!("{name} would make no change."))));
        };
        (next, detail)
    };
    proposal(p, next, name, detail, dependencies)
}

pub(super) fn proposal(
    p: &Project,
    next: Project,
    name: &str,
    detail: String,
    dependencies: Vec<sl_envy_engine::project_parts::Part>,
) -> Result<Option<Turn>, String> {
    let mut trace = Trace::new(p);
    trace.record(&next);
    let writes = trace.finish();
    if writes[0].is_empty() {
        return Ok(Some(plain(format!("{name} would make no change."))));
    }
    let draft = Drafted {
        title: name.into(),
        lines: vec![detail],
        project: next,
        writes,
    };
    Ok(Some(Turn {
        drafts: vec![draft],
        dependencies,
        ..plain(format!(
            "Built-in edit · {name}. Preview or Keep the draft below."
        ))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drafts::Patch;
    use sl_envy_engine::items::Item;
    fn fixture() -> Project {
        serde_json::from_value(serde_json::json!({
           "name":"test","clips":[{"path":"take.mp4","name":"Take","source_start":0,"source_end":6,"fps":24,"width":640,"height":360,"has_audio":true}],
           "lyrics":[{"start":0,"end":1,"text":"First"},{"start":1,"end":2,"text":"Second"}]
        })).unwrap()
    }
    fn ask(command: &str, p: &Project) -> Result<Turn, String> {
        route(command, p, 1., &Context::default(), &Options::default()).map(Option::unwrap)
    }
    #[test]
    fn names_and_aliases_are_unambiguous_and_require_direct_requests() {
        let mut seen = std::collections::HashSet::new();
        let p = fixture();
        for &(name, cmd, aliases) in COMMANDS {
            let key = name.to_lowercase();
            for alias in std::iter::once(key.as_str()).chain(aliases.iter().copied()) {
                assert!(seen.insert(alias.to_owned()), "{alias}");
                assert_eq!(lookup(alias).unwrap().0, name);
                for prefix in ["never ", "how do i ", "don't ", "show me where to "] {
                    assert!(
                        lookup(super::super::direct_command(&format!("{prefix}{alias}"))).is_none()
                    );
                }
            }
            if cmd == Ui {
                let result = ask(&key, &p).unwrap();
                assert_eq!(result.action.as_deref(), Some(name));
                assert!(result.drafts.is_empty());
            }
        }
    }
    #[test]
    fn proposed_join_and_bars_are_private_and_depend_on_clip_state() {
        let p = fixture();
        assert!(ask("join clips", &p).is_err());
        let split = ask("split at playhead", &p)
            .unwrap()
            .drafts
            .remove(0)
            .project;
        assert_eq!(p.clips.len(), 1);
        assert_eq!(split.clips.len(), 2);
        let join = route(
            "join clips",
            &split,
            0.2,
            &Context::default(),
            &Options::default(),
        )
        .unwrap()
        .unwrap();
        assert!(join.action.is_none());
        assert_eq!(join.drafts[0].project.clips.len(), 1);
        assert_eq!(split.clips.len(), 2);
        let bars = ask("cinematic bars", &p).unwrap();
        let q = &bars.drafts[0].project;
        assert!(bars.action.is_none());
        assert_eq!((q.bars.start, q.bars.end), (1., 4.));
        let patch = Patch::between(&p, q, &[])
            .unwrap()
            .depending_on(&p, &bars.dependencies);
        assert!(patch.check(&p).is_ok());
        assert!(patch.check(&split).is_err());
        assert!(route(
            "cinematic bars",
            &p,
            6.,
            &Context::default(),
            &Options::default()
        )
        .is_err());
        assert!(Session::preview_edit(&p, Edit::Undo).is_err());
    }
    #[test]
    fn track_commands_create_patches_and_report_the_result() {
        let p = fixture();
        for &(name, _, _) in COMMANDS
            .iter()
            .filter(|entry| entry.0.starts_with("Toggle ") && entry.0 != "Toggle clip mute")
        {
            let turn = ask(&name.to_lowercase(), &p).unwrap();
            assert!(turn.action.is_none());
            let draft = &turn.drafts[0];
            assert!(Patch::between(&p, &draft.project, &[]).is_ok(), "{name}");
            if name == "Toggle video sound" {
                assert_eq!(draft.project.mute_video, !p.mute_video);
                assert_eq!(draft.lines[0].ends_with("off."), draft.project.mute_video);
            }
        }
    }
    #[test]
    fn selection_and_busy_guards_apply_before_drafting() {
        let mut p = fixture();
        assert!(ask("delete selected", &p).is_err());
        let ctx = Context {
            selection: Some(Item::Lyric(0)),
            ..Default::default()
        };
        let mut options = Options {
            lines: vec![0, 1, 1],
            busy: true,
            ..Default::default()
        };
        assert!(route("detect beats", &p, 0., &ctx, &options)
            .err()
            .unwrap()
            .contains("Wait"));
        let merge = |p: &Project, o: &Options| route("merge selected lyrics", p, 0., &ctx, o);
        let merged = merge(&p, &options).unwrap().unwrap();
        assert_eq!(merged.drafts[0].project.lyrics.len(), 1);
        assert_eq!(p.lyrics.len(), 2);
        options.lines = vec![1, 2];
        assert!(merge(&p, &options).is_err());
        options.lines = vec![0, 1];
        p.lock_lyrics = true;
        assert!(merge(&p, &options).is_err());
    }
}
