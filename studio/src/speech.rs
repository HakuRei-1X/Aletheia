//! Studio's shared preferences, Whisper caption generation and beat detection.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sl_envy_engine::{
    model::{AudioTrack, Lyric, Project},
    storage,
    transcribe::{self, AudioSource},
};
use std::{
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex},
};

const STARTUP_ORB: &str = "startup_orb";
pub type PrefChanges = Map<String, Value>;

/// The settings Studio owns. Classic and Studio share all except the startup orb.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Prefs {
    pub ui_scale: f64,
    pub accent: usize,
    pub reduce_motion: bool,
    pub ambient_motion: bool,
    pub start_page: usize,
    pub show_media_pool: bool,
    pub startup_orb: bool,
    pub lite_preview: bool,
    pub start_muted: bool,
    pub video_lane_height: f64,
    pub audio_lane_height: f64,
    pub seek_step: f64,
    pub whisper_model: String,
    pub language: String,
    pub caption_mode: String,
    pub lead_in: f64,
    pub word_alignment: bool,
    pub autosave_seconds: u64,
    pub hardware_export: bool,
    pub discord_presence: bool,
    pub discord_reset_timer: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            ui_scale: 1.0,
            accent: 0,
            reduce_motion: false,
            ambient_motion: true,
            start_page: 1,
            show_media_pool: true,
            startup_orb: true,
            lite_preview: false,
            start_muted: false,
            video_lane_height: 176.0,
            audio_lane_height: 48.0,
            seek_step: 0.1,
            whisper_model: String::new(),
            language: "auto".into(),
            caption_mode: "impact".into(),
            lead_in: 0.1,
            word_alignment: true,
            autosave_seconds: 60,
            hardware_export: true,
            discord_presence: true,
            discord_reset_timer: false,
        }
    }
}

impl Prefs {
    fn normalized(mut self) -> Self {
        let defaults = Self::default();
        self.ui_scale = self.ui_scale.clamp(0.8, 1.5);
        if self.accent >= 6 { self.accent = defaults.accent; }
        if self.start_page >= 6 { self.start_page = defaults.start_page; }
        self.video_lane_height = self.video_lane_height.clamp(112.0, 280.0);
        self.audio_lane_height = self.audio_lane_height.clamp(40.0, 96.0);
        if ![0.04, 0.1, 0.25, 0.5, 1.0].contains(&self.seek_step) {
            self.seek_step = defaults.seek_step;
        }
        if !sl_envy_engine::speech::WHISPER_MODELS.iter().any(|(_, id)| *id == self.whisper_model) {
            self.whisper_model = defaults.whisper_model;
        }
        self.language = self.language.trim().to_ascii_lowercase();
        if self.language != "auto"
            && (!(2..=3).contains(&self.language.len()) || !self.language.bytes().all(|b| b.is_ascii_lowercase()))
        {
            self.language = defaults.language;
        }
        if !matches!(self.caption_mode.as_str(), "impact" | "word" | "line") {
            self.caption_mode = defaults.caption_mode;
        }
        self.lead_in = self.lead_in.clamp(0.0, 0.5);
        self.autosave_seconds = if self.autosave_seconds == 0 {
            defaults.autosave_seconds
        } else {
            self.autosave_seconds.clamp(15, 3600)
        };
        self
    }
}

#[derive(Serialize)]
pub struct PrefsView {
    pub prefs: Prefs,
    /// Whisper models found on this PC, by label.
    pub models: Vec<String>,
    /// Where whisper-cli was found, if anywhere.
    pub speech: Option<String>,
    /// Larger models that can be downloaded into that folder: (id, bytes).
    pub downloads: Vec<(String, u64)>,
}

fn load_object(path: &Path) -> Result<PrefChanges, String> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|error| format!("Could not read {}: {error}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Map::new()),
        Err(error) => Err(format!("Could not read {}: {error}", path.display())),
    }
}

