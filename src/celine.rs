//! Céline, the built-in editing assistant.
//!
//! She answers questions about the app and the open project, explains tools,
//! opens the exact control when a feature needs hands-on input, and carries
//! out edits through a small swarm of workers (footage search, timeline,
//! captions & graphics, audio, review). Workers never touch the live project:
//! they work on a draft and *propose* changes. Approving a proposal writes the
//! changed parts into the project through `modified()`, so every approval is
//! one normal undo step and stays editable on the timeline.

use crate::{model::{AudioTrack, Project}, workspace_ui, Inspector, NativeEditor,
    BORDER, HEADER, PANEL, SEAM, TEXT, TEXT_DIM, accent, accent_ink};
use eframe::egui::{self, Color32, RichText};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub const NAME: &str = "Céline";
use sl_envy_engine::swarm::{self, Step, OFF_TOPIC, tc, words, has, answer_project};
#[cfg(test)]
use crate::model::{Clip, Lyric};
#[cfg(test)]
use sl_envy_engine::swarm::{chunk_lines, times, map_time, remap_lines, assemble, quote_score};

// ───────────────────────────── Inventory ─────────────────────────────

use sl_envy_engine::feature_help::{Command as Cmd, How, Panel as HelpPanel, FEATURES};
use Cmd as C;
use How::{Ask, Open, Prefs, Run};

fn help_panel(panel: HelpPanel) -> Inspector {
    match panel {
        HelpPanel::Media => Inspector::Media,
        HelpPanel::Edit => Inspector::Edit,
        HelpPanel::Audio => Inspector::Audio,
        HelpPanel::Lyrics => Inspector::Lyrics,
        HelpPanel::Style => Inspector::Style,
        HelpPanel::Export => Inspector::Export,
        HelpPanel::Animate => Inspector::Animate,
        HelpPanel::VideoFx => Inspector::VideoFx,
        HelpPanel::Image => Inspector::Image,
    }
}

// ───────────────────────────── Swarm model ─────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Worker { Celine, Footage, Timeline, Captions, Audio, Review }

