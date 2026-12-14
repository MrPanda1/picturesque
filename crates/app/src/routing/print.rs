//! Print (P): N byte-identical copies of the photo's JPEG are written to
//! the Staging folder, checked, renamed into the Print folder, and only
//! then does the original move to Completed (SRD §6).

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use picturesque_core::media::MediaFormat;
use picturesque_core::naming::print_names;
use picturesque_core::photo::PhotoId;

use super::moves::Undone;
use super::reject::files_of;
use super::reprint::{held, verb};
use super::{PrintResult, RoutingError, RoutingService, file_name, partial};
use crate::ports::catalog::CatalogError;
use crate::ports::fs::{RenameError, jpeg_complete};
use crate::ports::journal::{
    FileAction, FileState, FileStep, NewOperation, Operation, OperationKind, OperationState,
};

/// Whether `name` is a JPEG the printer software takes.
fn is_jpeg(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"))
}

impl RoutingService {
    /// Sends `copies` copies of the photo's JPEG to the Print folder and
    /// moves the photo's files to Completed. Nothing reaches Print unless
    /// every copy is staged and checked; the original leaves Review only
    /// once every copy is in Print.
    ///
    /// With `reject_rest`, once the print is committed the other photos of
    /// its series (as catalogued now) are rejected one by one, each in the
    /// print's batch so one Undo reverts them all (ADR-0023). A reject
    /// that fails stops the rest; the print stands and the result says so.
    pub fn print(
        &self,
        id: PhotoId,
        copies: u32,
        reject_rest: bool,
    ) -> Result<PrintResult, RoutingError> {
        let _one = Self::lock();
        let rest: Vec<PhotoId> = if reject_rest {
            self.catalog
                .series_of(id)?
                .map(|(_, s)| s.members.into_iter().filter(|m| *m != id).collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let root = self.settings.load_settings()?.open_folder;
        let mut result = self.print_locked(id, copies)?;
        for other in rest {
            // Moved out of Review by hand (still catalogued until the next
            // scan): already gone, so skipped (SRD §6.1).
            let gone = match (&root, self.catalog.photo(other)?) {
                (Some(root), Some(p)) => !self.fs.exists(&root.join(&p.assets.primary().path)),
                _ => true,
            };
            if gone {
                continue;
            }
            match self.reject_locked(other, Some(result.operation)) {
                Ok(r) => result.rejected.push(r.file_name),
                // Gone from Review since (moved by hand): nothing to do.
                Err(RoutingError::NotFound(_)) => {}
                Err(e) => {
                    result.not_rejected = Some(e.to_string());
                    break;
                }
            }
        }
        Ok(result)
    }

    fn print_locked(&self, id: PhotoId, copies: u32) -> Result<PrintResult, RoutingError> {
        self.refuse_while_open()?;
        let settings = self.settings.load_settings()?;
        if copies == 0 || copies > settings.copies.max {
            return Err(RoutingError::Invalid(format!(
                "Print 1 to {} copies; got {copies}.",
                settings.copies.max
            )));
        }
        let (Some(print), Some(completed), Some(staging)) = (
            settings.print_folder,
            settings.completed_folder,
            settings.staging_folder,
        ) else {
            return Err(RoutingError::Failed(
                "Set the Print, Completed and Staging folders in Settings before printing.".into(),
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
        let jpeg = photo
            .assets
            .image()
            .filter(|a| a.format == MediaFormat::Jpeg && is_jpeg(&file_name(&a.path)));
        let Some(jpeg) = jpeg else {
            let name = assets
                .first()
                .map(|a| file_name(&a.path))
                .unwrap_or_default();
            return Err(RoutingError::Failed(format!(
                "Could not print {name}: only JPEGs can be printed. It is still in Review."
            )));
        };
        let name = file_name(&jpeg.path);
        let fail = |reason: String| {
            RoutingError::Failed(format!(
                "Could not print {name}: {reason}. It is still in Review."
            ))
        };
        // Checked when it runs, not only when chosen (SRD §9.2).
        for (folder, path) in [
            ("Print", &print),
            ("Completed", &completed),
            ("Staging", &staging),
        ] {
            self.fs.probe_writable_dir(path).map_err(|reason| {
                fail(format!(
                    "the {folder} folder `{}` cannot be used ({reason}); check that it exists and that you can write to it",
                    path.display()
                ))
            })?;
        }
        // A copy renamed across drives would be a copy the printer could
        // see half-written.
        match self.fs.same_volume(&staging, &print) {
            Ok(true) => {}
            Ok(false) => {
                return Err(fail(format!(
                    "the Staging folder `{}` is not on the Print folder's drive; choose one on that drive in Settings",
                    staging.display()
                )));
            }
            Err(reason) => return Err(fail(reason)),
        }
        let sources = self.check_sources(&root, &assets, &format!("print {name}"), &fail)?;
        let jpeg_src = root.join(&jpeg.path);
        let jpeg_size = jpeg.size;
        // Never print a JPEG cut short (a copy that stopped halfway).
        match jpeg_complete(self.fs.as_ref(), &jpeg_src, jpeg_size) {
            Ok(true) => {}
            Ok(false) => {
                return Err(fail(format!(
                    "{name} looks incomplete; wait for it or re-copy it"
                )));
            }
            Err(reason) => return Err(fail(format!("{name} cannot be read ({reason})"))),
        }
        // Refused up front rather than stopping with some copies in Print.
        let moved: u64 = sources.iter().map(|(_, size)| size).sum();
        let moved = if self.fs.same_volume(&root, &completed) == Ok(true) {
            0
        } else {
            moved
        };
        let needs = [
            ("Staging", staging.as_path(), jpeg_size * u64::from(copies)),
            ("Completed", completed.as_path(), moved),
        ];
        if let Some(reason) = self.short_of_space(&needs) {
            return Err(fail(reason));
        }
        let names = self.print_names_for(&jpeg_src, copies as usize, &print, &staging)?;
        let named: Vec<(PathBuf, String)> = sources
            .iter()
            .map(|(src, _)| (completed.clone(), file_name(src)))
            .collect();
        let targets = self.free_names(&named)?;
        let mut files: Vec<FileStep> = names
            .iter()
            .map(|n| FileStep {
                seq: 0,
                action: FileAction::Copy,
                src: jpeg_src.clone(),
                temp: Some(staging.join(n)),
                dst: Some(print.join(n)),
                hash: jpeg.hash,
                size: jpeg_size,
                state: FileState::Planned,
            })
            .collect();
        files.extend(sources.into_iter().zip(&assets).zip(targets).map(
            |(((src, size), asset), dst)| FileStep {
                seq: 0,
                action: FileAction::Move,
                src,
                temp: Some(partial(&dst)),
                dst: Some(dst),
                hash: asset.hash,
                size,
                state: FileState::Planned,
            },
        ));
        for (seq, f) in files.iter_mut().enumerate() {
            f.seq = seq as u32;
        }
        let new = NewOperation {
            kind: OperationKind::Print,
            undoes: None,
            photo_id: Some(id),
            photo_name: name.clone(),
            copies: Some(copies),
            batch: None,
            files,
        };
        let op = self.journal.begin(&new)?;
        let op = self.journal.operation(op)?.ok_or_else(|| {
            RoutingError::Failed(format!("Could not print {name}: the journal lost it."))
        })?;
        self.send(&op)
    }

    /// `n` consecutive free print names for `jpeg`: not in Print, not in
    /// Staging (complete or partial), not used by any journaled step.
    pub(super) fn print_names_for(
        &self,
        jpeg: &Path,
        n: usize,
        print: &Path,
        staging: &Path,
    ) -> Result<Vec<String>, CatalogError> {
        let stem = jpeg.file_stem().map(|s| s.to_string_lossy().into_owned());
        let ext = jpeg
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        let failed: RefCell<Option<CatalogError>> = RefCell::new(None);
        let taken = |candidate: &str| {
            let at = [print.join(candidate), staging.join(candidate)];
            at.iter().any(|p| {
                self.fs.exists(p)
                    || self.fs.exists(&partial(p))
                    || self.journal.dst_used(p).unwrap_or_else(|e| {
                        // Recorded, and the search ends at once.
                        *failed.borrow_mut() = Some(e);
                        false
                    })
            })
        };
        let names = print_names(&stem.unwrap_or_default(), &ext, n, taken);
        match failed.into_inner() {
            Some(e) => Err(e),
            None => Ok(names),
        }
    }

    /// Whether copy step `f` may have reached the Print folder. The rename
    /// into Print is atomic and only a staged step is renamed, so a step
    /// past `planned` whose staged copy is gone may have been published,
    /// even if the journal could not record it: it is never staged again.
    /// Only a `planned` step is ever copied from the original.
    pub(super) fn may_be_published(&self, f: &FileStep) -> bool {
        f.state == FileState::Done
            || (f.state != FileState::Planned
                && f.temp.as_deref().is_none_or(|t| !self.fs.exists(t)))
    }

    /// Stages the copies not in Print yet, renames them into Print, moves
    /// the originals to Completed and commits. Shared by Print and by
    /// finishing an unfinished print.
    pub(super) fn send(&self, op: &Operation) -> Result<PrintResult, RoutingError> {
        let name = &op.photo_name;
        let held = held(op);
        let n = op.copies.unwrap_or(0);
        let copies: Vec<&FileStep> = op
            .files
            .iter()
            .filter(|f| f.action == FileAction::Copy)
            .collect();
        let mut delivered: Vec<bool> = copies.iter().map(|f| self.may_be_published(f)).collect();
        let stopped = self
            .stage(op.id, &copies, &delivered)
            .and_then(|()| self.publish(op.id, &copies, &mut delivered));
        if let Err(reason) = stopped {
            let k = delivered.iter().filter(|d| **d).count();
            if k == 0 {
                for f in &copies {
                    if let Some(temp) = &f.temp {
                        let _ = self.remove_ours(temp, &f.hash);
                    }
                }
                let _ = self
                    .journal
                    .set_state(op.id, OperationState::Failed, Some(&reason));
                return Err(RoutingError::Failed(format!(
                    "Could not {} {name}: {reason}. It is still in {held}.",
                    verb(op)
                )));
            }
            return Err(self.needs_operator(
                op,
                format!(
                    "{k} of {n} copies of {name} reached the Print folder, then {}ing stopped: {reason}. The original is still in {held}",
                    verb(op)
                ),
            ));
        }
        match self.move_all(op.id, &op.files, OperationState::Attention) {
            Ok(()) => {}
            Err(Undone::RolledBack(reason)) => {
                return Err(self.needs_operator(
                    op,
                    format!(
                        "All {n} copies of {name} reached the Print folder, but the original could not be moved to Completed: {reason}. It is still in Review"
                    ),
                ));
            }
            Err(Undone::Stuck(message)) => {
                return Err(RoutingError::Incomplete(format!(
                    "All {n} copies of {name} reached the Print folder, but moving the original to Completed stopped: {message}"
                )));
            }
        }
        let names = |action: FileAction| -> Vec<&FileStep> {
            op.files.iter().filter(|f| f.action == action).collect()
        };
        let file_names: Vec<String> = names(FileAction::Copy)
            .iter()
            .filter_map(|f| f.dst.as_deref().map(file_name))
            .collect();
        let jpeg = copies.first().map(|f| f.src.as_path());
        let completed_name = names(FileAction::Move)
            .iter()
            .find(|f| Some(f.src.as_path()) == jpeg)
            .and_then(|f| f.dst.as_deref().map(file_name))
            // A reprint moves nothing: its source stays in Completed.
            .or_else(|| jpeg.map(file_name))
            .unwrap_or_default();
        self.commit(op.id).map_err(|e| {
            let done = if op.is_reprint() {
                "reprinted"
            } else {
                "printed and moved to Completed"
            };
            RoutingError::Failed(format!(
                "{name} was {done}, but the journal could not be updated ({e})."
            ))
        })?;
        if let Some(id) = op.photo_id {
            self.forget(id).map_err(|e| {
                RoutingError::Failed(format!(
                    "{name} was printed and moved to Completed, but the catalog could not be updated ({e}). It disappears from Review at the next scan."
                ))
            })?;
        }
        Ok(PrintResult {
            operation: op.id,
            file_names,
            completed_name,
            rejected: Vec::new(),
            not_rejected: None,
        })
    }

    /// The operation waits for the operator: send the rest, or cancel.
    fn needs_operator(&self, op: &Operation, what: String) -> RoutingError {
        let message = format!("{what}. Choose Send the remaining or Cancel {}.", verb(op));
        let _ = self
            .journal
            .set_state(op.id, OperationState::Attention, Some(&message));
        RoutingError::Incomplete(message)
    }

    /// Writes a checked copy at each copy's `temp`, unless it may be in
    /// Print already or a checked copy is there from before.
    fn stage(&self, op: i64, copies: &[&FileStep], delivered: &[bool]) -> Result<(), String> {
        for (f, done) in copies.iter().zip(delivered) {
            if *done {
                continue;
            }
            let Some(temp) = f.temp.as_deref() else {
                return Err("the journal has no staging name".into());
            };
            let staged = || {
                self.journal
                    .set_file(op, f.seq, FileState::Staged)
                    .map_err(|e| e.to_string())
            };
            if self.fs.exists(temp) {
                if !self.holds(temp, &f.hash) {
                    return Err(format!("{} is in the way", file_name(temp)));
                }
                // Journaled before it is renamed: once it is gone from
                // Staging it counts as published.
                if f.state == FileState::Planned {
                    staged()?;
                }
                continue;
            }
            // Not done and nothing staged: only a planned step gets here.
            // `copy_hashing` removes its own partial copy on failure.
            let (copied, _) = self
                .fs
                .copy_hashing(&f.src, temp)
                .map_err(|reason| format!("{}: {reason}", file_name(&f.src)))?;
            if copied != f.hash || !self.holds(temp, &f.hash) {
                let _ = self.fs.remove_file(temp);
                return Err(if copied == f.hash {
                    "the copy could not be checked".to_owned()
                } else {
                    format!("{} changed since it was shown", file_name(&f.src))
                });
            }
            staged()?;
        }
        Ok(())
    }

    /// Renames each staged copy into Print, never replacing a file.
    fn publish(&self, op: i64, copies: &[&FileStep], delivered: &mut [bool]) -> Result<(), String> {
        for (f, done) in copies.iter().zip(delivered.iter_mut()) {
            if *done {
                continue;
            }
            let (Some(temp), Some(dst)) = (f.temp.as_deref(), f.dst.as_deref()) else {
                return Err("the journal has no print name".into());
            };
            match self.fs.rename_no_replace(temp, dst) {
                Ok(()) => *done = true,
                Err(RenameError::Exists) => {
                    return Err(format!(
                        "another file named {} appeared in the Print folder",
                        file_name(dst)
                    ));
                }
                Err(RenameError::CrossDevice) => {
                    return Err("the Staging folder is not on the Print folder's drive".into());
                }
                Err(RenameError::Other(reason)) => {
                    return Err(format!(
                        "{} could not be moved into the Print folder ({reason})",
                        file_name(temp)
                    ));
                }
            }
            self.journal
                .set_file(op, f.seq, FileState::Done)
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
