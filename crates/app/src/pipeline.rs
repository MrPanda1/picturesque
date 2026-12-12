//! The continuous import pipeline (ADR-0012, ADR-0018).
//!
//! The open folder (ADR-0013) is the one *source*. Scanning it records
//! every photo it holds as a *job*; a worker takes the jobs one at a time:
//!
//! 1. **read**: metadata and file sizes (sidecars are kept with the
//!    photo, never read);
//! 2. **duplicate check**: a photo whose RAW or image is already in the
//!    catalog is skipped;
//! 3. **catalogued**: the photo is catalogued where it is, in the open
//!    folder; thumbnails, analysis and series follow in the background.
//!
//! Jobs live in the catalog, so after a restart the queue continues where
//! it stopped. Unchanged photos are not imported again when the folder is
//! rescanned. With no folder open, nothing is scanned or imported. Every step is written to the pipeline log.

use std::collections::HashSet;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use picturesque_core::media::{AssetRole, MediaFormat};
use picturesque_core::photo::PhotoId;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::ports::catalog::{CatalogError, PhotoCatalog};
use crate::ports::events::EventSink;
use crate::ports::fs::FileSystem;
use crate::ports::journal::OperationJournal;
use crate::ports::metadata::MetadataReader;
use crate::ports::pipeline::{JobFile, JobStage, LogLevel, PipelineStore};
use crate::ports::settings::SettingsStore;
use crate::ports::watcher::FolderWatcher;

mod process;
mod read;
mod reconcile;
mod schedule;
mod settle;
mod sources;
mod status;
mod worker;

pub use schedule::SETTLE;
use schedule::Schedule;
use settle::Settling;

/// Log entries kept.
const LOG_KEEP: usize = 20_000;
/// While paused (no open folder, the catalog disk full), how often to
/// look again.
const PAUSE_RETRY: Duration = Duration::from_secs(10);
const CATALOG_FULL: &str =
    "the disk holding the catalog is full; importing continues when space is freed";
/// How often progress is sent while photos are being imported.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);

/// What the pipeline needs from the outside world.
pub struct PipelineDeps {
    pub store: Arc<dyn PipelineStore>,
    pub catalog: Arc<dyn PhotoCatalog>,
    pub settings: Arc<dyn SettingsStore>,
    pub fs: Arc<dyn FileSystem>,
    pub metadata: Arc<dyn MetadataReader>,
    pub events: Arc<dyn EventSink>,
    pub watcher: Arc<dyn FolderWatcher>,
    /// Files of open Print, Reject and Undo operations are left alone by
    /// scans until they finish.
    pub journal: Arc<dyn OperationJournal>,
    /// How long arriving files must stay unchanged before they are offered
    /// ([`SETTLE`] in the app; none in most tests).
    pub settle: Duration,
}

impl fmt::Debug for PipelineDeps {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PipelineDeps").finish_non_exhaustive()
    }
}

/// The photo being worked on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ActiveJob {
    #[ts(type = "number")]
    pub job_id: i64,
    pub file_name: String,
    pub stage: JobStage,
}

/// Returned by `pipeline_status` and sent as `pipeline_progress`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct PipelineStatus {
    /// Photos waiting (including the one being worked on).
    pub queued: usize,
    pub imported: usize,
    pub duplicates: usize,
    pub failed: usize,
    pub active: Option<ActiveJob>,
    /// Whether a source is being scanned.
    pub scanning: bool,
    /// Why importing is paused (for example the folder is unavailable).
    pub paused: Option<String>,
}

/// Which jobs to list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum JobFilter {
    #[default]
    All,
    /// Queued, reading or copying.
    Active,
    Imported,
    Duplicate,
    Failed,
}

impl JobFilter {
    fn stages(self) -> Option<Vec<JobStage>> {
        match self {
            Self::All => None,
            Self::Active => Some(vec![JobStage::Queued, JobStage::Reading, JobStage::Copying]),
            Self::Imported => Some(vec![JobStage::Imported]),
            Self::Duplicate => Some(vec![JobStage::Duplicate]),
            Self::Failed => Some(vec![JobStage::Failed]),
        }
    }
}

/// A job, as the activity view shows it.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct JobView {
    #[ts(type = "number")]
    pub id: i64,
    pub file_name: String,
    /// The primary file's full path in the source.
    pub source_path: String,
    /// Names of every file of the photo.
    pub files: Vec<String>,
    pub stage: JobStage,
    pub error: Option<String>,
    #[ts(type = "number | null")]
    pub photo_id: Option<i64>,
    /// UTC, ISO 8601.
    pub updated_at: String,
    /// For a failed photo, the stage it failed in (`reading` or `copying`).
    pub failed_stage: Option<JobStage>,
    /// For imported photos: whether the grid thumbnail exists.
    pub thumbnail: Option<bool>,
    /// For imported photos: analyses done and to do.
    pub analysis: Option<[usize; 2]>,
}

/// Arguments of `set_import_source_watch`.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SourceWatchArgs {
    #[ts(type = "number")]
    pub id: i64,
    pub watch: bool,
}

/// Arguments of `scan_import_sources`.
#[derive(Debug, Clone, Copy, Default, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
#[ts(export)]
pub struct ScanArgs {
    /// One source; default all of them.
    #[ts(optional, type = "number")]
    pub id: Option<i64>,
}

