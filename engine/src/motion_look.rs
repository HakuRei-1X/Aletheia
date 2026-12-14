//! Editing overlays and foreground isolation through the shared project model.
use crate::{
    items::Item,
    model::{ChromaKey, CinematicBars, ForegroundMask, ImageKeyframe, ImageOverlay, Project},
};
use serde::{Deserialize, Serialize};

const MAX_KEYS: usize = 32;
const MAX_OUTLINE_POINTS: usize = 256;
const MAX_SECONDS: f64 = 36000.0;

#[derive(Serialize)]
struct Choice {
    index: usize,
    name: String,
}

#[derive(Serialize)]
struct Selection<T> {
    index: usize,
    value: T,
}

#[derive(Serialize)]
struct ClipSelection {
    index: usize,
    start: f64,
    end: f64,
    key: Option<ChromaKey>,
}

#[derive(Serialize)]
pub struct View {
    images: Vec<Choice>,
    clips: Vec<Choice>,
    bars: Vec<Choice>,
    image: Option<Selection<ImageOverlay>>,
    cinema: Option<Selection<CinematicBars>>,
    clip: Option<ClipSelection>,
}

pub fn view(project: &Project, selected: Option<Item>) -> View {
    let images = project.images.iter().enumerate()
        .map(|(index, image)| Choice { index, name: image.name.clone() }).collect();
    let clips = project.clips.iter().enumerate().map(|(index, clip)| Choice {
        index,
        name: if clip.name.trim().is_empty() {
            clip.path.file_name().map_or_else(|| format!("Clip {}", index + 1), |name| name.to_string_lossy().into_owned())
        } else { clip.name.clone() },
    }).collect();
    let bars = project.cinema_layers().enumerate()
        .filter(|(index, bars)| *index != 0 || !unused_bars(bars))
        .map(|(index, _)| Choice { index, name: format!("Range {}", index + 1) }).collect();
    let image = match selected {
        Some(Item::Image(index)) => project.images.get(index).cloned().map(|value| Selection { index, value }),
        _ => None,
    };
    let cinema = match selected {
        Some(Item::Cinema(index)) => project.cinema_layers().nth(index).filter(|bars| index != 0 || !unused_bars(bars))
            .cloned().map(|value| Selection { index, value }),
        _ => None,
    };
    let clip = match selected {
        Some(Item::Clip(index)) => project.clips.get(index).zip(project.clip_starts().nth(index))
            .map(|(clip, start)| ClipSelection {
                index, start, end: start + clip.duration(), key: clip.chroma_key.clone(),
            }),
        _ => None,
    };
    View { images, clips, bars, image, cinema, clip }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Edit {
    ImageKeyAdd { index: usize, at: f64 },
    ImageKeyRemove { index: usize, key: usize },
    ImageKeyNumber { index: usize, key: usize, field: ImageKeyField, value: f64 },
    ImageKeyEase { index: usize, key: usize, ease: Ease },
    ImagePreset { index: usize, preset: ImagePresetKind },
    /// Dragged in the preview: moves the image (and its whole keyframed path)
    /// by dx, dy percent of the frame and scales its width, as one step.
    ImagePlace { index: usize, dx: f64, dy: f64, #[serde(default = "one")] scale: f64 },
    CinemaAdd { at: f64 },
    CinemaRemove { index: usize },
    CinemaNumber { index: usize, field: CinemaField, value: f64 },
    CinemaMode { index: usize, mode: Movement },
    ChromaEnable { index: usize, enabled: bool },
    ChromaMode { index: usize, algorithm: KeyAlgorithm },
    ChromaColor { index: usize, color: [u8; 3] },
    ChromaNumber { index: usize, field: ChromaField, value: f64 },
    ChromaToggle { index: usize, field: ChromaSwitch, enabled: bool },
    ChromaAutotune { index: usize },
    GameplayMaskRemove { index: usize },
    MaskBounds { index: usize, end: bool, bounds: [f64; 4] },
    MaskOutline { index: usize, points: Vec<[f64; 2]> },
    MaskRectangle { index: usize },
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageKeyField { Time, X, Y, Width, Opacity, Rotation }

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ease { Linear, In, Out, Inout, Hold }

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImagePresetKind { FadeIn, SlowRise }

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CinemaField { Height, Start, End, Enter, Exit }

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Movement { Static, Enter, Exit, EnterExit, Close, Open }

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyAlgorithm { Rgb, Chroma, Hue }

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChromaField { Tolerance, Softness, Spill, Choke, Feather, MaskFeather }

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChromaSwitch { UseColor, LyricDepthOnly, Mask, AnimatedMask }

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PreviewMode { Source, Matte }

fn number(value: f64, min: f64, max: f64) -> Result<f64, String> {
    if !value.is_finite() { return Err("Expected a finite number.".into()); }
    Ok(value.clamp(min, max))
}

fn set<T: PartialEq>(target: &mut T, value: T) -> bool {
    if *target == value { return false; }
    *target = value;
    true
}

fn one() -> f64 { 1.0 }

fn image(project: &mut Project, index: usize) -> Result<&mut ImageOverlay, String> {
    project.images.get_mut(index).ok_or_else(|| "That image is gone.".into())
}

fn keyframe(image: &mut ImageOverlay, index: usize) -> Result<&mut ImageKeyframe, String> {
    image.keyframes.get_mut(index).ok_or_else(|| "That keyframe is gone.".into())
}

fn image_length(image: &ImageOverlay) -> f64 { (image.end - image.start).clamp(0.0, MAX_SECONDS) }

fn base_image_key(image: &ImageOverlay) -> ImageKeyframe {
    ImageKeyframe { x_pct: image.x_pct, y_pct: image.y_pct, width_pct: image.width_pct, ..ImageKeyframe::default() }
}

fn unused_bars(bars: &CinematicBars) -> bool {
    let default = CinematicBars::default();
    bars.height_pct == default.height_pct && bars.mode == default.mode
        && bars.start == default.start && bars.end == default.end
        && bars.enter_seconds == default.enter_seconds && bars.exit_seconds == default.exit_seconds
}

fn bars(project: &mut Project, index: usize) -> Result<&mut CinematicBars, String> {
    project.cinema_mut(index).ok_or_else(|| "That cinematic range is gone.".into())
}

fn chroma(project: &mut Project, index: usize) -> Result<&mut ChromaKey, String> {
    project.clips.get_mut(index).and_then(|clip| clip.chroma_key.as_mut())
        .ok_or_else(|| "Enable foreground isolation on the selected clip first.".into())
}

fn mask(key: &mut ChromaKey) -> Result<&mut ForegroundMask, String> {
    key.mask.as_mut().ok_or_else(|| "Enable a foreground mask first.".into())
}

fn checked_bounds(bounds: [f64; 4]) -> Result<[f64; 4], String> {
    if !bounds.into_iter().all(f64::is_finite) { return Err("Expected finite mask bounds.".into()); }
    let bounds = bounds.map(|value| value.clamp(0.0, 1.0));
    if bounds[2] - bounds[0] < 0.001 || bounds[3] - bounds[1] < 0.001 {
        return Err("Mask bounds must have a positive width and height.".into());
    }
    Ok(bounds)
}

pub fn apply(project: &mut Project, edit: Edit) -> Result<bool, String> {
    use Edit::*;
    let changed = match edit {
        ImageKeyAdd { index, at } => {
            let image = image(project, index)?;
            let length = image_length(image);
            if length <= 0.0 { return Err("The image has no visible range.".into()); }
            let time = number(at - image.start, 0.0, length)?;
            if image.keyframes.iter().any(|key| (key.time - time).abs() < 0.0001) {
                return Ok(false);
            }
            if image.keyframes.len() >= MAX_KEYS { return Err("An image can have up to 32 keyframes.".into()); }
            let key = ImageKeyframe { time, ..base_image_key(image) };
            image.keyframes.push(key);
            true
        }
        ImageKeyRemove { index, key } => {
            let image = image(project, index)?;
            keyframe(image, key)?;
            image.keyframes.remove(key);
            true
        }
        ImageKeyNumber { index, key, field, value } => {
            let image = image(project, index)?;
            let length = image_length(image);
            if matches!(field, ImageKeyField::Time) {
                let time = number(value, 0.0, length)?;
                if image.keyframes.iter().enumerate().any(|(i, other)| i != key && (other.time - time).abs() < 0.0001) {
                    return Err("Another keyframe is at that time.".into());
                }
            }
            let key = keyframe(image, key)?;
            match field {
                ImageKeyField::Time => set(&mut key.time, number(value, 0.0, length)?),
                ImageKeyField::X => set(&mut key.x_pct, number(value, -100.0, 200.0)? as f32),
                ImageKeyField::Y => set(&mut key.y_pct, number(value, -100.0, 200.0)? as f32),
                ImageKeyField::Width => set(&mut key.width_pct, number(value, 1.0, 100.0)? as f32),
                ImageKeyField::Opacity => set(&mut key.opacity_pct, number(value, 0.0, 100.0)? as f32),
                ImageKeyField::Rotation => set(&mut key.rotation_offset, number(value, -3600.0, 3600.0)?),
            }
        }
        ImageKeyEase { index, key, ease } => {
            let easing = match ease { Ease::Linear => "linear", Ease::In => "in", Ease::Out => "out", Ease::Inout => "inout", Ease::Hold => "hold" };
            set(&mut keyframe(image(project, index)?, key)?.easing, easing.into())
        }
        ImagePreset { index, preset } => {
            let image = image(project, index)?;
            let length = image_length(image);
            if length < 0.01 { return Err("The image has no visible range.".into()); }
            let mut from = base_image_key(image);
            from.opacity_pct = 0.0;
            let mut to = base_image_key(image);
            to.time = length.min(match preset {
                ImagePresetKind::FadeIn => 0.45,
                ImagePresetKind::SlowRise => {
                    from.y_pct += 12.0;
                    from.easing = "out".into();
                    1.2
                }
            });
            let next = vec![from, to];
            if serde_json::to_vec(&image.keyframes).ok() == serde_json::to_vec(&next).ok() { return Ok(false); }
            image.keyframes = next;
            true
        }
        ImagePlace { index, dx, dy, scale } => {
            let image = image(project, index)?;
            let (dx, dy) = (number(dx, -300.0, 300.0)? as f32, number(dy, -300.0, 300.0)? as f32);
            let scale = number(scale, 0.05, 20.0)? as f32;
            if dx.abs() < 0.001 && dy.abs() < 0.001 && (scale - 1.0).abs() < 0.0001 { return Ok(false); }
            let place = |x: &mut f32, y: &mut f32, w: &mut f32| {
                *x = (*x + dx).clamp(-100.0, 200.0);
                *y = (*y + dy).clamp(-100.0, 200.0);
                *w = (*w * scale).clamp(1.0, 100.0);
            };
            place(&mut image.x_pct, &mut image.y_pct, &mut image.width_pct);
            for key in &mut image.keyframes { place(&mut key.x_pct, &mut key.y_pct, &mut key.width_pct); }
            true
        }
        CinemaAdd { at } => {
            let duration = project.full_duration().clamp(0.0, MAX_SECONDS);
            let start = number(at, 0.0, if duration >= 0.02 { duration - 0.02 } else { MAX_SECONDS - 0.02 })?;
            let end = (start + 3.0).min(if duration >= 0.02 { duration } else { MAX_SECONDS });
            let added = CinematicBars { height_pct: 10.0, start, end, ..CinematicBars::default() };
            if unused_bars(&project.bars) { project.bars = added; } else { project.cinematic_bars.push(added); }
            true
        }
        CinemaRemove { index } => {
            bars(project, index)?;
            if index == 0 {
                if unused_bars(&project.bars) { return Ok(false); }
                project.bars = if project.cinematic_bars.is_empty() {
                    CinematicBars::default()
                } else {
                    project.cinematic_bars.remove(0)
                };
            } else {
                project.cinematic_bars.remove(index - 1);
            }
            true
        }
        CinemaNumber { index, field, value } => {
            let bars = bars(project, index)?;
            match field {
                CinemaField::Height => set(&mut bars.height_pct, number(value, 0.0, 30.0)? as f32),
                CinemaField::Start => {
                    let start = number(value, 0.0, MAX_SECONDS)?;
                    if bars.end != 0.0 && start >= bars.end - 0.01 {
                        return Err("Start has to be before the end. Set the end to 0 to use the output end.".into());
                    }
                    set(&mut bars.start, start)
                }
                CinemaField::End => {
                    let end = number(value, 0.0, MAX_SECONDS)?;
                    if end != 0.0 && end <= bars.start + 0.01 {
                        return Err("End has to follow the start, or be 0 for the output end.".into());
                    }
                    set(&mut bars.end, end)
                }
                CinemaField::Enter => set(&mut bars.enter_seconds, number(value, 0.1, 6.0)? as f32),
                CinemaField::Exit => set(&mut bars.exit_seconds, number(value, 0.1, 6.0)? as f32),
            }
        }
        CinemaMode { index, mode } => {
            let mode = match mode {
                Movement::Static => "static",
                Movement::Enter => "enter",
                Movement::Exit => "exit",
                Movement::EnterExit => "enter_exit",
                Movement::Close => "close",
                Movement::Open => "open",
            };
            set(&mut bars(project, index)?.mode, mode.into())
        }
        ChromaEnable { index, enabled } => {
            let clip = project.clips.get_mut(index).ok_or("That clip is gone.")?;
            if clip.chroma_key.is_some() == enabled { return Ok(false); }
            clip.chroma_key = enabled.then(ChromaKey::default);
            true
        }
        ChromaMode { index, algorithm } => {
            let algorithm = match algorithm { KeyAlgorithm::Rgb => 0, KeyAlgorithm::Chroma => 1, KeyAlgorithm::Hue => 2 };
            set(&mut chroma(project, index)?.algorithm, algorithm)
        }
        ChromaColor { index, color } => set(&mut chroma(project, index)?.color, color),
        ChromaNumber { index, field, value } => {
            let key = chroma(project, index)?;
            match field {
                ChromaField::Tolerance => set(&mut key.tolerance, number(value, 0.001, 1.0)?),
                ChromaField::Softness => set(&mut key.softness, number(value, 0.0, 1.0)?),
                ChromaField::Spill => set(&mut key.spill, number(value, 0.0, 1.0)?),
                ChromaField::Choke => set(&mut key.choke, number(value, 0.0, 12.0)?),
                ChromaField::Feather => set(&mut key.feather, number(value, 0.0, 20.0)?),
                ChromaField::MaskFeather => set(&mut mask(key)?.feather, number(value, 0.0, 0.2)?),
            }
        }
        ChromaToggle { index, field, enabled } => {
            let key = chroma(project, index)?;
            match field {
                ChromaSwitch::UseColor => set(&mut key.use_color, enabled),
                ChromaSwitch::LyricDepthOnly => set(&mut key.lyric_depth_only, enabled),
                ChromaSwitch::Mask => {
                    if key.mask.is_some() == enabled { return Ok(false); }
                    key.mask = enabled.then(ForegroundMask::default);
                    true
                }
                ChromaSwitch::AnimatedMask => {
                    let mask = mask(key)?;
                    if mask.end.is_some() == enabled { return Ok(false); }
                    mask.end = enabled.then_some(mask.start);
                    true
                }
            }
        }
        ChromaAutotune { index } => {
            let key = chroma(project, index)?;
            let changed = set(&mut key.algorithm, 1);
            changed | set(&mut key.tolerance, 0.22) | set(&mut key.softness, 0.10)
                | set(&mut key.spill, 0.6) | set(&mut key.choke, 1.0) | set(&mut key.feather, 1.2)
        }
        GameplayMaskRemove { index } => chroma(project, index)?.ai.take().is_some(),
        MaskBounds { index, end, bounds } => {
            let bounds = checked_bounds(bounds)?;
            let mask = mask(chroma(project, index)?)?;
            let target = if end { mask.end.as_mut().ok_or("Enable mask animation first.")? } else { &mut mask.start };
            set(target, bounds)
        }
        MaskOutline { index, points } => {
            if !(3..=MAX_OUTLINE_POINTS).contains(&points.len()) {
                return Err("An outline needs between 3 and 256 points.".into());
            }
            let bounds = points.iter().try_fold([1.0_f64, 1.0, 0.0, 0.0], |[left, top, right, bottom], &[x, y]| {
                if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) { return Err("Outline points must be inside the frame."); }
                Ok([left.min(x), top.min(y), right.max(x), bottom.max(y)])
            })?;
            let [left, top, right, bottom] = checked_bounds(bounds)?;
            let outline = points.into_iter().map(|[x, y]| [(x - left) / (right - left), (y - top) / (bottom - top)]).collect();
            let mask = mask(chroma(project, index)?)?;
            set(&mut mask.start, bounds) | set(&mut mask.outline, outline) | set(&mut mask.end, None)
        }
        MaskRectangle { index } => set(&mut mask(chroma(project, index)?)?.outline, Vec::new()),
    };
    Ok(changed)
}

/// Build the same isolated render used by Classic's source and matte preview.
/// The preview-specific flags are applied to this copy and never saved.
pub fn preview_project(project: &Project, index: usize, mode: PreviewMode, at: f64) -> Result<(Project, f64), String> {
    let mut clip = project.clips.get(index).cloned().ok_or("That clip is gone.")?;
    let start = project.clip_starts().nth(index).ok_or("That clip is gone.")?;
    let last_frame = (start + clip.duration() - 1.0 / project.fps.max(1.0)).max(start);
    let at = number(at, start, last_frame)?;
    clip.timeline_start = Some(start);
    match mode {
        PreviewMode::Source => {
            clip.chroma_key = None;
            clip.fade_in = 0.0;
            clip.fade_out = 0.0;
        }
        PreviewMode::Matte => clip.chroma_key.as_mut().ok_or("Enable foreground isolation first.")?.matte_preview = true,
    }
    let isolated = Project {
        clips: vec![clip], fps: project.fps, slows: project.slows.clone(), slow_mode: project.slow_mode.clone(),
        motion_blur: project.motion_blur, motion_samples: project.motion_samples, shutter_angle: project.shutter_angle,
        smooth_shutter: project.smooth_shutter, export_width: project.export_width, export_height: project.export_height,
        ..Project::default()
    };
    Ok((isolated, at))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{Edit as SessionEdit, Session};
    use serde_json::json;

    fn edit(session: &mut Session, action: serde_json::Value) -> Result<bool, String> {
        let request = serde_json::from_value(json!({ "op": "motionlook", "action": action })).unwrap();
        session.apply(request)
    }

    #[test]
    fn image_keyframes_use_overlay_time_and_can_be_undone() {
        let mut session = Session::new_project();
        session.project.images.push(ImageOverlay { start: 2.0, end: 4.0, ..ImageOverlay::default() });
        session.history = crate::storage::History::new(&session.project);
        assert!(edit(&mut session, json!({"type": "image_key_add", "index": 0, "at": 3.25})).unwrap());
        assert_eq!(session.project.images[0].keyframes[0].time, 1.25);
        assert!(!edit(&mut session, json!({"type": "image_key_add", "index": 0, "at": 3.25})).unwrap());
        assert!(edit(&mut session, json!({"type": "image_key_ease", "index": 0, "key": 0, "ease": "inout"})).unwrap());
        assert_eq!(session.project.images[0].keyframes[0].easing, "inout");
        assert!(session.apply(SessionEdit::Undo).unwrap());
        assert_eq!(session.project.images[0].keyframes[0].easing, "linear");
        assert!(session.apply(SessionEdit::Undo).unwrap());
        assert!(session.project.images[0].keyframes.is_empty());
    }

    #[test]
    fn dragging_an_image_moves_its_whole_path_in_one_undo_step() {
        let mut session = Session::new_project();
        session.project.images.push(ImageOverlay { end: 4.0, ..ImageOverlay::default() });
        session.history = crate::storage::History::new(&session.project);
        assert!(edit(&mut session, json!({"type": "image_key_add", "index": 0, "at": 1.0})).unwrap());
        assert!(edit(&mut session, json!({"type": "image_place", "index": 0, "dx": 10.0, "dy": -5.0, "scale": 1.5})).unwrap());
        let image = &session.project.images[0];
        assert_eq!((image.x_pct, image.y_pct, image.width_pct), (60.0, 45.0, 36.0));
        assert_eq!((image.keyframes[0].x_pct, image.keyframes[0].width_pct), (60.0, 36.0));
        assert!(!edit(&mut session, json!({"type": "image_place", "index": 0, "dx": 0.0, "dy": 0.0})).unwrap());
        assert!(session.apply(SessionEdit::Undo).unwrap());
        assert_eq!(session.project.images[0].x_pct, 50.0);
    }

    #[test]
    fn cinematic_ranges_can_be_independently_edited_and_deleted() {
        let mut session = Session::new_project();
        session.project.images.push(ImageOverlay { end: 6.0, ..ImageOverlay::default() });
        assert!(edit(&mut session, json!({"type": "cinema_add", "at": 0.0})).unwrap());
        assert!(edit(&mut session, json!({"type": "cinema_add", "at": 3.0})).unwrap());
        assert!(edit(&mut session, json!({"type": "cinema_mode", "index": 1, "mode": "close"})).unwrap());
        assert_eq!(session.project.cinema_layers().count(), 2);
        assert!(edit(&mut session, json!({"type": "cinema_remove", "index": 0})).unwrap());
        assert_eq!(session.project.bars.mode, "close");
        assert_eq!(session.project.bars.start, 3.0);
        assert_eq!(session.project.cinema_layers().count(), 1);
    }

    #[test]
    fn trace_is_normalized_and_matte_preview_leaves_project_settings_unchanged() {
        let project = json!({
            "fps": 30.0,
            "clips": [{"path": "green.mp4", "name": "Green", "timeline_start": 3.0, "source_start": 0.0,
                "source_end": 2.0, "fps": 30.0, "width": 320, "height": 180, "has_audio": false}]
        });
        let mut session = Session::new_project();
        session.project = serde_json::from_value(project).unwrap();
        assert!(edit(&mut session, json!({"type": "chroma_enable", "index": 0, "enabled": true})).unwrap());
        assert!(edit(&mut session, json!({"type": "chroma_toggle", "index": 0, "field": "mask", "enabled": true})).unwrap());
        let bad = json!({"type": "mask_bounds", "index": 0, "end": false, "bounds": [0.8, 0.1, 0.2, 0.9]});
        assert!(edit(&mut session, bad).is_err());
        let points = [[0.2, 0.3], [0.8, 0.3], [0.8, 0.6], [0.2, 0.6]];
        assert!(edit(&mut session, json!({"type": "mask_outline", "index": 0, "points": points})).unwrap());
        let (preview, at) = preview_project(&session.project, 0, PreviewMode::Matte, 20.0).unwrap();
        let original = session.project.clips[0].chroma_key.as_ref().unwrap();
        let mask = original.mask.as_ref().unwrap();
        assert_eq!(mask.start, [0.2, 0.3, 0.8, 0.6]);
        assert_eq!(mask.outline, [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
        assert!(mask.end.is_none());
        assert!(!original.matte_preview);
        assert!(preview.clips[0].chroma_key.as_ref().unwrap().matte_preview);
        assert!((at - (5.0 - 1.0 / 30.0)).abs() < 1e-6);
    }
}
