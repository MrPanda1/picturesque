//! Startup recovery (ADR-0020): every operation a crash left `running` is
//! reconciled with the files, before the first scan of Review.
//!
//! Roll-backs are not journaled, so file states only say how far the
//! forward move got: each file is found by its hash at its source and
//! destination. A file with another hash at one of those names is not
//! ours and is never touched. Partial copies are removed only at the
//! names the operation journaled, only when they are ours (our hash, or
//! smaller than our file: a copy cut short), and only once every file is
//! complete at its source or destination. Every step reuses the checked,
//! no-replace primitives and is journaled after it happens, so a crash
//! during recovery is recovered the same way.

use std::path::Path;

use super::{RoutingService, file_name, partial};
use crate::ports::journal::OperationState::{Attention, Committed, Failed, Running};
use crate::ports::journal::{FileAction, FileState, FileStep, Operation, OperationKind};

/// Where an operation's moved files ended up.
enum Settled {
    /// All at their destinations.
    Forward,
    /// All back at their sources.
    Back,
    /// Some are missing or could not be put back: where each one is.
    Stuck(String),
}

impl RoutingService {
    /// Reconciles every `running` operation with the files. Returns what
    /// it did, one line per operation, for the operator.
    pub fn recover(&self) -> Vec<String> {
        let _one = Self::lock();
        let open = match self.journal.open_operations() {
            Ok(open) => open,
            Err(e) => return vec![format!("Could not check for interrupted actions: {e}.")],
        };
        let running = open.into_iter().filter(|op| op.state == Running);
        running
            .map(|op| {
                self.recover_op(&op).unwrap_or_else(|e| {
                    let moves: Vec<&FileStep> = moves(&op).collect();
                    let message = format!(
                        "The interrupted {} of {} could not be finished ({e}): {}.",
                        op.kind.as_str(),
                        op.photo_name,
                        self.places(&moves)
                    );
                    // If this fails too it stays running: retried at the
                    // next start.
                    let _ = self.journal.set_state(op.id, Attention, Some(&message));
                    message
                })
            })
            .collect()
    }

    fn recover_op(&self, op: &Operation) -> Result<String, String> {
        let name = &op.photo_name;
        let fix = "Move them back together by hand, then choose I've fixed it.";
        match op.kind {
            OperationKind::Print => self.recover_print(op),
            OperationKind::Reject => match self.settle(op, true)? {
                Settled::Forward => {
                    self.commit(op.id)?;
                    self.forget_moved(op);
                    Ok(format!("Finished rejecting {name} after an unexpected stop."))
                }
                Settled::Back => self.close(
                    op,
                    format!("Rejecting {name} was interrupted; it is still in Review."),
                ),
                Settled::Stuck(places) => self.attention(
                    op,
                    format!("Rejecting {name} was interrupted and its files are not all in one place: {places}. {fix}"),
                ),
            },
            OperationKind::Undo => {
                let print = op.files.iter().any(|f| f.action == FileAction::Remove);
                let (doing, held) = if print {
                    ("printing", "Completed")
                } else {
                    ("rejecting", "Reject")
                };
                match self.settle(op, true)? {
                    Settled::Forward => {
                        let consumed = self.remove_left_copies(op)?;
                        let taken = taken(&consumed);
                        self.journal
                            .set_state(op.id, Committed, taken.as_deref())
                            .map_err(|e| e.to_string())?;
                        Ok(format!(
                            "Finished undoing {doing} {name} after an unexpected stop; it is back in Review.{}",
                            taken.map(|t| format!(" {t}")).unwrap_or_default()
                        ))
                    }
                    Settled::Back => self.close(
                        op,
                        format!("Undoing {doing} {name} was interrupted; it is still in the {held} folder."),
                    ),
                    Settled::Stuck(places) => self.attention(
                        op,
                        format!("Undoing {doing} {name} was interrupted and its files are not all in one place: {places}. {fix}"),
                    ),
                }
            }
        }
    }

