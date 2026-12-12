//! Reject and Undo when something goes wrong: the photo stays where it was.

use super::*;

#[test]
fn refuses_before_changing_anything() {
    type Setup = fn(&TestWorld);
    let cases: [(&str, Setup, &str); 5] = [
        (
            "Reject read-only",
            |w| w.fs.set_read_only("/reject", true),
            "the Reject folder `/reject` cannot be used (it is not writable)",
        ),
        (
            "Reject gone",
            |w| w.fs.delete_dir(Path::new("/reject")),
            "the Reject folder `/reject` cannot be used (it does not exist)",
        ),
        (
            "file changed",
            |w| {
                w.fs.write(Path::new("/review/IMG_2.JPG"), b"\xFF\xD8rewritten\xFF\xD9")
            },
            "IMG_2.JPG changed since it was shown",
        ),
        (
            "file gone",
            |w| w.fs.delete(Path::new("/review/IMG_2.CR3.xmp")),
            "IMG_2.CR3.xmp is no longer in the Review folder",
        ),
        (
            "Reject not set",
            |w| {
                let mut s = w.settings.load_settings().unwrap();
                s.reject_folder = None;
                w.settings.save_settings(&s).unwrap();
            },
            "Set the Reject folder in Settings",
        ),
    ];
    for (case, setup, says) in cases {
        let (world, api) = station(review());
        let photo = id(&world, "IMG_2.CR3");
        setup(&world);
        let before = world.fs.snapshot();

        let err = reject(&api, photo).unwrap_err();

        assert_eq!(err.code, ApiErrorCode::RoutingFailed, "{case}");
        assert!(err.message.contains(says), "{case}: {}", err.message);
        assert_eq!(world.fs.snapshot(), before, "{case}");
        assert!(operations(&world).is_empty(), "{case}");
        assert!(
            world
                .catalog
                .photo(picturesque_core::photo::PhotoId(photo))
                .unwrap()
                .is_some()
        );
    }
}

#[test]
fn a_failure_partway_puts_back_the_files_already_moved() {
    type Setup = fn(&TestWorld);
    let cases: [(&str, MemFs, Setup, &str); 3] = [
        (
            "locked",
            review(),
            |w| w.fs.set_locked("/review/IMG_2.JPG", true),
            "IMG_2.JPG: it is in use by another program",
        ),
        (
            // The RAW fits, the JPEG does not.
            "disk full across volumes",
            review().volume("/reject"),
            |w| w.fs.set_space(Some(7)),
            "IMG_2.JPG: the disk is full",
        ),
        (
            // Copied and checked, but the original cannot be removed.
            "original cannot be removed",
            review().volume("/reject"),
            |w| w.fs.set_undeletable("/review/IMG_2.JPG"),
            "IMG_2.JPG: permission denied",
        ),
    ];
    for (case, fs, setup, says) in cases {
        let (world, api) = station(fs);
        let photo = id(&world, "IMG_2.CR3");
        setup(&world);
        let before = world.fs.snapshot();

        let err = reject(&api, photo).unwrap_err();

        assert_eq!(err.code, ApiErrorCode::RoutingFailed, "{case}");
        assert!(err.message.contains(says), "{case}: {}", err.message);
        assert!(err.message.contains("It is still in Review"), "{case}");
        assert_eq!(world.fs.snapshot(), before, "{case}: nothing left behind");
        let op = &operations(&world)[0];
        assert_eq!(op.state, OperationState::Failed, "{case}");
        assert!(op.error.as_deref().unwrap().contains(says));
        assert!(
            world
                .catalog
                .photo(picturesque_core::photo::PhotoId(photo))
                .unwrap()
                .is_some()
        );
        // Nothing to undo: the photo never left.
        assert_eq!(undo(&api).unwrap(), Value::Null);
    }
}

