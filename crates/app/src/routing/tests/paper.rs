//! Prints left in the paper pack and prints per day (ADR-0024).

use super::print::{print, print_station};
use super::*;

fn left(api: &Api) -> i64 {
    api.call("paper_status", json!({})).unwrap()["left"]
        .as_i64()
        .unwrap()
}

#[test]
fn the_paper_count_goes_down_with_copies_sent_and_back_up_on_undo() {
    let (world, api) = print_station(review());
    assert_eq!(left(&api), 150);

    print(&api, id(&world, "IMG_1.JPG"), 3).unwrap();
    assert_eq!(left(&api), 147);
    // A copy the printer took is not given back by Undo.
    print(&api, id(&world, "IMG_2.CR3"), 2).unwrap();
    world.fs.delete(Path::new("/print/IMG_2_001.JPG"));
    assert_eq!(left(&api), 145);
    undo(&api).unwrap();
    assert_eq!(left(&api), 146);
}

#[test]
fn setting_the_count_starts_from_now() {
    let (world, api) = print_station(review());
    print(&api, id(&world, "IMG_1.JPG"), 4).unwrap();

    let set = api.call("set_paper_left", json!({ "left": 20 })).unwrap();
    assert_eq!(set["left"], 20);
    assert_eq!(left(&api), 20);
    print(&api, id(&world, "IMG_2.CR3"), 1).unwrap();
    assert_eq!(left(&api), 19);
    // Undoing a print made before the count was set gives its copies
    // back too: they come out of the printer.
    undo(&api).unwrap();
    undo(&api).unwrap();
    assert_eq!(left(&api), 24);

    let err = api
        .call("set_paper_left", json!({ "left": 10_000 }))
        .unwrap_err();
    assert_eq!(err.code, ApiErrorCode::InvalidArguments);
}

#[test]
fn the_count_goes_below_zero_and_the_pack_size_is_a_setting() {
    let (world, api) = print_station(review());
    api.call("set_paper_left", json!({ "left": 1 })).unwrap();
    print(&api, id(&world, "IMG_1.JPG"), 3).unwrap();
    assert_eq!(left(&api), -2);

    api.call("update_settings", json!({ "paper_per_pack": 200 }))
        .unwrap();
    let status = api.call("paper_status", json!({})).unwrap();
    assert_eq!(status["per_pack"], 200);
    for bad in [0, 10_000] {
        assert!(
            api.call("update_settings", json!({ "paper_per_pack": bad }))
                .is_err()
        );
    }
}

#[test]
fn prints_per_day_are_counted_on_local_days() {
    let (world, api) = print_station(review());
    let ops: Vec<i64> = [("IMG_1.JPG", 2), ("IMG_2.CR3", 1), ("sub/IMG_3.JPG", 3)]
        .into_iter()
        .map(|(p, n)| {
            print(&api, id(&world, p), n).unwrap()["operation"]
                .as_i64()
                .unwrap()
        })
        .collect();
    {
        let mut all = world.catalog.operations.lock().unwrap();
        // 23:30 UTC is the next day an hour east of UTC.
        for (op, at) in ops.iter().zip([
            "2026-12-10T09:00:00Z",
            "2026-12-10T23:30:00Z",
            "2026-12-11T09:00:00Z",
        ]) {
            all.iter_mut().find(|o| o.id == *op).unwrap().created_at = at.into();
        }
    }
    let history = |offset: i32| {
        api.call(
            "print_history",
            json!({ "since": "2026-12-01T00:00:00Z", "utc_offset_minutes": offset }),
        )
        .unwrap()
    };

    assert_eq!(
        history(0),
        json!([
            { "day": "2026-12-11", "photos": 1, "copies": 3 },
            { "day": "2026-12-10", "photos": 2, "copies": 3 },
        ])
    );
    assert_eq!(
        history(60),
        json!([
            { "day": "2026-12-11", "photos": 2, "copies": 4 },
            { "day": "2026-12-10", "photos": 1, "copies": 2 },
        ])
    );
}

/// Prints 3 copies of IMG_1.JPG of which only the first reaches Print.
fn one_of_three(world: &TestWorld, api: &Api) -> i64 {
    world.fs.set_locked("/staging/IMG_1_002.JPG", true);
    let err = print(api, id(world, "IMG_1.JPG"), 3).unwrap_err();
    assert_eq!(err.code, ApiErrorCode::PrintIncomplete, "{}", err.message);
    world.fs.set_locked("/staging/IMG_1_002.JPG", false);
    operations(world).last().unwrap().id
}

fn resolve(api: &Api, op: i64, action: &str) {
    api.call(
        "resolve_operation",
        json!({ "operation": op, "action": action }),
    )
    .unwrap();
}

#[test]
fn cancel_keeps_a_copy_the_printer_took_as_used() {
    for (case, taken, after) in [("still there", false, 150), ("printer took it", true, 149)] {
        let (world, api) = print_station(review());
        let op = one_of_three(&world, &api);
        assert_eq!(left(&api), 149, "{case}");
        if taken {
            world.fs.delete(Path::new("/print/IMG_1_001.JPG"));
        }

        resolve(&api, op, "cancel");

        assert_eq!(left(&api), after, "{case}");
    }
}

#[test]
fn finishing_after_the_count_was_set_uses_the_rest() {
    let (world, api) = print_station(review());
    let op = one_of_three(&world, &api);
    api.call("set_paper_left", json!({ "left": 100 })).unwrap();

    resolve(&api, op, "finish");

    assert_eq!(left(&api), 98);
}
