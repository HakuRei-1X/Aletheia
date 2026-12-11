//! Shared style and motion edits for the Studio Look page.
use crate::{
    color, fonts,
    items::Item,
    model::{Lyric, LyricFill, LyricKeyframe, Project, Style, TextLook, VerticalPosition, TEXT_FX_PRESETS},
    text_presets::{self, PresetScope},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;

const MAX_LOOKS: usize = 6;
const MAX_KEYS: usize = 64;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Target {
    Main,
    Look { index: usize },
    Line { index: usize },
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Edit {
    Set { target: Target, key: String, value: Value },
    EffectPreset { name: String },
    StylePreset { name: String, scope: PresetScope },
    VideoFill { target: Target, path: PathBuf },
    AddLook,
    ImportLooks { looks: Vec<TextLook> },
    RenameLook { index: usize, name: String },
    RemoveLook { index: usize },
    AssignLook { line: usize, look: Option<usize> },
    ResetLine { line: usize },
    MoveCaption { line: usize, anchor: [f32; 2] },
    ResetCaptionPositions,
    AddKey { line: usize, playhead: f64 },
    SetKey { line: usize, index: usize, key: String, value: Value },
    RemoveKey { line: usize, index: usize },
    ClearKeys { line: usize },
    MotionPreset { line: usize, name: String },
}

#[derive(Clone, Copy, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Control {
    Number { min: f64, max: f64, step: f64, unit: &'static str },
    Toggle,
    Color,
    Select { options: &'static [(&'static str, &'static str)] },
}

struct Spec {
    key: &'static str,
    label: &'static str,
    section: &'static str,
    control: Control,
}

#[derive(Serialize)]
struct Field {
    key: &'static str,
    label: &'static str,
    section: &'static str,
    control: Control,
    value: Value,
}

#[derive(Serialize)]
struct StyleView {
    fields: Vec<Field>,
    fill_video: Option<String>,
}

#[derive(Serialize)]
struct SavedLook {
    name: String,
    style: StyleView,
}

#[derive(Serialize)]
struct LineView {
    index: usize,
    look: Option<usize>,
    style: StyleView,
    text: String,
    length: f64,
    has_overrides: bool,
    keyframes: Vec<LyricKeyframe>,
}

#[derive(Serialize)]
struct PresetGroup<'a> {
    name: &'a str,
    presets: Vec<&'a str>,
}

#[derive(Serialize)]
pub struct View {
    main: StyleView,
    looks: Vec<SavedLook>,
    line: Option<LineView>,
    locked: bool,
    max_looks: usize,
    max_keys: usize,
    fonts: &'static [&'static str],
    effect_presets: &'static [&'static str],
    style_presets: Vec<PresetGroup<'static>>,
}

macro_rules! fields {
    ($($section:literal => [$($key:literal, $label:literal, $kind:ident $(($($args:tt)*))?;)*]),* $(,)?) => {
        &[$($(Spec { key: $key, label: $label, section: $section, control: fields!(@control $kind $($($args)*)?) },)*)*]
    };
    (@control flag) => { Control::Toggle };
    (@control color) => { Control::Color };
    (@control num $min:expr, $max:expr, $step:expr, $unit:literal) => {
        Control::Number { min: $min, max: $max, step: $step, unit: $unit }
    };
    (@control select $options:expr) => { Control::Select { options: $options } };
}

