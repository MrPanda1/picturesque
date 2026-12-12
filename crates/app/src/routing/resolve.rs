//! Unfinished operations: listing them, and finishing or cancelling a
//! print that stopped after some copies reached Print (ADR-0020).

use super::{OpenOperation, ResolveAction, ResolveResult, RoutingError, RoutingService, file_name};
use crate::ports::journal::{FileAction, FileState, Operation, OperationKind, OperationState};

/// Copies of a print that reached the Print folder.
fn delivered(op: &Operation) -> u32 {
    op.files
        .iter()
        .filter(|f| f.action == FileAction::Copy && f.state == FileState::Done)
        .count() as u32
}

impl RoutingService {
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
                copies: op.copies,
                delivered: delivered(&op),
                error: op.error.clone(),
            })
            .collect())
    }

    /// Finishes or cancels an unfinished print.
    pub fn resolve(&self, id: i64, action: ResolveAction) -> Result<ResolveResult, RoutingError> {
        let _one = Self::lock();
        let op = self
            .journal
            .operation(id)?
            .ok_or_else(|| RoutingError::NotFound(format!("There is no operation {id}.")))?;
        // recovery: a `running` print (interrupted by a crash) is resolved
        // here too once startup recovery has reconciled its files with
        // the journal.
        if op.kind != OperationKind::Print || op.state != OperationState::Attention {
            return Err(RoutingError::Failed(format!(
                "The {} of {} is {}; only a print waiting for a choice can be finished or cancelled.",
                op.kind.as_str(),
                op.photo_name,
                op.state.as_str()
            )));
        }
        // A move to Completed that could not be put back: the operator
        // moves the files back first (the error says where they are).
        if let Some(f) = op
            .files
            .iter()
            .find(|f| f.action == FileAction::Move && !self.fs.exists(&f.src))
        {
            return Err(RoutingError::Failed(format!(
                "Could not resolve the print of {}: {} is not in Review. {}",
                op.photo_name,
                file_name(&f.src),
                op.error.as_deref().unwrap_or_default()
            )));
        }
        match action {
            ResolveAction::Finish => {
                // The original must still be what was printed.
                for f in op
                    .files
                    .iter()
                    .filter(|f| f.action == FileAction::Copy && f.state != FileState::Done)
                {
                    let staged = f.temp.as_deref().is_some_and(|t| self.holds(t, &f.hash));
                    if !staged && !self.holds(&f.src, &f.hash) {
                        return Err(RoutingError::Incomplete(format!(
                            "Could not send the remaining copies of {}: {} is no longer in Review as it was printed. Cancel the print instead.",
                            op.photo_name,
                            file_name(&f.src)
                        )));
                    }
                }
                let printed = self.send(&op)?;
                Ok(ResolveResult {
                    operation: id,
                    file_names: printed.file_names,
                    completed_name: Some(printed.completed_name),
                    consumed: Vec::new(),
                })
            }
            ResolveAction::Cancel => self.cancel(&op),
        }
    }

    /// Removes our copies still in Print and our staged copies; the
    /// original stays in Review.
    fn cancel(&self, op: &Operation) -> Result<ResolveResult, RoutingError> {
        let name = &op.photo_name;
        let mut consumed = Vec::new();
        for f in op.files.iter().filter(|f| f.action == FileAction::Copy) {
            if let Some(temp) = &f.temp {
                self.remove_ours(temp, &f.hash).map_err(|reason| {
                    RoutingError::Failed(format!(
                        "Could not cancel printing {name}: {} cannot be removed from the Staging folder ({reason}).",
                        file_name(temp)
                    ))
                })?;
            }
            let Some(dst) = f.dst.as_deref() else {
                continue;
            };
            if f.state != FileState::Done {
                continue;
            }
            // Missing, replaced, or held open by the printer software:
            // it is the printer's now (hard rule 3).
            if !matches!(self.remove_ours(dst, &f.hash), Ok(true)) {
                consumed.push(file_name(dst));
            }
            // Not in Print any more because of us, or the printer's.
            self.journal.set_file(op.id, f.seq, FileState::Skipped)?;
        }
        self.journal.set_state(
            op.id,
            OperationState::Failed,
            Some(&if consumed.is_empty() {
                "Cancelled by the operator.".to_owned()
            } else {
                format!(
                    "Cancelled by the operator; already taken by the printer: {}.",
                    consumed.join(", ")
                )
            }),
        )?;
        Ok(ResolveResult {
            operation: op.id,
            file_names: Vec::new(),
            completed_name: None,
            consumed,
        })
    }
}
