//! Cataloguing a folder in place with every real adapter: std file
//! system, SQLite catalog, EXIF reader, XMP sidecars and file watching.

mod support;

use std::path::Path;
use std::sync::Arc;

use exif::Tag;
use picturesque_app::api::{Api, AppContext};
use picturesque_app::ports::catalog::PhotoCatalog;
use picturesque_app::ports::events::NoEvents;
use picturesque_app::ports::pipeline::{JobStage, PipelineStore};
use picturesque_app::ports::settings::SettingsStore;
use picturesque_app::ports::watcher::{FolderWatcher, NoWatcher};
use picturesque_app::settings::Settings;
use picturesque_infra::catalog::SqliteCatalog;
use picturesque_infra::fs::StdFileSystem;
use picturesque_infra::images::VipsDecoder;
use picturesque_infra::metadata::ExifMetadataReader;
use picturesque_infra::watcher::NotifyWatcher;
use serde_json::{Value, json};
use support::{ExifValue::*, write_jpeg};

fn api(catalog: &Arc<SqliteCatalog>, cache: &Path) -> Api {
    api_with(catalog, cache, Arc::new(NoWatcher))
}

fn api_with(catalog: &Arc<SqliteCatalog>, cache: &Path, watcher: Arc<dyn FolderWatcher>) -> Api {
    Api::new(AppContext {
        pipeline_store: catalog.clone(),
        watcher,
        settings_store: catalog.clone(),
        catalog: catalog.clone(),
        fs: Arc::new(StdFileSystem),
        metadata: Arc::new(ExifMetadataReader),
        events: Arc::new(NoEvents),
        decoder: Arc::new(VipsDecoder),
        sidecars: Arc::new(picturesque_infra::xmp::XmpSidecars),
        pixels: Arc::new(picturesque_infra::images::VipsPixels),
        analyzers: Vec::new(),
        cache_dir: cache.to_path_buf(),
    })
    .unwrap()
}

fn call(api: &Api, command: &str, args: Value) -> Value {
    api.call(command, args)
        .unwrap_or_else(|e| panic!("{command}: {e:?}"))
}

/// Opens `folder` for culling in place, as a folder session does.
fn open(catalog: &SqliteCatalog, folder: &Path) {
    catalog
        .save_settings(&Settings {
            library_root: Some(folder.to_path_buf()),
            open_folder: Some(folder.to_path_buf()),
            ..Default::default()
        })
        .unwrap();
}

fn photo(path: &Path, time: &'static str) {
    write_jpeg(
        path,
        16,
        12,
        &[
            (Tag::Make, Text("Canon")),
            (Tag::DateTimeOriginal, Text(time)),
        ],
    );
}

