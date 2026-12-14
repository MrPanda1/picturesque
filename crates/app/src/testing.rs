//! Test doubles shared by the app crate's unit tests.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use picturesque_core::hash::ContentHash;
use picturesque_core::media::MediaFormat;
use picturesque_core::metadata::CaptureMetadata;

use crate::ports::fs::{DirEntry, EntryKind, FileStamp, FileSystem, RenameError};
use crate::ports::metadata::MetadataReader;

/// Hash used by the fake: BLAKE3 is an infrastructure concern, so the
/// fake uses a simple, deterministic stand-in.
pub fn fake_hash(bytes: &[u8]) -> ContentHash {
    let mut out = [0u8; 32];
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for (i, slot) in out.iter_mut().enumerate() {
        for b in bytes.iter().chain([i as u8].iter()) {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        *slot = (h >> 24) as u8;
    }
    ContentHash::from_bytes(out)
}

/// Simulated power loss, shared by the file system and the catalog
/// fakes: once armed with [`Crash::after`]`(n)`, the first `n` writes
/// (file-system changes and journal or catalog writes) succeed and every
/// later one fails, as if the machine stopped there.
#[derive(Default)]
pub struct Crash(Mutex<(Option<usize>, usize)>);

impl Crash {
    /// Lets `n` more writes through, then fails all of them.
    pub fn after(&self, n: usize) {
        *self.0.lock().unwrap() = (Some(n), 0);
    }

    /// Lifts the crash (the app starts again) and returns how many writes
    /// were attempted since it was armed.
    pub fn restart(&self) -> usize {
        let (_, count) = std::mem::take(&mut *self.0.lock().unwrap());
        count
    }

    /// Whether the next write may happen; counts it.
    pub fn write(&self) -> Result<(), String> {
        let mut s = self.0.lock().unwrap();
        s.1 += 1;
        match s.0 {
            Some(limit) if s.1 > limit => Err("the power went off".into()),
            _ => Ok(()),
        }
    }
}

#[derive(Default)]
struct State {
    files: BTreeMap<PathBuf, (Vec<u8>, SystemTime)>,
    dirs: BTreeSet<PathBuf>,
    symlinked_dirs: BTreeSet<PathBuf>,
    unreadable: BTreeSet<PathBuf>,
    read_only: BTreeSet<PathBuf>,
    /// Files another program holds open: they can be read, but not moved
    /// or removed.
    locked: BTreeSet<PathBuf>,
    /// Files another program is still writing: in use, but readable.
    writing: BTreeSet<PathBuf>,
    /// Files that cannot be removed (permission denied), but can be read.
    undeletable: BTreeSet<PathBuf>,
    /// Roots of volumes other than the default one: renames between
    /// volumes fail with `CrossDevice`.
    volumes: Vec<PathBuf>,
    /// Free space; `None` is unlimited. Copies use it up.
    space: Option<u64>,
    /// Free space cannot be read (copies still use it up).
    space_unknown: bool,
    clock: u64,
}

impl State {
    fn volume(&self, path: &Path) -> Option<&PathBuf> {
        self.volumes
            .iter()
            .filter(|v| path.starts_with(v))
            .max_by_key(|v| v.components().count())
    }

    fn read_only(&self, path: &Path) -> bool {
        self.read_only.iter().any(|d| path.starts_with(d))
    }
}

/// In-memory file system with failure injection. Paths are absolute.
#[derive(Default)]
pub struct MemFs {
    state: Mutex<State>,
    pub crash: Arc<Crash>,
    /// Runs once, at the next directory listing, before it lists.
    on_list: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl MemFs {
    pub fn new() -> Self {
        Self::default()
    }

    /// Makes `root` a volume of its own.
    pub fn volume(self, root: &str) -> Self {
        self.state.lock().unwrap().volumes.push(PathBuf::from(root));
        self
    }

    /// Marks a file as held open by another program (or releases it).
    pub fn set_locked(&self, path: &str, locked: bool) {
        let mut s = self.state.lock().unwrap();
        if locked {
            s.locked.insert(PathBuf::from(path));
        } else {
            s.locked.remove(Path::new(path));
        }
    }

    /// Marks a file as still being written by another program (or done).
    pub fn set_writing(&self, path: &str, writing: bool) {
        let mut s = self.state.lock().unwrap();
        if writing {
            s.writing.insert(PathBuf::from(path));
        } else {
            s.writing.remove(Path::new(path));
        }
    }

    /// Runs `f` once, at the next directory listing (something happening
    /// while a scan runs).
    pub fn on_next_list(&self, f: impl FnOnce() + Send + 'static) {
        *self.on_list.lock().unwrap() = Some(Box::new(f));
    }

    /// Makes removing `path` fail from now on.
    pub fn set_undeletable(&self, path: &str) {
        self.state
            .lock()
            .unwrap()
            .undeletable
            .insert(PathBuf::from(path));
    }

    /// Makes a folder read-only from now on (or writable again).
    pub fn set_read_only(&self, path: &str, read_only: bool) {
        let mut s = self.state.lock().unwrap();
        if read_only {
            s.read_only.insert(PathBuf::from(path));
        } else {
            s.read_only.remove(Path::new(path));
        }
    }

    /// Every file with its contents, for comparing states.
    pub fn snapshot(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let s = self.state.lock().unwrap();
        s.files
            .iter()
            .map(|(p, (b, _))| (p.clone(), b.clone()))
            .collect()
    }

    fn add_dir(state: &mut State, path: &Path) {
        let mut p = Some(path);
        while let Some(dir) = p {
            if dir.as_os_str().is_empty() {
                break;
            }
            state.dirs.insert(dir.to_path_buf());
            p = dir.parent();
        }
    }

    pub fn file(self, path: &str, bytes: &[u8]) -> Self {
        self.write(Path::new(path), bytes);
        self
    }

    pub fn dir(self, path: &str) -> Self {
        Self::add_dir(&mut self.state.lock().unwrap(), Path::new(path));
        self
    }

    pub fn symlinked_dir(self, path: &str) -> Self {
        let mut s = self.state.lock().unwrap();
        Self::add_dir(&mut s, Path::new(path).parent().unwrap());
        s.symlinked_dirs.insert(PathBuf::from(path));
        drop(s);
        self
    }

    pub fn unreadable(self, path: &str) -> Self {
        self.state
            .lock()
            .unwrap()
            .unreadable
            .insert(PathBuf::from(path));
        self
    }

    /// Makes a folder unreadable from now on (permissions changed).
    pub fn set_unreadable(&self, path: &str) {
        self.state
            .lock()
            .unwrap()
            .unreadable
            .insert(PathBuf::from(path));
    }

    /// Makes a folder readable again.
    pub fn set_readable(&self, path: &str) {
        self.state
            .lock()
            .unwrap()
            .unreadable
            .remove(Path::new(path));
    }

    pub fn read_only(self, path: &str) -> Self {
        self.state
            .lock()
            .unwrap()
            .read_only
            .insert(PathBuf::from(path));
        self
    }

    /// Deletes a file (as if removed outside the app).
    pub fn delete(&self, path: &Path) {
        self.state.lock().unwrap().files.remove(path);
    }

    /// Removes a folder and everything in it (a card taken out).
    pub fn delete_dir(&self, path: &Path) {
        let mut s = self.state.lock().unwrap();
        s.dirs.retain(|d| !d.starts_with(path));
        s.files.retain(|f, _| !f.starts_with(path));
    }

    pub fn write(&self, path: &Path, bytes: &[u8]) {
        let mut s = self.state.lock().unwrap();
        s.clock += 1;
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(s.clock);
        Self::add_dir(&mut s, path.parent().unwrap());
        s.files.insert(path.to_path_buf(), (bytes.to_vec(), time));
    }

    pub fn read(&self, path: &Path) -> Option<Vec<u8>> {
        self.state
            .lock()
            .unwrap()
            .files
            .get(path)
            .map(|(b, _)| b.clone())
    }

    /// All file paths under `dir`, sorted.
    pub fn files_under(&self, dir: &Path) -> Vec<PathBuf> {
        self.state
            .lock()
            .unwrap()
            .files
            .keys()
            .filter(|p| p.starts_with(dir))
            .cloned()
            .collect()
    }

    /// Limits free space (`None`: unlimited); copies that do not fit fail.
    pub fn set_space(&self, bytes: Option<u64>) {
        self.state.lock().unwrap().space = bytes;
    }

    /// Makes free space unreadable, so only the copy itself finds the
    /// disk full.
    pub fn set_space_unknown(&self) {
        self.state.lock().unwrap().space_unknown = true;
    }
}

impl FileSystem for MemFs {
    fn probe_writable_dir(&self, path: &Path) -> Result<(), String> {
        let s = self.state.lock().unwrap();
        if s.files.contains_key(path) {
            return Err("it is not a folder".into());
        }
        if !s.dirs.contains(path) {
            return Err("it does not exist".into());
        }
        if s.read_only(path) {
            return Err("it is not writable".into());
        }
        Ok(())
    }

    fn list_dir(&self, path: &Path) -> Result<Vec<DirEntry>, String> {
        let hook = self.on_list.lock().unwrap().take();
        if let Some(hook) = hook {
            hook();
        }
        let s = self.state.lock().unwrap();
        if s.unreadable.contains(path) {
            return Err("permission denied".into());
        }
        if !s.dirs.contains(path) {
            return Err("it does not exist".into());
        }
        let name = |p: &Path| p.file_name().unwrap().to_string_lossy().into_owned();
        let mut entries: Vec<DirEntry> = s
            .dirs
            .iter()
            .filter(|d| d.parent() == Some(path))
            .map(|d| DirEntry {
                name: name(d),
                kind: EntryKind::Dir,
                size: 0,
                modified: None,
            })
            .collect();
        entries.extend(
            s.symlinked_dirs
                .iter()
                .filter(|d| d.parent() == Some(path))
                .map(|d| DirEntry {
                    name: name(d),
                    kind: EntryKind::Other,
                    size: 0,
                    modified: None,
                }),
        );
        entries.extend(
            s.files
                .iter()
                .filter(|(f, _)| f.parent() == Some(path))
                .map(|(f, (b, t))| DirEntry {
                    name: name(f),
                    kind: EntryKind::File,
                    size: b.len() as u64,
                    modified: Some(*t),
                }),
        );
        Ok(entries)
    }

    fn exists(&self, path: &Path) -> bool {
        let s = self.state.lock().unwrap();
        s.files.contains_key(path) || s.dirs.contains(path)
    }

    fn stamp(&self, path: &Path) -> Result<FileStamp, String> {
        let s = self.state.lock().unwrap();
        let (bytes, time) = s.files.get(path).ok_or("it does not exist")?;
        Ok(FileStamp {
            size: bytes.len() as u64,
            modified: Some(*time),
        })
    }

    fn in_use(&self, path: &Path) -> bool {
        let s = self.state.lock().unwrap();
        s.locked.contains(path) || s.writing.contains(path)
    }

    fn read_range(&self, path: &Path, offset: u64, len: usize) -> Result<Vec<u8>, String> {
        let bytes = self.read(path).ok_or("it does not exist")?;
        let start = usize::try_from(offset)
            .unwrap_or(usize::MAX)
            .min(bytes.len());
        Ok(bytes[start..bytes.len().min(start.saturating_add(len))].to_vec())
    }

    fn hash_file(&self, path: &Path) -> Result<(ContentHash, u64), String> {
        let bytes = self.read(path).ok_or("it does not exist")?;
        Ok((fake_hash(&bytes), bytes.len() as u64))
    }

    fn create_dir_all(&self, path: &Path) -> Result<(), String> {
        if self.exists(path) {
            return Ok(());
        }
        self.crash.write()?;
        let mut s = self.state.lock().unwrap();
        if s.read_only(path) {
            return Err("permission denied".into());
        }
        Self::add_dir(&mut s, path);
        Ok(())
    }

    fn copy_hashing(&self, src: &Path, dst: &Path) -> Result<(ContentHash, u64), String> {
        let crashed = self.crash.write();
        let mut s = self.state.lock().unwrap();
        if s.files.contains_key(dst) {
            return Err("the destination already exists".into());
        }
        let bytes = s
            .files
            .get(src)
            .map(|(b, _)| b.clone())
            .ok_or("it does not exist")?;
        if !s.dirs.contains(dst.parent().unwrap()) {
            return Err("it does not exist".into());
        }
        if s.read_only(dst) {
            return Err("permission denied".into());
        }
        let insert = |s: &mut State, bytes: &[u8]| {
            s.clock += 1;
            let time = SystemTime::UNIX_EPOCH + Duration::from_secs(s.clock);
            s.files.insert(dst.to_path_buf(), (bytes.to_vec(), time));
        };
        if let Err(e) = crashed {
            // The machine stopped halfway: a partial file is left.
            insert(&mut s, &bytes[..bytes.len() / 2]);
            return Err(e);
        }
        if let Some(space) = s.space.as_mut() {
            if (bytes.len() as u64) > *space {
                return Err("the disk is full".into());
            }
            *space -= bytes.len() as u64;
        }
        insert(&mut s, &bytes);
        Ok((fake_hash(&bytes), bytes.len() as u64))
    }

    fn rename_no_replace(&self, from: &Path, to: &Path) -> Result<(), RenameError> {
        self.crash.write().map_err(RenameError::Other)?;
        let mut s = self.state.lock().unwrap();
        if s.files.contains_key(to) {
            return Err(RenameError::Exists);
        }
        if !s.files.contains_key(from) {
            return Err(RenameError::Other("it does not exist".into()));
        }
        if s.volume(from) != s.volume(to) {
            return Err(RenameError::CrossDevice);
        }
        if s.locked.contains(from) {
            return Err(RenameError::Other("it is in use by another program".into()));
        }
        if s.read_only(from) || s.read_only(to) {
            return Err(RenameError::Other("permission denied".into()));
        }
        if !s.dirs.contains(to.parent().unwrap()) {
            return Err(RenameError::Other("it does not exist".into()));
        }
        let file = s.files.remove(from).expect("checked above");
        s.files.insert(to.to_path_buf(), file);
        Ok(())
    }

    fn remove_file(&self, path: &Path) -> Result<(), String> {
        if !self.exists(path) {
            return Ok(());
        }
        self.crash.write()?;
        let mut s = self.state.lock().unwrap();
        if s.read_only(path) {
            return Err("read-only file system".into());
        }
        if s.locked.contains(path) {
            return Err("it is in use by another program".into());
        }
        if s.undeletable.contains(path) {
            return Err("permission denied".into());
        }
        if let Some((bytes, _)) = s.files.remove(path)
            && let Some(space) = s.space.as_mut()
        {
            *space += bytes.len() as u64;
        }
        Ok(())
    }

    fn same_volume(&self, a: &Path, b: &Path) -> Result<bool, String> {
        let s = self.state.lock().unwrap();
        Ok(s.volume(a) == s.volume(b))
    }

    fn available_space(&self, _path: &Path) -> Result<u64, String> {
        let s = self.state.lock().unwrap();
        if s.space_unknown {
            return Err("unknown".into());
        }
        Ok(s.space.unwrap_or(u64::MAX))
    }
}

/// Metadata reader returning canned metadata per path; files not listed
/// get empty metadata, and listed failures return an error.
#[derive(Default)]
pub struct FakeMetadata {
    pub by_path: HashMap<PathBuf, CaptureMetadata>,
    pub failing: Vec<PathBuf>,
}

impl MetadataReader for FakeMetadata {
    fn read(&self, path: &Path, _format: MediaFormat) -> Result<CaptureMetadata, String> {
        if self.failing.iter().any(|p| p == path) {
            return Err("corrupt file".into());
        }
        Ok(self.by_path.get(path).cloned().unwrap_or_default())
    }
}

// --- Catalog, events -------------------------------------------------

use std::collections::HashSet as StdHashSet;

use picturesque_core::photo::{NewPhoto, Photo, PhotoId};

use crate::api::AppContext;
use crate::ports::catalog::{AnalyzerId, CatalogError, PhotoCatalog};
use crate::ports::events::{AppEvent, EventSink};
use crate::ports::journal::{
    FileState, FileStep, NewOperation, Operation, OperationJournal, OperationKind, OperationState,
};
use crate::settings::tests::MemorySettings;

/// Photos kept in memory, with the catalog's one-copy rule for media.
#[derive(Default)]
pub struct MemoryCatalog {
    pub photos: Mutex<Vec<Photo>>,
    /// (photo, analyzer) → (version, result).
    pub analysis: Mutex<HashMap<(PhotoId, String), (u32, serde_json::Value)>>,
    pub series_edits: Mutex<HashMap<PhotoId, picturesque_core::series::SeriesEdit>>,
    pub series: Mutex<Vec<crate::ports::catalog::StoredSeries>>,
    pub best_choices: Mutex<Vec<PhotoId>>,
    /// Combined scores.
    pub scores: Mutex<HashMap<PhotoId, crate::ports::catalog::PhotoScore>>,
    /// Writes of photos and analysis fail as if the disk were full.
    pub full: std::sync::atomic::AtomicBool,
    /// The operation journal.
    pub operations: Mutex<Vec<Operation>>,
    /// Journaling a file step as reaching this state fails (the database
    /// is unavailable for that write).
    pub fail_set_file: Mutex<Option<FileState>>,
    /// Shared with the file system in a [`TestWorld`]: journal writes and
    /// photo removals count as writes.
    pub crash: Arc<Crash>,
    /// The highest photo id given: like the catalog, ids are never reused.
    pub last_id: std::sync::atomic::AtomicI64,
}

fn crashed(e: String) -> CatalogError {
    CatalogError::Storage(e)
}

impl OperationJournal for MemoryCatalog {
    fn begin(&self, op: &NewOperation) -> Result<i64, CatalogError> {
        self.crash.write().map_err(crashed)?;
        let mut ops = self.operations.lock().unwrap();
        let id = ops.len() as i64 + 1;
        // Sortable as text, like the catalog's, and never going back in
        // time; tests set their own.
        let at = format!("2026-01-01T00:{:02}:{:02}Z", id / 60 % 60, id % 60);
        let at = ops
            .last()
            .map_or(at.clone(), |o| o.created_at.clone().max(at));
        ops.push(Operation {
            id,
            kind: op.kind,
            state: OperationState::Running,
            undoes: op.undoes,
            photo_id: op.photo_id,
            photo_name: op.photo_name.clone(),
            copies: op.copies,
            batch: op.batch,
            error: None,
            created_at: at.clone(),
            updated_at: at,
            files: op
                .files
                .iter()
                .map(|f| FileStep {
                    state: FileState::Planned,
                    ..f.clone()
                })
                .collect(),
        });
        Ok(id)
    }

    fn set_file(&self, op: i64, seq: u32, state: FileState) -> Result<(), CatalogError> {
        self.crash.write().map_err(crashed)?;
        if *self.fail_set_file.lock().unwrap() == Some(state) {
            return Err(CatalogError::Storage("the database is locked".into()));
        }
        let mut ops = self.operations.lock().unwrap();
        let file = ops
            .iter_mut()
            .find(|o| o.id == op)
            .and_then(|o| o.files.iter_mut().find(|f| f.seq == seq))
            .ok_or_else(|| CatalogError::Storage(format!("no file {op}/{seq}")))?;
        file.state = state;
        Ok(())
    }

    fn set_state(
        &self,
        op: i64,
        state: OperationState,
        error: Option<&str>,
    ) -> Result<(), CatalogError> {
        self.crash.write().map_err(crashed)?;
        let mut ops = self.operations.lock().unwrap();
        let o = ops
            .iter_mut()
            .find(|o| o.id == op)
            .ok_or_else(|| CatalogError::Storage(format!("no operation {op}")))?;
        o.state = state;
        o.error = error.map(str::to_owned);
        let undoes = (o.kind == OperationKind::Undo && state == OperationState::Committed)
            .then_some(o.undoes)
            .flatten();
        if let Some(target) = undoes.and_then(|t| ops.iter_mut().find(|o| o.id == t)) {
            target.state = OperationState::Undone;
        }
        Ok(())
    }

    fn operation(&self, id: i64) -> Result<Option<Operation>, CatalogError> {
        Ok(self
            .operations
            .lock()
            .unwrap()
            .iter()
            .find(|o| o.id == id)
            .cloned())
    }

    fn open_operations(&self) -> Result<Vec<Operation>, CatalogError> {
        Ok(self
            .operations
            .lock()
            .unwrap()
            .iter()
            .filter(|o| matches!(o.state, OperationState::Running | OperationState::Attention))
            .cloned()
            .collect())
    }

    fn last_undoable(&self) -> Result<Option<Operation>, CatalogError> {
        Ok(self
            .operations
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|o| {
                o.state == OperationState::Committed
                    && matches!(o.kind, OperationKind::Reject | OperationKind::Print)
            })
            .cloned())
    }

    fn committed_prints(
        &self,
        since: &str,
        before_id: Option<i64>,
        limit: usize,
    ) -> Result<Vec<Operation>, CatalogError> {
        Ok(self
            .operations
            .lock()
            .unwrap()
            .iter()
            .rev()
            .filter(|o| before_id.is_none_or(|b| o.id < b))
            // Like the catalog: stops at the first one older than `since`.
            .take_while(|o| o.created_at.as_str() >= since)
            .filter(|o| o.state == OperationState::Committed && o.kind == OperationKind::Print)
            .take(limit)
            .cloned()
            .collect())
    }

    fn step_counts(&self) -> Result<Vec<crate::ports::journal::StepCount>, CatalogError> {
        let mut counts: Vec<crate::ports::journal::StepCount> = Vec::new();
        for o in self.operations.lock().unwrap().iter() {
            for f in &o.files {
                match counts
                    .iter_mut()
                    .find(|c| (c.kind, c.action, c.state) == (o.kind, f.action, f.state))
                {
                    Some(c) => c.count += 1,
                    None => counts.push(crate::ports::journal::StepCount {
                        kind: o.kind,
                        action: f.action,
                        state: f.state,
                        count: 1,
                    }),
                }
            }
        }
        Ok(counts)
    }

    fn dst_used(&self, path: &Path) -> Result<bool, CatalogError> {
        // Windows paths do not differ by case.
        let same = |p: &Option<PathBuf>| {
            p.as_deref().is_some_and(|p| {
                picturesque_core::paths::relation(p, path, cfg!(windows))
                    == picturesque_core::paths::Relation::Same
            })
        };
        Ok(self
            .operations
            .lock()
            .unwrap()
            .iter()
            .any(|o| o.files.iter().any(|f| same(&f.dst) || same(&f.temp))))
    }
}

impl MemoryCatalog {
    fn check_space(&self) -> Result<(), CatalogError> {
        if self.full.load(std::sync::atomic::Ordering::Relaxed) {
            Err(CatalogError::Full)
        } else {
            Ok(())
        }
    }
}

impl MemoryCatalog {
    fn is_analyzed(&self, id: PhotoId, analyzer: AnalyzerId) -> bool {
        self.analysis
            .lock()
            .unwrap()
            .get(&(id, analyzer.name.to_owned()))
            .is_some_and(|(v, _)| *v == analyzer.version)
    }
}

impl PhotoCatalog for MemoryCatalog {
    fn insert_photo(&self, photo: &NewPhoto) -> Result<PhotoId, CatalogError> {
        self.check_space()?;
        let mut photos = self.photos.lock().unwrap();
        for asset in photo
            .assets
            .iter()
            .filter(|a| a.role() != picturesque_core::media::AssetRole::Sidecar)
        {
            let taken = photos.iter().flat_map(|p| p.assets.iter()).any(|a| {
                a.hash == asset.hash && a.role() != picturesque_core::media::AssetRole::Sidecar
            });
            if taken {
                return Err(CatalogError::Duplicate(asset.hash.to_string()));
            }
        }
        // Like the catalog: one asset per path.
        if let Some(a) = photo.assets.iter().find(|a| {
            photos
                .iter()
                .flat_map(|p| p.assets.iter())
                .any(|b| b.path == a.path)
        }) {
            return Err(CatalogError::Duplicate(a.path.display().to_string()));
        }
        let highest = photos.iter().map(|p| p.id.0).max().unwrap_or(0);
        let id = PhotoId(
            self.last_id
                .fetch_max(highest, std::sync::atomic::Ordering::Relaxed)
                .max(highest)
                + 1,
        );
        self.last_id
            .fetch_max(id.0, std::sync::atomic::Ordering::Relaxed);
        photos.push(Photo {
            id,
            metadata: photo.metadata.clone(),
            assets: photo.assets.clone(),
        });
        Ok(id)
    }

    fn photo(&self, id: PhotoId) -> Result<Option<Photo>, CatalogError> {
        Ok(self
            .photos
            .lock()
            .unwrap()
            .iter()
            .find(|p| p.id == id)
            .cloned())
    }

    fn photo_with_media_hash(&self, hash: &ContentHash) -> Result<Option<PhotoId>, CatalogError> {
        Ok(self
            .photos
            .lock()
            .unwrap()
            .iter()
            .find(|p| {
                p.assets
                    .raw()
                    .into_iter()
                    .chain(p.assets.image())
                    .any(|a| a.hash == *hash)
            })
            .map(|p| p.id))
    }

    fn photo_count(&self) -> Result<u64, CatalogError> {
        Ok(self.photos.lock().unwrap().len() as u64)
    }

    fn all_photos(&self) -> Result<Vec<Photo>, CatalogError> {
        Ok(self.photos.lock().unwrap().clone())
    }

    fn set_dimensions(&self, id: PhotoId, width: u32, height: u32) -> Result<(), CatalogError> {
        let mut photos = self.photos.lock().unwrap();
        let photo = photos
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or_else(|| CatalogError::Storage("no photo".into()))?;
        photo.metadata.dimensions = Some((width, height));
        Ok(())
    }

    /// Only the photo-id filter, newest (or oldest) first, in one page;
    /// queries are tested in full against SQLite.
    fn query(
        &self,
        query: &crate::library::PhotoQuery,
    ) -> Result<crate::library::PhotoPage, CatalogError> {
        let mut photos: Vec<Photo> = self
            .photos
            .lock()
            .unwrap()
            .iter()
            .filter(|p| {
                query
                    .photo_ids
                    .as_ref()
                    .is_none_or(|ids| ids.contains(&p.id.0))
            })
            .cloned()
            .collect();
        photos.sort_by(|a, b| {
            let t = |p: &Photo| p.metadata.captured_at.map(|t| t.local);
            t(b).cmp(&t(a)).then(b.id.cmp(&a.id))
        });
        if query.sort == Some(crate::library::PhotoSort::CapturedAsc) {
            photos.reverse();
        }
        let summaries: Vec<crate::library::PhotoSummary> = photos
            .iter()
            .map(|p| crate::library::PhotoSummary {
                id: p.id.0,
                captured_at: None,
                day: None,
                camera: None,
                lens: None,
                width: None,
                height: None,
                has_raw: p.assets.raw().is_some(),
                has_image: p.assets.image().is_some(),
                file_name: String::new(),
                series_id: None,
                best_in_series: false,
                series_size: 0,
                quality: None,
                version: p.assets.display().hash.to_hex()[..12].to_owned(),
            })
            .collect();
        let total = summaries.len();
        Ok(crate::library::PhotoPage {
            photos: summaries,
            next_cursor: None,
            total,
        })
    }

    fn facets(
        &self,
        _filter: Option<&crate::library::PhotoQuery>,
    ) -> Result<crate::library::PhotoFacets, CatalogError> {
        Err(CatalogError::Storage(
            "facets are tested against SQLite".into(),
        ))
    }

    fn gear_usage(&self) -> Result<crate::stats::GearUsage, CatalogError> {
        Err(CatalogError::Storage(
            "statistics are tested against SQLite".into(),
        ))
    }

    fn remove_photo(&self, id: PhotoId) -> Result<(), CatalogError> {
        self.crash.write().map_err(crashed)?;
        self.check_space()?;
        self.photos.lock().unwrap().retain(|p| p.id != id);
        Ok(())
    }

    fn pending_analysis(
        &self,
        analyzers: &[AnalyzerId],
        limit: usize,
    ) -> Result<Vec<PhotoId>, CatalogError> {
        let mut photos: Vec<(bool, Option<chrono::NaiveDateTime>, PhotoId)> = self
            .photos
            .lock()
            .unwrap()
            .iter()
            .map(|p| {
                let time = p.metadata.captured_at.map(|t| t.local);
                (time.is_none(), time, p.id)
            })
            .collect();
        // Oldest first, undated last.
        photos.sort();
        Ok(photos
            .into_iter()
            .map(|(_, _, id)| id)
            .filter(|id| analyzers.iter().any(|a| !self.is_analyzed(*id, *a)))
            .take(limit)
            .collect())
    }

    fn analysis_progress(&self, analyzers: &[AnalyzerId]) -> Result<(usize, usize), CatalogError> {
        let total = self.photos.lock().unwrap().len();
        let pending = self.pending_analysis(analyzers, usize::MAX)?.len();
        Ok((pending, total))
    }

    fn analyzed(
        &self,
        id: PhotoId,
        analyzers: &[AnalyzerId],
    ) -> Result<Vec<AnalyzerId>, CatalogError> {
        Ok(analyzers
            .iter()
            .copied()
            .filter(|a| self.is_analyzed(id, *a))
            .collect())
    }

    fn store_analysis(
        &self,
        id: PhotoId,
        analyzer: AnalyzerId,
        result: &serde_json::Value,
    ) -> Result<(), CatalogError> {
        self.check_space()?;
        if self.photo(id)?.is_none() {
            return Err(CatalogError::Storage(format!("no photo {}", id.0)));
        }
        self.analysis.lock().unwrap().insert(
            (id, analyzer.name.to_owned()),
            (analyzer.version, result.clone()),
        );
        Ok(())
    }

    fn analysis(&self, id: PhotoId) -> Result<Vec<(String, u32, serde_json::Value)>, CatalogError> {
        let mut results: Vec<_> = self
            .analysis
            .lock()
            .unwrap()
            .iter()
            .filter(|((p, _), _)| *p == id)
            .map(|((_, name), (version, value))| (name.clone(), *version, value.clone()))
            .collect();
        results.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(results)
    }

    fn capture_times(&self) -> Result<Vec<(PhotoId, Option<chrono::NaiveDateTime>)>, CatalogError> {
        Ok(self
            .photos
            .lock()
            .unwrap()
            .iter()
            .map(|p| (p.id, p.metadata.captured_at.map(|t| t.local)))
            .collect())
    }

    fn analysis_results(
        &self,
        analyzer: AnalyzerId,
    ) -> Result<Vec<(PhotoId, serde_json::Value)>, CatalogError> {
        let mut results: Vec<_> = self
            .analysis
            .lock()
            .unwrap()
            .iter()
            .filter(|((_, name), (version, _))| {
                name == analyzer.name && *version == analyzer.version
            })
            .map(|((id, _), (_, value))| (*id, value.clone()))
            .collect();
        results.sort_by_key(|(id, _)| *id);
        Ok(results)
    }

    fn series_edits(
        &self,
    ) -> Result<Vec<(PhotoId, picturesque_core::series::SeriesEdit)>, CatalogError> {
        let mut edits: Vec<_> = self
            .series_edits
            .lock()
            .unwrap()
            .iter()
            .map(|(id, e)| (*id, *e))
            .collect();
        edits.sort_by_key(|(id, _)| *id);
        Ok(edits)
    }

    fn set_series_edit(
        &self,
        id: PhotoId,
        edit: Option<picturesque_core::series::SeriesEdit>,
    ) -> Result<(), CatalogError> {
        let mut edits = self.series_edits.lock().unwrap();
        match edit {
            Some(e) => {
                edits.insert(id, e);
            }
            None => {
                edits.remove(&id);
            }
        }
        Ok(())
    }

    fn replace_series(
        &self,
        series: &[crate::ports::catalog::StoredSeries],
    ) -> Result<(), CatalogError> {
        *self.series.lock().unwrap() = series.to_vec();
        Ok(())
    }

    fn series_of(
        &self,
        id: PhotoId,
    ) -> Result<Option<(PhotoId, crate::ports::catalog::StoredSeries)>, CatalogError> {
        Ok(self
            .series
            .lock()
            .unwrap()
            .iter()
            .find(|s| s.members.contains(&id))
            .map(|s| (s.members[0], s.clone())))
    }

    fn best_choices(&self) -> Result<Vec<PhotoId>, CatalogError> {
        Ok(self.best_choices.lock().unwrap().clone())
    }

    fn set_best_choice(&self, id: PhotoId, chosen: bool) -> Result<(), CatalogError> {
        let mut choices = self.best_choices.lock().unwrap();
        choices.retain(|c| *c != id);
        if chosen {
            choices.push(id);
        }
        Ok(())
    }

    fn replace_scores(
        &self,
        scores: &[crate::ports::catalog::PhotoScore],
    ) -> Result<(), CatalogError> {
        *self.scores.lock().unwrap() = scores.iter().map(|s| (s.id, *s)).collect();
        Ok(())
    }

    fn media_sizes(&self) -> Result<StdHashSet<u64>, CatalogError> {
        Ok(self
            .photos
            .lock()
            .unwrap()
            .iter()
            .flat_map(|p| {
                p.assets
                    .raw()
                    .into_iter()
                    .chain(p.assets.image())
                    .map(|a| a.size)
                    .collect::<Vec<_>>()
            })
            .collect())
    }
}

/// Records emitted events.
#[derive(Default)]
pub struct RecordedEvents(pub Mutex<Vec<AppEvent>>);

impl EventSink for RecordedEvents {
    fn emit(&self, event: &AppEvent) {
        self.0.lock().unwrap().push(event.clone());
    }
}

/// Decoder that writes a small marker file and records each call.
#[derive(Default)]
pub struct FakeDecoder {
    pub calls: Mutex<Vec<(PathBuf, u32)>>,
    /// The `upright` argument of each call.
    pub upright: Mutex<Vec<bool>>,
    /// Source size it reports, upright.
    pub source_size: Option<(u32, u32)>,
    pub fail: bool,
    pub fs: std::sync::OnceLock<Arc<MemFs>>,
}

impl crate::ports::images::ImageDecoder for FakeDecoder {
    fn render(
        &self,
        source: &Path,
        _format: MediaFormat,
        _orientation: picturesque_core::metadata::Orientation,
        upright: bool,
        max_edge: u32,
        dest: &Path,
    ) -> Result<crate::ports::images::Rendered, String> {
        self.calls
            .lock()
            .unwrap()
            .push((source.to_path_buf(), max_edge));
        self.upright.lock().unwrap().push(upright);
        if self.fail {
            return Err("unsupported image".into());
        }
        let fs = self.fs.get().expect("fake decoder needs the test fs");
        if !fs.exists(source) {
            return Err("it does not exist".into());
        }
        fs.write(dest, format!("jpeg {max_edge}").as_bytes());
        Ok(crate::ports::images::Rendered {
            width: max_edge,
            height: max_edge * 2 / 3,
            source_size: self.source_size,
        })
    }
}

/// Pixel loader returning a solid grey image of the requested size.
#[derive(Default)]
pub struct FakePixels {
    pub calls: Mutex<Vec<PathBuf>>,
    pub fail: bool,
}

impl crate::ports::pixels::PixelLoader for FakePixels {
    fn load(
        &self,
        path: &Path,
        max_edge: u32,
    ) -> Result<picturesque_core::pixels::RgbImage, String> {
        self.calls.lock().unwrap().push(path.to_path_buf());
        if self.fail {
            return Err("cannot decode".into());
        }
        Ok(picturesque_core::pixels::RgbImage::filled(
            max_edge,
            max_edge * 2 / 3,
            [128, 128, 128],
        ))
    }
}

/// Everything a test needs, with handles to inspect afterwards.
pub struct TestWorld {
    pub fs: Arc<MemFs>,
    pub settings: Arc<MemorySettings>,
    pub catalog: Arc<MemoryCatalog>,
    pub metadata: Arc<FakeMetadata>,
    pub events: Arc<RecordedEvents>,
    pub decoder: Arc<FakeDecoder>,
    pub pixels: Arc<FakePixels>,
    pub pipeline: Arc<MemoryPipelineStore>,
    pub watcher: Arc<FakeWatcher>,
}

/// Records what is watched; tests report changes with [`FakeWatcher::touch`].
#[derive(Default)]
pub struct FakeWatcher {
    state: Mutex<(Vec<PathBuf>, Option<crate::ports::watcher::ChangeHandler>)>,
    /// Folders that cannot be watched.
    pub failing: Mutex<Vec<PathBuf>>,
}

impl std::fmt::Debug for FakeWatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FakeWatcher").finish_non_exhaustive()
    }
}

