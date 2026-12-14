//! Print with `reject_rest` (ADR-0023): the other photos of the series go
//! to Reject, and one Undo brings back the print and the rejects.

use picturesque_core::photo::PhotoId;
use picturesque_core::ranking::Ranked;

use super::print::{names, print_station};
use super::*;
use crate::ports::catalog::StoredSeries;

/// The three photos of `review()` as one series.
fn burst(world: &TestWorld) -> [i64; 3] {
    let ids = [
        id(world, "IMG_1.JPG"),
        id(world, "IMG_2.CR3"),
        id(world, "sub/IMG_3.JPG"),
    ];
    let members: Vec<PhotoId> = ids.iter().copied().map(PhotoId).collect();
    *world.catalog.series.lock().unwrap() = vec![StoredSeries {
        ranking: members
            .iter()
            .map(|&id| Ranked { id, score: None })
            .collect(),
        best: members[0],
        best_chosen: false,
        members,
    }];
    ids
}

fn print_rest(api: &Api, id: i64, reject_rest: bool) -> Result<Value, ApiError> {
    api.call(
        "print_photo",
        json!({ "photo_id": id, "copies": 1, "reject_rest": reject_rest }),
    )
}

#[test]
fn printing_with_reject_rest_rejects_the_rest_of_the_series() {
    for (reject_rest, rejected, review_left) in [
        (true, &["IMG_1.JPG", "IMG_3.JPG"][..], &[][..]),
        (false, &[][..], &["IMG_1.JPG", "sub/IMG_3.JPG"][..]),
    ] {
        let (world, api) = print_station(review());
        let [_, two, _] = burst(&world);

        let r = print_rest(&api, two, reject_rest).unwrap();

        assert_eq!(names(&r["rejected"]), rejected, "{reject_rest}");
        assert_eq!(r["not_rejected"], Value::Null);
        assert_eq!(files(&world, "/review"), review_left, "{reject_rest}");
        assert_eq!(files(&world, "/print"), ["IMG_2_001.JPG"]);
    }
}

#[test]
fn one_undo_reverts_the_print_and_its_rejects() {
    let (world, api) = print_station(review());
    let before = files(&world, "/review");
    let [_, two, _] = burst(&world);
    print_rest(&api, two, true).unwrap();

    let undone = undo(&api).unwrap();

    assert_eq!(undone["kind"], "print");
    assert_eq!(restored(&undone), "/review/IMG_2.CR3");
    assert_eq!(undone["batch_restored"].as_array().unwrap().len(), 2);
    assert_eq!(undone["photo_id"], id(&world, "IMG_2.CR3"));
    assert_eq!(files(&world, "/review"), before);
    assert!(files(&world, "/print").is_empty());
    assert!(files(&world, "/reject").is_empty());
    assert!(
        operations(&world)
            .iter()
            .filter(|o| o.kind != crate::ports::journal::OperationKind::Undo)
            .all(|o| o.state == OperationState::Undone)
    );
    assert_eq!(undo(&api).unwrap(), Value::Null);
}

#[test]
fn undo_stops_at_the_batch() {
    let (world, api) = print_station(review());
    let [_, two, three] = burst(&world);
    reject(&api, three).unwrap();
    // The series as catalogued now: IMG_3 is gone.
    world.catalog.series.lock().unwrap()[0]
        .members
        .retain(|m| m.0 != three);
    print_rest(&api, two, true).unwrap();
    assert_eq!(files(&world, "/reject"), ["IMG_1.JPG", "IMG_3.JPG"]);

    undo(&api).unwrap();

    // The earlier reject of IMG_3 is a separate step.
    assert_eq!(files(&world, "/reject"), ["IMG_3.JPG"]);
    assert!(files(&world, "/review").contains(&"IMG_1.JPG".to_owned()));
    let again = undo(&api).unwrap();
    assert_eq!(again["kind"], "reject");
    assert_eq!(again["batch_restored"], json!([]));
}

#[test]
fn a_failed_reject_leaves_the_print_standing() {
    let (world, api) = print_station(review());
    let [_, two, _] = burst(&world);
    world.fs.set_locked("/review/sub/IMG_3.JPG", true);

    let r = print_rest(&api, two, true).unwrap();

    assert_eq!(names(&r["rejected"]), ["IMG_1.JPG"]);
    let why = r["not_rejected"].as_str().unwrap();
    assert!(why.contains("IMG_3.JPG"), "{why}");
    assert_eq!(files(&world, "/print"), ["IMG_2_001.JPG"]);
    assert_eq!(files(&world, "/review"), ["sub/IMG_3.JPG"]);
}

#[test]
fn a_member_moved_away_by_hand_is_skipped() {
    let (world, api) = print_station(review());
    let [_, two, _] = burst(&world);
    // Still catalogued until the next scan.
    world.fs.delete(Path::new("/review/IMG_1.JPG"));

    let r = print_rest(&api, two, true).unwrap();

    assert_eq!(names(&r["rejected"]), ["IMG_3.JPG"]);
    assert_eq!(r["not_rejected"], Value::Null);
}

#[test]
fn a_print_that_stops_halfway_rejects_nothing() {
    let (world, api) = print_station(review());
    let [one, _, _] = burst(&world);
    world.fs.set_locked("/staging/IMG_1_002.JPG", true);

    let err = api
        .call(
            "print_photo",
            json!({ "photo_id": one, "copies": 3, "reject_rest": true }),
        )
        .unwrap_err();

    assert_eq!(err.code, ApiErrorCode::PrintIncomplete);
    assert!(files(&world, "/reject").is_empty());
}

#[test]
fn reject_rest_without_a_series_just_prints() {
    let (world, api) = print_station(review());
    let r = print_rest(&api, id(&world, "IMG_1.JPG"), true).unwrap();
    assert_eq!(r["rejected"], json!([]));
    assert_eq!(files(&world, "/print"), ["IMG_1_001.JPG"]);
}

#[test]
fn an_undo_that_stops_inside_the_batch_says_so_and_goes_on_next_time() {
    let (world, api) = print_station(review());
    let before = files(&world, "/review");
    let [_, two, _] = burst(&world);
    print_rest(&api, two, true).unwrap();
    // The older reject's file is held open: undone second, it fails.
    world.fs.set_locked("/reject/IMG_1.JPG", true);

    let err = undo(&api).unwrap_err();

    assert!(
        err.message
            .contains("1 other photo of its series is back in Review; Undo again"),
        "{}",
        err.message
    );
    assert!(files(&world, "/review").contains(&"sub/IMG_3.JPG".to_owned()));
    world.fs.set_locked("/reject/IMG_1.JPG", false);
    let undone = undo(&api).unwrap();
    assert_eq!(undone["kind"], "print");
    assert_eq!(files(&world, "/review"), before);
    assert!(files(&world, "/reject").is_empty());
}