#[test]
fn catalogues_photo_by_photo_and_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let card = dir.path().join("card").join("DCIM");
    std::fs::create_dir_all(&card).unwrap();
    photo(&card.join("IMG_0001.JPG"), "2026:10:12 09:00:00");
    photo(&card.join("IMG_0002.JPG"), "2026:10:12 09:05:00");
    let db = dir.path().join("catalog.sqlite");
    let cache = dir.path().join("cache");

    {
        let catalog = Arc::new(SqliteCatalog::open(&db).unwrap());
        open(&catalog, card.parent().unwrap());
        let api = api(&catalog, &cache);
        let source = call(
            &api,
            "add_import_source",
            json!({ "path": card.parent().unwrap() }),
        );
        assert_eq!(source["watch"], true);
        assert_eq!(api.run_imports(), 2);
        assert_eq!(catalog.photo_count().unwrap(), 2);

        let jobs = call(&api, "pipeline_jobs", json!({ "filter": "imported" }));
        assert_eq!(jobs.as_array().unwrap().len(), 2);
        assert_eq!(jobs[0]["stage"], "imported");
        assert!(jobs[0]["photo_id"].is_i64());
        assert_eq!(jobs[0]["analysis"], json!([0, 0]));
        assert_eq!(jobs[0]["failed_stage"], Value::Null);
        let status = call(&api, "pipeline_status", Value::Null);
        assert_eq!(
            (status["imported"].clone(), status["queued"].clone()),
            (json!(2), json!(0))
        );
        let log = call(&api, "pipeline_log", json!({ "min_level": "info" }));
        let messages: Vec<&str> = log
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["message"].as_str().unwrap())
            .collect();
        assert!(
            messages.contains(&"IMG_0002.JPG: catalogued in place"),
            "{messages:?}"
        );

        // A new photo arrives, and the app stops while reading it.
        photo(&card.join("IMG_0003.JPG"), "2026:10:13 10:00:00");
        let job = catalog
            .offer_job(
                source["id"].as_i64().unwrap(),
                &card.join("IMG_0003.JPG"),
                &[],
            )
            .unwrap()
            .unwrap();
        catalog
            .set_job_stage(job, JobStage::Reading, None, None)
            .unwrap();
    }

    // Restart: sources, catalog and queue are all still there.
    let catalog = Arc::new(SqliteCatalog::open(&db).unwrap());
    let sources = PipelineStore::sources(catalog.as_ref()).unwrap();
    assert_eq!(sources.len(), 1);
    let api = api(&catalog, &cache);
    let listed = call(&api, "list_import_sources", Value::Null);
    assert_eq!(
        listed[0]["path"],
        card.parent().unwrap().display().to_string()
    );
    assert_eq!(catalog.photo_count().unwrap(), 2);
    // The photo left in progress by the stop is resumed.
    assert_eq!(api.run_imports(), 1);
    assert_eq!(catalog.photo_count().unwrap(), 3);
    let log = call(&api, "pipeline_log", Value::Null);
    assert!(log.to_string().contains("Resuming 1 photos"), "{log}");

    // Errors are invalid arguments: only the open folder is a source.
    let err = api
        .call("add_import_source", json!({ "path": dir.path() }))
        .unwrap_err();
    assert_eq!(
        err.code,
        picturesque_app::api::ApiErrorCode::InvalidArguments
    );
}

