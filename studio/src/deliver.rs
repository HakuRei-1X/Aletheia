//! A serial queue of project snapshots rendered by the shared MP4 exporter.
use serde::Serialize;
use sl_envy_engine::{
    encoding::{Platform, Quality, Settings},
    export::{self, ExportEvent, ExportRequest},
};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
        Arc, Mutex,
    },
};
use tauri::{AppHandle, Emitter};

const HISTORY_LIMIT: usize = 5;

#[derive(Clone, Default)]
pub struct Deliver {
    queue: Arc<Mutex<Queue>>,
}

#[derive(Clone, Serialize)]
pub struct Snapshot {
    pub revision: u64,
    pub jobs: Vec<JobView>,
}

#[derive(Clone, Serialize)]
pub struct JobView {
    pub id: u64,
    pub path: String,
    pub status: Status,
    pub encoder: Option<&'static str>,
    pub progress: Option<f32>,
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Queued,
    Running,
    Cancelling,
    Done,
    Failed,
    Cancelled,
}

impl Status {
    fn finished(self) -> bool {
        matches!(self, Self::Done | Self::Failed | Self::Cancelled)
    }
}

struct Job {
    view: JobView,
    destination: PathBuf,
    // Keep the original request for retry until the job succeeds or is removed.
    request: Option<ExportRequest>,
}

struct Active {
    id: u64,
    cancel: Arc<AtomicBool>,
}

#[derive(Default)]
struct Queue {
    revision: u64,
    last_id: u64,
    jobs: VecDeque<Job>,
    active: Option<Active>,
}

pub fn settings(platform: &str, quality: &str, multiplier: f64) -> Result<Settings, String> {
    let platform = match platform {
        "custom" => Platform::Custom,
        "tiktok" => Platform::TikTok,
        "reel" => Platform::Reel,
        "story" => Platform::Story,
        "android" => Platform::Android,
        _ => return Err("Unknown export target.".into()),
    };
    let quality = match quality {
        "fast" => Quality::Fast,
        "high" => Quality::High,
        "maximum" => Quality::Maximum,
        _ => return Err("Unknown export quality.".into()),
    };
    let multiplier = if platform == Platform::Custom {
        if ![1.0, 1.5, 2.0, 3.0, 4.0].contains(&multiplier) {
            return Err("Choose a bitrate multiplier of 1, 1.5, 2, 3 or 4.".into());
        }
        multiplier
    } else {
        1.0
    };
    Ok(Settings {
        platform,
        quality,
        multiplier,
    })
}

/// Resolve directory aliases while keeping the name of the entry the
/// exporter will replace.
fn destination_key(path: &Path) -> Result<PathBuf, String> {
    let path =
        std::path::absolute(path).map_err(|e| format!("Cannot use this export path: {e}"))?;
    let parent = path.parent().ok_or("Choose a folder for the export.")?;
    let name = path
        .file_name()
        .ok_or("Choose a file name for the export.")?;
    let parent = parent
        .canonicalize()
        .map_err(|e| format!("Cannot open the export folder: {e}"))?;
    #[cfg(windows)]
    let name = name
        .to_string_lossy()
        .trim_end_matches(['.', ' '])
        .to_uppercase();
    #[cfg(windows)]
    let parent = PathBuf::from(parent.to_string_lossy().to_uppercase());
    Ok(parent.join(name))
}