fn loaded_prefs(mut shared: PrefChanges, studio: &PrefChanges) -> Prefs {
    // Installed Classic releases can rewrite their preferences without extra
    // fields. Keep the orb setting in Studio's own file.
    shared.remove(STARTUP_ORB);
    if let Some(orb) = studio.get(STARTUP_ORB) {
        shared.insert(STARTUP_ORB.into(), orb.clone());
    }
    let mut candidate = Value::Object(shared);
    if let Ok(prefs) = serde_json::from_value::<Prefs>(candidate.clone()) {
        return prefs.normalized();
    }
    // Recover valid fields when one legacy value has the wrong JSON type.
    if let Value::Object(fields) = &mut candidate {
        fields.retain(|key, value| {
            let field = Value::Object(Map::from_iter([(key.clone(), value.clone())]));
            serde_json::from_value::<Prefs>(field).is_ok()
        });
    }
    serde_json::from_value::<Prefs>(candidate).unwrap_or_default().normalized()
}

pub fn prefs() -> Prefs {
    let dir = storage::data_dir();
    let shared = load_object(&dir.join("preferences.json")).unwrap_or_default();
    let studio = load_object(&dir.join("studio-preferences.json")).unwrap_or_default();
    loaded_prefs(shared, &studio)
}

pub fn view() -> PrefsView {
    view_with(prefs())
}

fn view_with(prefs: Prefs) -> PrefsView {
    let dir = transcribe::speech_dir();
    let models: Vec<String> = dir.as_deref().map(transcribe::installed_models).unwrap_or_default()
        .iter().map(|m| transcribe::model_label(m).to_string()).collect();
    let downloads = if dir.is_some() { crate::whisper_models::missing(&models).into_iter().map(|(id, bytes)| (id.to_string(), bytes)).collect() } else { Vec::new() };
    PrefsView { prefs, models, speech: dir.map(|d| d.display().to_string()), downloads }
}

fn owned_fields(prefs: &Prefs) -> Result<PrefChanges, String> {
    match serde_json::to_value(prefs).map_err(|error| error.to_string())? {
        Value::Object(fields) => Ok(fields),
        _ => unreachable!("Prefs serialize as a JSON object"),
    }
}

fn apply_changes(
    shared: &mut PrefChanges, studio: &mut PrefChanges, changes: Option<PrefChanges>,
) -> Result<Prefs, String> {
    let existing = loaded_prefs(shared.clone(), studio);
    let mut merged = owned_fields(&existing)?;
    let changes = match changes {
        Some(changes) => changes,
        None => owned_fields(&Prefs::default())?,
    };
    for (key, value) in &changes {
        let field = merged.get_mut(key).ok_or_else(|| format!("Unknown Aletheia setting: {key}"))?;
        *field = value.clone();
    }
    let prefs = serde_json::from_value::<Prefs>(Value::Object(merged))
        .map_err(|error| format!("Invalid Aletheia preference: {error}"))?
        .normalized();
    let mut validated = owned_fields(&prefs)?;
    for (key, _) in changes {
        let value = validated.remove(&key).expect("validated preference");
        let target = if key == STARTUP_ORB { &mut *studio } else { &mut *shared };
        target.insert(key, value);
    }
    Ok(prefs)
}

fn write_object(path: &Path, fields: &PrefChanges) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(fields).map_err(|error| error.to_string())?;
    storage::write_atomic(path, &bytes)
}

/// Writes a patch, or restores only settings owned by this dialog.
pub fn save(changes: Option<PrefChanges>) -> Result<PrefsView, String> {
    let dir = storage::data_dir();
    let shared_path = dir.join("preferences.json");
    let studio_path = dir.join("studio-preferences.json");
    let original_shared = load_object(&shared_path)?;
    let original_studio = load_object(&studio_path)?;
    let mut shared = original_shared.clone();
    let mut studio = original_studio.clone();
    let prefs = apply_changes(&mut shared, &mut studio, changes)?;
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    if studio != original_studio {
        write_object(&studio_path, &studio)?;
    }
    if shared != original_shared {
        if let Err(error) = write_object(&shared_path, &shared) {
            if studio != original_studio {
                write_object(&studio_path, &original_studio)
                    .map_err(|rollback| format!("{error}. Could not restore the startup setting: {rollback}"))?;
            }
            return Err(error);
        }
    }
    crate::discord::apply_prefs(prefs.discord_presence, prefs.discord_reset_timer);
    Ok(view_with(prefs))
}

