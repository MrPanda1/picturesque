//! Reprint: more copies of a printed photo from its JPEG in Completed,
//! which stays there; refusals, names and the Printed list.

use super::print::{names, print, print_station};
use super::*;
use crate::ports::journal::OperationKind;

pub(super) const JPEG: &[u8] = b"\xFF\xD8jpeg one\xFF\xD9";

pub(super) fn reprint(api: &Api, op: i64, copies: u32) -> Result<Value, ApiError> {
    api.call(
        "reprint_photo",
        json!({ "operation": op, "copies": copies }),
    )
}

pub(super) fn printed(api: &Api, since: &str) -> Value {
    api.call("printed_photos", json!({ "since": since }))
        .unwrap()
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
fn printed_photos_lists_committed_prints_newest_first() {
    let (world, api) = print_station(review());
    let a = print(&api, id(&world, "IMG_1.JPG"), 2).unwrap()["operation"]
        .as_i64()
        .unwrap();
    let b = print(&api, id(&world, "sub/IMG_3.JPG"), 1).unwrap()["operation"]
        .as_i64()
        .unwrap();
    let r = reprint(&api, a, 1).unwrap()["operation"].as_i64().unwrap();
    // Day 1: a; day 2: b and its reprint.
    {
        let mut ops = world.catalog.operations.lock().unwrap();
        for (op, at) in [
            (a, "2026-12-10T09:00:00Z"),
            (b, "2026-12-11T09:00:00Z"),
            (r, "2026-12-11T10:00:00Z"),
        ] {
            ops.iter_mut().find(|o| o.id == op).unwrap().created_at = at.into();
        }
    }

    let page = printed(&api, "2026-12-11T00:00:00Z");

    let ids: Vec<i64> = page["photos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["operation"].as_i64().unwrap())
        .collect();
    assert_eq!(ids, [r, b]);
    assert_eq!(page["photos"][0]["reprint"], true);
    assert_eq!(page["photos"][0]["photo_name"], "IMG_1.JPG");
    assert_eq!(page["photos"][0]["copies"], 1);
    assert_eq!(page["photos"][0]["in_completed"], true);
    assert_eq!(page["photos"][1]["reprint"], false);
    assert_eq!(page["photos"][0]["printed_at"], "2026-12-11T10:00:00Z");
    assert_eq!(page["older"], "2026-12-10T09:00:00Z");
    assert_eq!(page["photos"][0]["version"].as_str().unwrap().len(), 12);

    // The whole history; nothing older.
    let all = printed(&api, "2026-12-10T00:00:00Z");
    assert_eq!(all["photos"].as_array().unwrap().len(), 3);
    assert_eq!(all["older"], Value::Null);

    // Undone prints are hidden; one gone from Completed is not offered
    // as older, and shows as not in Completed.
    undo(&api).unwrap(); // the reprint
    let page = printed(&api, "2026-12-11T00:00:00Z");
    assert_eq!(page["photos"].as_array().unwrap().len(), 1);
    world.fs.delete(&path("/completed/IMG_1.JPG"));
    let page = printed(&api, "2026-12-11T00:00:00Z");
    assert_eq!(page["older"], Value::Null);
    let all = printed(&api, "2026-12-01T00:00:00Z");
    assert_eq!(all["photos"][1]["in_completed"], false);
    assert_eq!(
        reprint(&api, a, 1).unwrap_err().code,
        ApiErrorCode::RoutingFailed
    );

    // Nothing today: older is the newest earlier print still there.
    let today = printed(&api, "2026-12-12T00:00:00Z");
    assert_eq!(today["photos"], json!([]));
    assert_eq!(today["older"], "2026-12-11T09:00:00Z");
}

#[test]
fn printed_images_come_from_completed_while_it_holds_the_printed_file() {
    // Grid images of photos in Review were made by the import already.
    let (world, api, op) = printed_one(1);
    let miss = api
        .image_request(&format!("printed/preview/{op}?v=abc"))
        .unwrap();
    let calls = world.decoder.calls.lock().unwrap().len();
    assert!(world.fs.exists(&miss));
    assert_eq!(
        world.decoder.calls.lock().unwrap().last().unwrap().0,
        path("/completed/IMG_1.JPG")
    );

    // A hit renders nothing, even with the file changed since.
    world.fs.write(&path("/completed/IMG_1.JPG"), b"retouched");
    assert_eq!(
        api.image_request(&format!("printed/preview/{op}")).unwrap(),
        miss
    );
    assert_eq!(world.decoder.calls.lock().unwrap().len(), calls);

    // A miss with the file changed is not found.
    let err = api
        .image_request(&format!("printed/full/{op}"))
        .unwrap_err();
    assert_eq!(err.code, ApiErrorCode::NotFound, "{}", err.message);
    assert_eq!(world.decoder.calls.lock().unwrap().len(), calls);

    for bad in ["printed/grid", "printed/huge/1", "printed/grid/x"] {
        assert_eq!(
            api.image_request(bad).unwrap_err().code,
            ApiErrorCode::InvalidArguments,
            "{bad}"
        );
    }
    assert_eq!(
        api.image_request("printed/grid/99").unwrap_err().code,
        ApiErrorCode::NotFound
    );
}
