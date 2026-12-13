//! When watched sources are scanned: soon after a change, and
//! periodically.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// How long a photo's files must stay unchanged before it is offered, so
/// files being copied in are complete (per photo, see `settle.rs`).
pub const SETTLE: Duration = Duration::from_secs(2);

/// How soon a watched folder is looked at after a change. Later changes
/// do not push the look back: each photo settles on its own, so a long
/// transfer does not hold back the photos it has already finished
/// (station testing, note 4). A burst of events gives one look.
pub const LOOK: Duration = Duration::from_millis(500);

#[derive(Debug)]
pub(super) struct Schedule {
    /// When each source with pending changes is due for a scan.
    changes: HashMap<i64, Instant>,
    last_rescan: Instant,
}

/// What is due now.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Due {
    /// Sources whose changes have settled.
    pub changed: Vec<i64>,
    /// Every watched source is due for its periodic scan.
    pub rescan: bool,
    /// How long until something else is due.
    pub wait: Option<Duration>,
}

impl Schedule {
    pub fn new(now: Instant) -> Self {
        Self {
            changes: HashMap::new(),
            last_rescan: now,
        }
    }

    /// A change at `now`: the source is scanned [`LOOK`] later, or sooner
    /// if a scan is already due; later changes never push it back.
    pub fn changed(&mut self, source: i64, now: Instant) {
        self.later(source, now + LOOK);
    }

    /// Scans `source` again at `at` at the latest, for files still
    /// settling.
    pub fn later(&mut self, source: i64, at: Instant) {
        let due = self.changes.entry(source).or_insert(at);
        *due = (*due).min(at);
    }

    /// Takes what is due at `now`; `rescan` is the periodic interval, if
    /// any.
    pub fn due(&mut self, now: Instant, rescan: Option<Duration>) -> Due {
        let mut due = Due::default();
        let mut wait: Option<Duration> = None;
        let mut soonest = |d: Duration| wait = Some(wait.map_or(d, |w| w.min(d)));
        self.changes.retain(|&id, &mut ready| {
            if ready <= now {
                due.changed.push(id);
                false
            } else {
                soonest(ready - now);
                true
            }
        });
        if let Some(interval) = rescan {
            let next = self.last_rescan + interval;
            if next <= now {
                due.rescan = true;
                self.last_rescan = now;
                soonest(interval);
            } else {
                soonest(next - now);
            }
        }
        due.changed.sort_unstable();
        due.wait = wait;
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: Duration = Duration::from_secs(1);

    #[test]
    fn a_change_is_due_soon_and_more_changes_do_not_push_it_back() {
        let t0 = Instant::now();
        let mut schedule = Schedule::new(t0);
        schedule.changed(7, t0);
        assert_eq!(schedule.due(t0, None).wait, Some(LOOK));
        // More changes before the look do not postpone it.
        schedule.changed(7, t0 + LOOK / 2);
        let due = schedule.due(t0 + LOOK, None);
        assert_eq!((due.changed, due.wait), (vec![7], None));
        assert_eq!(schedule.due(t0 + 9 * S, None), Due::default());
        // A rescan for settling files: the sooner time wins.
        schedule.later(7, t0 + 12 * S);
        schedule.later(7, t0 + 11 * S);
        assert_eq!(schedule.due(t0 + 10 * S, None).wait, Some(S));
        assert_eq!(schedule.due(t0 + 11 * S, None).changed, vec![7]);
    }

    #[test]
    fn watched_sources_are_rescanned_periodically() {
        let t0 = Instant::now();
        let mut schedule = Schedule::new(t0);
        let every = Some(60 * S);
        assert_eq!(schedule.due(t0 + 10 * S, every).wait, Some(50 * S));
        let due = schedule.due(t0 + 61 * S, every);
        assert!(due.rescan);
        assert_eq!(due.wait, Some(60 * S));
        assert!(!schedule.due(t0 + 62 * S, every).rescan);
        // A shorter interval applies right away.
        assert!(schedule.due(t0 + 72 * S, Some(10 * S)).rescan);
        // Changes and the rescan: the sooner one sets the wait.
        schedule.changed(1, t0 + 72 * S);
        assert_eq!(schedule.due(t0 + 72 * S, every).wait, Some(LOOK));
    }
}
