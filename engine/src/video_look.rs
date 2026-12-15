//! Studio controls for the shared picture, motion blur and timed effects.
use crate::{
    beats,
    effects::{self, Adjustment, VideoEffects},
    inspect::{Control, Inspection, Property},
    items::Item,
    model::Project,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const MAX_ADJUSTMENT_TIME: f64 = 36_000.0;
const MIN_ADJUSTMENT_LENGTH: f64 = 0.02;

#[derive(Serialize)]
pub struct View {
    picture: Inspection,
    motion: Inspection,
    adjustment: Option<Inspection>,
    looks: &'static [&'static str],
    active_look: Option<&'static str>,
    impacts: Vec<&'static str>,
    show_adjustments: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Edit {
    SetGrade { key: String, value: Value },
    ApplyLook { name: String },
    SetMotion { key: String, value: Value },
    ShowAdjustments { show: bool },
    AddAdjustment { at: f64 },
    AddImpact { name: String, at: f64, on_beats: bool },
    SetAdjustment { index: usize, key: String, value: Value },
}

enum Field<T> {
    Number {
        control: fn(&T) -> Control,
        get: fn(&T) -> f64,
        get_mut: fn(&mut T) -> &mut f64,
    },
    Toggle {
        get: fn(&T) -> bool,
        get_mut: fn(&mut T) -> &mut bool,
    },
    Color {
        get: fn(&T) -> &str,
        get_mut: fn(&mut T) -> &mut String,
    },
}

struct Setting<T> {
    key: &'static str,
    label: &'static str,
    section: &'static str,
    field: Field<T>,
}

impl<T> Setting<T> {
    fn property(&self, target: &T) -> Property {
        let (control, value) = match self.field {
            Field::Number { control, get, .. } => (control(target), json!(get(target))),
            Field::Toggle { get, .. } => (Control::Toggle, json!(get(target))),
            Field::Color { get, .. } => {
                let hex = get(target);
                let display = rgb_hex(hex);
                (Control::Color, json!(display.as_deref().unwrap_or(hex)))
            }
        };
        Property { key: self.key, label: self.label, section: self.section, control, value }
    }

    fn set(&self, target: &mut T, value: &Value) -> Result<bool, String> {
        match self.field {
            Field::Number { control, get_mut, .. } => {
                let Control::Number { min, max, .. } = control(target) else {
                    unreachable!("number field control");
                };
                Ok(replace(get_mut(target), number_value(value, min, max)?))
            }
            Field::Toggle { get_mut, .. } => Ok(replace(get_mut(target), bool_value(value)?)),
            Field::Color { get_mut, .. } => {
                let hex = value.as_str().and_then(rgb_hex).ok_or("Expected a hex color.")?;
                Ok(replace(get_mut(target), hex))
            }
        }
    }
}

macro_rules! setting {
    ($key:ident, $label:literal, $section:literal, number |$target:tt| $min:expr, $max:expr, $step:literal, $unit:literal) => {
        Setting {
            key: stringify!($key),
            label: $label,
            section: $section,
            field: Field::Number {
                control: |$target| Control::Number { min: $min, max: $max, step: $step, unit: $unit },
                get: |item| item.$key,
                get_mut: |item| &mut item.$key,
            },
        }
    };
    ($key:ident, $label:literal, $section:literal, Toggle) => {
        Setting {
            key: stringify!($key),
            label: $label,
            section: $section,
            field: Field::Toggle { get: |item| item.$key, get_mut: |item| &mut item.$key },
        }
    };
    ($key:ident, $label:literal, $section:literal, Color) => {
        Setting {
            key: stringify!($key),
            label: $label,
            section: $section,
            field: Field::Color { get: |item| &item.$key, get_mut: |item| &mut item.$key },
        }
    };
}

const PICTURE: &[Setting<VideoEffects>] = &[
    setting!(blur, "Blur", "Grade", number |_| 0.0, 20.0, 0.5, ""),
    setting!(saturation, "Saturation", "Grade", number |_| 0.0, 300.0, 1.0, "%"),
    setting!(vibrance, "Vibrance", "Grade", number |_| 0.0, 100.0, 1.0, "%"),
    setting!(brightness, "Brightness", "Grade", number |_| -50.0, 50.0, 1.0, ""),
    setting!(contrast, "Contrast", "Grade", number |_| 50.0, 200.0, 1.0, "%"),
    setting!(temperature, "Temperature", "Grade", number |_| -100.0, 100.0, 1.0, ""),
    setting!(tint, "Tint", "Grade", number |_| -100.0, 100.0, 1.0, ""),
    setting!(hue, "Hue", "Grade", number |_| -180.0, 180.0, 1.0, "°"),
    setting!(gamma, "Gamma", "Grade", number |_| 40.0, 250.0, 1.0, "%"),
    setting!(grayscale, "Grayscale", "Grade", number |_| 0.0, 100.0, 1.0, "%"),
    setting!(sepia, "Sepia", "Grade", number |_| 0.0, 100.0, 1.0, "%"),
    setting!(invert, "Invert", "Grade", number |_| 0.0, 100.0, 1.0, "%"),
    setting!(split_tone, "Teal & orange", "Grade", number |_| 0.0, 100.0, 1.0, "%"),
    setting!(isolate, "Keep one color", "Grade", Toggle),
    setting!(isolate_color, "Color to keep", "Grade", Color),
    setting!(isolate_range, "Color range", "Grade", number |_| 1.0, 100.0, 1.0, "%"),
    setting!(vignette, "Vignette", "Film", number |_| 0.0, 100.0, 1.0, "%"),
    setting!(grain, "Grain", "Film", number |_| 0.0, 100.0, 1.0, "%"),
    setting!(sharpen, "Sharpen", "Film", number |_| 0.0, 100.0, 1.0, "%"),
    setting!(rgb_split, "RGB split", "Film", number |_| 0.0, 20.0, 1.0, ""),
    setting!(zoom, "Zoom", "Frame", number |_| 100.0, 400.0, 1.0, "%"),
    setting!(rotation, "Rotation", "Frame", number |_| -45.0, 45.0, 1.0, "°"),
    setting!(fill_corners, "Fill corners", "Frame", Toggle),
    setting!(flip_horizontally, "Flip horizontally", "Frame", Toggle),
    setting!(flip_vertically, "Flip vertically", "Frame", Toggle),
    setting!(posterize, "Posterize", "Stylize", number |_| 0.0, 16.0, 1.0, ""),
    setting!(duotone, "Duotone", "Stylize", Toggle),
    setting!(shadows, "Shadows", "Stylize", Color),
    setting!(highlights, "Highlights", "Stylize", Color),
    setting!(pixelate, "Pixelate", "Stylize", number |_| 0.0, 60.0, 1.0, ""),
    setting!(flicker, "Flicker", "Stylize", number |_| 0.0, 100.0, 1.0, "%"),
    setting!(shake, "Shake", "Stylize", number |_| 0.0, 10.0, 0.1, ""),
    setting!(shake_speed, "Shake speed", "Stylize", number |_| 10.0, 100.0, 1.0, ""),
    setting!(auto_enhance, "Auto enhance", "Effects", Toggle),
    setting!(s_curve, "S-curve contrast", "Effects", number |_| -100.0, 100.0, 1.0, "%"),
    setting!(fade, "Matte fade", "Effects", number |_| 0.0, 100.0, 1.0, "%"),
    setting!(glow, "Glow", "Effects", number |_| 0.0, 100.0, 1.0, "%"),
    setting!(dir_blur, "Directional blur", "Effects", number |_| 0.0, 60.0, 1.0, ""),
    setting!(dir_blur_angle, "Blur angle", "Effects", number |_| 0.0, 180.0, 1.0, "°"),
    setting!(tilt_shift, "Tilt-shift", "Effects", number |_| 0.0, 100.0, 1.0, "%"),
    setting!(vhs, "VHS", "Effects", number |_| 0.0, 100.0, 1.0, "%"),
    setting!(sketch, "Sketch", "Effects", number |_| 0.0, 100.0, 1.0, "%"),
    setting!(echo, "Echo trails", "Effects", number |_| 0.0, 100.0, 1.0, "%"),
    setting!(mirror_h, "Mirror left to right", "Effects", Toggle),
    setting!(mirror_v, "Mirror top to bottom", "Effects", Toggle),
    setting!(halation, "Halation", "Effects", number |_| 0.0, 100.0, 1.0, "%"),
    setting!(light_leak, "Light leak", "Effects", number |_| 0.0, 100.0, 1.0, "%"),
    setting!(crt_scanlines, "CRT scanlines", "Effects", number |_| 0.0, 100.0, 1.0, "%"),
    setting!(bulge, "Bulge / pinch", "Effects", number |_| -100.0, 100.0, 1.0, "%"),
    setting!(zoom_blur, "Zoom blur", "Effects", number |_| 0.0, 100.0, 1.0, "%"),
    setting!(edge_outline, "Neon edges", "Neon edges", Toggle),
    setting!(neon_color, "Neon color", "Neon edges", Color),
    setting!(neon_glow, "Glow", "Neon edges", number |_| 0.0, 100.0, 1.0, "%"),
    setting!(neon_detail, "Edge detail", "Neon edges", number |_| 0.0, 100.0, 1.0, "%"),
    setting!(neon_dim, "Darken picture", "Neon edges", number |_| 0.0, 100.0, 1.0, "%"),
    setting!(neon_rainbow, "Rainbow", "Neon edges", Toggle),
    setting!(neon_pulse, "Beat pulse", "Neon edges", number |_| 0.0, 100.0, 1.0, "%"),
];

const ADJUSTMENT: &[Setting<Adjustment>] = &[
    setting!(start, "Start", "Timing", number |a| 0.0, (a.end - MIN_ADJUSTMENT_LENGTH).max(0.0), 0.01, "s"),
    setting!(end, "End", "Timing", number |a| a.start + MIN_ADJUSTMENT_LENGTH, MAX_ADJUSTMENT_TIME.max(a.start + MIN_ADJUSTMENT_LENGTH), 0.01, "s"),
    setting!(brightness, "Brightness", "Color", number |_| -100.0, 100.0, 1.0, ""),
    setting!(contrast, "Contrast", "Color", number |_| 0.0, 200.0, 1.0, "%"),
    setting!(saturation, "Saturation", "Color", number |_| 0.0, 300.0, 1.0, "%"),
    setting!(hue, "Hue", "Color", number |_| -180.0, 180.0, 1.0, "°"),
    setting!(blur, "Blur", "Color", number |_| 0.0, 60.0, 1.0, ""),
    setting!(shake, "Shake", "Impact", number |_| 0.0, 100.0, 1.0, "%"),
    setting!(flash, "Flash", "Impact", number |_| 0.0, 100.0, 1.0, "%"),
    setting!(punch, "Zoom punch", "Impact", number |_| 0.0, 60.0, 1.0, "%"),
];

fn picture_properties(effects: &VideoEffects) -> Vec<Property> {
    PICTURE.iter()
        .filter(|setting| match setting.key {
            "isolate_color" | "isolate_range" => effects.isolate,
            "dir_blur_angle" => effects.dir_blur > 0.0,
            key if key.starts_with("neon_") => effects.edge_outline,
            _ => true,
        })
        .map(|setting| setting.property(effects))
        .collect()
}

fn motion_properties(project: &Project) -> Vec<Property> {
    let mut properties = vec![motion_toggle("motion_blur", "Motion blur", project.motion_blur)];
    if project.motion_blur {
        properties.extend([
            motion_number("shutter_angle", "Shutter angle", project.shutter_angle.unwrap_or(180.0), 0.0, 1080.0, "°"),
            motion_toggle("smooth_shutter", "Longer shutter", project.smooth_shutter),
            motion_number("motion_samples", "Shutter samples", f64::from(project.motion_samples), 2.0, 12.0, ""),
        ]);
    }
    properties
}

fn motion_toggle(key: &'static str, label: &'static str, value: bool) -> Property {
    Property { key, label, section: "Motion blur", control: Control::Toggle, value: json!(value) }
}

fn motion_number(key: &'static str, label: &'static str, value: f64, min: f64, max: f64, unit: &'static str) -> Property {
    Property { key, label, section: "Motion blur", control: Control::Number { min, max, step: 1.0, unit }, value: json!(value) }
}

pub fn view(project: &Project, selected: Option<Item>) -> View {
    let adjustment = match selected {
        Some(Item::Adjustment(index)) => project.adjustments.get(index).map(|item| Inspection {
            title: format!("Adjustment {}", index + 1),
            kind: "Adjustment",
            properties: ADJUSTMENT.iter().map(|setting| setting.property(item)).collect(),
        }),
        _ => None,
    };
    View {
        picture: Inspection {
            title: "Picture".into(),
            kind: "Picture",
            properties: picture_properties(&project.video_effects),
        },
        motion: Inspection {
            title: "Motion blur".into(),
            kind: "Motion blur",
            properties: motion_properties(project),
        },
        adjustment,
        looks: &effects::LOOKS,
        active_look: project.video_effects.current_look(),
        impacts: effects::IMPACTS.iter().map(|(name, ..)| *name).collect(),
        show_adjustments: project.show_adjustments,
    }
}

pub fn apply(project: &mut Project, edit: Edit) -> Result<bool, String> {
    match edit {
        Edit::SetGrade { key, value } => set(PICTURE, &mut project.video_effects, &key, &value),
        Edit::ApplyLook { name } => {
            if !effects::LOOKS.contains(&name.as_str()) {
                return Err("Unknown picture look.".into());
            }
            if project.video_effects.current_look() == Some(name.as_str()) {
                return Ok(false);
            }
            project.video_effects.apply_look(&name);
            Ok(true)
        }
        Edit::SetMotion { key, value } => set_motion(project, &key, &value),
        Edit::ShowAdjustments { show } => Ok(replace(&mut project.show_adjustments, show)),
        Edit::AddAdjustment { at } => {
            let at = valid_time(at)?;
            let duration = project.duration();
            if duration < 0.05 { return Err("The timeline is too short for an adjustment.".into()); }
            // At least half a second where it fits, always inside the timeline.
            let start = at.min((duration - 0.5).max(0.0));
            let end = (start + 5.0).min(duration);
            project.adjustments.push(Adjustment { start, end, ..Adjustment::default() });
            project.show_adjustments = true;
            Ok(true)
        }
        Edit::AddImpact { name, at, on_beats } => {
            let at = valid_time(at)?;
            if !effects::IMPACTS.iter().any(|(label, ..)| *label == name) {
                return Err("Unknown impact.".into());
            }
            let beats = if on_beats { beats::timeline_beats(project) } else { Vec::new() };
            if on_beats && beats.is_empty() {
                return Err("Detect beats before adding impacts on beats.".into());
            }
            Ok(effects::add_impacts(project, &name, at, on_beats, &beats) != 0)
        }
        Edit::SetAdjustment { index, key, value } => {
            let adjustment = project.adjustments.get_mut(index).ok_or("That adjustment is gone.")?;
            set(ADJUSTMENT, adjustment, &key, &value)
        }
    }
}

fn set<T>(settings: &[Setting<T>], item: &mut T, key: &str, value: &Value) -> Result<bool, String> {
    settings.iter().find(|setting| setting.key == key)
        .ok_or_else(|| format!("Unknown picture setting {key}."))?
        .set(item, value)
}

fn set_motion(project: &mut Project, key: &str, value: &Value) -> Result<bool, String> {
    match key {
        "motion_blur" => Ok(replace(&mut project.motion_blur, bool_value(value)?)),
        "shutter_angle" => Ok(replace(&mut project.shutter_angle, Some(number_value(value, 0.0, 1080.0)?))),
        "motion_samples" => Ok(replace(&mut project.motion_samples, number_value(value, 2.0, 12.0)?.round() as u32)),
        "smooth_shutter" => {
            let enabled = bool_value(value)?;
            if !replace(&mut project.smooth_shutter, enabled) { return Ok(false); }
            project.shutter_angle.get_or_insert(180.0);
            Ok(true)
        }
        _ => Err(format!("Unknown motion blur setting {key}.")),
    }
}

fn rgb_hex(hex: &str) -> Option<String> {
    let [red, green, blue, _] = crate::color::from_hex(hex)?;
    Some(format!("#{red:02x}{green:02x}{blue:02x}"))
}

fn number_value(value: &Value, min: f64, max: f64) -> Result<f64, String> {
    let value = value.as_f64().filter(|number| number.is_finite()).ok_or("Expected a number.")?;
    Ok(value.clamp(min, max))
}

fn bool_value(value: &Value) -> Result<bool, String> {
    value.as_bool().ok_or_else(|| "Expected a switch value.".into())
}

fn valid_time(at: f64) -> Result<f64, String> {
    if at.is_finite() { Ok(at.max(0.0)) } else { Err("Expected a playhead time.".into()) }
}

fn replace<T: PartialEq>(field: &mut T, value: T) -> bool {
    if *field == value { return false; }
    *field = value;
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn picture_controls_round_trip_and_presets_keep_stylize_and_framing() {
        let mut project = Project::default();
        let mut set = |key: &str, value: Value| apply(&mut project, Edit::SetGrade { key: key.into(), value }).unwrap();
        assert!(set("zoom", json!(180)));
        assert!(set("edge_outline", json!(true)));
        assert!(set("neon_color", json!("#AEF")));
        assert!(set("neon_glow", json!(120)));
        assert!(!set("neon_glow", json!(101)));
        assert_eq!(view(&project, None).picture.properties.iter().find(|p| p.key == "neon_color").unwrap().value, json!("#aaeeff"));
        let preset = Edit::ApplyLook { name: "Purple neon".into() };
        assert!(apply(&mut project, preset.clone()).unwrap());
        assert!(!apply(&mut project, preset).unwrap());
        assert_eq!(project.video_effects.temperature, -35.0);
        assert_eq!(project.video_effects.zoom, 180.0);
        assert!(project.video_effects.edge_outline);
        assert_eq!(project.video_effects.neon_glow, 100.0);
        assert!(apply(&mut project, Edit::SetGrade { key: "neon_color".into(), value: json!("invalid") }).is_err());
        assert_eq!(project.video_effects.neon_color, "#aaeeff");
    }

    #[test]
    fn timed_settings_use_timeline_beats_and_keep_valid_ranges() {
        let song = PathBuf::from("song.wav");
        let mut project = Project { song: Some(song.clone()), song_duration: Some(12.0), ..Default::default() };
        let impacts = Edit::AddImpact { name: "Flash".into(), at: 3.0, on_beats: true };
        assert!(apply(&mut project, impacts.clone()).is_err());
        project.detected_beats.insert(song, vec![2.8, 3.0, 7.0, 11.0]);
        assert!(apply(&mut project, impacts).unwrap());
        assert_eq!(project.adjustments.iter().map(|item| item.start).collect::<Vec<_>>(), [3.0, 7.0]);
        assert!(apply(&mut project, Edit::AddAdjustment { at: 12.0 }).unwrap());
        assert!(apply(&mut project, Edit::SetAdjustment { index: 2, key: "end".into(), value: json!(0) }).unwrap());
        let item = &project.adjustments[2];
        assert!(item.end > item.start + 0.01);
        assert!(view(&project, Some(Item::Adjustment(2))).adjustment.is_some());
        assert!(view(&project, Some(Item::Adjustment(3))).adjustment.is_none());
        assert!(project.show_adjustments);
    }

    #[test]
    fn motion_settings_keep_a_valid_explicit_shutter() {
        let mut project = Project::default();
        let mut set = |key: &str, value: Value| apply(&mut project, Edit::SetMotion { key: key.into(), value }).unwrap();
        assert!(set("motion_blur", json!(true)));
        assert!(set("smooth_shutter", json!(true)));
        assert!(set("motion_samples", json!(27)));
        assert!(!set("motion_samples", json!(12)));
        assert_eq!(project.shutter_angle, Some(180.0));
        assert_eq!(project.motion_samples, 12);
        assert!(project.motion_blur && project.smooth_shutter);
    }

    #[test]
    fn wishlist_effects_round_trip_and_survive_look_presets() {
        let mut project = Project::default();
        let mut set = |key: &str, value: Value| apply(&mut project, Edit::SetGrade { key: key.into(), value }).unwrap();
        assert!(set("halation", json!(75)));
        assert!(set("light_leak", json!(60)));
        assert!(set("crt_scanlines", json!(85)));
        assert!(set("bulge", json!(-45)));
        assert!(set("zoom_blur", json!(50)));
        // Clamping at bounds reports no change when already clamped.
        assert!(set("bulge", json!(150)));
        assert!(!set("bulge", json!(120)));
        assert_eq!(project.video_effects.bulge, 100.0);

        let props = view(&project, None).picture.properties;
        for (key, expected) in [
            ("halation", json!(75.0)),
            ("light_leak", json!(60.0)),
            ("crt_scanlines", json!(85.0)),
            ("bulge", json!(100.0)),
            ("zoom_blur", json!(50.0)),
        ] {
            let prop = props.iter().find(|p| p.key == key).unwrap_or_else(|| panic!("missing {key}"));
            assert_eq!(prop.section, "Effects");
            assert_eq!(prop.value, expected);
        }

        // Applying a color look keeps all 5 wishlist effects intact.
        assert!(apply(&mut project, Edit::ApplyLook { name: "Teal & orange".into() }).unwrap());
        assert_eq!(project.video_effects.halation, 75.0);
        assert_eq!(project.video_effects.light_leak, 60.0);
        assert_eq!(project.video_effects.crt_scanlines, 85.0);
        assert_eq!(project.video_effects.bulge, 100.0);
        assert_eq!(project.video_effects.zoom_blur, 50.0);
    }
}
