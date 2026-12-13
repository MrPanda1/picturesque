//! The Printed tab: committed prints and reprints from the journal, and
//! their images from Completed.

use super::print::{print, print_station};
use super::reprint::{printed_one, reprint};
use super::*;

pub(super) fn printed(api: &Api, since: &str) -> Value {
    api.call("printed_photos", json!({ "since": since }))
        .unwrap()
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

    // Undone prints are hidden; one gone from Completed shows as not in
    // Completed.
    undo(&api).unwrap(); // the reprint
    let page = printed(&api, "2026-12-11T00:00:00Z");
    assert_eq!(page["photos"].as_array().unwrap().len(), 1);
    // Show more offers it all the same; its row cannot be reprinted.
    world.fs.delete(&path("/completed/IMG_1.JPG"));
    let page = printed(&api, "2026-12-11T00:00:00Z");
    assert_eq!(page["older"], "2026-12-10T09:00:00Z");
    let all = printed(&api, "2026-12-01T00:00:00Z");
    assert_eq!(all["photos"][1]["in_completed"], false);
    assert_eq!(
        reprint(&api, a, 1).unwrap_err().code,
        ApiErrorCode::RoutingFailed
    );

    // Nothing today: older is the newest earlier print.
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

#[test]
fn printed_photos_refuses_a_since_not_in_the_journals_form() {
    let (_world, api, _) = printed_one(1);
    for since in [
        "",
        "2026-12-11",
        "2026-12-11T00:00:00",
        "2026-12-11T00:00:00.000Z",
        "2026-12-11T00:00:00+01:00",
        "2026-12-11 00:00:00Z",
        "2026-13-11T00:00:00Z",
        "2026-2-11T00:00:00Z",
        "x2026-12-11T00:00:00Z",
    ] {
        let err = api
            .call("printed_photos", json!({ "since": since }))
            .unwrap_err();
        assert_eq!(err.code, ApiErrorCode::InvalidArguments, "{since}");
    }
    assert_eq!(
        printed(&api, "2000-01-01T00:00:00Z")["photos"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn printed_images_are_served_only_for_committed_prints() {
    let (world, api) = print_station(review());
    // Committed, then undone.
    let undone = print(&api, id(&world, "IMG_1.JPG"), 1).unwrap()["operation"]
        .as_i64()
        .unwrap();
    undo(&api).unwrap();
    // Failed before anything was sent.
    world.fs.set_locked("/staging/IMG_3_001.JPG", true);
    print(&api, id(&world, "sub/IMG_3.JPG"), 1).unwrap_err();
    world.fs.set_locked("/staging/IMG_3_001.JPG", false);
    let failed = operations(&world).last().unwrap().id;
    let reject = reject(&api, id(&world, "IMG_2.CR3")).unwrap()["operation"]
        .as_i64()
        .unwrap();
    let committed = print(&api, id(&world, "IMG_1.JPG"), 1).unwrap()["operation"]
        .as_i64()
        .unwrap();

    for op in [undone, failed, reject] {
        let err = api
            .image_request(&format!("printed/preview/{op}"))
            .unwrap_err();
        assert_eq!(err.code, ApiErrorCode::NotFound, "{op}: {}", err.message);
    }
    assert!(
        api.image_request(&format!("printed/preview/{committed}"))
            .is_ok()
    );
}
