//! The real file system.

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;

use picturesque_app::ports::fs::{DirEntry, EntryKind, FileStamp, FileSystem, RenameError};
use picturesque_core::hash::ContentHash;

const BUFFER: usize = 1 << 20;

/// [`FileSystem`] backed by `std::fs`.
#[derive(Debug, Default, Clone, Copy)]
pub struct StdFileSystem;

impl FileSystem for StdFileSystem {
    fn probe_writable_dir(&self, path: &Path) -> Result<(), String> {
        let meta = std::fs::metadata(path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => "it does not exist".to_owned(),
            std::io::ErrorKind::PermissionDenied => "permission denied".to_owned(),
            _ => e.to_string(),
        })?;
        if !meta.is_dir() {
            return Err("it is not a folder".into());
        }
        // Permission bits do not tell the whole story (ACLs, read-only
        // mounts), so try creating a file.
        tempfile::Builder::new()
            .prefix(".picturesque-write-test")
            .tempfile_in(path)
            .map(drop)
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::PermissionDenied => "it is not writable".to_owned(),
                _ => format!("it is not writable ({e})"),
            })
    }

    fn list_dir(&self, path: &Path) -> Result<Vec<DirEntry>, String> {
        let read = std::fs::read_dir(path).map_err(|e| io_reason(&e))?;
        let mut entries = Vec::new();
        for entry in read {
            let entry = entry.map_err(|e| io_reason(&e))?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            let file =
                |meta: std::fs::Metadata| (EntryKind::File, meta.len(), meta.modified().ok());
            let (kind, size, modified) = if file_type.is_symlink() {
                // Follow links to files; never links to directories (loops).
                match std::fs::metadata(entry.path()) {
                    Ok(meta) if meta.is_file() => file(meta),
                    _ => (EntryKind::Other, 0, None),
                }
            } else if file_type.is_dir() {
                (EntryKind::Dir, 0, None)
            } else if file_type.is_file() {
                // On Windows the listing already holds these: no file is
                // opened.
                entry.metadata().map_or((EntryKind::File, 0, None), file)
            } else {
                (EntryKind::Other, 0, None)
            };
            entries.push(DirEntry {
                name,
                kind,
                size,
                modified,
            });
        }
        Ok(entries)
    }

    fn exists(&self, path: &Path) -> bool {
        std::fs::symlink_metadata(path).is_ok()
    }

    fn stamp(&self, path: &Path) -> Result<FileStamp, String> {
        let meta = std::fs::metadata(path).map_err(|e| io_reason(&e))?;
        Ok(FileStamp {
            size: meta.len(),
            modified: meta.modified().ok(),
        })
    }

    fn in_use(&self, path: &Path) -> bool {
        in_use(path)
    }

    fn read_range(&self, path: &Path, offset: u64, len: usize) -> Result<Vec<u8>, String> {
        let mut file = File::open(path).map_err(|e| io_reason(&e))?;
        file.seek(SeekFrom::Start(offset))
            .map_err(|e| io_reason(&e))?;
        let mut out = Vec::with_capacity(len);
        file.take(len as u64)
            .read_to_end(&mut out)
            .map_err(|e| io_reason(&e))?;
        Ok(out)
    }

    fn hash_file(&self, path: &Path) -> Result<(ContentHash, u64), String> {
        let file = File::open(path).map_err(|e| io_reason(&e))?;
        let mut hasher = blake3::Hasher::new();
        let size = std::io::copy(&mut BufReader::with_capacity(BUFFER, file), &mut hasher)
            .map_err(|e| io_reason(&e))?;
        Ok((ContentHash::from_bytes(*hasher.finalize().as_bytes()), size))
    }

    fn create_dir_all(&self, path: &Path) -> Result<(), String> {
        std::fs::create_dir_all(path).map_err(|e| io_reason(&e))
    }

    fn copy_hashing(&self, src: &Path, dst: &Path) -> Result<(ContentHash, u64), String> {
        let mut reader =
            BufReader::with_capacity(BUFFER, File::open(src).map_err(|e| io_reason(&e))?);
        let mut out = File::create_new(dst).map_err(|e| io_reason(&e))?;
        let mut copy = || -> std::io::Result<(ContentHash, u64)> {
            let mut hasher = blake3::Hasher::new();
            let mut buf = vec![0u8; BUFFER];
            let mut size = 0u64;
            loop {
                let n = reader.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
                out.write_all(&buf[..n])?;
                size += n as u64;
            }
            out.sync_all()?;
            Ok((ContentHash::from_bytes(*hasher.finalize().as_bytes()), size))
        };
        copy().map_err(|e| {
            // Never leave a partial copy behind (disk full, file locked).
            let _ = std::fs::remove_file(dst);
            io_reason(&e)
        })
    }

    fn rename_no_replace(&self, from: &Path, to: &Path) -> Result<(), RenameError> {
        move_no_replace(from, to).map_err(|e| rename_error(&e))
    }

    fn same_volume(&self, a: &Path, b: &Path) -> Result<bool, String> {
        Ok(volume(a)? == volume(b)?)
    }

    fn remove_file(&self, path: &Path) -> Result<(), String> {
        match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(io_reason(&e)),
            _ => Ok(()),
        }
    }

    fn available_space(&self, path: &Path) -> Result<u64, String> {
        fs4::available_space(path).map_err(|e| io_reason(&e))
    }
}

