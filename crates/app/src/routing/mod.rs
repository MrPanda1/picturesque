//! Moving originals out of Review and back (ADR-0020): Print, Reject and
//! Undo, and finishing or cancelling a print that stopped halfway.
//!
//! Every action is an operation in the journal, with each file step
//! recorded before it happens. A photo's files move all or nothing: if one
//! cannot be moved, the ones already moved go back and the photo stays
//! where it was. Nothing is ever overwritten, and a source is never
//! removed before its copy is checked.

mod checks;
mod moves;
mod paper;
mod print;
mod printed;
mod recover;
mod reject;
mod reprint;
mod resolve;
mod undo;

pub use paper::{PaperStatus, PrintDay, PrintHistoryArgs, SetPaperArgs};
pub use printed::{PrintedArgs, PrintedPage, PrintedPhoto};

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use picturesque_core::grouping::base_name;
use picturesque_core::hash::ContentHash;
use picturesque_core::naming::unique_stem;
use picturesque_core::paths::{Relation, relation};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::ports::catalog::{CatalogError, PhotoCatalog};
use crate::ports::fs::FileSystem;
use crate::ports::journal::{OperationJournal, OperationKind};
use crate::ports::pipeline::PipelineStore;
use crate::ports::settings::SettingsStore;

/// Appended to a destination while a copy across drives is written. Not a
/// photo format, so scans skip it.
pub const PARTIAL: &str = ".picturesque-partial";

/// One operation at a time, across folder sessions: the journal is shared.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// Arguments of `reject_photo`.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct RejectArgs {
    #[ts(type = "number")]
    pub photo_id: i64,
}

/// What `reject_photo` did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct RejectResult {
    /// The journaled operation.
    #[ts(type = "number")]
    pub operation: i64,
    /// The photo's name in the Reject folder (another if the name was
    /// taken).
    pub file_name: String,
}

/// Arguments of `print_photo`.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PrintArgs {
    #[ts(type = "number")]
    pub photo_id: i64,
    /// From 1 to the maximum in Settings.
    pub copies: u32,
    /// Once printed, reject the other photos of its series (ADR-0023).
    #[serde(default)]
    pub reject_rest: bool,
}

/// Arguments of `reprint_photo`.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct ReprintArgs {
    /// The committed print (or reprint) whose JPEG is printed again.
    #[ts(type = "number")]
    pub operation: i64,
    /// From 1 to the maximum in Settings.
    pub copies: u32,
}

/// What `print_photo` (or finishing a print) did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct PrintResult {
    /// The journaled operation.
    #[ts(type = "number")]
    pub operation: i64,
    /// The copies' names in the Print folder.
    pub file_names: Vec<String>,
    /// The photo's name in the Completed folder (another if the name was
    /// taken); for a reprint, its name there, where it stays.
    pub completed_name: String,
    /// With `reject_rest`: the other photos of the series rejected, by
    /// their names in the Reject folder.
    pub rejected: Vec<String>,
    /// With `reject_rest`: why the rejects stopped, when one failed. The
    /// print stands; the photos not rejected are still in Review.
    pub not_rejected: Option<String>,
}

/// An operation that is not finished: interrupted (`running`) or waiting
/// for the operator (`attention`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct OpenOperation {
    #[ts(type = "number")]
    pub operation: i64,
    #[ts(type = "\"reject\" | \"print\" | \"undo\"")]
    pub kind: String,
    #[ts(type = "\"running\" | \"attention\"")]
    pub state: String,
    pub photo_name: String,
    /// A reprint: copies of a photo in Completed, which stays there.
    pub reprint: bool,
    /// For a print, how many copies were asked for.
    pub copies: Option<u32>,
    /// For a print, how many copies reached the Print folder.
    pub delivered: u32,
    /// What happened, for the operator.
    pub error: Option<String>,
}

/// What to do with an operation waiting for the operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ResolveAction {
    /// Send the copies that did not reach Print, then move the original
    /// to Completed.
    Finish,
    /// Remove our copies still in Print; the originals are not touched.
    Cancel,
    /// A reject or undo whose files the operator put back in place by
    /// hand: its files are checked again and it is closed (`failed`) or
    /// committed; refused while they are still not in one place. Not for
    /// a print.
    Dismiss,
}

/// Arguments of `resolve_operation`.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct ResolveArgs {
    #[ts(type = "number")]
    pub operation: i64,
    pub action: ResolveAction,
}

/// What `resolve_operation` did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ResolveResult {
    #[ts(type = "number")]
    pub operation: i64,
    /// Finish: every copy's name in Print. Cancel: empty.
    pub file_names: Vec<String>,
    /// Finish: the photo's name in Completed.
    pub completed_name: Option<String>,
    /// Our copies that may have reached Print but are not there as we
    /// wrote them: taken by the printer software (or being read by it).
    /// Cancel could not remove them; finish counts them as sent.
    pub consumed: Vec<String>,
}

/// What `undo_last` undid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct UndoResult {
    /// The undo operation.
    #[ts(type = "number")]
    pub operation: i64,
    /// What was undone.
    #[ts(type = "\"reject\" | \"print\"")]
    pub kind: String,
    /// A reprint was undone: its copies were removed and the photo stays
    /// in Completed (`restored` is its path there).
    pub reprint: bool,
    /// Where the photo is again (its main file).
    pub restored: String,
    /// The photo, catalogued again, when it is back in the open folder.
    #[ts(type = "number | null")]
    pub photo_id: Option<i64>,
    /// Print copies the printer software had already taken.
    pub consumed: Vec<String>,
    /// For a print that rejected the rest of its series: where those
    /// photos are again (their main files), undone with it.
    pub batch_restored: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoutingError {
    /// Nothing was done, or what was done was put back; the message says
    /// why and what to do.
    Failed(String),
    /// A print stopped after some copies reached Print, or before the
    /// original reached Completed: the operator finishes or cancels it
    /// (`resolve_operation`).
    Incomplete(String),
    /// The arguments are out of range.
    Invalid(String),
    NotFound(String),
    Storage(CatalogError),
}