const CANCELLED: &str = "Transcription cancelled.";
const LOCKED: &str = "The lyrics are locked.";

#[derive(Default)]
struct JobState {
    last_id: u64,
    active: Option<(u64, mpsc::Sender<()>)>,
}

/// The single Whisper job shared by Lyrics, Tools and Céline.
#[derive(Clone, Default)]
pub struct Job(Arc<Mutex<JobState>>);

/// A run is reserved before the worker is scheduled, so Cancel works at once.
pub struct Run {
    job: Job,
    id: u64,
    cancel: mpsc::Receiver<()>,
}

impl Job {
    pub fn begin(&self) -> Run {
        let mut state = self.0.lock().unwrap();
        let id = state.last_id + 1;
        state.last_id = id;
        let (sender, cancel) = mpsc::channel();
        if let Some((_, previous)) = state.active.replace((id, sender)) {
            let _ = previous.send(());
        }
        Run { job: self.clone(), id, cancel }
    }

    pub fn cancel(&self) {
        if let Some((_, sender)) = self.0.lock().unwrap().active.take() {
            let _ = sender.send(());
        }
    }
}

impl Run {
    pub fn complete(self) -> Result<u64, String> {
        let mut state = self.job.0.lock().unwrap();
        if state.active.as_ref().is_none_or(|(id, _)| *id != self.id) {
            return Err(CANCELLED.into());
        }
        state.active = None;
        Ok(self.id)
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        let mut state = self.job.0.lock().unwrap();
        if state.active.as_ref().is_some_and(|(id, _)| *id == self.id) {
            state.active = None;
        }
    }
}

/// Whisper settings are captured when a UI request starts.
pub fn planned(project:&Project, job:&Job, selected:Option<usize>, options:&sl_envy_engine::speech::SpeechOptions)->Result<Vec<Lyric>,String>{
    options.validate()?;
    let input=options.source.unwrap_or(sl_envy_engine::speech::Source::Timeline).input(project,selected)?;
    let mut p=prefs();
    if let Some(lang)=&options.language {p.language=lang.clone();}
    if let Some(mode)=&options.mode {p.caption_mode=mode.clone();}
    if let Some(lead)=options.lead {p.lead_in=lead;}
    if let Some(align)=options.align {p.word_alignment=align;}
    let run=job.begin();
    sl_envy_engine::assistant::check_turn()?;
    let result=recognize_with_model(input,&run,&p,false,options.model.as_deref());
    run.complete()?;
    result
}

pub fn recognize(source: AudioSource, run: &Run, p: &Prefs, line_mode: bool) -> Result<Vec<Lyric>, String> {
    recognize_with_model(source,run,p,line_mode,None)
}
fn recognize_with_model(source:AudioSource,run:&Run,p:&Prefs,line_mode:bool,explicit:Option<&str>)->Result<Vec<Lyric>,String>{
    if !matches!(run.cancel.try_recv(), Err(mpsc::TryRecvError::Empty)) {
        return Err(CANCELLED.into());
    }
    let dir = transcribe::speech_dir().ok_or("Whisper isn't installed. Place the speech folder beside Aletheia.exe and try again.")?;
    let cli = dir.join(if cfg!(windows) { "whisper-cli.exe" } else { "whisper-cli" });
    let installed = transcribe::installed_models(&dir);
    let wanted = sl_envy_engine::speech::WHISPER_MODELS.iter().find(|(_, id)| *id == p.whisper_model).map(|(l, _)| *l);
    let find = |label: &str| installed.iter().find(|m| transcribe::model_label(m) == label).cloned();
    let model = if let Some(id)=explicit {sl_envy_engine::speech::explicit_model(&dir,id)?} else {wanted.and_then(find)
        .or_else(|| matches!(p.whisper_model.as_str(), "medium" | "large-v3").then(|| find("Large v3 Turbo")).flatten())
        .or_else(|| find("Small"))
        .or_else(|| installed.first().cloned())
        .ok_or("No Whisper model found in the speech folder.")?};
    let mode = if line_mode { transcribe::Mode::Line } else { match p.caption_mode.as_str() { "word" => transcribe::Mode::Word, "line" => transcribe::Mode::Line, _ => transcribe::Mode::Impact } };
    let timeline_end = match &source {
        AudioSource::Timeline(project) => Some(project.duration()),
        _ => None,
    };
    let mut lines = transcribe::recognize(
        source, &cli, &model, &p.language, mode, p.lead_in.clamp(0.0, 0.5),
        p.word_alignment, &run.cancel,
    )?;
    if let Some(end) = timeline_end {
        trim_timeline_end(&mut lines, end);
    }
    Ok(lines)
}

