//! The error-handling matrix (SRD §9.2, `docs/development/error-handling`):
//! cells the other files do not cover. Each failure leaves every file
//! where it was and says what happened, where the photo is and what to do.

use super::print::{print, print_station};
use super::*;

fn resolve(api: &Api, op: i64, action: &str) -> Result<Value, ApiError> {
    api.call(
        "resolve_operation",
        json!({ "operation": op, "action": action }),
    )
}

type Setup = fn(&TestWorld);

/// Print refuses up front, before anything is journaled or copied.
#[test]
fn print_refuses_up_front() {
    let cases: [(&str, MemFs, Setup, &str); 5] = [
        (
            // 3 copies of 12 bytes need 36; Staging and Print share a drive.
            "no room in Staging for the copies",
            review(),
            |w| w.fs.set_space(Some(35)),
            "Could not print IMG_1.JPG: the drive of the Staging folder `/staging` has 35 bytes free and this needs 36 bytes; free some space there. It is still in Review.",
        ),
        (
            "Staging read-only",
            review(),
            |w| w.fs.set_read_only("/staging", true),
            "the Staging folder `/staging` cannot be used (it is not writable); check that it exists and that you can write to it. It is still in Review.",
        ),
        (
            "Print read-only",
            review(),
            |w| w.fs.set_read_only("/print", true),
            "the Print folder `/print` cannot be used (it is not writable)",
        ),
        (
            "Review folder unplugged",
            review(),
            |w| w.fs.delete_dir(Path::new("/review")),
            "Could not print IMG_1.JPG: the Review folder `/review` cannot be found; reconnect its drive, then try again. Nothing was moved.",
        ),
        (
            "file moved away",
            review(),
            |w| w.fs.delete(Path::new("/review/IMG_1.JPG")),
            "Could not print IMG_1.JPG: IMG_1.JPG is no longer in the Review folder; it was moved or deleted outside the app. Nothing was moved.",
        ),
    ];
    for (case, fs, setup, says) in cases {
        let (world, api) = print_station(fs);
        let photo = id(&world, "IMG_1.JPG");
        setup(&world);
        let before = world.fs.snapshot();

        let err = print(&api, photo, 3).unwrap_err();

        assert_eq!(err.code, ApiErrorCode::RoutingFailed, "{case}");
        assert!(err.message.contains(says), "{case}: {}", err.message);
        assert_eq!(world.fs.snapshot(), before, "{case}");
        assert!(operations(&world).is_empty(), "{case}");
    }
}

#[test]
fn the_space_check_counts_the_original_only_when_it_is_copied() {
    // 2 copies of the pair's 12-byte JPEG need 24; the pair is 26 bytes.
    for (case, fs, ok) in [
        ("Completed on Review's drive: a rename", review(), true),
        (
            "Completed on its own drive: a copy",
            review().volume("/completed"),
            false,
        ),
    ] {
        let (world, api) = print_station(fs);
        world.fs.set_space(Some(25));

        let result = print(&api, id(&world, "IMG_2.CR3"), 2);

        assert_eq!(result.is_ok(), ok, "{case}: {result:?}");
        if !ok {
            let message = result.unwrap_err().message;
            assert!(
                message.contains("the drive of the Completed folder `/completed` has 25 bytes free and this needs 26 bytes"),
                "{case}: {message}"
            );
            assert!(operations(&world).is_empty(), "{case}");
        }
    }
}

#[test]
fn a_copy_that_cannot_enter_print_says_so_and_waits() {
    // The second staged copy cannot be renamed into Print.
    let (world, api) = print_station(review());
    world.fs.set_locked("/staging/IMG_1_002.JPG", true);

    let err = print(&api, id(&world, "IMG_1.JPG"), 2).unwrap_err();

    assert_eq!(err.code, ApiErrorCode::PrintIncomplete);
    assert_eq!(
        err.message,
        "1 of 2 copies of IMG_1.JPG reached the Print folder, then printing stopped: IMG_1_002.JPG could not be moved into the Print folder (it is in use by another program). The original is still in Review. Choose Send the remaining or Cancel print."
    );
}

