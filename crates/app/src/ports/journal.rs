//! The operation journal (ADR-0020): Print, Reject and Undo, and every
//! file step they take, recorded before the step happens so an operation
//! interrupted by a crash can be finished or rolled back.

use std::path::{Path, PathBuf};

use picturesque_core::hash::ContentHash;
use picturesque_core::photo::PhotoId;

use crate::ports::catalog::CatalogError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperationKind {
    Reject,
    Print,
    Undo,
}

impl OperationKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Reject => "reject",
            Self::Print => "print",
            Self::Undo => "undo",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [Self::Reject, Self::Print, Self::Undo]
            .into_iter()
            .find(|k| k.as_str() == name)
    }
}

/// Where an operation is. `running` and `attention` are open: recovery
/// looks at them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperationState {
    /// Started; its files may be anywhere between source and destination.
    Running,
    /// Every file is where it should be.
    Committed,
    /// Stopped before anything changed, or rolled back: every file is
    /// where it was.
    Failed,
    /// Stopped halfway and could not be rolled back; `error` says where
    /// each file is.
    Attention,
    /// A committed operation reversed by a committed undo.
    Undone,
}

impl OperationState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Committed => "committed",
            Self::Failed => "failed",
            Self::Attention => "attention",
            Self::Undone => "undone",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [
            Self::Running,
            Self::Committed,
            Self::Failed,
            Self::Attention,
            Self::Undone,
        ]
        .into_iter()
        .find(|s| s.as_str() == name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileAction {
    /// `src` ends up at `dst` (renamed, or copied, checked and deleted).
    Move,
    /// A copy of `src` ends up at `dst`; `src` stays.
    Copy,
    /// `src` is deleted.
    Remove,
}

impl FileAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Move => "move",
            Self::Copy => "copy",
            Self::Remove => "remove",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [Self::Move, Self::Copy, Self::Remove]
            .into_iter()
            .find(|a| a.as_str() == name)
    }
}

/// How far a file step got. Each state is written after the step it names
/// succeeded, so the files are never behind the journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FileState {
    /// Nothing done yet.
    Planned,
    /// A complete, checked copy is at `temp`.
    Staged,
    /// A complete, checked file is at `dst`; for a move across volumes,
    /// `src` may still be there too.
    Placed,
    /// Finished: for a move, `src` is gone.
    Done,
    /// Not done (rolled back, or nothing to do).
    Skipped,
}

impl FileState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Planned => "planned",
            Self::Staged => "staged",
            Self::Placed => "placed",
            Self::Done => "done",
            Self::Skipped => "skipped",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [
            Self::Planned,
            Self::Staged,
            Self::Placed,
            Self::Done,
            Self::Skipped,
        ]
        .into_iter()
        .find(|s| s.as_str() == name)
    }
}

/// One file step of an operation. Paths are absolute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileStep {
    /// Order within the operation, from 0.
    pub seq: u32,
    pub action: FileAction,
    pub src: PathBuf,
    /// Where a copy is written before it is renamed to `dst`.
    pub temp: Option<PathBuf>,
    /// `None` only for `Remove`.
    pub dst: Option<PathBuf>,
    /// Contents of `src` when planned.
    pub hash: ContentHash,
    pub size: u64,
    pub state: FileState,
}

/// An operation to start; its files start `planned`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewOperation {
    pub kind: OperationKind,
    /// For an undo, the operation it reverses.
    pub undoes: Option<i64>,
    pub photo_id: Option<PhotoId>,
    /// The photo's file name, for messages and history.
    pub photo_name: String,
    /// For a print, how many copies.
    pub copies: Option<u32>,
    /// For a reject a print made of the rest of its series: the print.
    /// Undo reverts the print and its batch together.
    pub batch: Option<i64>,
    pub files: Vec<FileStep>,
}

