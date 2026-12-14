//! Fast preview plan: what the page needs to play the edit with the
//! WebView's own hardware video decoder (like Classic's native path). The
//! page plays the source files directly and draws captions on top; the exact
//! FFmpeg picture comes back whenever playback pauses.
use serde::Serialize;
use sl_envy_engine::{
    beats::timeline_beats,
    effects::{neon_settings, Neon},
    model::{Project, VerticalPosition},
};

#[derive(Serialize)]
pub struct Segment { pub start: f64, pub end: f64, pub path: String, pub source: f64, pub speed: f64, pub height: u32 }

#[derive(Serialize)]
pub struct Sound {
    pub id: String,
    pub path: String,
    pub start: f64,
    pub end: f64,
    pub source: f64,
    pub speed: f64,
    pub volume: f32,
    pub envelope_start: f64,
    pub envelope_end: f64,
    pub fade_in: f64,
    pub fade_out: f64,
    pub music: bool,
}

#[derive(Serialize)]
pub struct Ducking { pub ranges: Vec<[f64; 2]>, pub level: f32, pub ramp: f64 }

#[derive(Serialize)]
pub struct Caption { pub start: f64, pub end: f64, pub text: String }

#[derive(Serialize)]
pub struct Look { pub size: f32, pub bold: bool, pub italic: bool, pub uppercase: bool, pub outline: f32, pub outline_color: String,
    pub color: String, pub margin: f32, pub vertical: &'static str, pub height: u32 }

#[derive(Serialize)]
pub struct Plan { pub duration: f64, pub segments: Vec<Segment>, pub sounds: Vec<Sound>, pub mix_gain: f32, pub ducking: Option<Ducking>, pub captions: Vec<Caption>, pub look: Look,
    pub grade: Grade, pub adjustments: Vec<Adjust>, pub images: Vec<Image>, pub bars: Vec<Bars> }

/// The whole-video grade, as numbers the page turns into CSS filters.
#[derive(Serialize, Default)]
pub struct Grade { pub brightness: f64, pub contrast: f64, pub saturation: f64, pub hue: f64, pub grayscale: f64, pub sepia: f64,
    pub invert: f64, pub blur: f64, pub vignette: f64, pub zoom: f64, pub rotation: f64, pub flip_h: bool, pub flip_v: bool,
    pub shake: f64, pub shake_speed: f64, pub pixel_size: u32, pub channel_shift: i32, pub grain_levels: u32,
    pub neon: Option<Neon>, pub color: ColorGrade }

#[derive(Serialize, Default)]
pub struct ColorGrade {
    pub gains: Option<[f64; 3]>,
    pub gamma: Option<f64>,
    pub posterize: Option<u32>,
    pub duotone: Option<[[u8; 3]; 2]>,
}

/// A timed adjustment layer or impact (shake, flash, zoom punch).
#[derive(Serialize)]
pub struct Adjust { pub start: f64, pub end: f64, pub brightness: f64, pub contrast: f64, pub saturation: f64, pub hue: f64,
    pub blur: f64, pub shake: f64, pub flash: f64, pub punch: f64 }

/// An image overlay; keys are [time from start, x, y, width, opacity, rotation offset, hold].
#[derive(Serialize)]
pub struct Image { pub path: String, pub start: f64, pub end: f64, pub x: f64, pub y: f64, pub width: f64, pub opacity: f64,
    pub rotation: f64, pub fade: f64, pub blur: f64, pub keys: Vec<[f64; 7]> }

#[derive(Serialize)]
pub struct Bars { pub start: f64, pub end: f64, pub height: f64, pub mode: String, pub enter: f64, pub exit: f64 }

#[cfg(test)]
fn spatial_effects(project: &Project) -> bool {
    let fx = &project.video_effects;
    fx.pixel_size() >= 2 || fx.channel_shift(project.export_height).is_some() || fx.grain_strength().is_some()
        || fx.edge_outline
}

/// Route effects that the WebView cannot reproduce through the renderer that
/// owns their definitions. Hidden or unused items leave native playback on.
#[cfg(test)]
fn exact_picture_reason(project: &Project) -> Option<&'static str> {
    let video = &project.video_effects;
    let grade_after_transform = video.posterize_levels().is_some() || video.duotone;
    let resamples = video.rotation.abs() > 0.01 || video.zoom > 100.3;
    // A component near a discrete boundary can land in a different bin after
    // the shared graph's intermediate YUV conversions and rounding.
    let before_posterize = video.temperature_tint_gains().is_some() || video.luminance_gamma().is_some()
        || video.blur > 0.0 || video.brightness != 0.0 || video.contrast != 100.0 || video.saturation != 100.0
        || video.hue.abs() > 0.5 || video.grayscale > 0.5 || video.sepia > 0.5 || video.invert > 0.5;
    // The spatial pass precedes CSS filters and transforms in the viewer.
    let spatial = spatial_effects(project);
    let order_matters = before_posterize || grade_after_transform || resamples
        || video.flip_horizontally || video.flip_vertically || video.shake > 0.05;
    if (grade_after_transform && resamples) || (video.posterize_levels().is_some() && before_posterize)
        || (spatial && order_matters)
        || video.grain_strength().is_some_and(|n| n > 100.0)
        || video.split_tone != 0.0 || video.isolate || video.sharpen != 0.0
        || video.vibrance != 0.0 || video.flicker != 0.0 || project.motion_blur
    {
        return Some("Picture effects");
    }
    if !project.frame.is_default() {
        return Some("Frame style");
    }
    if project.show_video && project.clips.iter().any(|clip| clip.chroma_key.is_some()) {
        return Some("Foreground masks");
    }
    if sl_envy_engine::slow::affects_picture(project) {
        return Some("Timed speed");
    }
    if project.show_lyrics && project.lyrics.iter().any(|lyric| {
        if lyric.text.trim().is_empty() { return false; }
        let style = project.lyric_style(lyric);
        style.fx != Default::default() || style.fill != Default::default()
            || style.glow || style.caption_card || style.white_panel || style.behind_subject
            || style.text_position_pct.is_some() || !lyric.keyframes.is_empty()
            || lyric.look.is_some() || !lyric.look_overrides.is_empty()
            || style.fade_ms > 0 || !matches!(style.layout.as_str(), "" | "normal")
            || !matches!(style.animation.as_str(), "" | "none")
            || !matches!(style.reveal.as_str(), "" | "none")
    }) {
        return Some("Caption effects");
    }
    None
}

