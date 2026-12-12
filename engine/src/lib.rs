//! The Sl-Envy engine: everything that is not drawing the editor. The egui app
//! uses it today and a Tauri app can use it the same way.
pub mod assistant;
pub mod assistant_context;
pub mod project_parts;
#[cfg(feature = "audio")]
pub mod audio;
pub mod beats;
pub mod celine_review;
pub mod clip_edit;
pub mod color;
pub mod effects;
pub mod encoding;
pub mod export;
pub mod feature_help;
pub mod filmstrip;
pub mod fonts;
pub mod gameplay_matte;
pub mod import;
pub mod inspect;
pub mod items;
pub mod keyframe;
pub mod lyric_check;
pub mod lyric_selection;
pub mod legacy;
pub mod media;
pub mod model;
pub mod preview;
#[cfg(windows)]
pub mod process_job;
pub mod render;
pub mod safety;
pub mod session;
pub mod motion_look;
pub mod text_look;
pub mod text_presets;
pub mod video_look;
pub mod slow;
pub mod speech;
#[cfg(windows)]
pub mod source_preview;
pub mod srt;
pub mod transcribe;
pub mod storage;
pub mod reflow;
pub mod swarm;
pub mod worker_plan;
pub mod waveform;