const COMMON: &[Spec] = fields! {
    "Typography" => [
        "size", "Font size", num(6.0, 320.0, 1.0, "px");
        "bold", "Bold", flag;
        "italic", "Italic", flag;
        "uppercase", "All caps", flag;
        "text_color", "Text color", color;
    ],
    "Layout & position" => [
        "layout", "Lyric row layout", select(&[("normal", "Original"), ("stack3", "3 rows"), ("stack2", "2 rows"), ("single", "Single row")]);
        "horizontal", "Horizontal", select(&[("left", "Left"), ("center", "Center"), ("right", "Right")]);
        "vertical", "Vertical", select(&[("top", "Top"), ("middle", "Middle"), ("bottom", "Bottom")]);
        "margin", "Margin", num(0.0, 30.0, 0.5, "%");
        "custom_position", "Custom position", flag;
        "anchor_x", "Horizontal position", num(0.0, 100.0, 0.5, "%");
        "anchor_y", "Vertical position", num(0.0, 100.0, 0.5, "%");
        "fade_ms", "Caption fade", num(0.0, 2000.0, 1.0, "ms");
    ],
    "Shading & foreground" => [
        "fill_type", "Glyph fill", select(&[("solid", "Solid"), ("gradient", "Gradient"), ("video", "Video…")]);
        "fill_start", "Gradient left", color;
        "fill_end", "Gradient right", color;
        "behind_subject", "Behind masked foreground", flag;
        "outline_enabled", "Outline", flag;
        "outline", "Outline width", num(0.0, 30.0, 0.5, "px");
        "outline_color", "Outline color", color;
        "glow", "Neon glow", flag;
        "glow_size", "Glow size", num(0.0, 20.0, 0.5, "px");
        "glow_color", "Glow color", color;
    ],
    "Animation" => [
        "animation", "Motion preset", select(&[("none", "None"), ("fade_in", "Fade in"), ("pop", "Impact pop"), ("rise", "Rise up"), ("slide_left", "Slide from right"), ("slide_right", "Slide from left"), ("float", "Gentle float"), ("drift_left", "Drift left"), ("drift_right", "Drift right"), ("zoom_out", "Zoom settle"), ("fade_out", "Fade out"), ("exit_up", "Exit upward")]);
        "animation_seconds", "Transition", num(0.1, 3.0, 0.05, "s");
        "reveal", "Animate each", select(&[("none", "Whole line (off)"), ("letter", "Letter"), ("word", "Word")]);
        "reveal_order", "Reveal order", select(&[("seq", "Left to right"), ("random", "Scrambled")]);
        "reveal_span", "Reveal time", num(10.0, 100.0, 1.0, "%");
        "reveal_fade_ms", "Fade per unit", num(1.0, 2000.0, 1.0, "ms");
        "reveal_out", "Fade out the same way", flag;
    ],
};

const MAIN_ONLY: &[Spec] = fields! {
    "Typography" => [
        "text_opacity", "Text opacity", num(0.0, 100.0, 1.0, "%");
        "letter_fill", "Letter fill", num(0.0, 100.0, 1.0, "%");
        "text_blur", "Text blur", num(0.0, 6.0, 0.5, "px");
    ],
    "Shading & foreground" => [
        "outline_opacity", "Outline opacity", num(0.0, 100.0, 1.0, "%");
        "shadow", "Shadow size", num(0.0, 8.0, 0.1, "px");
        "shadow_opacity", "Shadow opacity", num(0.0, 100.0, 1.0, "%");
        "glow_opacity", "Glow opacity", num(0.0, 100.0, 1.0, "%");
    ],
    "Background" => [
        "background", "Background", select(&[("none", "None"), ("card", "Caption card"), ("panel", "Adjustable panel")]);
        "panel_color", "Background color", color;
        "panel_opacity", "Background opacity", num(0.0, 100.0, 1.0, "%");
        "panel_width_pct", "Panel width", num(10.0, 100.0, 1.0, "%");
        "panel_height_pct", "Panel height", num(10.0, 100.0, 1.0, "%");
        "card_padding_pct", "Card padding", num(0.5, 8.0, 0.1, "%");
    ],
    "Text effects" => [
        "fx.entrance", "Entrance", select(&[("none", "None"), ("blur_in", "Blur in"), ("scale_pop", "Scale pop"), ("word_pop", "Word pop")]);
        "fx.fill", "Effect fill", select(&[("solid", "Solid"), ("gradient", "Gradient"), ("chrome", "Chrome")]);
        "fx.gradient_top", "Gradient top", color;
        "fx.gradient_bottom", "Gradient bottom", color;
        "fx.karaoke", "Karaoke sweep", flag;
        "fx.karaoke_color", "Sung color", color;
        "fx.flicker", "Neon flicker", num(0.0, 100.0, 1.0, "%");
        "fx.beat_pulse", "Beat pulse", num(0.0, 100.0, 1.0, "%");
        "fx.rgb_split", "RGB split", num(0.0, 100.0, 1.0, "%");
        "fx.jitter", "Jitter", num(0.0, 100.0, 1.0, "%");
        "fx.scanlines", "Scanlines", num(0.0, 100.0, 1.0, "%");
        "fx.wave", "Wave", num(0.0, 100.0, 1.0, "%");
        "fx.drift_3d", "3D drift", num(0.0, 100.0, 1.0, "%");
    ],
};