pub fn plan(p: &Project) -> Plan {
    let duration = p.duration();
    // Cut the timeline at every clip edge and keep the clip that shows in each piece.
    let mut edges: Vec<f64> = p.paint_order().iter().flat_map(|&(i, at)| [at, at + p.clips[i].duration()]).collect();
    edges.push(0.0); edges.push(duration);
    edges.retain(|t| t.is_finite() && *t >= 0.0 && *t <= duration);
    edges.sort_by(f64::total_cmp);
    edges.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    let mut segments: Vec<Segment> = Vec::new();
    if p.show_video {
        for w in edges.windows(2) {
            let (a, b) = (w[0], w[1]);
            let Some((i, source)) = p.clip_at(a + (b - a) * 0.5) else { continue };
            let clip = &p.clips[i];
            let speed = clip.effective_speed();
            let source = source - (b - a) * 0.5 * speed;
            let path = clip.path.display().to_string();
            if let Some(last) = segments.last_mut() {
                let expected = last.source + (a - last.start) * last.speed;
                if last.path == path && (last.end - a).abs() < 1e-6 && last.speed == speed && (expected - source).abs() < 0.01 { last.end = b; continue; }
            }
            segments.push(Segment { start: a, end: b, path, source, speed, height: clip.height });
        }
    }
    let segments = with_slows(p, segments);
    let sounds = sounds(p, duration);
    // Match the shared renderer's stem attenuation even if the gameplay stem
    // is silent because the active clip has no sound or is muted.
    let music_stems = sounds.iter().filter(|sound| sound.music).count();
    let gameplay_stem = usize::from(p.source_audio_enabled() && !p.clips.is_empty());
    let mix_gain = if music_stems + gameplay_stem > 1 { 0.85 } else { 1.0 };
    let ducking = p.ducking.enabled.then(|| Ducking {
        ranges: p.ducking.merged().into_iter().take(160).collect(),
        level: p.ducking.level.clamp(0.0, 1.0),
        ramp: p.ducking.ramp.clamp(0.02, 2.0),
    });
    let s = &p.style;
    let captions = if p.show_lyrics { p.lyrics.iter().filter(|l| !l.text.trim().is_empty()).map(|l| Caption { start: l.start, end: l.end, text: l.text.clone() }).collect() } else { Vec::new() };
    let color = if !s.text_color.is_empty() { s.text_color.clone() } else if s.white_text { "#ffffff".into() } else { "#000000".into() };
    let look = Look { size: s.size, bold: s.bold, italic: s.italic, uppercase: s.uppercase, outline: if s.outline_enabled { s.outline } else { 0.0 },
        outline_color: if s.outline_color.is_empty() { "#000000".into() } else { s.outline_color.clone() }, color, margin: s.margin,
        vertical: match s.vertical_position() { VerticalPosition::Top => "top", VerticalPosition::Middle => "middle", VerticalPosition::Bottom => "bottom" },
        height: p.export_height };
    let fx = &p.video_effects;
    let grade = Grade { brightness: (1.0 + fx.brightness / 100.0).max(0.0), contrast: fx.contrast / 100.0, saturation: fx.saturation / 100.0,
        hue: fx.hue.clamp(-180.0, 180.0), grayscale: (fx.grayscale / 100.0).clamp(0.0, 1.0), sepia: (fx.sepia / 100.0).clamp(0.0, 1.0),
        invert: (fx.invert / 100.0).clamp(0.0, 1.0), blur: fx.blur / 1080.0, vignette: (fx.vignette / 100.0).clamp(0.0, 1.0),
        zoom: (fx.zoom / 100.0).clamp(1.0, 4.0), rotation: fx.rotation.clamp(-45.0, 45.0), flip_h: fx.flip_horizontally, flip_v: fx.flip_vertically,
        shake: (fx.shake / 100.0).clamp(0.0, 0.1), shake_speed: fx.shake_speed.clamp(10.0, 100.0) / 50.0,
        // FFmpeg receives one decimal place, then converts alls to an integer.
        grain_levels: fx.grain_strength().map(|n| ((n * 10.0).round_ties_even() / 10.0).round_ties_even() as u32).unwrap_or(0),
        pixel_size: fx.pixel_size(), channel_shift: fx.channel_shift(p.export_height).unwrap_or(0),
        neon: fx.edge_outline.then(|| neon_settings(fx, p.export_height, &timeline_beats(p))),
        color: ColorGrade { gains: fx.temperature_tint_gains(), gamma: fx.luminance_gamma(),
            posterize: fx.posterize_levels(), duotone: fx.duotone_colors() } };
    let adjustments = if p.show_adjustments { p.adjustments.iter().filter_map(|a| {
        let (start, end) = a.filter_range()?;
        Some(Adjust { start, end, brightness: (a.brightness / 100.0).clamp(-1.0, 1.0), contrast: (a.contrast / 100.0).clamp(0.0, 2.0),
            saturation: (a.saturation / 100.0).clamp(0.0, 3.0), hue: a.hue.clamp(-180.0, 180.0), blur: a.blur.clamp(0.0, 60.0) / 1080.0,
            shake: (a.shake / 100.0).clamp(0.0, 1.0) * 0.035, flash: (a.flash / 100.0).clamp(0.0, 1.0) * 0.85, punch: (a.punch / 100.0).clamp(0.0, 1.0) })
    }).collect() } else { Vec::new() };
    let images = if p.show_images { p.images.iter().filter_map(|i| {
        let (start, end) = p.image_range(i)?;
        let mut keys: Vec<[f64; 7]> = i.keyframes.iter().filter(|k| k.time.is_finite() && k.time >= 0.0).map(|k| [k.time, k.x_pct as f64, k.y_pct as f64,
            k.width_pct.clamp(1.0, 100.0) as f64, k.opacity_pct.clamp(0.0, 100.0) as f64, k.rotation_offset, if k.easing == "hold" { 1.0 } else { 0.0 }]).collect();
        keys.sort_by(|a, b| a[0].total_cmp(&b[0]));
        if keys.first().is_some_and(|k| k[0] > 0.0001) { keys.insert(0, [0.0, i.x_pct as f64, i.y_pct as f64, i.width_pct.clamp(1.0, 100.0) as f64, 100.0, 0.0, 0.0]); }
        Some(Image { path: i.path.display().to_string(), start, end, x: i.x_pct as f64, y: i.y_pct as f64, width: i.width_pct.clamp(1.0, 100.0) as f64,
            opacity: (i.opacity / 100.0).clamp(0.0, 1.0) as f64, rotation: i.rotation, fade: (i.fade_ms / 1000.0).clamp(0.0, (end - start) / 2.0),
            blur: i.blur.clamp(0.0, 100.0) / 1080.0, keys })
    }).collect() } else { Vec::new() };
    let full = p.duration();
    let bars = p.cinema_layers().filter_map(|b| {
        let (start, end) = b.range(full)?;
        Some(Bars { start, end, height: b.height_pct.clamp(0.0, 30.0) as f64 / 100.0, mode: b.mode.clone(),
            enter: (b.enter_seconds as f64).clamp(0.1, 6.0).min((end - start) * 0.48), exit: (b.exit_seconds as f64).clamp(0.1, 6.0).min((end - start) * 0.48) })
    }).collect();
    Plan { duration, segments, sounds, mix_gain, ducking, captions, look, grade, adjustments, images, bars }
}

