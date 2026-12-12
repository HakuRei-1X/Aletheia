//! Projects prepared by Céline, with IDs tied to the session and edit revision.
use crate::edit::Session;
use sl_envy_engine::{assistant_context::{Change,Context},items::Item};
use sl_envy_engine::model::Project;
use std::collections::VecDeque;

const CAPACITY: usize = 16;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Base {
    pub session: u64,
    pub revision: u64,
}

impl From<&Session> for Base {
    fn from(session: &Session) -> Self {
        Self { session: session.id(), revision: session.revision() }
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
    base: Base,
    project: Project,
    description: Option<Change>,
}

impl Drafts {
    pub fn clear(&mut self) { self.entries.clear(); self.offered=None; self.kept=None; }

    pub fn context(&self,selection:Option<Item>)->Context{
        Context{selection,offered:self.offered.clone(),kept:self.kept.clone()}
    }
    pub fn describe(&mut self,id:u32,title:&str,lines:&[String]){
        let change=Change::new(id,title,lines);
        if let Some(d)=self.entries.iter_mut().find(|d|d.id==id){d.description=Some(change.clone());}
        self.offered=Some(change);
    }
    pub fn kept(&mut self,id:u32){
        self.kept=self.entries.iter().find(|d|d.id==id).and_then(|d|d.description.clone());
        if self.offered.as_ref().is_some_and(|c|c.id==id){self.offered=None;}
    }

    pub fn store(&mut self, base: Base, project: Project) -> u32 {
        self.entries.retain(|draft| draft.base == base);
        self.last_id += 1;
        self.entries.push_back(Draft { id: self.last_id, base, project, description:None });
        if self.entries.len() > CAPACITY { self.entries.pop_front(); }
        self.last_id
    }

    pub fn get(&self, base: Base, id: u32) -> Result<&Project, String> {
        let draft = self.entries.iter().find(|draft| draft.id == id).ok_or("That draft is gone. Ask again.")?;
        if draft.base != base { return Err("The project changed since I made that draft. Ask me again.".into()); }
        Ok(&draft.project)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_turns_cannot_replace_an_earlier_draft_by_position() {
        let session = Session::new_project();
        let base = Base::from(&session);
        let mut drafts = Drafts::default();
        let first = drafts.store(base, Project { name: "One".into(), ..Project::default() });
        let second = drafts.store(base, Project { name: "Two".into(), ..Project::default() });
        assert_ne!(first, second);
        assert_eq!(drafts.get(base, first).unwrap().name, "One");
        assert_eq!(drafts.get(base, second).unwrap().name, "Two");
        assert!(drafts.get(Base { revision: base.revision + 1, ..base }, first).is_err());
        drafts.clear();
        assert!(drafts.get(base, second).is_err());
        let third = drafts.store(base, Project::default());
        assert!(third > second);
    }
}
