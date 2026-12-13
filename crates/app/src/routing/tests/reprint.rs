//! Reprint: more copies of a printed photo from its JPEG in Completed,
//! which stays there; refusals and names.

use super::print::{names, print, print_station};
use super::*;
use crate::ports::journal::{FileAction, OperationKind};
use crate::routing::file_name;

pub(super) const JPEG: &[u8] = b"\xFF\xD8jpeg one\xFF\xD9";

pub(super) fn reprint(api: &Api, op: i64, copies: u32) -> Result<Value, ApiError> {
    api.call(
        "reprint_photo",
        json!({ "operation": op, "copies": copies }),
    )
}

/// IMG_1.JPG printed `copies` times; the print's operation.
pub(super) fn printed_one(copies: u32) -> (TestWorld, Api, i64) {
    let (world, api) = print_station(review());
    let r = print(&api, id(&world, "IMG_1.JPG"), copies).unwrap();
    let op = r["operation"].as_i64().unwrap();
    (world, api, op)
}

#[test]
fn reprint_sends_more_copies_and_leaves_the_original_in_completed() {
    let (world, api, op) = printed_one(2);
    // The printer takes both.
    for n in ["IMG_1_001.JPG", "IMG_1_002.JPG"] {
        world.fs.delete(&Path::new("/print").join(n));
    }
    let completed = world.fs.snapshot();

    let r = reprint(&api, op, 3).unwrap();

    assert_eq!(
        names(&r["file_names"]),
        ["IMG_1_003.JPG", "IMG_1_004.JPG", "IMG_1_005.JPG"]
    );
    assert_eq!(r["completed_name"], "IMG_1.JPG");
    for n in names(&r["file_names"]) {
        assert_eq!(at(&world, &Path::new("/print").join(n)).unwrap(), JPEG);
    }
    assert_eq!(at(&world, &path("/completed/IMG_1.JPG")).unwrap(), JPEG);
    assert!(files(&world, "/staging").is_empty());
    let ops = operations(&world);
    let re = ops.last().unwrap();
    assert!(re.is_reprint());
    assert_eq!(
        (
            re.kind,
            re.state,
            re.photo_id,
            re.copies,
            re.photo_name.as_str()
        ),
        (
            OperationKind::Print,
            OperationState::Committed,
            None,
            Some(3),
            "IMG_1.JPG"
        )
    );
    assert!(!ops[0].is_reprint());
    // Reprinting the reprint continues the numbering.
    let again = reprint(&api, re.id, 1).unwrap();
    assert_eq!(names(&again["file_names"]), ["IMG_1_006.JPG"]);
    let mut after = world.fs.snapshot();
    after.retain(|p, _| !p.starts_with("/print"));
    let mut before = completed;
    before.retain(|p, _| !p.starts_with("/print"));
    assert_eq!(after, before, "only Print changed");
}

#[test]
fn reprint_refuses_bad_counts_and_sources() {
    type Setup = fn(&TestWorld, &Api, i64) -> i64;
    let cases: [(&str, u32, Setup, ApiErrorCode, &str); 8] = [
        (
            "no copies",
            0,
            |_, _, op| op,
            ApiErrorCode::InvalidArguments,
            "Reprint 1 to 99 copies",
        ),
        (
            "too many",
            100,
            |_, _, op| op,
            ApiErrorCode::InvalidArguments,
            "Reprint 1 to 99 copies",
        ),
        (
            "no such print",
            1,
            |_, _, _| 99,
            ApiErrorCode::NotFound,
            "There is no print 99",
        ),
        (
            "undone",
            1,
            |_, api, op| {
                undo(api).unwrap();
                op
            },
            ApiErrorCode::RoutingFailed,
            "is undone; it is no longer printable",
        ),
        (
            "a reject",
            1,
            |w, api, _| {
                reject(api, id(w, "IMG_2.CR3")).unwrap()["operation"]
                    .as_i64()
                    .unwrap()
            },
            ApiErrorCode::NotFound,
            "There is no print",
        ),
        (
            "failed",
            1,
            |w, api, _| {
                w.fs.set_locked("/staging/IMG_3_001.JPG", true);
                print(api, id(w, "sub/IMG_3.JPG"), 1).unwrap_err();
                w.fs.set_locked("/staging/IMG_3_001.JPG", false);
                operations(w).last().unwrap().id
            },
            ApiErrorCode::RoutingFailed,
            "is failed; it is no longer printable",
        ),
        (
            "gone from Completed",
            1,
            |w, _, op| {
                w.fs.delete(&path("/completed/IMG_1.JPG"));
                op
            },
            ApiErrorCode::RoutingFailed,
            "IMG_1.JPG is no longer in the Completed folder; it cannot be reprinted.",
        ),
        (
            "changed in Completed",
            1,
            |w, _, op| {
                w.fs.write(&path("/completed/IMG_1.JPG"), b"retouched");
                op
            },
            ApiErrorCode::RoutingFailed,
            "IMG_1.JPG was changed in the Completed folder; it cannot be reprinted.",
        ),
    ];
    for (case, copies, setup, code, message) in cases {
        let (world, api, op) = printed_one(1);
        let op = setup(&world, &api, op);
        let before = world.fs.snapshot();
        let ops = operations(&world).len();

        let err = reprint(&api, op, copies).unwrap_err();

        assert_eq!(err.code, code, "{case}: {}", err.message);
        assert!(err.message.contains(message), "{case}: {}", err.message);
        assert_eq!(world.fs.snapshot(), before, "{case}");
        assert_eq!(operations(&world).len(), ops, "{case}: nothing begun");
    }
}