impl FakeWatcher {
    pub fn folders(&self) -> Vec<PathBuf> {
        self.state.lock().unwrap().0.clone()
    }

    /// Reports a change in a watched folder.
    pub fn touch(&self, folder: &str) {
        let handler = self.state.lock().unwrap().1.clone();
        if let Some(handler) = handler {
            handler(Path::new(folder));
        }
    }
}

impl crate::ports::watcher::FolderWatcher for FakeWatcher {
    fn watch(
        &self,
        folders: &[PathBuf],
        changed: crate::ports::watcher::ChangeHandler,
    ) -> Vec<(PathBuf, String)> {
        *self.state.lock().unwrap() = (folders.to_vec(), Some(changed));
        let failing = self.failing.lock().unwrap();
        folders
            .iter()
            .filter(|f| failing.contains(f))
            .map(|f| (f.clone(), "too many watches".into()))
            .collect()
    }
}

impl TestWorld {
    pub fn new(fs: MemFs, metadata: FakeMetadata) -> Self {
        Self::with_decoder(fs, metadata, FakeDecoder::default())
    }

    pub fn with_decoder(fs: MemFs, metadata: FakeMetadata, decoder: FakeDecoder) -> Self {
        let fs = Arc::new(fs);
        let _ = decoder.fs.set(Arc::clone(&fs));
        let catalog = Arc::new(MemoryCatalog {
            crash: Arc::clone(&fs.crash),
            ..Default::default()
        });
        Self {
            decoder: Arc::new(decoder),
            pixels: Arc::default(),
            fs,
            settings: Arc::default(),
            catalog,
            metadata: Arc::new(metadata),
            events: Arc::default(),
            pipeline: Arc::default(),
            watcher: Arc::default(),
        }
    }

