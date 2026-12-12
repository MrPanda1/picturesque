use super::*;

#[test]
fn in_place_catalogs_photos_where_they_are() {
    let world = in_place_world();
    let p = world.pipeline();
    p.register_open_folder().unwrap();
    scan_all(&p);

    assert_eq!(p.run_until_idle(), 2);

    assert_eq!(
        asset_paths(&world),
        ["IMG_1.CR3", "IMG_1.CR3.xmp", "IMG_1.JPG", "sub/IMG_2.JPG"]
    );
    // Nothing was copied.
    assert!(!world.fs.exists(Path::new("/shoot/2026")));
    assert!(
        world
            .pipeline
            .messages()
            .iter()
            .any(|m| m == "IMG_1.CR3: catalogued in place")
    );
}

#[test]
fn in_place_writing_a_sidecar_does_not_import_the_photo_again() {
    let world = in_place_world();
    let p = world.pipeline();
    p.register_open_folder().unwrap();
    scan_all(&p);
    p.run_until_idle();

    world
        .fs
        .write(Path::new("/shoot/sub/IMG_2.JPG.xmp"), b"<xmp/>");
    scan_all(&p);

    assert_eq!(p.status().queued, 0);
}

#[test]
fn in_place_works_in_a_read_only_folder() {
    let fs = MemFs::new()
        .file("/card/IMG_1.JPG", b"\xFF\xD8jpg one\xFF\xD9")
        .read_only("/card");
    let world = TestWorld::new(fs, FakeMetadata::default());
    world
        .settings
        .save_settings(&Settings {
            open_folder: Some("/card".into()),
            ..Default::default()
        })
        .unwrap();
    let p = world.pipeline();
    p.register_open_folder().unwrap();
    scan_all(&p);

    assert_eq!(p.run_until_idle(), 1);
    assert!(p.status().paused.is_none());
}

#[test]
fn in_place_a_photo_moved_out_of_the_folder_leaves_the_catalog() {
    let world = in_place_world();
    let p = world.pipeline();
    p.register_open_folder().unwrap();
    scan_all(&p);
    p.run_until_idle();

    world
        .fs
        .remove_file(Path::new("/shoot/sub/IMG_2.JPG"))
        .unwrap();
    scan_all(&p);

    assert_eq!(
        asset_paths(&world),
        ["IMG_1.CR3", "IMG_1.CR3.xmp", "IMG_1.JPG"]
    );
    // Only the catalog changed: the other photo's files are all there.
    assert!(world.fs.exists(Path::new("/shoot/IMG_1.CR3")));
    assert!(world.fs.exists(Path::new("/shoot/IMG_1.JPG")));
}

#[test]
fn in_place_a_photo_moved_back_unchanged_is_catalogued_again() {
    let world = in_place_world();
    let p = world.pipeline();
    p.register_open_folder().unwrap();
    scan_all(&p);
    p.run_until_idle();

    world
        .fs
        .remove_file(Path::new("/shoot/sub/IMG_2.JPG"))
        .unwrap();
    scan_all(&p);
    world.fs.write(
        Path::new("/shoot/sub/IMG_2.JPG"),
        b"\xFF\xD8jpg two\xFF\xD9",
    );
    scan_all(&p);
    p.run_until_idle();

    assert_eq!(
        asset_paths(&world),
        ["IMG_1.CR3", "IMG_1.CR3.xmp", "IMG_1.JPG", "sub/IMG_2.JPG"]
    );
}

#[test]
fn in_place_photos_in_an_unreadable_folder_stay() {
    let world = in_place_world();
    let p = world.pipeline();
    p.register_open_folder().unwrap();
    scan_all(&p);
    p.run_until_idle();

    world.fs.set_unreadable("/shoot/sub");
    world
        .fs
        .remove_file(Path::new("/shoot/sub/IMG_2.JPG"))
        .unwrap();
    scan_all(&p);

    assert_eq!(asset_paths(&world).len(), 4);
}

#[test]
fn a_duplicate_is_catalogued_once_its_original_leaves() {
    let world = in_place_world();
    world.fs.write(
        Path::new("/shoot/sub_copy/IMG_2.JPG"),
        b"\xFF\xD8jpg two\xFF\xD9",
    );
    let p = world.pipeline();
    p.register_open_folder().unwrap();
    scan_all(&p);
    p.run_until_idle();
    assert!(stages(&p).contains(&("IMG_2.JPG".into(), JobStage::Duplicate)));

    world
        .fs
        .remove_file(Path::new("/shoot/sub/IMG_2.JPG"))
        .unwrap();
    scan_all(&p);
    p.run_until_idle();

    assert_eq!(
        asset_paths(&world),
        [
            "IMG_1.CR3",
            "IMG_1.CR3.xmp",
            "IMG_1.JPG",
            "sub_copy/IMG_2.JPG"
        ]
    );
}

#[test]
fn in_place_a_new_arrival_keeps_the_ids_of_the_photos_there() {
    let world = in_place_world();
    let p = world.pipeline();
    p.register_open_folder().unwrap();
    scan_all(&p);
    p.run_until_idle();
    let ids = |world: &TestWorld| {
        let mut ids: Vec<(String, i64)> = world
            .catalog
            .all_photos()
            .unwrap()
            .iter()
            .map(|photo| {
                let path = photo.assets.primary().path.to_string_lossy().into_owned();
                (path, photo.id.0)
            })
            .collect();
        ids.sort();
        ids
    };
    let before = ids(&world);

    // Taken before the others, so it sorts first oldest first.
    world
        .fs
        .write(Path::new("/shoot/IMG_0.JPG"), b"\xFF\xD8jpg zero\xFF\xD9");
    scan_all(&p);
    assert_eq!(p.run_until_idle(), 1);

    let after = ids(&world);
    assert_eq!(after.len(), before.len() + 1);
    for photo in &before {
        assert!(after.contains(photo), "{photo:?} changed: {after:?}");
    }
}
