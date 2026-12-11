use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::NaiveDateTime;
use picturesque_core::metadata::{CaptureMetadata, CaptureTime};

use super::*;
use crate::settings::Settings;
use crate::testing::{FakeMetadata, MemFs, TestWorld};

fn taken(s: &str) -> CaptureMetadata {
    CaptureMetadata {
        captured_at: Some(CaptureTime::new(
            NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").unwrap(),
            None,
        )),
        ..Default::default()
    }
}

fn scan_all(p: &ImportPipeline) {
    p.scan_now(&HashSet::from([None]));
}

fn stages(p: &ImportPipeline) -> Vec<(String, JobStage)> {
    let mut jobs: Vec<(String, JobStage)> = p
        .jobs(JobFilter::All, 100, None, &|_| (false, [0, 0]))
        .unwrap()
        .into_iter()
        .map(|j| (j.file_name, j.stage))
        .collect();
    jobs.sort_by(|a, b| a.0.cmp(&b.0));
    jobs
}

fn failure(p: &ImportPipeline) -> String {
    let failed = p
        .jobs(JobFilter::Failed, 10, None, &|_| (false, [0, 0]))
        .unwrap();
    assert_eq!(failed.len(), 1, "{:?}", stages(p));
    failed[0].error.clone().unwrap()
}

