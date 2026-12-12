//! Folder culled in place: photos whose files left the folder (moved or
//! deleted by another program) leave the catalog too. Only catalog rows
//! are removed, never files.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::{ImportPipeline, LogLevel, file_name};

impl ImportPipeline {
    /// Removes photos whose primary file is no longer in `root`, and forgets
    /// their import jobs (including duplicates of them) so those files are
    /// catalogued again if they come back or are still there. Returns how
    /// many photos were removed.
    ///
    /// Photos under a folder the scan could not read are kept: they may
    /// still be there. So are photos whose primary file is `busy`: an open
    /// operation is moving it.
    pub(super) fn drop_missing(
        &self,
        root: &Path,
        unreadable: &[PathBuf],
        busy: &HashSet<PathBuf>,
    ) -> usize {
        let Ok(photos) = self.deps.catalog.all_photos() else {
            return 0;
        };
        let mut removed = 0;
        for photo in photos {
            let path = root.join(&photo.assets.primary().path);
            if unreadable.iter().any(|dir| path.starts_with(dir))
                || busy.contains(&path)
                || self.deps.fs.exists(&path)
            {
                continue;
            }
            // Before the photo goes: the catalog unlinks its jobs then.
            let _ = self.deps.store.forget_photo_jobs(photo.id);
            if let Err(e) = self.deps.catalog.remove_photo(photo.id) {
                self.log(
                    LogLevel::Error,
                    None,
                    Some(photo.id),
                    &format!("Cannot remove {} from the catalog: {e}", path.display()),
                );
                continue;
            }
            removed += 1;
            self.log(
                LogLevel::Info,
                None,
                None,
                &format!("{}: no longer in the folder", file_name(&path)),
            );
        }
        if removed > 0
            && let Some(hook) = self.on_imported.lock().expect("hook lock").as_ref()
        {
            // Series and the photo list follow the catalog.
            hook();
        }
        removed
    }
}
