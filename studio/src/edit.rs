//! What the page gets back after a change. The editing itself is the engine's
//! session, which uses the same math as the egui editor.
use crate::view::ProjectView;
use serde::Serialize;
pub use sl_envy_engine::session::{DragRequest, DragResult, Edit, Session};

#[derive(Serialize)]
pub struct Update {
    pub project: ProjectView,
    pub session_id: u64,
    pub revision: u64,
    pub can_undo: bool,
    pub can_redo: bool,
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legacy_report: Option<LegacyReport>,
}

#[derive(Serialize)]
pub struct LegacyReport {
    pub archive: String,
    pub notices: Vec<String>,
    pub media_directory: Option<String>,
    pub clips: usize,
    pub captions: usize,
}

pub fn update(session: &Session) -> Update {
    Update {
        project: ProjectView::new(&session.project, session.path.as_deref()),
        session_id: session.id(),
        revision: session.revision(),
        can_undo: session.history.can_undo(),
        can_redo: session.history.can_redo(),
        status: session.history.save_status(session.path.is_some()),
        legacy_report: None,
    }
}
