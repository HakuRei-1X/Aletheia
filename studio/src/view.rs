//! What the page needs to draw a project: plain numbers and names, no engine types.
use serde::Serialize;
use sl_envy_engine::{beats, items::Item as Id, keyframe, model::{HorizontalPosition, Lyric, LyricKeyframe, Project, VerticalPosition}, render};
use std::path::Path;

#[derive(Serialize)]
pub struct ProjectView {
    pub name: String,
    pub path: String,
    pub duration: f64,
    pub full_duration: f64,
    pub fps: f64,
    pub width: u32,
    pub height: u32,
    pub frame: sl_envy_engine::model::FrameStyle,
    pub media: Vec<MediaItem>,
    pub clips: Vec<Item>,
    pub clip_order: Vec<usize>,
    pub clip_sources: Vec<WaveRef>,
    pub clip_fades: Vec<[f64; 2]>,
    pub audio_fades: Vec<[f64; 2]>,
    pub clip_mutes: Vec<bool>,
    pub audio_mutes: Vec<bool>,
    pub video_gaps: Vec<(f64, f64)>,
    pub lyrics: Vec<LyricItem>,
    pub text_looks: Vec<String>,
    pub audio: Vec<Item>,
    pub images: Vec<ImageItem>,
    /// Impacts, adjustment layers and slow-motion ranges.
    pub effects: Vec<Item>,
    pub slow_ranges: Vec<sl_envy_engine::slow::Range>,
    pub slow_mode: String,
    pub beats: Vec<f64>,
    /// Classic's track switches: show, mute and lock.
    pub tracks: std::collections::BTreeMap<&'static str, bool>,
    pub mixer: Mixer,
}

#[derive(Serialize)]
pub struct Mixer {
    pub song: Option<String>,
    pub song_volume: f32,
    pub tracks: Vec<MixerTrack>,
    pub ducking_enabled: bool,
    pub ducking_level: f32,
    pub ducking_ramp: f64,
    pub ducking_ranges: usize,
}

#[derive(Serialize)]
pub struct MixerTrack {
    pub beats: Vec<f64>,
    pub index: usize,
    pub name: String,
}

#[derive(Serialize)]
pub struct MediaItem {
    pub id: Option<Id>,
    pub name: String,
    pub path: String,
    pub kind: &'static str,
    /// The media color the egui editor shows, as `#rrggbb`.
    pub color: Option<String>,
}

#[derive(Serialize)]
pub struct Item {
    /// What to send back to edit it; None for things this page can't edit yet.
    pub id: Option<Id>,
    pub name: String,
    pub start: f64,
    pub end: f64,
    pub track: u32,
    /// Where its sound comes from, for drawing the waveform.
    pub wave: Option<WaveRef>,
    /// Its own color on the timeline (effects), as `#rrggbb`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<&'static str>,
}

/// An image overlay, with where it sits so the preview can show a handle.
#[derive(Serialize)]
pub struct ImageItem {
    #[serde(flatten)]
    item: Item,
    place: ImagePlace,
}

/// Percent of the frame, like the image's own fields. `aspect` is the
/// picture's height over width (None when its header can't be read).
#[derive(Serialize)]
pub struct ImagePlace {
    x: f32, y: f32, width: f32, rotation: f64, aspect: Option<f64>, path: String,
    keys: Vec<ImageKey>,
    /// Base opacity (0–100) and fade length in seconds, so the preview can
    /// tell when the layer is invisible and let drags reach the one below.
    opacity: f32, fade: f64,
}

#[derive(Serialize)]
pub struct ImageKey { time: f64, x: f32, y: f32, width: f32, rotation: f64, opacity: f32, easing: String }

/// Picture sizes by path and modified time, so a view doesn't reread headers.
fn picture_aspect(path: &std::path::Path) -> Option<f64> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static SIZES: OnceLock<Mutex<HashMap<(std::path::PathBuf, Option<std::time::SystemTime>), Option<f64>>>> = OnceLock::new();
    let key = (path.to_path_buf(), std::fs::metadata(path).and_then(|m| m.modified()).ok());
    let mut sizes = SIZES.get_or_init(Default::default).lock().ok()?;
    *sizes.entry(key).or_insert_with(|| sl_envy_engine::import::picture_size(path).map(|(w, h)| h as f64 / w as f64))
}