impl fmt::Display for RoutingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Failed(m) | Self::Incomplete(m) | Self::Invalid(m) | Self::NotFound(m) => {
                f.write_str(m)
            }
            Self::Storage(e) => e.fmt(f),
        }
    }
}

impl From<CatalogError> for RoutingError {
    fn from(e: CatalogError) -> Self {
        Self::Storage(e)
    }
}

/// Prints and rejects photos, and undoes.
pub struct RoutingService {
    catalog: Arc<dyn PhotoCatalog>,
    pipeline: Arc<dyn PipelineStore>,
    fs: Arc<dyn FileSystem>,
    settings: Arc<dyn SettingsStore>,
    journal: Arc<dyn OperationJournal>,
}

impl fmt::Debug for RoutingService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RoutingService").finish_non_exhaustive()
    }
}

impl RoutingService {
    pub fn new(
        catalog: Arc<dyn PhotoCatalog>,
        pipeline: Arc<dyn PipelineStore>,
        fs: Arc<dyn FileSystem>,
        settings: Arc<dyn SettingsStore>,
        journal: Arc<dyn OperationJournal>,
    ) -> Self {
        Self {
            catalog,
            pipeline,
            fs,
            settings,
            journal,
        }
    }

    fn lock() -> MutexGuard<'static, ()> {
        // Poisoned by a panic in another operation: the journal, not the
        // lock, says what state its files are in.
        ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// No new action while an operation is unfinished: its files may be
    /// anywhere, and a print waiting for the operator could be printed
    /// twice.
    fn refuse_while_open(&self) -> Result<(), RoutingError> {
        let Some(op) = self.journal.open_operations()?.into_iter().next() else {
            return Ok(());
        };
        Err(RoutingError::Failed(match op.kind {
            OperationKind::Print => format!(
                "Finish or cancel the unfinished {} of {} first.",
                reprint::verb(&op),
                op.photo_name
            ),
            kind => format!(
                "The unfinished {} of {} needs attention first: {}",
                kind.as_str(),
                op.photo_name,
                op.error.as_deref().unwrap_or("it was interrupted.")
            ),
        }))
    }

    /// Whether `path` holds the file with `hash`.
    fn holds(&self, path: &Path, hash: &ContentHash) -> bool {
        matches!(self.fs.hash_file(path), Ok((h, _)) if h == *hash)
    }

    /// Removes `path` if it holds the file with `hash` (one of our own
    /// copies); `Ok(false)` when it is gone or is another file.
    fn remove_ours(&self, path: &Path, hash: &ContentHash) -> Result<bool, String> {
        if !self.holds(path, hash) {
            return Ok(false);
        }
        self.fs.remove_file(path).map(|()| true)
    }

    /// Destinations for a photo's files in `dirs`: their own names, or all
    /// with the same ` (n)` suffix when any is taken (on disk, as a
    /// partial copy, or by an operation not finished yet), so a pair and
    /// its sidecars keep matching names.
    fn free_names(&self, files: &[(PathBuf, String)]) -> Result<Vec<PathBuf>, CatalogError> {
        let pending: Vec<PathBuf> = self
            .journal
            .open_operations()?
            .into_iter()
            .flat_map(|op| op.files)
            .flat_map(|f| f.dst.into_iter().chain(f.temp))
            .collect();
        let used = |path: &Path| {
            self.fs.exists(path)
                || self.fs.exists(&partial(path))
                || pending
                    .iter()
                    .any(|p| relation(p, path, cfg!(windows)) == Relation::Same)
        };
        let split: Vec<(&Path, &str, &str)> = files
            .iter()
            .map(|(dir, name)| {
                let stem = base_name(name).unwrap_or(name);
                (dir.as_path(), stem, &name[stem.len()..])
            })
            .collect();
        let Some(&(_, first, _)) = split.first() else {
            return Ok(Vec::new());
        };
        let named = |extra: &str| -> Vec<PathBuf> {
            split
                .iter()
                .map(|(dir, stem, rest)| dir.join(format!("{stem}{extra}{rest}")))
                .collect()
        };
        let chosen = unique_stem(first, |candidate| {
            named(&candidate[first.len()..]).iter().any(|p| used(p))
        });
        Ok(named(&chosen[first.len()..]))
    }
}

/// Fails unless `path` still holds the file with `hash`.
fn check_unchanged(
    fs: &dyn FileSystem,
    path: &Path,
    hash: &ContentHash,
    gone: &str,
) -> Result<u64, String> {
    if !fs.exists(path) {
        return Err(format!("{} is no longer in {gone}", file_name(path)));
    }
    match fs.hash_file(path) {
        Ok((h, size)) if h == *hash => Ok(size),
        Ok(_) => Err(format!(
            "{} changed since it was shown; wait for it to be shown again",
            file_name(path)
        )),
        Err(reason) => Err(format!("{} cannot be read ({reason})", file_name(path))),
    }
}

/// Where a copy of `path` is written before it is renamed to `path`.
pub(crate) fn partial(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(PARTIAL);
    PathBuf::from(name)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
