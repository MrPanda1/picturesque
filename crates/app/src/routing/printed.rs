//! The Printed tab's list: committed prints and reprints, newest first,
//! read from the journal (ADR-0022).

use std::path::PathBuf;

use chrono::NaiveDateTime;
use picturesque_core::hash::ContentHash;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{RoutingError, RoutingService};
use crate::ports::journal::{Operation, OperationState};

/// Prints read from the journal at a time.
const BATCH: usize = 200;

/// The journal's time form.
pub(super) const FORMAT: &str = "%Y-%m-%dT%H:%M:%SZ";

/// Arguments of `printed_photos`.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PrintedArgs {
    /// UTC, ISO 8601 (`2026-12-12T23:00:00Z`): prints from then on. The UI
    /// passes the local midnight of the first day shown.
    pub since: String,
}

/// One print or reprint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct PrintedPhoto {
    /// The journaled operation; `reprint_photo` takes it.
    #[ts(type = "number")]
    pub operation: i64,
    /// The photo's name as it was in Review.
    pub photo_name: String,
    /// UTC, ISO 8601.
    pub printed_at: String,
    pub copies: u32,
    /// Copies of a photo printed before, from Completed.
    pub reprint: bool,
    /// Whether the printed JPEG is still in Completed as printed (by its
    /// size; Reprint checks its contents), so it can be reprinted.
    pub in_completed: bool,
    /// Short version of the printed JPEG (12 hex digits of its hash), for
    /// image URLs.
    pub version: String,
}

/// What `printed_photos` returns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct PrintedPage {
    /// Newest first.
    pub photos: Vec<PrintedPhoto>,
    /// When the newest earlier print was made (UTC, ISO 8601), for Show
    /// more; `null` when there is none.
    pub older: Option<String>,
}

impl RoutingService {
    /// Committed prints and reprints since `since`, and when the newest
    /// earlier one was made.
    pub fn printed(&self, since: &str) -> Result<PrintedPage, RoutingError> {
        let ops = self.printed_since(since)?;
        // Earlier prints have smaller ids (ids grow with time); with none
        // since `since`, every print is earlier.
        let older = self
            .journal
            .committed_prints("", ops.last().map(|o| o.id), 1)?
            .pop()
            .map(|op| op.created_at);
        self.page(ops, older)
    }

    /// Every committed print and reprint since `since`, newest first.
    pub(super) fn printed_since(&self, since: &str) -> Result<Vec<Operation>, RoutingError> {
        // The journal's times compare as text, so only its own form works.
        let valid = NaiveDateTime::parse_from_str(since, FORMAT)
            .is_ok_and(|t| t.format(FORMAT).to_string() == since);
        if !valid {
            return Err(RoutingError::Invalid(format!(
                "`since` must be a UTC time like 2026-12-12T23:00:00Z; got `{since}`."
            )));
        }
        let mut ops: Vec<Operation> = Vec::new();
        loop {
            let batch = self
                .journal
                .committed_prints(since, ops.last().map(|o| o.id), BATCH)?;
            let full = batch.len() == BATCH;
            ops.extend(batch);
            if !full {
                break;
            }
        }
        Ok(ops)
    }

    fn page(
        &self,
        ops: Vec<Operation>,
        older: Option<String>,
    ) -> Result<PrintedPage, RoutingError> {
        let photos = ops
            .iter()
            .filter_map(|op| {
                let (_, hash) = op.print_source()?;
                Some(PrintedPhoto {
                    operation: op.id,
                    photo_name: op.photo_name.clone(),
                    printed_at: op.created_at.clone(),
                    copies: op.copies.unwrap_or(0),
                    reprint: op.is_reprint(),
                    in_completed: self.in_completed(op),
                    version: hash.to_hex()[..12].to_owned(),
                })
            })
            .collect();
        Ok(PrintedPage { photos, older })
    }

    /// Whether a print's JPEG is in Completed with its printed size.
    fn in_completed(&self, op: &Operation) -> bool {
        let Some((src, _)) = op.print_source() else {
            return false;
        };
        let size = op.files.first().map(|f| f.size);
        self.fs.stamp(src).is_ok_and(|s| Some(s.size) == size)
    }

    /// The JPEG committed print `op` copied and its hash, for its image:
    /// the prints the tab lists.
    pub fn printed_file(&self, op: i64) -> Result<Option<(PathBuf, ContentHash)>, RoutingError> {
        Ok(self
            .journal
            .operation(op)?
            .filter(|op| op.state == OperationState::Committed)
            .and_then(|op| op.print_source().map(|(p, h)| (p.to_path_buf(), h))))
    }
}
