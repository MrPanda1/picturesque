//! Files that look settled but are not ready (SRD §9.2): still open for
//! writing, or a JPEG without its end; and a scan racing an operation.

use picturesque_core::hash::ContentHash;

use super::*;
use crate::ports::journal::{FileAction, FileState, FileStep, NewOperation, OperationKind};

#[test]
fn a_file_still_open_for_writing_is_not_offered() {
    // (locked by another program, still being written, queued)
    let cases = [(false, false, 1), (true, false, 0), (false, true, 0)];
    for (locked, writing, expected) in cases {
        let world = open_world(
            MemFs::new().file("/review/IMG_1.JPG", b"\xFF\xD8one\xFF\xD9"),
            FakeMetadata::default(),
            "/review",
        );
        world.fs.set_locked("/review/IMG_1.JPG", locked);
        world.fs.set_writing("/review/IMG_1.JPG", writing);
        let p = world.pipeline();
        p.register_open_folder().unwrap();
        scan_all(&p);
        assert_eq!(p.status().queued, expected, "{locked} {writing}");
        // Once the writer lets go, the next look offers it.
        world.fs.set_locked("/review/IMG_1.JPG", false);
        world.fs.set_writing("/review/IMG_1.JPG", false);
        scan_all(&p);
        assert_eq!(p.status().queued, 1, "{locked} {writing}");
    }
}

#[test]
fn a_jpeg_without_its_end_waits_then_fails_as_incomplete() {
    let world = open_world(
        MemFs::new()
            .file("/review/IMG_1.JPG", b"\xFF\xD8cut sh")
            .file("/review/IMG_2.CR3", b"raw, no markers"),
        FakeMetadata::default(),
        "/review",
    );
    let p = world.pipeline();
    p.register_open_folder().unwrap();
    // The RAW is taken as it is; the cut JPEG waits a few looks.
    for (look, queued) in [(1, 1), (2, 1), (3, 2)] {
        scan_all(&p);
        assert_eq!(p.status().queued, queued, "look {look}");
    }
    p.run_until_idle();
    assert_eq!(asset_paths(&world), ["IMG_2.CR3"]);
    assert_eq!(
        failure(&p),
        "the JPEG is incomplete; copy IMG_1.JPG into the folder again"
    );
    // Copied again whole, it is catalogued.
    world
        .fs
        .write(Path::new("/review/IMG_1.JPG"), b"\xFF\xD8cut short\xFF\xD9");
    scan_all(&p);
    p.run_until_idle();
    assert_eq!(asset_paths(&world), ["IMG_1.JPG", "IMG_2.CR3"]);
}

#[test]
fn a_photo_rewritten_after_it_was_catalogued_is_catalogued_as_it_is_now() {
    let world = in_place_world();
    let p = world.pipeline();
    p.register_open_folder().unwrap();
    scan_all(&p);
    p.run_until_idle();
    let path = Path::new("/shoot/sub/IMG_2.JPG");
    world.fs.write(path, b"\xFF\xD8edited\xFF\xD9");
    scan_all(&p);
    p.run_until_idle();
    let photos = world.catalog.all_photos().unwrap();
    let photo = photos
        .iter()
        .find(|p| p.assets.primary().path == Path::new("sub/IMG_2.JPG"))
        .unwrap();
    assert_eq!(
        photo.assets.primary().hash,
        world.fs.hash_file(path).unwrap().0
    );
    assert_eq!(photos.len(), 2);
    assert_eq!(p.status().failed, 0);
}

#[test]
fn a_scan_keeps_a_photo_an_operation_started_moving_meanwhile() {
    let world = in_place_world();
    let p = world.pipeline();
    p.register_open_folder().unwrap();
    scan_all(&p);
    p.run_until_idle();
    let before = asset_paths(&world);
    // After the scan read the journal, a reject starts and moves the file.
    let (fs, journal) = (Arc::clone(&world.fs), Arc::clone(&world.catalog));
    world.fs.on_next_list(move || {
        let src = PathBuf::from("/shoot/sub/IMG_2.JPG");
        journal
            .begin(&NewOperation {
                kind: OperationKind::Reject,
                undoes: None,
                photo_id: None,
                photo_name: "IMG_2.JPG".into(),
                copies: None,
                batch: None,
                files: vec![FileStep {
                    seq: 0,
                    action: FileAction::Move,
                    src: src.clone(),
                    temp: None,
                    dst: Some("/reject/IMG_2.JPG".into()),
                    hash: ContentHash::from_bytes([0; 32]),
                    size: 7,
                    state: FileState::Planned,
                }],
            })
            .unwrap();
        fs.delete(&src);
    });
    scan_all(&p);
    assert_eq!(asset_paths(&world), before);
}