fn trim_timeline_end(lines: &mut Vec<Lyric>, duration: f64) {
    // Whisper's grouping adds readability padding after the last spoken cue.
    // A generated caption cannot extend the project it was transcribed from.
    for line in lines.iter_mut() {
        line.end = line.end.min(duration);
    }
    lines.retain(|line| line.end > line.start);
}

/// Shared by the existing Céline speech workers.
pub fn transcribe(source: AudioSource, job: &Job, line_mode: bool) -> Result<Vec<Lyric>, String> {
    let run = job.begin();
    sl_envy_engine::assistant::check_turn()?;
    let result = recognize(source, &run, &prefs(), line_mode);
    run.complete()?;
    result
}

use sl_envy_engine::transcribe::music_input;

pub fn music_lyrics(project: &Project, job: &Job, selected: Option<usize>) -> Result<Vec<Lyric>, String> {
    transcribe(music_input(project, selected)?, job, true)
}

#[derive(Clone, Copy, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Source {
    Timeline,
    Music,
    Track { index: usize },
}

impl Source {
    /// The audio for lyrics. From the Timeline, game audio and voice chat
    /// are left out whenever there is music: they only confuse Whisper
    /// (on Rei's songs mixed with a Valorant clip it heard no lyrics at all).
    pub fn lyrics_input(self, project: &Project) -> Result<AudioSource, String> {
        let music = project.song.is_some() || project.audio_tracks.iter().any(|track| !track.muted);
        if matches!(self, Self::Timeline) && project.music_enabled() && music && project.mix_game_audio {
            let mut songs = project.clone();
            songs.mix_game_audio = false;
            return self.input(&songs);
        }
        self.input(project)
    }

    pub fn input(self, project: &Project) -> Result<AudioSource, String> {
        match self {
            Self::Timeline => {
                if project.duration() <= 0.0 {
                    return Err("Add audio or a video with sound first.".into());
                }
                Ok(AudioSource::Timeline(project.clone()))
            }
            Self::Music => {
                let path = project.song.clone().ok_or("Add a main song first.")?;
                let duration = project.full_duration();
                let end = project.song_duration.unwrap_or(duration).min(duration);
                if end < 0.01 {
                    return Err("The main song has no playable duration.".into());
                }
                // A song can also appear in several audio tracks. Main song
                // always means the untrimmed song starting at timeline zero.
                Ok(AudioSource::Track { clip: AudioTrack { path, ..AudioTrack::default() }, start: 0.0, end })
            }
            Self::Track { index } => {
                let clip = project.audio_tracks.get(index).ok_or("That audio track is gone.")?;
                let (start, end) = clip.range(project.full_duration()).ok_or("That track has no playable range.")?;
                Ok(AudioSource::Track { clip: clip.clone(), start, end })
            }
        }
    }
}

/// The draft belongs to one open session and one version of its project.
/// Both text and source timing must still match before replacement.
pub struct ReviewBase {
    session: u64,
    snapshot: Vec<u8>,
}

impl ReviewBase {
    pub fn capture(session: u64, project: &Project) -> Result<Self, String> {
        if project.lock_lyrics { return Err(LOCKED.into()); }
        let snapshot = serde_json::to_vec(project).map_err(|error| error.to_string())?;
        Ok(Self { session, snapshot })
    }

    pub fn validate(&self, session: u64, project: &Project) -> Result<(), String> {
        if self.session != session {
            return Err("The project changed. Transcribe again.".into());
        }
        if project.lock_lyrics {
            return Err(LOCKED.into());
        }
        if serde_json::to_vec(project).map_err(|error| error.to_string())? != self.snapshot {
            return Err("The project was edited since transcription started. Transcribe again.".into());
        }
        Ok(())
    }
}

