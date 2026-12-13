//! Editable project sections shared by Classic and Studio proposals.
use crate::model::{AudioTrack, Project};
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Part {
    Clips,
    Lyrics,
    Style,
    Format,
    Effects,
    Ducking,
    Audio,
    Beats,
    Ramps,
    Adjustments,
    Looks,
    Motion,
    Bars,
    Images,
    Visibility,
    Lock,
    FrameRate,
    Name,
}

pub const PARTS: [Part; 18] = [
    Part::Clips,
    Part::Lyrics,
    Part::Style,
    Part::Format,
    Part::Effects,
    Part::Ducking,
    Part::Audio,
    Part::Beats,
    Part::Ramps,
    Part::Adjustments,
    Part::Looks,
    Part::Motion,
    Part::Bars,
    Part::Images,
    Part::Visibility,
    Part::Lock,
    Part::FrameRate,
    Part::Name,
];

#[derive(Serialize, Deserialize)]
struct AudioPart {
    song: Option<std::path::PathBuf>,
    song_duration: Option<f64>,
    song_volume: f32,
    audio_tracks: Vec<AudioTrack>,
    mix_game_audio: bool,
    end_at_audio: bool,
}

/// A part of the project as bytes. Timeline colors are left out: the editor
/// reassigns them on every change, and they are not an edit.
pub fn read_part(p: &Project, part: Part) -> Vec<u8> {
    let uncolored_clips = || {
        p.clips
            .iter()
            .cloned()
            .map(|mut c| {
                c.timeline_color = None;
                c
            })
            .collect::<Vec<_>>()
    };
    let uncolored_tracks = || {
        p.audio_tracks
            .iter()
            .cloned()
            .map(|mut a| {
                a.timeline_color = None;
                a
            })
            .collect::<Vec<_>>()
    };
    match part {
        Part::Looks => serde_json::to_vec(&p.text_looks),
        Part::Motion => serde_json::to_vec(&(
            &p.motion_blur,
            &p.motion_samples,
            &p.shutter_angle,
            &p.smooth_shutter,
        )),
        Part::Bars => serde_json::to_vec(&(&p.bars, &p.cinematic_bars)),
        Part::Images => serde_json::to_vec(&p.images),
        Part::Visibility => serde_json::to_vec(&(
            &p.show_video,
            &p.show_audio,
            &p.show_images,
            &p.mute_video,
            &p.mute_audio,
        )),
        Part::Lock => serde_json::to_vec(&p.lock_lyrics),
        Part::FrameRate => serde_json::to_vec(&p.fps),
        Part::Name => serde_json::to_vec(&p.name),
        Part::Clips => serde_json::to_vec(&uncolored_clips()),
        Part::Lyrics => serde_json::to_vec(&(&p.lyrics, p.show_lyrics)),
        Part::Beats => serde_json::to_vec(&p.detected_beats),
        Part::Ramps => serde_json::to_vec(&(&p.slows, &p.slow_mode)),
        Part::Adjustments => serde_json::to_vec(&(&p.adjustments, p.show_adjustments)),
        Part::Style => serde_json::to_vec(&p.style),
        Part::Format => serde_json::to_vec(&(p.export_width, p.export_height, &p.frame)),
        Part::Effects => serde_json::to_vec(&p.video_effects),
        Part::Ducking => serde_json::to_vec(&p.ducking),
        Part::Audio => serde_json::to_vec(&AudioPart {
            song: p.song.clone(),
            song_duration: p.song_duration,
            song_volume: p.song_volume,
            audio_tracks: uncolored_tracks(),
            mix_game_audio: p.mix_game_audio,
            end_at_audio: p.end_at_audio,
        }),
    }
    .unwrap_or_default()
}

pub fn write_part(p: &mut Project, part: Part, bytes: &[u8]) -> Result<(), String> {
    let bad = |e: serde_json::Error| e.to_string();
    match part {
        Part::Looks => p.text_looks = serde_json::from_slice(bytes).map_err(bad)?,
        Part::Motion => {
            (
                p.motion_blur,
                p.motion_samples,
                p.shutter_angle,
                p.smooth_shutter,
            ) = serde_json::from_slice(bytes).map_err(bad)?
        }
        Part::Bars => (p.bars, p.cinematic_bars) = serde_json::from_slice(bytes).map_err(bad)?,
        Part::Images => p.images = serde_json::from_slice(bytes).map_err(bad)?,
        Part::Visibility => {
            (
                p.show_video,
                p.show_audio,
                p.show_images,
                p.mute_video,
                p.mute_audio,
            ) = serde_json::from_slice(bytes).map_err(bad)?
        }
        Part::Lock => p.lock_lyrics = serde_json::from_slice(bytes).map_err(bad)?,
        Part::FrameRate => p.fps = serde_json::from_slice(bytes).map_err(bad)?,
        Part::Name => p.name = serde_json::from_slice(bytes).map_err(bad)?,
        Part::Clips => p.clips = serde_json::from_slice(bytes).map_err(bad)?,
        Part::Lyrics => (p.lyrics, p.show_lyrics) = serde_json::from_slice(bytes).map_err(bad)?,
        Part::Beats => p.detected_beats = serde_json::from_slice(bytes).map_err(bad)?,
        Part::Ramps => (p.slows, p.slow_mode) = serde_json::from_slice(bytes).map_err(bad)?,
        Part::Adjustments => {
            (p.adjustments, p.show_adjustments) = serde_json::from_slice(bytes).map_err(bad)?
        }
        Part::Style => p.style = serde_json::from_slice(bytes).map_err(bad)?,
        Part::Format => {
            (p.export_width, p.export_height, p.frame) = serde_json::from_slice(bytes).map_err(bad)?
        }
        Part::Effects => p.video_effects = serde_json::from_slice(bytes).map_err(bad)?,
        Part::Ducking => p.ducking = serde_json::from_slice(bytes).map_err(bad)?,
        Part::Audio => {
            let a: AudioPart = serde_json::from_slice(bytes).map_err(bad)?;
            p.song = a.song;
            p.song_duration = a.song_duration;
            p.song_volume = a.song_volume;
            p.audio_tracks = a.audio_tracks;
            p.mix_game_audio = a.mix_game_audio;
            p.end_at_audio = a.end_at_audio;
        }
    }
    Ok(())
}

/// Track writes from the actual operations. Retain only section IDs once
/// the draft is built. Model descriptions are never used as edit commands.
pub struct Trace {
    previous: Vec<Vec<u8>>,
    writes: Vec<Vec<Part>>,
}

impl Trace {
    pub fn new(p: &Project) -> Self {
        Self {
            previous: PARTS.iter().map(|&part| read_part(p, part)).collect(),
            writes: Vec::new(),
        }
    }
    pub fn record(&mut self, p: &Project) {
        let mut parts = Vec::new();
        for (prev, part) in self.previous.iter_mut().zip(PARTS) {
            let next = read_part(p, part);
            if *prev != next {
                parts.push(part);
                *prev = next;
            }
        }
        self.writes.push(parts);
    }
    pub fn finish(self) -> Vec<Vec<Part>> {
        self.writes
    }
}

#[test]
fn trace_distinguishes_edits_from_review() {
    let mut p = Project::default();
    let mut trace = Trace::new(&p);
    p.song_volume = 0.44;
    trace.record(&p);
    p.style.bold = !p.style.bold;
    trace.record(&p);
    trace.record(&p);
    assert_eq!(
        trace.finish(),
        vec![vec![Part::Audio], vec![Part::Style], vec![]]
    );
}