    /// A print is never sent again on its own (hard rule 4): copies that
    /// may have reached Print count as sent, and the operator chooses for
    /// the rest.
    fn recover_print(&self, op: &Operation) -> Result<String, String> {
        let name = &op.photo_name;
        let n = op.copies.unwrap_or(0);
        let copies: Vec<&FileStep> = op
            .files
            .iter()
            .filter(|f| f.action == FileAction::Copy)
            .collect();
        let published: Vec<bool> = copies
            .iter()
            .map(|f| self.may_be_published(f) || self.in_print(f))
            .collect();
        let k = published.iter().filter(|p| **p).count();
        // The originals move only once every copy is in Print.
        let every = k > 0 && k == copies.len();
        match self.settle(op, every)? {
            Settled::Stuck(places) => self.attention(
                op,
                format!("Printing {name} was interrupted after {k} of {n} copies reached the Print folder, and its files are not all in one place: {places}. Move them back to Review by hand, then choose Send the remaining or Cancel print."),
            ),
            Settled::Back if k == 0 => {
                for f in &copies {
                    // Planned first: a staged step whose copy is gone
                    // would count as published.
                    if f.state != FileState::Planned {
                        self.mark(op.id, f, FileState::Planned)?;
                    }
                    self.sweep_temp(f, true)?;
                }
                self.close(
                    op,
                    format!("Printing {name} was interrupted before any copy reached the Print folder; it is still in Review."),
                )
            }
            Settled::Back => {
                for (f, published) in copies.iter().zip(&published) {
                    if *published {
                        self.mark_sent(op.id, f)?;
                    } else {
                        // Checked staged copies stay for Send the remaining.
                        self.sweep_temp(f, false)?;
                    }
                }
                self.attention(
                    op,
                    format!("{k} of {n} copies of {name} reached the Print folder before the app stopped; the original is in Review. Choose Send the remaining or Cancel print."),
                )
            }
            Settled::Forward => {
                let mut consumed = Vec::new();
                for f in &copies {
                    if !self.mark_sent(op.id, f)? {
                        consumed.push(f.dst.as_deref().map(file_name).unwrap_or_default());
                    }
                }
                let taken = taken(&consumed);
                self.journal
                    .set_state(op.id, Committed, taken.as_deref())
                    .map_err(|e| e.to_string())?;
                self.forget_moved(op);
                Ok(format!(
                    "Finished printing {name} after an unexpected stop: {n} of {n} copies reached the Print folder and it moved to Completed.{}",
                    taken.map(|t| format!(" {t}")).unwrap_or_default()
                ))
            }
        }
    }

    /// Brings every `move` step of `op` to its destination (when
    /// `forward` and each file is complete there) or back to its source.
    fn settle(&self, op: &Operation, forward: bool) -> Result<Settled, String> {
        let moves: Vec<&FileStep> = moves(op).collect();
        let at_src = |f: &FileStep| self.holds(&f.src, &f.hash);
        let at_dst = |f: &FileStep| f.dst.as_deref().is_some_and(|d| self.holds(d, &f.hash));
        if moves.iter().any(|f| !at_src(f) && !at_dst(f)) {
            return Ok(Settled::Stuck(self.places(&moves)));
        }
        // Every file is complete at a final name: its partials can go.
        for f in &moves {
            for p in [Some(&f.src), f.dst.as_ref()].into_iter().flatten() {
                self.sweep(&partial(p), f)?;
            }
        }
        if forward && moves.iter().all(|f| at_dst(f)) {
            for f in &moves {
                // A move across drives that was placed: dst is verified.
                if at_src(f) {
                    self.fs.remove_file(&f.src)?;
                }
                if f.state != FileState::Done {
                    self.mark(op.id, f, FileState::Done)?;
                }
            }
            return Ok(Settled::Forward);
        }
        for f in moves.iter().rev() {
            if let Some(dst) = f.dst.as_deref()
                && at_dst(f)
                && self.put_back(&f.src, dst, &f.hash).is_err()
            {
                return Ok(Settled::Stuck(self.places(&moves)));
            }
            if f.state != FileState::Skipped {
                self.mark(op.id, f, FileState::Skipped)?;
            }
        }
        Ok(Settled::Back)
    }

