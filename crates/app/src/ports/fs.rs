//! File-system capabilities used by use cases.

use std::path::Path;
use std::time::SystemTime;

use picturesque_core::hash::ContentHash;

/// Kind of a directory entry. Symbolic links are reported as what they
/// point to, except links to directories, which are [`EntryKind::Other`]
/// so scans cannot loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Dir,
    Other,
}

/// One entry of a directory listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntry {
    pub name: String,
    pub kind: EntryKind,
    /// Size in bytes for files; 0 otherwise.
    pub size: u64,
    /// Modification time for files, as listed (free on Windows).
    pub modified: Option<SystemTime>,
}

/// Size and modification time, used to notice a file changing between
/// planning and copying.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStamp {
    pub size: u64,
    pub modified: Option<SystemTime>,
}

/// Why a no-replace rename failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenameError {
    /// The destination already exists; nothing was changed.
    Exists,
    /// `from` and `to` are on different volumes; nothing was changed.
    /// Moving the file needs a copy, a check and a delete instead.
    CrossDevice,
    Other(String),
}

/// File-system checks and operations. Implemented on the real file system
/// in `picturesque-infra`; faked in tests. Error strings are
/// human-readable reasons.
pub trait FileSystem: Send + Sync {
    /// Succeeds if `path` is an existing directory that files can be
    /// created in.
    fn probe_writable_dir(&self, path: &Path) -> Result<(), String>;

    /// Lists a directory. Entries whose names are not valid UTF-8 are skipped.
    fn list_dir(&self, path: &Path) -> Result<Vec<DirEntry>, String>;

    fn exists(&self, path: &Path) -> bool;

    fn stamp(&self, path: &Path) -> Result<FileStamp, String>;

    /// Whether another program has `path` open for writing (a copy still
    /// running). Always false where the platform cannot tell.
    fn in_use(&self, path: &Path) -> bool;

    /// Up to `len` bytes of a file from `offset`; fewer at its end.
    fn read_range(&self, path: &Path, offset: u64, len: usize) -> Result<Vec<u8>, String>;

    /// BLAKE3 hash and size of a file's contents.
    fn hash_file(&self, path: &Path) -> Result<(ContentHash, u64), String>;

    fn create_dir_all(&self, path: &Path) -> Result<(), String>;

    /// Copies `src` to a new file `dst`, flushes it to disk, and returns
    /// the hash and size of the bytes read from `src`. Fails, changing
    /// nothing, if `dst` exists; on any other failure `dst` is removed.
    fn copy_hashing(&self, src: &Path, dst: &Path) -> Result<(ContentHash, u64), String>;

    /// Renames `from` to `to` atomically and never replaces a file: if
    /// `to` exists (even one created a moment before), it fails with
    /// [`RenameError::Exists`] and `to` is untouched; on different volumes
    /// it fails with [`RenameError::CrossDevice`]. Either the file is at
    /// `to` afterwards, or nothing changed. Read-only files can be renamed.
    fn rename_no_replace(&self, from: &Path, to: &Path) -> Result<(), RenameError>;

    /// Whether two existing folders are on the same volume, so a file
    /// renamed from one to the other never exists half-written.
    fn same_volume(&self, a: &Path, b: &Path) -> Result<bool, String>;

    /// Removes a file; succeeds if it does not exist.
    fn remove_file(&self, path: &Path) -> Result<(), String>;

    /// Bytes free for this user on the disk holding `path`.
    fn available_space(&self, path: &Path) -> Result<u64, String>;
}

/// How much of a JPEG's end is searched for its end-of-image marker.
const JPEG_TAIL: u64 = 64 * 1024;

/// Whether the JPEG `path` of `size` bytes looks whole: it starts with
/// the start-of-image marker and ends with the end-of-image marker (in its
/// last 64 KiB, as cameras may append data after it).
pub fn jpeg_complete(fs: &dyn FileSystem, path: &Path, size: u64) -> Result<bool, String> {
    let head = fs.read_range(path, 0, 2)?;
    let start = size.saturating_sub(JPEG_TAIL);
    let tail = fs.read_range(path, start, usize::try_from(size - start).unwrap_or(0))?;
    Ok(picturesque_core::media::jpeg_complete(&head, &tail))
}

/// Whether `path` names a folder independently of the working directory:
/// absolute, or on Windows also from the root of the current drive
/// (`\Photos`), as Windows resolves it the same way everywhere in the app.
pub fn is_absolute(path: &Path) -> bool {
    path.is_absolute() || (cfg!(windows) && path.has_root())
}
