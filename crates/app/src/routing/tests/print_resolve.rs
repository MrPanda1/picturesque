//! A print stopped halfway: the operator sends the remaining copies or
//! cancels, and nothing else runs meanwhile.

use super::print::{names, print, print_station};
use super::*;

fn resolve(api: &Api, op: i64, action: &str) -> Result<Value, ApiError> {
    api.call(
        "resolve_operation",
        json!({ "operation": op, "action": action }),
    )
}

/// Prints 3 copies of IMG_1.JPG with the second copy held open in
/// Staging, so only the first reaches Print.
fn one_of_three(world: &TestWorld, api: &Api) -> i64 {
    world.fs.set_locked("/staging/IMG_1_002.JPG", true);
    let err = print(api, id(world, "IMG_1.JPG"), 3).unwrap_err();
    assert_eq!(err.code, ApiErrorCode::PrintIncomplete, "{}", err.message);
    assert!(
        err.message
            .contains("1 of 3 copies of IMG_1.JPG reached the Print folder"),
        "{}",
        err.message
    );
    assert!(err.message.contains("still in Review"));
    world.fs.set_locked("/staging/IMG_1_002.JPG", false);
    operations(world).last().unwrap().id
}

#[test]
fn a_print_stopped_halfway_waits_and_finish_sends_the_rest() {
    let (world, api) = print_station(review());
    let op = one_of_three(&world, &api);
    assert_eq!(files(&world, "/print"), ["IMG_1_001.JPG"]);
    assert!(world.fs.exists(Path::new("/review/IMG_1.JPG")));
    let open = api.call("open_operations", json!({})).unwrap();
    assert_eq!(open[0]["operation"], op);
    assert_eq!(open[0]["kind"], "print");
    assert_eq!(open[0]["state"], "attention");
    assert_eq!(
        (open[0]["copies"].clone(), open[0]["delivered"].clone()),
        (json!(3), json!(1))
    );

    let done = resolve(&api, op, "finish").unwrap();

    assert_eq!(
        files(&world, "/print"),
        ["IMG_1_001.JPG", "IMG_1_002.JPG", "IMG_1_003.JPG"]
    );
    assert_eq!(names(&done["file_names"]).len(), 3);
    assert_eq!(done["completed_name"], "IMG_1.JPG");
    assert_eq!(files(&world, "/completed"), ["IMG_1.JPG"]);
    assert!(files(&world, "/staging").is_empty());
    assert_eq!(operations(&world)[0].state, OperationState::Committed);
    assert!(!catalogued(&world).contains(&"IMG_1.JPG".to_owned()));
    assert_eq!(api.call("open_operations", json!({})).unwrap(), json!([]));
}

#[test]
fn cancel_removes_our_copies_and_reports_those_the_printer_took() {
    for (case, taken, consumed) in [
        ("still there", false, &[][..]),
        ("printer took it", true, &["IMG_1_001.JPG"]),
    ] {
        let (world, api) = print_station(review());
        let before = world.fs.snapshot();
        let op = one_of_three(&world, &api);
        if taken {
            world.fs.delete(Path::new("/print/IMG_1_001.JPG"));
        }

        let result = resolve(&api, op, "cancel").unwrap();

        assert_eq!(names(&result["consumed"]), consumed, "{case}");
        assert_eq!(world.fs.snapshot(), before, "{case}");
        assert_eq!(operations(&world)[0].state, OperationState::Failed);
        // The photo is still to review, and can be printed again.
        assert!(catalogued(&world).contains(&"IMG_1.JPG".to_owned()));
        let again = print(&api, id(&world, "IMG_1.JPG"), 1).unwrap();
        assert_eq!(names(&again["file_names"]), ["IMG_1_004.JPG"], "{case}");
    }
}

#[test]
fn cancel_leaves_a_replaced_copy_alone() {
    let (world, api) = print_station(review());
    let op = one_of_three(&world, &api);
    world.fs.delete(Path::new("/print/IMG_1_001.JPG"));
    world
        .fs
        .write(Path::new("/print/IMG_1_001.JPG"), b"someone else's");

    let result = resolve(&api, op, "cancel").unwrap();

    assert_eq!(names(&result["consumed"]), ["IMG_1_001.JPG"]);
    assert_eq!(
        at(&world, &path("/print/IMG_1_001.JPG")).unwrap(),
        b"someone else's"
    );
}

#[test]
fn a_failed_move_to_completed_waits_and_finish_retries_it() {
    let (world, api) = print_station(review());
    world.fs.set_locked("/review/IMG_1.JPG", true);

    let err = print(&api, id(&world, "IMG_1.JPG"), 2).unwrap_err();

    assert_eq!(err.code, ApiErrorCode::PrintIncomplete);
    assert!(
        err.message.contains(
            "All 2 copies of IMG_1.JPG reached the Print folder, but the original could not be moved to Completed"
        ),
        "{}",
        err.message
    );
    assert_eq!(files(&world, "/print"), ["IMG_1_001.JPG", "IMG_1_002.JPG"]);
    assert!(world.fs.exists(Path::new("/review/IMG_1.JPG")));
    let op = operations(&world)[0].id;
    // Still locked: it stays waiting.
    assert_eq!(
        resolve(&api, op, "finish").unwrap_err().code,
        ApiErrorCode::PrintIncomplete
    );
    world.fs.set_locked("/review/IMG_1.JPG", false);

    resolve(&api, op, "finish").unwrap();

    assert_eq!(files(&world, "/print"), ["IMG_1_001.JPG", "IMG_1_002.JPG"]);
    assert_eq!(files(&world, "/completed"), ["IMG_1.JPG"]);
    assert_eq!(operations(&world)[0].state, OperationState::Committed);
}