#[test]
fn a_failed_roll_back_needs_attention_and_says_where_each_file_is() {
    let (world, api) = station(review().volume("/reject"));
    let photo = id(&world, "IMG_2.CR3");
    // The JPEG is copied but its original cannot be removed, nor can the
    // copy: it ends up in both folders.
    world.fs.set_undeletable("/review/IMG_2.JPG");
    world.fs.set_undeletable("/reject/IMG_2.JPG");

    let mut err = reject(&api, photo).unwrap_err();
    err.message = err.message.replace('\\', "/");

    assert!(
        err.message.contains("could not all be put back"),
        "{}",
        err.message
    );
    assert!(
        err.message
            .contains("IMG_2.JPG is at `/review/IMG_2.JPG` and `/reject/IMG_2.JPG`"),
        "{}",
        err.message
    );
    assert!(err.message.contains("IMG_2.CR3 is at `/review/IMG_2.CR3`"));
    let op = &operations(&world)[0];
    assert_eq!(op.state, OperationState::Attention);
    assert_eq!(world.catalog.open_operations().unwrap().len(), 1);
    // Both copies are the original's bytes; nothing was lost.
    assert_eq!(
        at(&world, &path("/reject/IMG_2.JPG")).unwrap(),
        b"\xFF\xD8jpeg two\xFF\xD9"
    );
    assert_eq!(
        at(&world, &path("/review/IMG_2.JPG")).unwrap(),
        b"\xFF\xD8jpeg two\xFF\xD9"
    );
}

#[test]
fn undo_fails_clearly_when_the_photo_cannot_go_back() {
    type Setup = fn(&TestWorld);
    let cases: [(&str, Setup, &str); 3] = [
        (
            "file gone from Reject",
            |w| w.fs.delete(Path::new("/reject/IMG_1.JPG")),
            "IMG_1.JPG is no longer in the Reject folder",
        ),
        (
            "Review folder gone",
            |w| w.fs.delete_dir(Path::new("/review")),
            "its folder `/review` cannot be used (it does not exist)",
        ),
        (
            "file locked",
            |w| w.fs.set_locked("/reject/IMG_1.JPG", true),
            "IMG_1.JPG: it is in use by another program. It is still in the Reject folder",
        ),
    ];
    for (case, setup, says) in cases {
        let (world, api) = station(review());
        reject(&api, id(&world, "IMG_1.JPG")).unwrap();
        setup(&world);
        let before = world.fs.snapshot();

        let err = undo(&api).unwrap_err();

        assert_eq!(err.code, ApiErrorCode::RoutingFailed, "{case}");
        assert!(err.message.contains(says), "{case}: {}", err.message);
        assert_eq!(world.fs.snapshot(), before, "{case}");
        // The reject is still the one to undo.
        assert_eq!(
            world.catalog.last_undoable().unwrap().unwrap().id,
            operations(&world)[0].id
        );
    }
}

#[test]
fn a_catalog_failure_after_the_move_still_commits() {
    use std::sync::atomic::Ordering;
    let (world, api) = station(review());
    let photo = id(&world, "IMG_1.JPG");
    world.catalog.full.store(true, Ordering::Relaxed);

    let err = reject(&api, photo).unwrap_err();

    assert!(
        err.message
            .contains("was moved to the Reject folder, but the catalog could not be updated"),
        "{}",
        err.message
    );
    assert_eq!(files(&world, "/reject"), ["IMG_1.JPG"]);
    assert_eq!(operations(&world)[0].state, OperationState::Committed);
    assert!(world.catalog.open_operations().unwrap().is_empty());
    // The next scan drops the stale row.
    world.catalog.full.store(false, Ordering::Relaxed);
    api.run_imports();
    assert!(
        world
            .catalog
            .photo(picturesque_core::photo::PhotoId(photo))
            .unwrap()
            .is_none()
    );
    // It can be undone like any reject.
    assert_eq!(restored(&undo(&api).unwrap()), "/review/IMG_1.JPG");
}

#[test]
fn undo_refuses_to_restore_into_an_output_folder() {
    for (case, field) in [
        ("Print", 0),
        ("Completed", 1),
        ("Staging", 2),
        ("Reject inside", 3),
    ] {
        let (world, api) = station(review().dir("/other").dir("/review/out"));
        reject(&api, id(&world, "IMG_1.JPG")).unwrap();
        let mut s = world.settings.load_settings().unwrap();
        s.open_folder = Some("/other".into());
        match field {
            0 => s.print_folder = Some("/review".into()),
            1 => s.completed_folder = Some("/review".into()),
            2 => s.staging_folder = Some("/review".into()),
            _ => s.reject_folder = Some("/review/out".into()),
        }
        world.settings.save_settings(&s).unwrap();
        let before = world.fs.snapshot();

        let err = undo(&api).unwrap_err();

        assert_eq!(err.code, ApiErrorCode::RoutingFailed, "{case}");
        assert!(
            err.message.contains("its folder `/review` is now the"),
            "{case}: {}",
            err.message
        );
        assert_eq!(world.fs.snapshot(), before, "{case}");
        assert_eq!(operations(&world).len(), 1, "{case}");
    }
}
