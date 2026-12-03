use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use lilyco_core::progress::Progress;
use lilyco_core::registry::Handler;
use lilyco_core::{executor, AppError};
use serde::Serialize;
use serde_json::Value;
use tempfile::TempDir;
use tokio::sync::{watch, OwnedSemaphorePermit, Semaphore};
use uuid::Uuid;

use super::files::{collect_artifacts, PendingArtifact, UploadedFile};

const EVENT_HISTORY: usize = 128;

/// Resource limits for temporary uploads and background jobs.
#[derive(Debug, Clone)]
pub struct JobOptions {
    /// Combined maximum number of retained jobs and uploads.
    pub max_entries: usize,
    /// Maximum bytes in one upload, or in all outputs of one job combined.
    pub max_file_bytes: u64,
    /// Maximum concurrent background jobs and, separately, concurrent uploads.
    pub max_running: usize,
    /// Retention of finished jobs and completed uploads.
    pub retention: Duration,
}

impl Default for JobOptions {
    fn default() -> Self {
        Self {
            max_entries: 64,
            max_file_bytes: 64 * 1024 * 1024,
            max_running: 4,
            retention: Duration::from_secs(3600),
        }
    }
}

pub(crate) struct Store {
    pub options: JobOptions,
    entries: Mutex<Entries>,
    pub workers: Arc<Semaphore>,
    pub uploads: Arc<Semaphore>,
}

#[derive(Default)]
struct Entries {
    jobs: HashMap<Uuid, Arc<Job>>,
    files: HashMap<Uuid, Arc<UploadedFile>>,
}

impl Store {
    pub fn new(options: JobOptions) -> Self {
        let concurrency = options.max_running.min(Semaphore::MAX_PERMITS);
        Self {
            entries: Mutex::new(Entries::default()),
            workers: Arc::new(Semaphore::new(concurrency)),
            uploads: Arc::new(Semaphore::new(concurrency)),
            options,
        }
    }

    fn entries(&self) -> MutexGuard<'_, Entries> {
        self.prune();
        lock(&self.entries)
    }

    pub fn prune(&self) {
        let (jobs, files) = {
            let mut entries = lock(&self.entries);
            let jobs: Vec<_> = entries
                .jobs
                .extract_if(|_, job| job.expired(self.options.retention))
                .collect();
            let files: Vec<_> = entries
                .files
                .extract_if(|_, file| file.created.elapsed() >= self.options.retention)
                .collect();
            (jobs, files)
        };
        drop((jobs, files));
    }

    pub(super) fn job(&self, id: Uuid) -> Option<Arc<Job>> {
        self.entries().jobs.get(&id).cloned()
    }

    pub(super) fn file(&self, id: Uuid) -> Option<Arc<UploadedFile>> {
        self.entries().files.get(&id).cloned()
    }

    pub(super) fn insert_job(&self, id: Uuid, job: Arc<Job>) -> bool {
        let mut entries = self.entries();
        if self.workers.is_closed()
            || entries.jobs.len() + entries.files.len() >= self.options.max_entries
        {
            return false;
        }
        entries.jobs.insert(id, job);
        true
    }

    pub(super) fn insert_file(&self, id: Uuid, file: UploadedFile) -> bool {
        let mut entries = self.entries();
        if self.uploads.is_closed()
            || entries.jobs.len() + entries.files.len() >= self.options.max_entries
        {
            return false;
        }
        entries.files.insert(id, Arc::new(file));
        true
    }

    pub fn delete_file(&self, id: Uuid) -> bool {
        let removed = self.entries().files.remove(&id);
        removed.is_some()
    }

    pub(super) fn delete_job(&self, id: Uuid) -> DeleteJob {
        let removed = {
            let mut entries = self.entries();
            match entries.jobs.get(&id) {
                Some(job) if !job.is_complete() => return DeleteJob::Running,
                Some(_) => entries.jobs.remove(&id),
                None => return DeleteJob::Missing,
            }
        };
        drop(removed);
        DeleteJob::Deleted
    }

    pub fn cancel_all(&self) {
        for job in lock(&self.entries).jobs.values() {
            job.cancel();
        }
    }

    pub fn close(&self) {
        self.workers.close();
        self.uploads.close();
        self.cancel_all();
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        self.cancel_all();
    }
}

