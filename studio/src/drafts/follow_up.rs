//! Explicit references to recent proposals. No chat transcript parsing or
//! model-supplied IDs are trusted to select live edits.
use super::*;
use crate::celine::{Answer, DraftView};
use sl_envy_engine::{effects::LOOKS, safety};

pub(super) struct Kept {
    pub(super) draft: Draft,
    pub(super) checkpoint: u64,
    pub(super) ordinal: u32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Subject {
    Captions,
    Line(usize),
    Grade,
    Other,
}

impl Subject {
    pub(super) fn infer(p: &Project, q: &Project, sections: &[Section]) -> Self {
        let mut writes = sections.iter().filter(|s| s.after.is_some());
        let first = writes.next().map(|s| s.part);
        if writes.next().is_some() {
            return Self::Other;
        }
        match first {
            Some(Part::Style) => Self::Captions,
            Some(Part::Effects) => Self::Grade,
            Some(Part::Lyrics) if p.lyrics.len() == q.lyrics.len() => {
                let mut changed = p
                    .lyrics
                    .iter()
                    .zip(&q.lyrics)
                    .enumerate()
                    .filter(|(_, (a, b))| serde_json::to_vec(a).ok() != serde_json::to_vec(b).ok());
                if let Some((i, (a, b))) = changed.next() {
                    if changed.next().is_none()
                        && (a.start, a.end, &a.text) == (b.start, b.end, &b.text)
                    {
                        return Self::Line(i);
                    }
                }
                Self::Other
            }
            _ => Self::Other,
        }
    }
    pub(super) fn label(self) -> String {
        match self {
            Self::Line(i) => format!("caption {}", i + 1),
            Self::Captions => "caption style".into(),
            Self::Grade => "video effects".into(),
            Self::Other => "project".into(),
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum FollowUp {
    UndoId(u32),
    UndoOrdinal(u32),
    UndoLast,
    Resize(bool),
    Another,
    Clarify,
}
impl FollowUp {
    pub fn parse(request: &str) -> Option<Self> {
        let lower = request.trim().trim_end_matches(['.', '!']).to_lowercase();
        let words: Vec<_> = lower.split_whitespace().collect();
        let terms = words.strip_prefix(&["please"]).unwrap_or(&words);
        let terms = terms.strip_suffix(&["please"]).unwrap_or(terms);
        Some(match terms {
            ["undo" | "revert", "that" | "it"]
            | ["undo" | "revert", "the", "last", "draft" | "one"] => Self::UndoLast,
            ["undo" | "revert", "draft", n] | ["undo" | "revert", n] if n.starts_with('#') => {
                n[1..].parse().map(Self::UndoId).unwrap_or(Self::Clarify)
            }
            ["undo" | "revert", "draft", n] => n.parse().map(Self::UndoId).unwrap_or(Self::Clarify),
            ["undo" | "revert", "the", n, "one" | "edit" | "draft"]
            | ["undo" | "revert", n, "one" | "edit" | "draft"] => {
                let ordinal = [
                    "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth",
                    "ninth", "tenth",
                ]
                .iter()
                .position(|v| v == n)
                .map(|i| i as u32 + 1);
                ordinal.map(Self::UndoOrdinal).unwrap_or(Self::Clarify)
            }
            ["make", "it" | "that", "bigger" | "larger"] | ["bigger" | "larger"] => {
                Self::Resize(true)
            }
            ["make", "it" | "that", "smaller"] | ["smaller"] => Self::Resize(false),
            ["try" | "show", "another"]
            | ["try" | "show", "another", "one" | "look" | "version"] => Self::Another,
            ["undo" | "revert", _, ..] if !lower.ends_with('?') => Self::Clarify,
            _ => return None,
        })
    }
}

impl Patch {
    pub(super) fn check_origin(&self, s: &Session) -> Result<(), String> {
        if self
            .requires
            .is_some_and(|id| !s.history.contains_checkpoint(id))
        {
            return Err(
                "That kept edit is no longer in the active history. Nothing changed.".into(),
            );
        }
        Ok(())
    }

    fn reverse(&self, checkpoint: u64) -> Self {
        let sections = self
            .sections
            .iter()
            .map(|section| {
                let (before, after) = match &section.after {
                    Some(after) => (after.clone(), Some(section.before.clone())),
                    None => (section.before.clone(), None),
                };
                Section {
                    before,
                    after,
                    part: section.part,
                }
            })
            .collect();
        Self {
            sections,
            requires: Some(checkpoint),
            subject: Subject::Other,
        }
    }
}

fn revise(p: &mut Project, subject: Subject, action: &FollowUp) -> Result<String, String> {
    match (subject, action) {
        (Subject::Captions | Subject::Line(_), FollowUp::Resize(up)) => {
            if p.lock_lyrics {
                return Err("Unlock Lyrics to resize the captions.".into());
            }
            let before = match subject {
                Subject::Line(i) => p.lyric_style(p.lyrics.get(i).ok_or("That caption is gone.")?),
                _ => p.style.clone(),
            };
            let mut after = before.clone();
            after.size = (before.size * if *up { 1.2 } else { 1. / 1.2 })
                .round()
                .clamp(6., 320.);
            if after.size == before.size || (after.size > before.size) != *up {
                return Err("That size is already at the limit.".into());
            }
            if let Subject::Line(i) = subject {
                p.lyrics[i].look_overrides.update_from_edit(&before, &after);
            } else {
                p.style.size = after.size;
            }
            Ok(format!(
                "{} from {:.0} to {:.0} px",
                subject.label(),
                before.size,
                after.size
            ))
        }
        (Subject::Grade, FollowUp::Another) => {
            let current = p.video_effects.current_look();
            let index = current
                .and_then(|name| LOOKS.iter().position(|s| *s == name))
                .map_or(0, |i| (i + 1) % LOOKS.len());
            p.video_effects.apply_look(LOOKS[index]);
            Ok(format!("Try the {} video look", LOOKS[index]))
        }
        (Subject::Captions, FollowUp::Another) => {
            if p.lock_lyrics {
                return Err("Unlock Lyrics to change the caption style.".into());
            }
            let name = if p.style.fx.fill == "gradient" {
                "Chrome"
            } else {
                "Gradient"
            };
            p.style.apply_text_fx(name);
            Ok(format!("Try the {name} caption style"))
        }
        _ => Err(
            "Which part should I change? Name the captions, a specific line, or the video look."
                .into(),
        ),
    }
}

impl Drafts {
    pub fn follow(
        &mut self,
        s: &Session,
        action: FollowUp,
        request: &str,
    ) -> Result<Answer, String> {
        if let Some(concern) = safety::screen_request(request) {
            return Err(concern.message().into());
        }
        if self.focus.is_none() {
            let question = sl_envy_engine::assistant::clarify_target(request)
                .unwrap_or("Which draft do you mean? Give its # number or describe the edit.");
            return Ok(Answer {
                reply: question.into(),
                drafts: vec![],
                action: None,
                spotlight: None,
                seek: None,
                matches: vec![],
            });
        }
        let (patch, group, title, lines) = match action {
            FollowUp::Clarify => {
                return Err("Which kept draft? Use its number, for example “undo #2”.".into())
            }
            FollowUp::UndoId(_) | FollowUp::UndoOrdinal(_) | FollowUp::UndoLast => {
                let k=self.history.iter().find(|k|match action {
                    FollowUp::UndoId(id)=>k.draft.id==id,
                    FollowUp::UndoOrdinal(n)=>k.ordinal==n,
                    FollowUp::UndoLast=>Some(k.draft.id)==self.focus,
                    _=>false
                }).ok_or("I couldn't identify a kept draft. Use its # number. No timeline edit was undone.")?;
                let d = &k.draft;
                if d.session != s.id() {
                    return Err("That draft belongs to a different project.".into());
                }
                let patch = d.patch.reverse(k.checkpoint);
                patch.check_origin(s)?;
                patch.check(&s.project)?;
                let title = format!("Undo #{} · {}", d.id, d.description.title);
                let lines=vec![format!("Restore the affected sections of kept edit {}. Other sections stay as they are.",k.ordinal)];
                (patch, self.next_group(), title, lines)
            }
            FollowUp::Resize(_) | FollowUp::Another => {
                let id = self
                    .focus
                    .ok_or("Which draft do you mean? Ask for a caption or video look first.")?;
                let (d, mut next, group, requires) =
                    if let Some(d) = self.entries.iter().find(|d| d.id == id) {
                        if self
                            .entries
                            .iter()
                            .filter(|other| other.group == d.group)
                            .count()
                            > 1
                            && self.ambiguous == Some(d.group)
                        {
                            return Err("Keep the version you want to revise first.".into());
                        }
                        (d, self.get(s, id)?, d.group, d.patch.requires)
                    } else {
                        let k = self
                            .history
                            .iter()
                            .find(|k| k.draft.id == id && k.draft.session == s.id())
                            .ok_or("That draft expired. Ask for it again.")?;
                        let reverse = k.draft.patch.reverse(k.checkpoint);
                        reverse.check_origin(s)?;
                        reverse.check(&s.project)?;
                        (
                            &k.draft,
                            s.project.clone(),
                            self.next_group(),
                            Some(k.checkpoint),
                        )
                    };
                let line = revise(&mut next, d.patch.subject, &action)?;
                let mut patch = Patch::between(&s.project, &next, &[])?;
                patch.requires = requires;
                // A refinement of an unkept proposal still needs its source dependencies.
                for dep in &d.patch.sections {
                    if dep.after.is_none() && !patch.sections.iter().any(|x| x.part == dep.part) {
                        patch.sections.push(Section {
                            part: dep.part,
                            before: dep.before.clone(),
                            after: None,
                        });
                    }
                }
                let mut lines = if group == d.group {
                    d.description.lines.clone()
                } else {
                    vec![]
                };
                lines.push(line);
                (patch, group, format!("Variation of #{id}"), lines)
            }
        };
        if let Some(concern) = std::iter::once(&title)
            .chain(&lines)
            .find_map(|s| safety::screen_output(s))
        {
            return Err(concern.message().into());
        }
        let id = self.store(s.id(), group, patch, &title, &lines);
        Ok(Answer {
            reply: "Built-in follow-up · Preview the draft before keeping it.".into(),
            drafts: vec![DraftView {
                id,
                group,
                title,
                lines,
                review: vec![],
            }],
            action: None,
            spotlight: None,
            seek: None,
            matches: vec![],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_envy_engine::session::Edit;
    fn offer(d: &mut Drafts, s: &Session, edit: impl FnOnce(&mut Project)) -> u32 {
        let mut p = s.project.clone();
        edit(&mut p);
        let patch = Patch::between(&s.project, &p, &[]).unwrap();
        d.store(s.id(), d.next_group(), patch, "Example", &[])
    }
    fn keep(d: &mut Drafts, s: &mut Session, id: u32) {
        s.adopt(d.get(s, id).unwrap());
        d.kept(id, s.history.checkpoint());
    }
    fn ask(d: &mut Drafts, s: &Session, t: &str) -> Result<u32, String> {
        Ok(d.follow(s, FollowUp::parse(t).unwrap(), t)?.drafts[0].id)
    }

    #[test]
    fn undo_second_kept_edit_is_a_draft_and_preserves_other_changes() {
        let mut s = Session::new_project();
        let mut d = Drafts::default();
        let original = s.project.song_volume;
        offer(&mut d, &s, |p| p.style.size = 51.);
        let first = offer(&mut d, &s, |p| p.style.size = 72.);
        keep(&mut d, &mut s, first);
        let second = offer(&mut d, &s, |p| p.song_volume = 0.35);
        keep(&mut d, &mut s, second);
        let third = offer(&mut d, &s, |p| p.video_effects.contrast = 120.);
        keep(&mut d, &mut s, third);
        let mut manual = s.project.clone();
        manual.name = "My rename".into();
        s.adopt(manual);
        let reverse = ask(&mut d, &s, "undo the second one").unwrap();
        assert_eq!(s.project.song_volume, 0.35);
        keep(&mut d, &mut s, reverse);
        assert_eq!(s.project.song_volume, original);
        assert_eq!(s.project.name, "My rename");
        assert_eq!(s.project.style.size, 72.);
        assert_eq!(s.project.video_effects.contrast, 120.);
        assert!(s.apply(Edit::Undo).unwrap());
        assert_eq!(s.project.song_volume, 0.35);
        s.history.saved();
    }

    #[test]
    fn recreate_manual_edit_does_not_restore_undo_authority() {
        let mut s = Session::new_project();
        let mut d = Drafts::default();
        let id = offer(&mut d, &s, |p| p.song_volume = 0.37);
        keep(&mut d, &mut s, id);
        let reverse = ask(&mut d, &s, "undo #1").unwrap();
        let original = s.project.clone();
        s.apply(Edit::Undo).unwrap();
        s.adopt(original);
        assert!(d.get(&s, reverse).is_err());
        assert!(ask(&mut d, &s, "undo #1").is_err());
        s.history.saved();
    }

    #[test]
    fn missing_context_asks_instead_of_undoing_the_timeline() {
        let s = Session::new_project();
        let mut d = Drafts::default();
        for request in [
            "make it bigger",
            "try another",
            "undo the second one",
            "undo that",
        ] {
            let answer = d
                .follow(&s, FollowUp::parse(request).unwrap(), request)
                .unwrap();
            assert!(answer.reply.contains('?'));
            assert!(answer.action.is_none() && answer.drafts.is_empty());
        }
    }

    #[test]
    fn variations_chain_without_mutating_the_project() {
        let mut s = Session::new_project();
        let mut d = Drafts::default();
        let first = offer(&mut d, &s, |p| p.style.size = 75.);
        let larger = ask(&mut d, &s, "make it bigger").unwrap();
        assert_eq!(d.get(&s, larger).unwrap().style.size, 90.);
        let other = ask(&mut d, &s, "try another").unwrap();
        keep(&mut d, &mut s, other);
        assert_eq!(s.project.style.size, 90.);
        assert_eq!(s.project.style.fx.fill, "gradient");
        assert!(d.get(&s, first).is_err());
        assert!(d.get(&s, larger).is_err());
        assert!(FollowUp::parse("undo").is_none());
        assert!(FollowUp::parse("don't make it bigger").is_none());
        s.history.saved();
    }
}
