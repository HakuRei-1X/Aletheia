//! Bounded in-memory proposals. Never overwrite an unrelated edit with a stale project.
use crate::edit::Session;
use sl_envy_engine::{
    assistant_context::{Change, Context},
    items::Item,
    model::Project,
    project_parts::{read_part, write_part, Part, PARTS},
    swarm::Step,
};
use std::collections::VecDeque;

const CAPACITY: usize = 16;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Base {
    pub session: u64,
    pub revision: u64,
}
impl From<&Session> for Base {
    fn from(s: &Session) -> Self {
        Self {
            session: s.id(),
            revision: s.revision(),
        }
    }
}

struct Section {
    part: Part,
    before: Vec<u8>,
    after: Option<Vec<u8>>,
}
pub struct Patch {
    sections: Vec<Section>,
}

impl Patch {
    pub fn between(before: &Project, after: &Project, steps: &[Step]) -> Result<Self, String> {
        use Part::*;
        let mut reads = Vec::new();
        for step in steps {
            use Step::*;
            match step {
                NeedBeats | BeatCut(_) | Impact(_, true) | NeonEdges { pulse: true, .. } => {
                    reads.extend([Audio, Beats, Clips])
                }
                Impact(..) | VelocityRamp(_) | Transcript { .. } | AssembleCut | Filler => {
                    reads.push(Clips)
                }
                Reframe { .. } => reads.extend([Clips, Part::Format, Effects]),
                MusicLyrics | FitMusic | DuckUnderDialogue => reads.extend([Clips, Audio]),
                CaptionsFromTranscript { .. } => reads.extend([Clips, Part::Format]),
                TextFx(_) => reads.extend([Lyrics, Looks]),
                _ => {}
            }
        }
        let mut sections = Vec::new();
        for part in PARTS {
            let (old, new) = (read_part(before, part), read_part(after, part));
            if old.is_empty() || new.is_empty() {
                return Err("Could not compare draft sections.".into());
            }
            if old != new {
                match part {
                    Lyrics => {
                        reads.extend([Lock, Looks, Style]);
                        if before
                            .lyrics
                            .iter()
                            .map(|l| (l.start, l.end))
                            .ne(after.lyrics.iter().map(|l| (l.start, l.end)))
                        {
                            reads.push(Clips);
                        }
                    }
                    Style => reads.push(Lock),
                    Ramps | Adjustments => reads.push(Clips),
                    Ducking => reads.extend([Clips, Audio]),
                    Beats => reads.push(Audio),
                    _ => {}
                }
                sections.push(Section {
                    part,
                    before: old,
                    after: Some(new),
                });
            }
        }
        if sections.is_empty() {
            return Err("This draft has no editable changes.".into());
        }
        for part in reads {
            if !sections.iter().any(|s| s.part == part) {
                sections.push(Section {
                    part,
                    before: read_part(before, part),
                    after: None,
                });
            }
        }
        Ok(Self { sections })
    }
    pub fn check(&self, live: &Project) -> Result<(), String> {
        for s in &self.sections {
            if read_part(live, s.part) != s.before {
                let label = match s.part {
                    Part::Style => "Caption style",
                    Part::Lock => "Lyrics lock",
                    Part::Looks => "Saved text looks",
                    Part::FrameRate => "Frame rate",
                    Part::Audio => "Audio mix",
                    Part::Clips => "Video clips",
                    Part::Lyrics => "Lyrics",
                    Part::Format => "Output size",
                    Part::Effects => "Video effects",
                    Part::Beats => "Beat markers",
                    Part::Ramps => "Speed ramps",
                    Part::Ducking => "Ducking",
                    Part::Adjustments => "Adjustments",
                    Part::Bars => "Cinematic bars",
                    Part::Motion => "Motion",
                    Part::Visibility => "Track visibility or mute",
                    Part::Images => "Overlays",
                    Part::Name => "Project name",
                };
                return Err(format!("{label} changed since this draft started. Your edits are safe. Ask for a new draft or undo that change."));
            }
        }
        Ok(())
    }
    fn merge(&self, live: &Project) -> Result<Project, String> {
        self.check(live)?;
        let mut next = live.clone();
        for s in &self.sections {
            if let Some(bytes) = &s.after {
                write_part(&mut next, s.part, bytes)?;
            }
        }
        next.assign_media_colors();
        Ok(next)
    }
}

#[derive(Default)]
pub struct Drafts {
    last_id: u32,
    entries: VecDeque<Draft>,
    offered: Option<Change>,
    kept: Option<Change>,
}
struct Draft {
    id: u32,
    session: u64,
    group: u32,
    patch: Patch,
    description: Change,
}

