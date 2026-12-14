//! Print (P), finishing or cancelling an unfinished print, and Undo Print.

use super::*;
use crate::ports::journal::{FileAction, NewOperation, OperationKind};

/// Review as in [`review`], with empty Print, Completed and Staging folders.
pub(super) fn outputs(fs: MemFs) -> MemFs {
    fs.dir("/print").dir("/completed").dir("/staging")
}

/// `fs` catalogued, with Review open and every output folder set.
pub(super) fn print_station(fs: MemFs) -> (TestWorld, Api) {
    let (world, api) = station(outputs(fs));
    let mut s = world.settings.load_settings().unwrap();
    s.print_folder = Some("/print".into());
    s.completed_folder = Some("/completed".into());
    s.staging_folder = Some("/staging".into());
    world.settings.save_settings(&s).unwrap();
    (world, api)
}

pub(super) fn print(api: &Api, id: i64, copies: u32) -> Result<Value, ApiError> {
    api.call("print_photo", json!({ "photo_id": id, "copies": copies }))
}

pub(super) fn names(v: &Value) -> Vec<String> {
    serde_json::from_value(v.clone()).unwrap()
}

#[test]
fn prints_copies_and_moves_the_original_to_completed() {
    for (photo, copies, printed, completed, bytes) in [
        (
            "IMG_1.JPG",
            1,
            &["IMG_1_001.JPG"][..],
            &["IMG_1.JPG"][..],
            &b"\xFF\xD8jpeg one\xFF\xD9"[..],
        ),
        (
            "IMG_2.CR3",
            3,
            &["IMG_2_001.JPG", "IMG_2_002.JPG", "IMG_2_003.JPG"],
            &["IMG_2.CR3", "IMG_2.CR3.xmp", "IMG_2.JPG"],
            b"\xFF\xD8jpeg two\xFF\xD9",
        ),
        (
            "sub/IMG_3.JPG",
            2,
            &["IMG_3_001.JPG", "IMG_3_002.JPG"],
            &["IMG_3.JPG"],
            b"\xFF\xD8jpeg three\xFF\xD9",
        ),
    ] {
        let (world, api) = print_station(review());
        let photo_id = id(&world, photo);

        let result = print(&api, photo_id, copies).unwrap();

        assert_eq!(names(&result["file_names"]), printed, "{photo}");
        assert_eq!(files(&world, "/print"), printed, "{photo}");
        for name in printed {
            assert_eq!(at(&world, &Path::new("/print").join(name)).unwrap(), bytes);
        }
        assert_eq!(files(&world, "/completed"), completed, "{photo}");
        assert_eq!(result["completed_name"], *completed.last().unwrap());
        assert!(files(&world, "/staging").is_empty(), "{photo}");
        assert!(!catalogued(&world).contains(&photo.to_owned()), "{photo}");
        let op = &operations(&world)[0];
        assert_eq!(
            (op.kind, op.state, op.copies),
            (
                OperationKind::Print,
                OperationState::Committed,
                Some(copies)
            )
        );
        assert!(op.files.iter().all(|f| f.state == FileState::Done));
        assert_eq!(
            op.files
                .iter()
                .filter(|f| f.action == FileAction::Copy)
                .count(),
            copies as usize
        );
    }
}

#[test]
fn print_names_continue_past_names_in_use() {
    type Setup = fn(MemFs) -> MemFs;
    let cases: [(&str, Setup, &[&str]); 4] = [
        (
            "in Print",
            |fs| fs.file("/print/IMG_1_001.JPG", b"printed before"),
            &["IMG_1_002.JPG", "IMG_1_003.JPG"],
        ),
        (
            "in Staging",
            |fs| fs.file("/staging/IMG_1_002.JPG", b"left over"),
            &["IMG_1_003.JPG", "IMG_1_004.JPG"],
        ),
        (
            "partial in Staging",
            |fs| fs.file("/staging/IMG_1_001.JPG.picturesque-partial", b"x"),
            &["IMG_1_002.JPG", "IMG_1_003.JPG"],
        ),
        ("free", |fs| fs, &["IMG_1_001.JPG", "IMG_1_002.JPG"]),
    ];
    for (case, setup, expected) in cases {
        let (world, api) = print_station(setup(review()));

        let result = print(&api, id(&world, "IMG_1.JPG"), 2).unwrap();

        assert_eq!(names(&result["file_names"]), expected, "{case}");
    }
}

#[test]
fn print_names_skip_names_in_the_journal() {
    // On Windows a name differing only in case is the same file.
    for (journaled, expected) in [
        ("IMG_1_001.JPG", "IMG_1_002.JPG"),
        (
            "img_1_001.jpg",
            if cfg!(windows) {
                "IMG_1_002.JPG"
            } else {
                "IMG_1_001.JPG"
            },
        ),
    ] {
        let (world, api) = print_station(review());
        // An earlier print's copy, long taken by the printer.
        let op = world
            .catalog
            .begin(&NewOperation {
                kind: OperationKind::Print,
                undoes: None,
                photo_id: None,
                photo_name: "IMG_1.JPG".into(),
                copies: Some(1),
                batch: None,
                files: vec![crate::ports::journal::FileStep {
                    seq: 0,
                    action: FileAction::Copy,
                    src: path("/old/IMG_1.JPG"),
                    temp: Some(Path::new("/staging").join(journaled)),
                    dst: Some(Path::new("/print").join(journaled)),
                    hash: crate::testing::fake_hash(b"old"),
                    size: 3,
                    state: FileState::Planned,
                }],
            })
            .unwrap();
        world
            .catalog
            .set_state(op, OperationState::Failed, None)
            .unwrap();

        let result = print(&api, id(&world, "IMG_1.JPG"), 1).unwrap();

        assert_eq!(names(&result["file_names"]), [expected], "{journaled}");
    }
}

