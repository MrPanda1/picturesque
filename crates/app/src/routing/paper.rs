//! Prints left in the printer's paper pack, and prints per day, from the
//! journal (ADR-0024). Counted, not stored: a print that reached Print
//! uses paper even if the app stopped right after. Days use one UTC
//! offset, today's, so prints near midnight across a daylight-saving
//! change may land on the next or previous day.

use std::collections::BTreeMap;

use chrono::{DateTime, FixedOffset, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{RoutingError, RoutingService};
use crate::ports::journal::{FileAction, FileState, OperationKind, StepCount};

/// Arguments of `set_paper_left`.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SetPaperArgs {
    /// Prints left now, 0–9999; a new pack is `per_pack`.
    pub left: u32,
}

/// What `paper_status` returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct PaperStatus {
    /// Prints left; below zero when more were sent than the pack holds.
    #[ts(type = "number")]
    pub left: i64,
    pub per_pack: u32,
}

/// Arguments of `print_history`.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PrintHistoryArgs {
    /// UTC, ISO 8601: prints from then on.
    pub since: String,
    /// The station's offset from UTC in minutes (east positive), so days
    /// are the operator's local days.
    pub utc_offset_minutes: i32,
}

/// Prints on one local day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct PrintDay {
    /// Local date, `YYYY-MM-DD`.
    pub day: String,
    /// Photos printed or reprinted (committed, not undone).
    pub photos: u32,
    /// Copies those sent to Print.
    pub copies: u32,
}

/// Paper the journal counts as used: every copy step of a print that is
/// in Print or was taken by the printer (`done`; `placed` while a print
/// waits for the operator), less every copy an undo removed from Print.
/// Cancel keeps the copies the printer took as `done`.
fn paper_used(counts: &[StepCount]) -> i64 {
    counts
        .iter()
        .map(|c| {
            let n = c.count as i64;
            match (c.kind, c.action, c.state) {
                (OperationKind::Print, FileAction::Copy, FileState::Done | FileState::Placed) => n,
                (OperationKind::Undo, FileAction::Remove, FileState::Done) => -n,
                _ => 0,
            }
        })
        .sum()
}

impl RoutingService {
    pub fn paper_status(&self) -> Result<PaperStatus, RoutingError> {
        let paper = self.settings.load_settings()?.paper;
        let used = paper_used(&self.journal.step_counts()?) - paper.used_then;
        Ok(PaperStatus {
            left: i64::from(paper.left) - used,
            per_pack: paper.per_pack,
        })
    }

    /// Sets the prints left now (a new pack, or the printer's own count).
    pub fn set_paper_left(&self, left: u32) -> Result<PaperStatus, RoutingError> {
        if left > 9999 {
            return Err(RoutingError::Invalid(format!(
                "Prints left must be 0–9999, got {left}."
            )));
        }
        // No print runs meanwhile, so the total is exact.
        let _one = Self::lock();
        let used_then = paper_used(&self.journal.step_counts()?);
        // ponytail: load-modify-save without the settings writers' lock;
        // the editor is modal, so it never overlaps Settings or a folder
        // switch. Share one settings lock if that changes.
        let mut settings = self.settings.load_settings()?;
        settings.paper.left = left;
        settings.paper.used_then = used_then;
        self.settings.save_settings(&settings)?;
        Ok(PaperStatus {
            left: i64::from(left),
            per_pack: settings.paper.per_pack,
        })
    }

    /// Committed prints and reprints since `since`, per local day, newest
    /// day first; days without prints are left out.
    pub fn print_history(
        &self,
        since: &str,
        utc_offset_minutes: i32,
    ) -> Result<Vec<PrintDay>, RoutingError> {
        let offset = FixedOffset::east_opt(utc_offset_minutes * 60).ok_or_else(|| {
            RoutingError::Invalid(format!(
                "`utc_offset_minutes` must be within a day, got {utc_offset_minutes}."
            ))
        })?;
        let ops = self.printed_since(since)?;
        let mut days: BTreeMap<String, PrintDay> = BTreeMap::new();
        for op in ops {
            let Ok(at) = NaiveDateTime::parse_from_str(&op.created_at, super::printed::FORMAT)
            else {
                continue;
            };
            let day = DateTime::<Utc>::from_naive_utc_and_offset(at, Utc)
                .with_timezone(&offset)
                .format("%Y-%m-%d")
                .to_string();
            let entry = days.entry(day.clone()).or_insert(PrintDay {
                day,
                photos: 0,
                copies: 0,
            });
            entry.photos += 1;
            entry.copies += op.copies.unwrap_or(0);
        }
        Ok(days.into_values().rev().collect())
    }
}