fn eventually(what: &str, check: impl Fn() -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    while !check() {
        assert!(std::time::Instant::now() < deadline, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// `folder` opened for culling in place, holding `fs`'s files.
fn open_world(fs: MemFs, metadata: FakeMetadata, folder: &str) -> TestWorld {
    let world = TestWorld::new(fs.dir(folder), metadata);
    world
        .settings
        .save_settings(&Settings {
            open_folder: Some(folder.into()),
            ..Default::default()
        })
        .unwrap();
    world
}

#[test]
fn nothing_is_imported_with_no_folder_open() {
    let world = TestWorld::new(
        MemFs::new().file("/card/a.jpg", b"a"),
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
fn rescans_only_queue_new_or_changed_photos_and_skip_duplicates() {
    let world = in_place_world();
    let p = world.pipeline();
    p.register_open_folder().unwrap();
    scan_all(&p);
    p.run_until_idle();

    // Nothing new: nothing queued.
    scan_all(&p);
    assert_eq!(p.status().queued, 0);

    // A new photo, and a copy of one already catalogued.
    world.fs.write(Path::new("/shoot/IMG_3.JPG"), b"jpg three");
    world.fs.write(Path::new("/shoot/old/copy.JPG"), b"jpg two");
    scan_all(&p);
    assert_eq!(p.run_until_idle(), 2);
    let stages = stages(&p);
    assert!(stages.contains(&("IMG_3.JPG".into(), JobStage::Imported)));
    assert!(stages.contains(&("copy.JPG".into(), JobStage::Duplicate)));
    assert_eq!(world.catalog.photo_count().unwrap(), 3);
    let duplicate = p
        .jobs(JobFilter::Duplicate, 10, None, &|_| (false, [0, 0]))
        .unwrap();
    assert_eq!(
        duplicate[0].error.as_deref(),
        Some("copy.JPG is already catalogued")
    );
    assert!(duplicate[0].photo_id.is_some());
}

#[test]
fn resumes_photos_interrupted_by_a_stop() {
    let world = in_place_world();
    let p = world.pipeline();
    p.register_open_folder().unwrap();
    scan_all(&p);
    // The app stopped while reading the first photo.
    let job = world.pipeline.next_job().unwrap().unwrap();
    world
        .pipeline
        .set_job_stage(job.id, JobStage::Reading, None, None)
        .unwrap();

    let restarted = world.pipeline();
    restarted.resume();
    assert_eq!(restarted.run_until_idle(), 2);
    assert_eq!(world.catalog.photo_count().unwrap(), 2);
    assert!(
        world
            .pipeline
            .messages()
            .iter()
            .any(|m| m.contains("Resuming 1 photos"))
    );
}

#[test]
fn failures_are_logged_and_can_be_retried() {
    let fs = MemFs::new()
        .file("/f/bad.jpg", b"x")
        .file("/f/IMG_1.CR3", b"raw")
        .file("/f/IMG_1.JPG", b"jpg");
    let mut metadata = FakeMetadata {
        failing: vec!["/f/bad.jpg".into(), "/f/IMG_1.CR3".into()],
        ..Default::default()
    };
    metadata
        .by_path
        .insert("/f/IMG_1.JPG".into(), taken("2026-02-02 08:00:00"));
    let world = open_world(fs, metadata, "/f");
    let p = world.pipeline();
    p.register_open_folder().unwrap();
    scan_all(&p);

    // The unreadable RAW is rescued by its JPEG; the bad JPEG fails.
    assert_eq!(p.run_until_idle(), 2);
    assert!(failure(&p).contains("corrupt"));
    let failed = p
        .jobs(JobFilter::Failed, 10, None, &|_| (false, [0, 0]))
        .unwrap();
    assert_eq!(failed[0].failed_stage, Some(JobStage::Reading));
    assert!(
        world
            .pipeline
            .messages()
            .iter()
            .any(|m| m.starts_with("bad.jpg: "))
    );
    assert_eq!(world.catalog.photo_count().unwrap(), 1);
    // Unchanged in the folder: a rescan does not queue it again.
    scan_all(&p);
    assert_eq!(p.status().queued, 0);

    assert_eq!(p.retry(None).unwrap(), 1);
    assert_eq!(p.status().queued, 1);
}

#[test]
fn a_photo_changed_after_it_was_found_is_catalogued_as_it_is_now() {
    let world = open_world(
        MemFs::new().file("/f/a.jpg", b"a"),
        FakeMetadata::default(),
        "/f",
    );
    let p = world.pipeline();
    p.register_open_folder().unwrap();
    scan_all(&p);
    world.fs.write(Path::new("/f/a.jpg"), b"edited later");

    p.run_until_idle();
    assert!(failure(&p).contains("imported again"));
    assert_eq!(world.catalog.photo_count().unwrap(), 0);
    // The next scan sees the change and catalogues the new content.
    scan_all(&p);
    assert_eq!(p.run_until_idle(), 1);
    assert_eq!(world.catalog.photo_count().unwrap(), 1);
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

    world.fs.write(Path::new("/shoot/IMG_3.JPG"), b"jpg three");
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
fn a_full_catalog_disk_pauses_importing_until_space_is_freed() {
    use std::sync::atomic::Ordering;
    let world = in_place_world();
    let p = world.pipeline();
    p.register_open_folder().unwrap();
    scan_all(&p);
    world.catalog.full.store(true, Ordering::Relaxed);
    assert_eq!(p.run_until_idle(), 0);
    let status = p.status();
    assert_eq!((status.queued, status.failed), (2, 0));
    assert!(status.paused.unwrap().contains("catalog is full"));

    world.catalog.full.store(false, Ordering::Relaxed);
    assert_eq!(p.run_until_idle(), 2);
    assert_eq!(world.catalog.photo_count().unwrap(), 2);
    assert!(p.status().paused.is_none());
    assert!(
        world
            .pipeline
            .messages()
            .iter()
            .any(|m| m == "Importing resumed")
    );
}

#[test]
fn a_job_without_files_fails_instead_of_stopping_the_queue() {
    let world = in_place_world();
    let p = world.pipeline();
    p.register_open_folder().unwrap();
    let source = &p.sources().unwrap()[0];
    world
        .pipeline
        .offer_job(source.id, Path::new("/shoot/GONE.JPG"), &[])
        .unwrap();

    assert_eq!(p.run_until_idle(), 1);
    assert!(failure(&p).contains("not found"));
    // The photos still in the folder are catalogued.
    scan_all(&p);
    assert_eq!(p.run_until_idle(), 2);
}

/// A folder culled in place (ADR-0013): a darktable-style sidecar for the
/// pair, and a JPEG in a subfolder.
fn in_place_world() -> TestWorld {
    let fs = MemFs::new()
        .file("/shoot/IMG_1.CR3", b"raw one")
        .file("/shoot/IMG_1.JPG", b"jpg one")
        .file("/shoot/IMG_1.CR3.xmp", b"<xmp/>")
        .file("/shoot/sub/IMG_2.JPG", b"jpg two");
    let metadata = FakeMetadata {
        by_path: [
            ("/shoot/IMG_1.CR3", taken("2026-10-12 09:00:00")),
            ("/shoot/IMG_1.JPG", taken("2026-10-12 09:00:00")),
            ("/shoot/sub/IMG_2.JPG", taken("2026-10-13 10:00:00")),
        ]
        .into_iter()
        .map(|(p, m)| (PathBuf::from(p), m))
        .collect(),
        failing: Vec::new(),
    };
    let world = TestWorld::new(fs, metadata);
    world.sidecars.0.lock().unwrap().insert(
        "/shoot/IMG_1.CR3.xmp".into(),
        picturesque_core::decision::Decision {
            flag: picturesque_core::decision::Flag::Reject,
            rating: picturesque_core::decision::Rating::new(2).unwrap(),
        },
    );
    world
        .settings
        .save_settings(&Settings {
            open_folder: Some("/shoot".into()),
            ..Default::default()
        })
        .unwrap();
    world
}

fn asset_paths(world: &TestWorld) -> Vec<String> {
    let mut paths: Vec<String> = world
        .catalog
        .all_photos()
        .unwrap()
        .iter()
        // Library paths read the same on every platform.
        .flat_map(|p| {
            p.assets.iter().map(|a| {
                a.path
                    .iter()
                    .map(|c| c.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/")
            })
        })
        .collect();
    paths.sort();
    paths
}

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
    // The decision in the existing sidecar was read.
    let id = world.catalog.all_photos().unwrap()[0].id;
    assert_eq!(
        world.catalog.decision(id).unwrap().flag,
        picturesque_core::decision::Flag::Reject
    );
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
        .file("/card/IMG_1.JPG", b"jpg one")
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
    world
        .fs
        .write(Path::new("/shoot/sub/IMG_2.JPG"), b"jpg two");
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
    world
        .fs
        .write(Path::new("/shoot/sub_copy/IMG_2.JPG"), b"jpg two");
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