#[test]
fn finish_refuses_when_the_original_changed() {
    let (world, api) = print_station(review());
    let op = one_of_three(&world, &api);
    // The staged copies are gone and the original was edited.
    for n in ["002", "003"] {
        world.fs.delete(&path(&format!("/staging/IMG_1_{n}.JPG")));
    }
    world
        .fs
        .write(Path::new("/review/IMG_1.JPG"), b"\xFF\xD8edited\xFF\xD9");

    let err = resolve(&api, op, "finish").unwrap_err();

    assert_eq!(err.code, ApiErrorCode::PrintIncomplete);
    assert!(
        err.message.contains("Cancel the print instead"),
        "{}",
        err.message
    );
    assert_eq!(files(&world, "/print"), ["IMG_1_001.JPG"]);
    assert_eq!(operations(&world)[0].state, OperationState::Attention);
}

#[test]
fn nothing_else_runs_while_a_print_waits() {
    let (world, api) = print_station(review());
    reject(&api, id(&world, "sub/IMG_3.JPG")).unwrap();
    let op = one_of_three(&world, &api);
    let other = id(&world, "IMG_2.CR3");
    for (case, err) in [
        ("print", print(&api, other, 1).unwrap_err()),
        ("reject", reject(&api, other).unwrap_err()),
        ("undo", undo(&api).unwrap_err()),
    ] {
        assert_eq!(err.code, ApiErrorCode::RoutingFailed, "{case}");
        assert!(
            err.message
                .contains("Finish or cancel the unfinished print of IMG_1.JPG first."),
            "{case}: {}",
            err.message
        );
    }
    // Only an attention print can be resolved.
    let reject_op = operations(&world)[0].id;
    assert_eq!(
        resolve(&api, reject_op, "cancel").unwrap_err().code,
        ApiErrorCode::RoutingFailed
    );
    assert_eq!(
        resolve(&api, 999, "cancel").unwrap_err().code,
        ApiErrorCode::NotFound
    );
    resolve(&api, op, "cancel").unwrap();
    assert_eq!(
        resolve(&api, op, "cancel").unwrap_err().code,
        ApiErrorCode::RoutingFailed
    );
    assert_eq!(restored(&undo(&api).unwrap()), "/review/sub/IMG_3.JPG");
}

/// Prints 3 copies of IMG_1.JPG; the first reaches Print but the journal
/// cannot record it, so it stays `staged` with its staged copy gone.
fn published_unrecorded(world: &TestWorld, api: &Api) -> i64 {
    *world.catalog.fail_set_file.lock().unwrap() = Some(FileState::Done);
    let err = print(api, id(world, "IMG_1.JPG"), 3).unwrap_err();
    *world.catalog.fail_set_file.lock().unwrap() = None;
    assert_eq!(err.code, ApiErrorCode::PrintIncomplete, "{}", err.message);
    assert_eq!(files(world, "/print"), ["IMG_1_001.JPG"]);
    let op = operations(world).last().unwrap().clone();
    assert_eq!(op.files[0].state, FileState::Staged);
    let open = api.call("open_operations", json!({})).unwrap();
    assert_eq!(open[0]["delivered"], 1);
    op.id
}

#[test]
fn finish_never_sends_again_a_copy_whose_publish_was_not_journaled() {
    for (case, taken) in [("printer took it", true), ("still there", false)] {
        let (world, api) = print_station(review());
        let op = published_unrecorded(&world, &api);
        let mut printed = 0;
        if taken {
            world.fs.delete(Path::new("/print/IMG_1_001.JPG"));
            printed += 1;
        }

        let done = resolve(&api, op, "finish").unwrap();

        printed += files(&world, "/print").len();
        assert_eq!(printed, 3, "{case}: a copy was sent twice");
        let consumed: &[&str] = if taken { &["IMG_1_001.JPG"] } else { &[] };
        assert_eq!(names(&done["consumed"]), consumed, "{case}");
        assert_eq!(files(&world, "/completed"), ["IMG_1.JPG"], "{case}");
        assert!(files(&world, "/staging").is_empty(), "{case}");
        assert_eq!(operations(&world)[0].state, OperationState::Committed);
    }
}

#[test]
fn cancel_removes_a_copy_whose_publish_was_not_journaled() {
    let (world, api) = print_station(review());
    let before = world.fs.snapshot();
    let op = published_unrecorded(&world, &api);

    let result = resolve(&api, op, "cancel").unwrap();

    assert_eq!(names(&result["consumed"]), Vec::<String>::new());
    assert_eq!(world.fs.snapshot(), before);
    assert_eq!(operations(&world)[0].state, OperationState::Failed);
}

#[test]
fn finish_checks_the_original_even_when_every_copy_is_in_print() {
    let (world, api) = print_station(review());
    world.fs.set_locked("/review/IMG_1.JPG", true);
    let err = print(&api, id(&world, "IMG_1.JPG"), 3).unwrap_err();
    assert_eq!(err.code, ApiErrorCode::PrintIncomplete);
    world.fs.set_locked("/review/IMG_1.JPG", false);
    world
        .fs
        .write(Path::new("/review/IMG_1.JPG"), b"\xFF\xD8edited\xFF\xD9");
    let op = operations(&world)[0].id;

    let err = resolve(&api, op, "finish").unwrap_err();

    assert_eq!(err.code, ApiErrorCode::PrintIncomplete);
    assert!(
        err.message.contains("IMG_1.JPG changed since it was shown"),
        "{}",
        err.message
    );
    assert_eq!(
        at(&world, Path::new("/review/IMG_1.JPG")).unwrap(),
        b"\xFF\xD8edited\xFF\xD9"
    );
    assert!(files(&world, "/completed").is_empty());
    assert_eq!(operations(&world)[0].state, OperationState::Attention);
}