fn specs(main: bool) -> impl Iterator<Item = &'static Spec> {
    COMMON.iter().chain(MAIN_ONLY.iter().filter(move |_| main))
}

fn rgb_hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn picker_color(raw: Option<&str>, fallback: &str) -> Value {
    json!(raw.and_then(color::from_hex).map(|[r, g, b, _]| rgb_hex([r, g, b]))
        .unwrap_or_else(|| fallback.to_owned()))
}

fn key_value<'a>(style: &'a Value, key: &str) -> &'a Value {
    if let Some(fx) = key.strip_prefix("fx.") { &style["fx"][fx] } else { &style[key] }
}

fn field_value(style: &Style, serialized: &Value, spec: &Spec) -> Option<Value> {
    let fill = match &style.fill {
        LyricFill::Solid => "solid",
        LyricFill::Gradient(..) => "gradient",
        LyricFill::Video(_) => "video",
    };
    let value = match spec.key {
        "vertical" => json!(style.vertical_position()),
        "fill_type" => json!(fill),
        "fill_start" | "fill_end" => {
            let LyricFill::Gradient(left, right) = style.fill else { return None };
            json!(rgb_hex(if spec.key == "fill_start" { left } else { right }))
        }
        "custom_position" => json!(style.text_position_pct.is_some()),
        "anchor_x" | "anchor_y" => {
            let [x, y] = style.text_position_pct?;
            json!(if spec.key == "anchor_x" { x } else { y })
        }
        "background" => json!(if style.white_panel { "panel" } else if style.caption_card { "card" } else { "none" }),
        "panel_color" | "panel_opacity" if !style.white_panel && !style.caption_card => return None,
        "panel_width_pct" | "panel_height_pct" if !style.white_panel => return None,
        "card_padding_pct" if style.white_panel || !style.caption_card => return None,
        "fx.gradient_top" | "fx.gradient_bottom" if style.fx.fill != "gradient" => return None,
        "fx.karaoke_color" if !style.fx.karaoke => return None,
        "reveal_order" | "reveal_span" | "reveal_fade_ms" | "reveal_out" if style.reveal == "none" => return None,
        "outline" | "outline_color" | "outline_opacity" if !style.outline_enabled => return None,
        "glow_size" | "glow_color" | "glow_opacity" if !style.glow => return None,
        "shadow_opacity" if style.shadow <= 0.0 => return None,
        _ => key_value(serialized, spec.key).clone(),
    };
    if matches!(spec.control, Control::Color) {
        let fallback = match spec.key {
            "text_color" if !style.white_text => "#000000",
            "outline_color" => "#000000",
            "glow_color" => "#a58afe",
            _ => "#ffffff",
        };
        Some(picker_color(value.as_str(), fallback))
    } else {
        Some(value)
    }
}

fn style_view(style: &Style, main: bool) -> StyleView {
    let serialized = serde_json::to_value(style).expect("style serializes");
    // The font family can come from an older imported project. Keep it selected.
    let mut fields = vec![Field {
        key: "font", label: "Font family", section: "Typography",
        control: Control::Select { options: &[] }, value: serialized["font"].clone(),
    }];
    fields.extend(specs(main).filter_map(|spec| {
        let value = field_value(style, &serialized, spec)?;
        let control = match spec.control {
            Control::Number { min, max, step, unit } if spec.key == "size" => Control::Number {
                min, max: max.max(f64::from(style.size)), step, unit,
            },
            control => control,
        };
        Some(Field { key: spec.key, label: spec.label, section: spec.section, control, value })
    }));
    let fill_video = match &style.fill {
        LyricFill::Video(path) => Some(path.file_name().unwrap_or_default().to_string_lossy().into_owned()),
        _ => None,
    };
    StyleView { fields, fill_video }
}