fn sounds(project: &Project, duration: f64) -> Vec<Sound> {
    let mut sounds = Vec::new();
    let volume = |value: f32| if value.is_finite() { value.clamp(0.0, 2.0) } else { 1.0 };

    if project.source_audio_enabled() {
        let intervals = project.audible_intervals();
        for (index, (clip, start)) in project.clips.iter().zip(project.clip_starts()).enumerate() {
            if !clip.has_audio || clip.muted { continue; }

            let length = clip.duration();
            let fade_in = clip.fade_in.clamp(0.0, length);
            let fade_out = clip.fade_out.clamp(0.0, length - fade_in);
            let speed = clip.effective_speed();
            for (part, &(from, to)) in intervals[index].iter().enumerate() {
                let end = (start + to).min(duration);
                if end <= start + from { continue; }
                sounds.push(Sound {
                    id: format!("clip-{index}-{part}"),
                    path: clip.path.display().to_string(),
                    start: start + from, end, source: clip.source_start + from * speed, speed,
                    volume: 1.0, envelope_start: start, envelope_end: start + length,
                    fade_in, fade_out, music: false,
                });
            }
        }
    }

    if project.music_enabled() {
        if let Some(song) = &project.song {
            sounds.push(Sound {
                id: "song".into(),
                path: song.display().to_string(), start: 0.0, end: duration, source: 0.0, speed: 1.0,
                volume: volume(project.song_volume), envelope_start: 0.0, envelope_end: duration,
                fade_in: 0.0, fade_out: 0.0, music: true,
            });
        }
        for (index, track) in project.audio_tracks.iter().enumerate().filter(|(_, track)| !track.muted) {
            let Some((start, end)) = track.range(duration) else { continue };
            let length = end - start;
            sounds.push(Sound {
                id: format!("track-{index}"),
                path: track.path.display().to_string(),
                start, end, source: track.source_start.max(0.0), speed: track.effective_speed(),
                volume: volume(track.volume), envelope_start: start, envelope_end: end,
                fade_in: track.fade_in.min(length).max(0.0), fade_out: track.fade_out.min(length).max(0.0), music: true,
            });
        }
    }
    sounds
}

