//! Strict user commands. Only predeclared labels and positive list positions
//! reach the webview. Project values stay on the private draft path.
use super::{commands::proposal, plain, Turn};
use sl_envy_engine::{
    model::{Lyric, Project},
    session::{Edit, OutputSize, Session},
};
use std::{collections::BTreeMap, sync::OnceLock};

type Buttons = BTreeMap<String, Vec<String>>;
fn buttons() -> &'static Buttons {
    static BUTTONS: OnceLock<Buttons> = OnceLock::new();
    BUTTONS.get_or_init(|| {
        serde_json::from_str(include_str!("../../ui/src/lib/workspaceCommands.json"))
            .expect("checked workspace commands")
    })
}

fn button(command: &str) -> Option<String> {
    for (name, aliases) in buttons() {
        let lower = name.to_lowercase();
        for phrase in std::iter::once(&lower).chain(aliases) {
            if let Some(prefix) = phrase.strip_suffix('#') {
                let Some(n) = command.strip_prefix(prefix) else {
                    continue;
                };
                let n = n.strip_prefix('#').unwrap_or(n);
                if n.bytes().all(|b| b.is_ascii_digit()) {
                    if let Ok(i @ 1..) = n.parse::<u32>() {
                        return Some(format!("{name}{i}"));
                    }
                }
            } else if phrase == command {
                return Some(name.clone());
            }
        }
    }
    None
}

fn captions(p: &Project, lines: Vec<Lyric>) -> Result<Option<Turn>, String> {
    if p.lock_lyrics {
        return Err("Unlock the Lyrics track first.".into());
    }
    if lines.is_empty() {
        return Err("That file has no captions in it.".into());
    }
    let mut next = p.clone();
    let detail = format!(
        "Replace {} existing lines with {} lines from the selected file.",
        p.lyrics.len(),
        lines.len()
    );
    next.lyrics = lines;
    proposal(p, next, "Import lyrics (.srt)", detail, vec![])
}

fn rate(input: &str) -> Result<f64, String> {
    let value = input.strip_suffix("fps").unwrap_or(input).trim_end();
    if value.chars().all(|c| c.is_ascii_digit() || c == '.') {
        if let Ok(fps) = value.parse::<f64>() {
            if (24.0..=240.0).contains(&fps) {
                return Ok(fps);
            }
        }
    }
    Err("Choose a frame rate from 24 to 240 fps.".into())
}

fn output(command: &str, request: &str, p: &Project) -> Result<Option<Turn>, String> {
    let (mut name, mut fps, mut size) = (None, None, None);
    if command.starts_with("rename project to ") {
        // Use the original casing. The name is a display label, never a path.
        let raw = request.trim();
        let at = raw
            .as_bytes()
            .windows("rename project to ".len())
            .position(|w| w.eq_ignore_ascii_case(b"rename project to "))
            .ok_or("Enter the name in Rename project.")?;
        let title = raw[at + "rename project to ".len()..].trim();
        if title.is_empty()
            || title.chars().count() > 120
            || title.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
            || title.chars().any(char::is_control)
            || title.ends_with('.')
        {
            return Err(
                "Choose a project name of 1–120 characters without file path symbols.".into(),
            );
        }
        name = Some(title.to_owned());
    } else if let Some(value) = command
        .strip_prefix("set frame rate to ")
        .or_else(|| command.strip_prefix("set fps to "))
    {
        fps = Some(rate(value)?);
    } else {
        let value = command
            .strip_prefix("set output to ")
            .or_else(|| command.strip_prefix("set output size to "))
            .or_else(|| command.strip_prefix("set resolution to "))
            .unwrap_or(command);
        let preset = match value {
            "1440p 120fps"
            | "1440p 120 fps"
            | "1440p at 120 fps"
            | "2560 × 1440 · 120 fps"
            | "1440p120" => {
                fps = Some(120.);
                "1440p"
            }
            "portrait 9:16" => "9:16",
            "portrait 4:5" => "4:5",
            "square 1:1" => "1:1",
            other => other,
        };
        if !matches!(preset, "720p" | "1080p" | "1440p" | "9:16" | "4:5" | "1:1") {
            if value != command {
                return Err("Choose 720p, 1080p, 1440p, 9:16, 1:1 or 4:5.".into());
            }
            return Ok(None);
        }
        size = Some(
            serde_json::from_value::<OutputSize>(preset.into()).map_err(|_| "Unsupported size.")?,
        );
    }
    let rename = name.is_some();
    let Some(next) = Session::preview_edit(p, Edit::Output { name, fps, size })? else {
        return Ok(Some(plain("The project already has that setting.")));
    };
    let (title, detail) = if rename {
        (
            "Rename project",
            format!("Change the project name to “{}”.", next.name),
        )
    } else {
        (
            "Output settings",
            format!(
                "{} × {} at {} fps. This changes the project settings only.",
                next.export_width, next.export_height, next.fps
            ),
        )
    };
    use sl_envy_engine::project_parts::Part;
    let dependencies = if rename {
        vec![]
    } else {
        vec![Part::FrameRate, Part::Format]
    };
    proposal(p, next, title, detail, dependencies)
}

