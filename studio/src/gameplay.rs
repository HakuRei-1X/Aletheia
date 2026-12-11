use super::{refresh_project, update, with_same_session, with_session, App, Update};
use serde::Serialize;
use sl_envy_engine::gameplay_matte::{self, Sampling, Subject};
use std::sync::{Arc, Mutex, atomic::{AtomicBool, AtomicUsize, Ordering}};
use tauri::State;

#[derive(Default)]
pub struct Job(Mutex<Option<Arc<Activity>>>);

struct Activity {
    frames: usize,
    analyzed: Arc<AtomicUsize>,
    cancelled: AtomicBool,
}

struct Run<'a> {
    job: &'a Job,
    activity: Arc<Activity>,
}

#[derive(Serialize)]
pub struct Progress {
    frames: usize,
    analyzed: usize,
    cancelled: bool,
}

impl Job {
    fn begin(&self, frames: usize) -> Result<Run<'_>, String> {
        let mut active = self.0.lock().unwrap();
        if active.is_some() { return Err("Foreground analysis is already running.".into()); }
        let activity = Arc::new(Activity { frames, analyzed: Default::default(), cancelled: Default::default() });
        *active = Some(Arc::clone(&activity));
        Ok(Run { job: self, activity })
    }

    pub fn cancel(&self) {
        if let Some(activity) = self.0.lock().unwrap().as_ref() {
            activity.cancelled.store(true, Ordering::Release);
        }
    }

    fn progress(&self) -> Option<Progress> {
        let active = self.0.lock().unwrap();
        let activity = active.as_ref()?;
        Some(Progress {
            frames: activity.frames,
            analyzed: activity.analyzed.load(Ordering::Acquire).min(activity.frames),
            cancelled: activity.cancelled.load(Ordering::Acquire),
        })
    }
}

impl Run<'_> {
    fn cancelled(&self) -> bool { self.activity.cancelled.load(Ordering::Acquire) }

    fn finish<T>(&self, install: impl FnOnce() -> Result<T, String>) -> Result<Option<T>, String> {
        // Cancel and installation share this lock. The caller holds the session
        // so a concurrent edit cannot change the clip during installation.
        let _active = self.job.0.lock().unwrap();
        if self.cancelled() { return Ok(None); }
        install().map(Some)
    }
}

impl Drop for Run<'_> {
    fn drop(&mut self) {
        self.activity.cancelled.store(true, Ordering::Release);
        self.job.0.lock().unwrap().take();
    }
}

#[tauri::command]
pub async fn generate_gameplay_mask(app: State<'_, App>, clip: usize, subject: Subject, full_rate: bool) -> Result<Option<Update>, String> {
    let (id, revision, source, sampling, run) = with_session(&app, |session| {
        let source = session.project.clips.get(clip).ok_or("That clip is gone.")?;
        let sampling = Sampling::for_clip(source, full_rate)?;
        let run = app.gameplay_mask.begin(sampling.frames)?;
        Ok((session.id(), session.revision(), source.clone(), sampling, run))
    })?;
    let activity = Arc::clone(&run.activity);
    let result = tauri::async_runtime::spawn_blocking(move || {
        let dir = gameplay_matte::runtime_dir()?;
        gameplay_matte::analyze(&source, sampling, &dir, subject, &activity.cancelled, Arc::clone(&activity.analyzed))
    }).await.map_err(|error| error.to_string())?;
    if run.cancelled() { return Ok(None); }
    with_same_session(&app, id, |session| run.finish(|| {
        if session.revision() != revision {
            return Err("The project was edited during foreground analysis. Analyze the clip again to use the new edit.".into());
        }
        let mut project = session.project.clone();
        result?.install(project.clips.get_mut(clip).ok_or("That clip is gone.")?)?;
        session.adopt(project);
        refresh_project(&app, session);
        Ok(update(session))
    }))
}

#[tauri::command]
pub fn gameplay_mask_progress(app: State<'_, App>) -> Option<Progress> { app.gameplay_mask.progress() }

#[tauri::command]
pub fn cancel_gameplay_mask(app: State<'_, App>) { app.gameplay_mask.cancel(); }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelling_keeps_the_worker_reserved_until_cleanup_and_prevents_installation() {
        let job = Job::default();
        let run = job.begin(10).unwrap();
        run.activity.analyzed.store(4, Ordering::Release);
        let progress = job.progress().unwrap();
        assert_eq!((progress.analyzed, progress.frames), (4, 10));
        job.cancel();
        assert!(job.progress().unwrap().cancelled);
        assert!(job.begin(10).is_err());
        assert_eq!(run.finish(|| -> Result<(), String> { panic!("Cancelled work cannot install") }).unwrap(), None);
        drop(run);
        assert!(job.progress().is_none());
        assert_eq!(job.begin(3).unwrap().finish(|| Ok(3)).unwrap(), Some(3));
    }
}