/// Arguments of `pipeline_jobs`.
#[derive(Debug, Clone, Copy, Default, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
#[ts(export)]
pub struct JobsArgs {
    #[ts(optional)]
    pub filter: Option<JobFilter>,
    /// 1–500, default 100.
    #[ts(optional)]
    pub limit: Option<usize>,
    /// Jobs older than this id (paging).
    #[ts(optional, type = "number")]
    pub before: Option<i64>,
}

/// Arguments of `pipeline_log`.
#[derive(Debug, Clone, Copy, Default, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
#[ts(export)]
pub struct LogArgs {
    /// Default `info` (everything).
    #[ts(optional)]
    pub min_level: Option<LogLevel>,
    /// 1–1000, default 200.
    #[ts(optional)]
    pub limit: Option<usize>,
    #[ts(optional, type = "number")]
    pub before: Option<i64>,
}

/// Arguments of `retry_failed_imports`.
#[derive(Debug, Clone, Default, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
#[ts(export)]
pub struct RetryArgs {
    /// Some failed jobs; default all.
    #[ts(optional, type = "number[]")]
    pub ids: Option<Vec<i64>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PipelineError {
    Invalid(String),
    Catalog(CatalogError),
}

impl fmt::Display for PipelineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(m) => f.write_str(m),
            Self::Catalog(e) => e.fmt(f),
        }
    }
}

impl From<CatalogError> for PipelineError {
    fn from(e: CatalogError) -> Self {
        Self::Catalog(e)
    }
}

/// What the background threads share.
#[derive(Default)]
struct Shared {
    /// Sources to scan (`None` in the set means all).
    scan_requests: HashSet<Option<i64>>,
    /// Set when new jobs may be waiting.
    work: bool,
    active: Option<ActiveJob>,
    paused: Option<String>,
    /// Watched sources by folder, for change notifications.
    watched: Vec<(PathBuf, i64)>,
    schedule: Option<Schedule>,
}

/// Runs the pipeline on two background threads: a scanner and a worker.
pub struct ImportPipeline {
    deps: PipelineDeps,
    shared: Mutex<Shared>,
    signal: Condvar,
    scanning: AtomicBool,
    started: AtomicBool,
    /// Set by [`ImportPipeline::stop`]: the background threads exit.
    stopped: AtomicBool,
    log_writes: AtomicUsize,
    last_progress: Mutex<Option<Instant>>,
    /// Sizes of catalogued media files: only files of these sizes can be
    /// duplicates and need hashing before they are copied.
    media_sizes: Mutex<Option<HashSet<u64>>>,
    /// Called after a photo was catalogued (thumbnails, analysis, series).
    on_imported: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
    /// Set once started, for the watcher's callback.
    me: OnceLock<Weak<Self>>,
    /// One job at a time, so a command can import on its own thread
    /// while the worker runs.
    processing: Mutex<()>,
    /// Photos found but not yet offered: their files are still changing.
    settling: Mutex<Settling>,
}

impl fmt::Debug for ImportPipeline {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImportPipeline").finish_non_exhaustive()
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn modified_ns(fs: &dyn FileSystem, path: &Path) -> Option<i64> {
    nanos(fs.stamp(path).ok()?.modified)
}

fn nanos(time: Option<SystemTime>) -> Option<i64> {
    time.and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .and_then(|d| i64::try_from(d.as_nanos()).ok())
}

/// `path` as a key that names one file: on Windows, where names ignore
/// case and either slash separates, folded to lowercase with `/`.
fn path_key(path: &Path) -> String {
    let s = path.to_string_lossy();
    if cfg!(windows) {
        s.to_lowercase().replace('\\', "/")
    } else {
        s.into_owned()
    }
}

/// RAW if present, else the image, else the first file (none for a job
/// whose files are gone).
fn primary(files: &[JobFile]) -> Option<&JobFile> {
    files
        .iter()
        .find(|f| f.format == MediaFormat::Raw)
        .or_else(|| files.iter().find(|f| f.format.role() != AssetRole::Sidecar))
        .or_else(|| files.first())
}

/// The path that names a job: its primary file's.
fn job_path(files: &[JobFile]) -> &Path {
    primary(files).map_or(Path::new(""), |f| f.path.as_path())
}

impl ImportPipeline {
    pub fn new(deps: PipelineDeps) -> Self {
        Self {
            shared: Mutex::new(Shared::default()),
            signal: Condvar::new(),
            scanning: AtomicBool::new(false),
            started: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
            log_writes: AtomicUsize::new(0),
            last_progress: Mutex::new(None),
            media_sizes: Mutex::new(None),
            on_imported: Mutex::new(None),
            me: OnceLock::new(),
            processing: Mutex::new(()),
            settling: Mutex::new(Settling::new(deps.settle)),
            deps,
        }
    }

    /// Sets what runs after each catalogued photo.
    pub fn on_imported(&self, f: impl Fn() + Send + Sync + 'static) {
        *self.on_imported.lock().expect("hook lock") = Some(Box::new(f));
    }

    fn log(&self, level: LogLevel, job_id: Option<i64>, photo_id: Option<PhotoId>, message: &str) {
        let _ = self.deps.store.append_log(level, job_id, photo_id, message);
        if self.log_writes.fetch_add(1, Ordering::Relaxed) % 500 == 499 {
            let _ = self.deps.store.prune_log(LOG_KEEP);
        }
    }
}

#[cfg(test)]
mod tests;