pub(super) enum DeleteJob {
    Deleted,
    Missing,
    Running,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum JobStatus {
    Running,
    Cancelling,
    Succeeded,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub(super) struct JobFailure {
    pub code: &'static str,
    pub message: String,
}

impl From<AppError> for JobFailure {
    fn from(error: AppError) -> Self {
        let code = match error {
            AppError::InvalidArg(_) | AppError::InvalidInput(_) => "E_JOB_INPUT",
            AppError::Safety(_) => "E_JOB_SAFETY",
            AppError::Cancelled => "E_JOB_CANCELLED",
            _ => "E_JOB_COMMAND",
        };
        Self {
            code,
            message: error.to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub(super) struct Artifact {
    pub argument: String,
    pub name: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub(super) struct JobSnapshot {
    pub id: Uuid,
    pub command: String,
    pub status: JobStatus,
    pub last_event_id: u64,
    pub progress: Option<Progress>,
    pub result: Option<Value>,
    pub error: Option<JobFailure>,
    pub artifacts: Vec<Artifact>,
}

pub(super) struct Job {
    directory: TempDir,
    cancel: Arc<AtomicBool>,
    state: Mutex<State>,
    updates: watch::Sender<u64>,
}

struct State {
    snapshot: JobSnapshot,
    history: VecDeque<Frame>,
    finished: Option<Instant>,
}

#[derive(Clone)]
pub(super) struct Frame {
    pub id: u64,
    pub data: FrameData,
}

#[derive(Clone)]
pub(super) enum FrameData {
    Progress(Arc<Progress>),
    Snapshot(Arc<JobSnapshot>),
}

impl Job {
    pub fn new(id: Uuid, command: String, directory: TempDir) -> Self {
        Self {
            directory,
            cancel: Arc::new(AtomicBool::new(false)),
            updates: watch::channel(0).0,
            state: Mutex::new(State {
                snapshot: JobSnapshot {
                    id,
                    command,
                    status: JobStatus::Running,
                    last_event_id: 0,
                    progress: None,
                    result: None,
                    error: None,
                    artifacts: Vec::new(),
                },
                history: VecDeque::with_capacity(EVENT_HISTORY),
                finished: None,
            }),
        }
    }

    pub fn directory(&self) -> &Path {
        self.directory.path()
    }

    pub fn snapshot(&self) -> JobSnapshot {
        lock(&self.state).snapshot.clone()
    }

    fn expired(&self, retention: Duration) -> bool {
        lock(&self.state)
            .finished
            .is_some_and(|at| at.elapsed() >= retention)
    }

    fn is_complete(&self) -> bool {
        lock(&self.state).finished.is_some()
    }

    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.updates.subscribe()
    }

    pub fn frames_after(&self, cursor: u64) -> (Vec<Frame>, bool) {
        let state = lock(&self.state);
        let latest = state.snapshot.last_event_id;
        let missed = state
            .history
            .front()
            .is_some_and(|first| cursor.saturating_add(1) < first.id);
        let frames = if missed || cursor > latest {
            vec![Frame {
                id: latest,
                data: FrameData::Snapshot(Arc::new(state.snapshot.clone())),
            }]
        } else {
            state
                .history
                .iter()
                .filter(|frame| frame.id > cursor)
                .cloned()
                .collect()
        };
        (frames, state.finished.is_some())
    }

    pub fn cancel(&self) -> JobSnapshot {
        let mut state = lock(&self.state);
        if state.snapshot.status == JobStatus::Running {
            self.cancel.store(true, Ordering::Relaxed);
            state.snapshot.status = JobStatus::Cancelling;
            self.append_snapshot(&mut state);
        }
        state.snapshot.clone()
    }

    fn append_snapshot(&self, state: &mut State) {
        state.snapshot.last_event_id += 1;
        let snapshot = Arc::new(state.snapshot.clone());
        self.append(state, FrameData::Snapshot(snapshot));
    }

    fn append(&self, state: &mut State, data: FrameData) {
        let id = state.snapshot.last_event_id;
        if state.history.len() == EVENT_HISTORY {
            state.history.pop_front();
        }
        state.history.push_back(Frame { id, data });
        self.updates.send_replace(id);
    }

    fn progress(&self, progress: Progress) {
        let mut state = lock(&self.state);
        if matches!(progress, Progress::Started { .. } | Progress::Tick { .. }) {
            state.snapshot.progress = Some(progress.clone());
        }
        state.snapshot.last_event_id += 1;
        self.append(&mut state, FrameData::Progress(Arc::new(progress)));
    }

    pub fn run(self: Arc<Self>, work: Work, permit: OwnedSemaphorePermit) {
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            if self.cancel.load(Ordering::Relaxed) {
                self.finish(Err(AppError::Cancelled.into()));
                return;
            }
            let task = executor::spawn_cancellable(work.handler, work.args, self.cancel.clone());
            for progress in task.rx {
                if !matches!(progress, Progress::Done { .. } | Progress::Error { .. }) {
                    self.progress(progress);
                }
            }
            let outcome = match task.handle.join() {
                Ok(Ok(value)) if !self.cancel.load(Ordering::Relaxed) => {
                    collect_artifacts(self.directory(), &work.outputs, work.max_file_bytes)
                        .map(|files| (value, files))
                }
                Ok(Ok(value)) => Ok((value, Vec::new())),
                Ok(Err(error)) => Err(error.into()),
                Err(_) => Err(JobFailure {
                    code: "E_JOB_EXECUTOR",
                    message: "Command execution terminated unexpectedly".into(),
                }),
            };
            self.finish(outcome);
        });
    }

    fn finish(&self, outcome: Result<(Value, Vec<Artifact>), JobFailure>) {
        let mut state = lock(&self.state);
        if state.snapshot.status == JobStatus::Cancelling
            || matches!(&outcome, Err(failure) if failure.code == "E_JOB_CANCELLED")
        {
            state.snapshot.status = JobStatus::Cancelled;
        } else {
            match outcome {
                Ok((value, artifacts)) => {
                    state.snapshot.status = JobStatus::Succeeded;
                    state.snapshot.result = Some(value);
                    state.snapshot.artifacts = artifacts;
                }
                Err(error) => {
                    state.snapshot.status = JobStatus::Failed;
                    state.snapshot.error = Some(error);
                }
            }
        }
        let _ = std::fs::remove_dir_all(self.directory().join("inputs"));
        if state.snapshot.status != JobStatus::Succeeded {
            let _ = std::fs::remove_dir_all(self.directory().join("outputs"));
        }
        state.finished = Some(Instant::now());
        self.append_snapshot(&mut state);
    }
}

pub(super) struct Work {
    pub handler: Handler,
    pub args: Value,
    pub outputs: Vec<PendingArtifact>,
    pub max_file_bytes: u64,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
