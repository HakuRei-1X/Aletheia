//! Classic's caption generation, beat detection and the shared preferences
//! (Whisper model, language, caption mode, autosave) for Studio.
use serde::{Deserialize, Serialize};
use sl_envy_engine::{
    model::{AudioTrack, Lyric, Project},
    storage,
    transcribe::{self, AudioSource},
};
use std::{
    path::PathBuf,
    sync::{mpsc, Arc, Mutex},
};

/// The fields of `preferences.json` the Studio preferences panel edits.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Prefs {
    pub whisper_model: String,
    pub language: String,
    pub caption_mode: String,
    pub lead_in: f64,
    pub word_alignment: bool,
    pub autosave_seconds: u64,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { whisper_model: String::new(), language: "auto".into(), caption_mode: "impact".into(),
            lead_in: 0.08, word_alignment: true, autosave_seconds: 60 }
    }
}

#[derive(Serialize)]
pub struct PrefsView {
    pub prefs: Prefs,
    /// Whisper models found on this PC, by label.
    pub models: Vec<String>,
    /// Where whisper-cli was found, if anywhere.
    pub speech: Option<String>,
}

fn path() -> PathBuf { storage::data_dir().join("preferences.json") }

pub fn prefs() -> Prefs {
    let mut p: Prefs = std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    if p.autosave_seconds == 0 { p.autosave_seconds = 60; }
    p
}

pub fn view() -> PrefsView {
    let dir = transcribe::speech_dir();
    let models = dir.as_deref().map(transcribe::installed_models).unwrap_or_default()
        .iter().map(|m| transcribe::model_label(m).to_string()).collect();
    PrefsView { prefs: prefs(), models, speech: dir.map(|d| d.display().to_string()) }
}

/// Writes these fields into `preferences.json`, keeping every other field.
pub fn save(prefs: &Prefs) -> Result<PrefsView, String> {
    let file = path();
    let mut all: serde_json::Map<String, serde_json::Value> = std::fs::read_to_string(&file).ok()
        .and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let mut clean = prefs.clone();
    clean.lead_in = clean.lead_in.clamp(0.0, 0.5);
    clean.autosave_seconds = clean.autosave_seconds.clamp(15, 3600);
    clean.language = clean.language.trim().to_lowercase();
    if clean.language.is_empty() { clean.language = "auto".into(); }
    if let serde_json::Value::Object(fields) = serde_json::to_value(&clean).map_err(|e| e.to_string())? { all.extend(fields); }
    if let Some(dir) = file.parent() { std::fs::create_dir_all(dir).map_err(|e| e.to_string())?; }
    storage::write_atomic(&file, &serde_json::to_vec_pretty(&all).map_err(|e| e.to_string())?)?;
    Ok(view())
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
pub fn recognize(source: AudioSource, run: &Run, p: &Prefs, line_mode: bool) -> Result<Vec<Lyric>, String> {
    if !matches!(run.cancel.try_recv(), Err(mpsc::TryRecvError::Empty)) {
        return Err(CANCELLED.into());
    }
    let dir = transcribe::speech_dir().ok_or("Whisper isn't installed. Put the speech folder from SL Envy next to Studio, or run SL-Envy-Offline.exe once so it unpacks.")?;
    let cli = dir.join(if cfg!(windows) { "whisper-cli.exe" } else { "whisper-cli" });
    let installed = transcribe::installed_models(&dir);
    let wanted = sl_envy_engine::speech::WHISPER_MODELS.iter().find(|(_, id)| *id == p.whisper_model).map(|(l, _)| *l);
    let find = |label: &str| installed.iter().find(|m| transcribe::model_label(m) == label).cloned();
    let model = wanted.and_then(find)
        .or_else(|| matches!(p.whisper_model.as_str(), "medium" | "large-v3").then(|| find("Large v3 Turbo")).flatten())
        .or_else(|| find("Small"))
        .or_else(|| installed.first().cloned())
        .ok_or("No Whisper model found in the speech folder.")?;
    let mode = if line_mode { transcribe::Mode::Line } else { match p.caption_mode.as_str() { "word" => transcribe::Mode::Word, "line" => transcribe::Mode::Line, _ => transcribe::Mode::Impact } };
    let timeline_end = match &source {
        AudioSource::Timeline(project) => Some(project.duration()),
        _ => None,
    };
    let mut lines = transcribe::recognize(
        source, &cli, &model, &p.language, mode, p.lead_in.clamp(0.0, 0.5),
        p.word_alignment && !line_mode, &run.cancel,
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
    let result = recognize(source, &run, &prefs(), line_mode);
    run.complete()?;
    result
}

/// Lyrics from the music itself: the main song, or the first music track.
pub fn music_lyrics(project: &Project, job: &Job) -> Result<Vec<Lyric>, String> {
    let (path, selected) = match (&project.song, project.audio_tracks.first()) {
        (Some(song), _) => (song.clone(), None),
        (None, Some(track)) => (track.path.clone(), Some(0)),
        _ => return Err("There's no music on the timeline.".into()),
    };
    let source = transcribe::external_source(path, project, selected)?;
    transcribe(source, job, true)
}

#[derive(Clone, Copy, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Source {
    Timeline,
    Music,
    Track { index: usize },
}

impl Source {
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
}

impl Draft {
    pub fn review(&self) -> Review {
        Review {
            id: self.id,
            count: self.lines.len(),
            lines: self.lines.iter().map(|line| ReviewLine {
                start: line.start,
                end: line.end,
                text: line.text.clone(),
                confidence: line.confidence,
            }).collect(),
        }
    }
}

/// Finds the beats of the song (or first audio track) the timeline plays.
pub fn beat_source(project: &Project) -> Option<PathBuf> {
    sl_envy_engine::beats::Source::active(project, None).map(|s| s.path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