/// Renames `from` to `to` in one step that fails if `to` exists:
/// `MoveFileExW` without `MOVEFILE_REPLACE_EXISTING` (std's rename always
/// replaces on Windows) and without `MOVEFILE_COPY_ALLOWED`, so another
/// volume is an error, not a copy. Works on read-only files.
#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "std has no rename that refuses to replace on Windows; see ADR-0020"
)]
fn move_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};
    let wide = |p: &Path| -> Vec<u16> { p.as_os_str().encode_wide().chain([0]).collect() };
    let (from, to) = (wide(from), wide(to));
    // SAFETY: both are NUL-terminated UTF-16 strings that outlive the call,
    // which only reads them.
    let moved = unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH) };
    if moved == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// A hard link fails atomically if `to` exists; then `from` is unlinked.
/// Never falls back to `rename`, which replaces. The app ships on Windows
/// only; this keeps tests and development builds safe elsewhere.
#[cfg(not(windows))]
fn move_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::hard_link(from, to)?;
    std::fs::remove_file(from).inspect_err(|_| {
        // `from` cannot be removed: undo the link, so the file is in one
        // place only.
        let _ = std::fs::remove_file(to);
    })
}

/// Whether another program has `path` open for writing: opening it while
/// sharing only reading fails with a sharing violation then (Explorer,
/// robocopy and tethering software keep the file open until the copy is
/// done, even after setting its full size).
#[cfg(windows)]
fn in_use(path: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
    std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
        .is_err_and(|e| is_locked(&e))
}

/// Unix has no sharing modes to tell a writer by.
#[cfg(not(windows))]
fn in_use(_path: &Path) -> bool {
    false
}

/// ERROR_FILE_EXISTS, ERROR_ALREADY_EXISTS and ERROR_NOT_SAME_DEVICE.
const ERROR_FILE_EXISTS: i32 = 80;
const ERROR_ALREADY_EXISTS: i32 = 183;
const ERROR_NOT_SAME_DEVICE: i32 = 17;

fn rename_error(e: &std::io::Error) -> RenameError {
    let os = if cfg!(windows) {
        e.raw_os_error()
    } else {
        None
    };
    match os {
        Some(ERROR_FILE_EXISTS | ERROR_ALREADY_EXISTS) => RenameError::Exists,
        Some(ERROR_NOT_SAME_DEVICE) => RenameError::CrossDevice,
        _ if e.kind() == std::io::ErrorKind::AlreadyExists => RenameError::Exists,
        _ if e.kind() == std::io::ErrorKind::CrossesDevices => RenameError::CrossDevice,
        _ => RenameError::Other(io_reason(e)),
    }
}

/// What identifies the volume holding the existing folder `path`: on Unix
/// its device number; on Windows the drive letter or the `\\server\share`
/// of its resolved path (links and junctions followed). Folders mounted
/// into another drive's folder tree and different names for one share
/// (a mapped drive and its UNC path) count as different volumes; the
/// rename that moves a file in reports those (`CrossDevice`).
fn volume(path: &Path) -> Result<String, String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(path)
            .map(|m| m.dev().to_string())
            .map_err(|e| io_reason(&e))
    }
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        let resolved = std::fs::canonicalize(path).map_err(|e| io_reason(&e))?;
        match resolved.components().next() {
            Some(Component::Prefix(p)) => Ok(match p.kind() {
                Prefix::Disk(d) | Prefix::VerbatimDisk(d) => {
                    format!("{}:", char::from(d).to_ascii_lowercase())
                }
                Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => format!(
                    "//{}/{}",
                    server.to_string_lossy().to_lowercase(),
                    share.to_string_lossy().to_lowercase()
                ),
                _ => p.as_os_str().to_string_lossy().to_lowercase(),
            }),
            _ => Err(format!("{} has no drive", path.display())),
        }
    }
}