#[derive(Serialize)]
pub struct LyricItem {
    #[serde(flatten)]
    item: Item,
    confidence: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    estimated: Option<bool>,
    reviewed: bool,
    look: Option<usize>,
    caption: Caption,
}

#[derive(Serialize)]
struct Caption {
    anchor: [f32; 2],
    horizontal: HorizontalPosition,
    vertical: VerticalPosition,
    font_size: f32,
    text: String,
    font: String,
    bold: bool,
    italic: bool,
    animation: String,
    animation_seconds: f32,
    keys: Vec<LyricKeyframe>,
    movable: bool,
}

impl Caption {
    fn new(project: &Project, line: &Lyric) -> Self {
        let style = project.lyric_style(line);
        let text = if style.uppercase { line.text.to_uppercase() } else { line.text.clone() };
        Self {
            anchor: style.anchor_pct(), horizontal: style.horizontal,
            vertical: style.vertical_position(), font_size: style.size,
            text: render::lyric_rows(&text, &style.layout).replace(r"\N", "\n"),
            font: style.font, bold: style.bold, italic: style.italic,
            movable: line.keyframes.is_empty() && matches!(style.animation.as_str(), "none" | "fade_in" | "fade_out"),
            animation: style.animation, animation_seconds: style.animation_seconds,
            keys: keyframe::clean(line),
        }
    }
}

/// The source seconds an item plays: `from` at its start, moving `rate`
/// source seconds per timeline second.
#[derive(Serialize)]
pub struct WaveRef {
    pub path: String,
    pub from: f64,
    pub rate: f64,
}