impl Queue {
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            revision: self.revision,
            jobs: self.jobs.iter().map(|job| job.view.clone()).collect(),
        }
    }

    fn ensure_available(&self, destination: &Path) -> Result<(), String> {
        if self
            .jobs
            .iter()
            .any(|job| !job.view.status.finished() && job.destination == destination)
        {
            return Err(
                "An active or queued export already uses that file. Choose a different name."
                    .into(),
            );
        }
        Ok(())
    }

    fn enqueue(&mut self, mut request: ExportRequest, destination: PathBuf) -> Result<u64, String> {
        self.ensure_available(&destination)?;
        request.settings.apply_dimensions(&mut request.project);
        self.last_id += 1;
        let id = self.last_id;
        self.jobs.push_back(Job {
            view: JobView {
                id,
                path: request.path.display().to_string(),
                status: Status::Queued,
                encoder: None,
                progress: None,
                error: None,
            },
            destination,
            request: Some(request),
        });
        Ok(id)
    }

    fn start_next(&mut self, start: impl FnOnce(ExportRequest) -> Arc<AtomicBool>) -> Option<u64> {
        if self.active.is_some() {
            return None;
        }
        let job = self
            .jobs
            .iter_mut()
            .find(|job| job.view.status == Status::Queued)?;
        let request = job
            .request
            .as_ref()
            .expect("queued job retains its request")
            .clone();
        let id = job.view.id;
        self.active = Some(Active {
            id,
            cancel: start(request),
        });
        job.view.status = Status::Running;
        job.view.progress = Some(0.0);
        Some(id)
    }

    fn cancel(&mut self, id: u64) -> Result<bool, String> {
        let index = self.index(id)?;
        let view = &mut self.jobs[index].view;
        if view.status == Status::Cancelling || view.status.finished() {
            return Ok(false);
        }
        let active = self
            .active
            .as_ref()
            .filter(|active| active.id == id)
            .ok_or("Remove this export from the queue before it starts.")?;
        active.cancel.store(true, Ordering::Release);
        view.status = Status::Cancelling;
        Ok(true)
    }

    fn remove(&mut self, id: u64) -> Result<(), String> {
        let index = self.index(id)?;
        if self.active.as_ref().is_some_and(|active| active.id == id) {
            return Err("Cancel the active export before removing it.".into());
        }
        self.jobs.remove(index);
        Ok(())
    }

    fn retry(&mut self, id: u64) -> Result<(), String> {
        let index = self.index(id)?;
        let old = &self.jobs[index];
        if !matches!(old.view.status, Status::Failed | Status::Cancelled) {
            return Err("Only failed or cancelled exports can be retried.".into());
        }
        self.ensure_available(&old.destination)?;
        let mut job = self.jobs.remove(index).expect("job was found");
        job.view.status = Status::Queued;
        job.view.encoder = None;
        job.view.progress = None;
        job.view.error = None;
        self.jobs.push_back(job);
        Ok(())
    }

    fn index(&self, id: u64) -> Result<usize, String> {
        self.jobs
            .iter()
            .position(|job| job.view.id == id)
            .ok_or_else(|| "This export is no longer in the queue.".into())
    }

    fn update(&mut self, id: u64, event: ExportEvent) -> bool {
        if self.active.as_ref().is_none_or(|active| active.id != id) {
            return false;
        }
        let job = self
            .jobs
            .iter_mut()
            .find(|job| job.view.id == id)
            .expect("active job is present");
        let view = &mut job.view;
        match event {
            ExportEvent::Encoding(encoder) => {
                if view.status != Status::Running { return false; }
                view.encoder = Some(encoder.label());
                view.progress = Some(0.0);
                return true;
            }
            ExportEvent::Progress(progress) => {
                if view.status != Status::Running || progress <= view.progress.unwrap_or_default() {
                    return false;
                }
                view.progress = Some(progress);
                return true;
            }
            ExportEvent::Done(_) => {
                view.status = Status::Done;
                view.progress = Some(1.0);
                job.request = None;
            }
            ExportEvent::Error(error) => {
                view.status = Status::Failed;
                view.progress = None;
                view.error = Some(error);
            }
            ExportEvent::Cancelled => {
                view.status = Status::Cancelled;
                view.progress = None;
            }
        }
        self.active = None;
        if self
            .jobs
            .iter()
            .filter(|job| job.view.status.finished())
            .count()
            > HISTORY_LIMIT
        {
            let oldest = self
                .jobs
                .iter()
                .position(|job| job.view.status.finished())
                .expect("finished history exists");
            self.jobs.remove(oldest);
        }
        true
    }
}

impl Deliver {
    pub fn snapshot(&self) -> Snapshot {
        self.queue.lock().unwrap().snapshot()
    }

    pub fn enqueue(&self, app: &AppHandle, request: ExportRequest) -> Result<Snapshot, String> {
        let destination = destination_key(&request.path)?;
        let mut queue = self.queue.lock().unwrap();
        queue.enqueue(request, destination)?;
        self.start_next(app, &mut queue);
        Ok(Self::publish(app, &mut queue))
    }