    /// Removes `path` if it is ours: `f`'s file, or smaller than it (a
    /// copy cut short). Another program's file stays.
    fn sweep(&self, path: &Path, f: &FileStep) -> Result<(), String> {
        match self.fs.hash_file(path) {
            Ok((h, size)) if h == f.hash || size < f.size => self.fs.remove_file(path),
            _ => Ok(()),
        }
    }

    /// Removes a copy step's staged copy: any of ours when `all`, else
    /// only one cut short (a checked copy stays to be sent).
    fn sweep_temp(&self, f: &FileStep, all: bool) -> Result<(), String> {
        let Some(temp) = f.temp.as_deref() else {
            return Ok(());
        };
        if all || !self.holds(temp, &f.hash) {
            self.sweep(temp, f)?;
        }
        Ok(())
    }

    /// Whether Print holds copy step `f` as we wrote it.
    fn in_print(&self, f: &FileStep) -> bool {
        f.dst.as_deref().is_some_and(|d| self.holds(d, &f.hash))
    }

    /// A copy that may be in Print is `done` while Print holds it, so it
    /// is never sent again; whether it is still there.
    fn mark_sent(&self, op: i64, f: &FileStep) -> Result<bool, String> {
        let there = self.in_print(f);
        if there && f.state != FileState::Done {
            self.mark(op, f, FileState::Done)?;
        }
        Ok(there)
    }

    /// An undo of a print: removes its copies still in Print (ours only).
    fn remove_left_copies(&self, op: &Operation) -> Result<Vec<String>, String> {
        let mut consumed = Vec::new();
        let left = op
            .files
            .iter()
            .filter(|f| f.action == FileAction::Remove && f.state == FileState::Planned);
        for f in left {
            let state = match self.remove_ours(&f.src, &f.hash) {
                Ok(true) => FileState::Done,
                _ => {
                    consumed.push(file_name(&f.src));
                    FileState::Skipped
                }
            };
            self.mark(op.id, f, state)?;
        }
        Ok(consumed)
    }

    fn mark(&self, op: i64, f: &FileStep, state: FileState) -> Result<(), String> {
        self.journal
            .set_file(op, f.seq, state)
            .map_err(|e| e.to_string())
    }

    /// Rolled back: every file is where it was.
    fn close(&self, op: &Operation, message: String) -> Result<String, String> {
        self.journal
            .set_state(op.id, Failed, Some(&message))
            .map_err(|e| e.to_string())?;
        Ok(message)
    }

    fn attention(&self, op: &Operation, message: String) -> Result<String, String> {
        self.journal
            .set_state(op.id, Attention, Some(&message))
            .map_err(|e| e.to_string())?;
        Ok(message)
    }

    /// Removes the photo whose files left Review, when this session's
    /// catalog holds it (the operation may be another folder's: photo ids
    /// are per catalog). Otherwise the next scan drops it.
    fn forget_moved(&self, op: &Operation) {
        let (Some(id), Some(main)) = (op.photo_id, moves(op).next()) else {
            return;
        };
        let root = self
            .settings
            .load_settings()
            .ok()
            .and_then(|s| s.open_folder);
        let ours = matches!(
            (self.catalog.photo(id), root),
            (Ok(Some(p)), Some(root)) if root.join(&p.assets.primary().path) == main.src
        );
        if ours {
            let _ = self.forget(id);
        }
    }
}

fn moves(op: &Operation) -> impl Iterator<Item = &FileStep> {
    op.files.iter().filter(|f| f.action == FileAction::Move)
}

/// The history line for copies the printer had already taken.
fn taken(consumed: &[String]) -> Option<String> {
    (!consumed.is_empty())
        .then(|| format!("Already taken by the printer: {}.", consumed.join(", ")))
}