fn wave(path: &Path, from: f64, rate: f64) -> Option<WaveRef> {
    Some(WaveRef { path: path.display().to_string(), from, rate })
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn hex(rgb: Option<[u8; 3]>) -> Option<String> {
    rgb.map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"))
}

impl ProjectView {
    pub fn new(project: &Project, path: Option<&Path>) -> Self {
        let duration = project.duration();
        let full = project.full_duration();
        let mut media: Vec<MediaItem> = Vec::new();
        let mut add = |path: &Path, name: &str, kind, color, id| {
            let name = if name.trim().is_empty() { file_name(path) } else { name.to_owned() };
            media.push(MediaItem { name, path: path.display().to_string(), kind, color: hex(color), id });
        };
        for (i, clip) in project.clips.iter().enumerate() {
            add(&clip.path, &clip.name, "video", clip.timeline_color, Some(Id::Clip(i)));
        }
        if let Some(song) = &project.song {
            add(song, &file_name(song), "audio", project.song_color, None);
        }
        for (i, track) in project.audio_tracks.iter().enumerate() {
            add(&track.path, &track.name, "audio", track.timeline_color, Some(Id::Audio(i)));
        }
        for (i, image) in project.images.iter().enumerate() {
            add(&image.path, &image.name, "image", None, Some(Id::Image(i)));
        }
        let clips = project.clips.iter().zip(project.clip_starts())
            .enumerate().map(|(i, (clip, start))| Item { color: None, id: Some(Id::Clip(i)), name: clip.name.clone(), start, end: start + clip.duration(), track: clip.track,
                wave: if clip.has_audio && !clip.muted { wave(&clip.path, clip.source_start, clip.effective_speed()) } else { None } })
            .collect();
        let lyrics_pinned = project.lyrics.iter().any(|l| l.row.is_some());
        let lyric_rows = sl_envy_engine::session::lyric_rows(project);
        let lyrics = project.lyrics.iter().enumerate()
            .map(|(i, line)| LyricItem {
                item: Item { color: None, id: Some(Id::Lyric(i)), name: line.text.clone(), start: line.start, end: line.end,
                    track: if lyrics_pinned { lyric_rows[i].min(7) + 1 } else { 0 }, wave: None },
                confidence: line.confidence, estimated: line.estimated, reviewed: line.reviewed, look: line.look, caption: Caption::new(project, line),
            })
            .collect();
        let mut audio: Vec<Item> = project.song.iter()
            .map(|song| Item { color: None, id: None, name: file_name(song), start: 0.0, end: project.song_duration.unwrap_or(full), track: 0, wave: wave(song, 0.0, 1.0) })
            .collect();
        let pinned = project.audio_tracks.iter().any(|t| t.row.is_some());
        let rows = sl_envy_engine::session::audio_rows(project);
        audio.extend(project.audio_tracks.iter().enumerate().filter_map(|(i, track)| {
            let (start, end) = track.range(full)?;
            Some(Item { color: None, id: Some(Id::Audio(i)), name: track.name.clone(), start, end, track: if pinned { rows[i].min(7) + 1 + u32::from(project.song.is_some()) } else { 0 },
                wave: wave(&track.path, track.source_start, track.effective_speed()) })
        }));
        let images_pinned = project.images.iter().any(|img| img.row.is_some());
        let image_rows = sl_envy_engine::session::image_rows(project);
        let images = project.images.iter().enumerate().filter_map(|(i, image)| {
            let (start, end) = project.image_range(image)?;
            Some(ImageItem {
                item: Item { color: None, id: Some(Id::Image(i)), name: image.name.clone(), start, end,
                    track: if images_pinned { image_rows[i].min(7) + 1 } else { 0 }, wave: None },
                place: ImagePlace {
                    x: image.x_pct, y: image.y_pct, width: image.width_pct, rotation: image.rotation,
                    aspect: picture_aspect(&image.path), path: image.path.to_string_lossy().into_owned(),
                    keys: image.keyframes.iter().map(|k| ImageKey { time: k.time, x: k.x_pct, y: k.y_pct, width: k.width_pct,
                        rotation: k.rotation_offset, opacity: k.opacity_pct, easing: k.easing.clone() }).collect(),
                    opacity: image.opacity, fade: (image.fade_ms / 1000.0).clamp(0.0, (end - start) / 2.0),
                },
            })
        }).collect();
        let impact_name = |a: &sl_envy_engine::effects::Adjustment| {
            sl_envy_engine::effects::IMPACTS.iter()
                .find(|i| (i.1, i.2, i.3) == (a.shake, a.flash, a.punch))
                .map_or(if a.is_impact() { "Impact" } else { "Adjustment" }, |i| i.0).to_owned()
        };
        let effects_pinned = project.adjustments.iter().any(|a| a.row.is_some())
            || project.slows.iter().any(|s| s.row.is_some())
            || project.cinema_layers().any(|c| c.range(full).is_some() && c.row.is_some());
        let effect_rows = sl_envy_engine::session::effect_rows(project);
        // Every effect shows where and when it happens, each kind in its own color.
        let plain = |id, name: String, start, end, track, color: &'static str| Item { color: Some(color), id, name, start, end, track, wave: None };
        let mut effects: Vec<Item> = project.adjustments.iter().enumerate()
            .map(|(i, a)| plain(Some(Id::Adjustment(i)), impact_name(a), a.start, a.end,
                if effects_pinned { effect_rows.adjustments[i].min(7) + 1 } else { 0 },
                if a.is_impact() { "#c8742a" } else { "#9a8424" }))
            .collect();
        effects.extend(project.slows.iter().enumerate().map(|(i, s)| {
            let fast = s.speed > 1.0;
            plain(Some(Id::Slow(i)), format!("{} {:.0}%", if fast { "Fast" } else { "Slow" }, s.speed * 100.0), s.start, s.end,
                if effects_pinned { effect_rows.slows[i].min(7) + 1 } else { 0 },
                if fast { "#2a6fa8" } else { "#2a8a84" })
        }));
        effects.extend(project.cinema_layers().enumerate().filter_map(|(i, bars)| {
            let (start, end) = bars.range(full)?;
            Some(plain(Some(Id::Cinema(i)), "Cinematic bars".into(), start, end,
                if effects_pinned { effect_rows.cinema[i].min(7) + 1 } else { 0 },
                "#6b7280"))
        }));
        let mut busy: [Vec<(f64, f64)>; 8] = Default::default();
        if effects_pinned {
            for item in &effects {
                busy[item.track.saturating_sub(1).min(7) as usize].push((item.start, item.end));
            }
        }
        let mut push_global = |name: String, start: f64, end: f64, color: &'static str| {
            let track = if effects_pinned {
                let row = busy.iter()
                    .position(|spans| spans.iter().all(|&(a, b)| b <= start + 1e-6 || a >= end - 1e-6))
                    .unwrap_or(7);
                busy[row].push((start, end));
                row as u32 + 1
            } else { 0 };
            effects.push(plain(None, name, start, end, track, color));
        };
        let whole = duration.max(0.01);
        let fx = &project.video_effects;
        match fx.current_look() {
            Some("Clean") => {}
            Some(look) => push_global(format!("Look: {look}"), 0.0, whole, "#7a4bb0"),
            None => push_global("Color grade".into(), 0.0, whole, "#7a4bb0"),
        }
        if fx.edge_outline {
            push_global(if fx.neon_rainbow { "Neon edges (rainbow)".into() } else { "Neon edges".into() }, 0.0, whole, "#d63fb0");
        }
        let stylize: Vec<&str> = [("Shake", fx.shake > 0.0), ("Flicker", fx.flicker > 0.4), ("Pixelate", fx.pixelate >= 2.0), ("Posterize", fx.posterize >= 2.0),
            ("Duotone", fx.duotone), ("RGB split", fx.rgb_split > 0.3), ("Grain", fx.grain > 0.5), ("Vignette", fx.vignette > 0.5), ("Blur", fx.blur > 0.0),
            ("Zoom", fx.zoom > 100.3), ("Rotation", fx.rotation.abs() > 0.01)]
            .into_iter().filter(|(_, on)| *on).map(|(n, _)| n).collect();
        if !stylize.is_empty() { push_global(stylize.join(", "), 0.0, whole, "#8a5a1e"); }
        if project.motion_blur { push_global("Motion blur".into(), 0.0, whole, "#4f6b8a"); }
        if project.ducking.enabled {
            for [a, b] in project.ducking.merged() {
                push_global("Music dip".into(), a, b, "#2f7a53");
            }
        }
        let tf = &project.style.fx;
        let text: Vec<&str> = [("Karaoke", tf.karaoke), ("Neon flicker", tf.flicker > 0.5), ("Beat pulse", tf.beat_pulse > 0.5), ("RGB split", tf.rgb_split > 0.5),
            ("Jitter", tf.jitter > 0.5), ("Scanlines", tf.scanlines > 0.5), ("Wave", tf.wave > 0.5), ("3D drift", tf.drift_3d > 0.5),
            ("Gradient", tf.fill == "gradient"), ("Chrome", tf.fill == "chrome"), ("Blur in", tf.entrance == "blur_in"), ("Scale pop", tf.entrance == "scale_pop"),
            ("Word pop", tf.entrance == "word_pop"), ("Glow", project.style.glow), ("Behind subject", project.style.behind_subject)]
            .into_iter().filter(|(_, on)| *on).map(|(n, _)| n).collect();
        if !text.is_empty() && !project.lyrics.is_empty() {
            let a = project.lyrics.iter().map(|l| l.start).fold(f64::INFINITY, f64::min);
            let b = project.lyrics.iter().map(|l| l.end).fold(0.0, f64::max);
            push_global(format!("Text: {}", text.join(", ")), a, b, "#a0385c");
        }
        let name = if project.name.trim().is_empty() {
            path.and_then(Path::file_stem).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Untitled".into())
        } else {
            project.name.clone()
        };
        Self {
            name,
            path: path.map(|p| p.display().to_string()).unwrap_or_default(),
            duration,
            full_duration: full,
            fps: project.fps,
            width: project.export_width,
            height: project.export_height,
            frame: project.frame.clone(),
            media,
            clips,
            clip_sources: project.clips.iter().map(|clip| WaveRef {
                path: clip.path.display().to_string(), from: clip.source_start, rate: clip.effective_speed(),
            }).collect(),
            clip_fades: project.clips.iter().map(|c| [c.fade_in, c.fade_out]).collect(),
            audio_fades: project.audio_tracks.iter().map(|t| [t.fade_in, t.fade_out]).collect(),
            clip_order: project.paint_order().into_iter().map(|(index, _)| index).collect(),
            clip_mutes: project.clips.iter().map(|clip| clip.muted).collect(),
            audio_mutes: project.audio_tracks.iter().map(|track| track.muted).collect(),
            video_gaps: project.video_gaps(),
            lyrics,
            text_looks: project.text_looks.iter().map(|look| look.name.clone()).collect(),
            audio,
            images,
            effects,
            slow_ranges: project.slows.clone(),
            slow_mode: project.slow_mode.clone(),
            beats: beats::timeline_beats(project),
            tracks: [("show_video", project.show_video), ("mute_video", project.mute_video), ("show_audio", project.show_audio),
                ("mute_audio", project.mute_audio), ("show_lyrics", project.show_lyrics), ("lock_lyrics", project.lock_lyrics),
                ("show_images", project.show_images), ("show_adjustments", project.show_adjustments),
                ("mix_game_audio", project.mix_game_audio), ("end_at_audio", project.end_at_audio)]
                .into_iter().collect(),
            mixer: Mixer {
                song: project.song.as_deref().map(file_name),
                song_volume: project.song_volume,
                tracks: project.audio_tracks.iter().enumerate().map(|(index, track)| MixerTrack {
                    beats: beats::source_beats(project, Some(index)),
                    index,
                    name: if track.name.trim().is_empty() { file_name(&track.path) } else { track.name.clone() },
                }).collect(),
                ducking_enabled: project.ducking.enabled,
                ducking_level: project.ducking.level,
                ducking_ramp: project.ducking.ramp,
                ducking_ranges: project.ducking.merged().len(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_envy_engine::model::AudioTrack;

    #[test]
    fn silent_filmstrip_and_track_fades_follow_source_indices() {
        let project: Project = serde_json::from_value(serde_json::json!({
            "clips":[{"name":"Silent","path":"test.mp4","source_start":2,"source_end":8,
                "fps":24,"height":72,"width":128,"has_audio":false,"speed":1.5,"fade_in":0.75}],
            "audio_tracks":[{"path":"a.wav","length":2,"fade_out":0.5}],
            "song":"music.wav","song_duration":5
        })).unwrap();
        let view = ProjectView::new(&project, None);
        assert!(view.clips[0].wave.is_none());
        let source = &view.clip_sources[0];
        assert_eq!((source.path.as_str(), source.from, source.rate), ("test.mp4", 2.0, 1.5));
        assert_eq!(view.clip_fades, [[0.75, 0.0]]);
        assert_eq!(view.audio_fades, [[0.0, 0.5]]);
        assert_eq!(view.audio.len(), 2);
    }

    #[test]
    fn selected_track_beats_follow_source_trim_and_speed() {
        let mut project = Project {
            song: Some("song.wav".into()), song_duration: Some(10.0),
            audio_tracks: vec![AudioTrack { path: "beat.wav".into(), start: 2.0,
                source_start: 1.0, speed: 2.0, length: 4.0, ..Default::default() }],
            ..Default::default()
        };
        project.detected_beats.insert("song.wav".into(), vec![0.5]);
        project.detected_beats.insert("beat.wav".into(), vec![0.1, 1.0, 2.0, 12.0]);
        let view = ProjectView::new(&project, None);
        assert_eq!(view.beats, [0.5]);
        assert_eq!(view.mixer.tracks[0].beats, [2.0, 2.5]);
        assert_eq!(crate::speech::beat_source(&project, Some(0)).unwrap(), project.audio_tracks[0].path);
        assert!(crate::speech::beat_source(&project, Some(1)).is_none());
    }

    #[test]
    fn mixer_includes_tracks_that_do_not_have_a_playable_range() {
        let project = Project {
            audio_tracks: vec![AudioTrack { name: String::new(), path: "music.wav".into(), start: 10.0, ..Default::default() }],
            ..Default::default()
        };
        let view = ProjectView::new(&project, None);
        assert!(view.audio.is_empty());
        assert_eq!(view.mixer.tracks.len(), 1);
        assert_eq!(view.mixer.tracks[0].index, 0);
        assert_eq!(view.mixer.tracks[0].name, "music.wav");
    }

    #[test]
    fn audio_end_keeps_the_full_editable_timeline() {
        use sl_envy_engine::model::Lyric;
        let project = Project {
            song: Some("music.wav".into()),
            song_duration: Some(2.0),
            end_at_audio: true,
            lyrics: vec![Lyric { start: 1.0, end: 5.0, text: "Tail".into(), confidence: None, estimated: None,
                reviewed: false, color: None, keyframes: vec![], look: None, look_overrides: Default::default(), row: None }],
            ..Default::default()
        };
        let view = ProjectView::new(&project, None);
        assert_eq!(view.duration, 2.0);
        assert_eq!(view.full_duration, 5.0);
        assert_eq!(view.lyrics[0].item.end, 5.0);
    }
}

#[cfg(test)]
mod audio_row_view {
    use super::*;
    use sl_envy_engine::model::AudioTrack;

    #[test]
    fn dragged_row_reaches_the_view() {
        let clip = |start: f64, length: f64| AudioTrack { start, length, media_duration: Some(60.0), ..Default::default() };
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), serde_json::to_string(&Project { audio_tracks: vec![clip(0.0, 40.0), clip(5.0, 10.0)], ..Default::default() }).unwrap()).unwrap();
        let mut session = sl_envy_engine::session::Session::open(file.path().to_path_buf()).unwrap();
        let before = ProjectView::new(&session.project, None);
        assert_eq!(before.audio.iter().map(|i| i.track).collect::<Vec<_>>(), vec![0, 0]);
        session.apply(sl_envy_engine::session::Edit::Times { item: sl_envy_engine::items::Item::Audio(1), start: 5.0, end: 15.0, track_delta: -1 }).unwrap();
        let after = ProjectView::new(&session.project, None);
        assert_eq!(after.audio.iter().map(|i| i.track).collect::<Vec<_>>(), vec![2, 1]);
    }

    #[test]
    fn dragged_effect_image_and_lyric_rows_reach_the_view_and_survive_reopen() {
        use sl_envy_engine::{
            items::Item as EngineItem,
            session::{Edit, LyricEdit, Session},
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("project.json");
        // Old project JSON with no "row" fields anywhere.
        std::fs::write(&path, r#"{
            "clips":[{"name":"A","path":"a.mkv","fps":30,"width":64,"height":64,"has_audio":false,"source_start":0,"source_end":10}],
            "adjustments":[{"start":1.0,"end":5.0}],
            "slows":[{"start":2.0,"end":4.0,"speed":0.5}],
            "bars":{"height_pct":10.0,"start":2.0,"end":4.0},
            "motion_blur":true,
            "images":[{"path":"a.png","name":"A","start":0.0,"end":6.0},{"path":"b.png","name":"B","start":1.0,"end":4.0}],
            "lyrics":[{"start":0.0,"end":4.0,"text":"One"},{"start":0.5,"end":2.0,"text":"Two"},{"start":2.5,"end":3.5,"text":"Three"}]
        }"#).unwrap();

        let mut session = Session::open(path.clone()).unwrap();
        let before = ProjectView::new(&session.project, None);
        assert_eq!(before.effects.iter().map(|i| i.track).collect::<Vec<_>>(), vec![0, 0, 0, 0]);
        assert_eq!(before.images.iter().map(|i| i.item.track).collect::<Vec<_>>(), vec![0, 0]);
        assert_eq!(before.lyrics.iter().map(|i| i.item.track).collect::<Vec<_>>(), vec![0, 0, 0]);

        // Drag slow up onto adjustment -> swaps rows; global Motion blur takes the next free row.
        session.apply(Edit::Times { item: EngineItem::Slow(0), start: 2.0, end: 4.0, track_delta: -1 }).unwrap();
        // Drag second image up onto first -> swaps rows.
        session.apply(Edit::Times { item: EngineItem::Image(1), start: 1.0, end: 4.0, track_delta: -1 }).unwrap();
        // Drag multi-selected lyrics [1, 2] up onto lyric 0 -> swaps rows.
        session.apply(Edit::Lyrics { action: LyricEdit::Shift { indices: vec![1, 2], seconds: 0.0, row_delta: -1 } }).unwrap();

        let after = ProjectView::new(&session.project, None);
        assert_eq!(after.effects.iter().map(|i| i.track).collect::<Vec<_>>(), vec![2, 1, 3, 4]);
        assert_eq!(after.images.iter().map(|i| i.item.track).collect::<Vec<_>>(), vec![2, 1]);
        assert_eq!(after.lyrics.iter().map(|i| i.item.track).collect::<Vec<_>>(), vec![2, 1, 1]);

        // Save & reopen preserves the exact view rows.
        session.save(None).unwrap();
        let reopened = Session::open(path).unwrap();
        let reopened_view = ProjectView::new(&reopened.project, None);
        assert_eq!(reopened_view.effects.iter().map(|i| i.track).collect::<Vec<_>>(), vec![2, 1, 3, 4]);
        assert_eq!(reopened_view.images.iter().map(|i| i.item.track).collect::<Vec<_>>(), vec![2, 1]);
        assert_eq!(reopened_view.lyrics.iter().map(|i| i.item.track).collect::<Vec<_>>(), vec![2, 1, 1]);

        // Undo restores lyrics back to unpinned (track 0).
        session.apply(Edit::Undo).unwrap();
        let undone = ProjectView::new(&session.project, None);
        assert_eq!(undone.lyrics.iter().map(|i| i.item.track).collect::<Vec<_>>(), vec![0, 0, 0]);
    }
}