    pub fn cancel(&self, app: &AppHandle, id: u64) -> Result<Snapshot, String> {
        let mut queue = self.queue.lock().unwrap();
        if queue.cancel(id)? {
            Ok(Self::publish(app, &mut queue))
        } else {
            Ok(queue.snapshot())
        }
    }

    pub fn remove(&self, app: &AppHandle, id: u64) -> Result<Snapshot, String> {
        let mut queue = self.queue.lock().unwrap();
        queue.remove(id)?;
        Ok(Self::publish(app, &mut queue))
    }

    pub fn retry(&self, app: &AppHandle, id: u64) -> Result<Snapshot, String> {
        let mut queue = self.queue.lock().unwrap();
        queue.retry(id)?;
        self.start_next(app, &mut queue);
        Ok(Self::publish(app, &mut queue))
    }

    fn publish(app: &AppHandle, queue: &mut Queue) -> Snapshot {
        queue.revision += 1;
        let snapshot = queue.snapshot();
        let _ = app.emit("export-queue", &snapshot);
        snapshot
    }

    fn start_next(&self, app: &AppHandle, queue: &mut Queue) {
        let (tx, rx) = mpsc::channel();
        let Some(id) = queue.start_next(|request| export::start_export(request, tx)) else {
            return;
        };
        let deliver = self.clone();
        let app = app.clone();
        std::thread::spawn(move || deliver.watch(&app, id, rx));
    }

