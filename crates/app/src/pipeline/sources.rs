//! The open folder as the one source: registering, watching and scanning it.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use picturesque_core::media::{AssetRole, MediaFormat};

use super::schedule::Schedule;
use super::settle::Probe;
use super::{ImportPipeline, PipelineError, nanos, path_key};
use crate::ports::catalog::CatalogError;
use crate::ports::fs::{FileSystem, jpeg_complete};
use crate::ports::pipeline::{ImportSource, JobFile, LogLevel};
use crate::scan::scan_sources;

impl ImportPipeline {
    /// The open folder, if any (ADR-0013): photos are catalogued where
    /// they are. With none open nothing is imported.
    pub fn open_folder(&self) -> Option<PathBuf> {
        self.deps
            .settings
            .load_settings()
            .ok()
            .and_then(|s| s.open_folder)
    }

    pub fn sources(&self) -> Result<Vec<ImportSource>, PipelineError> {
        Ok(self.deps.store.sources()?)
    }

    /// Makes the open folder the only source (watched when first added),
    /// and removes every source when no folder is open. Sources left by
    /// older versions (library import folders) go too.
    pub fn register_open_folder(&self) -> Result<(), PipelineError> {
        let folder = self.open_folder();
        for source in self.deps.store.sources()? {
            if folder.as_ref() != Some(&source.path) {
                self.deps.store.remove_source(source.id)?;
            }
        }
        if let Some(folder) = folder {
            self.deps.store.add_source(&folder, true)?;
        }
        Ok(())
    }

    pub fn set_watch(&self, id: i64, watch: bool) -> Result<ImportSource, PipelineError> {
        self.source(id)?;
        self.deps.store.set_source_watch(id, watch)?;
        self.sync_watches();
        if watch {
            self.request_scan(Some(id));
        }
        self.source(id)
    }

    pub(super) fn source(&self, id: i64) -> Result<ImportSource, PipelineError> {
        self.deps
            .store
            .sources()?
            .into_iter()
            .find(|s| s.id == id)
            .ok_or_else(|| PipelineError::Invalid(format!("There is no import folder {id}.")))
    }

    /// Asks the scanner to scan one source, or all.
    pub fn request_scan(&self, id: Option<i64>) {
        let mut shared = self.shared.lock().expect("pipeline lock");
        shared.scan_requests.insert(id);
        self.signal.notify_all();
    }

    /// Watches the watched sources' folders (once started).
    pub(super) fn sync_watches(&self) {
        let Some(me) = self.me.get().cloned() else {
            return;
        };
        let watched: Vec<(PathBuf, i64)> = self
            .deps
            .store
            .sources()
            .unwrap_or_default()
            .into_iter()
            .filter(|s| s.watch)
            .map(|s| (s.path, s.id))
            .collect();
        let folders: Vec<PathBuf> = watched.iter().map(|(p, _)| p.clone()).collect();
        self.shared.lock().expect("pipeline lock").watched = watched;
        let failed = self.deps.watcher.watch(
            &folders,
            Arc::new(move |folder: &Path| {
                if let Some(pipeline) = me.upgrade() {
                    pipeline.folder_changed(folder);
                }
            }),
        );
        for (folder, reason) in failed {
            self.log(
                LogLevel::Warn,
                None,
                None,
                &format!(
                    "Cannot watch {} for new photos ({reason}); it is still scanned periodically",
                    folder.display()
                ),
            );
        }
    }

    /// Something changed in a watched folder: scan it once it is quiet.
    pub fn folder_changed(&self, folder: &Path) {
        let mut shared = self.shared.lock().expect("pipeline lock");
        let Some(id) = shared
            .watched
            .iter()
            .find(|(p, _)| path_key(p) == path_key(folder))
            .map(|&(_, id)| id)
        else {
            return;
        };
        let now = Instant::now();
        shared
            .schedule
            .get_or_insert_with(|| Schedule::new(now))
            .changed(id, now);
        self.signal.notify_all();
    }

