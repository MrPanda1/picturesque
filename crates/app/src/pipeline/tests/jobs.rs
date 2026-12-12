use super::*;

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
    world
        .fs
        .write(Path::new("/shoot/IMG_3.JPG"), b"\xFF\xD8jpg three\xFF\xD9");
    world
        .fs
        .write(Path::new("/shoot/old/copy.JPG"), b"\xFF\xD8jpg two\xFF\xD9");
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
        .file("/f/bad.jpg", b"\xFF\xD8x\xFF\xD9")
        .file("/f/IMG_1.CR3", b"raw")
        .file("/f/IMG_1.JPG", b"\xFF\xD8jpg\xFF\xD9");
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
        MemFs::new().file("/f/a.jpg", b"\xFF\xD8a\xFF\xD9"),
        FakeMetadata::default(),
        "/f",
    );
    let p = world.pipeline();
    p.register_open_folder().unwrap();
    scan_all(&p);
    world
        .fs
        .write(Path::new("/f/a.jpg"), b"\xFF\xD8edited later\xFF\xD9");

    p.run_until_idle();
    assert!(failure(&p).contains("imported again"));
    assert_eq!(world.catalog.photo_count().unwrap(), 0);
    // The next scan sees the change and catalogues the new content.
    scan_all(&p);
    assert_eq!(p.run_until_idle(), 1);
    assert_eq!(world.catalog.photo_count().unwrap(), 1);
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
