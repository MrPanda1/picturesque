//! Moving one photo's files all or nothing, journaled step by step.

use std::path::Path;

use picturesque_core::hash::ContentHash;

use super::{RoutingService, file_name, partial};
use crate::ports::fs::RenameError;
use crate::ports::journal::{FileAction, FileState, FileStep, OperationState};

/// Why an operation's files did not all move.
pub(super) enum Undone {
    /// Everything is back where it was.
    RolledBack(String),
    /// Some files could not be put back; the message says where each is.
    Stuck(String),
}

/// A file that could not be moved: why, and whether it reached `to`.
struct Stopped {
    reason: String,
    /// A complete, checked file is at `to` (and maybe still at `from`).
    placed: bool,
}

fn stopped(reason: impl Into<String>) -> Stopped {
    Stopped {
        reason: reason.into(),
        placed: false,
    }
}

impl RoutingService {
    /// Moves every `move` step of operation `op` (already begun); other
    /// steps are left alone.
    /// On failure the files already moved go back and the operation ends
    /// `rolled_back` (`failed` for a Reject; a Print with copies in Print
    /// needs `attention`), or `attention` when putting them back failed
    /// too.
    pub(super) fn move_all(
        &self,
        op: i64,
        files: &[FileStep],
        rolled_back: OperationState,
    ) -> Result<(), Undone> {
        let files: Vec<FileStep> = files
            .iter()
            .filter(|f| f.action == FileAction::Move)
            .cloned()
            .collect();
        for (k, f) in files.iter().enumerate() {
            let Some(to) = f.dst.as_deref() else { continue };
            let mark = |state| {
                self.journal
                    .set_file(op, f.seq, state)
                    .map_err(|e| e.to_string())
            };
            if let Err(s) = self.move_file(&f.src, to, &f.hash, &mark) {
                let reason = format!("{}: {}", file_name(&f.src), s.reason);
                let mut moved: Vec<&FileStep> = files[..k].iter().collect();
                if s.placed {
                    moved.push(f);
                }
                return Err(self.roll_back(op, &files, &moved, &reason, rolled_back));
            }
        }
        Ok(())
    }

    /// Puts `moved` back where they were (latest first) and closes the
    /// operation.
    fn roll_back(
        &self,
        op: i64,
        files: &[FileStep],
        moved: &[&FileStep],
        reason: &str,
        rolled_back: OperationState,
    ) -> Undone {
        let mut stuck = false;
        for f in moved.iter().rev() {
            let Some(to) = f.dst.as_deref() else { continue };
            match self.put_back(&f.src, to, &f.hash) {
                // The journal is only history here: recovery finds files by
                // their hash.
                Ok(()) => drop(self.journal.set_file(op, f.seq, FileState::Skipped)),
                Err(_) => stuck = true,
            }
        }
        if !stuck {
            let _ = self.journal.set_state(op, rolled_back, Some(reason));
            return Undone::RolledBack(reason.to_owned());
        }
        let all: Vec<&FileStep> = files.iter().collect();
        let message = format!(
            "{reason}. Its files could not all be put back: {}. Move them back together by hand.",
            self.places(&all)
        );
        let _ = self
            .journal
            .set_state(op, OperationState::Attention, Some(&message));
        Undone::Stuck(message)
    }

    /// Where each of `files` is, complete (our hash), for the operator.
    pub(super) fn places(&self, files: &[&FileStep]) -> String {
        let places: Vec<String> = files
            .iter()
            .map(|f| {
                let finals = [Some(f.src.clone()), f.dst.clone()];
                let partials: Vec<_> = finals.iter().flatten().map(|p| partial(p)).collect();
                let found: Vec<String> = finals
                    .into_iter()
                    .flatten()
                    .chain(partials)
                    .filter(|p| self.holds(p, &f.hash))
                    .map(|p| format!("`{}`", p.display()))
                    .collect();
                if found.is_empty() {
                    format!("{} was not found", file_name(&f.src))
                } else {
                    format!("{} is at {}", file_name(&f.src), found.join(" and "))
                }
            })
            .collect();
        places.join("; ")
    }

    /// Moves `from` to the free name `to`, never replacing a file. On the
    /// same volume it is one rename; across volumes it is copied to a
    /// temporary name, checked against `hash`, renamed into place and only
    /// then removed from `from`. `mark` journals each state reached.
    fn move_file(
        &self,
        from: &Path,
        to: &Path,
        hash: &ContentHash,
        mark: &dyn Fn(FileState) -> Result<(), String>,
    ) -> Result<(), Stopped> {
        let placed = |reason: String| Stopped {
            reason,
            placed: true,
        };
        match self.fs.rename_no_replace(from, to) {
            // The rename removed `from`: placed and done are one state.
            Ok(()) => return mark(FileState::Done).map_err(placed),
            Err(RenameError::Exists) => {
                return Err(stopped(format!(
                    "another file named {} appeared",
                    file_name(to)
                )));
            }
            Err(RenameError::Other(reason)) => return Err(stopped(reason)),
            Err(RenameError::CrossDevice) => {}
        }
        let temp = partial(to);
        if self.fs.exists(&temp) {
            return Err(stopped(format!("{} is in the way", file_name(&temp))));
        }
        // `copy_hashing` removes its own partial copy on failure; `temp`
        // may now be another program's file that won the race to create it.
        let (copied, _) = self.fs.copy_hashing(from, &temp).map_err(stopped)?;
        let checked = (copied == *hash)
            .then(|| self.fs.hash_file(&temp))
            .and_then(Result::ok)
            .is_some_and(|(h, _)| h == *hash);
        if !checked {
            let _ = self.fs.remove_file(&temp);
            return Err(stopped(if copied == *hash {
                "the copy could not be checked".to_owned()
            } else {
                "it changed since it was shown".to_owned()
            }));
        }
        mark(FileState::Staged).map_err(|reason| {
            let _ = self.fs.remove_file(&temp);
            stopped(reason)
        })?;
        match self.fs.rename_no_replace(&temp, to) {
            Ok(()) => {}
            Err(e) => {
                let _ = self.fs.remove_file(&temp);
                return Err(stopped(match e {
                    RenameError::Exists => format!("another file named {} appeared", file_name(to)),
                    RenameError::CrossDevice => "the copy could not be moved into place".into(),
                    RenameError::Other(reason) => reason,
                }));
            }
        }
        mark(FileState::Placed).map_err(placed)?;
        self.fs.remove_file(from).map_err(placed)?;
        mark(FileState::Done).map_err(placed)
    }

    /// Undoes a move of `from` to `to`: removes our copy when the
    /// original is still at `from`, else moves the file back.
    ///
    /// Not journaled step by step: a crash here can leave a file journaled
    /// `done` that is back at `from`, or a copy at `partial(from)`, so
    /// recovery (`recover.rs`) finds files by their hash.
    pub(super) fn put_back(
        &self,
        from: &Path,
        to: &Path,
        hash: &ContentHash,
    ) -> Result<(), String> {
        if self.fs.exists(from) {
            return match self.fs.hash_file(from) {
                Ok((h, _)) if h == *hash => self.fs.remove_file(to),
                _ => Err(format!("{} is in the way", file_name(from))),
            };
        }
        self.move_file(to, from, hash, &|_| Ok(()))
            .map_err(|s| s.reason)
    }
}
