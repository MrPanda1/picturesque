use super::*;
use crate::ports::events::AppEvent;

#[test]
fn nothing_is_imported_with_no_folder_open() {
    let world = TestWorld::new(
        MemFs::new().file("/card/a.jpg", b"\xFF\xD8a\xFF\xD9"),
        FakeMetadata::default(),
    );
    // An import folder left by the library of an older version.
    world.pipeline.add_source(Path::new("/card"), true).unwrap();
    let p = world.pipeline();

    p.register_open_folder().unwrap();
    assert!(p.sources().unwrap().is_empty());
    world.pipeline.add_source(Path::new("/card"), true).unwrap();
    scan_all(&p);
    assert_eq!(p.run_until_idle(), 0);
    assert_eq!(world.catalog.photo_count().unwrap(), 0);
    assert!(p.status().paused.is_none());
    assert!(world.pipeline.messages().is_empty());
}

#[test]
fn the_open_folder_is_the_only_source() {
    let world = in_place_world();
    world.pipeline.add_source(Path::new("/old"), true).unwrap();
    let p = world.pipeline();

    p.register_open_folder().unwrap();
    let sources = p.sources().unwrap();
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].path, PathBuf::from("/shoot"));
    assert!(sources[0].watch);
    // Registering again keeps it, and its watch setting.
    p.set_watch(sources[0].id, false).unwrap();
    p.register_open_folder().unwrap();
    assert_eq!(p.sources().unwrap().len(), 1);
    assert!(!p.sources().unwrap()[0].watch);
}

#[test]
fn watched_folders_are_catalogued_when_they_change() {
    let world = in_place_world();
    let p = world.pipeline();
    p.register_open_folder().unwrap();
    // Nothing is watched until the pipeline starts.
    assert!(world.watcher.folders().is_empty());
    p.start();
    assert_eq!(world.watcher.folders(), [PathBuf::from("/shoot")]);
    eventually("the folder is catalogued on start", || {
        world.catalog.photo_count().unwrap() == 2
    });

    world
        .fs
        .write(Path::new("/shoot/IMG_3.JPG"), b"\xFF\xD8jpg three\xFF\xD9");
    world.watcher.touch("/shoot");
    eventually("the new photo is catalogued", || {
        world.catalog.photo_count().unwrap() == 3
    });
    // Progress was sent.
    assert!(
        world
            .events
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e, AppEvent::PipelineProgress(_)))
    );
    p.set_watch(1, false).unwrap();
    assert!(world.watcher.folders().is_empty());
    p.stop();
}

#[test]
fn a_folder_that_cannot_be_watched_is_reported() {
    let world = in_place_world();
    world.watcher.failing.lock().unwrap().push("/shoot".into());
    let p = world.pipeline();
    p.start();
    assert!(
        world
            .pipeline
            .messages()
            .iter()
            .any(|m| m.starts_with("Cannot watch /shoot for new photos (too many watches)"))
    );
    p.stop();
}

#[test]
fn an_unplugged_review_folder_is_reported_and_picked_up_again() {
    for (case, unplug) in [
        (
            "drive unplugged",
            (|w: &TestWorld| w.fs.delete_dir(Path::new("/shoot"))) as fn(&TestWorld),
        ),
        ("permissions changed", |w: &TestWorld| {
            w.fs.set_unreadable("/shoot")
        }),
    ] {
        let world = in_place_world();
        let p = world.pipeline();
        p.register_open_folder().unwrap();
        scan_all(&p);
        p.run_until_idle();
        assert_eq!(world.catalog.photo_count().unwrap(), 2, "{case}");
        let saved = world.fs.snapshot();
        unplug(&world);

        scan_all(&p);
        p.run_until_idle();

        // Nothing waits, yet the review screen is told why nothing comes.
        let paused = p.status().paused.unwrap_or_default();
        assert!(
            paused.starts_with("the Review folder /shoot cannot be read ("),
            "{case}: {paused}"
        );
        assert!(paused.contains("reconnect its drive"), "{case}");
        let source = &p.sources().unwrap()[0];
        assert!(
            source
                .scan_error
                .as_deref()
                .is_some_and(|e| e.starts_with("Cannot read the Review folder /shoot")),
            "{case}: {:?}",
            source.scan_error
        );
        // Photos already shown stay.
        assert_eq!(world.catalog.photo_count().unwrap(), 2, "{case}");

        // Plugged back in, with a new arrival.
        for (path, bytes) in &saved {
            world.fs.write(path, bytes);
        }
        world.fs.set_readable("/shoot");
        world
            .fs
            .write(Path::new("/shoot/IMG_3.JPG"), b"\xFF\xD8jpg three\xFF\xD9");
        p.run_until_idle();
        assert!(p.status().paused.is_none(), "{case}");
        scan_all(&p);
        p.run_until_idle();
        assert_eq!(world.catalog.photo_count().unwrap(), 3, "{case}");
        assert!(p.sources().unwrap()[0].scan_error.is_none(), "{case}");
    }
}