pub fn view(project: &Project, selected: Option<Item>) -> View {
    let line = match selected {
        Some(Item::Lyric(index)) => project.lyrics.get(index).map(|line| LineView {
            index,
            look: line.look.filter(|&look| look < project.text_looks.len()),
            style: style_view(&line_style(project, line), false),
            text: line.text.clone(),
            keyframes: line.keyframes.clone(),
            length: (line.end - line.start).max(0.0),
            has_overrides: line.color.is_some() || !line.look_overrides.is_empty(),
        }),
        _ => None,
    };
    let mut style_presets: Vec<_> = text_presets::original_pages().iter().map(|group| PresetGroup {
        name: &group.name,
        presets: group.presets.iter().map(|preset| preset.name.as_str()).collect(),
    }).collect();
    style_presets.push(PresetGroup {
        name: "Native presets",
        presets: text_presets::NATIVE_PRESETS.iter().map(|preset| preset.name).collect(),
    });
    View {
        main: style_view(&project.style, true),
        looks: project.text_looks.iter().map(|look| {
            let mut style = project.style.clone();
            look.settings.apply_to(&mut style);
            SavedLook { name: look.name.clone(), style: style_view(&style, false) }
        }).collect(),
        line,
        locked: project.lock_lyrics,
        max_looks: MAX_LOOKS,
        max_keys: MAX_KEYS,
        fonts: &fonts::SYSTEM_FONTS,
        effect_presets: &TEXT_FX_PRESETS,
        style_presets,
    }
}

fn line_style(project: &Project, lyric: &Lyric) -> Style {
    let mut style = project.lyric_style(lyric);
    if let Some(color) = &lyric.color { style.text_color.clone_from(color); }
    style
}

fn line_for_edit(project: &mut Project, index: usize) -> Result<&mut Lyric, String> {
    if project.lock_lyrics { return Err("Unlock lyrics to edit the line.".into()); }
    project.lyrics.get_mut(index).ok_or_else(|| "The selected lyric is gone.".into())
}

fn effective_style(project: &Project, target: Target) -> Result<Style, String> {
    match target {
        Target::Main => Ok(project.style.clone()),
        Target::Look { index } => project.text_look_style(index).ok_or_else(|| "That text look is gone.".into()),
        Target::Line { index } => project.lyrics.get(index).map(|lyric| line_style(project, lyric))
            .ok_or_else(|| "The selected lyric is gone.".into()),
    }
}

fn store_style(project: &mut Project, target: Target, before: &Style, after: Style) -> Result<bool, String> {
    if serde_json::to_value(before).ok() == serde_json::to_value(&after).ok() { return Ok(false); }
    match target {
        Target::Main => project.style = after,
        Target::Look { index } => project.text_looks[index].settings.update_from_edit(before, &after),
        Target::Line { index } => {
            let line = line_for_edit(project, index)?;
            line.look_overrides.update_from_edit(before, &after);
            if before.text_color != after.text_color { line.color = None; }
        }
    }
    Ok(true)
}

fn number(value: &Value) -> Result<f64, String> {
    value.as_f64().filter(|n| n.is_finite()).ok_or_else(|| "Enter a number.".into())
}