    /// An import pipeline over this world (not started).
    pub fn pipeline(&self) -> Arc<crate::pipeline::ImportPipeline> {
        self.pipeline_settling(Duration::ZERO)
    }

    /// A pipeline whose arriving files must stay unchanged for `settle`.
    pub fn pipeline_settling(&self, settle: Duration) -> Arc<crate::pipeline::ImportPipeline> {
        Arc::new(crate::pipeline::ImportPipeline::new(
            crate::pipeline::PipelineDeps {
                store: self.pipeline.clone(),
                catalog: self.catalog.clone(),
                settings: self.settings.clone(),
                fs: self.fs.clone(),
                metadata: self.metadata.clone(),
                events: self.events.clone(),
                watcher: self.watcher.clone(),
                journal: self.catalog.clone(),
                settle,
            },
        ))
    }

    pub fn context(&self) -> AppContext {
        AppContext {
            settings_store: self.settings.clone(),
            catalog: self.catalog.clone(),
            fs: self.fs.clone(),
            metadata: self.metadata.clone(),
            events: self.events.clone(),
            decoder: self.decoder.clone(),
            cache_dir: PathBuf::from("/cache"),
            pixels: self.pixels.clone(),
            analyzers: Vec::new(),
            pipeline_store: self.pipeline.clone(),
            watcher: self.watcher.clone(),
            journal: self.catalog.clone(),
            settle: Duration::ZERO,
        }
    }
}

