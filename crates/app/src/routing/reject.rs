//! Reject (X): the photo's files move flat into the Reject folder (SRD §7).

use std::path::{Path, PathBuf};

use picturesque_core::photo::{Photo, PhotoId};

use super::moves::Undone;
use super::{RejectResult, RoutingError, RoutingService, file_name, partial};
use crate::ports::journal::{
    FileAction, FileState, FileStep, NewOperation, OperationKind, OperationState,
};

/// A photo's files, main file first: RAW, image, sidecars.
pub(super) fn files_of(photo: &Photo) -> Vec<&picturesque_core::photo::Asset> {
    let mut files: Vec<_> = photo
        .assets
        .raw()
        .into_iter()
        .chain(photo.assets.image())
        .chain(photo.assets.sidecars())
        .collect();
    files.dedup_by(|a, b| a.path == b.path);
    files
}

impl RoutingService {
    /// Moves the photo's files into the Reject folder and removes it from
    /// the catalog. Nothing changes unless every file can move.
    pub fn reject(&self, id: PhotoId) -> Result<RejectResult, RoutingError> {
        let _one = Self::lock();
        self.reject_locked(id, None)
    }

    /// [`Self::reject`] with the lock held; `batch` is the print this
    /// reject belongs to, if any.
    pub(super) fn reject_locked(
        &self,
        id: PhotoId,
        batch: Option<i64>,
    ) -> Result<RejectResult, RoutingError> {
        self.refuse_while_open()?;
        let settings = self.settings.load_settings()?;
        let Some(reject) = settings.reject_folder else {
            return Err(RoutingError::Failed(
                "Set the Reject folder in Settings before rejecting.".into(),
            ));
        };
        let root = settings
            .open_folder
            .ok_or_else(|| RoutingError::Failed("Open a folder to review first.".into()))?;
        let photo = self.catalog.photo(id)?.ok_or_else(|| {
            RoutingError::NotFound(format!(
                "There is no photo {}; it may have been moved.",
                id.0
            ))
        })?;
        let assets = files_of(&photo);
        let name = assets.first().map(|a| file_name(&a.path)).ok_or_else(|| {
            RoutingError::Failed(format!("Photo {} has no files to reject.", id.0))
        })?;
        let fail = |reason: String| {
            RoutingError::Failed(format!(
                "Could not reject {name}: {reason}. It is still in Review."
            ))
        };
        // Checked when it runs, not only when chosen (SRD §9.2).
        self.fs.probe_writable_dir(&reject).map_err(|reason| {
            fail(format!(
                "the Reject folder `{}` cannot be used ({reason}); check that it exists and that you can write to it",
                reject.display()
            ))
        })?;
        let sources = self.check_sources(&root, &assets, &format!("reject {name}"), &fail)?;
        let named: Vec<(PathBuf, String)> = sources
            .iter()
            .map(|(src, _)| (reject.clone(), file_name(src)))
            .collect();
        let targets = self.free_names(&named)?;
        let files: Vec<FileStep> = sources
            .into_iter()
            .zip(&assets)
            .zip(targets)
            .enumerate()
            .map(|(seq, (((src, size), asset), dst))| FileStep {
                seq: seq as u32,
                action: FileAction::Move,
                src,
                temp: Some(partial(&dst)),
                dst: Some(dst),
                hash: asset.hash,
                size,
                state: FileState::Planned,
            })
            .collect();
        let op = self.journal.begin(&NewOperation {
            kind: OperationKind::Reject,
            undoes: None,
            photo_id: Some(id),
            photo_name: name.clone(),
            copies: None,
            batch,
            files: files.clone(),
        })?;
        match self.move_all(op, &files, OperationState::Failed) {
            Ok(()) => {}
            Err(Undone::RolledBack(reason)) => return Err(fail(reason)),
            Err(Undone::Stuck(message)) => {
                return Err(RoutingError::Failed(format!(
                    "Could not reject {name}: {message}"
                )));
            }
        }
        self.commit(op).map_err(|e| {
            RoutingError::Failed(format!(
                "{name} was moved to the Reject folder, but the journal could not be updated ({e})."
            ))
        })?;
        // The files are the truth and the operation is committed; a stale
        // row is dropped by the next scan of Review.
        self.forget(id).map_err(|e| {
            RoutingError::Failed(format!(
                "{name} was moved to the Reject folder, but the catalog could not be updated ({e}). It disappears from Review at the next scan."
            ))
        })?;
        Ok(RejectResult {
            operation: op,
            file_name: file_name(files[0].dst.as_deref().unwrap_or(Path::new(""))),
        })
    }

    /// Every file is where it should be: close the operation. Done first,
    /// so a catalog failure afterwards cannot leave it running.
    pub(super) fn commit(&self, op: i64) -> Result<(), String> {
        self.journal
            .set_state(op, OperationState::Committed, None)
            .map_err(|e| e.to_string())
    }

    /// Removes a photo whose files left Review. Its jobs go first, so its
    /// files are catalogued again if they come back.
    pub(super) fn forget(&self, id: PhotoId) -> Result<(), String> {
        self.pipeline
            .forget_photo_jobs(id)
            .map_err(|e| e.to_string())?;
        self.catalog.remove_photo(id).map_err(|e| e.to_string())
    }
}