fn set_style(project: &mut Project, target: Target, key: &str, value: Value) -> Result<bool, String> {
    let before = effective_style(project, target)?;
    let mut after = before.clone();
    if key == "font" {
        let font = value.as_str().filter(|font| fonts::SYSTEM_FONTS.contains(font))
            .ok_or("Choose a listed font family.")?;
        after.font = font.to_owned();
        return store_style(project, target, &before, after);
    }
    let spec = specs(matches!(target, Target::Main)).find(|spec| spec.key == key).ok_or("Unknown text setting.")?;
    let value = match spec.control {
        Control::Number { min, max, .. } => {
            let max = if key == "size" { max.max(f64::from(before.size)) } else { max };
            json!(number(&value)?.clamp(min, max))
        }
        Control::Toggle => json!(value.as_bool().ok_or("Expected an on/off value.")?),
        Control::Color => {
            let hex = value.as_str().filter(|hex| hex.len() == 7 && color::from_hex(hex).is_some())
                .ok_or("Choose an RGB color.")?;
            json!(hex.to_ascii_lowercase())
        }
        Control::Select { options } => {
            let value = value.as_str().filter(|value| options.iter().any(|(id, _)| id == value))
                .ok_or("Choose a listed option.")?;
            json!(value)
        }
    };
    match key {
        "custom_position" => after.text_position_pct = value.as_bool().unwrap_or(false).then(|| before.anchor_pct()),
        "anchor_x" | "anchor_y" => {
            let mut point = before.anchor_pct();
            point[usize::from(key == "anchor_y")] = number(&value)? as f32;
            after.text_position_pct = Some(point);
        }
        "fill_type" => match value.as_str() {
            Some("solid") => after.fill = LyricFill::Solid,
            Some("gradient") if !matches!(before.fill, LyricFill::Gradient(..)) => {
                after.fill = LyricFill::Gradient([178, 110, 255], [103, 224, 255]);
            }
            Some("video") if !matches!(before.fill, LyricFill::Video(_)) => return Err("Choose a video file for the fill.".into()),
            _ => {}
        },
        "fill_start" | "fill_end" => {
            let LyricFill::Gradient(left, right) = &mut after.fill else { return Err("Choose Gradient first.".into()); };
            let [r, g, b, _] = value.as_str().and_then(color::from_hex).ok_or("Choose an RGB color.")?;
            if key == "fill_start" { *left = [r, g, b]; } else { *right = [r, g, b]; }
        }
        "background" => {
            after.white_panel = value == "panel";
            after.caption_card = value == "card";
        }
        _ => {
            let mut serialized = serde_json::to_value(&before).map_err(|error| error.to_string())?;
            if let Some(fx) = key.strip_prefix("fx.") {
                serialized["fx"][fx] = value;
            } else if key == "fade_ms" {
                serialized[key] = json!(number(&value)?.round() as u32);
            } else {
                serialized[key] = value;
            }
            after = serde_json::from_value(serialized).map_err(|error| error.to_string())?;
            if matches!(key, "horizontal" | "vertical" | "margin") {
                let vertical = after.vertical_position();
                after.vertical = Some(vertical);
                after.center = vertical == VerticalPosition::Middle;
                after.text_position_pct = None;
            }
            if key == "fx.entrance" && after.fx.entrance == "word_pop" { after.reveal = "word".into(); }
        }
    }
    store_style(project, target, &before, after)
}

fn name_for_look(project: &Project, name: &str, skip: Option<usize>) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 80 { return Err("Enter a name from 1 to 80 characters.".into()); }
    if project.text_looks.iter().enumerate().any(|(index, look)| Some(index) != skip && look.name.eq_ignore_ascii_case(name)) {
        return Err(format!("A text look named {name} already exists."));
    }
    Ok(name.to_owned())
}

fn add_looks(project: &mut Project, mut looks: Vec<TextLook>) -> Result<bool, String> {
    if looks.is_empty() { return Err("The file has no saved text looks.".into()); }
    let previous = project.text_looks.len();
    if looks.len() > MAX_LOOKS.saturating_sub(previous) { return Err("A project can hold up to six extra looks.".into()); }
    for look in &mut looks {
        look.name = name_for_look(project, &look.name, None)?;
    }
    for (index, look) in looks.iter().enumerate() {
        if looks[..index].iter().any(|other| other.name.eq_ignore_ascii_case(&look.name)) {
            return Err(format!("The file contains more than one look named {}.", look.name));
        }
    }
    for line in &mut project.lyrics {
        if line.look.is_some_and(|index| index >= previous) { line.look = None; }
    }
    project.text_looks.extend(looks);
    Ok(true)
}

fn fit_time(line: &Lyric, time: f64) -> f64 {
    time.clamp(0.0, (line.end - line.start).max(0.0))
}

fn same_time(a: f64, b: f64) -> bool { (a - b).abs() < 0.0001 }