fn eventually(what: &str, check: impl Fn() -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !check() {
        assert!(std::time::Instant::now() < deadline, "timed out: {what}");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[test]
fn a_photo_dropped_into_a_watched_folder_is_catalogued() {
    let dir = tempfile::tempdir().unwrap();
    let card = dir.path().join("Inbox");
    std::fs::create_dir_all(&card).unwrap();
    photo(&card.join("IMG_0001.JPG"), "2026:10:12 09:00:00");
    let catalog = Arc::new(SqliteCatalog::open(&dir.path().join("catalog.sqlite")).unwrap());
    open(&catalog, &card);
    let api = api_with(
        &catalog,
        &dir.path().join("cache"),
        Arc::new(NotifyWatcher::new()),
    );
    call(&api, "add_import_source", json!({ "path": card }));
    api.start_background_work();
    eventually("the folder is imported", || {
        catalog.photo_count().unwrap() == 1
    });

    // A new photo in a subfolder, written in two steps like a slow copy.
    std::fs::create_dir_all(card.join("2026-10-13")).unwrap();
    let staged = dir.path().join("staged.jpg");
    photo(&staged, "2026:10:13 10:00:00");
    let bytes = std::fs::read(&staged).unwrap();
    let target = card.join("2026-10-13/IMG_0002.JPG");
    std::fs::write(&target, &bytes[..bytes.len() / 2]).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(300));
    std::fs::write(&target, &bytes).unwrap();
    eventually("the new photo is catalogued", || {
        catalog.photo_count().unwrap() == 2
    });
    api.wait_for_thumbnails();
}

#[test]
fn a_failed_job_remembers_where_it_failed() {
    let catalog = SqliteCatalog::open_in_memory().unwrap();
    let source = catalog.add_source(Path::new("/card"), true).unwrap();
    let id = catalog
        .offer_job(source.id, Path::new("/card/a.jpg"), &[])
        .unwrap()
        .unwrap();
    catalog
        .set_job_stage(id, JobStage::Copying, None, None)
        .unwrap();
    catalog
        .set_job_stage(id, JobStage::Failed, None, Some("disk full"))
        .unwrap();
    let job = catalog.job(id).unwrap().unwrap();
    assert_eq!(
        (job.stage, job.failed_stage),
        (JobStage::Failed, Some(JobStage::Copying))
    );
    assert_eq!(job.error.as_deref(), Some("disk full"));
    // Retrying clears it.
    catalog.retry_failed(None).unwrap();
    catalog
        .set_job_stage(id, JobStage::Reading, None, None)
        .unwrap();
    assert_eq!(catalog.job(id).unwrap().unwrap().failed_stage, None);
}

fn lisbon_photo(path: &Path, time: &'static str) {
    write_jpeg(
        path,
        16,
        12,
        &[
            (Tag::Make, Text("Canon")),
            (Tag::Model, Text("Canon EOS R5")),
            (Tag::DateTimeOriginal, Text(time)),
            (Tag::GPSLatitudeRef, Text("N")),
            (
                Tag::GPSLatitude,
                Rationals(vec![(38, 1), (43, 1), (2028, 100)]),
            ),
            (Tag::GPSLongitudeRef, Text("W")),
            (
                Tag::GPSLongitude,
                Rationals(vec![(9, 1), (8, 1), (2148, 100)]),
            ),
        ],
    );
}

#[test]
fn catalogues_real_files_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("card");
    std::fs::create_dir_all(&src).unwrap();
    lisbon_photo(&src.join("IMG_1.JPG"), "2026:10:12 14:30:05");
    lisbon_photo(&src.join("IMG_2.JPG"), "2026:10:12 14:31:00");
    std::fs::write(src.join("IMG_2.xmp"), "<x:xmpmeta/>").unwrap();
    let before: Vec<_> = std::fs::read_dir(&src)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    let catalog = Arc::new(SqliteCatalog::open(&dir.path().join("catalog.sqlite")).unwrap());
    open(&catalog, &src);
    let api = api(&catalog, &dir.path().join("cache"));
    call(&api, "add_import_source", json!({ "path": src }));
    assert_eq!(api.run_imports(), 2);
    assert_eq!(catalog.photo_count().unwrap(), 2);
    // Nothing was written to the folder.
    let after: Vec<_> = std::fs::read_dir(&src)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(after, before);

    // Thumbnails are rendered from the files in place and cached.
    let thumb = api
        .image_path(1, picturesque_app::thumbnails::ImageSize::Grid, None)
        .unwrap();
    assert_eq!(image::image_dimensions(&thumb).unwrap(), (16, 12));
    let jobs = call(&api, "pipeline_jobs", Value::Null);
    assert!(
        jobs.as_array()
            .unwrap()
            .iter()
            .all(|j| j["thumbnail"] == true),
        "{jobs}"
    );

    // Copies of the same photos in a subfolder are only duplicates.
    let copy = src.join("backup");
    std::fs::create_dir_all(&copy).unwrap();
    for name in ["IMG_1.JPG", "IMG_2.JPG"] {
        std::fs::copy(src.join(name), copy.join(name)).unwrap();
    }
    assert_eq!(api.run_imports(), 2);
    let status = call(&api, "pipeline_status", Value::Null);
    assert_eq!(
        (status["imported"].clone(), status["duplicates"].clone()),
        (json!(2), json!(2))
    );
}

#[test]
fn decisions_in_sidecars_are_read_on_import() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    lisbon_photo(&src.join("IMG_7.JPG"), "2026:05:05 10:00:00");
    std::fs::write(
        src.join("IMG_7.JPG.xmp"),
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:darktable="http://darktable.sf.net/"
 xmp:Rating="2" darktable:xmp_version="5"/></rdf:RDF></x:xmpmeta>"#,
    )
    .unwrap();
    lisbon_photo(&src.join("IMG_8.JPG"), "2026:05:05 10:00:01");
    let catalog = Arc::new(SqliteCatalog::open_in_memory().unwrap());
    open(&catalog, &src);
    let api = api(&catalog, &dir.path().join("cache"));
    call(&api, "add_import_source", json!({ "path": src }));
    assert_eq!(api.run_imports(), 2);

    // The darktable rating came in with the photo.
    let page = call(&api, "query_photos", json!({ "sort": "captured_asc" }));
    assert_eq!(page["photos"][0]["rating"], 2);
    assert_eq!(page["photos"][1]["rating"], 0);
}