#[test]
fn a_reject_whose_review_folder_is_gone_is_refused() {
    let cases: [(&str, Setup, &str); 2] = [
        (
            "Review folder unplugged",
            |w| w.fs.delete_dir(Path::new("/review")),
            "Could not reject IMG_1.JPG: the Review folder `/review` cannot be found; reconnect its drive, then try again. Nothing was moved.",
        ),
        (
            "Reject folder unplugged",
            |w| w.fs.delete_dir(Path::new("/reject")),
            "Could not reject IMG_1.JPG: the Reject folder `/reject` cannot be used (it does not exist); check that it exists and that you can write to it. It is still in Review.",
        ),
    ];
    for (case, setup, says) in cases {
        let (world, api) = station(review());
        let photo = id(&world, "IMG_1.JPG");
        setup(&world);
        let before = world.fs.snapshot();

        let err = reject(&api, photo).unwrap_err();

        assert_eq!(err.message, says, "{case}");
        assert_eq!(world.fs.snapshot(), before, "{case}");
    }
}

#[test]
fn undo_failures_say_where_the_photo_is() {
    let cases: [(&str, MemFs, Setup, &str); 3] = [
        (
            "Review read-only",
            review(),
            |w| w.fs.set_read_only("/review", true),
            "Could not undo rejecting IMG_1.JPG: its folder `/review` cannot be used (it is not writable); check that it is still there and that you can write to it. It is still in the Reject folder.",
        ),
        (
            "disk full across volumes",
            review().volume("/reject"),
            |w| w.fs.set_space(Some(3)),
            "Could not undo rejecting IMG_1.JPG: IMG_1.JPG: the disk is full. It is still in the Reject folder.",
        ),
        (
            "copied back, but cannot leave Reject",
            review().volume("/reject"),
            |w| w.fs.set_undeletable("/reject/IMG_1.JPG"),
            "Could not undo rejecting IMG_1.JPG: IMG_1.JPG: permission denied. It is still in the Reject folder.",
        ),
    ];
    for (case, fs, setup, says) in cases {
        let (world, api) = station(fs);
        reject(&api, id(&world, "IMG_1.JPG")).unwrap();
        setup(&world);
        let before = world.fs.snapshot();

        let err = undo(&api).unwrap_err();

        assert_eq!(err.code, ApiErrorCode::RoutingFailed, "{case}");
        assert!(err.message.contains(says), "{case}: {}", err.message);
        assert_eq!(world.fs.snapshot(), before, "{case}");
        // Still the one to undo, once the cause is fixed.
        let target = world.catalog.last_undoable().unwrap().unwrap();
        assert_eq!(target.id, operations(&world)[0].id, "{case}");
    }
}

#[test]
fn undo_print_failures_leave_it_in_completed() {
    let cases: [(&str, MemFs, Setup, &str); 4] = [
        (
            "Review read-only",
            review(),
            |w| w.fs.set_read_only("/review", true),
            "Could not undo printing IMG_1.JPG: its folder `/review` cannot be used (it is not writable); check that it is still there and that you can write to it. It is still in the Completed folder.",
        ),
        (
            "locked in Completed",
            review(),
            |w| w.fs.set_locked("/completed/IMG_1.JPG", true),
            "Could not undo printing IMG_1.JPG: IMG_1.JPG: it is in use by another program. It is still in the Completed folder.",
        ),
        (
            "moved out of Completed",
            review(),
            |w| w.fs.delete(Path::new("/completed/IMG_1.JPG")),
            "Could not undo printing IMG_1.JPG: IMG_1.JPG is no longer in the Completed folder.",
        ),
        (
            "Review full across volumes",
            review().volume("/completed"),
            |w| w.fs.set_space(Some(3)),
            "IMG_1.JPG: the disk is full. It is still in the Completed folder.",
        ),
    ];
    for (case, fs, setup, says) in cases {
        let (world, api) = print_station(fs);
        print(&api, id(&world, "IMG_1.JPG"), 2).unwrap();
        setup(&world);
        let before = world.fs.snapshot();

        let err = undo(&api).unwrap_err();

        assert!(err.message.contains(says), "{case}: {}", err.message);
        assert_eq!(world.fs.snapshot(), before, "{case}");
        // The copies stay in Print: the original did not come back.
        assert_eq!(files(&world, "/print").len(), 2, "{case}");
    }
}