fn set_key(line: &mut Lyric, index: usize, key: &str, value: Value) -> Result<bool, String> {
    let old = line.keyframes.get(index).ok_or("That keyframe is gone.")?;
    let mut next = old.clone();
    match key {
        "time" => {
            let time = fit_time(line, number(&value)?);
            if line.keyframes.iter().enumerate().any(|(i, frame)| i != index && same_time(frame.time, time)) {
                return Err("There is already a keyframe at that time.".into());
            }
            next.time = time;
        }
        "x_pct" => next.x_pct = number(&value)?.clamp(-100.0, 200.0) as f32,
        "y_pct" => next.y_pct = number(&value)?.clamp(-100.0, 200.0) as f32,
        "scale_pct" => next.scale_pct = number(&value)?.clamp(1.0, 300.0) as f32,
        "opacity_pct" => next.opacity_pct = number(&value)?.clamp(0.0, 100.0) as f32,
        "rotation_deg" => next.rotation_deg = number(&value)?.clamp(-360.0, 360.0) as f32,
        "easing" => next.easing = value.as_str().filter(|value| matches!(*value, "linear" | "in" | "out" | "inout" | "hold"))
            .ok_or("Choose a listed easing curve.")?.to_owned(),
        _ => return Err("Unknown lyric keyframe setting.".into()),
    }
    if serde_json::to_value(old).ok() == serde_json::to_value(&next).ok() { return Ok(false); }
    line.keyframes[index] = next;
    line.keyframes.sort_by(|a, b| a.time.total_cmp(&b.time));
    Ok(true)
}

fn apply_key_preset(line: &mut Lyric, preset: &str, [x, y]: [f32; 2]) -> Result<bool, String> {
    let length = (line.end - line.start).max(0.0);
    if length < 0.01 { return Err("This lyric is too short for a motion preset.".into()); }
    let base = LyricKeyframe { x_pct: x, y_pct: y, ..Default::default() };
    let keys = match preset {
        "slide_in" => vec![
            LyricKeyframe { x_pct: x - 35.0, opacity_pct: 0.0, easing: "out".into(), ..base.clone() },
            LyricKeyframe { time: length.min(0.35), ..base },
        ],
        "impact_zoom" => vec![
            LyricKeyframe { scale_pct: 65.0, opacity_pct: 0.0, easing: "out".into(), ..base.clone() },
            LyricKeyframe { time: length.min(0.22), ..base },
        ],
        "fade_out" => {
            let fade_start = (length - 0.35).max(0.0);
            let mut keys = vec![base.clone()];
            if fade_start > 0.0 { keys.push(LyricKeyframe { time: fade_start, ..base.clone() }); }
            keys.push(LyricKeyframe { time: length, opacity_pct: 0.0, ..base });
            keys
        }
        _ => return Err("Unknown lyric motion preset.".into()),
    };
    if serde_json::to_value(&line.keyframes).ok() == serde_json::to_value(&keys).ok() { return Ok(false); }
    line.keyframes = keys;
    Ok(true)
}

