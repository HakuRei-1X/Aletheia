//! Apply a staged Tracks dialog only to the project and lane sizes it opened on.
use crate::{
    edit::{update, Session, Update},
    refresh_project, speech, with_same_session, App, PREFERENCE_WRITES,
};
use serde::{Deserialize, Serialize};
use sl_envy_engine::model::Project;

#[derive(Deserialize, PartialEq)]
pub struct Flags {
    show_video: bool,
    show_audio: bool,
    show_lyrics: bool,
    show_images: bool,
    show_adjustments: bool,
    mute_video: bool,
    mute_audio: bool,
    lock_lyrics: bool,
}

impl Flags {
    fn read(p: &Project) -> Self {
        Self {
            show_video: p.show_video,
            show_audio: p.show_audio,
            show_lyrics: p.show_lyrics,
            show_images: p.show_images,
            show_adjustments: p.show_adjustments,
            mute_video: p.mute_video,
            mute_audio: p.mute_audio,
            lock_lyrics: p.lock_lyrics,
        }
    }

    fn commit(self, session: &mut Session) -> bool {
        if self == Self::read(&session.project) {
            return false;
        }
        let mut p = session.project.clone();
        p.show_video = self.show_video;
        p.show_audio = self.show_audio;
        p.show_lyrics = self.show_lyrics;
        p.show_images = self.show_images;
        p.show_adjustments = self.show_adjustments;
        p.mute_video = self.mute_video;
        p.mute_audio = self.mute_audio;
        p.lock_lyrics = self.lock_lyrics;
        session.adopt(p);
        true
    }
}

#[derive(Deserialize)]
pub struct Settings {
    session_id: u64,
    original: Flags,
    flags: Flags,
    original_heights: [f64; 2],
    heights: [f64; 2],
}

impl Settings {
    fn check(&self, session: &Session, prefs: &speech::Prefs) -> Result<(), String> {
        if self.session_id != session.id()
            || self.original != Flags::read(&session.project)
            || self.original_heights != [prefs.video_lane_height, prefs.audio_lane_height]
        {
            return Err(
                "Track settings changed. Reopen Tracks to use the current settings.".into(),
            );
        }
        Ok(())
    }
}

#[derive(Serialize)]
pub struct Applied {
    update: Update,
    prefs: speech::Prefs,
}

#[tauri::command]
pub fn apply_tracks(app: tauri::State<'_, App>, settings: Settings) -> Result<Applied, String> {
    with_same_session(&app, settings.session_id, |session| {
        let prefs = {
            let _guard = PREFERENCE_WRITES.lock().unwrap();
            let current = speech::prefs();
            settings.check(session, &current)?;
            if settings.heights == settings.original_heights {
                current
            } else {
                let mut changes = speech::PrefChanges::new();
                changes.insert("video_lane_height".into(), settings.heights[0].into());
                changes.insert("audio_lane_height".into(), settings.heights[1].into());
                speech::save(Some(changes))?.prefs
            }
        };
        if settings.flags.commit(session) {
            refresh_project(&app, session);
        }
        Ok(Applied {
            update: update(session),
            prefs,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Edit;

    #[test]
    fn flags_commit_together_and_skip_unchanged_values() {
        let mut session = Session::new_project();
        let original = Flags::read(&session.project);
        let mut draft = Flags::read(&session.project);
        draft.lock_lyrics = !original.lock_lyrics;
        draft.mute_video = !original.mute_video;
        draft.show_images = !original.show_images;
        assert!(draft.commit(&mut session));
        assert!(!Flags::read(&session.project).commit(&mut session));
        assert_eq!(session.revision(), 1);
        assert!(session.apply(Edit::Undo).unwrap());
        assert!(Flags::read(&session.project) == original);
        assert!(session.apply(Edit::Redo).unwrap());
        assert_ne!(session.project.lock_lyrics, original.lock_lyrics);
        assert_ne!(session.project.mute_video, original.mute_video);
        assert_ne!(session.project.show_images, original.show_images);
    }

    #[test]
    fn stale_lane_settings_cannot_overwrite_a_new_project_or_external_change() {
        let mut session = Session::new_project();
        let mut prefs = speech::Prefs::default();
        let draft = Settings {
            session_id: session.id(),
            original: Flags::read(&session.project),
            flags: Flags::read(&session.project),
            heights: [200.0, 60.0],
            original_heights: [prefs.video_lane_height, prefs.audio_lane_height],
        };
        assert!(draft.check(&session, &prefs).is_ok());
        assert!(draft.check(&Session::new_project(), &prefs).is_err());
        session.project.show_audio = !session.project.show_audio;
        assert!(draft.check(&session, &prefs).is_err());
        session.project.show_audio = !session.project.show_audio;
        prefs.video_lane_height += 1.0;
        assert!(draft.check(&session, &prefs).is_err());
    }
}
