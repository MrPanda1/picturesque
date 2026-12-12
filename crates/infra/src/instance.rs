//! One app per data folder: two instances would share the operation
//! journal, and the in-process lock in routing does not cover that.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;

/// Told to the operator when another instance holds the data folder.
pub const ALREADY_RUNNING: &str = "Picturesque is already running.";

/// Held for the life of the process; the operating system releases the
/// lock when the process ends, however it ends.
#[derive(Debug)]
pub struct InstanceLock(#[allow(dead_code)] File);

/// Takes the exclusive lock on `picturesque.lock` in `data_dir` (next to
/// the catalog), or fails with [`ALREADY_RUNNING`] if another instance
/// holds it.
pub fn lock_instance(data_dir: &Path) -> Result<InstanceLock, String> {
    let path = data_dir.join("picturesque.lock");
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(InstanceLock(file)),
        Err(TryLockError::WouldBlock) => Err(ALREADY_RUNNING.to_owned()),
        Err(TryLockError::Error(e)) => Err(format!("cannot lock {}: {e}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_instance_is_refused_until_the_first_ends() {
        let dir = tempfile::tempdir().unwrap();
        let first = lock_instance(dir.path()).unwrap();
        assert_eq!(lock_instance(dir.path()).unwrap_err(), ALREADY_RUNNING);
        drop(first);
        lock_instance(dir.path()).unwrap();
    }
}
