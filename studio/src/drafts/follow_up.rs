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
    Clip(usize),
    Track(usize),
    Song,
    Mix,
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
            Some(Part::Clips) if p.clips.len() == q.clips.len() => {
                let mut target = None;
                for (i, (a, b)) in p.clips.iter().zip(&q.clips).enumerate() {
                    if a.uid != b.uid
                        || a.path != b.path
                        || a.source_start != b.source_start
                        || a.source_end != b.source_end
                        || a.track != b.track
                        || a.timeline_start != b.timeline_start
                    {
                        return Self::Other;
                    }
                    if (a.speed, a.muted, a.fade_in, a.fade_out)
                        != (b.speed, b.muted, b.fade_in, b.fade_out)
                    {
                        if target.replace(i).is_some() {
                            return Self::Other;
                        }
                    }
                }
                target.map_or(Self::Other, Self::Clip)
            }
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
            Self::Clip(i) => format!("clip {}", i + 1),
            Self::Track(i) => format!("audio track {}", i + 1),
            Self::Song => "main song".into(),
            Self::Mix => "song and music tracks".into(),
            Self::Other => "project".into(),
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum FollowUp {
    UndoId(u32),
    UndoStep(u32, usize),
    UndoOrdinal(u32),
    UndoLast,
    Resize(bool),
    Gain(bool),
    Rate(bool),
    SetLevel(u16),
    SetRate(u16),
    Mute(bool),
    Another,
    InvalidLevel,
    Clarify,
}
impl FollowUp {
    pub fn parse(request: &str) -> Option<Self> {
        let lower = request
            .trim()
            .trim_end_matches(['.', '!', '?'])
            .to_lowercase();
        // These two palette commands always use editor history.
        if matches!(
            crate::celine::direct_command(&lower),
            "undo edit" | "redo edit"
        ) {
            return None;
        }
        let words: Vec<_> = lower.split_whitespace().collect();
        let terms = words.strip_prefix(&["please"]).unwrap_or(&words);
        let terms = terms.strip_suffix(&["please"]).unwrap_or(terms);
        let terms = terms
            .strip_prefix(&["can", "you"])
            .or_else(|| terms.strip_prefix(&["can", "u"]))
            .unwrap_or(terms);
        let terms = terms.strip_prefix(&["please"]).unwrap_or(terms);
        Some(match terms {
            ["make", "it" | "that", "quieter" | "softer"]
            | ["quieter"]
            | ["turn", "it", "down"] => Self::Gain(false),
            ["make", "it" | "that", "louder"] | ["louder"] | ["turn", "it", "up"] => {
                Self::Gain(true)
            }
            ["make", "it" | "that", "faster"] | ["faster"] | ["speed", "it", "up"] => {
                Self::Rate(true)
            }
            ["make", "it" | "that", "slower"] | ["slower"] | ["slow", "it", "down"] => {
                Self::Rate(false)
            }
            ["mute", "it" | "that"] => Self::Mute(true),
            ["unmute", "it" | "that"] => Self::Mute(false),
            ["set" | "change" | "make", "it" | "that", "to", n] | ["make", "it" | "that", n]
                if n.ends_with('%') || n.ends_with(['x', '×']) =>
            {
                if let Some(percent) = n.strip_suffix('%') {
                    percent
                        .parse::<u16>()
                        .ok()
                        .filter(|v| *v <= 200)
                        .map(Self::SetLevel)
                        .unwrap_or(Self::InvalidLevel)
                } else {
                    n.strip_suffix(['x', '×'])
                        .unwrap_or_default()
                        .parse::<f64>()
                        .ok()
                        .filter(|v| (0.25..=2.).contains(v))
                        .map(|v| Self::SetRate((v * 100.).round() as u16))
                        .unwrap_or(Self::InvalidLevel)
                }
            }
            ["undo" | "revert", "that" | "it"]
            | ["undo" | "revert", "the", "last", "draft" | "one"] => Self::UndoLast,
            ["undo" | "revert", "draft", n] | ["undo" | "revert", n] if n.starts_with('#') => {
                if let Some((id, step)) = n[1..].split_once('.') {
                    match (id.parse(), step.parse()) {
                        (Ok(id), Ok(step)) if step > 0 => Self::UndoStep(id, step),
                        _ => Self::Clarify,
                    }
                } else {
                    n[1..].parse().map(Self::UndoId).unwrap_or(Self::Clarify)
                }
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

    fn reverse_step(&self, checkpoint: u64, number: usize) -> Result<Self, String> {
        use Part::*;
        let index = number.checked_sub(1).ok_or("Step numbers start at one.")?;
        let selected = self
            .writes
            .get(index)
            .filter(|w| !w.is_empty())
            .ok_or("That step did not change the project. Choose a numbered edit.")?;
        // A step that reads another edited section cannot be detached safely.
        let coupled = |a: Part, b: Part| {
            let family = |part| match part {
                Clips => 1,
                Audio => 2,
                Lyrics | Style | Looks | Lock => 3,
                Format | Effects => 4,
                _ => 0,
            };
            family(a) == 0
                || family(b) == 0
                || family(a) == family(b)
                || matches!(
                    (a, b),
                    (Lyrics, Clips)
                        | (Clips, Lyrics)
                        | (Format, Clips)
                        | (Clips, Format)
                        | (Lyrics, Audio)
                        | (Audio, Lyrics)
                )
        };
        if self.writes.iter().enumerate().any(|(i, other)| {
            i != index
                && other
                    .iter()
                    .any(|b| selected.iter().any(|a| coupled(*a, *b)))
        }) {
            return Err(
                "Those steps affect linked sections. Undo the whole draft or describe a new edit."
                    .into(),
            );
        }
        let mut reverse = self.reverse(checkpoint);
        reverse
            .sections
            .retain(|s| s.after.is_none() || selected.contains(&s.part));
        if !reverse.sections.iter().any(|s| s.after.is_some()) {
            return Err("That step has no remaining change.".into());
        }
        Ok(reverse)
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
            writes: vec![],
            subject: Subject::Other,
        }
    }
}

fn revise(p: &mut Project, subject: Subject, action: &FollowUp) -> Result<String, String> {
    match (subject, action) {
        (
            Subject::Track(_) | Subject::Song | Subject::Mix,
            FollowUp::Gain(_) | FollowUp::SetLevel(_),
        ) => {
            let before = match subject {
                Subject::Track(i) => {
                    p.audio_tracks
                        .get(i)
                        .ok_or("That audio track is gone.")?
                        .volume
                }
                _ => p.song_volume,
            };
            let value = match action {
                FollowUp::SetLevel(n) => *n as f32 / 100.,
                FollowUp::Gain(true) => (before + 0.1).min(2.),
                _ => (before - 0.1).max(0.),
            };
            if value == before {
                return Err("That volume is already set.".into());
            }
            match subject {
                Subject::Track(i) => p.audio_tracks[i].volume = value,
                Subject::Song => p.song_volume = value,
                Subject::Mix => {
                    p.song_volume = value;
                    for t in &mut p.audio_tracks {
                        t.volume = value;
                    }
                }
                _ => unreachable!(),
            }
            Ok(format!(
                "{} volume from {:.0}% to {:.0}%",
                subject.label(),
                before * 100.,
                value * 100.
            ))
        }
        (Subject::Clip(i), FollowUp::Rate(_) | FollowUp::SetRate(_) | FollowUp::Mute(_)) => {
            let clip = p.clips.get_mut(i).ok_or("That clip is gone.")?;
            if let FollowUp::Mute(on) = action {
                if !clip.has_audio {
                    return Err("This clip has no audio.".into());
                }
                if clip.muted == *on {
                    return Err("The clip already has that mute setting.".into());
                }
                clip.muted = *on;
                return Ok(format!(
                    "{} clip {}",
                    if *on { "Mute" } else { "Unmute" },
                    i + 1
                ));
            }
            let old = clip.effective_speed();
            let speed = match action {
                FollowUp::SetRate(n) => *n as f64 / 100.,
                FollowUp::Rate(true) => (old * 1.25).min(2.),
                _ => (old / 1.25).max(0.25),
            };
            if (speed - old).abs() < 1e-8 {
                return Err("That speed is already set.".into());
            }
            clip.speed = speed;
            if clip.fade_in.max(clip.fade_out) > clip.duration() / 2. {
                return Err("That speed would leave too little time for the clip fades. Shorten the fades first.".into());
            }
            Ok(format!(
                "Clip {} speed from {old:.2}× to {speed:.2}×",
                i + 1
            ))
        }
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
        _ => {
            Err("Which item should I change? Name the clip, track, caption, or video look.".into())
        }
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
            FollowUp::InvalidLevel => {
                return Err("Use 0–200% for volume or 0.25×–2× for clip speed.".into())
            }
            FollowUp::Clarify => {
                return Err("Which kept draft? Use its number, for example “undo #2”.".into())
            }
            FollowUp::UndoStep(id, number) => {
                let kept = self
                    .history
                    .iter()
                    .find(|k| k.draft.id == id && k.draft.session == s.id())
                    .ok_or("Choose a numbered step from a kept draft.")?;
                let patch = kept.draft.patch.reverse_step(kept.checkpoint, number)?;
                patch.check_origin(s)?;
                patch.check(&s.project)?;
                let parts = patch
                    .sections
                    .iter()
                    .filter(|s| s.after.is_some())
                    .map(|s| format!("{:?}", s.part))
                    .collect::<Vec<_>>()
                    .join(", ");
                let title = format!("Undo #{id}.{number}");
                (
                    patch,
                    self.next_group(),
                    title,
                    vec![format!("Restore {parts} and keep the other edits.")],
                )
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
            FollowUp::Gain(_)
            | FollowUp::Rate(_)
            | FollowUp::SetLevel(_)
            | FollowUp::SetRate(_)
            | FollowUp::Mute(_)
            | FollowUp::Resize(_)
            | FollowUp::Another => {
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
                patch.subject = d.patch.subject;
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
                let mut lines = if group == d.group
                    && !matches!(action, FollowUp::Gain(_) | FollowUp::SetLevel(_))
                {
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
                step_numbers: vec![],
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
    fn step_reversal_preserves_a_later_change_and_checks_overlap() {
        let mut s = Session::new_project();
        let mut d = Drafts::default();
        let mut after = s.project.clone();
        after.style.size = 75.;
        after.song_volume = 0.4;
        let original = s.project.song_volume;
        let mut p = Patch::between(&s.project, &after, &[]).unwrap();
        p.writes = vec![vec![Part::Style], vec![Part::Audio], vec![]];
        assert!(p.reverse_step(1, 3).is_err());
        assert!(p.reverse_step(1, 0).is_err());
        p.writes.push(vec![Part::Audio]);
        assert!(p.reverse_step(1, 2).is_err());
        p.writes.pop();
        let id = d.store(s.id(), 1, p, "Two edits", &[]);
        keep(&mut d, &mut s, id);
        let mut manual = s.project.clone();
        manual.style.size = 86.;
        s.adopt(manual);
        assert!(ask(&mut d, &s, "undo #1.1").is_err());
        let undo = ask(&mut d, &s, "undo #1.2").unwrap();
        keep(&mut d, &mut s, undo);
        assert_eq!(s.project.style.size, 86.);
        assert_eq!(s.project.song_volume, original);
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
    fn relative_track_edits_keep_the_original_target() {
        use sl_envy_engine::{assistant_context::Targets, model::AudioTrack};
        let mut s = Session::new_project();
        let mut d = Drafts::default();
        let mut p = s.project.clone();
        p.audio_tracks = vec![
            AudioTrack::default(),
            AudioTrack {
                volume: 0.5,
                ..Default::default()
            },
        ];
        p.song_volume = 0.8;
        s.adopt(p);
        let target = Targets {
            track: Some(1),
            ..Default::default()
        };
        let mut steps = [Step::MusicVolume(0.6)];
        target
            .relative_volume("make selected track quieter", &s.project, &mut steps)
            .unwrap();
        assert_eq!(steps[0], Step::MusicVolume(0.3));
        let mut q = s.project.clone();
        q.audio_tracks[1].volume = 0.3;
        let patch = Patch::between(&s.project, &q, &steps)
            .unwrap()
            .with_targets(&steps, target);
        d.store(s.id(), 1, patch, "Music", &[]);
        let quieter = ask(&mut d, &s, "make it quieter").unwrap();
        let proposed = d.get(&s, quieter).unwrap();
        assert!((proposed.audio_tracks[1].volume - 0.2).abs() < 0.0001);
        assert_eq!(
            proposed.audio_tracks[0].volume,
            s.project.audio_tracks[0].volume
        );
        assert_eq!(proposed.song_volume, 0.8);
        keep(&mut d, &mut s, quieter);
        let fixed = ask(&mut d, &s, "set it to 55%").unwrap();
        assert_eq!(d.get(&s, fixed).unwrap().audio_tracks[1].volume, 0.55);
        assert!(ask(&mut d, &s, "set it to 300%").is_err());
        assert!(ask(&mut d, &s, "make it faster").is_err());
        s.history.saved();
    }

    #[test]
    fn clip_variation_keeps_neighbors_and_rejects_conflicts() {
        let mut s = Session::new_project();
        let mut d = Drafts::default();
        let mut p = s.project.clone();
        p.clips = serde_json::from_value(serde_json::json!(
            ([1, 2].map(|uid| serde_json::json!({
                "uid":uid,"path":"take.mp4","name":"Take","source_start":0.0,"source_end":6.0,
                "fps":30.0,"width":640,"height":360,"has_audio":true
            })))
        ))
        .unwrap();
        s.adopt(p);
        offer(&mut d, &s, |q| q.clips[1].muted = true);
        let id = ask(&mut d, &s, "make it faster").unwrap();
        let preview = d.get(&s, id).unwrap();
        assert_eq!(preview.clips[0].speed, 1.);
        assert_eq!(preview.clips[1].speed, 1.25);
        assert!(preview.clips[1].muted);
        keep(&mut d, &mut s, id);
        let id = ask(&mut d, &s, "set it to 1.5x").unwrap();
        assert_eq!(d.get(&s, id).unwrap().clips[1].duration(), 4.);
        s.project.clips.swap(0, 1);
        assert!(d.get(&s, id).is_err());
        assert!(ask(&mut d, &s, "slow it down").is_err());
        assert!(FollowUp::parse("don't make it faster").is_none());
        s.history.saved();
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
        assert!(FollowUp::parse("please undo edit").is_none());
        assert!(FollowUp::parse("don't make it bigger").is_none());
        s.history.saved();
    }
}