    /// The periodic rescan interval, if any.
    pub(super) fn rescan_interval(&self) -> Option<Duration> {
        let minutes = self
            .deps
            .settings
            .load_settings()
            .map(|s| s.import.rescan_minutes)
            .unwrap_or(5);
        (minutes > 0).then(|| Duration::from_secs(60 * u64::from(minutes)))
    }

    pub(super) fn scanner(&self) {
        // Settings changes take effect within this long.
        const MAX_WAIT: Duration = Duration::from_secs(60);
        loop {
            if self.stopped.load(Ordering::Acquire) {
                return;
            }
            let rescan = self.rescan_interval();
            let requests = {
                let mut shared = self.shared.lock().expect("pipeline lock");
                loop {
                    let now = Instant::now();
                    let due = shared
                        .schedule
                        .get_or_insert_with(|| Schedule::new(now))
                        .due(now, rescan);
                    let mut requests = std::mem::take(&mut shared.scan_requests);
                    requests.extend(due.changed.into_iter().map(Some));
                    if due.rescan {
                        requests.extend(shared.watched.iter().map(|&(_, id)| Some(id)));
                    }
                    if !requests.is_empty() || self.stopped.load(Ordering::Acquire) {
                        break requests;
                    }
                    let wait = due.wait.unwrap_or(MAX_WAIT).min(MAX_WAIT);
                    let (guard, timeout) = self
                        .signal
                        .wait_timeout(shared, wait)
                        .expect("pipeline lock");
                    shared = guard;
                    if timeout.timed_out() && due.wait.is_none_or(|w| w >= MAX_WAIT) {
                        // Pick up a changed rescan interval.
                        break HashSet::new();
                    }
                }
            };
            self.scan_now(&requests);
        }
    }

    /// Scans the requested sources (`None` = all) on the calling thread.
    /// Photos whose files are still changing are offered by a later scan,
    /// once they have settled.
    pub fn scan_now(&self, requests: &HashSet<Option<i64>>) {
        self.scan(requests, true);
    }

    /// Scans as if every file had settled, for folders whose files are
    /// known to be complete (tests and tools).
    pub fn scan_settled(&self, requests: &HashSet<Option<i64>>) {
        self.scan(requests, false);
    }

    /// The photo holding `path` is offered by the next scan without
    /// waiting for it to settle: the app put it there itself, complete
    /// (Undo).
    pub fn trust_complete(&self, path: &Path) {
        self.settling.lock().expect("settling lock").trust(path);
    }

    fn scan(&self, requests: &HashSet<Option<i64>>, settle: bool) {
        if self.open_folder().is_none() {
            return;
        }
        let sources: Vec<ImportSource> = self
            .deps
            .store
            .sources()
            .unwrap_or_default()
            .into_iter()
            .filter(|s| requests.contains(&None) || requests.contains(&Some(s.id)))
            .collect();
        if sources.is_empty() {
            return;
        }
        self.scanning.store(true, Ordering::Release);
        self.emit_progress(true);
        for source in sources {
            self.scan_source(&source, settle);
        }
        self.scanning.store(false, Ordering::Release);
        self.emit_progress(true);
    }