#[test]
fn refuses_before_changing_anything() {
    type Setup = fn(&TestWorld);
    let unset: Setup = |w| {
        let mut s = w.settings.load_settings().unwrap();
        s.staging_folder = None;
        w.settings.save_settings(&s).unwrap();
    };
    let cases: [(&str, MemFs, &str, u32, Setup, ApiErrorCode, &str); 7] = [
        (
            "RAW only",
            review().file("/review/IMG_9.CR3", b"raw nine"),
            "IMG_9.CR3",
            1,
            |_| {},
            ApiErrorCode::RoutingFailed,
            "only JPEGs can be printed",
        ),
        (
            "no copies",
            review(),
            "IMG_1.JPG",
            0,
            |_| {},
            ApiErrorCode::InvalidArguments,
            "Print 1 to 99 copies",
        ),
        (
            "too many",
            review(),
            "IMG_1.JPG",
            100,
            |_| {},
            ApiErrorCode::InvalidArguments,
            "Print 1 to 99 copies",
        ),
        (
            "folder not set",
            review(),
            "IMG_1.JPG",
            1,
            unset,
            ApiErrorCode::RoutingFailed,
            "Set the Print, Completed and Staging folders in Settings",
        ),
        (
            "Print gone",
            review(),
            "IMG_1.JPG",
            1,
            |w| w.fs.delete_dir(Path::new("/print")),
            ApiErrorCode::RoutingFailed,
            "the Print folder `/print` cannot be used (it does not exist)",
        ),
        (
            "Completed read-only",
            review(),
            "IMG_1.JPG",
            1,
            |w| w.fs.set_read_only("/completed", true),
            ApiErrorCode::RoutingFailed,
            "the Completed folder `/completed` cannot be used (it is not writable)",
        ),
        (
            "Staging on another drive",
            review().volume("/staging"),
            "IMG_1.JPG",
            1,
            |_| {},
            ApiErrorCode::RoutingFailed,
            "is not on the Print folder's drive",
        ),
    ];
    for (case, fs, photo, copies, setup, code, says) in cases {
        let (world, api) = print_station(fs);
        let photo_id = id(&world, photo);
        setup(&world);
        let before = world.fs.snapshot();

        let err = print(&api, photo_id, copies).unwrap_err();

        assert_eq!(err.code, code, "{case}");
        assert!(err.message.contains(says), "{case}: {}", err.message);
        assert_eq!(world.fs.snapshot(), before, "{case}");
        assert!(operations(&world).is_empty(), "{case}");
    }
}

#[test]
fn a_staging_failure_leaves_nothing_behind() {
    type Setup = fn(&TestWorld);
    let cases: [(&str, Setup, &str); 2] = [
        // The first copy fits, the second does not; free space cannot be
        // read, so only the copy finds the disk full.
        (
            "disk full",
            |w| {
                w.fs.set_space_unknown();
                w.fs.set_space(Some(12));
            },
            "IMG_1.JPG: the disk is full",
        ),
        (
            "original changed",
            |w| {
                w.fs.write(Path::new("/review/IMG_1.JPG"), b"\xFF\xD8rewritten\xFF\xD9")
            },
            "IMG_1.JPG changed since it was shown",
        ),
    ];
    for (case, setup, says) in cases {
        let (world, api) = print_station(review());
        let photo_id = id(&world, "IMG_1.JPG");
        setup(&world);
        let before = world.fs.snapshot();

        let err = print(&api, photo_id, 3).unwrap_err();

        assert_eq!(err.code, ApiErrorCode::RoutingFailed, "{case}");
        assert!(err.message.contains(says), "{case}: {}", err.message);
        assert!(err.message.contains("It is still in Review"), "{case}");
        assert_eq!(world.fs.snapshot(), before, "{case}");
        assert!(world.catalog.open_operations().unwrap().is_empty());
    }
}

#[test]
fn a_photo_rewritten_after_it_was_catalogued_prints_as_it_is_now() {
    let (world, api) = print_station(review());
    world
        .fs
        .write(Path::new("/review/IMG_1.JPG"), b"\xFF\xD8retouched\xFF\xD9");
    api.run_imports();

    print(&api, id(&world, "IMG_1.JPG"), 1).unwrap();

    assert_eq!(
        at(&world, Path::new("/print/IMG_1_001.JPG")).unwrap(),
        b"\xFF\xD8retouched\xFF\xD9"
    );
}

#[test]
fn refuses_to_print_a_jpeg_without_its_end() {
    let (world, api) = print_station(review());
    let photo_id = id(&world, "IMG_1.JPG");
    // Cut short after it was shown (its hash in the catalog matches).
    let cut = b"\xFF\xD8cut";
    world.fs.write(Path::new("/review/IMG_1.JPG"), cut);
    let mut photos = world.catalog.photos.lock().unwrap();
    let photo = photos.iter_mut().find(|p| p.id.0 == photo_id).unwrap();
    let mut assets: Vec<_> = photo.assets.iter().cloned().collect();
    assets[0].hash = crate::testing::fake_hash(cut);
    assets[0].size = cut.len() as u64;
    photo.assets = picturesque_core::photo::PhotoAssets::new(assets).unwrap();
    drop(photos);
    let before = world.fs.snapshot();

    let err = print(&api, photo_id, 1).unwrap_err();

    assert_eq!(err.code, ApiErrorCode::RoutingFailed);
    assert_eq!(
        err.message,
        "Could not print IMG_1.JPG: IMG_1.JPG looks incomplete; wait for it or re-copy it. It is still in Review."
    );
    assert_eq!(world.fs.snapshot(), before);
    assert!(operations(&world).is_empty());
}
