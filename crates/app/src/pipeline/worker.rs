//! Starting and stopping, and the worker that takes queued jobs.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use picturesque_core::photo::PhotoId;

use super::{ActiveJob, ImportPipeline, PAUSE_RETRY, file_name, job_path};
use crate::ports::pipeline::{Job, JobStage, LogLevel};

impl ImportPipeline {
    /// Stops watching folders, and the scanner and worker after their
    /// current step; an interrupted photo resumes next time.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
        self.deps.watcher.watch(&[], Arc::new(|_: &Path| {}));
        let _guard = self.shared.lock().expect("pipeline lock");
        self.signal.notify_all();
    }

    /// Registers the open folder, resumes unfinished jobs, scans it if
    /// watched, and starts the scanner and worker threads (once).
    pub fn start(self: &Arc<Self>) {
        if self.started.swap(true, Ordering::AcqRel) {
            return;
        }
        let _ = self.me.set(Arc::downgrade(self));
        if let Err(e) = self.register_open_folder() {
            self.log(
                LogLevel::Error,
                None,
                None,
                &format!("Cannot register the open folder: {e}"),
            );
        }
        self.resume();
        self.sync_watches();
        self.scan_watched();
        self.wake_worker();
        let scanner = Arc::clone(self);
        std::thread::spawn(move || scanner.scanner());
        let worker = Arc::clone(self);
        std::thread::spawn(move || worker.worker());
    }

    /// Puts photos interrupted by a stop back in the queue.
    pub fn resume(&self) {
        if let Ok(n) = self.deps.store.requeue_unfinished()
            && n > 0
        {
            self.log(
                LogLevel::Info,
                None,
                None,
                &format!("Resuming {n} photos interrupted when the app stopped"),
            );
        }
    }

    /// Asks for a scan of every watched source.
    pub fn scan_watched(&self) {
        for source in self.deps.store.sources().unwrap_or_default() {
            if source.watch {
                self.request_scan(Some(source.id));
            }
        }
    }

    pub(super) fn worker(&self) {
        let mut busy = false;
        loop {
            if self.stopped.load(Ordering::Acquire) {
                return;
            }
            if self.run_next() {
                busy = true;
            } else {
                if std::mem::take(&mut busy) {
                    // Progress is throttled while photos are imported: say
                    // where things ended, so the last photo is shown now.
                    self.emit_progress(true);
                }
                let mut shared = self.shared.lock().expect("pipeline lock");
                let wait = if shared.paused.is_some() {
                    PAUSE_RETRY
                } else {
                    Duration::from_secs(60)
                };
                if !shared.work && !self.stopped.load(Ordering::Acquire) {
                    shared = self
                        .signal
                        .wait_timeout(shared, wait)
                        .expect("pipeline lock")
                        .0;
                }
                shared.work = false;
            }
        }
    }

    /// Imports every queued photo on the calling thread (alongside the
    /// worker, if started); returns how many jobs were processed.
    pub fn run_until_idle(&self) -> usize {
        let mut n = 0;
        while self.run_next() {
            n += 1;
        }
        n
    }

    /// Processes the next queued job; `false` when there is nothing to do
    /// (or importing is paused).
    pub(super) fn run_next(&self) -> bool {
        let _one = self.processing.lock().expect("processing lock");
        let job = match self.deps.store.next_job() {
            Ok(Some(job)) => job,
            Ok(None) => {
                // Nothing waits: paused only while the open folder cannot
                // be read (its drive unplugged), so the review screen says
                // why no new photos appear.
                if let Some(reason) = self.open_folder().and_then(|_| self.usable_folder().err()) {
                    self.pause(&reason, None);
                    return false;
                }
                let was_paused = self.shared.lock().expect("pipeline lock").paused.take();
                if was_paused.is_some() {
                    self.emit_progress(true);
                    // Back: watch it again and catch up on what arrived.
                    self.sync_watches();
                    self.request_scan(None);
                }
                return false;
            }
            Err(e) => {
                self.log(
                    LogLevel::Error,
                    None,
                    None,
                    &format!("Cannot read the import queue: {e}"),
                );
                return false;
            }
        };
        let root = match self.usable_folder() {
            Ok(root) => root,
            Err(reason) => {
                self.pause(&reason, None);
                return false;
            }
        };
        let was_paused = self.shared.lock().expect("pipeline lock").paused.take();
        if was_paused.is_some() {
            // Photos left in progress when the catalog disk filled up.
            let _ = self.deps.store.requeue_unfinished();
            self.log(LogLevel::Info, None, None, "Importing resumed");
            self.emit_progress(true);
        }
        if let Some(reason) = self.process(&root, &job) {
            // Not the photo's fault: it waits for space instead of failing.
            self.set_stage(&job, JobStage::Queued, None, None);
            self.pause(reason, None);
            return false;
        }
        true
    }

    /// Stops taking photos until the cause is gone; logs a new cause once.
    pub(super) fn pause(&self, reason: &str, detail: Option<String>) {
        let mut shared = self.shared.lock().expect("pipeline lock");
        if shared.paused.as_deref() == Some(reason) {
            return;
        }
        shared.paused = Some(reason.to_owned());
        drop(shared);
        let message = match detail {
            Some(detail) => format!("Importing paused: {reason} ({detail})"),
            None => format!("Importing paused: {reason}"),
        };
        self.log(LogLevel::Warn, None, None, &message);
        self.emit_progress(true);
    }

    /// The open folder, if it can be read; nothing is written there.
    pub(super) fn usable_folder(&self) -> Result<PathBuf, String> {
        let root = self.open_folder().ok_or("open a folder to review")?;
        self.deps.fs.list_dir(&root).map_err(|reason| {
            format!(
                "the Review folder {} cannot be read ({reason}); reconnect its drive or check its permissions. Photos already shown stay",
                root.display()
            )
        })?;
        Ok(root)
    }

    pub(super) fn set_stage(
        &self,
        job: &Job,
        stage: JobStage,
        photo: Option<PhotoId>,
        error: Option<&str>,
    ) {
        let _ = self.deps.store.set_job_stage(job.id, stage, photo, error);
        let mut shared = self.shared.lock().expect("pipeline lock");
        shared.active = (!stage.is_final()).then(|| ActiveJob {
            job_id: job.id,
            file_name: file_name(job_path(&job.files)),
            stage,
        });
        drop(shared);
        self.emit_progress(stage.is_final() && stage != JobStage::Imported);
    }
}