/// An operation as journaled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Operation {
    pub id: i64,
    pub kind: OperationKind,
    pub state: OperationState,
    pub undoes: Option<i64>,
    pub photo_id: Option<PhotoId>,
    pub photo_name: String,
    pub copies: Option<u32>,
    pub error: Option<String>,
    /// UTC, ISO 8601.
    pub created_at: String,
    pub updated_at: String,
    /// See [`NewOperation::batch`].
    pub batch: Option<i64>,
    /// In `seq` order.
    pub files: Vec<FileStep>,
}

impl Operation {
    /// The operation's group for Undo: its batch's print, or itself.
    pub fn batch_key(&self) -> i64 {
        self.batch.unwrap_or(self.id)
    }

    /// Whether this is a reprint: a `print` that writes copies of a photo
    /// already in Completed and moves nothing. It rests on the invariant
    /// that a normal print always moves its JPEG (to Completed), so a
    /// print without a `move` step can only be a reprint (ADR-0022). A
    /// reprint has no photo either: its photo left Review with the print.
    pub fn is_reprint(&self) -> bool {
        self.kind == OperationKind::Print
            && self.photo_id.is_none()
            && !self.files.iter().any(|f| f.action == FileAction::Move)
    }

    /// The JPEG a print copied, where it is once the print is committed,
    /// and its hash: for a reprint, the source of its copies (in
    /// Completed); for a normal print, where its JPEG moved. `None` for
    /// anything else.
    pub fn print_source(&self) -> Option<(&Path, ContentHash)> {
        if self.kind != OperationKind::Print {
            return None;
        }
        let copy = self.files.iter().find(|f| f.action == FileAction::Copy)?;
        if self.is_reprint() {
            return Some((copy.src.as_path(), copy.hash));
        }
        let moved = self
            .files
            .iter()
            .find(|f| f.action == FileAction::Move && f.src == copy.src)?;
        Some((moved.dst.as_deref()?, copy.hash))
    }
}

/// How many file steps of one kind of operation have one action and state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepCount {
    pub kind: OperationKind,
    pub action: FileAction,
    pub state: FileState,
    pub count: u64,
}

/// Stores the operation journal. Every write is durable when it returns:
/// files are moved on the strength of it.
pub trait OperationJournal: Send + Sync {
    /// Records a `running` operation with all its files `planned`, in one
    /// write; returns its id.
    fn begin(&self, op: &NewOperation) -> Result<i64, CatalogError>;

    fn set_file(&self, op: i64, seq: u32, state: FileState) -> Result<(), CatalogError>;

    /// Sets an operation's state and error (`None` clears it). Committing
    /// an undo also marks the operation it undoes `undone`, in the same
    /// write.
    fn set_state(
        &self,
        op: i64,
        state: OperationState,
        error: Option<&str>,
    ) -> Result<(), CatalogError>;

    fn operation(&self, id: i64) -> Result<Option<Operation>, CatalogError>;

    /// `running` and `attention` operations, oldest first.
    fn open_operations(&self) -> Result<Vec<Operation>, CatalogError>;

    /// The latest committed print or reject, the one Undo reverses next.
    fn last_undoable(&self) -> Result<Option<Operation>, CatalogError>;

    /// File steps counted by operation kind, action and state, over the
    /// whole journal (for the paper count, ADR-0024).
    fn step_counts(&self) -> Result<Vec<StepCount>, CatalogError>;

    /// Whether any journaled step writes to `path` (as `dst` or `temp`),
    /// so a new step never picks a name another one may still use.
    fn dst_used(&self, path: &Path) -> Result<bool, CatalogError>;

    /// Committed prints (reprints included) created at or after `since`
    /// (UTC, ISO 8601, compared as text) and, with `before_id`, with a
    /// smaller id; newest first, at most `limit`. Undone prints are not
    /// committed, so they never appear. Ids grow with time, so the
    /// journal may stop reading at the first operation older than `since`.
    fn committed_prints(
        &self,
        since: &str,
        before_id: Option<i64>,
        limit: usize,
    ) -> Result<Vec<Operation>, CatalogError>;
}