/// Import sources, jobs and log kept in memory.
#[derive(Default)]
pub struct MemoryPipelineStore {
    state: Mutex<PipelineState>,
}

#[derive(Default)]
struct PipelineState {
    sources: Vec<crate::ports::pipeline::ImportSource>,
    jobs: Vec<(String, crate::ports::pipeline::Job)>,
    log: Vec<crate::ports::pipeline::LogEntry>,
    next_id: i64,
}

impl PipelineState {
    fn id(&mut self) -> i64 {
        self.next_id += 1;
        self.next_id
    }
}

impl MemoryPipelineStore {
    /// Every log message, oldest first.
    pub fn messages(&self) -> Vec<String> {
        self.state
            .lock()
            .unwrap()
            .log
            .iter()
            .map(|e| e.message.clone())
            .collect()
    }
}

impl crate::ports::pipeline::PipelineStore for MemoryPipelineStore {
    fn add_source(
        &self,
        path: &Path,
        watch: bool,
    ) -> Result<crate::ports::pipeline::ImportSource, CatalogError> {
        let mut s = self.state.lock().unwrap();
        if let Some(existing) = s.sources.iter().find(|x| x.path == path) {
            return Ok(existing.clone());
        }
        let id = s.id();
        let source = crate::ports::pipeline::ImportSource {
            id,
            path: path.to_path_buf(),
            watch,
            scanned_at: None,
            scan_error: None,
        };
        s.sources.push(source.clone());
        Ok(source)
    }