#[derive(Serialize)]
pub struct Review {
    pub id: u64,
    pub count: usize,
    pub skipped: usize,
    pub lines: Vec<ReviewLine>,
}

#[derive(Serialize)]
pub struct ReviewLine {
    start: f64,
    end: f64,
    text: String,
    confidence: Option<u8>,
}

pub struct Draft {
    pub id: u64,
    pub base: ReviewBase,
    pub lines: Vec<Lyric>,
    /// Published lines that could not be placed inside the audio.
    pub skipped: usize,
}

impl Draft {
    pub fn review(&self) -> Review {
        Review {
            id: self.id,
            count: self.lines.len(),
            skipped: self.skipped,
            lines: self.lines.iter().map(|line| ReviewLine {
                start: line.start,
                end: line.end,
                text: line.text.clone(),
                confidence: line.confidence,
            }).collect(),
        }
    }
}

/// Reject stale indices instead of silently analyzing the main song.
pub fn beat_source(project: &Project, track: Option<usize>) -> Option<PathBuf> {
    if let Some(index) = track { project.audio_tracks.get(index)?; }
    sl_envy_engine::beats::Source::active(project, track).map(|s| s.path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn object(value: Value) -> PrefChanges {
        value.as_object().unwrap().clone()
    }

    #[test]
    fn classic_settings_load_independently_and_are_validated() {
        let shared = object(json!({
            "ui_scale": 2.0, "accent": 8, "start_page": 4, "reduce_motion": true,
            "video_lane_height": 300, "audio_lane_height": 12, "seek_step": 0.25,
            "language": " JA ", "caption_mode": "invalid", "lead_in": 0.8,
            "word_alignment": "legacy mistake", "autosave_seconds": 0,
        }));
        let studio = object(json!({ "startup_orb": false }));
        let prefs = loaded_prefs(shared, &studio);
        assert_eq!((prefs.ui_scale, prefs.accent, prefs.start_page), (1.5, 0, 4));
        assert_eq!((prefs.video_lane_height, prefs.audio_lane_height, prefs.seek_step), (280.0, 40.0, 0.25));
        assert_eq!((prefs.language.as_str(), prefs.caption_mode.as_str(), prefs.lead_in), ("ja", "impact", 0.5));
        assert!(prefs.reduce_motion && prefs.word_alignment);
        assert!(!prefs.startup_orb);
        assert_eq!(prefs.autosave_seconds, 60);
    }

    #[test]
    fn patches_and_restore_preserve_unowned_classic_and_studio_keys() {
        let mut shared = object(json!({
            "ui_scale": 1.2, "ambient_motion": false, "ai_provider": 2,
            "ai_key": "example-key", "classic_setting": { "keep": true },
        }));
        let mut studio = object(json!({ "future_setting": "keep" }));
        let changed = apply_changes(&mut shared, &mut studio, Some(object(json!({
            "start_page": 4, "startup_orb": false,
        })))).unwrap();
        assert_eq!((changed.ui_scale, changed.start_page), (1.2, 4));
        assert!(!changed.ambient_motion);
        assert!(!changed.startup_orb);
        assert!(!shared.contains_key("startup_orb"));
        assert_eq!(studio["startup_orb"], json!(false));
        let classic_resaved = object(json!({ "ui_scale": 1.35 }));
        assert!(!loaded_prefs(classic_resaved, &studio).startup_orb);

        assert_eq!(apply_changes(&mut shared, &mut studio, None).unwrap(), Prefs::default());
        assert_eq!(shared["ai_provider"], json!(2));
        assert_eq!(shared["ai_key"], json!("example-key"));
        assert_eq!(shared["classic_setting"], json!({ "keep": true }));
        assert_eq!(studio["future_setting"], json!("keep"));
        assert_eq!(studio["startup_orb"], json!(true));
    }

    #[test]
    fn invalid_patches_leave_both_settings_files_untouched() {
        let mut shared = object(json!({ "hardware_export": false, "ai_provider": 2 }));
        let mut studio = object(json!({ "startup_orb": false }));
        let original = (shared.clone(), studio.clone());
        for patch in [json!({ "ai_provider": 0, "startup_orb": true }), json!({ "ui_scale": "large" })] {
            assert!(apply_changes(&mut shared, &mut studio, Some(object(patch))).is_err());
            assert_eq!((&shared, &studio), (&original.0, &original.1));
        }
    }

    #[test]
    fn cancelled_or_superseded_run_cannot_complete_or_cancel_new_run() {
        let job = Job::default();
        let first = job.begin();
        job.cancel();
        assert_eq!(first.cancel.try_recv(), Ok(()));
        assert_eq!(first.complete(), Err(CANCELLED.into()));

        let second = job.begin();
        let third = job.begin();
        assert_eq!(second.cancel.try_recv(), Ok(()));
        assert_eq!(second.complete(), Err(CANCELLED.into()));
        assert!(third.complete().is_ok());
        assert!(job.begin().complete().is_ok());
    }

    #[test]
    fn dropped_run_does_not_remove_a_newer_active_run() {
        let job = Job::default();
        let old = job.begin();
        let latest = job.begin();
        drop(old);
        job.cancel();
        assert_eq!(latest.cancel.try_recv(), Ok(()));
        assert_eq!(latest.complete(), Err(CANCELLED.into()));
    }

    #[test]
    fn draft_rejects_session_changes_caption_edits_source_edits_and_locks() {
        let mut project = Project {
            lyrics: sl_envy_engine::srt::parse_srt("1\n00:00:01,000 --> 00:00:02,000\nOriginal line\n"),
            ..Project::default()
        };
        let review = ReviewBase::capture(7, &project).unwrap();
        assert!(review.validate(7, &project).is_ok());
        assert!(review.validate(8, &project).is_err());
        project.lock_lyrics = true;
        assert_eq!(review.validate(7, &project), Err(LOCKED.into()));
        assert!(ReviewBase::capture(7, &project).is_err());
        project.lock_lyrics = false;
        project.lyrics[0].text = "Revised line".into();
        assert!(review.validate(7, &project).is_err());
        project.lyrics[0].text = "Original line".into();
        project.song = Some("new source.wav".into());
        assert!(review.validate(7, &project).is_err());
    }

    #[test]
    fn distinguishes_the_main_song_and_identically_named_trimmed_tracks() {
        let path = PathBuf::from("song.wav");
        let tracks = vec![
            AudioTrack { path: path.clone(), start: 3.0, source_start: 1.0, length: 4.0, ..AudioTrack::default() },
            AudioTrack { path: path.clone(), start: 7.0, source_start: 3.0, length: 4.0, speed: 1.5, ..AudioTrack::default() },
        ];
        let project = Project { song: Some(path.clone()), song_duration: Some(20.0), audio_tracks: tracks, ..Project::default() };
        let AudioSource::Track { clip, start, end } = Source::Music.input(&project).unwrap() else {
            panic!("Expected the main song");
        };
        assert_eq!(clip.path, path);
        assert_eq!((start, end, clip.source_start, clip.speed), (0.0, 20.0, 0.0, 1.0));
        let AudioSource::Track { clip, start, end } = Source::Track { index: 1 }.input(&project).unwrap() else {
            panic!("Expected the audio track");
        };
        assert_eq!((start, end, clip.source_start, clip.speed), (7.0, 11.0, 3.0, 1.5));
        assert!(matches!(music_input(&project, None), Ok(AudioSource::Track { start, .. }) if start == 0.0));
        assert!(matches!(music_input(&project, Some(1)), Ok(AudioSource::Track { start, .. }) if start == 7.0));
        assert!(music_input(&project, Some(2)).is_err());
        let mut tracks_only = project.clone();
        tracks_only.song = None;
        // Without a selection the longest track is used.
        assert!(music_input(&tracks_only, None).is_ok());
        tracks_only.audio_tracks.truncate(1);
        assert!(music_input(&tracks_only, None).is_ok());
        assert!(Source::Track { index: 2 }.input(&project).is_err());
        assert!(matches!(Source::Timeline.input(&project), Ok(AudioSource::Timeline(_))));
    }

    #[test]
    fn reading_padding_cannot_extend_the_transcribed_timeline() {
        let mut lines = sl_envy_engine::srt::parse_srt(
            "1\n00:00:01,000 --> 00:00:05,500\nFirst\n\n2\n00:00:05,750 --> 00:00:06,000\nOutside\n",
        );
        trim_timeline_end(&mut lines, 5.0);
        assert_eq!(lines.len(), 1);
        assert_eq!((lines[0].start, lines[0].end), (1.0, 5.0));
    }

    #[test]
    fn discord_preferences_default_serialize_and_restore() {
        // Legacy preferences.json without Discord keys loads with defaults (presence on, timer reset off).
        let legacy = loaded_prefs(object(json!({ "ui_scale": 1.0 })), &Map::new());
        assert!(legacy.discord_presence);
        assert!(!legacy.discord_reset_timer);

        // Wrong JSON types fall back to defaults without losing other valid fields.
        let malformed = loaded_prefs(
            object(json!({ "discord_presence": "yes", "discord_reset_timer": 1, "start_muted": true })),
            &Map::new(),
        );
        assert!(malformed.discord_presence);
        assert!(!malformed.discord_reset_timer);
        assert!(malformed.start_muted);

        // Patching updates both keys, serializes them, and Restore defaults resets them.
        let mut shared = Map::new();
        let mut studio = Map::new();
        let updated = apply_changes(
            &mut shared,
            &mut studio,
            Some(object(json!({ "discord_presence": false, "discord_reset_timer": true }))),
        ).unwrap();
        assert!(!updated.discord_presence);
        assert!(updated.discord_reset_timer);
        assert_eq!(shared["discord_presence"], json!(false));
        assert_eq!(shared["discord_reset_timer"], json!(true));

        let roundtrip: Prefs = serde_json::from_str(&serde_json::to_string(&updated).unwrap()).unwrap();
        assert_eq!(roundtrip, updated);

        let restored = apply_changes(&mut shared, &mut studio, None).unwrap();
        assert!(restored.discord_presence);
        assert!(!restored.discord_reset_timer);
    }

    #[test]
    fn job_cancellation_stops_multi_source_timeline_transcription() {
        let project: Project = serde_json::from_value(json!({
            "mix_game_audio": true,
            "clips": [{
                "path": "a.mp4", "name": "a.mp4",
                "source_start": 0.0, "source_end": 12.0,
                "fps": 30.0, "width": 1920, "height": 1080, "has_audio": true
            }],
            "audio_tracks": [
                { "path": "voice1.wav", "name": "voice1.wav", "start": 1.0, "length": 4.0, "muted": false },
                { "path": "muted.wav", "name": "muted.wav", "start": 2.0, "length": 4.0, "muted": true },
                { "path": "voice2.wav", "name": "voice2.wav", "start": 6.0, "length": 4.0, "muted": false }
            ]
        }))
        .unwrap();

        let AudioSource::Timeline(timeline) = Source::Timeline.input(&project).unwrap() else {
            panic!("expected Timeline source");
        };
        let labels: Vec<String> = transcribe::timeline_sources(&timeline)
            .into_iter()
            .map(|s| s.label)
            .collect();
        assert_eq!(labels, vec!["video audio", "voice1.wav", "voice2.wav"]);

        // Lyrics mode still omits game audio when music tracks exist.
        let AudioSource::Timeline(lyrics_only) = Source::Timeline.lyrics_input(&project).unwrap() else {
            panic!("expected Timeline source");
        };
        let lyrics_labels: Vec<String> = transcribe::timeline_sources(&lyrics_only)
            .into_iter()
            .map(|s| s.label)
            .collect();
        assert_eq!(lyrics_labels, vec!["voice1.wav", "voice2.wav"]);

        let job = Job::default();
        let run = job.begin();
        let mut seen = 0usize;
        let result = transcribe::recognize_timeline_with(&timeline, &run.cancel, |_, _| {
            seen += 1;
            if seen == 1 {
                job.cancel();
            }
            Ok(Vec::new())
        });
        assert_eq!(result.err().as_deref(), Some(CANCELLED));
        assert_eq!(seen, 1);
        assert_eq!(run.complete(), Err(CANCELLED.into()));
    }
}