pub fn apply(project: &mut Project, edit: Edit) -> Result<bool, String> {
    match edit {
        Edit::Set { target, key, value } => set_style(project, target, &key, value),
        Edit::MoveCaption { line, anchor } => Ok(project.move_caption_anchor(line, anchor)),
        Edit::ResetCaptionPositions => Ok(!project.lock_lyrics && project.reset_text_positions()),
        Edit::EffectPreset { name } => {
            if !TEXT_FX_PRESETS.contains(&name.as_str()) { return Err("Unknown text effect preset.".into()); }
            let before = project.style.clone();
            let mut after = before.clone();
            after.apply_text_fx(&name);
            store_style(project, Target::Main, &before, after)
        }
        Edit::StylePreset { name, scope } => {
            if let Some(preset) = text_presets::original_pages().iter().flat_map(|page| &page.presets).find(|preset| preset.name == name) {
                preset.apply(project, &scope);
            } else if let Some(preset) = text_presets::NATIVE_PRESETS.iter().find(|preset| preset.name == name) {
                preset.apply(project, &scope);
            } else {
                return Err("Unknown caption preset.".into());
            }
            Ok(true)
        }
        Edit::VideoFill { target, path } => {
            if !path.is_file() { return Err("Choose an existing video file.".into()); }
            let before = effective_style(project, target)?;
            let mut after = before.clone();
            after.fill = LyricFill::Video(path);
            store_style(project, target, &before, after)
        }
        Edit::AddLook => {
            if project.text_looks.len() >= MAX_LOOKS { return Err("A project can hold up to six extra looks.".into()); }
            project.add_text_look();
            Ok(true)
        }
        Edit::ImportLooks { looks } => add_looks(project, looks),
        Edit::RenameLook { index, name } => {
            let name = name_for_look(project, &name, Some(index))?;
            let look = project.text_looks.get_mut(index).ok_or("That text look is gone.")?;
            if look.name == name { return Ok(false); }
            look.name = name;
            Ok(true)
        }
        Edit::RemoveLook { index } => {
            if project.lock_lyrics { return Err("Unlock lyrics to remove a text look.".into()); }
            Ok(project.remove_text_look(index))
        }
        Edit::AssignLook { line, look } => {
            if look.is_some_and(|index| index >= project.text_looks.len()) { return Err("That text look is gone.".into()); }
            let line = line_for_edit(project, line)?;
            if line.look == look { return Ok(false); }
            line.look = look;
            Ok(true)
        }
        Edit::ResetLine { line } => {
            let line = line_for_edit(project, line)?;
            let changed = line.color.take().is_some() || !line.look_overrides.is_empty();
            line.look_overrides = Default::default();
            Ok(changed)
        }
        Edit::AddKey { line, playhead } => {
            let [x, y] = effective_style(project, Target::Line { index: line })?.anchor_pct();
            let line = line_for_edit(project, line)?;
            let time = fit_time(line, playhead - line.start);
            if line.keyframes.iter().any(|key| same_time(key.time, time)) { return Ok(false); }
            if line.keyframes.len() >= MAX_KEYS { return Err("This line has the maximum of 64 keyframes.".into()); }
            let key = line.keyframes.last().cloned().unwrap_or_else(|| LyricKeyframe {
                x_pct: x, y_pct: y, ..Default::default()
            });
            line.keyframes.push(LyricKeyframe { time, ..key });
            line.keyframes.sort_by(|a, b| a.time.total_cmp(&b.time));
            Ok(true)
        }
        Edit::SetKey { line, index, key, value } => set_key(line_for_edit(project, line)?, index, &key, value),
        Edit::RemoveKey { line, index } => {
            let keys = &mut line_for_edit(project, line)?.keyframes;
            if index >= keys.len() { return Ok(false); }
            keys.remove(index);
            Ok(true)
        }
        Edit::ClearKeys { line } => {
            let keys = &mut line_for_edit(project, line)?.keyframes;
            let changed = !keys.is_empty();
            keys.clear();
            Ok(changed)
        }
        Edit::MotionPreset { line, name } => {
            let anchor = effective_style(project, Target::Line { index: line })?.anchor_pct();
            apply_key_preset(line_for_edit(project, line)?, &name, anchor)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> Project {
        serde_json::from_value(json!({
            "lyrics": [{"text":"Line", "start":2.0, "end":3.0, "color":"#ff0000"}]
        })).unwrap()
    }

    #[test]
    fn editing_saved_style_preserves_inheritance_and_line_reset_keeps_assignment() {
        let mut project = project();
        apply(&mut project, Edit::AddLook).unwrap();
        apply(&mut project, Edit::AssignLook { line: 0, look: Some(0) }).unwrap();
        set_style(&mut project, Target::Look { index: 0 }, "vertical", json!("top")).unwrap();
        set_style(&mut project, Target::Look { index: 0 }, "anchor_x", json!(25)).unwrap();
        set_style(&mut project, Target::Main, "text_blur", json!(4)).unwrap();
        let look = project.text_look_style(0).unwrap();
        assert_eq!(look.text_blur, 4.0);
        assert_eq!(look.anchor_pct(), [25.0, 7.0]);
        set_style(&mut project, Target::Line { index: 0 }, "text_color", json!("#0000ff")).unwrap();
        assert!(project.lyrics[0].color.is_none());
        assert_eq!(line_style(&project, &project.lyrics[0]).text_color, "#0000ff");
        apply(&mut project, Edit::ResetLine { line: 0 }).unwrap();
        assert_eq!(project.lyrics[0].look, Some(0));
        assert!(project.lyrics[0].look_overrides.is_empty());
        apply(&mut project, Edit::RemoveLook { index: 0 }).unwrap();
        assert_eq!(project.lyrics[0].look, None);
    }

    #[test]
    fn effect_presets_stack_and_background_modes_are_exclusive() {
        let mut project = project();
        for name in ["Neon sign", "Glitch", "Word pop"] {
            apply(&mut project, Edit::EffectPreset { name: name.into() }).unwrap();
        }
        assert!(project.style.glow && project.style.fx.rgb_split > 0.0);
        assert_eq!(project.style.reveal, "word");
        set_style(&mut project, Target::Main, "background", json!("panel")).unwrap();
        set_style(&mut project, Target::Main, "background", json!("card")).unwrap();
        assert!(project.style.caption_card && !project.style.white_panel);
        set_style(&mut project, Target::Main, "fill_type", json!("gradient")).unwrap();
        set_style(&mut project, Target::Main, "fill_start", json!("#ffffff")).unwrap();
        assert!(matches!(project.style.fill, LyricFill::Gradient([255, 255, 255], _)));
    }

    #[test]
    fn locked_lyrics_reject_assignment_edits_and_keyframes() {
        let mut project = project();
        project.lock_lyrics = true;
        assert!(apply(&mut project, Edit::AssignLook { line: 0, look: None }).is_err());
        assert!(set_style(&mut project, Target::Line { index: 0 }, "bold", json!(false)).is_err());
        assert!(apply(&mut project, Edit::AddKey { line: 0, playhead: 2.5 }).is_err());
        assert!(project.lyrics[0].keyframes.is_empty());
        assert!(project.lyrics[0].look_overrides.is_empty());
    }

    #[test]
    fn canvas_drag_uses_inherited_scope_and_preserves_motion_and_lock() {
        use crate::model::TextAnchor;
        let mut project = project();
        let drag = |project: &mut Project, anchor| apply(project, Edit::MoveCaption { line: 0, anchor }).unwrap();
        assert!(drag(&mut project, [40.0, 50.0]));
        assert_eq!(project.style.text_position_pct, Some([40.0, 50.0]));
        let look = project.add_text_look();
        project.lyrics[0].look = Some(look);
        assert!(drag(&mut project, [60.0, 30.0]));
        assert_eq!(project.text_look_style(look).unwrap().anchor_pct(), [60.0, 30.0]);
        project.lyrics[0].look_overrides.anchor = Some(TextAnchor::Alignment);
        assert!(drag(&mut project, [20.0, 30.0]));
        assert_eq!(project.lyric_style(&project.lyrics[0]).anchor_pct(), [20.0, 30.0]);
        assert_eq!(project.text_look_style(look).unwrap().anchor_pct(), [60.0, 30.0]);
        project.lyrics[0].keyframes.push(LyricKeyframe::default());
        assert!(!drag(&mut project, [33.0, 44.0]));
        project.lock_lyrics = true;
        assert!(!apply(&mut project, Edit::ResetCaptionPositions).unwrap());
        project.lock_lyrics = false;
        assert!(apply(&mut project, Edit::ResetCaptionPositions).unwrap());
        assert!(project.style.text_position_pct.is_none());
        assert!(project.text_looks[look].settings.anchor.is_none());
        assert!(project.lyrics[0].look_overrides.anchor.is_none());
        assert_eq!(project.lyrics[0].keyframes.len(), 1);
    }

    #[test]
    fn keyframes_are_relative_to_the_lyric_and_keep_one_pose_per_time() {
        let mut project = project();
        assert!(apply(&mut project, Edit::AddKey { line: 0, playhead: 2.75 }).unwrap());
        assert!(apply(&mut project, Edit::AddKey { line: 0, playhead: 1.0 }).unwrap());
        assert!(!apply(&mut project, Edit::AddKey { line: 0, playhead: 2.75 }).unwrap());
        assert_eq!(project.lyrics[0].keyframes.iter().map(|frame| frame.time).collect::<Vec<_>>(), [0.0, 0.75]);
        assert!(apply(&mut project, Edit::SetKey { line: 0, index: 0, key: "time".into(), value: json!(0.75) }).is_err());
        assert!(apply(&mut project, Edit::MotionPreset { line: 0, name: "fade_out".into() }).unwrap());
        assert_eq!(project.lyrics[0].keyframes.last().unwrap().opacity_pct, 0.0);
        assert!(crate::keyframe::pose(&project.lyrics[0], 0.99).unwrap().opacity_pct < 10.0);
    }

    #[test]
    fn importing_duplicate_named_looks_does_not_partially_change_the_project() {
        let mut project = project();
        let looks = serde_json::from_value(json!([{"name":"Warm","settings":{}},{"name":"warm","settings":{}}])).unwrap();
        assert!(apply(&mut project, Edit::ImportLooks { looks }).is_err());
        assert!(project.text_looks.is_empty());
    }
}
