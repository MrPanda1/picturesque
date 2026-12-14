//! Photos arriving while they are written (SRD §9.2), and photos an open
//! Print, Reject or Undo is moving.

use std::time::Instant;

use picturesque_core::hash::ContentHash;

use super::*;
use crate::ports::journal::{
    FileAction, FileState, FileStep, NewOperation, OperationJournal, OperationKind, OperationState,
};

const DELAY: Duration = Duration::from_millis(300);

/// A pipeline over `world` whose photos must settle for [`DELAY`].
fn settling(world: &TestWorld) -> Arc<ImportPipeline> {
    let p = world.pipeline_settling(DELAY);
    p.register_open_folder().unwrap();
    p
}

fn queued(p: &ImportPipeline) -> usize {
    p.status().queued
}

#[test]
fn a_photo_is_offered_once_it_stops_changing() {
    let world = open_world(
        MemFs::new().dir("/review"),
        FakeMetadata::default(),
        "/review",
    );
    let p = settling(&world);
    let path = Path::new("/review/IMG_1.JPG");
    // (bytes written before the scan, or none; wait before the scan; queued after)
    let steps: &[(Option<&[u8]>, Duration, usize)] = &[
        (Some(b"\xFF\xD8jp\xFF\xD9"), Duration::ZERO, 0), // new
        (Some(b"\xFF\xD8jpg o\xFF\xD9"), DELAY / 2, 0),   // growing
        (Some(b"\xFF\xD8jpg one\xFF\xD9"), DELAY / 2, 0), // still growing
        (None, DELAY / 2, 0),                             // unchanged, not for long enough
        (None, DELAY, 1),                                 // settled
        (None, Duration::ZERO, 1),                        // offered once
    ];
    for (i, &(bytes, wait, expected)) in steps.iter().enumerate() {
        if let Some(bytes) = bytes {
            world.fs.write(path, bytes);
        }
        std::thread::sleep(wait);
        scan_all(&p);
        assert_eq!(queued(&p), expected, "step {i}");
    }
    assert_eq!(p.run_until_idle(), 1);
    assert_eq!(asset_paths(&world), ["IMG_1.JPG"]);
}

#[test]
fn a_photo_that_keeps_changing_is_never_offered() {
    let world = open_world(
        MemFs::new().dir("/review"),
        FakeMetadata::default(),
        "/review",
    );
    let p = settling(&world);
    let start = Instant::now();
    let mut bytes = b"jpg".to_vec();
    while start.elapsed() < 3 * DELAY {
        bytes.push(b'+');
        world.fs.write(Path::new("/review/IMG_1.JPG"), &bytes);
        scan_all(&p);
        assert_eq!(queued(&p), 0, "after {:?}", start.elapsed());
        std::thread::sleep(DELAY / 4);
    }
}

#[test]
fn a_settling_photo_is_offered_without_another_change() {
    let world = open_world(
        MemFs::new().file("/review/IMG_1.JPG", b"\xFF\xD8jpg one\xFF\xD9"),
        FakeMetadata::default(),
        "/review",
    );
    let p = settling(&world);
    // The scan on start finds it still settling; nothing reports a change
    // after that.
    p.start();
    eventually("the photo is catalogued", || {
        world.catalog.photo_count().unwrap() == 1
    });
    p.stop();
}

#[test]
fn a_settled_corrupt_jpeg_fails_once() {
    let metadata = FakeMetadata {
        failing: vec![PathBuf::from("/review/IMG_1.JPG")],
        ..Default::default()
    };
    let world = open_world(
        MemFs::new().file("/review/IMG_1.JPG", b"\xFF\xD8not a jpeg\xFF\xD9"),
        metadata,
        "/review",
    );
    let p = world.pipeline();
    p.register_open_folder().unwrap();
    for _ in 0..3 {
        scan_all(&p);
        p.run_until_idle();
    }
    assert_eq!(failure(&p), "Cannot read IMG_1.JPG: corrupt file");
    let reported = world
        .pipeline
        .messages()
        .iter()
        .filter(|m| m.contains("corrupt file"))
        .count();
    assert_eq!(reported, 1);
}

/// A reject of the pair `/shoot/IMG_1`, its RAW moved and its JPEG not yet.
fn reject_halfway(world: &TestWorld) -> i64 {
    let step = |seq: u32, name: &str, state| FileStep {
        seq,
        action: FileAction::Move,
        src: PathBuf::from(format!("/shoot/{name}")),
        temp: Some(PathBuf::from(format!("/reject/{name}.picturesque-partial"))),
        dst: Some(PathBuf::from(format!("/reject/{name}"))),
        hash: ContentHash::from_bytes([0; 32]),
        size: 7,
        state,
    };
    let op = world
        .catalog
        .begin(&NewOperation {
            kind: OperationKind::Reject,
            undoes: None,
            photo_id: None,
            photo_name: "IMG_1.CR3".into(),
            copies: None,
            batch: None,
            files: vec![
                step(0, "IMG_1.CR3", FileState::Planned),
                step(1, "IMG_1.JPG", FileState::Planned),
            ],
        })
        .unwrap();
    world.catalog.set_file(op, 0, FileState::Done).unwrap();
    world.fs.write(Path::new("/reject/IMG_1.CR3"), b"raw one");
    world.fs.remove_file(Path::new("/shoot/IMG_1.CR3")).unwrap();
    op
}

#[test]
fn a_scan_leaves_the_files_of_an_open_operation_alone() {
    let world = in_place_world();
    let p = world.pipeline();
    p.register_open_folder().unwrap();
    scan_all(&p);
    p.run_until_idle();
    let before = asset_paths(&world);

    let op = reject_halfway(&world);
    scan_all(&p);
    p.run_until_idle();
    // Neither dropped nor catalogued again as a lone JPEG.
    assert_eq!(asset_paths(&world), before);

    // Once the operation is closed, the folder is taken as it is.
    world
        .catalog
        .set_state(op, OperationState::Attention, None)
        .unwrap();
    scan_all(&p);
    assert_eq!(asset_paths(&world), before, "attention is still open");
    world
        .catalog
        .set_state(op, OperationState::Failed, None)
        .unwrap();
    scan_all(&p);
    p.run_until_idle();
    assert_eq!(asset_paths(&world), ["IMG_1.JPG", "sub/IMG_2.JPG"]);
}
