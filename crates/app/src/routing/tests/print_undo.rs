//! Undo Print: the original comes back from Completed and our copies
//! still in Print are removed; copies the printer took are reported.

use super::print::{names, print, print_station};
use super::*;

#[test]
fn undo_print_restores_the_original_and_removes_copies_still_in_print() {
    type Setup = fn(&TestWorld);
    let cases: [(&str, Setup, &[&str], &[&str]); 3] = [
        ("all there", |_| {}, &[], &[]),
        (
            "one taken",
            |w| w.fs.delete(Path::new("/print/IMG_2_002.JPG")),
            &["IMG_2_002.JPG"],
            &[],
        ),
        (
            "one being read by the printer",
            |w| w.fs.set_locked("/print/IMG_2_003.JPG", true),
            &["IMG_2_003.JPG (it could not be removed: it is in use by another program)"],
            &["IMG_2_003.JPG"],
        ),
    ];
    for (case, setup, consumed, left) in cases {
        let (world, api) = print_station(review());
        let before = files(&world, "/review");
        print(&api, id(&world, "IMG_2.CR3"), 3).unwrap();
        setup(&world);

        let undone = undo(&api).unwrap();

        assert_eq!(undone["kind"], "print", "{case}");
        assert_eq!(names(&undone["consumed"]), consumed, "{case}");
        assert_eq!(restored(&undone), "/review/IMG_2.CR3");
        assert_eq!(undone["photo_id"], id(&world, "IMG_2.CR3"));
        assert_eq!(files(&world, "/review"), before, "{case}");
        assert_eq!(files(&world, "/print"), left, "{case}");
        assert!(files(&world, "/completed").is_empty(), "{case}");
        let ops = operations(&world);
        assert_eq!(
            (ops[0].state, ops[1].state),
            (OperationState::Undone, OperationState::Committed)
        );
        assert_eq!(undo(&api).unwrap(), Value::Null, "{case}");
    }
}

#[test]
fn undo_print_refuses_when_the_completed_file_changed() {
    let (world, api) = print_station(review());
    print(&api, id(&world, "IMG_1.JPG"), 2).unwrap();
    world
        .fs
        .write(Path::new("/completed/IMG_1.JPG"), b"retouched");
    let before = world.fs.snapshot();

    let err = undo(&api).unwrap_err();

    assert_eq!(err.code, ApiErrorCode::RoutingFailed);
    assert!(
        err.message
            .contains("Could not undo printing IMG_1.JPG: IMG_1.JPG changed since it was shown"),
        "{}",
        err.message
    );
    assert_eq!(world.fs.snapshot(), before);
}
