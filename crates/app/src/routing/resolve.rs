//! Unfinished operations: listing them, and finishing or cancelling a
//! print that stopped after some copies reached Print, or marking a
//! reject or undo fixed by hand (ADR-0020).

use super::recover::moves;
use super::reprint::{held, verb};
use super::{
    OpenOperation, ResolveAction, ResolveResult, RoutingError, RoutingService, check_unchanged,
    file_name,
};
use crate::ports::journal::{
    FileAction, FileState, FileStep, Operation, OperationKind, OperationState,
};

impl RoutingService {
    /// Copies of a print that reached (or may have reached) the Print
    /// folder.
    fn delivered(&self, op: &Operation) -> u32 {
        op.files
            .iter()
            .filter(|f| f.action == FileAction::Copy && self.may_be_published(f))
            .count() as u32
    }

    /// Operations that are interrupted or wait for the operator, oldest
    /// first.
    pub fn open_operations(&self) -> Result<Vec<OpenOperation>, RoutingError> {
        Ok(self
            .journal
            .open_operations()?
            .into_iter()
            .map(|op| OpenOperation {
                operation: op.id,
                kind: op.kind.as_str().into(),
                state: op.state.as_str().into(),
                photo_name: op.photo_name.clone(),
                reprint: op.is_reprint(),
                copies: op.copies,
                delivered: self.delivered(&op),
                error: op.error.clone(),
            })
            .collect())
    }

    /// Finishes or cancels an unfinished print, or dismisses a reject or
    /// undo the operator put back together by hand.
    pub fn resolve(&self, id: i64, action: ResolveAction) -> Result<ResolveResult, RoutingError> {
        let _one = Self::lock();
        let op = self
            .journal
            .operation(id)?
            .ok_or_else(|| RoutingError::NotFound(format!("There is no operation {id}.")))?;
        if op.state != OperationState::Attention {
            return Err(RoutingError::Failed(format!(
                "The {} of {} is {}; only an operation waiting for the operator can be resolved.",
                op.kind.as_str(),
                op.photo_name,
                op.state.as_str()
            )));
        }
        // A reject or undo that could not be put back together: the
        // operator fixed its files by hand and says so. Recovery checks
        // where they are now and closes it (or commits it, when they were
        // moved forward); still not in one place, it stays waiting.
        if op.kind != OperationKind::Print {
            if action != ResolveAction::Dismiss {
                return Err(RoutingError::Failed(format!(
                    "The {} of {} is not a print; once its files are back in place, mark it fixed.",
                    op.kind.as_str(),
                    op.photo_name
                )));
            }
            let message = self.recover_op(&op).map_err(RoutingError::Failed)?;
            let still = self.journal.operation(id)?.map(|o| o.state);
            if still == Some(OperationState::Attention) {
                return Err(RoutingError::Failed(message));
            }
            return Ok(ResolveResult {
                operation: id,
                file_names: Vec::new(),
                completed_name: None,
                consumed: Vec::new(),
            });
        }
        let not_dismissed = || {
            RoutingError::Failed(format!(
                "The {} of {} cannot be dismissed: send the remaining copies or cancel it.",
                verb(&op),
                op.photo_name
            ))
        };
        if action == ResolveAction::Dismiss {
            return Err(not_dismissed());
        }
        match action {
            ResolveAction::Finish => {
                // A cancel that stopped may have removed copies from
                // Print: they must not count as sent.
                if op
                    .files
                    .iter()
                    .any(|f| f.action == FileAction::Copy && f.state == FileState::Skipped)
                {
                    return Err(RoutingError::Failed(format!(
                        "Cancelling the {} of {} was started; cancel it again.",
                        verb(&op),
                        op.photo_name
                    )));
                }
                // A move to Completed that could not be put back: the
                // operator moves the files back first.
                if let Some(f) = op
                    .files
                    .iter()
                    .find(|f| f.action == FileAction::Move && !self.fs.exists(&f.src))
                {
                    let moves: Vec<&FileStep> = moves(&op).collect();
                    return Err(RoutingError::Failed(format!(
                        "Could not send the remaining copies of {}: {} is not in Review ({}). Move it back to Review, or cancel the print.",
                        op.photo_name,
                        file_name(&f.src),
                        self.places(&moves)
                    )));
                }
                // The originals must still be what was printed: a rename
                // to Completed on the same drive checks nothing.
                for f in op.files.iter().filter(|f| f.action == FileAction::Move) {
                    check_unchanged(self.fs.as_ref(), &f.src, &f.hash, "the Review folder")
                        .map_err(|reason| {
                            RoutingError::Incomplete(format!(
                                "Could not send the remaining copies of {}: {reason}. Cancel the print instead.",
                                op.photo_name
                            ))
                        })?;
                }
                // A reprint's source must still be in Completed as it was.
                if op.is_reprint()
                    && let Some((src, hash)) = op.print_source()
                {
                    check_unchanged(self.fs.as_ref(), src, &hash, "the Completed folder")
                        .map_err(|reason| {
                            RoutingError::Incomplete(format!(
                                "Could not send the remaining reprint copies of {}: {reason}. Cancel instead.",
                                op.photo_name
                            ))
                        })?;
                }
                // A copy that may have reached Print is never sent again:
                // ours if it is still there, else the printer's.
                let mut consumed = Vec::new();
                for f in op.files.iter().filter(|f| {
                    f.action == FileAction::Copy
                        && f.state != FileState::Done
                        && self.may_be_published(f)
                }) {
                    match f.dst.as_deref() {
                        Some(dst) if self.holds(dst, &f.hash) => {
                            self.journal.set_file(op.id, f.seq, FileState::Done)?;
                        }
                        dst => consumed.push(dst.map(file_name).unwrap_or_default()),
                    }
                }
                let printed = self.send(&op)?;
                Ok(ResolveResult {
                    operation: id,
                    file_names: printed.file_names,
                    completed_name: Some(printed.completed_name),
                    consumed,
                })
            }
            ResolveAction::Cancel => self.cancel(&op),
            ResolveAction::Dismiss => Err(not_dismissed()),
        }
    }