    fn sources(&self) -> Result<Vec<crate::ports::pipeline::ImportSource>, CatalogError> {
        Ok(self.state.lock().unwrap().sources.clone())
    }

    fn set_source_watch(&self, id: i64, watch: bool) -> Result<(), CatalogError> {
        let mut s = self.state.lock().unwrap();
        if let Some(source) = s.sources.iter_mut().find(|x| x.id == id) {
            source.watch = watch;
        }
        Ok(())
    }

    fn remove_source(&self, id: i64) -> Result<(), CatalogError> {
        let mut s = self.state.lock().unwrap();
        s.sources.retain(|x| x.id != id);
        s.jobs
            .retain(|(_, j)| j.source_id != Some(id) || j.stage.is_final());
        for (_, j) in &mut s.jobs {
            if j.source_id == Some(id) {
                j.source_id = None;
            }
        }
        Ok(())
    }

    fn record_scan(&self, id: i64, error: Option<&str>) -> Result<(), CatalogError> {
        let mut s = self.state.lock().unwrap();
        if let Some(source) = s.sources.iter_mut().find(|x| x.id == id) {
            source.scanned_at = Some("2026-10-14T10:00:00Z".into());
            source.scan_error = error.map(str::to_owned);
        }
        Ok(())
    }

    fn offer_job(
        &self,
        source_id: i64,
        key: &Path,
        files: &[crate::ports::pipeline::JobFile],
    ) -> Result<Option<i64>, CatalogError> {
        use crate::ports::pipeline::{Job, JobStage};
        let mut s = self.state.lock().unwrap();
        let key = key.display().to_string();
        if let Some(index) = s.jobs.iter().position(|(k, _)| *k == key) {
            let job = &mut s.jobs[index].1;
            if job.files == files || matches!(job.stage, JobStage::Reading | JobStage::Copying) {
                return Ok(None);
            }
            job.files = files.to_vec();
            if job.stage == JobStage::Queued {
                return Ok(None);
            }
            job.stage = JobStage::Queued;
            job.error = None;
            job.source_id = Some(source_id);
            return Ok(Some(job.id));
        }
        let id = s.id();
        s.jobs.push((
            key,
            Job {
                id,
                source_id: Some(source_id),
                files: files.to_vec(),
                stage: JobStage::Queued,
                photo_id: None,
                error: None,
                updated_at: "2026-10-14T10:00:00Z".into(),
                failed_stage: None,
            },
        ));
        Ok(Some(id))
    }

