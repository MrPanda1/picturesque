//! A continuous transfer, on a fake clock: each photo is offered soon
//! after its own files settle, while later photos are still arriving
//! (station testing, note 4).

use std::path::PathBuf;
use std::time::{Duration, Instant};

use picturesque_core::media::MediaFormat;

use super::super::schedule::{LOOK, SETTLE, Schedule};
use super::super::settle::{Probe, Settling};
use crate::ports::pipeline::JobFile;

#[test]
fn a_transfer_does_not_hold_back_the_photos_it_has_finished() {
    const TICK: Duration = Duration::from_millis(50);
    const PHOTOS: u32 = 20;
    // Each photo takes 500 ms to write, in 10 steps, back to back.
    const STEPS: u32 = 10;
    let write = Duration::from_millis(500);
    let t0 = Instant::now();
    let done_at = |i: u32| write * (i + 1);
    // Size of photo `i` at `at` since the start (0 before it starts).
    let size = |i: u32, at: Duration| -> u64 {
        let begun = at.saturating_sub(write * i);
        u64::from(
            (begun.as_millis() * u128::from(STEPS) / write.as_millis()).min(STEPS.into()) as u32,
        )
    };

    let mut schedule = Schedule::new(t0);
    let mut settling = Settling::new(SETTLE);
    let mut offered: Vec<Option<Duration>> = vec![None; PHOTOS as usize];
    let mut at = Duration::ZERO;
    while offered.iter().any(Option::is_none) {
        assert!(at < 60 * write, "not every photo was offered");
        let now = t0 + at;
        // A step of the transfer changes the folder.
        if at < done_at(PHOTOS - 1) && at.as_millis().is_multiple_of((write / STEPS).as_millis()) {
            schedule.changed(1, now);
        }
        if schedule.due(now, None).changed == [1] {
            // Scans take no time on the fake clock: looks stay LOOK apart.
            schedule.scanned(1, now, Duration::ZERO);
            let mut wait: Option<Duration> = None;
            for i in (0..PHOTOS).filter(|&i| size(i, at) > 0) {
                let path = PathBuf::from(format!("/review/IMG_{i}.JPG"));
                let files = [JobFile {
                    path: path.clone(),
                    format: MediaFormat::Jpeg,
                    size: size(i, at),
                    modified_ns: Some(size(i, at) as i64),
                }];
                let complete = at >= done_at(i);
                match settling.check(&path, &files, now, || {
                    if complete { Probe::Ready } else { Probe::InUse }
                }) {
                    None => {
                        offered[i as usize].get_or_insert(at);
                    }
                    Some(left) => wait = Some(wait.map_or(left, |w| w.min(left))),
                }
            }
            if let Some(wait) = wait {
                schedule.later(1, now + wait);
            }
        }
        at += TICK;
    }

    for (i, offered) in offered.iter().enumerate() {
        let i = i as u32;
        let offered = offered.unwrap();
        // Never before its files have been unchanged for SETTLE.
        assert!(offered >= done_at(i) + SETTLE, "photo {i} at {offered:?}");
        // And soon after, whatever is still arriving.
        assert!(
            offered <= done_at(i) + SETTLE + LOOK + TICK,
            "photo {i} offered {:?} after its write",
            offered - done_at(i)
        );
    }
}