impl Worker {
    const ALL: [Worker; 5] = [Worker::Footage, Worker::Timeline, Worker::Captions, Worker::Audio, Worker::Review];
    fn name(self) -> &'static str {
        match self {
            Worker::Celine => NAME, Worker::Footage => "Footage worker", Worker::Timeline => "Timeline worker",
            Worker::Captions => "Captions & graphics worker", Worker::Audio => "Audio worker", Worker::Review => "Review worker",
        }
    }
    fn short(self) -> &'static str {
        match self {
            Worker::Celine => NAME, Worker::Footage => "Footage", Worker::Timeline => "Timeline",
            Worker::Captions => "Captions", Worker::Audio => "Audio", Worker::Review => "Review",
        }
    }
    fn color(self) -> Color32 {
        match self {
            Worker::Celine => accent_ink(),
            Worker::Footage => Color32::from_rgb(120, 170, 255),
            Worker::Timeline => Color32::from_rgb(110, 155, 255),
            Worker::Captions => Color32::from_rgb(224, 176, 74),
            Worker::Audio => Color32::from_rgb(79, 209, 165),
            Worker::Review => Color32::from_rgb(190, 160, 255),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum State { Running, Done, Proposed, Applied, Rejected, Failed, Skipped, Stale, Undone }

impl State {
    fn label(self) -> &'static str {
        match self {
            State::Running => "Working", State::Done => "Done", State::Proposed => "Proposed", State::Applied => "Applied",
            State::Rejected => "Rejected", State::Failed => "Failed", State::Skipped => "Skipped", State::Stale => "Out of date",
            State::Undone => "Undone",
        }
    }
    fn color(self) -> Color32 {
        match self {
            State::Running => Color32::from_rgb(120, 170, 255),
            State::Done | State::Applied => Color32::from_rgb(110, 205, 150),
            State::Proposed => accent_ink(),
            State::Failed | State::Stale => Color32::from_rgb(240, 120, 110),
            State::Rejected | State::Skipped | State::Undone => TEXT_DIM,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Target { None, Time(f64), Range(f64, f64), Clip(usize), Lyric(usize), Control(Inspector, &'static str), Prefs(&'static str, &'static str) }

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Part { Clips, Lyrics, Style, Format, Effects, Ducking, Audio, Beats, Ramps, Adjustments }

const PARTS: [Part; 10] = [Part::Clips, Part::Lyrics, Part::Style, Part::Format, Part::Effects, Part::Ducking, Part::Audio, Part::Beats, Part::Ramps, Part::Adjustments];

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
fn read_part(p: &Project, part: Part) -> Vec<u8> {
    let uncolored_clips = || p.clips.iter().cloned().map(|mut c| { c.timeline_color = None; c }).collect::<Vec<_>>();
    let uncolored_tracks = || p.audio_tracks.iter().cloned().map(|mut a| { a.timeline_color = None; a }).collect::<Vec<_>>();
    match part {
        Part::Clips => serde_json::to_vec(&uncolored_clips()),
        Part::Lyrics => serde_json::to_vec(&(&p.lyrics, p.show_lyrics)),
        Part::Beats => serde_json::to_vec(&p.detected_beats),
        Part::Ramps => serde_json::to_vec(&p.slows),
        Part::Adjustments => serde_json::to_vec(&(&p.adjustments, p.show_adjustments)),
        Part::Style => serde_json::to_vec(&p.style),
        Part::Format => serde_json::to_vec(&(p.export_width, p.export_height)),
        Part::Effects => serde_json::to_vec(&p.video_effects),
        Part::Ducking => serde_json::to_vec(&p.ducking),
        Part::Audio => serde_json::to_vec(&AudioPart { song: p.song.clone(), song_duration: p.song_duration,
            song_volume: p.song_volume, audio_tracks: uncolored_tracks(), mix_game_audio: p.mix_game_audio,
            end_at_audio: p.end_at_audio }),
    }.unwrap_or_default()
}

fn write_part(p: &mut Project, part: Part, bytes: &[u8]) -> Result<(), String> {
    let bad = |e: serde_json::Error| e.to_string();
    match part {
        Part::Clips => p.clips = serde_json::from_slice(bytes).map_err(bad)?,
        Part::Lyrics => (p.lyrics, p.show_lyrics) = serde_json::from_slice(bytes).map_err(bad)?,
        Part::Beats => p.detected_beats = serde_json::from_slice(bytes).map_err(bad)?,
        Part::Ramps => p.slows = serde_json::from_slice(bytes).map_err(bad)?,
        Part::Adjustments => (p.adjustments, p.show_adjustments) = serde_json::from_slice(bytes).map_err(bad)?,
        Part::Style => p.style = serde_json::from_slice(bytes).map_err(bad)?,
        Part::Format => (p.export_width, p.export_height) = serde_json::from_slice(bytes).map_err(bad)?,
        Part::Effects => p.video_effects = serde_json::from_slice(bytes).map_err(bad)?,
        Part::Ducking => p.ducking = serde_json::from_slice(bytes).map_err(bad)?,
        Part::Audio => {
            let a: AudioPart = serde_json::from_slice(bytes).map_err(bad)?;
            p.song = a.song; p.song_duration = a.song_duration; p.song_volume = a.song_volume;
            p.audio_tracks = a.audio_tracks; p.mix_game_audio = a.mix_game_audio; p.end_at_audio = a.end_at_audio;
        }
    }
    Ok(())
}

/// Paths (JSON pointers) where `a` and `b` differ. Arrays of different
/// length count as one change at the array.
fn diff_paths(a: &serde_json::Value, b: &serde_json::Value, path: String, out: &mut Vec<String>) {
    use serde_json::Value;
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for key in x.keys().chain(y.keys().filter(|k| !x.contains_key(*k))) {
                diff_paths(x.get(key).unwrap_or(&Value::Null), y.get(key).unwrap_or(&Value::Null), format!("{path}/{key}"), out);
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (p, q)) in x.iter().zip(y).enumerate() { diff_paths(p, q, format!("{path}/{i}"), out); }
        }
        _ => if a != b { out.push(path); },
    }
}

/// True when every value the proposal changed still holds its new value in
/// `live`. Values the editor fills in later (probed durations, colors) and
/// unrelated edits do not count.
fn still_applied(before: &[u8], after: &[u8], live: &[u8]) -> Result<(), String> {
    let parse = |b: &[u8]| serde_json::from_slice::<serde_json::Value>(b).unwrap_or(serde_json::Value::Null);
    let (before, after, live) = (parse(before), parse(after), parse(live));
    let mut paths = Vec::new();
    diff_paths(&before, &after, String::new(), &mut paths);
    match paths.iter().find(|p| after.pointer(p) != live.pointer(p)) {
        Some(p) => Err(p.clone()),
        None => Ok(()),
    }
}

pub(crate) struct Proposal {
    pub id: usize,
    run: u64,
    pub worker: Worker,
    pub title: String,
    changes: Vec<(Part, Vec<u8>, Vec<u8>)>,
    deps: Vec<usize>,
    pub state: State,
    preview_at: f64,
    target: Target,
}

pub(crate) struct Entry {
    id: u64,
    run: u64,
    pub worker: Worker,
    pub text: String,
    detail: String,
    pub state: State,
    target: Target,
    proposal: Option<usize>,
    preview_at: Option<f64>,
    started: Instant,
}

struct Msg { mine: bool, text: String, actions: Vec<(String, usize)> }

struct PendingModel {
    _cancel: Option<std::sync::mpsc::Sender<()>>,
    id: u64,
    before: Project,
    result: std::sync::mpsc::Receiver<Result<(String, Vec<LlmDraft>), String>>,
}

struct PendingStep {
    entry: u64,
    step: Step,
    result: std::sync::mpsc::Receiver<(swarm::Run, Result<String, String>)>,
    // Disconnecting the sender cancels Whisper when the project closes.
    _cancel: std::sync::mpsc::Sender<()>,
}

struct Job {
    id: u64,
    steps: VecDeque<Step>,
    work: swarm::Run,
    current: Option<(u64, Step)>,
    next_at: Instant,
    waiting: Option<PendingStep>,
    selected_audio: Option<usize>,
    cut_proposal: Option<usize>,
    beat_proposal: Option<usize>,
}

pub(crate) use sl_envy_engine::assistant::Drafted as LlmDraft;

#[derive(Default)]
pub(crate) struct Celine {
    pub open: bool,
    pub input: String,
    pub focus_bar: bool,
    messages: Vec<Msg>,
    pub entries: Vec<Entry>,
    pub proposals: Vec<Proposal>,
    run: Option<Job>,
    queue: VecDeque<(String, Vec<Step>, f64, Option<usize>)>,
    next_entry: u64,
    runs: u64,
    filter: Option<Worker>,
    inspect: Option<u64>,
    player: Option<crate::player::VideoPlayer>,
    preview: Option<(u64, egui::TextureHandle)>,
    preview_entry: Option<u64>,
    last_check: Option<Instant>,
    generation: u64,
    llm: Option<PendingModel>,
    last_request: String,
    applied_order: Vec<usize>,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Intent {
    Greeting,
    Project(String),
    Feature(usize, bool),
    Plan(Vec<Step>, f64, String),
    Undo(bool),
    OffTopic,
    Llm,
    /// Refused by the safety gate before any model sees it.
    Refused(sl_envy_engine::safety::Concern),
}

// Preserve Classic's lightweight fallback for unrelated requests.
const EDIT_WORDS: &[&str] = &["impact", "line", "clip", "video", "caption", "subtitle", "lyric", "music", "audio", "sound", "cut", "trim",
    "edit", "timeline", "scene", "shot", "color", "colour", "style", "font", "text", "fade", "speed", "volume",
    "frame", "export", "render", "transition", "effect", "zoom", "crop", "promo", "intro", "outro", "title", "quote",
    "interview", "footage", "voice", "dialogue", "track", "song", "beat", "overlay", "image", "logo", "filter", "grade", "whisper", "transcribe"];

/// Keep Classic's clickable help and delegate editing decisions to the engine.
pub(crate) fn understand(text: &str, project: &Project, playhead: f64) -> Intent {
    use swarm::Intent as Shared;
    let result = swarm::understand(text, project, playhead);
    match result {
        Shared::Refused(reason) => Intent::Refused(reason),
        Shared::Greeting => Intent::Greeting,
        Shared::Project(q) => Intent::Project(q),
        Shared::Undo(redo) => Intent::Undo(redo),
        Shared::Plan(steps, seconds, title) => Intent::Plan(steps, seconds, title),
        Shared::Llm | Shared::OffTopic => {
            let t = text.trim().to_lowercase();
            let len = words(&t).len();
            if sl_envy_engine::feature_help::general_help(&t) || (len <= 6 && has(&t, &["help", "what are you"])) {
                return Intent::Feature(usize::MAX, true);
            }
            if let Some((index, score)) = best_feature(&t) {
                if score >= 2 || (score == 1 && len <= 4) {
                    let question = t.ends_with('?') || t.contains("can you")
                        || sl_envy_engine::feature_help::wants_guidance(&t);
                    return Intent::Feature(index, question);
                }
            }
            let terms = words(&t);
            if matches!(result, Shared::Llm) && terms.iter().any(|word| EDIT_WORDS.iter().any(|k|word.starts_with(k))) {
                Intent::Llm
            } else { Intent::OffTopic }
        }
    }
}

fn best_feature(t: &str) -> Option<(usize, usize)> {
    let w = words(t);
    let stop = ["the", "a", "an", "to", "my", "in", "on", "of", "and", "how", "do", "i", "is", "it", "what", "where",
        "can", "you", "me", "this", "that", "for", "with", "use", "does", "open", "show", "turn", "set", "please"];
    FEATURES.iter().enumerate().map(|(i, feature)| {
        let name = feature.name.to_lowercase();
        let mut score = 0;
        if t.contains(&name) { score += 3; }
        let vocab: Vec<String> = words(&format!("{} {}", name, feature.words));
        for word in w.iter().filter(|x| !stop.contains(&x.as_str()) && x.len() > 1) {
            if vocab.iter().any(|v| v == word || (word.len() > 4 && v.starts_with(word.as_str()))) { score += 1; }
        }
        (i, score)
    }).filter(|(_, s)| *s > 0).max_by_key(|(i, s)| (*s, usize::MAX - i))
}

impl NativeEditor {
    fn celine_say(&mut self, text: impl Into<String>, actions: Vec<(String, usize)>) {
        self.celine.messages.push(Msg { mine: false, text: text.into(), actions });
        if self.celine.messages.len() > 40 { self.celine.messages.drain(..2); }
    }

    fn celine_log(&mut self, run: u64, worker: Worker, text: impl Into<String>, state: State, target: Target) -> u64 {
        let c = &mut self.celine;
        c.next_entry += 1;
        c.entries.push(Entry { id: c.next_entry, run, worker, text: text.into(), detail: String::new(), state, target,
            proposal: None, preview_at: None, started: Instant::now() });
        if c.entries.len() > 400 { c.entries.drain(..50); }
        c.next_entry
    }

    fn entry_mut(&mut self, id: u64) -> Option<&mut Entry> { self.celine.entries.iter_mut().find(|e| e.id == id) }

    /// Entry point for the command bar.
    pub(crate) fn celine_submit(&mut self, ctx: &egui::Context, text: String) {
        let text = text.trim().to_owned();
        if text.is_empty() { return; }
        self.celine.open = true;
        self.celine.messages.push(Msg { mine: true, text: text.clone(), actions: Vec::new() });
        self.celine.last_request = text.clone();
        match understand(&text, &self.project, self.playhead) {
            Intent::Greeting => self.celine_say(format!("Hi, I'm {NAME}. Ask me about any tool or your project, or tell me an edit. I'll show each step here before anything changes."), vec![]),
            Intent::Undo(redo) => {
                if if redo { self.history.can_redo() } else { self.history.can_undo() } {
                    self.undo(ctx, redo);
                    self.celine_say(if redo { "Redone." } else { "Undone. Use Redo (Ctrl+Y) to bring it back." }, vec![]);
                } else { self.celine_say(if redo { "There's nothing to redo." } else { "There's nothing to undo." }, vec![]); }
            }
            Intent::Project(q) => {
                let answer = answer_project(&q, &self.project, self.playhead, self.selected_clip);
                self.celine_say(answer, vec![]);
            }
            Intent::Feature(index, question) => {
                if index == usize::MAX {
                    let areas: Vec<&str> = { let mut a: Vec<&str> = FEATURES.iter().map(|f| f.area).collect(); a.dedup(); a };
                    self.celine_say(format!("I can reach all {} tools in the app ({}), answer questions about your project, and carry out edits with my workers: footage search, timeline, captions & graphics, audio and review. Try “make a 30-second vertical promo with captions”.", FEATURES.len(), areas.join(", ")), vec![]);
                } else {
                    self.celine_feature(ctx, index, question);
                }
            }
            Intent::Plan(steps, seconds, summary) => {
                self.celine_say(format!("On it: {summary}. Watch the workers below. Nothing changes until you approve."), vec![]);
                let audio = if text.to_lowercase().contains("main song") { None } else { self.selected_audio };
                self.celine.queue.push_back((summary, steps, seconds, audio));
            }
            Intent::Llm => self.celine_llm(ctx, text),
            Intent::OffTopic => self.celine_say(OFF_TOPIC, vec![]),
            Intent::Refused(concern) => self.celine_say(concern.message(), vec![]),
        }
        ctx.request_repaint();
    }

    fn celine_feature(&mut self, ctx: &egui::Context, index: usize, question: bool) {
        let feature = &FEATURES[index];
        let (name, help, how) = (feature.name, feature.help, feature.how);
        match how {
            Run(cmd) if !question => {
                let note = self.celine_run(ctx, cmd);
                self.celine_say(note.unwrap_or_else(|| format!("{name}: done.")), vec![]);
            }
            Run(_) => self.celine_say(format!("{name}. {help}"), vec![(format!("Do it: {name}"), index)]),
            Open(page, control) => {
                self.celine_open(ctx, help_panel(page), control);
                self.celine_say(format!("{name}. {help} I've opened it and highlighted “{control}”."), vec![(format!("Show me again"), index)]);
            }
            Prefs(section, row) => {
                self.prefs_window.open_at(section);
                workspace_ui::set_spotlight(ctx, row);
                self.celine_say(format!("{name}. {help} It's in Preferences > {section}, highlighted."), vec![]);
            }
            Ask(_) => self.celine_say(format!("{name}. {help}"), vec![]),
        }
    }

    /// Runs a direct action through the same editor method the UI uses.
    /// Returns a note when the action could not run or needs the user.
    fn celine_run(&mut self, ctx: &egui::Context, cmd: Cmd) -> Option<String> {
        let loaded = self.project.full_duration() > 0.0;
        match cmd {
            C::NewProject => self.new_project(ctx),
            C::OpenProject => { self.open_project(ctx); return Some("Pick the project file in the dialog.".into()); }
            C::ImportLegacy => { self.import_legacy_project(ctx); return Some("Pick the .lyricsproj file in the dialog.".into()); }
            C::Save => self.save_project(),
            C::SaveAs => self.save_project_as(),
            C::ImportMedia => { self.open_primary_video(ctx); return Some("Choose the video files in the dialog.".into()); }
            C::ImportAudio => { self.import_audio_tracks(ctx); return Some("Choose the music or sound files in the dialog.".into()); }
            C::AddSong => { self.import_song(ctx); return Some("Choose the song in the dialog.".into()); }
            C::ImportImages => { self.import_images(ctx); return Some("Choose the images in the dialog.".into()); }
            C::ImportLyrics => {
                if self.project.lock_lyrics { return Some("Captions are locked. Unlock the Lyrics track first.".into()); }
                self.import_lyrics(ctx);
            }
            C::ExportSrt => {
                if self.project.lyrics.is_empty() { return Some("There are no captions to save yet.".into()); }
                self.export_srt();
            }
            C::Deliver | C::ExportNow => { self.celine_open(ctx, Inspector::Export, "Output"); return Some("Deliver is open. Pick a preset, then Export / Add to queue and choose where to save.".into()); }
            C::Autosaves => self.recoveries.open(ctx),
            C::Medal => { self.open_inspector(Inspector::Media); self.library.open = true; }
            C::Undo => { if !self.history.can_undo() { return Some("There's nothing to undo.".into()); } self.undo(ctx, false); }
            C::Redo => { if !self.history.can_redo() { return Some("There's nothing to redo.".into()); } self.undo(ctx, true); }
            C::Split => { if !loaded { return Some("Add a video first.".into()); } self.split_at_playhead(ctx); }
            C::SelectAllLyrics => { self.lyric_filter = 0; self.select_visible_lyrics(); self.open_inspector(Inspector::Lyrics); }
            C::Preferences => self.prefs_window.open = true,
            C::SearchActions => { self.action_query.clear(); self.action_index = 0; self.show_actions = true; }
            C::ToggleInspector => { self.focus_preview = false; self.show_inspector = !self.show_inspector; }
            C::ToggleMediaPool => { let v = self.edit_media_bin_visible(ctx); self.edit_media_bin = Some(!v); self.open_inspector(Inspector::Edit); }
            C::FocusViewer => self.focus_preview = !self.focus_preview,
            C::Fullscreen => self.set_fullscreen(ctx, !self.fullscreen, false),
            C::LitePreview => { self.lite_mode = !self.lite_mode; self.modified(ctx); }
            C::AmbientMotion => self.ambient_motion = !self.ambient_motion,
            C::ReduceMotion => self.reduce_motion = !self.reduce_motion,
            C::PlayPause => { if !loaded { return Some("Add a video first.".into()); } self.toggle_playback(ctx); }
            C::GoStart => self.seek(ctx, 0.0),
            C::GoEnd => self.seek(ctx, self.project.duration()),
            C::Back1 => self.seek(ctx, self.playhead - 1.0),
            C::Forward1 => self.seek(ctx, self.playhead + 1.0),
            C::PrevFrame => { self.pause(); self.seek(ctx, (self.playhead - 1.0 / self.project.fps.max(1.0)).max(0.0)); }
            C::NextFrame => { self.pause(); self.seek(ctx, self.playhead + 1.0 / self.project.fps.max(1.0)); }
            C::Page(page) => self.open_inspector(help_panel(page)),
            C::FitTimeline => self.timeline_view.fit(),
            C::ToggleSnap => { self.timeline_view.snap = !self.timeline_view.snap; return Some(format!("Snap is {}.", if self.timeline_view.snap { "on" } else { "off" })); }
            C::ToggleFollow => { self.timeline_view.follow = !self.timeline_view.follow; return Some(format!("Follow playhead is {}.", if self.timeline_view.follow { "on" } else { "off" })); }
            C::Tracks => {
                let settings = crate::track_dialog::Settings::current(&self.project, self.video_lane_height);
                self.track_dialog.open(settings, self.import_generation);
            }
            C::JoinClip => {
                let joined = self.project.clip_at(self.playhead).is_some_and(|(i, _)| self.project.join_next_clip(i));
                if !joined { return Some("Place the playhead on the first half of a split pair, then ask again.".into()); }
                self.modified(ctx);
            }
            C::CloseGaps => {
                let gaps = self.project.video_gaps();
                if gaps.is_empty() { return Some("There are no video gaps to close.".into()); }
                self.project.close_gaps(&gaps, false); self.modified(ctx);
            }
            C::AddCinemaBars => self.add_cinema(ctx),
            C::Track(n) => {
                let p = &mut self.project;
                let (name, value) = match n {
                    0 => { p.show_video = !p.show_video; ("Video track", p.show_video) }
                    1 => { p.mute_video = !p.mute_video; ("Video audio muted", p.mute_video) }
                    2 => { p.show_audio = !p.show_audio; ("Audio track", p.show_audio) }
                    3 => { p.mute_audio = !p.mute_audio; ("Music muted", p.mute_audio) }
                    4 => { p.show_lyrics = !p.show_lyrics; ("Lyrics track", p.show_lyrics) }
                    5 => { p.lock_lyrics = !p.lock_lyrics; ("Lyrics locked", p.lock_lyrics) }
                    6 => { p.show_images = !p.show_images; ("Overlays", p.show_images) }
                    _ => { p.show_adjustments = !p.show_adjustments; ("Adjustments", p.show_adjustments) }
                };
                self.modified(ctx);
                return Some(format!("{name}: {}.", if value { "on" } else { "off" }));
            }
            C::Shortcuts => self.show_keys = true,
        }
        None
    }

    /// Opens the page that holds a control and points at it.
    fn celine_open(&mut self, ctx: &egui::Context, page: Inspector, control: &'static str) {
        self.focus_preview = false;
        self.show_inspector = true;
        self.open_inspector(page);
        if page == Inspector::Edit && self.selected_clip.is_none() && !self.project.clips.is_empty() && control != "Timeline Viewer" && control != "Zoom" && control != "Beats" {
            self.selected_clip = Some(0);
        }
        if page == Inspector::VideoFx && control == "Chroma Key" {
            ctx.data_mut(|d| d.insert_temp(egui::Id::new("open_subject_mask"), true));
        }
        workspace_ui::set_spotlight(ctx, control);
    }

    fn celine_jump(&mut self, ctx: &egui::Context, target: &Target) {
        match *target {
            Target::None => {}
            Target::Time(t) | Target::Range(t, _) => { self.pause(); self.seek(ctx, t); }
            Target::Clip(i) if i < self.project.clips.len() => {
                self.selected_clip = Some(i);
                self.open_inspector(Inspector::Edit);
                let start = self.project.clip_starts().nth(i).unwrap_or(0.0);
                self.pause(); self.seek(ctx, start);
            }
            Target::Lyric(i) if i < self.project.lyrics.len() => {
                self.lyric_selection.single(i);
                self.lyric_scroll_to = Some(i);
                self.open_inspector(Inspector::Lyrics);
                let start = self.project.lyrics[i].start;
                self.pause(); self.seek(ctx, start);
            }
            Target::Control(page, control) => self.celine_open(ctx, page, control),
            Target::Prefs(section, row) => { self.prefs_window.open_at(section); workspace_ui::set_spotlight(ctx, row); }
            _ => {}
        }
    }

    fn celine_llm(&mut self, ctx: &egui::Context, text: String) {
        if self.celine.llm.is_some() { self.celine_say("I'm still working on the previous request.", vec![]); return; }
        self.celine.runs += 1;
        let run = self.celine.runs;
        self.celine_log(run, Worker::Celine, format!("Interpreting “{}” with the AI model", text.chars().take(60).collect::<String>()), State::Running, Target::None);
        let project = self.project.clone();
        let playhead = self.playhead;
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        let (cancel,cancellation)=std::sync::mpsc::channel();
        let tools=self.lyrics_tool.celine_tools(self.selected_audio,cancellation);
        std::thread::spawn(move || {
            let _ = tx.send(sl_envy_engine::assistant::draft_projects(&text, &project, playhead,&mut |p,o|tools.planned(p,o)));
            ctx2.request_repaint();
        });
        self.celine.llm = Some(PendingModel { _cancel:Some(cancel), id: run, before: self.project.clone(), result: rx });
    }

    fn poll_llm(&mut self) {
        let Some(pending) = &self.celine.llm else { return };
        let result = match pending.result.try_recv() {
            Ok(answer) => answer,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Err("The model stopped without a reply.".into()),
        };
        let PendingModel { id: run, before, .. } = self.celine.llm.take().unwrap();
        if let Some(entry) = self.celine.entries.iter_mut().rev().find(|e| e.run == run && e.state == State::Running) { entry.state = State::Done; }
        match result {
            Ok((reply, drafts)) if drafts.is_empty() => {
                let reply = if reply.trim().is_empty() { OFF_TOPIC.to_owned() } else { reply };
                self.celine_say(reply, vec![]);
            }
            Ok((reply, drafts)) => {
                if !reply.trim().is_empty() { self.celine_say(reply, vec![]); }
                for draft in drafts {
                    let id = self.celine_propose(run, Worker::Timeline, &draft.title, &before, &draft.project, vec![], 0.0, Target::None);
                    let lines = draft.lines.join(" · ");
                    match id {
                        Some(id) => { let e = self.celine_log(run, Worker::Timeline, format!("proposed “{}”: {lines}", draft.title), State::Proposed, Target::None); self.link(e, id, Some(self.playhead)); }
                        None => { self.celine_log(run, Worker::Timeline, format!("“{}” would not change anything", draft.title), State::Skipped, Target::None); }
                    }
                }
            }
            Err(error) => {
                let e = self.celine_log(run, Worker::Celine, "The AI model could not plan this edit", State::Failed, Target::None);
                if let Some(entry) = self.entry_mut(e) { entry.detail = error; }
                self.celine_say(format!("I couldn't plan that one. Try naming the tool, a time (00:12.5) or a clip number. {OFF_TOPIC}"), vec![]);
            }
        }
    }

    fn link(&mut self, entry: u64, proposal: usize, preview_at: Option<f64>) {
        if let Some(e) = self.entry_mut(entry) { e.proposal = Some(proposal); e.preview_at = preview_at; }
    }

    /// Records the difference between `before` and `after` as one proposal.
    #[allow(clippy::too_many_arguments)]
    fn celine_propose(&mut self, run: u64, worker: Worker, title: &str, before: &Project, after: &Project,
        mut deps: Vec<usize>, preview_at: f64, target: Target) -> Option<usize> {
        let changes: Vec<_> = PARTS.iter().filter_map(|&part| {
            let (a, b) = (read_part(before, part), read_part(after, part));
            (a != b).then_some((part, a, b))
        }).collect();
        if changes.is_empty() { return None; }
        // A later step can refine the same part, e.g. a text effect
        // on the captions just created. Include its earlier proposal.
        for (part, before, _) in &changes {
            if let Some(parent) = self.celine.proposals.iter().rev().find(|p| p.run == run &&
                p.changes.iter().any(|(key, _, value)| key == part && value == before)) {
                if !deps.contains(&parent.id) { deps.push(parent.id); }
            }
        }
        let id = self.celine.proposals.len();
        self.celine.proposals.push(Proposal { id, run, worker, title: title.to_owned(), changes, deps, state: State::Proposed, preview_at, target });
        Some(id)
    }

    /// Applies a proposal, its pending dependencies first. Each applied
    /// proposal is one undo step.
    pub(crate) fn celine_approve(&mut self, ctx: &egui::Context, id: usize) {
        let mut chain = Vec::new();
        fn collect(all: &[Proposal], id: usize, chain: &mut Vec<usize>) {
            for &d in &all[id].deps { if all[d].state == State::Proposed { collect(all, d, chain); } }
            if !chain.contains(&id) { chain.push(id); }
        }
        if id >= self.celine.proposals.len() { return; }
        collect(&self.celine.proposals, id, &mut chain);
        for pid in chain {
            let p = &self.celine.proposals[pid];
            if p.state != State::Proposed { continue; }
            let (run, worker, title, target) = (p.run, p.worker, p.title.clone(), p.target.clone());
            let bad = p.deps.iter().copied().find(|&d| matches!(self.celine.proposals[d].state, State::Rejected | State::Stale | State::Failed));
            let stale = p.changes.iter().any(|(part, before, _)| read_part(&self.project, *part) != *before);
            if let Some(bad) = bad {
                let reason = format!("needs “{}”, which was not applied", self.celine.proposals[bad].title);
                self.celine.proposals[pid].state = State::Stale;
                let e = self.celine_log(run, worker, format!("could not apply “{title}”: {reason}"), State::Stale, Target::None);
                self.link(e, pid, None);
                continue;
            }
            if stale {
                self.celine.proposals[pid].state = State::Stale;
                let e = self.celine_log(run, worker, format!("“{title}” is out of date: the project changed since it was proposed. Ask again for a fresh plan."), State::Stale, Target::None);
                self.link(e, pid, None);
                continue;
            }
            let mut next = self.project.clone();
            let mut error = None;
            for (part, _, after) in &self.celine.proposals[pid].changes {
                if let Err(e) = write_part(&mut next, *part, after) { error = Some(e); break; }
            }
            if let Some(error) = error {
                self.celine.proposals[pid].state = State::Failed;
                let e = self.celine_log(run, worker, format!("failed to apply “{title}”"), State::Failed, Target::None);
                if let Some(entry) = self.entry_mut(e) { entry.detail = error; }
                continue;
            }
            self.project = next;
            if self.selected_clip.is_some_and(|i| i >= self.project.clips.len()) { self.selected_clip = None; }
            self.lyric_selection.clear();
            self.playhead = self.playhead.min(self.project.duration());
            self.modified(ctx);
            self.celine.proposals[pid].state = State::Applied;
            self.celine.applied_order.retain(|x| *x != pid);
            self.celine.applied_order.push(pid);
            self.celine_log(run, worker, format!("applied “{title}” (Undo restores it)"), State::Applied, target);
        }
        self.celine.last_check = Some(Instant::now());
    }

    pub(crate) fn celine_reject(&mut self, id: usize) {
        let Some(p) = self.celine.proposals.get_mut(id) else { return };
        if p.state != State::Proposed { return; }
        p.state = State::Rejected;
        let (run, worker, title) = (p.run, p.worker, p.title.clone());
        self.celine_log(run, worker, format!("“{title}” rejected"), State::Rejected, Target::None);
        // Anything that builds on it can no longer apply.
        let dependents: Vec<usize> = self.celine.proposals.iter().filter(|q| q.state == State::Proposed && q.deps.contains(&id)).map(|q| q.id).collect();
        for d in dependents { self.celine_reject_dependent(d, &title); }
    }

    fn celine_reject_dependent(&mut self, id: usize, cause: &str) {
        let p = &mut self.celine.proposals[id];
        p.state = State::Stale;
        let (run, worker, title) = (p.run, p.worker, p.title.clone());
        self.celine_log(run, worker, format!("“{title}” skipped: it builds on “{cause}”"), State::Skipped, Target::None);
        let dependents: Vec<usize> = self.celine.proposals.iter().filter(|q| q.state == State::Proposed && q.deps.contains(&id)).map(|q| q.id).collect();
        for d in dependents { self.celine_reject_dependent(d, &title); }
    }

    /// Renders a preview frame of the project with this proposal (and the
    /// pending ones it needs) applied, without touching the project.
    fn celine_preview(&mut self, ctx: &egui::Context, entry: u64, proposal: Option<usize>, at: f64) {
        let mut project = self.project.clone();
        if let Some(id) = proposal {
            let mut chain = Vec::new();
            fn collect(all: &[Proposal], id: usize, chain: &mut Vec<usize>) {
                for &d in &all[id].deps { if all[d].state == State::Proposed { collect(all, d, chain); } }
                if !chain.contains(&id) { chain.push(id); }
            }
            collect(&self.celine.proposals, id, &mut chain);
            for pid in chain {
                if !matches!(self.celine.proposals[pid].state, State::Proposed) && pid != id { continue; }
                for (part, _, after) in &self.celine.proposals[pid].changes { let _ = write_part(&mut project, *part, after); }
            }
        }
        if project.duration() <= 0.0 { return; }
        let at = at.clamp(0.0, (project.duration() - 0.05).max(0.0));
        let size = if project.export_height > project.export_width { [216, 384] } else { [384, 216] };
        let player = self.celine.player.get_or_insert_with(crate::player::VideoPlayer::new);
        player.request_sized(ctx.clone(), project, at, false, true, Some(size));
        self.celine.preview_entry = Some(entry);
        self.celine.preview = None;
    }

    // ── Execution ──

    /// Advances the active plan one step at a time so each worker's real
    /// operation shows up as it happens.
    pub(crate) fn celine_tick(&mut self, ctx: &egui::Context) {
        if self.celine.generation != self.import_generation {
            self.celine.generation = self.import_generation;
            self.celine.queue.clear();
            self.celine.llm = None;
            if let Some(run) = self.celine.run.take() {
                self.celine_log(run.id, Worker::Celine, "Stopped: a different project was opened", State::Skipped, Target::None);
            }
            for p in &mut self.celine.proposals { if p.state == State::Proposed { p.state = State::Stale; } }
        }
        // Test hook: submit a scripted request once media is loaded.
        static SCRIPTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !self.project.clips.is_empty() {
            if let Ok(request) = std::env::var("SL_ENVY_CELINE") {
                if !SCRIPTED.swap(true, std::sync::atomic::Ordering::Relaxed) { self.celine_submit(ctx, request); }
            }
        }
        self.poll_llm();
        if let Some(frame) = self.celine.player.as_ref().and_then(|p| p.latest()) {
            if let Some(entry) = self.celine.preview_entry {
                self.celine.preview = Some((entry, ctx.load_texture("celine-preview", (*frame.image).clone(), egui::TextureOptions::LINEAR)));
            }
        }
        self.celine_check_undo();
        if self.celine.run.is_none() {
            if let Some((summary, steps, seconds, selected_audio)) = self.celine.queue.pop_front() {
                self.celine.runs += 1;
                let id = self.celine.runs;
                self.celine_log(id, Worker::Celine, format!("Plan: {summary} ({} steps)", steps.len()), State::Done, Target::None);
                self.celine.run = Some(Job {
                    id, steps: steps.into(), work: swarm::Run::new(&self.project, seconds),
                    current: None, next_at: Instant::now(), waiting: None, selected_audio,
                    cut_proposal: None, beat_proposal: None,
                });
            } else { return; }
        }
        let mut run = self.celine.run.take().unwrap();
        if let Some(pending) = run.waiting.take() {
            match pending.result.try_recv() {
                Ok((work, result)) => {
                    let before = std::mem::replace(&mut run.work, work).draft;
                    self.celine_result(ctx, &mut run, pending.entry, pending.step, before, result);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    run.waiting = Some(pending);
                    ctx.request_repaint_after(Duration::from_millis(200));
                    self.celine.run = Some(run);
                    return;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.fail(pending.entry, "Worker stopped", "The worker ended before returning its result.");
                    self.celine_fail_rest(&mut run, "a worker stopped");
                }
            }
        }
        if Instant::now() < run.next_at {
            ctx.request_repaint_after(run.next_at - Instant::now());
            self.celine.run = Some(run);
            return;
        }
        if let Some((entry, step)) = run.current.take() {
            self.celine_execute(ctx, &mut run, entry, step);
            run.next_at = Instant::now() + Duration::from_millis(220);
        } else if let Some(step) = run.steps.pop_front() {
            let (worker, label, target) = self.step_intro(&run, &step);
            let entry = self.celine_log(run.id, worker, label, State::Running, target);
            run.current = Some((entry, step));
            run.next_at = Instant::now() + Duration::from_millis(320);
        } else {
            let pending = self.celine.proposals.iter().filter(|p| p.run == run.id && p.state == State::Proposed).count();
            let failed = self.celine.entries.iter().filter(|e| e.run == run.id && e.state == State::Failed).count();
            let note = match (pending, failed) {
                (0, 0) => "Done. Nothing needed your approval.".to_owned(),
                (n, 0) => format!("Ready: {n} proposed change{} to review. Preview them, then approve one by one or all together.", if n == 1 { "" } else { "s" }),
                (n, f) => format!("Ready with {n} proposed change{} and {f} problem{} to inspect.", if n == 1 { "" } else { "s" }, if f == 1 { "" } else { "s" }),
            };
            self.celine_say(note, vec![]);
            // Test hook: approve everything when a scripted run finishes.
            if std::env::var_os("SL_ENVY_CELINE_APPROVE").is_some() {
                let ids: Vec<usize> = self.celine.proposals.iter().filter(|p| p.run == run.id && p.state == State::Proposed).map(|p| p.id).collect();
                for id in ids { self.celine_approve(ctx, id); }
                self.celine_say("Approved all (test run).", vec![]);
                if std::env::var_os("SL_ENVY_CELINE_UNDO").is_some() { self.undo(ctx, false); self.celine.last_check = None; }
            }
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(60));
        self.celine.run = Some(run);
    }

    fn celine_fail_rest(&mut self, run: &mut Job, why: &str) {
        let rest: Vec<Step> = run.steps.drain(..).collect();
        for step in rest {
            if matches!(step, Step::Reframe { .. } | Step::Format(..) | Step::Grade { .. } | Step::CaptionStyle(_) | Step::MusicVolume(_)) {
                run.steps.push_back(step);
                continue;
            }
            let (worker, label, _) = self.step_intro(run, &step);
            let e = self.celine_log(run.id, worker, format!("{label}: skipped"), State::Skipped, Target::None);
            if let Some(entry) = self.entry_mut(e) { entry.detail = format!("Skipped because {why}."); }
        }
        if !run.steps.is_empty() {
            let id = run.id;
            let steps: Vec<Step> = run.steps.drain(..).collect();
            self.celine.runs = self.celine.runs.max(id);
            self.celine.run = None;
            self.celine.queue.push_front(("the steps that don't need it".into(), steps, run.work.seconds, run.selected_audio));
        }
    }

    fn step_intro(&self, run: &Job, step: &Step) -> (Worker, String, Target) {
        match step {
            Step::MusicLyrics => (Worker::Captions, "transcribing the music with Whisper".into(), Target::None),
            Step::NeedMedia => (Worker::Footage, "checking the footage on the timeline".into(), Target::None),
            Step::Transcript { why } => (Worker::Footage, format!("transcribing the dialogue {why}"), Target::None),
            Step::FindQuote => (Worker::Footage, format!("ranking {} lines for the strongest quote", run.work.transcript.len()), Target::None),
            Step::PickMoments => (Worker::Footage, format!("picking supporting moments for {:.0} s", run.work.seconds), Target::None),
            Step::AssembleCut => (Worker::Timeline, "assembling the cut".into(), Target::None),
            Step::Reframe { w, h } => (Worker::Captions, format!("reframing to {w}×{h}"), Target::Control(Inspector::VideoFx, "Zoom")),
            Step::CaptionsFromTranscript { .. } => (Worker::Captions, "writing captions from the transcript".into(), Target::None),
            Step::DuckUnderDialogue => (Worker::Audio, "mapping dialogue to lower the music".into(), Target::Control(Inspector::Audio, "Music ducking")),
            Step::FitMusic => (Worker::Audio, "fitting the music to the cut".into(), Target::None),
            Step::Review => (Worker::Review, "reviewing the result".into(), Target::None),
            Step::Search(q) => (Worker::Footage, format!("searching the transcript for “{q}”"), Target::None),
            Step::RemoveRange(a, b) => (Worker::Timeline, format!("preparing to cut {}–{}", tc(*a), tc(*b)), Target::Range(*a, *b)),
            Step::Filler => (Worker::Timeline, "looking for filler-only captions".into(), Target::None),
            Step::Split(t) => (Worker::Timeline, format!("splitting at {}", tc(*t)), Target::Time(*t)),
            Step::Speed(..) => (Worker::Timeline, "changing clip speed".into(), Target::None),
            Step::Mute(..) => (Worker::Audio, "changing clip audio".into(), Target::None),
            Step::DeleteClip(i) => (Worker::Timeline, format!("removing clip {}", i + 1), Target::Clip(*i)),
            Step::Fades(..) => (Worker::Timeline, "adding fades".into(), Target::None),
            Step::Format(w, h) => (Worker::Captions, format!("setting {w}×{h}"), Target::None),
            Step::Grade { .. } => (Worker::Captions, "adjusting the color grade".into(), Target::Control(Inspector::VideoFx, "Saturation")),
            Step::ReflowLyrics(_) => (Worker::Captions, "shortening lyric lines".into(), Target::Control(Inspector::Style, "Font size")),
            Step::CaptionStyle(_) => (Worker::Captions, "restyling captions".into(), Target::Control(Inspector::Style, "Font size")),
            Step::MusicVolume(v) => (Worker::Audio, format!("setting music to {:.0}%", v * 100.0), Target::None),
            Step::CloseGaps => (Worker::Timeline, "closing video gaps".into(), Target::None),
            Step::Seek(t) => (Worker::Timeline, format!("moving the playhead to {}", tc(*t)), Target::Time(*t)),
            Step::NeedBeats => (Worker::Audio, "finding the beats in the music".into(), Target::Control(Inspector::Edit, "Beats")),
            Step::Look(name) => (Worker::Captions, format!("grading with the {name} look"), Target::Control(Inspector::VideoFx, "Looks")),
            Step::NeonEdges { .. } => (Worker::Captions, "tracing neon edges".into(), Target::Control(Inspector::VideoFx, "Neon edges")),
            Step::Isolate(_) => (Worker::Captions, "isolating one color".into(), Target::Control(Inspector::VideoFx, "Looks")),
            Step::Impact(name, beats) => (Worker::Timeline, format!("placing {}{}", name.to_lowercase(), if *beats { " on the beats" } else { "" }), Target::Control(Inspector::VideoFx, "Impacts")),
            Step::VelocityRamp(at) => (Worker::Timeline, format!("ramping speed around {}", tc(*at)), Target::Time(*at)),
            Step::BeatCut(_) => (Worker::Timeline, "lining the cuts up with the beat".into(), Target::None),
            Step::TextFx(name) => (Worker::Captions, format!("adding the {} text effect", name.to_lowercase()), Target::Control(Inspector::Style, "Text effects")),
        }
    }

    fn finish(&mut self, entry: u64, state: State, text: impl Into<String>, target: Target) {
        if let Some(e) = self.entry_mut(entry) { e.state = state; e.text = text.into(); e.target = target; }
    }

    fn fail(&mut self, entry: u64, text: impl Into<String>, detail: impl Into<String>) {
        if let Some(e) = self.entry_mut(entry) { e.state = State::Failed; e.text = text.into(); e.detail = detail.into(); }
    }

    fn celine_execute(&mut self, ctx: &egui::Context, run: &mut Job, entry: u64, step: Step) {
        let (cancel, cancellation) = std::sync::mpsc::channel();
        let mut tools = self.lyrics_tool.celine_tools(run.selected_audio, cancellation);
        if matches!(step, Step::Transcript { .. } | Step::MusicLyrics | Step::NeedBeats) {
            // These steps can run external processes. The worker owns a draft
            // snapshot and never holds the editor or its UI thread.
            let mut work = run.work.clone();
            let (tx, result) = std::sync::mpsc::channel();
            let at = self.playhead;
            let task = step.clone();
            let wake = ctx.clone();
            std::thread::spawn(move || {
                let outcome = swarm::execute(&task, &mut work, at, &mut tools);
                let _ = tx.send((work, outcome));
                wake.request_repaint();
            });
            run.waiting = Some(PendingStep { entry, step, result, _cancel: cancel });
            return;
        }
        let before = run.work.draft.clone();
        let outcome = swarm::execute(&step, &mut run.work, self.playhead, &mut tools);
        self.celine_result(ctx, run, entry, step, before, outcome);
    }

    fn celine_result(&mut self, ctx: &egui::Context, run: &mut Job, entry: u64, step: Step,
                     before: Project, outcome: Result<String, String>) {
        let text = match outcome {
            Ok(text) => text,
            Err(error) => {
                run.work.draft = before;
                self.fail(entry, &error, &error);
                if matches!(step, Step::NeedBeats) {
                    run.steps.retain(|s| !matches!(s, Step::BeatCut(_)));
                    for next in &mut run.steps {
                        if let Step::Impact(_, on_beats) = next { *on_beats = false; }
                    }
                } else if matches!(step, Step::NeedMedia | Step::Transcript { .. } | Step::FindQuote |
                                   Step::PickMoments | Step::AssembleCut) {
                    self.celine_fail_rest(run, &error);
                }
                self.celine_say(error, vec![]);
                return;
            }
        };
        let (worker, _, mut target) = self.step_intro(run, &step);
        let work = &run.work;
        match &step {
            Step::Review => {
                use sl_envy_engine::{celine_review::{Outcome, Target as Where}, items::Item};
                let state = |passed| if passed { State::Done } else { State::Failed };
                self.finish(entry, state(work.review.iter().all(|c| c.outcome == Outcome::Passed)), text, Target::Time(0.0));
                for check in &work.review {
                    let jump = match check.target {
                        Some(Where::Time { time }) => Target::Time(time),
                        Some(Where::Item { item: Item::Clip(i), .. }) => Target::Clip(i),
                        Some(Where::Item { item: Item::Lyric(i), .. }) => Target::Lyric(i),
                        Some(Where::Item { time, .. }) => Target::Time(time),
                        Some(Where::Control { page: "Audio", control }) => Target::Control(Inspector::Audio, control),
                        Some(Where::Control { control, .. }) => Target::Control(Inspector::Export, control),
                        None => Target::None,
                    };
                    self.celine_log(run.id, worker, check.detail.clone(), state(check.outcome == Outcome::Passed), jump);
                }
                if work.draft.duration() > 0.0 {
                    let e = self.celine_log(run.id, worker, "Preview the opening frame", State::Done, Target::Time(0.2));
                    let last = self.celine.proposals.iter().rev().find(|p| p.run == run.id && p.state == State::Proposed).map(|p| p.id);
                    if let Some(row) = self.entry_mut(e) { row.preview_at = Some(0.4); row.proposal = last; }
                }
                return;
            }
            Step::Search(_) | Step::Seek(_) => {
                if let Some(at) = work.seek {
                    self.pause();
                    self.seek(ctx, at);
                    target = Target::Time(at);
                }
                if matches!(step, Step::Search(_)) {
                    for hit in &work.matches {
                        self.celine_log(run.id, worker, format!("“{}” at {}–{}", hit.text, tc(hit.start), tc(hit.end)),
                            State::Done, Target::Range(hit.start, hit.end));
                    }
                    self.celine_say(text.clone(), vec![]);
                }
                self.finish(entry, State::Done, text, target);
                return;
            }
            Step::FindQuote => {
                if let Some(line) = work.opening_quote() { target = Target::Range(line.start, line.end); }
            }
            Step::Mute(index, _) | Step::Speed(index, _) | Step::Fades(index, ..) => {
                target = Target::Clip(index.unwrap_or(0));
            }
            Step::MusicLyrics | Step::CaptionsFromTranscript { .. } if !work.draft.lyrics.is_empty() => {
                target = Target::Lyric(0);
            }
            Step::AssembleCut | Step::Filler | Step::CloseGaps => target = Target::Time(0.0),
            _ => {}
        }
        let at = match target {
            Target::Time(at) | Target::Range(at, _) => at,
            Target::Clip(i) => work.draft.clip_starts().nth(i).unwrap_or(0.0),
            Target::Lyric(i) => work.draft.lyrics.get(i).map_or(0.0, |line| line.start),
            _ => self.playhead.min(work.draft.duration()),
        };
        let mut deps = Vec::new();
        if matches!(step, Step::CaptionsFromTranscript { .. } | Step::FitMusic | Step::DuckUnderDialogue) {
            deps.extend(run.cut_proposal);
        }
        if matches!(step, Step::BeatCut(_) | Step::Impact(_, true) | Step::NeonEdges { pulse: true, .. }) {
            deps.extend(run.beat_proposal);
        }
        let proposal = self.celine_propose(run.id, worker, &text, &before, &work.draft, deps, at, target.clone());
        self.finish(entry, if proposal.is_some() { State::Proposed } else { State::Done }, text, target);
        if let Some(id) = proposal {
            self.link(entry, id, Some(at));
            if matches!(step, Step::AssembleCut | Step::RemoveRange(..) | Step::Filler) { run.cut_proposal = Some(id); }
            if matches!(step, Step::NeedBeats) { run.beat_proposal = Some(id); }
            if matches!(step, Step::Speed(None, _) | Step::Mute(None, _) | Step::Fades(None, ..)) {
                for (i, start) in work.draft.clip_starts().take(12).enumerate() {
                    let e = self.celine_log(run.id, worker, format!("clip {} · {} at {}", i + 1, work.draft.clips[i].name, tc(start)),
                        State::Proposed, Target::Clip(i));
                    self.link(e, id, Some(start));
                }
            }
            if matches!(step, Step::AssembleCut) {
                for segment in &work.segments {
                    let e = self.celine_log(run.id, worker, format!("{} at {}", segment.label, tc(segment.at)),
                        State::Proposed, Target::Range(segment.a, segment.b));
                    self.link(e, id, Some(segment.at));
                }
            }
        }
    }

    /// Marks applied proposals Undone after Ctrl+Z, and Applied again after redo.
    fn celine_check_undo(&mut self) {
        if self.celine.last_check.is_some_and(|t| t.elapsed() < Duration::from_millis(400)) { return; }
        self.celine.last_check = Some(Instant::now());
        // Newest first: a later approval that rewrote the same part stands in
        // for the earlier one, so only a real undo marks a proposal Undone.
        let mut changes = Vec::new();
        let mut covered = std::collections::HashSet::new();
        for &id in self.celine.applied_order.iter().rev() {
            let p = &self.celine.proposals[id];
            if !matches!(p.state, State::Applied | State::Undone) { continue; }
            let live = p.changes.iter().all(|(part, before, after)| covered.contains(part)
                || still_applied(before, after, &read_part(&self.project, *part)).is_ok());
            if p.state == State::Applied && !live { changes.push((p.id, State::Undone)); }
            if p.state == State::Undone && live { changes.push((p.id, State::Applied)); }
            if live { covered.extend(p.changes.iter().map(|(part, ..)| *part)); }
        }
        for (id, state) in changes {
            self.celine.proposals[id].state = state;
            let (run, worker, title) = (self.celine.proposals[id].run, self.celine.proposals[id].worker, self.celine.proposals[id].title.clone());
            self.celine_log(run, worker, format!("“{title}” {}", if state == State::Undone { "undone" } else { "reapplied (redo)" }), state, Target::None);
        }
    }

    // ── UI ──

    /// The command bar in the title bar.
    pub(crate) fn celine_command_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let width = ui.available_width().clamp(160.0, 340.0);
        let id = egui::Id::new("celine_command_bar");
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Space)) || std::mem::take(&mut self.celine.focus_bar) {
            ctx.memory_mut(|m| m.request_focus(id));
        }
        let busy = self.celine.run.is_some() || self.celine.llm.is_some() || !self.celine.queue.is_empty();
        let frame = egui::Frame::new().fill(crate::BG).stroke((1.0, if busy { accent_ink() } else { BORDER })).corner_radius(4)
            .inner_margin(egui::Margin { left: 8, right: 4, top: 1, bottom: 1 });
        frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 16.0), egui::Sense::hover());
                let pulse = if busy { 0.6 + 0.4 * (ui.input(|i| i.time) as f32 * 4.0).sin() } else { 1.0 };
                ui.painter().circle_filled(dot.center(), 3.5, workspace_ui::fade(accent_ink(), pulse));
                if busy { ctx.request_repaint_after(Duration::from_millis(50)); }
                let edit = ui.add(egui::TextEdit::singleline(&mut self.celine.input).id(id).frame(false)
                    .hint_text(format!("Ask {NAME}… edit, find, explain   Ctrl Space")).desired_width(width - 24.0).char_limit(600));
                if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    let text = std::mem::take(&mut self.celine.input);
                    self.celine_submit(ctx, text);
                }
                edit.on_hover_text(format!("Tell {NAME} what to do, or ask how a tool works"));
            });
        });
    }

    /// The live activity panel.
    pub(crate) fn celine_panel(&mut self, ctx: &egui::Context) {
        if !self.celine.open { return; }
        let width = ctx.content_rect().width();
        egui::SidePanel::right("celine_panel").resizable(true)
            .default_width((width * 0.24).clamp(300.0, 400.0)).width_range(280.0..=520.0)
            .frame(egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::symmetric(0, 0)).stroke((1.0, SEAM)))
            .show(ctx, |ui| self.celine_panel_ui(ui, ctx));
    }

    fn celine_panel_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        // Header
        egui::Frame::new().fill(HEADER).inner_margin(egui::Margin::symmetric(12, 7)).show(ui, |ui| {
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(egui::vec2(14.0, 18.0), egui::Sense::hover());
                ui.painter().circle_filled(dot.center(), 6.0, accent());
                ui.label(RichText::new(NAME).size(14.0).strong().color(TEXT));
                let working = self.celine.run.is_some() || self.celine.llm.is_some();
                ui.label(RichText::new(if working { "working" } else { "editing assistant" }).size(11.0).color(TEXT_DIM));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if workspace_ui::small_button(ui, "Hide").clicked() { self.celine.open = false; }
                    if workspace_ui::small_button(ui, "Clear").on_hover_text("Clear the activity list").clicked() {
                        self.celine.entries.retain(|e| e.proposal.is_some_and(|p| self.celine.proposals[p].state == State::Proposed));
                        self.celine.messages.clear();
                    }
                });
            });
        });
        let pending: Vec<usize> = self.celine.proposals.iter().filter(|p| p.state == State::Proposed).map(|p| p.id).collect();
        // Footer with bulk actions
        egui::TopBottomPanel::bottom("celine_footer").frame(egui::Frame::new().fill(HEADER).inner_margin(egui::Margin::symmetric(10, 7)))
            .show_inside(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("{} proposed", pending.len())).size(11.5).color(TEXT_DIM));
                    if ui.add_enabled(!pending.is_empty(), workspace_ui::primary("Approve all")).on_hover_text("Applies every proposed change in order. Each one is its own undo step.").clicked() {
                        for id in pending.clone() { self.celine_approve(ctx, id); }
                    }
                    if ui.add_enabled(!pending.is_empty(), workspace_ui::action("Reject all")).clicked() {
                        for id in pending.clone() { self.celine_reject(id); }
                    }
                    if ui.add_enabled(self.history.can_undo(), workspace_ui::action("Undo")).on_hover_text("The editor's normal undo (Ctrl+Z)").clicked() { self.undo(ctx, false); }
                });
            });
        egui::CentralPanel::default().frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 8))).show_inside(ui, |ui| {
            // Conversation (latest few)
            let start = self.celine.messages.len().saturating_sub(4);
            let mut run_action = None;
            if self.celine.messages.is_empty() {
                ui.label(RichText::new("Tell me an edit or ask how something works.").color(TEXT_DIM).size(12.0));
                ui.add_space(4.0);
                for example in ["Make a 30-second vertical promo from this interview. Open with the strongest quote, add captions, and lower the music under dialogue.",
                    "Find where they talk about the launch", "Make the captions bigger and yellow", "How do I use the chroma key?"] {
                    if ui.add(egui::Button::new(RichText::new(example).size(11.5)).wrap()).clicked() {
                        self.celine_submit(ctx, example.to_owned());
                    }
                }
            }
            for msg in &self.celine.messages[start..] {
                let fill = if msg.mine { Color32::from_gray(38) } else { Color32::from_rgb(34, 30, 34) };
                egui::Frame::new().fill(fill).corner_radius(6).inner_margin(egui::Margin::symmetric(9, 6)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(if msg.mine { "You" } else { NAME }).size(11.0).strong().color(if msg.mine { TEXT_DIM } else { accent_ink() }));
                    ui.label(RichText::new(&msg.text).size(12.5).color(TEXT));
                    for (label, index) in &msg.actions {
                        if workspace_ui::small_button(ui, label).clicked() { run_action = Some(*index); }
                    }
                });
                ui.add_space(4.0);
            }
            if let Some(index) = run_action { self.celine_feature(ctx, index, false); }
            ui.add_space(4.0);
            // Live Swarm Activity
            ui.horizontal(|ui| {
                ui.label(RichText::new("LIVE SWARM ACTIVITY").size(10.5).strong().color(TEXT_DIM));
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let all = self.celine.filter.is_none();
                if ui.add(workspace_ui::option_button(all, "All")).clicked() { self.celine.filter = None; }
                for worker in Worker::ALL {
                    let running = self.celine.entries.iter().any(|e| e.worker == worker && e.state == State::Running);
                    let n = self.celine.entries.iter().filter(|e| e.worker == worker).count();
                    let label = format!("{}{}", if running { "● " } else { "" }, worker.short());
                    let chip = ui.add(workspace_ui::option_button(self.celine.filter == Some(worker), label))
                        .on_hover_text(format!("{} · {n} operations", worker.name()));
                    if chip.clicked() { self.celine.filter = if self.celine.filter == Some(worker) { None } else { Some(worker) }; }
                }
            });
            ui.add_space(2.0);
            egui::ScrollArea::vertical().id_salt("celine_activity").stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let mut jump = None;
                let mut approve = None;
                let mut reject = None;
                let mut preview = None;
                let mut retry = false;
                let ids: Vec<u64> = self.celine.entries.iter().filter(|e| self.celine.filter.is_none_or(|w| w == e.worker || e.worker == Worker::Celine)).map(|e| e.id).collect();
                if ids.is_empty() { ui.label(RichText::new("Worker operations appear here as they happen.").size(11.5).color(TEXT_DIM)); }
                for id in ids {
                    let e = self.celine.entries.iter().find(|e| e.id == id).unwrap();
                    let proposal_state = e.proposal.map(|p| self.celine.proposals[p].state);
                    // A proposal's lines follow the proposal's own state.
                    let state = match (e.state, proposal_state) {
                        (State::Proposed, Some(s)) => s,
                        (s, _) => s,
                    };
                    let row = ui.scope(|ui| {
                        ui.horizontal_top(|ui| {
                            let (dot, _) = ui.allocate_exact_size(egui::vec2(10.0, 16.0), egui::Sense::hover());
                            let alpha = if state == State::Running { 0.5 + 0.5 * (ui.input(|i| i.time) as f32 * 6.0).sin().abs() } else { 1.0 };
                            ui.painter().circle_filled(dot.center(), 3.5, workspace_ui::fade(state.color(), alpha));
                            ui.vertical(|ui| {
                                let mut job = egui::text::LayoutJob::default();
                                job.append(e.worker.name(), 0.0, egui::TextFormat { font_id: egui::FontId::proportional(12.0), color: e.worker.color(), ..Default::default() });
                                job.append(&format!(" {}", e.text), 0.0, egui::TextFormat { font_id: egui::FontId::proportional(12.0), color: TEXT, ..Default::default() });
                                job.wrap.max_width = ui.available_width();
                                ui.label(job);
                                let elapsed = e.started.elapsed().as_secs();
                                let when = if elapsed < 60 { format!("{elapsed}s ago") } else { format!("{}m ago", elapsed / 60) };
                                let target = match &e.target {
                                    Target::Time(t) => format!(" · {}", tc(*t)), Target::Range(a, b) => format!(" · {}–{}", tc(*a), tc(*b)),
                                    Target::Clip(i) => format!(" · clip {}", i + 1), Target::Lyric(i) => format!(" · caption {}", i + 1),
                                    Target::Control(_, c) | Target::Prefs(_, c) => format!(" · {c}"), Target::None => String::new(),
                                };
                                ui.label(RichText::new(format!("{}{target} · {when}", state.label())).size(10.5).color(state.color()));
                                if let (Some(pid), Some(at)) = (e.proposal, e.preview_at) {
                                    ui.horizontal(|ui| {
                                        if workspace_ui::small_button(ui, "Preview").clicked() { preview = Some((id, Some(pid), at)); }
                                        if proposal_state == Some(State::Proposed) {
                                            if workspace_ui::small_button(ui, "Approve").clicked() { approve = Some(pid); }
                                            if workspace_ui::small_button(ui, "Reject").clicked() { reject = Some(pid); }
                                        }
                                    });
                                } else if let (None, Some(at)) = (e.proposal, e.preview_at) {
                                    if workspace_ui::small_button(ui, "Preview").clicked() { preview = Some((id, None, at)); }
                                }
                                if e.state == State::Failed {
                                    let open = self.celine.inspect == Some(id);
                                    if workspace_ui::small_button(ui, if open { "Hide details" } else { "Inspect" }).clicked() {
                                        self.celine.inspect = if open { None } else { Some(id) };
                                    }
                                    if open {
                                        egui::Frame::new().fill(crate::BG).corner_radius(4).inner_margin(6).show(ui, |ui| {
                                            ui.label(RichText::new(format!("What happened: {}", if e.detail.is_empty() { "no details" } else { &e.detail })).size(11.0).color(TEXT));
                                            ui.label(RichText::new(format!("Request: {}", self.celine.last_request)).size(11.0).color(TEXT_DIM));
                                            if workspace_ui::small_button(ui, "Retry the request").clicked() { retry = true; }
                                        });
                                    }
                                }
                                if let Some((pid, texture)) = &self.celine.preview {
                                    if *pid == id {
                                        let size = texture.size_vec2();
                                        let scale = (ui.available_width() / size.x).min(1.0);
                                        ui.add(egui::Image::new(texture).fit_to_exact_size(size * scale).corner_radius(3));
                                    }
                                }
                            });
                        });
                    }).response;
                    let click = ui.interact(row.rect, egui::Id::new(("celine_entry", id)), egui::Sense::click());
                    if click.hovered() { ui.painter().rect_filled(row.rect.expand(2.0), 3, Color32::from_white_alpha(6)); }
                    if click.clicked() { jump = Some(e.target.clone()); }
                    click.on_hover_text("Jump to the affected area");
                    ui.add_space(5.0);
                }
                if let Some(t) = jump { self.celine_jump(ctx, &t); }
                if let Some(id) = approve { self.celine_approve(ctx, id); }
                if let Some(id) = reject { self.celine_reject(id); }
                if let Some((entry, proposal, at)) = preview {
                    self.celine_preview(ctx, entry, proposal, at);
                    self.pause();
                    let t = at.min(self.project.duration());
                    if proposal.is_none() { self.seek(ctx, t); }
                }
                if retry { let text = self.celine.last_request.clone(); self.celine_submit(ctx, text); }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(seconds: f64) -> Clip {
        Clip { path: "interview.mp4".into(), name: "interview.mp4".into(), source_start: 0.0, source_end: seconds,
            media_duration: Some(seconds), chroma_key: None, fps: 30.0, width: 1920, height: 1080, has_audio: true,
            timeline_start: None, track: 0, uid: 1, timeline_color: None, fade_in: 0.0, fade_out: 0.0, speed: 1.0, muted: false }
    }

    fn line(start: f64, end: f64, text: &str) -> Lyric {
        Lyric { start, end, text: text.into(), confidence: None, reviewed: false, color: None, keyframes: vec![], look: None, look_overrides: Default::default() }
    }

    #[test]
    fn display_name_is_exact() { assert_eq!(NAME, "Céline"); }

    #[test]
    fn off_topic_gets_the_brief_reply() {
        let p = Project::default();
        for text in ["what's the weather in Paris", "write me a poem about cats", "who won the game last night"] {
            assert_eq!(understand(text, &p, 0.0), Intent::OffTopic, "{text}");
        }
    }

    #[test]
    fn classic_and_studio_receive_the_same_plans() {
        let mut project = Project::default();
        project.clips.push(clip(120.0));
        project.song = Some("song.wav".into());
        for request in [
            "write the lyrics from my music", "transcribe the song",
            "sync cuts to the beat and add captions", "split at 0:04",
            "add neon edges", "make a 30-second vertical promo from this interview",
        ] {
            let swarm::Intent::Plan(expected, seconds, title) = swarm::understand(request, &project, 1.0)
                else { panic!("No engine plan for {request}") };
            assert_eq!(understand(request, &project, 1.0), Intent::Plan(expected, seconds, title), "{request}");
        }
    }

    #[test]
    fn promo_request_plans_every_worker() {
        let mut p = Project::default();
        p.clips.push(clip(120.0));
        let Intent::Plan(steps, seconds, _) = understand("Make a 30-second vertical promo from this interview. Open with the strongest quote, add captions, and lower the music under dialogue.", &p, 0.0) else { panic!() };
        assert_eq!(seconds, 30.0);
        for step in [Step::FindQuote, Step::PickMoments, Step::AssembleCut, Step::Reframe { w: 1080, h: 1920 },
            Step::CaptionsFromTranscript { vertical: true }, Step::DuckUnderDialogue, Step::FitMusic, Step::Review] {
            assert!(steps.contains(&step), "{step:?}");
        }
    }

    #[test]
    fn questions_about_tools_and_project_are_answered() {
        let mut p = Project::default();
        p.clips.push(clip(10.0));
        assert!(matches!(understand("how do I use the chroma key?", &p, 0.0), Intent::Feature(i, true) if FEATURES[i].name == "Chroma key"));
        assert!(matches!(understand("how long is my video?", &p, 0.0), Intent::Project(_)));
        assert!(matches!(understand("open preferences", &p, 0.0), Intent::Feature(i, false) if FEATURES[i].name == "Preferences"));
        assert!(answer_project("how long", &p, 0.0, None).contains("00:10.0"));
    }

    #[test]
    fn edit_commands_parse_times_and_bulk() {
        let mut p = Project::default();
        p.clips.extend([clip(10.0), clip(10.0)]);
        let Intent::Plan(steps, ..) = understand("cut 00:08.2–00:11.4", &p, 0.0) else { panic!() };
        assert!(steps.contains(&Step::RemoveRange(8.2, 11.4)));
        let Intent::Plan(steps, ..) = understand("fade in all clips 0.5s", &p, 0.0) else { panic!() };
        assert!(steps.iter().any(|s| matches!(s, Step::Fades(None, a, _) if (*a - 0.5).abs() < 1e-9)));
        let Intent::Plan(steps, ..) = understand("speed up clip 2 to 1.5x", &p, 0.0) else { panic!() };
        assert!(steps.contains(&Step::Speed(Some(1), 1.5)));
        assert_eq!(times("make a 30-second promo"), vec![30.0]);
    }

    #[test]
    fn cut_opens_with_quote_and_captions_follow() {
        let mut p = Project::default();
        p.clips.push(clip(60.0));
        let ranges = vec![(40.0, 44.0, "quote".to_owned()), (5.0, 9.0, "moment".to_owned())];
        let (clips, segs) = assemble(&p, &ranges);
        assert_eq!(clips.len(), 2);
        assert!((clips[0].source_start - 40.0).abs() < 1e-6);
        assert!((segs[1].at - 4.0).abs() < 1e-6);
        let lines = remap_lines(&[line(41.0, 43.0, "this changed everything"), line(6.0, 8.0, "we built it")], &segs);
        assert!((lines[0].start - 1.0).abs() < 1e-6 && (lines[1].start - 5.0).abs() < 1e-6);
        assert_eq!(map_time(&segs, 6.0), Some(5.0));
    }

    #[test]
    fn research_effects_are_planned() {
        let mut p = Project::default();
        p.clips.push(clip(10.0));
        for (text, expected) in [("give it a teal and orange look", Step::Look("Teal & orange")), ("add neon edges", Step::NeonEdges { color: None, rainbow: false, pulse: false }),
            ("blue neon edges that pulse on the beat", Step::NeonEdges { color: Some("#1e6bff"), rainbow: false, pulse: true }),
            ("rainbow neon edges", Step::NeonEdges { color: None, rainbow: true, pulse: false }),
            ("keep only the red, everything else gray", Step::Isolate("#e0102a")), ("remove the grade", Step::Look("Clean")),
            ("add a zoom punch on the beat", Step::Impact("Zoom punch", true)), ("cut to the beat", Step::BeatCut(1)),
            ("make the captions karaoke", Step::TextFx("Karaoke")), ("glitch the text", Step::TextFx("Glitch"))] {
            let Intent::Plan(steps, ..) = understand(text, &p, 2.0) else { panic!("{text}") };
            assert!(steps.contains(&expected), "{text}: {steps:?}");
        }
        let Intent::Plan(steps, ..) = understand("velocity ramp at 0:05", &p, 0.0) else { panic!() };
        assert!(steps.contains(&Step::VelocityRamp(5.0)));
    }

    #[test]
    fn strongest_quote_beats_small_talk() {
        let small = line(0.0, 3.0, "hi thanks for having me");
        let strong = line(10.0, 15.0, "We never believed anyone would care, but this changed everything for us");
        assert!(quote_score(&strong) > quote_score(&small));
    }

    #[test]
    fn captions_are_chunked_for_short_form() {
        let chunks = chunk_lines(&[line(0.0, 4.0, "one two three four five six seven eight")]);
        assert_eq!(chunks.len(), 2);
        assert!((chunks[1].end - 4.0).abs() < 1e-6);
    }

    #[test]
    fn ducking_expression_dips_inside_ranges() {
        let mut d = crate::model::Ducking { enabled: true, ..Default::default() };
        d.ranges = vec![[1.0, 2.0], [2.2, 3.0], [10.0, 11.0]];
        assert_eq!(d.merged().len(), 2);
        let e = d.expression(0.0).unwrap();
        assert!(e.starts_with("volume='1-0.7500*") && e.ends_with(":eval=frame"));
    }

    #[test]
    fn approval_preserves_worker_edits_to_timing_effects_and_visibility() {
        let mut p = Project::default();
        p.clips.push(clip(10.0));
        p.show_lyrics = false;
        p.show_adjustments = false;
        let mut draft = p.clone();
        assert!(sl_envy_engine::slow::velocity_ramp(&mut draft, 3.0));
        assert_eq!(sl_envy_engine::effects::add_impacts(&mut draft, "Zoom punch", 2.0, false, &[]), 1);
        draft.detected_beats.insert("music.wav".into(), vec![0.5, 1.0]);
        draft.show_lyrics = true;
        draft.show_adjustments = true;
        for part in [Part::Ramps, Part::Adjustments, Part::Beats, Part::Lyrics] {
            let bytes = read_part(&draft, part);
            assert_ne!(bytes, read_part(&p, part));
            write_part(&mut p, part, &bytes).unwrap();
        }
        assert_eq!(serde_json::to_value(&p).unwrap(), serde_json::to_value(&draft).unwrap());
    }

    #[test]
    fn pending_model_draft_cannot_revert_an_unrelated_live_edit() {
        let ctx = egui::Context::default();
        let mut editor = NativeEditor::new(&ctx);
        let before = editor.project.clone();
        let mut project = before.clone();
        project.style.bold = !before.style.bold;
        let (tx, result) = std::sync::mpsc::channel();
        editor.celine.llm = Some(PendingModel { _cancel:None, id: 1, before, result });
        editor.project.song_volume = 0.31;
        tx.send(Ok(("Ready".into(), vec![LlmDraft { title: "Bold".into(), lines: vec![], project }]))).unwrap();
        editor.poll_llm();
        let changes = &editor.celine.proposals[0].changes;
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].0, Part::Style);
        editor.celine_approve(&ctx, 0);
        assert_eq!(editor.project.song_volume, 0.31);
    }

    #[test]
    fn changing_project_drops_queued_and_in_flight_requests() {
        let ctx = egui::Context::default();
        let mut editor = NativeEditor::new(&ctx);
        let (tx, result) = std::sync::mpsc::channel();
        editor.celine.llm = Some(PendingModel { _cancel:None, id: 1, before: editor.project.clone(), result });
        editor.celine.queue.push_back(("Old".into(), vec![Step::MusicLyrics], 0.0, None));
        editor.import_generation += 1;
        editor.celine_tick(&ctx);
        assert!(editor.celine.run.is_none() && editor.celine.queue.is_empty());
        assert!(tx.send(Ok(("Too late".into(), vec![]))).is_err());
    }

    #[test]
    #[ignore = "requires SL_ENVY_CELINE_QA with speech runtime and recorded fixtures"]
    fn classic_recorded_music_is_a_real_undoable_proposal() {
        let qa = std::path::PathBuf::from(std::env::var_os("SL_ENVY_CELINE_QA").unwrap());
        for (name, selected) in [("recorded-mix.json", None), ("recorded-track.json", Some(0))] {
            let ctx = egui::Context::default();
            let mut editor = NativeEditor::new(&ctx);
            editor.project = serde_json::from_slice(&std::fs::read(qa.join(name)).unwrap()).unwrap();
            editor.history = crate::storage::History::new(&editor.project);
            editor.selected_audio = selected;
            editor.lyrics_tool.set_test_runtime(&qa.join("release-candidate/speech"));
            editor.celine_tick(&ctx);
            editor.celine_submit(&ctx, "Write the lyrics from my music".into());
            let start = Instant::now();
            while editor.celine.run.is_some() || !editor.celine.queue.is_empty() {
                assert!(start.elapsed() < Duration::from_secs(60));
                editor.celine_tick(&ctx);
                std::thread::sleep(Duration::from_millis(20));
            }
            assert_eq!(editor.project.lyrics[0].text, "First line");
            assert_eq!(editor.celine.proposals.len(), 1, "{:?}", editor.celine.entries.iter().map(|e| &e.text).collect::<Vec<_>>());
            editor.celine_approve(&ctx, 0);
            assert!(editor.project.lyrics.iter().any(|l| l.text.to_lowercase().contains("blue bird")));
            assert!(editor.project.lyrics.iter().all(|l| l.start >= 0.0 && l.end > l.start && l.end <= 9.88));
            editor.undo(&ctx, false);
            assert_eq!(editor.project.lyrics[0].text, "First line");
        }
    }

    #[test]
    fn parts_round_trip_for_approval() {
        let mut a = Project::default();
        a.clips.push(clip(5.0));
        let mut b = a.clone();
        b.export_width = 1080; b.export_height = 1920; b.ducking.enabled = true;
        b.song = Some("music.wav".into());
        for part in PARTS {
            let bytes = read_part(&b, part);
            let mut c = a.clone();
            write_part(&mut c, part, &bytes).unwrap();
            assert_eq!(read_part(&c, part), bytes);
        }
    }

    /// Coverage: every menu command, palette action and inspector section
    /// in the source is reachable through Céline's inventory.
    #[test]
    fn inventory_covers_the_editor() {
        let names: Vec<String> = FEATURES.iter().map(|f| f.name.to_lowercase()).collect();
        let required = [
            // menus
            "New project", "Open project", "Import original .lyricsproj", "Save project", "Save as", "Import media", "Autosaves",
            "Undo", "Redo", "Split at playhead", "Select all lyrics", "Preferences", "Search actions", "Inspector", "Media pool",
            "Focus viewer", "Fullscreen", "Lite preview", "Ambient animation", "Reduce interface motion", "Play / pause",
            "Go to start", "Go to end", "Back 1 second", "Forward 1 second", "Keyboard shortcuts",
            // pages
            "Media page", "Edit page", "Audio page", "Lyrics page", "Look page", "Deliver page",
            // palette
            "Add audio", "Medal clips", "Fit timeline",
            // timeline toolbar
            "Snap", "Follow playhead", "Tracks", "Join next clip", "Close video gaps", "Cinematic bars", "Beats", "Track size", "Zoom",
            // inspector sections
            "Clip position", "Clip speed", "Clip fades", "Source range", "Timed speed", "Local slow motion", "Music ducking",
            "Project audio mix", "Generate captions", "Correct lyric timing", "Shading & foreground", "Caption style presets",
            "Timed lyrics", "Customize this line", "Lyric motion", "Timed adjustments", "Motion blur", "Chroma key", "Image overlays",
            "Cinematic bars settings", "Export video", "Render queue", "Save lyrics (.srt)", "Import lyrics (.srt)",
            // preferences
            "Interface scale", "Accent colour", "Open on page", "Preview audio", "Arrow-key step", "Default Whisper model",
            "Caption language", "Caption length", "Autosave interval", "Hardware encoder", "AI model for Céline",
            // research effects
            "Grade looks", "Neon edges", "Impacts", "Velocity ramp", "Beat-synced cuts", "Text effects",
        ];
        let missing: Vec<&str> = required.iter().copied().filter(|r| !names.contains(&r.to_lowercase())).collect();
        assert!(missing.is_empty(), "not reachable through Céline: {missing:?}");
        // Every control Céline opens exists in the editor's source.
        let source = [include_str!("main.rs"), include_str!("style_panel.rs"), include_str!("lyric_panel.rs"),
            include_str!("effects.rs"), include_str!("slow.rs"), include_str!("prefs.rs"), include_str!("program_monitor.rs"),
            include_str!("viewport.rs"), include_str!("beats.rs")].concat();
        for feature in FEATURES {
            let label = match feature.how { Open(_, c) => c, Prefs(_, c) => c, _ => continue };
            assert!(source.contains(&format!("\"{label}\"")), "{} points at a missing control: {label}", feature.name);
        }
        // Every direct command is used by some feature.
        let used: Vec<String> = FEATURES.iter().filter_map(|f| if let Run(c) = f.how { Some(format!("{c:?}")) } else { None }).collect();
        for cmd in ["NewProject", "OpenProject", "ImportLegacy", "Save", "SaveAs", "ImportMedia", "ImportAudio", "AddSong", "ImportImages",
            "ImportLyrics", "ExportSrt", "Autosaves", "Medal", "Undo", "Redo", "Split", "SelectAllLyrics", "Preferences", "SearchActions",
            "ToggleInspector", "ToggleMediaPool", "FocusViewer", "Fullscreen", "LitePreview", "AmbientMotion", "ReduceMotion", "PlayPause",
            "GoStart", "GoEnd", "Back1", "Forward1", "PrevFrame", "NextFrame", "FitTimeline", "ToggleSnap", "ToggleFollow", "Tracks",
            "JoinClip", "AddCinemaBars", "Shortcuts"] {
            assert!(used.contains(&cmd.to_owned()), "{cmd} is not reachable");
        }
    }
}
