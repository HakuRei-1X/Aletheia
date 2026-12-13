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

mod follow_up;
pub use follow_up::FollowUp;
use follow_up::{Kept, Subject};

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
    subject: Subject,
    requires: Option<u64>,
    writes: Vec<Vec<Part>>,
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
        let subject = Subject::infer(before, after, &sections);
        Ok(Self {
            sections,
            subject,
            requires: None,
            writes: vec![],
        })
    }
    pub fn depending_on(mut self, project: &Project, parts: &[Part]) -> Self {
        for &part in parts {
            if !self.sections.iter().any(|s| s.part == part) {
                self.sections.push(Section {
                    part,
                    before: read_part(project, part),
                    after: None,
                });
            }
        }
        self
    }
    pub fn with_targets(
        mut self,
        steps: &[Step],
        targets: sl_envy_engine::assistant_context::Targets,
    ) -> Self {
        if steps
            .iter()
            .any(|step| matches!(step, Step::MusicVolume(_)))
            && self
                .sections
                .iter()
                .filter(|part| part.after.is_some())
                .all(|part| part.part == Part::Audio)
            && steps
                .iter()
                .all(|step| matches!(step, Step::MusicVolume(_) | Step::Review | Step::NeedMedia))
        {
            self.subject = if let Some(i) = targets.track {
                Subject::Track(i)
            } else if targets.main_song {
                Subject::Song
            } else {
                Subject::Mix
            };
        }
        self
    }
    pub fn traced(mut self, writes: Vec<Vec<Part>>) -> Self {
        self.writes = writes;
        self
    }
    pub fn step_numbers(&self) -> Vec<usize> {
        self.writes
            .iter()
            .enumerate()
            .filter_map(|(i, w)| (!w.is_empty()).then_some(i + 1))
            .collect()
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
    history: VecDeque<Kept>,
    kept_count: u32,
    focus: Option<u32>,
    ambiguous: Option<u32>,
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
        self.history.clear();
        self.kept_count = 0;
        self.focus = None;
        self.ambiguous = None;
    }
    pub fn context(&self, selection: Option<Item>, s: &Session) -> Context {
        Context {
            selection,
            offered: self.offered.clone(),
            kept: self
                .history
                .back()
                .filter(|k| s.history.contains_checkpoint(k.checkpoint))
                .map(|k| k.draft.description.clone()),
        }
    }
    pub fn mark_choices(&mut self, group: u32) {
        self.ambiguous = Some(group);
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
        self.focus = Some(id);
        let mut description = Change::new(id, title, lines);
        description.step_ids = patch
            .step_numbers()
            .into_iter()
            .map(|n| format!("{id}.{n}"))
            .collect();
        description.target = patch.subject.label();
        description.sections = patch
            .sections
            .iter()
            .filter(|s| s.after.is_some())
            .take(5)
            .map(|s| format!("{:?}", s.part))
            .collect();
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
    pub fn kept(&mut self, id: u32, checkpoint: u64) {
        if let Some(index) = self.entries.iter().position(|d| d.id == id) {
            let draft = self.entries.remove(index).unwrap();
            let group = draft.group;
            self.focus = Some(id);
            self.kept_count += 1;
            self.history.push_back(Kept {
                draft,
                checkpoint,
                ordinal: self.kept_count,
            });
            if self.history.len() > CAPACITY {
                self.history.pop_front();
            }
            self.entries.retain(|d| d.group != group);
            self.offered = self.entries.back().map(|d| d.description.clone());
        }
    }
    pub fn get(&self, s: &Session, id: u32) -> Result<Project, String> {
        let patch = &self
            .entries
            .iter()
            .find(|d| d.id == id && d.session == s.id())
            .ok_or("That draft expired. Ask for a new draft.")?
            .patch;
        patch.check_origin(s)?;
        patch.merge(&s.project)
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
        drafts.kept(id, s.history.checkpoint());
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
        drafts.kept(other, s.history.checkpoint());
        assert!(drafts.get(&s, first).is_err());
        assert!(drafts.get(&s, later).is_ok());
        drafts.clear();
        assert!(drafts.get(&s, later).is_err());
        assert!(drafts.context(None, &s).kept.is_none());
        assert!(drafts.store(s.id(), 4, style(&s.project), "Next", &[]) > later);
    }
}