    fn next_job(&self) -> Result<Option<crate::ports::pipeline::Job>, CatalogError> {
        let s = self.state.lock().unwrap();
        Ok(s.jobs
            .iter()
            .map(|(_, j)| j)
            .filter(|j| j.stage == crate::ports::pipeline::JobStage::Queued)
            .min_by_key(|j| j.id)
            .cloned())
    }

    fn set_job_stage(
        &self,
        id: i64,
        stage: crate::ports::pipeline::JobStage,
        photo_id: Option<PhotoId>,
        error: Option<&str>,
    ) -> Result<(), CatalogError> {
        use crate::ports::pipeline::JobStage;
        let mut s = self.state.lock().unwrap();
        if let Some((_, job)) = s.jobs.iter_mut().find(|(_, j)| j.id == id) {
            job.failed_stage = (stage == JobStage::Failed).then_some(job.stage);
            job.stage = stage;
            job.photo_id = photo_id.or(job.photo_id);
            job.error = error.map(str::to_owned);
        }
        Ok(())
    }

    fn requeue_unfinished(&self) -> Result<usize, CatalogError> {
        use crate::ports::pipeline::JobStage;
        let mut s = self.state.lock().unwrap();
        let mut n = 0;
        for (_, job) in &mut s.jobs {
            if matches!(job.stage, JobStage::Reading | JobStage::Copying) {
                job.stage = JobStage::Queued;
                n += 1;
            }
        }
        Ok(n)
    }

