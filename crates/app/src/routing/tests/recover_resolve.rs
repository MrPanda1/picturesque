//! A crash while finishing or cancelling a print waiting for the
//! operator, then a restart: recovery settles every open operation, and a
//! print is committed only when every copy really reached Print. Also the
//! rules for Dismiss, Finish and Cancel once files are out of place.

use super::print::{print, print_station};
use super::recover::restart;
use super::*;
use crate::routing::PARTIAL;

fn resolve(api: &Api, op: i64, action: &str) -> Result<Value, ApiError> {
    api.call(
        "resolve_operation",
        json!({ "operation": op, "action": action }),
    )
}

const PAIR: [(&str, &[u8]); 3] = [
    ("IMG_2.CR3", b"raw two"),
    ("IMG_2.JPG", b"\xFF\xD8jpeg two\xFF\xD9"),
    ("IMG_2.CR3.xmp", b"xmp two"),
];

/// Prints 3 copies of the pair so that it waits for the operator, with
/// `locked` held open meanwhile.
fn waiting(cross_volume: bool, locked: &str) -> (TestWorld, Api, i64) {
    let fs = if cross_volume {
        review().volume("/completed")
    } else {
        review()
    };
    let (world, api) = print_station(fs);
    world.fs.set_locked(locked, true);
    let err = print(&api, id(&world, "IMG_2.CR3"), 3).unwrap_err();
    assert_eq!(err.code, ApiErrorCode::PrintIncomplete, "{}", err.message);
    world.fs.set_locked(locked, false);
    let op = operations(&world)[0].id;
    (world, api, op)
}

/// Each original is complete in exactly one place, and all in the same
/// folder: whether they are in Completed.
fn originals_whole(world: &TestWorld, what: &str) -> bool {
    let mut completed = 0;
    for (name, bytes) in PAIR {
        let review = at(world, &Path::new("/review").join(name)).as_deref() == Some(bytes);
        let done = at(world, &Path::new("/completed").join(name)).as_deref() == Some(bytes);
        assert!(
            review != done,
            "{what}: {name} review {review}, completed {done}"
        );
        completed += usize::from(done);
    }
    assert!(completed == 0 || completed == PAIR.len(), "{what}: split");
    completed > 0
}

#[test]
fn a_crash_while_finishing_or_cancelling_is_settled_at_the_next_start() {
    for (setup, locked) in [
        ("1 of 3 sent", "/staging/IMG_2_002.JPG"),
        ("original stuck", "/review/IMG_2.CR3"),
    ] {
        for cross_volume in [false, true] {
            for action in ["finish", "cancel"] {
                for n in 0.. {
                    let what = format!("{setup}, {action}, cross {cross_volume}, crash after {n}");
                    let (world, api, op) = waiting(cross_volume, locked);
                    world.fs.crash.after(n);
                    let _ = resolve(&api, op, action);
                    let writes = world.fs.crash.restart();
                    let mut most = files(&world, "/print").len();
                    let api = restart(&world);
                    most = most.max(files(&world, "/print").len());
                    let ops = operations(&world);
                    assert!(
                        ops.iter().all(|o| o.state != OperationState::Running),
                        "{what}: still running"
                    );
                    if ops[0].state == OperationState::Attention {
                        // The operator chooses again; a cancel that was
                        // started can only be cancelled.
                        let again = resolve(&api, op, action).or_else(|e| {
                            assert!(e.message.contains("cancel"), "{what}: {}", e.message);
                            resolve(&api, op, "cancel")
                        });
                        again.unwrap_or_else(|e| panic!("{what}: {}", e.message));
                    }
                    most = most.max(files(&world, "/print").len());
                    assert!(most <= 3, "{what}: {most} copies in Print");
                    let leftover: Vec<_> = world
                        .fs
                        .snapshot()
                        .into_keys()
                        .filter(|p| p.to_string_lossy().ends_with(PARTIAL))
                        .collect();
                    assert!(leftover.is_empty(), "{what}: {leftover:?}");
                    assert!(files(&world, "/staging").is_empty(), "{what}");
                    let moved = originals_whole(&world, &what);
                    // Nobody took a copy: a committed print has all three
                    // in Print, a cancelled one none.
                    match operations(&world)[0].state {
                        OperationState::Committed => {
                            assert!(moved, "{what}");
                            assert_eq!(files(&world, "/print").len(), 3, "{what}");
                        }
                        OperationState::Failed => {
                            assert!(!moved, "{what}");
                            assert!(files(&world, "/print").is_empty(), "{what}");
                        }
                        state => panic!("{what}: ended {state:?}"),
                    }
                    if writes <= n {
                        assert!(n > 3, "{what}: {n} writes");
                        break;
                    }
                }
            }
        }
    }
}

#[test]
fn finish_after_an_interrupted_cancel_is_refused() {
    // The cancel journals the sent copy skipped, then removes it from
    // Print: the power goes off before or after the removal.
    for (case, n) in [("copy still in Print", 1), ("copy removed", 2)] {
        let (world, api, op) = waiting(false, "/staging/IMG_2_002.JPG");
        world.fs.crash.after(n);
        let _ = resolve(&api, op, "cancel");
        world.fs.crash.restart();

        let refused = resolve(&api, op, "finish").unwrap_err();
        assert!(
            refused.message.contains("cancel it again"),
            "{case}: {}",
            refused.message
        );
        let api = restart(&world);
        let error = operations(&world)[0].error.clone().unwrap();
        assert!(
            error.contains("Choose Cancel print again"),
            "{case}: {error}"
        );
        assert!(resolve(&api, op, "finish").is_err(), "{case}");

        let done = resolve(&api, op, "cancel").unwrap();

        // We removed it ourselves: not taken by the printer.
        assert_eq!(done["consumed"], json!([]), "{case}");
        assert!(files(&world, "/print").is_empty(), "{case}");
        assert!(files(&world, "/staging").is_empty(), "{case}");
        assert_eq!(operations(&world)[0].state, OperationState::Failed);
        assert!(!originals_whole(&world, case));
    }
}

