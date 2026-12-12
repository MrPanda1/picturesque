//! Recovery leaves other programs' files alone, reports what it did, and
//! a reject or undo that needs the operator can be marked fixed.

use super::print::{print, print_station};
use super::recover::restart;
use super::*;
use crate::routing::partial;

fn resolve(api: &Api, op: i64, action: &str) -> Result<Value, ApiError> {
    api.call(
        "resolve_operation",
        json!({ "operation": op, "action": action }),
    )
}

#[test]
fn a_file_with_another_hash_is_never_touched() {
    // The reject of the pair stopped after the RAW moved; then files that
    // are not ours appeared at the journaled names.
    for (case, foreign, state) in [
        (
            "at a Reject name",
            "/reject/IMG_2.JPG",
            OperationState::Failed,
        ),
        (
            "at a partial Reject name",
            "/reject/IMG_2.CR3.xmp.picturesque-partial",
            OperationState::Failed,
        ),
        (
            "at a partial Review name",
            "/review/IMG_2.CR3.picturesque-partial",
            OperationState::Failed,
        ),
        // The RAW cannot go back: the operator is asked.
        (
            "at its Review name",
            "/review/IMG_2.CR3",
            OperationState::Attention,
        ),
    ] {
        let (world, api) = station(review());
        let photo = id(&world, "IMG_2.CR3");
        // begin, rename the RAW, done: then the power goes off.
        world.fs.crash.after(3);
        let _ = reject(&api, photo);
        world.fs.crash.restart();
        let other = b"another program's file, longer than ours";
        world.fs.write(Path::new(foreign), other);

        let report = restart(&world).call("recovery_report", json!({})).unwrap();

        assert_eq!(at(&world, Path::new(foreign)).unwrap(), other, "{case}");
        let op = &operations(&world)[0];
        assert_eq!(op.state, state, "{case}");
        // The RAW is in Review again, or still in Reject.
        let raw = if state == OperationState::Failed {
            "/review/IMG_2.CR3"
        } else {
            "/reject/IMG_2.CR3"
        };
        assert_eq!(at(&world, Path::new(raw)).unwrap(), b"raw two", "{case}");
        assert_eq!(report.as_array().unwrap().len(), 1, "{case}: {report}");
    }
}

#[test]
fn recovery_says_what_it_did_once() {
    let (world, api) = station(review());
    let photo = id(&world, "IMG_1.JPG");
    // begin, rename, done: the commit is lost.
    world.fs.crash.after(3);
    let _ = reject(&api, photo);
    world.fs.crash.restart();

    let api = restart(&world);

    assert_eq!(
        api.call("recovery_report", json!({})).unwrap(),
        json!(["Finished rejecting IMG_1.JPG after an unexpected stop."])
    );
    assert_eq!(api.call("recovery_report", json!({})).unwrap(), json!([]));
    assert_eq!(operations(&world)[0].state, OperationState::Committed);
    assert!(world.fs.exists(Path::new("/reject/IMG_1.JPG")));
    // Undo works as after any reject.
    assert_eq!(restored(&undo(&api).unwrap()), "/review/IMG_1.JPG");
}

#[test]
fn a_reject_whose_file_is_lost_waits_and_can_be_marked_fixed() {
    let (world, api) = station(review());
    let photo = id(&world, "IMG_1.JPG");
    world.fs.crash.after(2);
    let _ = reject(&api, photo);
    world.fs.crash.restart();
    // Someone moved it elsewhere meanwhile.
    world.fs.delete(Path::new("/reject/IMG_1.JPG"));

    let api = restart(&world);

    let open = api.call("open_operations", json!({})).unwrap();
    assert_eq!(open[0]["state"], "attention");
    let error = open[0]["error"].as_str().unwrap();
    assert!(error.contains("IMG_1.JPG was not found"), "{error}");
    let op = open[0]["operation"].as_i64().unwrap();
    // It blocks every action until dismissed.
    let blocked = reject(&api, id(&world, "sub/IMG_3.JPG")).unwrap_err();
    assert!(
        blocked.message.contains("needs attention"),
        "{}",
        blocked.message
    );
    for refused in ["finish", "cancel"] {
        assert!(resolve(&api, op, refused).is_err(), "{refused}");
    }

    // Still missing: dismissing it is refused, and says where it is.
    let refused = resolve(&api, op, "dismiss").unwrap_err();
    assert!(
        refused.message.contains("IMG_1.JPG was not found"),
        "{}",
        refused.message
    );
    assert_eq!(operations(&world)[0].state, OperationState::Attention);
    // The operator puts it back in Review by hand.
    world
        .fs
        .write(Path::new("/review/IMG_1.JPG"), b"\xFF\xD8jpeg one\xFF\xD9");

    resolve(&api, op, "dismiss").unwrap();

    let closed = &operations(&world)[0];
    assert_eq!(closed.state, OperationState::Failed);
    let history = closed.error.as_deref().unwrap();
    assert!(history.contains("it is still in Review"), "{history}");
    assert_eq!(api.call("open_operations", json!({})).unwrap(), json!([]));
    reject(&api, id(&world, "sub/IMG_3.JPG")).unwrap();
}

#[test]
fn a_print_cannot_be_dismissed() {
    let (world, api) = print_station(review());
    world.fs.set_locked("/staging/IMG_1_002.JPG", true);
    let err = print(&api, id(&world, "IMG_1.JPG"), 3).unwrap_err();
    assert_eq!(err.code, ApiErrorCode::PrintIncomplete);
    let op = operations(&world)[0].id;

    let refused = resolve(&api, op, "dismiss").unwrap_err();

    assert!(
        refused.message.contains("cannot be dismissed"),
        "{}",
        refused.message
    );
    assert_eq!(operations(&world)[0].state, OperationState::Attention);
}

#[test]
fn an_interrupted_print_never_sends_a_copy_again() {
    // Print 3 copies of IMG_1.JPG: begin, 3 × (copy, staged), then one
    // rename into Print before the power goes off.
    let (world, api) = print_station(review());
    world.fs.crash.after(8);
    let _ = print(&api, id(&world, "IMG_1.JPG"), 3);
    world.fs.crash.restart();
    assert_eq!(files(&world, "/print"), ["IMG_1_001.JPG"]);
    // The printer takes it before the app starts again.
    world.fs.delete(Path::new("/print/IMG_1_001.JPG"));

    let api = restart(&world);

    let open = api.call("open_operations", json!({})).unwrap();
    assert_eq!(
        (open[0]["state"].clone(), open[0]["delivered"].clone()),
        (json!("attention"), json!(1))
    );
    let error = open[0]["error"].as_str().unwrap();
    assert!(
        error.starts_with(
            "1 of 3 copies of IMG_1.JPG reached the Print folder before the app stopped"
        ),
        "{error}"
    );
    assert_eq!(
        files(&world, "/staging"),
        ["IMG_1_002.JPG", "IMG_1_003.JPG"]
    );

    let done = resolve(&api, open[0]["operation"].as_i64().unwrap(), "finish").unwrap();

    assert_eq!(done["consumed"], json!(["IMG_1_001.JPG"]));
    assert_eq!(files(&world, "/print"), ["IMG_1_002.JPG", "IMG_1_003.JPG"]);
    assert_eq!(files(&world, "/completed"), ["IMG_1.JPG"]);
    assert!(!world.fs.exists(&partial(Path::new("/completed/IMG_1.JPG"))));
}
