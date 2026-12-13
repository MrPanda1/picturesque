//! Startup recovery (ADR-0020): every open operation, `running` (a crash
//! stopped it) or `attention` (it waits for the operator, and a crash may
//! have stopped finishing or cancelling it), is reconciled with the
//! files, before the first scan of Review. Dismiss reuses it.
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

use super::reprint::{held, verb};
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
    /// Reconciles every open operation with the files. Returns what it
    /// did, one line per operation, for the operator.
    pub fn recover(&self) -> Vec<String> {
        let _one = Self::lock();
        let open = match self.journal.open_operations() {
            Ok(open) => open,
            Err(e) => return vec![format!("Could not check for interrupted actions: {e}.")],
        };
        open.into_iter()
            .filter_map(|op| {
                let line = self.recover_op(&op).unwrap_or_else(|e| {
                    let moves: Vec<&FileStep> = moves(&op).collect();
                    let places = if moves.is_empty() {
                        String::new()
                    } else {
                        format!(": {}", self.places(&moves))
                    };
                    let kind = if op.kind == OperationKind::Print {
                        verb(&op)
                    } else {
                        op.kind.as_str()
                    };
                    let message = format!(
                        "The interrupted {kind} of {} could not be finished ({e}){places}.",
                        op.photo_name
                    );
                    // If this fails too it stays running: retried at the
                    // next start.
                    let _ = self.journal.set_state(op.id, Attention, Some(&message));
                    message
                });
                // One already waiting that still waits: its dialog says it.
                let waits = |o: &Operation| o.state == Attention;
                let still = self.journal.operation(op.id).ok().flatten();
                (!(waits(&op) && still.as_ref().is_some_and(waits))).then_some(line)
            })
            .collect()
    }

    /// Settles `op` with its files: closed, committed, or `attention`
    /// with a fresh message saying where its files are.
    pub(super) fn recover_op(&self, op: &Operation) -> Result<String, String> {
        let name = &op.photo_name;
        let fix = "Move them back together by hand, then choose I've fixed it.";
        match op.kind {
            OperationKind::Print => self.recover_print(op),
            OperationKind::Reject => match self.settle(op, true)? {
                Settled::Forward => {
                    let message = format!("Finished rejecting {name} after an unexpected stop.");
                    self.committed(op, &message)?;
                    self.forget_moved(op);
                    Ok(message)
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
                // An undo of a reprint only removes copies.
                let reprint = print && moves(op).next().is_none();
                let (doing, held) = if reprint {
                    ("reprinting", "Completed")
                } else if print {
                    ("printing", "Completed")
                } else {
                    ("rejecting", "Reject")
                };
                match self.settle(op, true)? {
                    Settled::Forward => {
                        let consumed = self.remove_left_copies(op)?;
                        let outcome = if reprint {
                            "its reprint copies were removed"
                        } else {
                            "it is back in Review"
                        };
                        let message = format!(
                            "Finished undoing {doing} {name} after an unexpected stop; {outcome}.{}",
                            taken(&consumed)
                        );
                        self.committed(op, &message)?;
                        Ok(message)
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
        let (doing, held) = (format!("{}ing", verb(op)), held(op));
        let finished = if op.is_reprint() {
            "it stays in Completed"
        } else {
            "it moved to Completed"
        };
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
        // A cancel that stopped: its copies may be gone because of us.
        let cancelling = copies.iter().any(|f| f.state == FileState::Skipped);
        // The originals move only once every copy is in Print.
        let every = k > 0 && k == copies.len() && !cancelling;
        match self.settle(op, every)? {
            Settled::Stuck(places) => self.attention(
                op,
                format!("Printing {name} was interrupted after {k} of {n} copies reached the Print folder, and its files are not all in one place: {places}. Move them back to {held} by hand, then choose Send the remaining or Cancel {}.", verb(op)),
            ),
            Settled::Back if k == 0 => {
                for f in &copies {
                    self.unstage(op.id, f, true)?;
                }
                self.close(
                    op,
                    format!("{} {name} was interrupted before any copy reached the Print folder; it is still in {held}.", capital(&doing)),
                )
            }
            Settled::Back => {
                for (f, published) in copies.iter().zip(&published) {
                    if *published {
                        self.mark_sent(op.id, f)?;
                    } else {
                        // Checked staged copies stay for Send the remaining.
                        self.unstage(op.id, f, false)?;
                    }
                }
                if cancelling {
                    return self.attention(
                        op,
                        format!("Cancelling the {} of {name} was interrupted; the original is in {held}. Choose Cancel {} again.", verb(op), verb(op)),
                    );
                }
                let when = if op.state == Running {
                    " before the app stopped"
                } else {
                    ""
                };
                self.attention(
                    op,
                    format!("{k} of {n} copies of {name} reached the Print folder{when}; the original is in {held}. Choose Send the remaining or Cancel {}.", verb(op)),
                )
            }
            Settled::Forward => {
                let mut consumed = Vec::new();
                for f in &copies {
                    if !self.mark_sent(op.id, f)? {
                        consumed.push(f.dst.as_deref().map(file_name).unwrap_or_default());
                    }
                }
                let message = format!(
                    "Finished {doing} {name} after an unexpected stop: {n} of {n} copies reached the Print folder and {finished}.{}",
                    taken(&consumed)
                );
                self.committed(op, &message)?;
                self.forget_moved(op);
                Ok(message)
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

    /// Clears copy step `f`'s Staging name: any of our copies there when
    /// `all`, else only one that is not checked (a checked copy stays to
    /// be sent). The step is `planned` first, so a gone staged copy never
    /// counts as published; a step a cancel skipped stays skipped while
    /// the print is open. A `planned` step's name was reserved by the
    /// journal in our own Staging folder, so whatever is there is a copy
    /// we tore (it may be full size): it is removed whatever its hash.
    fn unstage(&self, op: i64, f: &FileStep, all: bool) -> Result<(), String> {
        let temp = f.temp.as_deref().filter(|t| self.fs.exists(t));
        let remove = temp.is_some_and(|t| all || !self.holds(t, &f.hash));
        let planned = f.state == FileState::Planned;
        if !planned && (all || (remove && f.state != FileState::Skipped)) {
            self.mark(op, f, FileState::Planned)?;
        }
        match temp {
            Some(t) if remove && planned => self.fs.remove_file(t),
            Some(t) if remove => self.sweep(t, f),
            _ => Ok(()),
        }
    }

    /// Whether Print holds copy step `f` as we wrote it.
    fn in_print(&self, f: &FileStep) -> bool {
        f.dst.as_deref().is_some_and(|d| self.holds(d, &f.hash))
    }

    /// A copy that may be in Print is `done` while Print holds it, so it
    /// is never sent again; whether it is still there. A step a cancel
    /// skipped stays skipped: only Cancel print can close the print.
    fn mark_sent(&self, op: i64, f: &FileStep) -> Result<bool, String> {
        let there = self.in_print(f);
        if there && !matches!(f.state, FileState::Done | FileState::Skipped) {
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

    /// Every file is at its destination: committed, with what recovery
    /// did as its history.
    fn committed(&self, op: &Operation, message: &str) -> Result<(), String> {
        self.journal
            .set_state(op.id, Committed, Some(message))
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

pub(super) fn moves(op: &Operation) -> impl Iterator<Item = &FileStep> {
    op.files.iter().filter(|f| f.action == FileAction::Move)
}

/// `s` with its first letter in upper case.
fn capital(s: &str) -> String {
    let mut chars = s.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// The sentence for copies the printer had already taken, with a leading
/// space; empty when there are none.
fn taken(consumed: &[String]) -> String {
    if consumed.is_empty() {
        String::new()
    } else {
        format!(" Already taken by the printer: {}.", consumed.join(", "))
    }
}
