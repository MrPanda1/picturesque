//! Reprint: N more copies of a photo already printed, from its JPEG in
//! Completed, which stays there (SRD §6.6, ADR-0022). A reprint is a
//! `print` operation with copy steps only; staging, publishing, recovery
//! and undo are the print's own.

use std::path::Path;

use super::{PrintResult, RoutingError, RoutingService, check_unchanged, file_name};
use crate::ports::journal::{
    FileAction, FileState, FileStep, NewOperation, Operation, OperationKind, OperationState,
};

/// Where a print's original is while it runs: Review, or Completed for a
/// reprint.
pub(super) fn held(op: &Operation) -> &'static str {
    if op.is_reprint() {
        "Completed"
    } else {
        "Review"
    }
}

/// "print" or "reprint", for messages.
pub(super) fn verb(op: &Operation) -> &'static str {
    if op.is_reprint() { "reprint" } else { "print" }
}

impl RoutingService {
    /// Sends `copies` more copies of the JPEG printed by committed print
    /// (or reprint) `source` to the Print folder. The JPEG is only read:
    /// it stays in Completed.
    pub fn reprint(&self, source: i64, copies: u32) -> Result<PrintResult, RoutingError> {
        let _one = Self::lock();
        self.refuse_while_open()?;
        let settings = self.settings.load_settings()?;
        if copies == 0 || copies > settings.copies.max {
            return Err(RoutingError::Invalid(format!(
                "Reprint 1 to {} copies; got {copies}.",
                settings.copies.max
            )));
        }
        let (Some(print), Some(staging)) = (settings.print_folder, settings.staging_folder) else {
            return Err(RoutingError::Failed(
                "Set the Print and Staging folders in Settings before reprinting.".into(),
            ));
        };
        let op = self
            .journal
            .operation(source)?
            .filter(|op| op.kind == OperationKind::Print)
            .ok_or_else(|| RoutingError::NotFound(format!("There is no print {source}.")))?;
        let name = op.photo_name.clone();
        if op.state != OperationState::Committed {
            return Err(RoutingError::Failed(format!(
                "The print of {name} is {}; it is no longer printable.",
                op.state.as_str()
            )));
        }
        let (src, hash) = op.print_source().ok_or_else(|| {
            RoutingError::Failed(format!(
                "The print of {name} has no JPEG in the journal; it is no longer printable."
            ))
        })?;
        let src = src.to_path_buf();
        let fail = |reason: String| {
            RoutingError::Failed(format!(
                "Could not reprint {name}: {reason}. Nothing was sent."
            ))
        };
        let size = check_unchanged(self.fs.as_ref(), &src, &hash, "the Completed folder").map_err(
            |reason| {
                let why = if reason.contains("changed since") {
                    format!("{} was changed in the Completed folder", file_name(&src))
                } else {
                    reason
                };
                RoutingError::Failed(format!("{why}; it cannot be reprinted."))
            },
        )?;
        for (folder, path) in [("Print", &print), ("Staging", &staging)] {
            self.fs.probe_writable_dir(path).map_err(|reason| {
                fail(format!(
                    "the {folder} folder `{}` cannot be used ({reason}); check that it exists and that you can write to it",
                    path.display()
                ))
            })?;
        }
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
        let needs = [("Staging", staging.as_path(), size * u64::from(copies))];
        if let Some(reason) = self.short_of_space(&needs) {
            return Err(fail(reason));
        }
        // Named after the photo as it was in Review, so the numbering
        // continues after the first print's copies.
        let names = self.print_names_for(Path::new(&name), copies as usize, &print, &staging)?;
        let files: Vec<FileStep> = names
            .iter()
            .enumerate()
            .map(|(seq, n)| FileStep {
                seq: seq as u32,
                action: FileAction::Copy,
                src: src.clone(),
                temp: Some(staging.join(n)),
                dst: Some(print.join(n)),
                hash,
                size,
                state: FileState::Planned,
            })
            .collect();
        let id = self.journal.begin(&NewOperation {
            kind: OperationKind::Print,
            undoes: None,
            photo_id: None,
            photo_name: name.clone(),
            copies: Some(copies),
            batch: None,
            files,
        })?;
        let op = self.journal.operation(id)?.ok_or_else(|| {
            RoutingError::Failed(format!("Could not reprint {name}: the journal lost it."))
        })?;
        self.send(&op)
    }
}