fn io_reason(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => "it does not exist".to_owned(),
        std::io::ErrorKind::PermissionDenied => "permission denied".to_owned(),
        std::io::ErrorKind::StorageFull => "the disk is full".to_owned(),
        _ if is_locked(e) => "it is in use by another program".to_owned(),
        _ => e.to_string(),
    }
}

/// ERROR_SHARING_VIOLATION and ERROR_LOCK_VIOLATION: another program has
/// the file open.
fn is_locked(e: &std::io::Error) -> bool {
    cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_a_writable_directory_and_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();

        assert_eq!(StdFileSystem.probe_writable_dir(dir.path()), Ok(()));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn rejects_a_missing_path() {
        let dir = tempfile::tempdir().unwrap();

        assert_eq!(
            StdFileSystem.probe_writable_dir(&dir.path().join("nope")),
            Err("it does not exist".into())
        );
    }

    #[test]
    fn rejects_a_file() {
        let file = tempfile::NamedTempFile::new().unwrap();

        assert_eq!(
            StdFileSystem.probe_writable_dir(file.path()),
            Err("it is not a folder".into())
        );
    }

    #[cfg(unix)]
    #[test]
    fn rejects_a_read_only_directory() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o555)).unwrap();

        let result = StdFileSystem.probe_writable_dir(dir.path());

        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
        // Root ignores permission bits, so only assert when not root.
        if !is_root() {
            assert!(result.unwrap_err().contains("not writable"));
        }
    }

    #[test]
    fn copy_hashing_matches_hash_file_and_blake3() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src.bin");
        let data: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&src, &data).unwrap();

        let (copied_hash, size) = StdFileSystem
            .copy_hashing(&src, &dir.path().join("dst.bin"))
            .unwrap();

        assert_eq!(size, data.len() as u64);
        assert_eq!(copied_hash.as_bytes(), blake3::hash(&data).as_bytes());
        assert_eq!(
            StdFileSystem
                .hash_file(&dir.path().join("dst.bin"))
                .unwrap(),
            (copied_hash, size)
        );
    }

    #[test]
    fn rename_no_replace_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b, c) = (
            dir.path().join("a"),
            dir.path().join("b"),
            dir.path().join("c"),
        );
        std::fs::write(&a, b"a").unwrap();
        std::fs::write(&b, b"b").unwrap();

        assert_eq!(
            StdFileSystem.rename_no_replace(&a, &b),
            Err(RenameError::Exists)
        );
        assert_eq!(std::fs::read(&b).unwrap(), b"b");
        assert_eq!(std::fs::read(&b).unwrap(), b"b");
        assert_eq!(std::fs::read(&a).unwrap(), b"a");
        assert_eq!(StdFileSystem.rename_no_replace(&a, &c), Ok(()));
        assert!(!a.exists());
        assert_eq!(std::fs::read(&c).unwrap(), b"a");
    }

    #[test]
    fn rename_no_replace_never_overwrites_a_read_only_file() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::write(&a, b"a").unwrap();
        std::fs::write(&b, b"b").unwrap();
        let mut ro = std::fs::metadata(&b).unwrap().permissions();
        ro.set_readonly(true);
        std::fs::set_permissions(&b, ro.clone()).unwrap();

        assert_eq!(
            StdFileSystem.rename_no_replace(&a, &b),
            Err(RenameError::Exists)
        );
        assert_eq!(std::fs::read(&b).unwrap(), b"b");
        assert_eq!(std::fs::read(&a).unwrap(), b"a");
        #[expect(clippy::permissions_set_readonly_false, reason = "test cleanup")]
        ro.set_readonly(false);
        std::fs::set_permissions(&b, ro).unwrap();
    }

    /// Cameras can mark files read-only; renaming them must still work.
    #[cfg(windows)]
    #[test]
    fn rename_no_replace_moves_a_read_only_file() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::write(&a, b"a").unwrap();
        let mut ro = std::fs::metadata(&a).unwrap().permissions();
        ro.set_readonly(true);
        std::fs::set_permissions(&a, ro).unwrap();

        assert_eq!(StdFileSystem.rename_no_replace(&a, &b), Ok(()));
        assert!(!a.exists());
        assert_eq!(std::fs::read(&b).unwrap(), b"a");
        let mut rw = std::fs::metadata(&b).unwrap().permissions();
        #[expect(clippy::permissions_set_readonly_false, reason = "test cleanup")]
        rw.set_readonly(false);
        std::fs::set_permissions(&b, rw).unwrap();
    }

    #[test]
    fn rename_errors_map_to_exists_and_cross_device() {
        use std::io::{Error, ErrorKind};
        let mut cases = vec![
            (Error::from(ErrorKind::AlreadyExists), RenameError::Exists),
            (
                Error::from(ErrorKind::CrossesDevices),
                RenameError::CrossDevice,
            ),
        ];
        if cfg!(windows) {
            cases.extend([
                (Error::from_raw_os_error(80), RenameError::Exists),
                (Error::from_raw_os_error(183), RenameError::Exists),
                (Error::from_raw_os_error(17), RenameError::CrossDevice),
            ]);
        }
        for (e, expected) in cases {
            assert_eq!(rename_error(&e), expected, "{e}");
        }
        assert!(matches!(
            rename_error(&Error::from(ErrorKind::NotFound)),
            RenameError::Other(_)
        ));
    }

    #[test]
    fn copy_hashing_never_replaces_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let (src, dst) = (dir.path().join("src"), dir.path().join("dst"));
        std::fs::write(&src, b"new").unwrap();
        std::fs::write(&dst, b"old").unwrap();

        assert!(StdFileSystem.copy_hashing(&src, &dst).is_err());
        assert_eq!(std::fs::read(&dst).unwrap(), b"old");
    }

    #[test]
    fn folders_of_one_temp_dir_share_a_volume() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();

        assert_eq!(StdFileSystem.same_volume(&a, &b), Ok(true));
        assert!(
            StdFileSystem
                .same_volume(&a, &dir.path().join("nope"))
                .is_err()
        );
    }

    #[test]
    fn reports_free_space() {
        let dir = tempfile::tempdir().unwrap();
        assert!(StdFileSystem.available_space(dir.path()).unwrap() > 0);
        // Windows answers for the drive even when the folder is missing.
        #[cfg(unix)]
        assert!(
            StdFileSystem
                .available_space(&dir.path().join("nope"))
                .is_err()
        );
    }

    #[test]
    fn a_file_open_for_writing_is_in_use_on_windows() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("IMG_1.JPG");
        let writer = File::create(&path).unwrap();
        assert_eq!(StdFileSystem.in_use(&path), cfg!(windows));
        drop(writer);
        assert!(!StdFileSystem.in_use(&path));
        // A reader does not make it in use.
        let _reader = File::open(&path).unwrap();
        assert!(!StdFileSystem.in_use(&path));
        assert!(!StdFileSystem.in_use(&dir.path().join("nope")));
    }

    #[test]
    fn reads_ranges_and_tells_a_whole_jpeg() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.jpg");
        let mut whole = vec![0xFF, 0xD8];
        whole.extend((0..100_000u32).map(|i| (i % 200) as u8));
        whole.extend([0xFF, 0xD9, 0, 0]);
        // (bytes, complete)
        let cases: [(&[u8], bool); 3] = [
            (&whole, true),
            (&whole[..whole.len() - 4], false),
            (&whole[2..], false),
        ];
        for (bytes, complete) in cases {
            std::fs::write(&path, bytes).unwrap();
            let size = bytes.len() as u64;
            assert_eq!(
                picturesque_app::ports::fs::jpeg_complete(&StdFileSystem, &path, size),
                Ok(complete),
                "{size} bytes"
            );
        }
        assert_eq!(StdFileSystem.read_range(&path, 2, 3).unwrap(), whole[4..7]);
        assert_eq!(
            StdFileSystem
                .read_range(&path, size_of(&path) - 1, 9)
                .unwrap(),
            [0]
        );
        assert!(
            StdFileSystem
                .read_range(&dir.path().join("nope"), 0, 2)
                .is_err()
        );
    }

    fn size_of(path: &Path) -> u64 {
        std::fs::metadata(path).unwrap().len()
    }

    #[test]
    fn remove_file_tolerates_missing_files() {
        let dir = tempfile::tempdir().unwrap();

        assert_eq!(StdFileSystem.remove_file(&dir.path().join("nope")), Ok(()));
    }

    #[cfg(unix)]
    fn is_root() -> bool {
        std::fs::metadata("/proc/self")
            .map(|m| std::os::unix::fs::MetadataExt::uid(&m) == 0)
            .unwrap_or(false)
    }
}