/// Splits pieces at slow-motion ranges. Inside a range the source runs at
/// the range's rate, so everything after it in the same clip starts later
/// in the source, as in the export (`slow::append`).
fn with_slows(p: &Project, segments: Vec<Segment>) -> Vec<Segment> {
    let min = 4.0 / p.fps.max(1.0);
    let mut ranges: Vec<(f64, f64, f64)> = p.slows.iter()
        .filter(|r| r.speed.is_finite() && (r.speed - 1.0).abs() > 0.005 && r.end - r.start >= min)
        .map(|r| (r.start, r.end, r.speed.clamp(0.1, 4.0))).collect();
    if ranges.is_empty() { return segments; }
    ranges.sort_by(|a, b| a.0.total_cmp(&b.0));
    let order = p.paint_order();
    let rate_at = |t: f64| ranges.iter().find(|r| t >= r.0 && t < r.1).map_or(1.0, |r| r.2);
    // Extra source time (in timeline seconds) a slow range adds between a and b.
    let shift = |a: f64, b: f64| ranges.iter().map(|r| (r.1.min(b) - r.0.max(a)).max(0.0) * (r.2 - 1.0)).sum::<f64>();
    let mut out = Vec::new();
    for seg in segments {
        let clip_start = p.clip_at(seg.start + (seg.end - seg.start) * 0.5)
            .and_then(|(i, _)| order.iter().find(|(j, _)| *j == i).map(|(_, at)| *at)).unwrap_or(seg.start);
        let mut cuts = vec![seg.start, seg.end];
        for r in &ranges { for t in [r.0, r.1] { if t > seg.start && t < seg.end { cuts.push(t); } } }
        cuts.sort_by(f64::total_cmp);
        for w in cuts.windows(2) {
            let (a, b) = (w[0], w[1]);
            if b - a < 1e-6 { continue; }
            let rate = rate_at(a + (b - a) * 0.5);
            let source = seg.source + (a - seg.start) * seg.speed + shift(clip_start, a) * seg.speed;
            out.push(Segment { start: a, end: b, path: seg.path.clone(), source, speed: seg.speed * rate, height: seg.height });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_envy_engine::model::{AudioTrack, Clip};

    #[test]
    fn fast_playback_uses_the_shared_renderer_for_effects_it_cannot_match() {
        use serde_json::json;
        let mut project = Project::default();
        assert_eq!(exact_picture_reason(&project), None);
        for patch in [
            json!({ "post": 6, "tRot": 19 }), json!({ "post": 6, "cGamma": 155 }), json!({ "pix": 40, "post": 4 }),
            json!({ "edge": true, "cGamma": 155 }), json!({ "grain": 18, "cGamma": 155 }), json!({ "rgbs": 10, "tRot": 12 }),
        ] {
            project.video_effects = serde_json::from_value(patch).unwrap();
            assert_eq!(exact_picture_reason(&project), Some("Picture effects"));
        }
        project.video_effects = Default::default();
        project.style.fx.karaoke = true;
        assert_eq!(exact_picture_reason(&project), None);
        project.lyrics = serde_json::from_value(json!([{ "start": 0.0, "end": 2.0, "text": "Test" }])).unwrap();
        assert_eq!(exact_picture_reason(&project), Some("Caption effects"));
        project.show_lyrics = false;
        assert_eq!(exact_picture_reason(&project), None);
    }

    #[test]
    fn neon_uses_the_same_thresholds_glow_and_timing_as_exact() {
        let mut project = Project::default();
        project.export_height = 720;
        project.video_effects.edge_outline = true;
        project.video_effects.neon_rainbow = true;
        project.video_effects.neon_pulse = 80.0;
        assert!(spatial_effects(&project));
        assert_eq!(exact_picture_reason(&project), None);
        let neon = plan(&project).grade.neon.unwrap();
        assert_eq!(neon, neon_settings(&project.video_effects, 720, &[]));
        assert_eq!(neon.sigma, [8.27, 2.6, 0.47]);
        assert!(neon.rainbow);
        assert_eq!(neon_settings(&project.video_effects, 720, &[0.1, 0.6, 1.1]).pulse, Some([0.5, 0.1, 1.2]));
    }

    #[test]
    fn grain_uses_export_strength_and_keeps_spatial_order() {
        let mut project = Project::default();
        assert!(!spatial_effects(&project));
        project.video_effects.grain = 18.0;
        assert!(spatial_effects(&project));
        assert_eq!(plan(&project).grade.grain_levels, 11);
        assert!(project.video_effects.filters(1280, 720).iter().any(|f| f.contains("noise=alls=10.8:allf=u")));
        project.video_effects.rgb_split = 18.0;
        project.video_effects.pixelate = 8.0;
        assert_eq!(exact_picture_reason(&project), None);
        project.video_effects.grain = 0.5;
        assert_eq!(plan(&project).grade.grain_levels, 0);
    }

    #[test]
    fn spatial_grade_scales_and_rounds_like_the_export_graph() {
        let mut project = Project::default();
        project.export_height = 540;
        project.video_effects.pixelate = 72.0;
        project.video_effects.rgb_split = 9.0;
        assert_eq!(exact_picture_reason(&project), None);
        let grade = plan(&project).grade;
        assert_eq!((grade.pixel_size, grade.channel_shift), (60, 4));
        project.export_height = 2160;
        assert_eq!(plan(&project).grade.channel_shift, 18);
    }

    #[test]
    fn native_color_grade_uses_the_shared_effect_parameters() {
        let mut project = Project::default();
        project.video_effects.temperature = 50.0;
        project.video_effects.tint = -20.0;
        project.video_effects.gamma = 150.0;
        project.video_effects.duotone = true;
        project.video_effects.shadows = "#204080".into();
        project.video_effects.highlights = "#ffe0c0".into();
        assert_eq!(exact_picture_reason(&project), None);
        let native = plan(&project).grade.color;
        assert_eq!(native.gains, project.video_effects.temperature_tint_gains());
        assert_eq!(native.gamma, Some(1.5));
        assert_eq!(native.duotone, Some([[32, 64, 128], [255, 224, 192]]));
        project.video_effects = serde_json::from_value(serde_json::json!({ "post": 7 })).unwrap();
        assert_eq!(exact_picture_reason(&project), None);
        assert_eq!(plan(&project).grade.color.posterize, Some(7));
    }

    #[test]
    fn mixer_previews_open_ended_tracks_and_keeps_duplicate_sources_separate() {
        let track = AudioTrack {
            path: "mix.wav".into(), start: 2.0, source_start: 0.4, volume: 1.7,
            fade_in: 0.25, fade_out: 0.5, ..AudioTrack::default()
        };
        let mut project = Project {
            song: Some("mix.wav".into()), song_duration: Some(8.0), song_volume: 1.5,
            audio_tracks: vec![track.clone(), track], ..Project::default()
        };
        project.ducking.enabled = true;
        project.ducking.ranges = vec![[1.0, 2.0], [2.1, 3.0]];
        let plan = plan(&project);

        assert_eq!(plan.sounds.iter().map(|sound| sound.id.as_str()).collect::<Vec<_>>(),
            ["song", "track-0", "track-1"]);
        let track = &plan.sounds[1];
        assert_eq!((track.start, track.end, track.source), (2.0, 8.0, 0.4));
        assert_eq!((track.volume, track.fade_in, track.fade_out), (1.7, 0.25, 0.5));
        assert_eq!(plan.ducking.unwrap().ranges, [[1.0, 3.0]]);
        assert_eq!(plan.mix_gain, 0.85);
    }

    #[test]
    fn masked_game_audio_keeps_the_visible_clips_original_trim_and_fade() {
        let clip = |path: &str, track, start, end, muted| Clip {
            path: path.into(), name: path.into(), track, timeline_start: Some(start), muted,
            source_start: 1.0, source_end: end, has_audio: true, fade_out: 1.0,
            media_duration: None, chroma_key: None, fps: 30.0, width: 16, height: 16,
            uid: 0, timeline_color: None, fade_in: 0.0, speed: 1.0,
        };
        let project = Project {
            clips: vec![clip("lower.mp4", 1, 0.0, 6.0, false), clip("upper.mp4", 0, 1.0, 3.0, true)],
            ..Project::default()
        };
        let sounds = sounds(&project, 5.0);
        assert_eq!(sounds.len(), 2);
        assert_eq!((sounds[0].start, sounds[0].end), (0.0, 1.0));
        assert_eq!((sounds[1].start, sounds[1].end, sounds[1].source), (3.0, 5.0, 4.0));
        assert_eq!((sounds[1].envelope_start, sounds[1].envelope_end, sounds[1].fade_out), (0.0, 5.0, 1.0));
    }
}