    pub(super) fn scan_source(&self, source: &ImportSource, settle: bool) {
        let started = Instant::now();
        let fs = self.deps.fs.as_ref();
        // Files a Print, Reject or Undo is moving are neither dropped nor
        // offered: halfway through, a pair may look like a lone JPEG.
        let busy = match self.busy_files() {
            Ok(busy) => busy,
            Err(e) => {
                self.scan_failed(
                    source,
                    format!("Cannot scan {}: {e}", source.path.display()),
                );
                return;
            }
        };
        if let Err(reason) = fs.list_dir(&source.path) {
            self.scan_failed(
                source,
                format!(
                    "Cannot read the Review folder {} ({reason}); reconnect its drive or check its permissions",
                    source.path.display()
                ),
            );
            return;
        }
        let report = scan_sources(fs, std::slice::from_ref(&source.path));
        let unreadable: Vec<PathBuf> = report.unreadable.iter().map(|(p, _)| p.clone()).collect();
        let listed: HashSet<String> = report
            .photos
            .iter()
            .flat_map(|p| p.files())
            .map(|f| path_key(&f.path))
            .collect();
        self.drop_missing(&source.path, &unreadable, &listed);
        for (path, reason) in &report.unreadable {
            self.log(
                LogLevel::Warn,
                None,
                None,
                &format!("Cannot read folder {}: {reason}", path.display()),
            );
        }
        let mut queued = 0;
        let mut wait: Option<Duration> = None;
        for photo in &report.photos {
            if photo.files().any(|f| busy.contains(&path_key(&f.path))) {
                continue;
            }
            let files: Vec<JobFile> = photo
                .files()
                // Sidecars are found when a photo is read, so writing one
                // does not import the photo again.
                .filter(|f| f.format.role() != AssetRole::Sidecar)
                .map(|f| JobFile {
                    path: f.path.clone(),
                    format: f.format,
                    size: f.size,
                    modified_ns: nanos(f.modified),
                })
                .collect();
            let key = photo.primary().path.clone();
            if settle {
                let left = self.settling.lock().expect("settling lock").check(
                    &key,
                    &files,
                    Instant::now(),
                    || probe(fs, &files),
                );
                if let Some(left) = left {
                    wait = Some(wait.map_or(left, |w| w.min(left)));
                    continue;
                }
            }
            match self.deps.store.offer_job(source.id, &key, &files) {
                Ok(Some(_)) => {
                    queued += 1;
                    if queued % 50 == 1 {
                        self.wake_worker();
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    self.log(
                        LogLevel::Error,
                        None,
                        None,
                        &format!("Cannot queue {}: {e}", key.display()),
                    );
                }
            }
        }
        self.settling.lock().expect("settling lock").keep(
            &report
                .photos
                .iter()
                .map(|p| p.primary().path.clone())
                .collect(),
        );
        {
            let mut shared = self.shared.lock().expect("pipeline lock");
            let now = Instant::now();
            let schedule = shared.schedule.get_or_insert_with(|| Schedule::new(now));
            // A slow scan spaces the next looks out (rate cap).
            schedule.scanned(source.id, started, now - started);
            if let Some(wait) = wait {
                // Look again once they may have settled, even if the
                // folder reports no further change.
                schedule.later(source.id, now + wait);
                self.signal.notify_all();
            }
        }
        if queued > 0 {
            self.log(
                LogLevel::Info,
                None,
                None,
                &format!("Found {queued} new photos in {}", source.path.display()),
            );
            self.wake_worker();
        }
        let _ = self.deps.store.record_scan(source.id, None);
    }

    /// Every src, temp and dst of open operations, by [`path_key`].
    pub(super) fn busy_files(&self) -> Result<HashSet<String>, CatalogError> {
        Ok(self
            .deps
            .journal
            .open_operations()?
            .into_iter()
            .flat_map(|op| op.files)
            .flat_map(|f| [Some(f.src), f.temp, f.dst])
            .flatten()
            .map(|p| path_key(&p))
            .collect())
    }

    /// Logs why `source` could not be scanned, once while the reason
    /// stays the same, and records it.
    fn scan_failed(&self, source: &ImportSource, message: String) {
        if source.scan_error.as_deref() != Some(message.as_str()) {
            self.log(LogLevel::Error, None, None, &message);
        }
        let _ = self.deps.store.record_scan(source.id, Some(&message));
        // The worker says importing is paused while the folder is gone.
        self.wake_worker();
    }
}

/// A closer look at a photo's settled files: still open for writing, or a
/// JPEG without its end (SRD §9.2). RAW files are taken as they are.
fn probe(fs: &dyn FileSystem, files: &[JobFile]) -> Probe {
    if files.iter().any(|f| fs.in_use(&f.path)) {
        return Probe::InUse;
    }
    let incomplete = files
        .iter()
        .any(|f| f.format == MediaFormat::Jpeg && jpeg_complete(fs, &f.path, f.size) == Ok(false));
    if incomplete {
        Probe::Incomplete
    } else {
        Probe::Ready
    }
}
