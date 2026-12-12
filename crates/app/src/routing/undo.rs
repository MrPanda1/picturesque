//! Undo (U): reverses the latest Print or Reject not undone yet; again
//! steps further back (SRD §9.1).

use std::path::{Path, PathBuf};

use picturesque_core::hash::ContentHash;
use picturesque_core::paths::{Relation, relation};

use super::moves::Undone;
use super::{RoutingError, RoutingService, UndoResult, check_unchanged, file_name, partial};
use crate::ports::journal::{
    FileAction, FileState, FileStep, NewOperation, Operation, OperationKind,
};

impl RoutingService {
    /// Undoes the latest committed Print or Reject; `None` when there is
    /// nothing to undo. A rejected photo goes back where it was, under
    /// another name if that one is taken now. The caller catalogues it
    /// again and fills in `photo_id`.
    pub fn undo(&self) -> Result<Option<UndoResult>, RoutingError> {
        let _one = Self::lock();
        let Some(target) = self.journal.last_undoable()? else {
            return Ok(None);
        };
        match target.kind {
            OperationKind::Reject => self.undo_reject(&target).map(Some),
            OperationKind::Print | OperationKind::Undo => Err(RoutingError::Failed(format!(
                "Printing {} cannot be undone yet.",
                target.photo_name
            ))),
        }
    }

    fn undo_reject(&self, target: &Operation) -> Result<UndoResult, RoutingError> {
        let name = &target.photo_name;
        let fail = |reason: String| {
            RoutingError::Failed(format!("Could not undo rejecting {name}: {reason}."))
        };
        let mut back: Vec<(&Path, &Path, u64, ContentHash)> = Vec::new();
        for f in &target.files {
            let (FileAction::Move, Some(at)) = (f.action, f.dst.as_deref()) else {
                continue;
            };
            let size = check_unchanged(self.fs.as_ref(), at, &f.hash, "the Reject folder")
                .map_err(fail)?;
            back.push((at, &f.src, size, f.hash));
        }
        let settings = self.settings.load_settings()?;
        let outputs = [
            ("Print", settings.print_folder.as_deref()),
            ("Reject", settings.reject_folder.as_deref()),
            ("Completed", settings.completed_folder.as_deref()),
            ("Staging", settings.staging_folder.as_deref()),
        ];
        for (_, home, _, _) in &back {
            let dir = home.parent().unwrap_or(Path::new(""));
            // The folder it came from may be an output folder now.
            for (folder, path) in outputs {
                if let Some(path) = path
                    && relation(dir, path, cfg!(windows)) != Relation::Apart
                {
                    return Err(fail(format!(
                        "its folder `{}` is now the {folder} folder `{}` or overlaps it; change the folders in Settings first",
                        dir.display(),
                        path.display()
                    )));
                }
            }
            self.fs.probe_writable_dir(dir).map_err(|reason| {
                fail(format!(
                    "its folder `{}` cannot be used ({reason}); it may have been moved or renamed",
                    dir.display()
                ))
            })?;
        }
        let named: Vec<(PathBuf, String)> = back
            .iter()
            .map(|(_, home, _, _)| {
                (
                    home.parent().unwrap_or(Path::new("")).to_path_buf(),
                    file_name(home),
                )
            })
            .collect();
        let targets = self.free_names(&named)?;
        let files: Vec<FileStep> = back
            .iter()
            .zip(targets)
            .enumerate()
            .map(|(seq, ((at, _, size, hash), dst))| FileStep {
                seq: seq as u32,
                action: FileAction::Move,
                src: at.to_path_buf(),
                temp: Some(partial(&dst)),
                dst: Some(dst),
                hash: *hash,
                size: *size,
                state: FileState::Planned,
            })
            .collect();
        let op = self.journal.begin(&NewOperation {
            kind: OperationKind::Undo,
            undoes: Some(target.id),
            photo_id: None,
            photo_name: name.clone(),
            copies: None,
            files: files.clone(),
        })?;
        match self.move_all(op, &files) {
            Ok(()) => {}
            Err(Undone::RolledBack(reason)) => {
                return Err(fail(format!("{reason}. It is still in the Reject folder")));
            }
            Err(Undone::Stuck(message)) => {
                return Err(RoutingError::Failed(format!(
                    "Could not undo rejecting {name}: {message}"
                )));
            }
        }
        let restored = files[0].dst.clone().unwrap_or_default();
        self.commit(op).map_err(|e| {
            RoutingError::Failed(format!(
                "{name} is back in {}, but the journal could not be updated ({e}).",
                restored.parent().unwrap_or(Path::new("")).display()
            ))
        })?;
        Ok(UndoResult {
            operation: op,
            kind: OperationKind::Reject.as_str().into(),
            restored: restored.display().to_string(),
            photo_id: None,
            consumed: Vec::new(),
        })
    }
}
