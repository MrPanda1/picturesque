//! Photos arriving in the folder (a camera still writing, a copy over the
//! network) are offered to the queue only once their files have settled:
//! the same size and modification time at two looks at least
//! [`SETTLE`](super::schedule::SETTLE) apart (SRD §9.2).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::path_key;
use crate::ports::pipeline::JobFile;

/// How long to wait before looking again at files that look settled but
/// are not ready (still open for writing, or a JPEG without its end), at
/// least: also when no settle delay is set.
const RETRY: Duration = Duration::from_millis(500);
/// Looks at a settled JPEG without its end before it is offered anyway,
/// to fail as incomplete where the Activity view shows it.
const INCOMPLETE_LOOKS: u32 = 3;

/// What a closer look at settled files found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Probe {
    Ready,
    /// Another program still has a file open for writing.
    InUse,
    /// A JPEG lacks its end-of-image marker.
    Incomplete,
}

#[derive(Debug)]
struct Seen {
    files: Vec<JobFile>,
    since: Instant,
    /// Probed ready (or offered anyway): not probed again until the files
    /// change.
    ready: bool,
    incomplete: u32,
}

#[derive(Debug)]
pub(super) struct Settling {
    /// Each photo's files as last seen, by primary path.
    seen: HashMap<PathBuf, Seen>,
    /// Photos the app put there itself (Undo), ready at the next look,
    /// by [`path_key`].
    trusted: HashSet<String>,
    /// How long files must stay unchanged.
    after: Duration,
}

impl Settling {
    pub fn new(after: Duration) -> Self {
        Self {
            seen: HashMap::new(),
            trusted: HashSet::new(),
            after,
        }
    }

    /// Records a look at a photo's files at `now`: `None` when they may be
    /// offered, else how long until they may be. Once they have not
    /// changed for [`Self::after`], `probe` is asked (once per version of
    /// the files) whether they are ready.
    pub fn check(
        &mut self,
        key: &Path,
        files: &[JobFile],
        now: Instant,
        probe: impl FnOnce() -> Probe,
    ) -> Option<Duration> {
        // Not short-circuited: every trusted file of the photo is used up.
        let trusted = files.iter().fold(false, |any, f| {
            self.trusted.remove(&path_key(&f.path)) | any
        });
        let seen = match self.seen.get_mut(key) {
            Some(seen) if seen.files == files => seen,
            _ => {
                let fresh = Seen {
                    files: files.to_vec(),
                    since: now,
                    ready: false,
                    incomplete: 0,
                };
                self.seen.insert(key.to_path_buf(), fresh);
                self.seen.get_mut(key).expect("just inserted")
            }
        };
        if trusted || seen.ready {
            seen.ready = true;
            return None;
        }
        let ready = seen.since + self.after;
        if ready > now {
            return Some(ready - now);
        }
        let again = self.after.max(RETRY);
        match probe() {
            Probe::Ready => {}
            Probe::InUse => {
                seen.since = now;
                return Some(again);
            }
            Probe::Incomplete => {
                seen.incomplete += 1;
                // Not probed again for the settle delay, so the looks stay
                // that far apart however often the folder is scanned.
                seen.since = now;
                if seen.incomplete < INCOMPLETE_LOOKS {
                    return Some(again);
                }
            }
        }
        seen.ready = true;
        None
    }

    /// Makes the photo holding `path` ready at its next look: its files
    /// are complete.
    pub fn trust(&mut self, path: &Path) {
        self.trusted.insert(path_key(path));
    }

    /// Forgets photos the last scan did not find.
    pub fn keep(&mut self, found: &HashSet<PathBuf>) {
        self.seen.retain(|key, _| found.contains(key));
        self.trusted.clear();
    }
}

#[cfg(test)]
mod tests {
    use picturesque_core::media::MediaFormat;

    use super::*;

    fn files(size: u64, modified: i64) -> Vec<JobFile> {
        vec![JobFile {
            path: "/r/a.jpg".into(),
            format: MediaFormat::Jpeg,
            size,
            modified_ns: Some(modified),
        }]
    }

    #[test]
    fn files_are_ready_once_unchanged_for_the_delay_and_probed_ready() {
        use Probe::*;
        const S: Duration = Duration::from_secs(1);
        let t0 = Instant::now();
        let key = Path::new("/r/a.jpg");
        // (look at, size, mtime, probe answer, expected wait)
        let looks: &[(u32, u64, i64, Probe, Option<Duration>)] = &[
            (0, 10, 1, Ready, Some(2 * S)),  // new
            (1, 10, 1, Ready, Some(S)),      // unchanged, too soon
            (2, 20, 2, Ready, Some(2 * S)),  // grew: starts again
            (3, 20, 3, Ready, Some(2 * S)),  // touched: starts again
            (5, 20, 3, InUse, Some(2 * S)),  // still open: starts again
            (7, 20, 3, Ready, None),         // settled and ready
            (9, 20, 3, InUse, None),         // ready once: not probed again
            (10, 30, 4, Ready, Some(2 * S)), // rewritten
            (12, 30, 4, Incomplete, Some(2 * S)),
            (13, 30, 4, Incomplete, Some(S)), // too soon to look again
            (14, 30, 4, Incomplete, Some(2 * S)),
            (16, 30, 4, Incomplete, None), // offered, to fail as incomplete
            (17, 30, 4, Incomplete, None),
        ];
        let mut settling = Settling::new(2 * S);
        for &(at, size, modified, probe, wait) in looks {
            assert_eq!(
                settling.check(key, &files(size, modified), t0 + at * S, || probe),
                wait,
                "look at {at}s"
            );
        }
        // A photo that left and came back is new again.
        settling.keep(&HashSet::new());
        let t = t0 + 20 * S;
        assert_eq!(settling.check(key, &files(30, 4), t, || Ready), Some(2 * S));
        // A photo the app put there is ready at once, in any case.
        // Named as Windows would, in any case.
        settling.trust(Path::new(if cfg!(windows) {
            "/r/A.JPG"
        } else {
            "/r/a.jpg"
        }));
        assert_eq!(settling.check(key, &files(30, 5), t, || InUse), None);
        assert_eq!(settling.check(key, &files(30, 6), t, || Ready), Some(2 * S));
        // With no delay (tests), ready files are ready at the first look;
        // others are looked at again soon, not at once.
        let mut quick = Settling::new(Duration::ZERO);
        assert_eq!(quick.check(key, &files(1, 1), t0, || Ready), None);
        assert_eq!(quick.check(key, &files(2, 2), t0, || InUse), Some(RETRY));
    }

    /// Scans every 0.5 s during a long transfer do not use up the looks at
    /// a JPEG without its end: they stay `SETTLE` apart (SRD §9.2).
    #[test]
    fn looks_at_an_incomplete_jpeg_stay_apart_however_often_it_is_scanned() {
        use super::super::schedule::SETTLE;
        let t0 = Instant::now();
        let key = Path::new("/r/a.jpg");
        let mut settling = Settling::new(SETTLE);
        let mut probes = 0;
        let mut offered = None;
        for look in 0..20u32 {
            let at = Duration::from_millis(500) * look;
            let wait = settling.check(key, &files(30, 4), t0 + at, || {
                probes += 1;
                Probe::Incomplete
            });
            if wait.is_none() {
                offered = Some(at);
                break;
            }
        }
        assert_eq!(offered, Some(3 * SETTLE), "offered too soon or never");
        assert_eq!(probes, INCOMPLETE_LOOKS);
    }
}
