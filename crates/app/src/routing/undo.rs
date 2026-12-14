//! Undo (U): reverses the latest Print or Reject not undone yet; again
//! steps further back (SRD §9.1).

use std::path::{Path, PathBuf};

use picturesque_core::hash::ContentHash;
use picturesque_core::paths::{Relation, relation};

use super::moves::Undone;
use super::{RoutingError, RoutingService, UndoResult, check_unchanged, file_name, partial};
use crate::ports::journal::{
    FileAction, FileState, FileStep, NewOperation, Operation, OperationKind, OperationState,
};

impl RoutingService {
    /// Undoes the latest committed Print or Reject; `None` when there is
    /// nothing to undo. The photo goes back where it was, under another
    /// name if that one is taken now; a print's copies still in Print are
    /// removed. The caller catalogues it
    /// again and fills in `photo_id`.
    pub fn undo(&self) -> Result<Option<UndoResult>, RoutingError> {
        let _one = Self::lock();
        self.refuse_while_open()?;
        let Some(mut target) = self.journal.last_undoable()? else {
            return Ok(None);
        };
        // A print and the rejects it made of its series are undone
        // together, newest first, the print last (ADR-0023). One that
        // fails stops there; Undo again goes on with the rest.
        let key = target.batch_key();
        let mut batch_restored = Vec::new();
        loop {
            let done = match target.kind {
                OperationKind::Reject | OperationKind::Print => self.undo_op(&target),
                OperationKind::Undo => {
                    return Err(RoutingError::Failed(format!(
                        "Undoing {} cannot be undone.",
                        target.photo_name
                    )));
                }
            };
            let mut undone = match done {
                Ok(u) => u,
                Err(e) if !batch_restored.is_empty() => {
                    let n = batch_restored.len();
                    return Err(RoutingError::Failed(format!(
                        "{e} {n} other photo{} of its series {} back in Review; Undo again goes on with the rest.",
                        if n == 1 { "" } else { "s" },
                        if n == 1 { "is" } else { "are" },
                    )));
                }
                Err(e) => return Err(e),
            };
            match self.journal.last_undoable()? {
                Some(next) if target.batch.is_some() && next.batch_key() == key => {
                    batch_restored.push(undone.restored);
                    target = next;
                }
                _ => {
                    undone.batch_restored = batch_restored;
                    return Ok(Some(undone));
                }
            }
        }
    }

    /// Moves the photo's files back where they were; for a print, then
    /// removes its copies still in Print.
    fn undo_op(&self, target: &Operation) -> Result<UndoResult, RoutingError> {
        let name = &target.photo_name;
        let reprint = target.is_reprint();
        let (doing, held) = match target.kind {
            OperationKind::Print if reprint => ("reprinting", "the Completed folder"),
            OperationKind::Print => ("printing", "the Completed folder"),
            _ => ("rejecting", "the Reject folder"),
        };
        let fail = |reason: String| {
            RoutingError::Failed(format!("Could not undo {doing} {name}: {reason}."))
        };
        // Once its files are known to be there, the message says so.
        let fail_held = |reason: String| fail(format!("{reason}. It is still in {held}"));
        let mut back: Vec<(&Path, &Path, u64, ContentHash)> = Vec::new();
        for f in &target.files {
            let (FileAction::Move, Some(at)) = (f.action, f.dst.as_deref()) else {
                continue;
            };
            let size = check_unchanged(self.fs.as_ref(), at, &f.hash, held).map_err(fail)?;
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
                    return Err(fail_held(format!(
                        "its folder `{}` is now the {folder} folder `{}` or overlaps it; change the folders in Settings first",
                        dir.display(),
                        path.display()
                    )));
                }
            }
            self.fs.probe_writable_dir(dir).map_err(|reason| {
                fail_held(format!(
                    "its folder `{}` cannot be used ({reason}); check that it is still there and that you can write to it",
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
        let mut files: Vec<FileStep> = back
            .iter()
            .zip(targets)
            .map(|((at, _, size, hash), dst)| FileStep {
                seq: 0,
                action: FileAction::Move,
                src: at.to_path_buf(),
                temp: Some(partial(&dst)),
                dst: Some(dst),
                hash: *hash,
                size: *size,
                state: FileState::Planned,
            })
            .collect();
        // A print's copies, removed once the original is back.
        files.extend(
            target
                .files
                .iter()
                .filter(|f| f.action == FileAction::Copy)
                .filter_map(|f| {
                    Some(FileStep {
                        seq: 0,
                        action: FileAction::Remove,
                        src: f.dst.clone()?,
                        temp: None,
                        dst: None,
                        hash: f.hash,
                        size: f.size,
                        state: FileState::Planned,
                    })
                }),
        );
        for (seq, f) in files.iter_mut().enumerate() {
            f.seq = seq as u32;
        }
        let op = self.journal.begin(&NewOperation {
            kind: OperationKind::Undo,
            undoes: Some(target.id),
            photo_id: None,
            photo_name: name.clone(),
            copies: None,
            batch: None,
            files: files.clone(),
        })?;
        match self.move_all(op, &files, OperationState::Failed) {
            Ok(()) => {}
            Err(Undone::RolledBack(reason)) => {
                return Err(fail_held(reason));
            }
            Err(Undone::Stuck(message)) => {
                return Err(RoutingError::Failed(format!(
                    "Could not undo {doing} {name}: {message}"
                )));
            }
        }
        let consumed = self.remove_copies(op, &files)?;
        // A reprint moved nothing: its photo stays in Completed.
        let restored = if reprint {
            target.print_source().map(|(p, _)| p.to_path_buf())
        } else {
            files.first().and_then(|f| f.dst.clone())
        }
        .ok_or_else(|| fail("the journal has no file to restore".into()))?;
        self.commit(op).map_err(|e| {
            RoutingError::Failed(if reprint {
                format!("The reprint copies of {name} were removed, but the journal could not be updated ({e}).")
            } else {
                format!(
                    "{name} is back in {}, but the journal could not be updated ({e}).",
                    restored.parent().unwrap_or(Path::new("")).display()
                )
            })
        })?;
        Ok(UndoResult {
            operation: op,
            kind: target.kind.as_str().into(),
            reprint,
            restored: restored.display().to_string(),
            photo_id: None,
            consumed,
            batch_restored: Vec::new(),
        })
    }

    /// Removes each copy still in Print as we wrote it (hard rule 3: only
    /// our own copies). One missing, changed or held open by the printer
    /// software is the printer's: it is listed, not an error.
    fn remove_copies(&self, op: i64, files: &[FileStep]) -> Result<Vec<String>, RoutingError> {
        let mut consumed = Vec::new();
        for f in files.iter().filter(|f| f.action == FileAction::Remove) {
            let state = match self.remove_ours(&f.src, &f.hash) {
                Ok(true) => FileState::Done,
                Ok(false) => {
                    consumed.push(file_name(&f.src));
                    FileState::Skipped
                }
                Err(reason) => {
                    consumed.push(format!(
                        "{} (it could not be removed: {reason})",
                        file_name(&f.src)
                    ));
                    FileState::Skipped
                }
            };
            self.journal.set_file(op, f.seq, state)?;
        }
        Ok(consumed)
    }
}