    fn retry_failed(&self, ids: Option<&[i64]>) -> Result<usize, CatalogError> {
        use crate::ports::pipeline::JobStage;
        let mut s = self.state.lock().unwrap();
        let mut n = 0;
        for (_, job) in &mut s.jobs {
            if job.stage == JobStage::Failed && ids.is_none_or(|ids| ids.contains(&job.id)) {
                job.stage = JobStage::Queued;
                job.error = None;
                n += 1;
            }
        }
        Ok(n)
    }

    fn forget_photo_jobs(&self, photo: PhotoId) -> Result<(), CatalogError> {
        self.state
            .lock()
            .unwrap()
            .jobs
            .retain(|(_, j)| j.photo_id != Some(photo));
        Ok(())
    }

    fn job(&self, id: i64) -> Result<Option<crate::ports::pipeline::Job>, CatalogError> {
        let s = self.state.lock().unwrap();
        Ok(s.jobs.iter().map(|(_, j)| j).find(|j| j.id == id).cloned())
    }

    fn jobs(
        &self,
        stages: Option<&[crate::ports::pipeline::JobStage]>,
        limit: usize,
        before_id: Option<i64>,
    ) -> Result<Vec<crate::ports::pipeline::Job>, CatalogError> {
        let s = self.state.lock().unwrap();
        let mut jobs: Vec<_> = s
            .jobs
            .iter()
            .map(|(_, j)| j)
            .filter(|j| stages.is_none_or(|st| st.contains(&j.stage)))
            .filter(|j| before_id.is_none_or(|b| j.id < b))
            .cloned()
            .collect();
        jobs.sort_by_key(|j| std::cmp::Reverse(j.id));
        jobs.truncate(limit);
        Ok(jobs)
    }