#[test]
fn a_print_whose_original_is_gone_can_be_cancelled() {
    let (world, api, op) = waiting(false, "/review/IMG_2.CR3");
    assert_eq!(files(&world, "/print").len(), 3);
    // Someone took the JPEG out of Review.
    world.fs.delete(Path::new("/review/IMG_2.JPG"));
    let refused = resolve(&api, op, "finish").unwrap_err();
    assert!(
        refused.message.contains("IMG_2.JPG is not in Review"),
        "{}",
        refused.message
    );

    resolve(&api, op, "cancel").unwrap();

    assert!(files(&world, "/print").is_empty());
    let closed = &operations(&world)[0];
    assert_eq!(closed.state, OperationState::Failed);
    let history = closed.error.as_deref().unwrap();
    assert!(history.contains("IMG_2.JPG was not found"), "{history}");
    assert_eq!(api.call("open_operations", json!({})).unwrap(), json!([]));
}

/// Rejects the pair with a crash after the RAW moved, then restarts with
/// the RAW held open in Reject (its drive is busy): it cannot go back.
fn split_reject() -> (TestWorld, Api, i64) {
    let (world, api) = station(review());
    world.fs.crash.after(3);
    let _ = reject(&api, id(&world, "IMG_2.CR3"));
    world.fs.crash.restart();
    world.fs.set_locked("/reject/IMG_2.CR3", true);
    let api = restart(&world);
    let op = operations(&world)[0].clone();
    assert_eq!(op.state, OperationState::Attention);
    (world, api, op.id)
}

#[test]
fn dismissing_a_reject_still_split_is_refused() {
    let (world, api, op) = split_reject();

    let refused = resolve(&api, op, "dismiss").unwrap_err();

    assert!(
        refused.message.contains("IMG_2.CR3 is at `/reject"),
        "{}",
        refused.message
    );
    assert_eq!(operations(&world)[0].state, OperationState::Attention);
    assert!(world.fs.exists(Path::new("/reject/IMG_2.CR3")));
}

#[test]
fn dismissing_a_reject_fixed_by_hand_closes_it() {
    for (case, forward) in [("moved back", false), ("moved forward", true)] {
        let (world, api, op) = split_reject();
        world.fs.set_locked("/reject/IMG_2.CR3", false);
        // The operator puts the files together by hand.
        for (name, bytes) in PAIR {
            let (from, to) = if forward {
                ("/review", "/reject")
            } else {
                ("/reject", "/review")
            };
            world.fs.delete(&Path::new(from).join(name));
            world.fs.write(&Path::new(to).join(name), bytes);
        }

        resolve(&api, op, "dismiss").unwrap();

        let state = if forward {
            OperationState::Committed
        } else {
            OperationState::Failed
        };
        assert_eq!(operations(&world)[0].state, state, "{case}");
        reject(&api, id(&world, "IMG_1.JPG")).unwrap();
        // A committed reject can be undone as usual.
        assert_eq!(restored(&undo(&api).unwrap()), "/review/IMG_1.JPG");
        if forward {
            assert_eq!(restored(&undo(&api).unwrap()), "/review/IMG_2.CR3");
        }
    }
}

#[test]
fn a_reject_waiting_for_its_drive_is_closed_at_the_next_start() {
    let (world, _api, _op) = split_reject();
    // The drive is back.
    world.fs.set_locked("/reject/IMG_2.CR3", false);

    let api = restart(&world);

    assert_eq!(operations(&world)[0].state, OperationState::Failed);
    let report = api.call("recovery_report", json!({})).unwrap();
    assert_eq!(
        report,
        json!(["Rejecting IMG_2.CR3 was interrupted; it is still in Review."])
    );
    assert!(files(&world, "/reject").is_empty());
}

#[test]
fn a_waiting_print_stays_waiting_across_restarts() {
    let (world, api, op) = waiting(false, "/staging/IMG_2_002.JPG");
    let before = world.fs.snapshot();

    let api2 = restart(&world);

    assert_eq!(world.fs.snapshot(), before);
    let open = &operations(&world)[0];
    assert_eq!(open.state, OperationState::Attention);
    let error = open.error.as_deref().unwrap();
    assert!(
        error.starts_with("1 of 3 copies of IMG_2.JPG reached the Print folder;"),
        "{error}"
    );
    // Nothing to report: the dialog says it.
    assert_eq!(api2.call("recovery_report", json!({})).unwrap(), json!([]));
    drop(api);
    resolve(&api2, op, "finish").unwrap();
    assert_eq!(files(&world, "/print").len(), 3);
}

#[test]
fn a_torn_staged_copy_of_a_planned_step_is_removed() {
    let (world, api) = print_station(review());
    // begin: then the power goes off while the first copy is written; it
    // is left full size with a torn tail.
    world.fs.crash.after(1);
    let _ = print(&api, id(&world, "IMG_1.JPG"), 1);
    world.fs.crash.restart();
    world
        .fs
        .write(Path::new("/staging/IMG_1_001.JPG"), b"jpeg \0\0\0");

    let api = restart(&world);

    assert!(files(&world, "/staging").is_empty());
    assert_eq!(operations(&world)[0].state, OperationState::Failed);
    print(&api, id(&world, "IMG_1.JPG"), 1).unwrap();
}
