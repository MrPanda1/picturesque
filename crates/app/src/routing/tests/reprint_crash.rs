//! A reprint interrupted at every write, then recovered; finishing or
//! cancelling a reprint left waiting; and Undo of a reprint.

use super::print::{names, print};
use super::recover::restart;
use super::reprint::{JPEG, printed_one, reprint};
use super::*;
use crate::ports::journal::FileAction;

fn resolve(api: &Api, op: i64, action: &str) -> Result<Value, ApiError> {
    api.call(
        "resolve_operation",
        json!({ "operation": op, "action": action }),
    )
}

/// Our reprint copies in Print (the print's own copies were taken).
fn reprinted(world: &TestWorld) -> Vec<String> {
    files(world, "/print")
}

/// IMG_1.JPG printed once, its copy taken by the printer.
fn ready() -> (TestWorld, Api, i64) {
    let (world, api, op) = printed_one(1);
    world.fs.delete(&path("/print/IMG_1_001.JPG"));
    (world, api, op)
}

#[test]
fn a_crash_at_any_write_of_a_reprint_is_recovered() {
    let mut waited = [0; 2];
    for n in 0.. {
        let (world, api, op) = ready();
        world.fs.crash.after(n);
        let _ = reprint(&api, op, 3);
        let writes = world.fs.crash.restart();
        let what = format!("crash after {n} writes");
        let api = restart(&world);

        let copies = reprinted(&world);
        assert!(copies.len() <= 3, "{what}: {copies:?}");
        for c in &copies {
            assert_eq!(at(&world, &Path::new("/print").join(c)).unwrap(), JPEG);
        }
        assert_eq!(
            at(&world, &path("/completed/IMG_1.JPG")).unwrap(),
            JPEG,
            "{what}"
        );
        let re = operations(&world).last().unwrap().clone();
        if writes <= n {
            assert_eq!(re.state, OperationState::Committed, "{what}");
            assert_eq!(copies.len(), 3, "{what}");
            // Some crashes left it waiting, finished and cancelled.
            assert!(waited.iter().all(|w| *w > 0), "{waited:?}");
            return assert_eq!(n, 14, "begin, 3 × (copy, staged, rename, done), commit");
        }
        let k = copies.len();
        match (re.id == op, k) {
            // Not begun: nothing to recover.
            (true, _) => assert_eq!(k, 0, "{what}"),
            (false, 0) => assert_eq!(re.state, OperationState::Failed, "{what}"),
            (false, 3) => assert_eq!(re.state, OperationState::Committed, "{what}"),
            (false, _) => {
                assert_eq!(re.state, OperationState::Attention, "{what}");
                let open = api.call("open_operations", json!({})).unwrap();
                assert_eq!(open[0]["reprint"], true, "{what}");
                assert_eq!(open[0]["delivered"], k, "{what}");
                assert!(
                    re.error.as_deref().unwrap().contains(
                        "the original is in Completed. Choose Send the remaining or Cancel reprint."
                    ),
                    "{what}: {:?}",
                    re.error
                );
                let err = reprint(&api, op, 1).unwrap_err();
                assert!(
                    err.message.contains("unfinished reprint"),
                    "{}",
                    err.message
                );
                waited[n % 2] += 1;
                if n % 2 == 0 {
                    let done = resolve(&api, re.id, "finish").unwrap();
                    assert_eq!(names(&done["file_names"]).len(), 3, "{what}");
                    assert_eq!(reprinted(&world).len(), 3, "{what}: only the rest sent");
                    assert_eq!(done["completed_name"], "IMG_1.JPG");
                } else {
                    resolve(&api, re.id, "cancel").unwrap();
                    assert!(reprinted(&world).is_empty(), "{what}");
                }
                assert_eq!(at(&world, &path("/completed/IMG_1.JPG")).unwrap(), JPEG);
                assert!(files(&world, "/staging").is_empty(), "{what}");
            }
        }
    }
}

#[test]
fn finish_refuses_a_waiting_reprint_whose_source_changed() {
    let (world, api, op) = ready();
    // The print journaled IMG_1_001.JPG: the reprint is _002 to _004.
    world.fs.set_locked("/staging/IMG_1_003.JPG", true);
    let err = reprint(&api, op, 3).unwrap_err();
    assert_eq!(err.code, ApiErrorCode::PrintIncomplete, "{}", err.message);
    assert!(
        err.message.contains(
            "1 of 3 copies of IMG_1.JPG reached the Print folder, then reprinting stopped"
        ),
        "{}",
        err.message
    );
    assert!(
        err.message
            .contains("still in Completed. Choose Send the remaining or Cancel reprint."),
        "{}",
        err.message
    );
    world.fs.set_locked("/staging/IMG_1_003.JPG", false);
    let waiting = operations(&world).last().unwrap().id;
    world.fs.write(&path("/completed/IMG_1.JPG"), b"retouched");

    let err = resolve(&api, waiting, "finish").unwrap_err();

    assert_eq!(err.code, ApiErrorCode::PrintIncomplete);
    assert!(
        err.message
            .contains("Could not send the remaining reprint copies of IMG_1.JPG")
            && err.message.contains("Cancel instead"),
        "{}",
        err.message
    );
    assert_eq!(reprinted(&world), ["IMG_1_002.JPG"]);
    assert_eq!(
        resolve(&api, waiting, "dismiss").unwrap_err().code,
        ApiErrorCode::RoutingFailed
    );
    resolve(&api, waiting, "cancel").unwrap();
    assert!(reprinted(&world).is_empty());
}