    /// Removes our copies still in Print and our staged copies. The
    /// originals are never touched: the history says where they are.
    fn cancel(&self, op: &Operation) -> Result<ResolveResult, RoutingError> {
        let name = &op.photo_name;
        let mut consumed = Vec::new();
        // Each step is journaled `skipped` before its files are touched, so
        // a cancel that stops is never taken for copies the printer took
        // (Finish refuses it; recovery asks to cancel again). A step
        // already skipped is checked again: removing our copy twice does
        // nothing.
        let copies = op.files.iter().filter(|f| f.action == FileAction::Copy);
        for f in copies {
            // Decided before the staged copy is removed below.
            let published = self.may_be_published(f);
            let skipped = f.state == FileState::Skipped;
            if !skipped {
                self.journal.set_file(op.id, f.seq, FileState::Skipped)?;
            }
            if let Some(temp) = &f.temp {
                self.remove_ours(temp, &f.hash).map_err(|reason| {
                    RoutingError::Failed(format!(
                        "Could not cancel {}ing {name}: {} cannot be removed from the Staging folder ({reason}). The {} still waits; close the program using it, then choose Cancel {} again.",
                        verb(op),
                        file_name(temp),
                        verb(op),
                        verb(op)
                    ))
                })?;
            }
            let (true, Some(dst)) = (published, f.dst.as_deref()) else {
                continue;
            };
            // Missing, replaced, or held open by the printer software: it
            // is the printer's now (hard rule 3). Gone after an earlier
            // skip: we may have removed it ourselves.
            if !matches!(self.remove_ours(dst, &f.hash), Ok(true)) {
                // The printer's: its paper is used (ADR-0024).
                self.journal.set_file(op.id, f.seq, FileState::Done)?;
                if !skipped {
                    consumed.push(file_name(dst));
                }
            }
        }
        let mut message = if consumed.is_empty() {
            "Cancelled by the operator.".to_owned()
        } else {
            format!(
                "Cancelled by the operator; already taken by the printer: {}.",
                consumed.join(", ")
            )
        };
        let moves: Vec<&FileStep> = moves(op).collect();
        if moves.iter().any(|f| !self.holds(&f.src, &f.hash)) {
            message.push_str(&format!(
                " The original is not all in {}: {}.",
                held(op),
                self.places(&moves)
            ));
        }
        self.journal
            .set_state(op.id, OperationState::Failed, Some(&message))?;
        Ok(ResolveResult {
            operation: op.id,
            file_names: Vec::new(),
            completed_name: None,
            consumed,
        })
    }
}