pub(super) fn route(command: &str, request: &str, p: &Project) -> Result<Option<Turn>, String> {
    if matches!(
        command,
        "import lyrics (.srt)" | "import srt" | "import subtitles" | "import lyrics from srt"
    ) {
        if p.lock_lyrics {
            return Err("Unlock the Lyrics track first.".into());
        }
        return match crate::pick_srt()? {
            Some(lines) => captions(p, lines),
            None => Ok(Some(plain("No file selected. Your lyrics are unchanged."))),
        };
    }
    if let Some(action) = button(command) {
        let reply=match action.as_str(){
            "Enable GPU encoding"=>"Requested automatic GPU encoding. Aletheia tries available hardware encoders with CPU fallback.".to_owned(),
            "Add to render queue"=>"Choose the output file in the Save export dialog to start the export.".to_owned(),
            _=>format!("Requested {action}."),
        };
        return Ok(Some(Turn {
            action: Some(action),
            ..plain(reply)
        }));
    }
    output(command, request, p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drafts::Patch;
    use sl_envy_engine::srt::parse_srt;
    #[test]
    fn menu_and_queue_are_exact_not_mentions_or_paths() {
        let mut seen = std::collections::HashSet::new();
        for (name, aliases) in buttons() {
            for phrase in std::iter::once(&name.to_lowercase()).chain(aliases) {
                assert!(seen.insert(phrase.clone()), "duplicate {phrase}");
                let suffix = if name.ends_with('#') { "2" } else { "" };
                let request = format!("{phrase}{suffix}");
                assert_eq!(button(&request), Some(format!("{name}{suffix}")));
                for prefix in ["do not ", "why did you ", "show me where to "] {
                    assert!(button(&format!("{prefix}{request}")).is_none());
                }
            }
        }
        assert_eq!(button("retry render 3").as_deref(), Some("Retry export #3"));
        for bad in [
            "open autosave #0",
            "retry render #-1",
            "cancel export #",
            "open recent project c:/path",
            "retry export #2 and quit",
            "retry export #999999999999",
        ] {
            assert!(button(bad).is_none(), "{bad}");
        }
    }
    #[test]
    fn output_preserves_original_case_and_guards_combined_presets() {
        let mut p = Project::default();
        p.fps = 120.;
        p.export_width = 1280;
        let original = "Please rename project to MiX 03";
        let renamed = output("rename project to mix 03", original, &p)
            .unwrap()
            .unwrap();
        assert_eq!(renamed.drafts[0].project.name, "MiX 03");
        let preset = output("set output to 1440p 120 fps", "", &p)
            .unwrap()
            .unwrap();
        let next = &preset.drafts[0].project;
        assert_eq!(
            (next.export_width, next.export_height, next.fps),
            (2560, 1440, 120.)
        );
        let patch = Patch::between(&p, next, &[])
            .unwrap()
            .depending_on(&p, &preset.dependencies);
        p.fps = 24.;
        assert!(patch.check(&p).is_err());
        assert_eq!(p.export_width, 1280);
        assert_eq!(rate("59.94 fps").unwrap(), 59.94);
        for bad in [
            "set fps to NaN",
            "set frame rate to 0",
            "set fps to 240.1",
            "set fps to 30fpsfps",
            "set fps to 60 and save",
            "set resolution to 8k",
            "rename project to ../foo",
        ] {
            assert!(output(bad, bad, &p).is_err(), "{bad}");
        }
        for request in [
            "do not set fps to 30",
            "why 1440p",
            "when should I use 720p",
            "how do i rename project to foo",
        ] {
            assert!(output(request, request, &p).unwrap().is_none());
        }
    }
    #[test]
    fn subtitle_picker_only_proposes_and_respects_cue_changes() {
        let mut p = Project::default();
        p.lyrics = parse_srt("1\n00:00:00,000 --> 00:00:01,000\nBefore\n");
        let lines = parse_srt("1\n00:00:01,000 --> 00:00:02,000\nAfter\n");
        assert!(captions(&p, vec![]).is_err());
        let draft = captions(&p, lines.clone()).unwrap().unwrap();
        let next = &draft.drafts[0].project;
        assert_eq!(p.lyrics[0].text, "Before");
        assert_eq!(next.lyrics[0].text, "After");
        let patch = Patch::between(&p, next, &[]).unwrap();
        p.lock_lyrics = true;
        assert!(patch.check(&p).is_err());
        assert!(captions(&p, lines).is_err());
        p.lock_lyrics = false;
        p.lyrics[0].text = "Manual".into();
        assert!(patch.check(&p).is_err());
    }
}
