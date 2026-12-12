//! Whisper model names and the transcription options Céline may request.

pub const WHISPER_MODELS: &[(&str, &str)] = &[
    ("Tiny", "tiny"),
    ("Base", "base"),
    ("Small", "small"),
    ("Medium", "medium"),
    ("Large v3 Turbo", "large-v3-turbo"),
    ("Large v3", "large-v3"),
];

#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Timeline,
    Dialogue,
    Music,
    MainSong,
    SelectedTrack,
}

#[derive(Default, Debug, PartialEq, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SpeechOptions {
    pub source: Option<Source>,
    pub model: Option<String>,
    pub language: Option<String>,
    pub mode: Option<String>,
    pub lead: Option<f64>,
    pub align: Option<bool>,
}
impl SpeechOptions {
    pub fn validate(&self) -> Result<(), String> {
        if self
            .model
            .as_ref()
            .is_some_and(|m| !WHISPER_MODELS.iter().any(|(_, id)| *id == m))
            || self.language.as_ref().is_some_and(|s| {
                s != "auto"
                    && (!(2..=3).contains(&s.len()) || !s.bytes().all(|b| b.is_ascii_lowercase()))
            })
            || self.lead.is_some_and(|n| !(0.0..=0.5).contains(&n))
            || self
                .mode
                .as_deref()
                .is_some_and(|s| !matches!(s, "impact" | "word" | "line"))
        {
            Err("Invalid transcription settings.".into())
        } else {
            Ok(())
        }
    }
    pub fn description(&self) -> String {
        let mut parts = vec![format!(
            "Transcribe {}",
            self.source.unwrap_or(Source::Timeline).label()
        )];
        if let Some(model) = &self.model {
            parts.push(model.clone());
        }
        if let Some(lang) = &self.language {
            parts.push(lang.clone());
        }
        if let Some(mode) = &self.mode {
            parts.push(format!("{mode} grouping"));
        }
        if let Some(lead) = self.lead {
            parts.push(format!("{lead}s lead-in"));
        }
        if let Some(align) = self.align {
            parts.push(format!("word alignment {align}"));
        }
        parts.join(" · ")
    }
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Self::Timeline => "timeline audio",
            Self::Dialogue => "video dialogue",
            Self::Music => "music",
            Self::MainSong => "the main song",
            Self::SelectedTrack => "the selected audio track",
        }
    }

    pub fn requested(request: &str) -> Self {
        let t = request.to_lowercase();
        let has = |keys: &[&str]| crate::swarm::has(&t, keys);
        if has(&["main song"]) {
            Self::MainSong
        } else if has(&[
            "selected audio",
            "selected track",
            "selected song",
            "selected music",
        ]) {
            Self::SelectedTrack
        } else if has(&[
            "dialogue",
            "dialog",
            "spoken",
            "video audio",
            "video's audio",
            "interview",
        ]) {
            Self::Dialogue
        } else if has(&["song", "music", "vocals"]) {
            Self::Music
        } else {
            Self::Timeline
        }
    }

    pub fn input(
        self,
        p: &crate::model::Project,
        selected: Option<usize>,
    ) -> Result<crate::transcribe::AudioSource, String> {
        use crate::transcribe::{music_input, AudioSource};
        match self {
            Self::Music => music_input(p, selected),
            Self::MainSong => {
                if p.song.is_none() {
                    return Err("Add a main song first.".into());
                }
                music_input(p, None)
            }
            Self::SelectedTrack => {
                music_input(p, Some(selected.ok_or("Select an audio track first.")?))
            }
            Self::Timeline => Ok(AudioSource::Timeline(p.clone())),
            Self::Dialogue => {
                let mut voice = p.clone();
                voice.audio_tracks.clear();
                voice.song = None;
                voice.song_duration = None;
                voice.end_at_audio = false;
                voice.ducking.enabled = false;
                if !voice.source_audio_enabled()
                    || !voice.clips.iter().any(|c| c.has_audio && !c.muted)
                {
                    return Err("Add a video with audible dialogue first.".into());
                }
                Ok(AudioSource::Timeline(voice))
            }
        }
    }
}

pub fn explicit_model(dir: &std::path::Path, id: &str) -> Result<std::path::PathBuf, String> {
    let label = WHISPER_MODELS
        .iter()
        .find(|(_, key)| *key == id)
        .ok_or("Unknown Whisper model.")?
        .0;
    crate::transcribe::installed_models(dir)
        .into_iter()
        .find(|path| crate::transcribe::model_label(path) == label)
        .ok_or_else(|| format!("Whisper {label} isn't installed. Choose an installed model."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{model::Project,transcribe::AudioSource};

    #[test]
    fn selected_track_preserves_trim_and_never_falls_back_to_the_song() {
        let p:Project=serde_json::from_value(serde_json::json!({
            "song":"song.wav","song_duration":10,
            "audio_tracks":[{"path":"other.wav","start":2,"volume":1,"name":"voice","length":3,"source_duration":5}]
        })).unwrap();
        assert!(Source::SelectedTrack.input(&p,None).is_err());
        assert!(Source::SelectedTrack.input(&p,Some(99)).is_err());
        let AudioSource::Track{clip,start,end}=Source::SelectedTrack.input(&p,Some(0)).unwrap() else {panic!()};
        assert_eq!((start,end),(2.0,5.0));
        assert_eq!(clip.path.to_str(),Some("other.wav"));
        let AudioSource::Track{clip,start,..}=Source::MainSong.input(&p,Some(0)).unwrap() else {panic!()};
        assert_eq!(start,0.0);
        assert_eq!(clip.path.to_str(),Some("song.wav"));
        assert!(Source::Dialogue.input(&p,None).is_err());
    }

    #[test]
    fn dialogue_excludes_background_and_respects_muted_video() {
        let mut p:Project=serde_json::from_value(serde_json::json!({
            "song":"backing.mp3","song_duration":10,
            "clips":[{"path":"a.mp4","name":"a","source_start":0,"source_end":4,"width":320,"height":180,"fps":24,"has_audio":true}]
        })).unwrap();
        let AudioSource::Timeline(voice)=Source::Dialogue.input(&p,None).unwrap() else {panic!()};
        assert!(voice.song.is_none() && voice.source_audio_enabled());
        assert!(p.song.is_some());
        p.mute_video=true;
        assert!(Source::Dialogue.input(&p,None).is_err());
        let dir=tempfile::tempdir().unwrap();
        assert!(explicit_model(dir.path(),"large-v3").is_err());
    }
}
