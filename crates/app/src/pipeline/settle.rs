//! Photos arriving in the folder (a camera still writing, a copy over the
//! network) are offered to the queue only once their files have settled:
//! the same size and modification time at two looks at least
//! [`SETTLE`](super::schedule::SETTLE) apart (SRD §9.2).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::ports::pipeline::JobFile;

#[derive(Debug)]
pub(super) struct Settling {
    /// Each photo's files as last seen, by primary path, and since when
    /// they have looked like that.
    seen: HashMap<PathBuf, (Vec<JobFile>, Instant)>,
    /// Photos the app put there itself (Undo), ready at the next look.
    trusted: HashSet<PathBuf>,
    /// How long files must stay unchanged.
    pub after: Duration,
}

impl Settling {
    pub fn new(after: Duration) -> Self {
        Self {
            seen: HashMap::new(),
            trusted: HashSet::new(),
            after,
        }
    }

    /// Records a look at a photo's files at `now`: `None` when they have
    /// not changed for [`Self::after`], else how long until they may have.
    pub fn check(&mut self, key: &Path, files: &[JobFile], now: Instant) -> Option<Duration> {
        let since = match self.seen.get(key) {
            Some((seen, since)) if seen == files => *since,
            _ => {
                self.seen.insert(key.to_path_buf(), (files.to_vec(), now));
                now
            }
        };
        let ready = since + self.after;
        // Not short-circuited: every trusted file of the photo is used up.
        let trusted = files
            .iter()
            .fold(false, |any, f| self.trusted.remove(&f.path) | any);
        (ready > now && !trusted).then(|| ready - now)
    }

    /// Makes the photo holding `path` ready at its next look: its files
    /// are complete.
    pub fn trust(&mut self, path: &Path) {
        self.trusted.insert(path.to_path_buf());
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
    fn files_are_ready_once_unchanged_for_the_delay() {
        const S: Duration = Duration::from_secs(1);
        let t0 = Instant::now();
        let key = Path::new("/r/a.jpg");
        // (look at, size, mtime, expected wait)
        let looks: &[(u32, u64, i64, Option<Duration>)] = &[
            (0, 10, 1, Some(2 * S)), // new
            (1, 10, 1, Some(S)),     // unchanged, too soon
            (2, 20, 2, Some(2 * S)), // grew: starts again
            (3, 20, 3, Some(2 * S)), // touched: starts again
            (5, 20, 3, None),        // unchanged for the delay
            (9, 20, 3, None),
        ];
        let mut settling = Settling::new(2 * S);
        for &(at, size, modified, wait) in looks {
            assert_eq!(
                settling.check(key, &files(size, modified), t0 + at * S),
                wait,
                "look at {at}s"
            );
        }
        // A photo that left and came back is new again.
        settling.keep(&HashSet::new());
        assert_eq!(settling.check(key, &files(20, 3), t0 + 10 * S), Some(2 * S));
        // A photo the app put there is ready at once, that time only.
        settling.trust(key);
        assert_eq!(settling.check(key, &files(20, 4), t0 + 10 * S), None);
        assert_eq!(settling.check(key, &files(20, 5), t0 + 10 * S), Some(2 * S));
        // With no delay (tests), files are ready at the first look.
        assert_eq!(
            Settling::new(Duration::ZERO).check(key, &files(1, 1), t0),
            None
        );
    }
}