impl Drafts {
    pub fn clear(&mut self) {
        self.entries.clear();
        self.offered = None;
        self.kept = None;
    }
    pub fn context(&self, selection: Option<Item>) -> Context {
        Context {
            selection,
            offered: self.offered.clone(),
            kept: self.kept.clone(),
        }
    }
    pub fn next_group(&self) -> u32 {
        self.last_id + 1
    }
    pub fn store(
        &mut self,
        session: u64,
        group: u32,
        patch: Patch,
        title: &str,
        lines: &[String],
    ) -> u32 {
        self.last_id += 1;
        let id = self.last_id;
        let description = Change::new(id, title, lines);
        self.offered = Some(description.clone());
        self.entries.push_back(Draft {
            id,
            session,
            group,
            patch,
            description,
        });
        if self.entries.len() > CAPACITY {
            self.entries.pop_front();
        }
        id
    }
    pub fn kept(&mut self, id: u32) {
        if let Some(d) = self.entries.iter().find(|d| d.id == id) {
            let group = d.group;
            self.kept = Some(d.description.clone());
            self.entries.retain(|d| d.group != group);
            self.offered = self.entries.back().map(|d| d.description.clone());
        }
    }
    pub fn get(&self, s: &Session, id: u32) -> Result<Project, String> {
        self.entries
            .iter()
            .find(|d| d.id == id && d.session == s.id())
            .ok_or("That draft expired. Ask for a new draft.")?
            .patch
            .merge(&s.project)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_envy_engine::session::Edit;

    fn style(p: &Project) -> Patch {
        let mut after = p.clone();
        after.style.bold = !p.style.bold;
        Patch::between(p, &after, &[]).unwrap()
    }
    #[test]
    fn compatible_draft_survives_manual_edit_and_undo_only_reverts_keep() {
        let mut s = Session::new_project();
        let mut drafts = Drafts::default();
        let original = s.project.style.bold;
        let patch = style(&s.project);
        let mut audio = s.project.clone();
        audio.song_volume = 0.35;
        s.adopt(audio);
        patch.check(&s.project).unwrap();
        let id = drafts.store(s.id(), 1, patch, "Bold", &[]);
        let merged = drafts.get(&s, id).unwrap();
        assert_eq!(s.project.style.bold, original);
        assert_eq!(merged.song_volume, 0.35);
        assert_ne!(merged.style.bold, original);
        s.adopt(merged);
        drafts.kept(id);
        assert!(drafts.get(&s, id).is_err());
        assert!(s.apply(Edit::Undo).unwrap());
        assert_eq!(s.project.song_volume, 0.35);
        assert_eq!(s.project.style.bold, original);
        assert!(s.apply(Edit::Redo).unwrap());
        assert_eq!(s.project.song_volume, 0.35);
        assert_ne!(s.project.style.bold, original);
    }

    #[test]
    fn recheck_after_preview_reports_conflict_and_does_not_overwrite() {
        let mut s = Session::new_project();
        let mut drafts = Drafts::default();
        let id = drafts.store(s.id(), 1, style(&s.project), "Bold", &[]);
        assert!(drafts.get(&s, id).is_ok());
        s.project.lock_lyrics = true;
        assert!(drafts.get(&s, id).err().unwrap().contains("Lyrics lock"));
        s.project.lock_lyrics = false;
        s.project.style.size += 10.;
        assert!(drafts.get(&s, id).err().unwrap().contains("Caption style"));
        s.project.style.size -= 10.;
        assert!(drafts.get(&s, id).is_ok());
    }
    #[test]
    fn beat_dependencies_and_alternatives_are_checked() {
        let mut s = Session::new_project();
        let mut after = s.project.clone();
        after.video_effects.saturation = 0.;
        let patch = Patch::between(&s.project, &after, &[Step::NeedBeats]).unwrap();
        let mut drafts = Drafts::default();
        let first = drafts.store(s.id(), 1, patch, "Beat effect", &[]);
        let other = drafts.store(s.id(), 1, style(&s.project), "Alternative", &[]);
        let later = drafts.store(s.id(), 3, style(&s.project), "Later", &[]);
        s.project.song = Some("other.wav".into());
        assert!(drafts.get(&s, first).err().unwrap().contains("Audio mix"));
        assert!(drafts.get(&Session::new_project(), other).is_err());
        drafts.kept(other);
        assert!(drafts.get(&s, first).is_err());
        assert!(drafts.get(&s, later).is_ok());
        drafts.clear();
        assert!(drafts.get(&s, later).is_err());
        assert!(drafts.context(None).kept.is_none());
        assert!(drafts.store(s.id(), 4, style(&s.project), "Next", &[]) > later);
    }
}