#[test]
fn undo_of_a_reprint_removes_its_copies_and_leaves_completed_alone() {
    let (world, api, op) = ready();
    reprint(&api, op, 3).unwrap();
    world.fs.delete(&path("/print/IMG_1_002.JPG"));
    let review = files(&world, "/review");

    let undone = undo(&api).unwrap();

    assert_eq!(undone["kind"], "print");
    assert_eq!(undone["reprint"], true);
    assert_eq!(restored(&undone), "/completed/IMG_1.JPG");
    assert_eq!(undone["photo_id"], Value::Null);
    assert_eq!(names(&undone["consumed"]), ["IMG_1_002.JPG"]);
    assert!(reprinted(&world).is_empty());
    assert_eq!(at(&world, &path("/completed/IMG_1.JPG")).unwrap(), JPEG);
    assert_eq!(files(&world, "/review"), review);
    let ops = operations(&world);
    let undo_op = ops.last().unwrap();
    assert_eq!(undo_op.state, OperationState::Committed);
    assert!(undo_op.files.iter().all(|f| f.action == FileAction::Remove));
    assert_eq!(ops[ops.len() - 2].state, OperationState::Undone);

    // Next, the print itself: IMG_1.JPG back in Review.
    let undone = undo(&api).unwrap();
    assert_eq!(undone["reprint"], false);
    assert_eq!(restored(&undone), "/review/IMG_1.JPG");
}

#[test]
fn undo_steps_back_through_a_reprint_a_reject_and_a_print() {
    let (world, api, op) = ready();
    reject(&api, id(&world, "IMG_2.CR3")).unwrap();
    reprint(&api, op, 2).unwrap();
    print(&api, id(&world, "sub/IMG_3.JPG"), 1).unwrap();

    let order: Vec<(String, bool)> = (0..4)
        .map(|_| {
            let u = undo(&api).unwrap();
            (restored(&u), u["reprint"].as_bool().unwrap())
        })
        .collect();

    assert_eq!(
        order,
        [
            ("/review/sub/IMG_3.JPG".to_owned(), false),
            ("/completed/IMG_1.JPG".to_owned(), true),
            ("/review/IMG_2.CR3".to_owned(), false),
            ("/review/IMG_1.JPG".to_owned(), false),
        ]
    );
    assert_eq!(undo(&api).unwrap(), Value::Null);
    assert_eq!(
        files(&world, "/review"),
        [
            "IMG_1.JPG",
            "IMG_2.CR3",
            "IMG_2.CR3.xmp",
            "IMG_2.JPG",
            "sub/IMG_3.JPG"
        ]
    );
    assert!(files(&world, "/print").is_empty());
    assert!(files(&world, "/completed").is_empty());
}

#[test]
fn a_crash_during_undo_of_a_reprint_recovers_forward() {
    for n in 0.. {
        let (world, api, op) = ready();
        reprint(&api, op, 2).unwrap();
        world.fs.crash.after(n);
        let _ = undo(&api);
        let writes = world.fs.crash.restart();
        let what = format!("crash after {n} writes");
        let report = {
            let api = restart(&world);
            api.call("recovery_report", json!({})).unwrap()
        };

        assert_eq!(at(&world, &path("/completed/IMG_1.JPG")).unwrap(), JPEG);
        let last = operations(&world).last().unwrap().clone();
        if last.kind == crate::ports::journal::OperationKind::Undo {
            assert_eq!(last.state, OperationState::Committed, "{what}");
            assert!(reprinted(&world).is_empty(), "{what}");
            if writes > n {
                assert!(
                    report[0]
                        .as_str()
                        .unwrap()
                        .contains("Finished undoing reprinting IMG_1.JPG after an unexpected stop; its reprint copies were removed."),
                    "{what}: {report}"
                );
            }
        } else {
            assert_eq!(reprinted(&world).len(), 2, "{what}");
        }
        if writes <= n {
            // begin, 2 × (remove, done), commit.
            return assert_eq!(n, 6);
        }
    }
}