#[test]
fn reprint_of_a_raw_jpeg_pair_copies_the_jpeg_moved_after_the_raw() {
    let (world, api) = print_station(review());
    let op = print(&api, id(&world, "IMG_2.CR3"), 1).unwrap()["operation"]
        .as_i64()
        .unwrap();
    let moves: Vec<String> = operations(&world)[0]
        .files
        .iter()
        .filter(|f| f.action == FileAction::Move)
        .map(|f| file_name(&f.src))
        .collect();
    assert_eq!(moves.first().map(String::as_str), Some("IMG_2.CR3"));
    assert!(moves.contains(&"IMG_2.JPG".to_owned()), "{moves:?}");

    let r = reprint(&api, op, 2).unwrap();

    assert_eq!(names(&r["file_names"]), ["IMG_2_002.JPG", "IMG_2_003.JPG"]);
    assert_eq!(r["completed_name"], "IMG_2.JPG");
    assert_eq!(
        at(&world, &path("/print/IMG_2_003.JPG")).unwrap(),
        b"\xFF\xD8jpeg two\xFF\xD9"
    );
    let re = operations(&world).pop().unwrap();
    assert_eq!(
        re.print_source().map(|(p, _)| p.to_path_buf()),
        Some(path("/completed/IMG_2.JPG"))
    );
}

/// IMG_1.JPG printed once into a Completed folder that already held an
/// IMG_1.JPG, so it was renamed `IMG_1 (2).JPG` there.
fn printed_renamed() -> (TestWorld, Api, i64) {
    let (world, api) = print_station(review().file("/completed/IMG_1.JPG", b"another"));
    let r = print(&api, id(&world, "IMG_1.JPG"), 1).unwrap();
    assert_eq!(r["completed_name"], "IMG_1 (2).JPG");
    (world, api, r["operation"].as_i64().unwrap())
}

#[test]
fn reprint_of_a_jpeg_renamed_in_completed_copies_the_renamed_file() {
    let (world, api, op) = printed_renamed();
    assert_eq!(
        operations(&world)[0]
            .print_source()
            .map(|(p, _)| p.to_path_buf()),
        Some(path("/completed/IMG_1 (2).JPG"))
    );

    let r = reprint(&api, op, 2).unwrap();

    // Named after the photo as it was in Review.
    assert_eq!(names(&r["file_names"]), ["IMG_1_002.JPG", "IMG_1_003.JPG"]);
    assert_eq!(r["completed_name"], "IMG_1 (2).JPG");
    assert_eq!(at(&world, &path("/print/IMG_1_002.JPG")).unwrap(), JPEG);
    let re = operations(&world).pop().unwrap();
    assert_eq!(
        re.print_source().map(|(p, _)| p.to_path_buf()),
        Some(path("/completed/IMG_1 (2).JPG"))
    );
    assert_eq!(
        at(&world, &path("/completed/IMG_1.JPG")).unwrap(),
        b"another"
    );
}

#[test]
fn undo_of_a_print_after_its_reprint_was_undone_brings_back_the_renamed_jpeg() {
    let (world, api, op) = printed_renamed();
    reprint(&api, op, 2).unwrap();
    let undone = undo(&api).unwrap();
    assert_eq!(undone["reprint"], true);

    let undone = undo(&api).unwrap();

    assert_eq!(undone["reprint"], false);
    assert_eq!(restored(&undone), "/review/IMG_1.JPG");
    assert_eq!(at(&world, &path("/review/IMG_1.JPG")).unwrap(), JPEG);
    assert_eq!(files(&world, "/completed"), ["IMG_1.JPG"]);
    assert_eq!(
        at(&world, &path("/completed/IMG_1.JPG")).unwrap(),
        b"another"
    );
    assert!(files(&world, "/print").is_empty());
    let states: Vec<OperationState> = operations(&world).iter().map(|o| o.state).collect();
    assert_eq!(
        states,
        [
            OperationState::Undone,
            OperationState::Undone,
            OperationState::Committed,
            OperationState::Committed
        ]
    );
}