    fn watch(&self, app: &AppHandle, id: u64, events: Receiver<ExportEvent>) {
        loop {
            let event = events
                .recv()
                .unwrap_or_else(|_| ExportEvent::Error("The export worker stopped early.".into()));
            let finished = !matches!(event, ExportEvent::Progress(_) | ExportEvent::Encoding(_));
            let mut queue = self.queue.lock().unwrap();
            if queue.update(id, event) {
                if finished {
                    self.start_next(app, &mut queue);
                }
                Self::publish(app, &mut queue);
            }
            if finished {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_envy_engine::model::Project;

    fn request(path: &str) -> ExportRequest {
        ExportRequest {
            project: Project::default(),
            path: path.into(),
            hardware: true,
            settings: Settings::default(),
        }
    }

    fn signal(_: ExportRequest) -> Arc<AtomicBool> {
        Arc::default()
    }

    fn status(queue: &Queue, id: u64) -> Status {
        queue.jobs[queue.index(id).unwrap()].view.status
    }

    #[test]
    fn queue_waits_for_cancel_and_retries_the_original_snapshot() {
        let mut queue = Queue::default();
        let mut project = Project {
            name: "Original cut".into(),
            export_width: 2160,
            export_height: 3840,
            fps: 120.0,
            ..Project::default()
        };
        let queued = ExportRequest {
            project: project.clone(),
            path: "first.mp4".into(),
            hardware: true,
            settings: settings("android", "fast", 2.0).unwrap(),
        };
        let first = queue.enqueue(queued, "first.mp4".into()).unwrap();
        let second = queue
            .enqueue(request("second.mp4"), "second.mp4".into())
            .unwrap();
        project.name = "Changed cut".into();
        assert_eq!(project.fps, 120.0);

        let cancel = Arc::new(AtomicBool::new(false));
        let check_snapshot = |request: &ExportRequest| {
            assert_ne!(request.project.name, project.name);
            assert_eq!(request.project.name, "Original cut");
            assert_eq!(
                (
                    request.project.export_width,
                    request.project.export_height,
                    request.project.fps
                ),
                (1080, 1920, 60.0)
            );
            assert!(request.hardware);
            assert!(request.settings.platform == Platform::Android);
            assert!(request.settings.quality == Quality::Fast);
            assert_eq!(request.settings.multiplier, 1.0);
        };
        assert_eq!(
            queue.start_next(|request| {
                check_snapshot(&request);
                Arc::clone(&cancel)
            }),
            Some(first)
        );
        use sl_envy_engine::encoding::Encoder;
        assert!(queue.update(first, ExportEvent::Encoding(Encoder::Amf)));
        assert_eq!(queue.jobs[0].view.encoder, Some("AMD AMF"));
        assert!(queue.update(first, ExportEvent::Progress(0.4)));
        assert!(queue.update(first, ExportEvent::Encoding(Encoder::Cpu)));
        assert_eq!(queue.jobs[0].view.encoder, Some("CPU"));
        assert_eq!(queue.jobs[0].view.progress, Some(0.0));
        assert!(queue.update(first, ExportEvent::Progress(0.25)));
        assert!(!queue.update(first, ExportEvent::Progress(0.1)));
        assert!(queue.cancel(first).unwrap());
        assert!(cancel.load(Ordering::Acquire));
        assert_eq!(status(&queue, first), Status::Cancelling);
        assert!(!queue.update(first, ExportEvent::Progress(0.75)));
        assert!(!queue.cancel(first).unwrap());
        assert_eq!(queue.start_next(signal), None);
        assert_eq!(status(&queue, second), Status::Queued);

        assert!(queue.update(first, ExportEvent::Cancelled));
        assert_eq!(status(&queue, first), Status::Cancelled);
        queue.retry(first).unwrap();
        assert_eq!(queue.start_next(signal), Some(second));
        assert!(!queue.update(first, ExportEvent::Progress(0.5)));
        assert!(queue.update(second, ExportEvent::Done("second.mp4".into())));
        let retry_cancel = Arc::new(AtomicBool::new(false));
        assert_eq!(
            queue.start_next(|request| {
                check_snapshot(&request);
                Arc::clone(&retry_cancel)
            }),
            Some(first)
        );
        assert!(!retry_cancel.load(Ordering::Acquire));
    }

    #[test]
    fn active_and_queued_destinations_stay_reserved_until_removed_or_finished() {
        let mut queue = Queue::default();
        let path = std::env::current_dir().unwrap();
        let first_path = path.join("example.mp4");
        let alias = path.join(".").join(if cfg!(windows) {
            "EXAMPLE.MP4"
        } else {
            "example.mp4"
        });
        let destination = destination_key(&first_path).unwrap();
        let alias_destination = destination_key(&alias).unwrap();
        assert_eq!(destination, alias_destination);
        let id = queue.enqueue(request("example.mp4"), destination).unwrap();
        assert!(queue
            .enqueue(request("example.mp4"), alias_destination.clone())
            .is_err());
        queue.start_next(signal);
        assert!(queue.remove(id).is_err());
        assert!(queue
            .enqueue(request("example.mp4"), alias_destination.clone())
            .is_err());
        assert!(queue.update(id, ExportEvent::Error("Encoder stopped".into())));
        assert_eq!(queue.jobs[0].view.error.as_deref(), Some("Encoder stopped"));
        let pending = queue
            .enqueue(request("example.mp4"), alias_destination)
            .unwrap();
        assert!(queue.retry(id).is_err());
        queue.remove(pending).unwrap();
        queue.retry(id).unwrap();
        assert_eq!(status(&queue, id), Status::Queued);
        assert!(queue.jobs[0].view.error.is_none());
    }

    #[test]
    fn retains_recent_history_and_releases_completed_requests() {
        let mut queue = Queue::default();
        for count in 0..=HISTORY_LIMIT {
            let name = format!("{count}.mp4");
            let id = queue.enqueue(request(&name), PathBuf::from(&name)).unwrap();
            assert_eq!(queue.start_next(signal), Some(id));
            assert!(queue.update(id, ExportEvent::Done(name.into())));
        }
        let snapshot = queue.snapshot();
        assert_eq!(snapshot.jobs.len(), HISTORY_LIMIT);
        assert_eq!(snapshot.jobs[0].id, 2);
        assert!(snapshot
            .jobs
            .iter()
            .all(|job| job.status == Status::Done && job.progress == Some(1.0)));
        assert!(queue.jobs.iter().all(|job| job.request.is_none()));
    }

    #[test]
    fn custom_bitrate_and_quality_are_explicit() {
        let result = settings("custom", "maximum", 1.5).unwrap();
        assert_eq!(result.multiplier, 1.5);
        assert_eq!(settings("custom","maximum",4.0).unwrap().multiplier,4.0);
        assert!(result.quality == Quality::Maximum);
        assert!(settings("custom", "high", 1.2).is_err());
        assert!(settings("native", "high", 1.0).is_err());
        assert!(settings("reel", "bad-quality", 1.0).is_err());
    }
}