#[test]
fn cancel_that_cannot_remove_a_staged_copy_says_what_to_do() {
    // Copy 2 is held open in Staging, so only copy 1 reaches Print.
    let (world, api) = print_station(review());
    world.fs.set_locked("/staging/IMG_1_002.JPG", true);
    let err = print(&api, id(&world, "IMG_1.JPG"), 3).unwrap_err();
    assert_eq!(err.code, ApiErrorCode::PrintIncomplete);
    let op = operations(&world)[0].id;
    // The staged copy is still held open (an antivirus scan).

    let err = resolve(&api, op, "cancel").unwrap_err();

    assert_eq!(
        err.message,
        "Could not cancel printing IMG_1.JPG: IMG_1_002.JPG cannot be removed from the Staging folder (it is in use by another program). The print still waits; close the program using it, then choose Cancel print again."
    );
    assert_eq!(operations(&world)[0].state, OperationState::Attention);
    assert!(world.fs.exists(Path::new("/review/IMG_1.JPG")));
    world.fs.set_locked("/staging/IMG_1_002.JPG", false);
    resolve(&api, op, "cancel").unwrap();
    assert!(files(&world, "/print").is_empty());
    assert!(files(&world, "/staging").is_empty());
}

#[test]
fn finish_with_a_full_disk_keeps_waiting() {
    // Every copy is in Print; the move to Completed, a copy across drives,
    // does not fit.
    let (world, api) = print_station(review().volume("/completed"));
    world.fs.set_locked("/review/IMG_1.JPG", true);
    print(&api, id(&world, "IMG_1.JPG"), 3).unwrap_err();
    world.fs.set_locked("/review/IMG_1.JPG", false);
    let op = operations(&world)[0].id;
    world.fs.set_space(Some(0));

    let err = resolve(&api, op, "finish").unwrap_err();

    assert_eq!(err.code, ApiErrorCode::PrintIncomplete);
    assert_eq!(
        err.message,
        "All 3 copies of IMG_1.JPG reached the Print folder, but the original could not be moved to Completed: IMG_1.JPG: the disk is full. It is still in Review. Choose Send the remaining or Cancel print."
    );
    assert_eq!(files(&world, "/print").len(), 3);
    assert!(files(&world, "/completed").is_empty());
    assert!(world.fs.exists(Path::new("/review/IMG_1.JPG")));
    world.fs.set_space(None);
    resolve(&api, op, "finish").unwrap();
    assert_eq!(files(&world, "/completed"), ["IMG_1.JPG"]);
}

#[test]
fn print_and_its_undo_never_overwrite_a_name_in_completed_or_review() {
    let (world, api) = print_station(review().file("/completed/IMG_2.JPG", b"someone else's"));

    let printed = print(&api, id(&world, "IMG_2.CR3"), 1).unwrap();

    // The whole pair takes the next free stem, sidecar included.
    assert_eq!(printed["completed_name"], "IMG_2 (2).JPG");
    assert_eq!(
        files(&world, "/completed"),
        [
            "IMG_2 (2).CR3",
            "IMG_2 (2).CR3.xmp",
            "IMG_2 (2).JPG",
            "IMG_2.JPG"
        ]
    );
    // A new photo with the same name arrived in Review meanwhile.
    world.fs.write(
        Path::new("/review/IMG_2.JPG"),
        b"\xFF\xD8new arrival\xFF\xD9",
    );

    let undone = undo(&api).unwrap();

    assert_eq!(restored(&undone), "/review/IMG_2 (2).CR3");
    assert_eq!(
        at(&world, Path::new("/review/IMG_2.JPG")).unwrap(),
        b"\xFF\xD8new arrival\xFF\xD9"
    );
    assert_eq!(
        at(&world, Path::new("/review/IMG_2 (2).JPG")).unwrap(),
        b"\xFF\xD8jpeg two\xFF\xD9"
    );
    assert_eq!(
        at(&world, Path::new("/completed/IMG_2.JPG")).unwrap(),
        b"someone else's"
    );
    assert!(files(&world, "/print").is_empty());
}
