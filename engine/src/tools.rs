//! The tool registry: the one list of every edit Céline's model may propose.
//!
//! The prompt the model reads is generated from this list, and tests check
//! it against the model-facing schema and the `Edit` enum, so a feature can't
//! be added without the model hearing about it, and an example can't drift
//! into something the decoder would reject.

/// One edit the model can propose.
pub struct Tool {
    /// The `kind` value in the model's JSON.
    pub kind: &'static str,
    /// When to pick it, in the words people use. Small models choose well from these.
    pub use_when: &'static str,
    /// A complete, valid example edit.
    pub example: &'static str,
    /// False for edits the app can run but the model must never propose (no songwriting).
    pub offered: bool,
}

const fn tool(kind: &'static str, use_when: &'static str, example: &'static str) -> Tool {
    Tool { kind, use_when, example, offered: true }
}

pub const TOOLS: &[Tool] = &[
    tool("caption_size", "make captions or text bigger or smaller", r#"{"kind":"caption_size","pixels":64}"#),
    tool("bold", "bold or unbold the captions", r#"{"kind":"bold","enabled":true}"#),
    tool("italic", "italic, slanted or tilted captions", r#"{"kind":"italic","enabled":true}"#),
    tool("uppercase", "all caps or lowercase captions", r#"{"kind":"uppercase","enabled":true}"#),
    tool("caption_text", "fix the wording of one existing caption (index counts from 0)", r#"{"kind":"caption_text","index":0,"text":"hello"}"#),
    tool("split", "cut a clip in two at a time", r#"{"kind":"split","index":0,"seconds":2.0}"#),
    tool("trim", "keep only part of a clip, in source seconds", r#"{"kind":"trim","index":0,"start":1,"end":3}"#),
    tool("speed", "slow down or speed up one clip (0.5 is half speed, 2 is double)", r#"{"kind":"speed","index":0,"factor":0.8}"#),
    tool("mute_clip", "silence a clip, or turn its sound back on", r#"{"kind":"mute_clip","index":0,"enabled":true}"#),
    tool("format", "vertical or portrait video (true) versus landscape (false)", r#"{"kind":"format","portrait":true}"#),
    tool("saturation", "colour strength: 0 is black and white, 100 is normal, up to 300 is vivid", r#"{"kind":"saturation","percent":0}"#),
    tool("contrast", "contrast of the whole video, 50 to 200, 100 is normal", r#"{"kind":"contrast","percent":115}"#),
    tool("motion_blur", "add or remove motion blur, the smoothing blur on fast movement", r#"{"kind":"motion_blur","enabled":true}"#),
    tool("cinematic_bars", "add or remove black cinematic letterbox bars", r#"{"kind":"cinematic_bars","enabled":true}"#),
    tool("motion_blur_strength", "make motion blur low, medium or high (turns it on)", r#"{"kind":"motion_blur_strength","level":"high"}"#),
    tool("brightness", "make the whole video brighter or darker, -50 to 50, 0 is normal", r#"{"kind":"brightness","amount":10}"#),
    tool("hue", "shift the colours around the colour wheel, -180 to 180 degrees", r#"{"kind":"hue","degrees":30}"#),
    tool("fade", "fade one clip in or out, seconds from 0 to 5", r#"{"kind":"fade","index":0,"fade_in":1.0,"fade_out":1.0}"#),
    tool("slow_motion", "slow motion for a moment at a time, speed 0.1 to 1", r#"{"kind":"slow_motion","at":5.0,"speed":0.5}"#),
    tool("transcribe", "write captions from words already spoken or sung in the audio", r#"{"kind":"transcribe"}"#),
    tool("lyric_style", "style every caption: bold, italic, outline_enabled, glow, text_color, font, size and more; the value is always a string", r##"{"kind":"lyric_style","setting":"text_color","value":"#FF0000"}"##),
    tool("line_style", "style one caption line", r##"{"kind":"line_style","index":0,"setting":"text_color","value":"#FFD60A"}"##),
    tool("line_look", "give one caption line a saved look, or null to reset it", r#"{"kind":"line_look","index":0,"look":null}"#),
    tool("lyric_timing", "move when one caption line starts and ends", r#"{"kind":"lyric_timing","index":0,"start":1.0,"end":2.5}"#),
    tool("reflow_lyrics", "shorten caption lines to at most N words each (1 to 8)", r#"{"kind":"reflow_lyrics","max_words":3}"#),
    tool("lyric_batch", "merge, delete or review several caption lines, only if asked", r#"{"kind":"lyric_batch","operation":"merge","indices":[0,1]}"#),
    Tool { kind: "add_lyric", use_when: "", example: r#"{"kind":"add_lyric","text":"hello","start":1.0,"end":2.0}"#, offered: false },
];

/// What each planner action is for, in the words people use. The planner prompt shows
/// these next to the action names, and a test fails if an action has no hint.
pub const PLANNER_HINTS: &[(&str, &str)] = &[
    ("music_lyrics", "write captions from the words sung or spoken in the user's music"),
    ("reflow_lyrics", "shorten caption lines to a few words each"),
    ("need_media", "prerequisite: the video must be on the timeline"),
    ("transcript", "transcribe spoken dialogue"),
    ("find_quote", "find a quote in the dialogue"),
    ("pick_moments", "pick the best moments of the dialogue"),
    ("assemble_cut", "build a cut from the picked moments"),
    ("reframe", "change the frame size, e.g. 1080x1920 vertical"),
    ("captions", "add captions from the transcript"),
    ("duck_under_dialogue", "lower the music only while someone is speaking"),
    ("fit_music", "fit the music to the cut length"),
    ("review", "check the result (automatic)"),
    ("search", "find where something is said"),
    ("remove_range", "cut out a stretch of time and close the gap, e.g. trim the first 3 seconds"),
    ("remove_filler", "remove ums and filler words"),
    ("split", "cut a clip in two at a time"),
    ("speed", "slow down or speed up one clip"),
    ("mute", "silence one clip or turn its sound back on"),
    ("delete_clip", "delete one clip"),
    ("motion_blur", "turn motion blur on or off; use it for any blur-on-movement request"),
    ("fades", "fade a clip in or out"),
    ("format", "vertical 1080x1920, square 1080x1080 or landscape 1920x1080"),
    ("grade", "brightness, contrast or saturation of one clip or the whole video; black and white is saturation 0"),
    ("caption_style", "bold, italic, uppercase, size scale or colour of the captions"),
    ("music_volume", "make the background music louder or quieter"),
    ("close_gaps", "close empty gaps between clips"),
    ("seek", "move the playhead to a time"),
    ("need_beats", "prerequisite: find the beats of the music"),
    ("look", "apply a named colour look such as Teal & orange"),
    ("neon_edges", "glowing neon outlines"),
    ("isolate", "keep one colour and grey out the rest"),
    ("impact", "flash, zoom or shake hit effects, optionally on the beat"),
    ("velocity_ramp", "ramp the speed up or down at a time"),
    ("beat_cut", "cut on the beat"),
    ("text_fx", "caption effects such as Karaoke or Glitch"),
];

/// The hint for a planner action, or an empty string.
pub fn planner_hint(action: &str) -> &'static str {
    PLANNER_HINTS.iter().find(|(name, _)| *name == action).map_or("", |(_, hint)| *hint)
}

/// The "tools" paragraph of the model's prompt, generated from `TOOLS`.
pub fn prompt() -> String {
    let mut out = String::from("Valid edits, each one JSON object (indices are zero based; use only these kinds):");
    for t in TOOLS.iter().filter(|t| t.offered) {
        out.push_str(&format!(" {} ({}): {}.", t.kind, t.use_when, t.example));
    }
    out.push(' ');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assistant::Edit;
    use std::collections::BTreeSet;

    /// No wildcard arm: adding an `Edit` variant breaks this build until it is registered.
    fn kind_of(edit: &Edit) -> &'static str {
        match edit {
            Edit::LineStyle { .. } => "line_style",
            Edit::LineLook { .. } => "line_look",
            Edit::ReflowLyrics { .. } => "reflow_lyrics",
            Edit::LyricBatch { .. } => "lyric_batch",
            Edit::LyricStyle { .. } => "lyric_style",
            Edit::AddLyric { .. } => "add_lyric",
            Edit::LyricTiming { .. } => "lyric_timing",
            Edit::CaptionSize { .. } => "caption_size",
            Edit::Bold { .. } => "bold",
            Edit::Uppercase { .. } => "uppercase",
            Edit::CaptionText { .. } => "caption_text",
            Edit::Split { .. } => "split",
            Edit::Trim { .. } => "trim",
            Edit::Speed { .. } => "speed",
            Edit::MuteClip { .. } => "mute_clip",
            Edit::Format { .. } => "format",
            Edit::Italic { .. } => "italic",
            Edit::Saturation { .. } => "saturation",
            Edit::Contrast { .. } => "contrast",
            Edit::MotionBlur { .. } => "motion_blur",
            Edit::CinematicBars { .. } => "cinematic_bars",
            Edit::MotionBlurStrength { .. } => "motion_blur_strength",
            Edit::Brightness { .. } => "brightness",
            Edit::Hue { .. } => "hue",
            Edit::Fade { .. } => "fade",
            Edit::SlowMotion { .. } => "slow_motion",
            Edit::Transcribe { .. } => "transcribe",
        }
    }

    #[test]
    fn every_example_is_a_real_edit_of_its_own_kind() {
        for t in TOOLS {
            let edit: Edit = serde_json::from_str(t.example).unwrap_or_else(|e| panic!("{}: {e}", t.kind));
            assert_eq!(kind_of(&edit), t.kind, "example of {} decodes as another kind", t.kind);
        }
        let kinds: BTreeSet<_> = TOOLS.iter().map(|t| t.kind).collect();
        assert_eq!(kinds.len(), TOOLS.len(), "a kind is registered twice");
    }

    #[test]
    fn the_registry_and_the_model_schema_list_the_same_edits() {
        let schema: serde_json::Value = serde_json::from_str(include_str!("assistant.schema.json")).unwrap();
        let mut in_schema = BTreeSet::new();
        fn walk(v: &serde_json::Value, out: &mut BTreeSet<String>) {
            if let Some(k) = v.pointer("/properties/kind/const").and_then(|k| k.as_str()) { out.insert(k.to_owned()); }
            match v {
                serde_json::Value::Object(m) => m.values().for_each(|c| walk(c, out)),
                serde_json::Value::Array(a) => a.iter().for_each(|c| walk(c, out)),
                _ => {}
            }
        }
        walk(&schema, &mut in_schema);
        let offered: BTreeSet<String> = TOOLS.iter().filter(|t| t.offered).map(|t| t.kind.to_owned()).collect();
        assert_eq!(in_schema, offered, "schema and registry disagree");
        // Songwriting stays out of reach of the model.
        assert!(!prompt().contains("add_lyric"));
        assert!(TOOLS.iter().any(|t| t.kind == "add_lyric" && !t.offered));
    }

    #[test]
    fn every_planner_action_has_a_hint_and_every_hint_a_real_action() {
        let schema: serde_json::Value = serde_json::from_str(&crate::worker_plan::schema()).unwrap();
        let actions: BTreeSet<String> = schema["properties"]["steps"]["items"]["oneOf"].as_array().unwrap().iter()
            .map(|c| c["properties"]["action"]["enum"][0].as_str().unwrap().to_owned()).collect();
        let hinted: BTreeSet<String> = PLANNER_HINTS.iter().map(|(n, _)| (*n).to_owned()).collect();
        assert_eq!(actions, hinted, "planner actions and hints disagree");
        assert!(PLANNER_HINTS.iter().all(|(_, h)| h.len() > 10));
    }

    #[test]
    fn the_prompt_names_every_offered_tool_with_a_hint() {
        let p = prompt();
        for t in TOOLS.iter().filter(|t| t.offered) {
            assert!(p.contains(t.kind) && p.contains(t.example), "{}", t.kind);
            assert!(t.use_when.len() > 10, "{} needs a use_when hint", t.kind);
        }
    }
}
