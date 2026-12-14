//! An open project for a front end that edits through messages: drags,
//! splits, deletes, undo and saving, with the same math as the egui editor.
use crate::{
    beats::{self, Source},
    items::{self, Handle, Item},
    model::{AudioTrack, Clip, FrameStyle, Project},
    storage::{self, History},
};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

pub struct Session {
    id: u64,
    revision: u64,
    pub project: Project,
    pub path: Option<PathBuf>,
    pub history: History,
    copied_clip: Option<Clip>,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Edit {
    Times { item: Item, start: f64, end: f64, #[serde(default)] track_delta: i32 },
    Split { at: f64, snap_beats: bool, beat_track: Option<usize> },
    Delete { item: Item },
    Timeline { item: Item, action: TimelineAction },
    Frame { crop: Option<String>, blurred: Option<bool>, blur: Option<u8> },
    Paste { at: f64 },
    Fade { item: Item, incoming: bool, seconds: f64 },
    CloseGap { at: f64, include_layers: bool },
    /// One inspector change: see `inspect::set`.
    Set { item: Item, key: String, value: serde_json::Value },
    /// A Look page change: see `inspect::set_look`.
    Look { key: String, value: serde_json::Value },
    LookBatch { changes: Vec<LookChange> },
    TextLook { action: crate::text_look::Edit },
    VideoLook { action: crate::video_look::Edit },
    MotionLook { action: crate::motion_look::Edit },
    /// Project output settings edited together by Deliver.
    Output {
        name: Option<String>,
        fps: Option<f64>,
        size: Option<OutputSize>,
    },
    /// New text for several lyric lines at once (timings stay).
    Texts { changes: Vec<(usize, String)>, #[serde(default)] expected: Vec<(usize, String)> },
    Lyrics { action: LyricEdit },
    /// A project-wide tool: track switches, mixing, timeline edits and beat cuts.
    Tool { name: String, #[serde(default)] at: f64, #[serde(default)] value: serde_json::Value },
    Undo,
    Redo,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TimelineAction {
    Duplicate, Raise, Lower, Mute, Detach, Join, Cut { at: f64 },
}

fn append_clip(project: &mut Project, mut clip: Clip, at: f64) -> Result<(), String> {
    if !at.is_finite() || at < 0.0 { return Err("Invalid paste position.".into()); }
    clip.uid = project.clips.iter().map(|c| c.uid).max().unwrap_or(0)
        .checked_add(1).ok_or("No free clip identifier.")?;
    clip.timeline_start = Some(at);
    clip.timeline_color = None;
    let starts: Vec<_> = project.clip_starts().collect();
    for (c, start) in project.clips.iter_mut().zip(starts) { c.timeline_start = Some(start); }
    project.clips.push(clip);
    Ok(())
}

fn timeline_action(p: &mut Project, item: Item, action: TimelineAction) -> Result<(), String> {
    use TimelineAction::*;
    if !item.exists(p) { return Err("That item is gone.".into()); }
    let (start, end) = item.times(p);
    if let Cut { at } = &action {
        let margin = match item { Item::Clip(i) => 0.08 / p.clips[i].effective_speed(), _ => 0.08 };
        if !at.is_finite() || *at <= start + margin || *at >= end - margin {
            return Err("Cut farther from the edge of the item.".into());
        }
    }
    match (item, action) {
        (Item::Clip(i), Duplicate) => {
            let mut clip = p.clips[i].clone();
            clip.track = clip.track.saturating_add(1).min(7);
            append_clip(p, clip, start)?;
        }
        (Item::Clip(i), Raise) if p.clips[i].track > 0 => p.clips[i].track -= 1,
        (Item::Clip(i), Lower) if p.clips[i].track < 7 => p.clips[i].track += 1,
        (Item::Clip(i), Mute) => p.clips[i].muted = !p.clips[i].muted,
        (Item::Clip(i), Detach) => {
            let clip = &mut p.clips[i];
            if !clip.has_audio || clip.muted { return Err("This clip has no active audio.".into()); }
            p.audio_tracks.push(AudioTrack {
                path: clip.path.clone(), name: clip.name.clone(), start,
                source_start: clip.source_start, length: clip.duration(), speed: clip.effective_speed(),
                media_duration: clip.media_duration, volume: 1.0, fade_in: clip.fade_in,
                fade_out: clip.fade_out, ..Default::default()
            });
            clip.muted = true;
            p.mix_game_audio = true;
        }
        (Item::Clip(i), Join) => {
            if !p.join_next_clip(i) { return Err("Choose the first half of a matching split pair.".into()); }
        }
        (Item::Clip(i), Cut { at }) => {
            if !p.split_clip_at(i, at) { return Err("Cannot cut at this position.".into()); }
        }
        (Item::Audio(i), Mute) => p.audio_tracks[i].muted = !p.audio_tracks[i].muted,
        (Item::Audio(i), Duplicate) => {
            let mut track = p.audio_tracks[i].clone();
            track.timeline_color = None;
            p.audio_tracks.push(track);
        }
        (Item::Audio(i), Cut { at }) => {
            let left = &mut p.audio_tracks[i];
            let mut right = left.clone();
            left.length = at - start;
            left.fade_out = 0.0;
            left.fade_in = left.fade_in.min(left.length);
            right.start = at;
            right.source_start += (at - start) * right.effective_speed();
            right.length = end - at;
            right.fade_in = 0.0;
            right.fade_out = right.fade_out.min(right.length);
            right.timeline_color = None;
            p.audio_tracks.push(right);
        }
        (Item::Cinema(i), action @ (Duplicate | Cut { .. })) => {
            let bars = p.cinema_mut(i).ok_or("That range is gone.")?;
            let mut copy = bars.clone();
            if let Cut { at } = action {
                bars.end = at;
                copy.start = at;
                copy.end = end;
            }
            p.cinematic_bars.push(copy);
        }
        _ => return Err("This action isn't available for that item.".into()),
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct LookChange {
    key: String,
    value: serde_json::Value,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LyricEdit {
    Add { at: f64 },
    Merge { indices: Vec<usize> },
    Delete { indices: Vec<usize> },
    Shift { indices: Vec<usize>, seconds: f64 },
    Stretch { indices: Vec<usize>, factor: f64 },
    Review { indices: Vec<usize>, reviewed: bool },
    AssignLook { indices: Vec<usize>, look: Option<usize> },
    MixLooks { indices: Vec<usize> },
}

#[derive(Deserialize)]
pub enum OutputSize {
    #[serde(rename = "720p")]
    P720,
    #[serde(rename = "1080p")]
    P1080,
    #[serde(rename = "1440p")]
    P1440,
    #[serde(rename = "9:16")]
    Portrait,
    #[serde(rename = "1:1")]
    Square,
    #[serde(rename = "4:5")]
    PortraitFourFive,
}

impl OutputSize {
    fn dimensions(&self) -> (u32, u32) {
        match self {
            Self::P720 => (1280, 720),
            Self::P1080 => (1920, 1080),
            Self::P1440 => (2560, 1440),
            Self::Portrait => (1080, 1920),
            Self::Square => (1080, 1080),
            Self::PortraitFourFive => (1080, 1350),
        }
    }
}

#[derive(Deserialize)]
pub struct DragRequest {
    pub item: Item,
    pub handle: Handle,
    pub delta: f64,
    pub scale: f64,
    pub snap: bool,
    pub snap_beats: bool,
    pub beat_track: Option<usize>,
    pub playhead: f64,
    pub bypass: bool,
}

#[derive(Serialize)]
pub struct DragResult {
    pub start: f64,
    pub end: f64,
    pub snapped: Option<(f64, &'static str)>,
}

impl Session {
    fn from_project(project: Project, path: Option<PathBuf>) -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let history = History::new(&project);
        Self { id, revision: 0, project, path, history, copied_clip: None }
    }

    /// Stable across edits and saves so an asynchronous tool can check that
    /// the project it started in is still open.
    pub fn id(&self) -> u64 { self.id }
    pub fn revision(&self) -> u64 { self.revision }

    pub fn open(path: PathBuf) -> Result<Self, String> {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
        let mut project: Project = serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|e| format!("Not an Sl-Envy project: {e}"))?;
        project.assign_media_colors();
        Ok(Self::from_project(project, Some(path)))
    }

    fn beat_marks(&self, track: Option<usize>) -> beats::Marks<'_> {
        Source::active(&self.project, track).map(|source| beats::marks(&self.project, &source)).unwrap_or_default()
    }

    pub fn drag(&self, request: &DragRequest) -> Result<DragResult, String> {
        if !request.item.exists(&self.project) { return Err("That item is gone.".into()); }
        if matches!(request.item, Item::Lyric(_)) && self.project.lock_lyrics {
            let (start, end) = request.item.times(&self.project);
            return Ok(DragResult { start, end, snapped: None });
        }
        let beats = if request.snap_beats { self.beat_marks(request.beat_track) } else { Default::default() };
        let media_end = items::media_end(&self.project, request.item);
        let drag = items::drag(&self.project, request.item, request.handle, request.delta, request.scale.max(1e-6),
            request.snap, request.playhead, media_end, beats, request.bypass);
        Ok(DragResult { start: drag.start, end: drag.end, snapped: drag.snapped })
    }

    /// A copy is a snapshot, independent of subsequent edits and history.
    pub fn copy_clip(&mut self, index: usize) -> Result<(), String> {
        self.copied_clip = Some(self.project.clips.get(index).ok_or("That clip is gone.")?.clone());
        Ok(())
    }

    /// Applies an edit. Returns false when nothing changed.
    pub fn apply(&mut self, edit: Edit) -> Result<bool, String> {
        if matches!(edit,Edit::Undo|Edit::Redo) {
            let Some(project) = self.history.undo(matches!(edit, Edit::Redo)) else { return Ok(false) };
            self.project = project;
            self.revision += 1;
            return Ok(true);
        }
        if !Self::apply_to(&mut self.project,edit,self.copied_clip.as_ref())? { return Ok(false); }
        self.project.assign_media_colors();
        self.revision += 1;
        self.history.changed(&self.project, false);
        let _ = self.history.sync(false);
        Ok(true)
    }

    /// Evaluate the same editor operation without touching session history,
    /// autosave or the clipboard. A failed proposal discards its private copy.
    pub fn preview_edit(project:&Project, edit:Edit)->Result<Option<Project>,String>{
        let mut candidate=project.clone();
        if !Self::apply_to(&mut candidate,edit,None)? {return Ok(None);}
        candidate.assign_media_colors();
        Ok(Some(candidate))
    }

    fn apply_to(p:&mut Project,edit:Edit,copied_clip:Option<&Clip>)->Result<bool,String>{
        match edit {
            Edit::Undo|Edit::Redo=>return Err("History commands require the live editor.".into()),
            Edit::Times { item, start, end, track_delta } => {
                if !item.exists(p) { return Err("That item is gone.".into()); }
                if matches!(item, Item::Lyric(_)) && p.lock_lyrics { return Err("The lyrics are locked.".into()); }
                if !(start.is_finite() && end.is_finite() && end > start) { return Err("Those times don't work.".into()); }
                item.assign(p, start, end);
                if let Item::Clip(i) = item {
                    if track_delta != 0 { p.clips[i].track = (p.clips[i].track.min(7) as i32 + track_delta).clamp(0, 7) as u32; }
                }
            }
            Edit::Fade { item, incoming, seconds } => {
                if !item.exists(p) || !seconds.is_finite() { return Err("Invalid fade.".into()); }
                let (start, end) = item.times(p);
                let length = end - start;
                if length <= 0.0 { return Err("No playable range for this fade.".into()); }
                let (left, right) = match item {
                    Item::Clip(i) => {
                        let c = &mut p.clips[i];
                        (&mut c.fade_in, &mut c.fade_out)
                    }
                    Item::Audio(i) => {
                        let a = &mut p.audio_tracks[i];
                        (&mut a.fade_in, &mut a.fade_out)
                    }
                    _ => return Err("Only video clips and audio tracks have fade handles.".into()),
                };
                let (edited, other) = if incoming { (left, right) } else { (right, left) };
                let opposite = other.clamp(0.0, length);
                let value = seconds.clamp(0.0, length - opposite);
                if *edited == value && *other == opposite { return Ok(false); }
                *edited = value;
                *other = opposite;
            }
            Edit::Split { at, snap_beats, beat_track } => {
                let beat = if snap_beats {
                    let end = p.duration();
                    Source::active(p,beat_track).map(|source| beats::marks(p,&source)).unwrap_or_default().nearest(at, beats::SNAP_SECONDS, 0.0, end)
                } else { None };
                if p.split_near_beat(at, beat).is_none() { return Ok(false); }
            }
            Edit::Set { item, key, value } => {
                if matches!(item, Item::Lyric(_)) && p.lock_lyrics { return Err("The lyrics are locked.".into()); }
                if !crate::inspect::set(p, &crate::inspect::SetProperty { item, key, value })? { return Ok(false); }
            }
            Edit::Look { key, value } => {
                if !crate::inspect::set_look(p, &key, &value)? { return Ok(false); }
            }
            Edit::LookBatch { changes } => {
                let mut candidate = p.clone();
                let mut changed = false;
                for LookChange { key, value } in changes {
                    changed |= crate::inspect::set_look(&mut candidate, &key, &value)?;
                }
                if !changed { return Ok(false); }
                *p = candidate;
            }
            Edit::TextLook { action } => {
                if !crate::text_look::apply(p, action)? { return Ok(false); }
            }
            Edit::VideoLook { action } => {
                if !crate::video_look::apply(p, action)? { return Ok(false); }
            }
            Edit::MotionLook { action } => {
                if !crate::motion_look::apply(p, action)? { return Ok(false); }
            }
            Edit::Output { name, fps, size } => {
                if fps.is_some_and(|fps| !fps.is_finite()) {
                    return Err("Enter a valid frame rate.".into());
                }
                let fps = fps.map(|fps| fps.clamp(24.0, 240.0)).unwrap_or(p.fps);
                let size = size.map(|size| size.dimensions()).unwrap_or((p.export_width, p.export_height));
                let renamed = name.as_deref().is_some_and(|name| name.trim() != p.name);
                if !renamed && fps == p.fps && size == (p.export_width, p.export_height) {
                    return Ok(false);
                }
                if let Some(name) = name { p.name = name.trim().to_owned(); }
                p.fps = fps;
                (p.export_width, p.export_height) = size;
            }
            Edit::Frame { crop, blurred, blur } => {
                if crop.as_deref().is_some_and(|c| !FrameStyle::is_valid_crop(c)) {
                    return Err("Pick fit, fill or a ratio such as 4:3.".into());
                }
                let next = FrameStyle {
                    crop: crop.unwrap_or_else(|| p.frame.crop.clone()),
                    blurred: blurred.unwrap_or(p.frame.blurred),
                    blur: blur.map(|b| b.min(100)).unwrap_or(p.frame.blur),
                };
                if next == p.frame { return Ok(false); }
                p.frame = next;
            }
            Edit::Tool { name, at, value } => {
                let on = value.as_bool();
                let flag = |f: &mut bool| {
                    let next = on.unwrap_or(!*f);
                    set_if_changed(f, next)
                };
                let number = |min: f64, max: f64| {
                    value.as_f64().filter(|n| n.is_finite()).map(|n| n.clamp(min, max))
                        .ok_or_else(|| format!("{name} needs a number."))
                };
                let changed = match name.as_str() {
                    "show_video" => flag(&mut p.show_video),
                    "mute_video" => flag(&mut p.mute_video),
                    "show_audio" => flag(&mut p.show_audio),
                    "mute_audio" => flag(&mut p.mute_audio),
                    "show_lyrics" => flag(&mut p.show_lyrics),
                    "lock_lyrics" => flag(&mut p.lock_lyrics),
                    "show_images" => flag(&mut p.show_images),
                    "show_adjustments" => flag(&mut p.show_adjustments),
                    "mix_game_audio" => flag(&mut p.mix_game_audio),
                    "end_at_audio" => flag(&mut p.end_at_audio),
                    "song_volume" => {
                        if p.song.is_none() { return Err("Add a main song first.".into()); }
                        set_if_changed(&mut p.song_volume, number(0.0, 2.0)? as f32)
                    }
                    "remove_song" => {
                        if p.song.take().is_none() { return Ok(false); }
                        p.song_duration = None;
                        p.song_color = None;
                        true
                    }
                    "ducking_enabled" => {
                        let changed = flag(&mut p.ducking.enabled);
                        if changed && p.ducking.enabled && p.ducking.ranges.is_empty() {
                            p.ducking.ranges = caption_ranges(p);
                        }
                        changed
                    }
                    "ducking_level" => set_if_changed(&mut p.ducking.level, number(0.0, 1.0)? as f32),
                    "ducking_ramp" => set_if_changed(&mut p.ducking.ramp, number(0.05, 1.0)?),
                    "ducking_caption_ranges" => {
                        let ranges = caption_ranges(p);
                        set_if_changed(&mut p.ducking.ranges, ranges)
                    }
                    "slow_add" => {
                        if !crate::slow::add_range(p, at) {
                            return Err("Choose space for a slow-motion range on the video timeline.".into());
                        }
                        true
                    }
                    "velocity_ramp" => {
                        let previous = p.slows.clone();
                        if !crate::slow::velocity_ramp(p, at) {
                            return Err("Choose a point with enough video for a velocity ramp.".into());
                        }
                        p.slows != previous
                    }
                    "slow_mode" => {
                        let mode = value.as_str().filter(|mode| matches!(*mode, "frames" | "blend" | "flow"))
                            .ok_or("Choose repeat frames, frame blend or optical flow.")?;
                        set_if_changed(&mut p.slow_mode, mode.to_owned())
                    }
                    "join" => {
                        let joined = p.clip_at(at).is_some_and(|(i, _)| p.join_next_clip(i));
                        if !joined { return Err("Put the playhead on the first half of a split pair.".into()); }
                        true
                    }
                    "close_gaps" => {
                        let gaps = p.video_gaps();
                        if gaps.is_empty() { return Err("There are no gaps between video clips.".into()); }
                        p.close_gaps(&gaps, false);
                        true
                    }
                    "bars" => {
                        let full = p.full_duration();
                        let start = at.min(full);
                        let bars = crate::model::CinematicBars { height_pct: 10.0, start, end: (start + 3.0).min(full).max(start + 0.1), ..Default::default() };
                        if p.bars.height_pct <= 0.0 { p.bars = bars; } else { p.cinematic_bars.push(bars); }
                        true
                    }
                    "cut_beats" => {
                        if p.clips.is_empty() { return Err("Add a video clip before cutting on beats.".into()); }
                        let every = value.as_u64().unwrap_or(1).max(1) as usize;
                        if crate::beats::cut_on_beats(p, every, at) == 0 {
                            return Err(if crate::beats::timeline_beats(p).is_empty() {
                                "Detect beats on a song or audio track first."
                            } else {
                                "No new cuts fit on the video after the playhead."
                            }.into());
                        }
                        true
                    }
                    "snap_cuts" => {
                        if crate::beats::snap_cuts_to_beats(p) == 0 { return Err("No cuts moved: no beats near them.".into()); }
                        true
                    }
                    other => return Err(format!("Unknown tool {other}.")),
                };
                if !changed { return Ok(false); }
            }
            Edit::Texts { changes, expected } => {
                if p.lock_lyrics { return Err("The lyrics are locked.".into()); }
                if changes.iter().any(|(index, _)| *index >= p.lyrics.len()) {
                    return Err("A lyric line is gone. Check again.".into());
                }
                if expected.iter().any(|(index, text)| p.lyrics.get(*index).is_none_or(|cue| cue.text != *text)) {
                    return Err("The lyrics changed. Check the words again.".into());
                }
                let mut changed = false;
                for (index, text) in changes {
                    let line = &mut p.lyrics[index];
                    if !text.trim().is_empty() && line.text != text { line.text = text; changed = true; }
                }
                if !changed { return Ok(false); }
            }
            Edit::Lyrics { action } => {
                if !edit_lyrics(p, action)? { return Ok(false); }
            }
            Edit::Timeline { item, action } => timeline_action(p, item, action)?,
            Edit::Paste { at } => append_clip(p, copied_clip.cloned().ok_or("Copy a clip first.")?, at)?,
            Edit::CloseGap { at, include_layers } => {
                let gap = p.video_gaps().into_iter().find(|&(start, end)| at >= start && at < end)
                    .ok_or("There is no video gap here.")?;
                p.close_gaps(&[gap], include_layers);
            }
            Edit::Delete { item } => {
                if !item.exists(p) { return Err("That item is gone.".into()); }
                if matches!(item, Item::Lyric(_)) && p.lock_lyrics { return Err("The lyrics are locked.".into()); }
                // Pin starts first so the other clips keep their places.
                let starts: Vec<_> = p.clip_starts().collect();
                if matches!(item, Item::Clip(_)) {
                    for (clip, start) in p.clips.iter_mut().zip(&starts) { clip.timeline_start = Some(*start); }
                }
                match item {
                    Item::Clip(i) => { p.clips.remove(i); }
                    Item::Audio(i) => { p.audio_tracks.remove(i); }
                    Item::Lyric(i) => { p.lyrics.remove(i); }
                    Item::Image(i) => { p.images.remove(i); }
                    Item::Slow(i) => { p.slows.remove(i); }
                    Item::Adjustment(i) => { p.adjustments.remove(i); }
                    Item::Cinema(0) => {
                        p.bars = if p.cinematic_bars.is_empty() { Default::default() } else { p.cinematic_bars.remove(0) };
                    }
                    Item::Cinema(i) => { p.cinematic_bars.remove(i - 1); }
                }
            }
        }
        Ok(true)
    }

    /// A new, empty project that hasn't been saved yet.
    pub fn new_project() -> Self {
        let project = Project { name: "New project".into(), ..Project::default() };
        Self::from_project(project, None)
    }

    /// Adds imported files as one undoable step.
    pub fn import(&mut self, items: Vec<crate::import::Imported>) -> usize {
        if items.is_empty() { return 0; }
        let mut project = self.project.clone();
        let added = crate::import::add(&mut project, items);
        self.adopt(project);
        added
    }

    /// Install a probed main song as one undoable edit.
    pub fn import_song(&mut self, path: PathBuf, duration: f64) -> bool {
        if self.project.song.as_ref() == Some(&path) && self.project.song_duration == Some(duration) {
            return false;
        }
        let mut project = self.project.clone();
        if project.song.as_ref() != Some(&path) { project.song_color = None; }
        project.song = Some(path);
        project.song_duration = Some(duration);
        self.adopt(project);
        true
    }

    /// Replaces the project with an edited copy (a draft the user kept), as
    /// one undoable step.
    pub fn adopt(&mut self, project: Project) {
        self.project = project;
        self.project.assign_media_colors();
        self.revision += 1;
        self.history.changed(&self.project, false);
        let _ = self.history.sync(false);
    }

    /// Saves to the project's file, or to `target` (Save As).
    pub fn save(&mut self, target: Option<PathBuf>) -> Result<(), String> {
        let path = target.or_else(|| self.path.clone()).ok_or("Choose where to save first.")?;
        let data = serde_json::to_string_pretty(&self.project).map_err(|e| e.to_string())?;
        storage::write_atomic(&path, data.as_bytes())?;
        self.history.changed(&self.project, false);
        self.history.saved();
        self.path = Some(path);
        Ok(())
    }
}

fn set_if_changed<T: PartialEq>(field: &mut T, next: T) -> bool {
    if *field == next { return false; }
    *field = next;
    true
}

fn caption_ranges(project: &Project) -> Vec<[f64; 2]> {
    project.lyrics.iter().filter_map(|line| {
        (line.start.is_finite() && line.end.is_finite() && line.end > line.start)
            .then_some([line.start, line.end])
    }).collect()
}

fn edit_lyrics(project: &mut Project, action: LyricEdit) -> Result<bool, String> {
    use crate::{lyric_selection::Selection, model::Lyric};
    if project.lock_lyrics { return Err("The lyrics are locked.".into()); }
    let lines = &mut project.lyrics;
    let mut selection = Selection::default();
    let indices = match &action {
        LyricEdit::Add { at } => {
            if !at.is_finite() { return Err("Choose a valid time for the lyric.".into()); }
            let start = at.clamp(0.0, 36000.0);
            lines.push(Lyric { start, end: start + 1.0, text: String::new(), reviewed: false,
                keyframes: Vec::new(), color: None, confidence: None, look: None, look_overrides: Default::default() });
            lines.sort_by(|a, b| a.start.total_cmp(&b.start));
            return Ok(true);
        }
        LyricEdit::Merge { indices } | LyricEdit::Delete { indices } | LyricEdit::Shift { indices, .. } |
        LyricEdit::Stretch { indices, .. } | LyricEdit::Review { indices, .. } | LyricEdit::AssignLook { indices, .. } | LyricEdit::MixLooks { indices } => indices,
    };
    if indices.iter().any(|index| *index >= lines.len()) { return Err("A lyric line is gone.".into()); }
    selection.all(indices.iter().copied());
    if selection.len() == 0 { return Ok(false); }
    match action {
        LyricEdit::Add { .. } => unreachable!("adding does not use selection"),
        LyricEdit::Merge { .. } => {
            if selection.len() < 2 { return Ok(false); }
            selection.merge(lines);
        }
        LyricEdit::Delete { .. } => selection.delete(lines),
        LyricEdit::Stretch { factor, .. } => return selection.stretch(lines, factor),
        LyricEdit::Shift { seconds, .. } => {
            if !seconds.is_finite() || seconds.abs() > 36000.0 { return Err("Enter a valid time shift.".into()); }
            return Ok(selection.shift(lines, seconds));
        }
        LyricEdit::Review { reviewed, .. } => {
            let mut changed = false;
            for (_, line) in lines.iter_mut().enumerate().filter(|(index, _)| selection.contains(*index)) {
                changed |= set_if_changed(&mut line.reviewed, reviewed);
            }
            return Ok(changed);
        }
        LyricEdit::AssignLook { look, .. } => {
            if look.is_some_and(|index| index >= project.text_looks.len()) { return Err("That caption look is gone.".into()); }
            let mut changed = false;
            for (index, line) in lines.iter_mut().enumerate() {
                if selection.contains(index) { changed |= set_if_changed(&mut line.look, look); }
            }
            return Ok(changed);
        }
        LyricEdit::MixLooks { .. } => {
            let looks = project.text_looks.len();
            if looks == 0 { return Ok(false); }
            let mut changed = false;
            for (offset, (_, line)) in lines.iter_mut().enumerate().filter(|(index, _)| selection.contains(*index)).enumerate() {
                let pick = offset % (looks + 1);
                changed |= set_if_changed(&mut line.look, pick.checked_sub(1));
            }
            return Ok(changed);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session {
        let project: Project = serde_json::from_value(serde_json::json!({
            "clips": [{"name":"A","path":"a.mkv","fps":30,"width":64,"height":64,"has_audio":false,"source_start":0,"source_end":4},
                      {"name":"B","path":"b.mkv","fps":30,"width":64,"height":64,"has_audio":false,"source_start":0,"source_end":4}],
            "lyrics": [{"start":1,"end":2,"text":"Line"}]
        })).unwrap();
        Session::from_project(project, None)
    }

    fn timeline(item: Item, action: TimelineAction) -> Edit {
        Edit::Timeline { item, action }
    }

    #[test]
    fn beat_cut_explains_why_no_video_can_be_split_without_changing_history() {
        let command = |at| Edit::Tool { name: "cut_beats".into(), at, value: serde_json::json!(1) };
        let mut s = session();
        s.project.song = Some("music.wav".into());
        s.project.song_duration = Some(10.0);
        assert!(s.apply(command(0.0)).unwrap_err().contains("Detect beats"));
        s.project.detected_beats.insert("music.wav".into(), vec![1.0, 2.0]);
        assert!(s.apply(command(3.0)).unwrap_err().contains("playhead"));
        s.project.clips.clear();
        assert!(s.apply(command(0.0)).unwrap_err().contains("Add a video clip"));
        assert_eq!(s.revision(), 0);
        assert!(!s.history.can_undo());
        assert_eq!(crate::beats::timeline_beats(&s.project), [1.0, 2.0]);
    }

    #[test]
    fn timed_speed_authoring_round_trips_through_history() {
        let mut s = session();
        let edit = |name: &str, at, value| Edit::Tool { name: name.into(), at, value };
        let empty = serde_json::Value::Null;
        assert!(s.apply(edit("slow_add", f64::NAN, empty.clone())).is_err());
        assert!(!s.history.can_undo());
        assert!(s.apply(edit("slow_add", 2.0, empty.clone())).unwrap());
        assert_eq!((s.project.slows[0].start, s.project.slows[0].end, s.project.slows[0].speed), (2.0, 5.0, 0.5));
        assert!(s.apply(Edit::Set { item: Item::Slow(0), key: "speed".into(), value: 0.75.into() }).unwrap());
        assert_eq!(s.project.slows[0].speed, 0.75);
        assert!(s.apply(edit("slow_mode", 0.0, "unknown".into())).is_err());
        assert!(s.apply(edit("slow_mode", 0.0, "blend".into())).unwrap());
        assert!(s.apply(edit("velocity_ramp", 3.0, empty.clone())).unwrap());
        assert_eq!(s.project.slows.iter().map(|r| r.speed).collect::<Vec<_>>(), [2.5, 0.4, 2.0]);
        assert!(!s.apply(edit("velocity_ramp", 3.0, empty)).unwrap());
        assert!(s.apply(Edit::Undo).unwrap());
        assert_eq!(s.project.slows[0].speed, 0.75);
        assert_eq!(s.project.slow_mode, "blend");
        assert!(s.apply(Edit::Redo).unwrap());
        assert!(s.apply(Edit::Delete { item: Item::Slow(1) }).unwrap());
        assert_eq!(s.project.slows.iter().map(|r| r.speed).collect::<Vec<_>>(), [2.5, 2.0]);
    }

    #[test]
    fn timeline_fades_respect_speed_opposite_handle_and_audio_tail() {
        let mut p = session().project;
        p.clips[0].speed = 2.0;
        p.clips[0].fade_out = 0.75;
        p.audio_tracks.push(AudioTrack { start: 0.25, ..Default::default() });
        let mut s = Session::from_project(p, None);
        let fade = |item, incoming, seconds| Edit::Fade { item, incoming, seconds };
        assert!(s.apply(fade(Item::Clip(0), true, 9.0)).unwrap());
        assert_eq!(s.project.clips[0].fade_in, 1.25);
        assert!(!s.apply(fade(Item::Clip(0), true, 10.0)).unwrap());
        s.apply(fade(Item::Audio(0), false, 6.0)).unwrap();
        assert_eq!(s.project.audio_tracks[0].fade_out, 5.75);
        s.apply(Edit::Undo).unwrap();
        assert_eq!(s.project.audio_tracks[0].fade_out, 0.0);
        s.apply(Edit::Redo).unwrap();
        assert_eq!(s.project.audio_tracks[0].fade_out, 5.75);
        assert!(s.apply(fade(Item::Lyric(0), true, 1.0)).is_err());
        assert!(s.apply(fade(Item::Audio(0), false, f64::NAN)).is_err());
    }

    #[test]
    fn copied_clip_is_a_snapshot_and_paste_and_layer_changes_are_undoable() {
        use TimelineAction::*;
        let mut s = session();
        assert!(s.apply(Edit::Paste { at: 1.0 }).is_err());
        s.copy_clip(1).unwrap();
        assert_eq!(s.revision(), 0);
        s.apply(Edit::Delete { item: Item::Clip(1) }).unwrap();
        s.apply(Edit::Paste { at: 1.5 }).unwrap();
        assert_eq!(s.project.clips[1].name, "B");
        assert_eq!(s.project.clips[1].timeline_start, Some(1.5));
        s.apply(timeline(Item::Clip(1), Duplicate)).unwrap();
        assert_ne!(s.project.clips[2].uid, s.project.clips[1].uid);
        assert_eq!(s.project.clips[2].track, 1);
        s.apply(timeline(Item::Clip(2), Raise)).unwrap();
        assert!(s.apply(timeline(Item::Clip(2), Raise)).is_err());
        s.apply(timeline(Item::Clip(2), Lower)).unwrap();
        s.apply(Edit::Undo).unwrap();
        assert_eq!(s.project.clips[2].track, 0);
        s.apply(Edit::Redo).unwrap();
        assert_eq!(s.project.clips[2].track, 1);
    }

    #[test]
    fn cut_and_join_use_clicked_layer() {
        use TimelineAction::*;
        let mut s = session();
        s.apply(timeline(Item::Clip(0), Duplicate)).unwrap();
        let lower = Item::Clip(2);
        assert!(s.apply(timeline(lower, Cut { at: 0.01 })).is_err());
        s.apply(timeline(lower, Cut { at: 1.5 })).unwrap();
        assert_eq!(s.project.clips[0].duration(), 4.0);
        assert_eq!(s.project.clips[2].duration(), 1.5);
        assert_eq!(s.project.clips[3].timeline_start, Some(1.5));
        s.apply(timeline(lower, Join)).unwrap();
        assert_eq!(s.project.clips.len(), 3);
        assert_eq!(s.project.clips[2].duration(), 4.0);
    }

    #[test]
    fn detached_audio_preserves_trim_speed_and_fades() {
        use TimelineAction::*;
        let mut p = session().project;
        let c = &mut p.clips[1];
        c.has_audio = true;
        c.source_start = 1.0;
        c.speed = 0.5;
        c.fade_in = 0.25;
        c.fade_out = 0.5;
        let mut s = Session::from_project(p, None);
        s.apply(timeline(Item::Clip(1), Detach)).unwrap();
        assert!(s.project.clips[1].muted && s.project.mix_game_audio);
        assert!(s.apply(timeline(Item::Clip(1), Detach)).is_err());
        s.apply(Edit::Undo).unwrap();
        assert!(!s.project.clips[1].muted && s.project.audio_tracks.is_empty());
        s.apply(Edit::Redo).unwrap();
        s.apply(timeline(Item::Audio(0), Cut { at: 6.0 })).unwrap();
        let a = &s.project.audio_tracks;
        assert_eq!((a[0].start, a[0].length, a[0].fade_in, a[0].fade_out), (4.0, 2.0, 0.25, 0.0));
        assert_eq!((a[1].source_start, a[1].length, a[1].fade_in, a[1].fade_out), (2.0, 4.0, 0.0, 0.5));
        s.apply(timeline(Item::Audio(1), Duplicate)).unwrap();
        s.apply(timeline(Item::Audio(2), Mute)).unwrap();
        assert!(s.project.audio_tracks[2].muted && !s.project.audio_tracks[1].muted);
    }

    #[test]
    fn cinema_split_and_delete_promote_next_range() {
        let mut s = session();
        s.apply(tool("bars", serde_json::Value::Null)).unwrap();
        s.apply(timeline(Item::Cinema(0), TimelineAction::Cut { at: 1.0 })).unwrap();
        assert_eq!(s.project.bars.end, 1.0);
        s.apply(Edit::Delete { item: Item::Cinema(0) }).unwrap();
        assert_eq!(s.project.bars.start, 1.0);
        s.apply(Edit::Delete { item: Item::Cinema(0) }).unwrap();
        assert_eq!(s.project.bars.height_pct, 0.0);
    }

    #[test]
    fn closing_gaps_only_moves_other_layers_on_request_and_respects_locks() {
        let mut p = session().project;
        p.clips[0].timeline_start = Some(1.0);
        p.clips[1].timeline_start = Some(7.0);
        p.audio_tracks.push(AudioTrack { start: 8.0, length: 2.0, ..Default::default() });
        p.lyrics[0].start = 8.0;
        p.lyrics[0].end = 9.0;
        p.lock_lyrics = false;
        let mut s = Session::from_project(p, None);
        s.apply(tool("close_gaps", serde_json::Value::Null)).unwrap();
        assert!(s.project.video_gaps().is_empty());
        assert_eq!((s.project.audio_tracks[0].start, s.project.lyrics[0].start), (8.0, 8.0));
        s.apply(Edit::Undo).unwrap();
        let close = || Edit::CloseGap { at: 6.0, include_layers: true };
        s.apply(close()).unwrap();
        assert_eq!(s.project.video_gaps(), [(0.0, 1.0)]);
        assert_eq!((s.project.audio_tracks[0].start, s.project.lyrics[0].start), (6.0, 6.0));
        assert!(s.apply(close()).is_err());
        s.apply(Edit::Undo).unwrap();
        s.project.lock_lyrics = true;
        s.apply(close()).unwrap();
        assert_eq!(s.project.lyrics[0].start, 8.0);
    }

    fn tool(name: &str, value: serde_json::Value) -> Edit {
        Edit::Tool { name: name.into(), at: 0.0, value }
    }

    #[test]
    fn main_song_add_replace_and_remove_round_trip_through_history() {
        let mut session = session();
        let original_id = session.id();
        let song = PathBuf::from("original.wav");
        assert!(session.import_song(song.clone(), 3.0));
        assert!(!session.import_song(song.clone(), 3.0));
        assert!(session.apply(tool("song_volume", serde_json::json!(1.5))).unwrap());
        assert!(session.import_song(PathBuf::from("new.wav"), 7.0));
        assert_eq!(session.project.song_volume, 1.5);
        assert_eq!(session.project.song_duration, Some(7.0));
        assert!(session.apply(tool("remove_song", serde_json::Value::Null)).unwrap());
        assert!(session.project.song.is_none() && session.project.song_color.is_none());
        assert_eq!(session.project.song_duration, None);
        assert!(session.apply(Edit::Undo).unwrap());
        assert_eq!(session.project.song, Some(PathBuf::from("new.wav")));
        assert!(session.apply(Edit::Undo).unwrap());
        assert_eq!(session.project.song, Some(song));
        assert_eq!(session.project.song_duration, Some(3.0));
        assert_eq!(session.id(), original_id);
        assert_ne!(Session::new_project().id(), original_id);
    }

    #[test]
    fn mixer_controls_update_ranges_and_reject_invalid_input() {
        use serde_json::json;
        let mut session = session();
        assert!(session.apply(tool("song_volume", json!(0.5))).is_err());
        assert!(session.apply(tool("ducking_level", json!("loud"))).is_err());
        assert!(!session.history.can_undo());
        assert!(session.apply(tool("ducking_enabled", json!(true))).unwrap());
        assert_eq!(session.project.ducking.ranges, [[1.0, 2.0]]);
        assert!(!session.apply(tool("ducking_enabled", json!(true))).unwrap());
        assert!(session.apply(tool("ducking_level", json!(0.5))).unwrap());
        assert_eq!(session.project.ducking.level, 0.5);
        assert!(session.apply(tool("ducking_ramp", json!(5))).unwrap());
        assert_eq!(session.project.ducking.ramp, 1.0);
        assert!(session.apply(Edit::Times {
            item: Item::Lyric(0), start: 1.5, end: 2.5, track_delta: 0,
        }).unwrap());
        assert!(session.apply(tool("ducking_caption_ranges", json!(null))).unwrap());
        assert_eq!(session.project.ducking.ranges, [[1.5, 2.5]]);
        assert!(session.apply(Edit::Undo).unwrap());
        assert_eq!(session.project.ducking.ranges, [[1.0, 2.0]]);
        assert!(session.apply(tool("end_at_audio", json!(false))).unwrap());
        assert!(!session.project.end_at_audio);
        assert!(session.apply(Edit::Undo).unwrap());
        assert!(session.project.end_at_audio);
    }

    #[test]
    fn lyric_stretch_is_atomic_and_preserves_relative_motion_and_unselected_lines() {
        let mut p = session().project;
        p.lyrics = serde_json::from_str(r#"[
            {"start":1,"end":2,"text":"One","keyframes":[{"time":0.5}]},
            {"start":3,"end":3.5,"text":"Two"},
            {"start":4,"end":5,"text":"Fixed"}
        ]"#).unwrap();
        let mut s = Session::from_project(p, None);
        let stretch = |factor| Edit::Lyrics { action: LyricEdit::Stretch { indices: vec![1,0,1], factor } };
        assert!(s.apply(stretch(0.08)).is_err());
        assert!(s.apply(stretch(f64::NAN)).is_err());
        assert_eq!(s.project.lyrics[0].end, 2.0);
        assert!(!s.history.can_undo());
        assert!(s.apply(stretch(2.0)).unwrap());
        let lines = &s.project.lyrics;
        assert_eq!((lines[0].start, lines[0].end, lines[0].keyframes[0].time), (1.0, 3.0, 1.0));
        assert_eq!((lines[1].text.as_str(), lines[1].start), ("Fixed", 4.0));
        assert_eq!((lines[2].start, lines[2].end), (5.0, 6.0));
        assert!(s.apply(Edit::Undo).unwrap());
        assert_eq!(s.project.lyrics[0].keyframes[0].time, 0.5);
        assert!(s.apply(Edit::Redo).unwrap());
        assert_eq!(s.project.lyrics[2].text, "Two");
        s.project.lock_lyrics = true;
        assert!(s.apply(stretch(1.25)).is_err());
    }

    #[test]
    fn merging_lyrics_preserves_range_and_undoes_in_one_step() {
        let mut session = session();
        session.project.lyrics = serde_json::from_str(r#"[
            {"start":1.0,"end":2.0,"text":"First"},
            {"start":3.0,"end":4.0,"text":"Second"},
            {"start":4.0,"end":5.0,"text":"Third"}
        ]"#).unwrap();
        session.history = History::new(&session.project);
        assert!(session.apply(Edit::Lyrics { action: LyricEdit::Merge { indices: vec![0, 1, 1] } }).unwrap());
        assert_eq!(session.project.lyrics.len(), 2);
        let merged = &session.project.lyrics[0];
        assert_eq!((merged.start, merged.end, merged.text.as_str()), (1.0, 4.0, "First Second"));
        assert!(session.apply(Edit::Undo).unwrap());
        assert_eq!(session.project.lyrics.len(), 3);
    }

    #[test]
    fn locked_or_stale_lyric_edits_leave_the_whole_project_intact() {
        let mut session = session();
        session.project.lyrics = serde_json::from_str(r#"[{"start":1.0,"end":2.0,"text":"Current"}]"#).unwrap();
        session.history = History::new(&session.project);
        let changes = vec![(0, "Corrected".into()), (4, "Unrelated".into())];
        assert!(session.apply(Edit::Texts { changes, expected: vec![] }).is_err());
        let changes = vec![(0, "Corrected".into())];
        assert!(session.apply(Edit::Texts { changes, expected: vec![(0, "Old".into())] }).is_err());
        session.project.lock_lyrics = true;
        assert!(session.apply(Edit::Delete { item: Item::Lyric(0) }).is_err());
        assert!(session.apply(Edit::Times { item: Item::Lyric(0), start: 2.0, end: 3.0, track_delta: 0 }).is_err());
        assert!(session.apply(Edit::Lyrics { action: LyricEdit::Delete { indices: vec![0] } }).is_err());
        assert_eq!(session.project.lyrics[0].text, "Current");
        assert!(!session.history.can_undo());
    }

    #[test]
    fn quick_looks_make_one_undo_step_and_reject_invalid_batches() {
        let mut session = session();
        let before = session.project.video_effects.clone();
        let batch = |second| Edit::LookBatch { changes: vec![
            LookChange { key: "fx.brightness".into(), value: serde_json::json!(15) },
            LookChange { key: "fx.saturation".into(), value: second },
        ] };
        assert!(session.apply(batch(serde_json::json!("invalid"))).is_err());
        assert_eq!(session.project.video_effects.brightness, before.brightness);
        assert!(!session.history.can_undo());
        assert!(session.apply(batch(serde_json::json!(130))).unwrap());
        assert_eq!(session.project.video_effects.brightness, 15.0);
        assert_eq!(session.project.video_effects.saturation, 130.0);
        assert!(session.apply(Edit::Undo).unwrap());
        assert_eq!(session.project.video_effects.brightness, before.brightness);
        assert_eq!(session.project.video_effects.saturation, before.saturation);
        assert!(!session.history.can_undo());
    }

    #[test]
    fn output_edits_are_atomic_and_undoable() {
        let mut session = session();
        let before = (session.project.name.clone(), session.project.fps, session.project.export_width, session.project.export_height);
        let invalid = Edit::Output { name: Some("Changed".into()), fps: Some(f64::NAN), size: Some(OutputSize::Square) };
        assert!(session.apply(invalid).is_err());
        assert_eq!(session.project.name, before.0);
        assert!(!session.history.can_undo());

        let edit: Edit = serde_json::from_str(r#"{"op":"output","name":"Portrait","fps":48,"size":"9:16"}"#).unwrap();
        assert!(session.apply(edit).unwrap());
        assert_eq!(session.project.name, "Portrait");
        assert_eq!((session.project.fps, session.project.export_width, session.project.export_height), (48.0, 1080, 1920));
        assert!(session.apply(Edit::Undo).unwrap());
        assert_eq!((session.project.name.as_str(), session.project.fps, session.project.export_width, session.project.export_height),
            (before.0.as_str(), before.1, before.2, before.3));
    }

    #[test]
    fn frame_style_is_validated_undoable_and_only_saved_when_changed() {
        let mut s = session();
        assert!(!serde_json::to_string(&s.project).unwrap().contains("\"frame\""));
        assert!(s.apply(serde_json::from_str(r#"{"op":"frame","crop":"5:0"}"#).unwrap()).is_err());
        assert!(s.apply(serde_json::from_str(r#"{"op":"frame","crop":"wide"}"#).unwrap()).is_err());
        assert!(!s.history.can_undo());
        assert!(!s.apply(serde_json::from_str(r#"{"op":"frame","crop":"fit","blur":45}"#).unwrap()).unwrap());
        assert!(s.apply(serde_json::from_str(r#"{"op":"frame","crop":"4:3","blurred":true,"blur":250}"#).unwrap()).unwrap());
        assert_eq!((s.project.frame.crop.as_str(), s.project.frame.blurred, s.project.frame.blur), ("4:3", true, 100));
        let saved = serde_json::to_string(&s.project).unwrap();
        let back: crate::model::Project = serde_json::from_str(&saved).unwrap();
        assert_eq!(back.frame, s.project.frame);
        assert!(s.apply(Edit::Undo).unwrap());
        assert!(s.project.frame.is_default());
    }

    #[test]
    fn split_uses_selected_track_grid_instead_of_song() {
        let mut s = session();
        s.project.song = Some("song.wav".into());
        s.project.audio_tracks = vec![crate::model::AudioTrack {
            path: "track.wav".into(), start: 1.0, length: 3.0, ..Default::default()
        }];
        s.project.detected_beats.insert("song.wav".into(), vec![1.9]);
        s.project.detected_beats.insert("track.wav".into(), vec![1.1]);
        assert!(s.apply(Edit::Split { at: 2.0, snap_beats: true, beat_track: Some(0) }).unwrap());
        assert_eq!(s.project.clip_starts().nth(1), Some(2.1));
    }

    #[test]
    fn edits_go_through_history() {
        let mut s = session();
        assert!(s.apply(Edit::Times { item: Item::Lyric(0), start: 1.5, end: 2.5, track_delta: 0 }).unwrap());
        assert_eq!((s.project.lyrics[0].start, s.project.lyrics[0].end), (1.5, 2.5));
        assert!(s.apply(Edit::Split { at: 2.0, snap_beats: false, beat_track: None }).unwrap());
        assert_eq!(s.project.clips.len(), 3);
        assert!(s.apply(Edit::Delete { item: Item::Clip(0) }).unwrap());
        assert_eq!(s.project.clips.len(), 2);
        // The clips after a deleted clip keep their place on the timeline.
        assert_eq!(s.project.clip_starts().collect::<Vec<_>>(), [2.0, 4.0]);
        assert!(s.apply(Edit::Undo).unwrap());
        assert_eq!(s.project.clips.len(), 3);
        assert!(s.apply(Edit::Redo).unwrap());
        assert_eq!(s.project.clips.len(), 2);
        assert!(s.apply(Edit::Delete { item: Item::Clip(9) }).is_err());
        assert!(!s.apply(Edit::Split { at: 99.0, snap_beats: false, beat_track: None }).unwrap());
    }

    #[test]
    fn drags_snap_like_the_egui_editor() {
        let s = session();
        let request = |handle, delta, snap| DragRequest { item: Item::Lyric(0), handle, delta, scale: 100.0,
            snap, snap_beats: false, beat_track: None, playhead: 0.0, bypass: false };
        let free = s.drag(&request(Handle::Body, 0.3, false)).unwrap();
        assert!((free.start - 1.3).abs() < 1e-9 && (free.end - 2.3).abs() < 1e-9);
        // Within 8 px of the cut at 4 s, the end sticks to it.
        let stuck = s.drag(&request(Handle::Right, 1.96, true)).unwrap();
        assert_eq!((stuck.end, stuck.snapped.map(|(_, label)| label)), (4.0, Some("Video edge")));
        let trimmed = s.drag(&request(Handle::Left, 5.0, false)).unwrap();
        assert!((trimmed.start - 1.95).abs() < 1e-9, "a lyric keeps 0.05 s: {}", trimmed.start);
    }

    #[test]
    fn opens_native_project_saved_with_a_utf8_signature() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("windows-editor.json");
        std::fs::write(&path, "\u{feff}{\"name\":\"From Windows\"}").unwrap();
        assert_eq!(Session::open(path).unwrap().project.name, "From Windows");
    }

    #[test]
    fn saving_writes_a_project_the_editor_reads() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("Saved.json");
        let mut s = session();
        s.apply(Edit::Times { item: Item::Lyric(0), start: 1.25, end: 2.0, track_delta: 0 }).unwrap();
        s.save(Some(path.clone())).unwrap();
        let reopened = Session::open(path).unwrap();
        assert_eq!(reopened.project.lyrics[0].start, 1.25);
        assert_eq!(s.history.save_status(true), "Saved locally");
    }
}
