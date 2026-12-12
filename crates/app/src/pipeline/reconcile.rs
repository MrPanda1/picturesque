//! Folder culled in place: photos whose files left the folder (moved or
//! deleted by another program) leave the catalog too. Only catalog rows
//! are removed, never files.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::{ImportPipeline, LogLevel, file_name, path_key};

impl ImportPipeline {
    /// Removes photos whose primary file is no longer in `root`, and forgets
    /// their import jobs (including duplicates of them) so those files are
    /// catalogued again if they come back or are still there. Returns how
    /// many photos were removed.
    ///
    /// `listed` holds the [`path_key`] of every file the scan found.
    /// Photos under a folder the scan could not read are kept: they may
    /// still be there. So are photos whose files an open operation is
    /// moving: the journal is read again here, as one may have started
    /// since the scan began.
    pub(super) fn drop_missing(
        &self,
        root: &Path,
        unreadable: &[PathBuf],
        listed: &HashSet<String>,
    ) -> usize {
        let Ok(photos) = self.deps.catalog.all_photos() else {
            return 0;
        };
        let missing: Vec<_> = photos
            .into_iter()
            .map(|photo| (root.join(&photo.assets.primary().path), photo))
            .filter(|(path, _)| {
                !listed.contains(&path_key(path))
                    && !unreadable.iter().any(|dir| path.starts_with(dir))
            })
            .collect();
        if missing.is_empty() {
            return 0;
        }
        let Ok(busy) = self.busy_files() else {
            return 0;
        };
        let mut removed = 0;
        for (path, photo) in missing {
            let journaled = photo
                .assets
                .iter()
                .any(|a| busy.contains(&path_key(&root.join(&a.path))));
            if journaled {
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