    fn job_counts(&self) -> Result<Vec<(crate::ports::pipeline::JobStage, usize)>, CatalogError> {
        let s = self.state.lock().unwrap();
        let mut counts: HashMap<crate::ports::pipeline::JobStage, usize> = HashMap::new();
        for (_, job) in &s.jobs {
            *counts.entry(job.stage).or_default() += 1;
        }
        Ok(counts.into_iter().collect())
    }

    fn append_log(
        &self,
        level: crate::ports::pipeline::LogLevel,
        job_id: Option<i64>,
        photo_id: Option<PhotoId>,
        message: &str,
    ) -> Result<(), CatalogError> {
        let mut s = self.state.lock().unwrap();
        let id = s.id();
        s.log.push(crate::ports::pipeline::LogEntry {
            id,
            at: "2026-10-14T10:00:00Z".into(),
            level,
            job_id,
            photo_id: photo_id.map(|p| p.0),
            message: message.to_owned(),
        });
        Ok(())
    }

    fn log(
        &self,
        min_level: crate::ports::pipeline::LogLevel,
        limit: usize,
        before_id: Option<i64>,
    ) -> Result<Vec<crate::ports::pipeline::LogEntry>, CatalogError> {
        let rank = |l: crate::ports::pipeline::LogLevel| l as u8;
        let s = self.state.lock().unwrap();
        Ok(s.log
            .iter()
            .rev()
            .filter(|e| rank(e.level) >= rank(min_level))
            .filter(|e| before_id.is_none_or(|b| e.id < b))
            .take(limit)
            .cloned()
            .collect())
    }

    fn prune_log(&self, keep: usize) -> Result<(), CatalogError> {
        let mut s = self.state.lock().unwrap();
        let len = s.log.len();
        if len > keep {
            s.log.drain(..len - keep);
        }
        Ok(())
    }
}

mod mem_fs_tests {
    use super::*;

    #[test]
    fn renames_across_volumes_fail_and_change_nothing() {
        let fs = MemFs::new().volume("/d").file("/c/a", b"a").dir("/d/x");
        let before = fs.snapshot();

        assert_eq!(
            fs.rename_no_replace(Path::new("/c/a"), Path::new("/d/x/a")),
            Err(RenameError::CrossDevice)
        );
        assert_eq!(fs.snapshot(), before);
        assert_eq!(
            fs.same_volume(Path::new("/c"), Path::new("/d/x")),
            Ok(false)
        );
    }

    #[test]
    fn a_crash_stops_every_later_write_and_leaves_a_partial_copy() {
        let fs = MemFs::new().file("/c/a", b"abcd").dir("/c/x");
        fs.crash.after(1);

        assert!(
            fs.copy_hashing(Path::new("/c/a"), Path::new("/c/x/1"))
                .is_ok()
        );
        assert!(
            fs.copy_hashing(Path::new("/c/a"), Path::new("/c/x/2"))
                .is_err()
        );
        assert!(fs.remove_file(Path::new("/c/a")).is_err());
        assert_eq!(fs.read(Path::new("/c/x/2")).unwrap(), b"ab");
        assert_eq!(fs.crash.restart(), 3);
        assert!(fs.remove_file(Path::new("/c/a")).is_ok());
    }

    #[test]
    fn locked_and_read_only_files_stay_put() {
        let fs = MemFs::new().file("/c/a", b"a").dir("/c/x");
        fs.set_locked("/c/a", true);
        assert!(
            fs.rename_no_replace(Path::new("/c/a"), Path::new("/c/x/a"))
                .is_err()
        );
        assert!(fs.remove_file(Path::new("/c/a")).is_err());
        assert!(fs.hash_file(Path::new("/c/a")).is_ok());
        fs.set_locked("/c/a", false);
        fs.set_read_only("/c/x", true);
        assert!(
            fs.rename_no_replace(Path::new("/c/a"), Path::new("/c/x/a"))
                .is_err()
        );
        assert!(fs.exists(Path::new("/c/a")));
    }
}
