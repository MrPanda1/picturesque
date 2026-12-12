//! Reject and Undo on the real file system and SQLite catalog.

mod support;

use std::path::Path;
use std::sync::Arc;

use exif::Tag;
use picturesque_app::api::{Api, AppContext};
use picturesque_app::ports::events::NoEvents;
use picturesque_app::ports::journal::{OperationJournal, OperationState};
use picturesque_app::ports::settings::SettingsStore;
use picturesque_app::ports::watcher::NoWatcher;
use picturesque_app::settings::Settings;
use picturesque_infra::catalog::SqliteCatalog;
use picturesque_infra::fs::StdFileSystem;
use picturesque_infra::images::{VipsDecoder, VipsPixels};
use picturesque_infra::metadata::ExifMetadataReader;
use serde_json::{Value, json};
use support::{ExifValue::*, write_jpeg};

fn api(session: &Arc<SqliteCatalog>, home: &Arc<SqliteCatalog>, cache: &Path) -> Api {
    Api::new(AppContext {
        pipeline_store: session.clone(),
        journal: home.clone(),
        watcher: Arc::new(NoWatcher),
        settings_store: home.clone(),
        catalog: session.clone(),
        fs: Arc::new(StdFileSystem),
        metadata: Arc::new(ExifMetadataReader),
        events: Arc::new(NoEvents),
        decoder: Arc::new(VipsDecoder),
        pixels: Arc::new(VipsPixels),
        analyzers: Vec::new(),
        cache_dir: cache.to_path_buf(),
    })
    .unwrap()
}

fn photo_ids(api: &Api) -> Vec<i64> {
    api.call("query_photos", json!({})).unwrap()["photos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_i64().unwrap())
        .collect()
}

#[test]
fn rejects_a_photo_and_undoes_it() {
    let dir = tempfile::tempdir().unwrap();
    let (review, reject) = (dir.path().join("Review"), dir.path().join("Reject"));
    std::fs::create_dir_all(&reject).unwrap();
    std::fs::create_dir_all(&review).unwrap();
    let jpeg = review.join("IMG_0001.JPG");
    write_jpeg(
        &jpeg,
        16,
        12,
        &[(Tag::DateTimeOriginal, Text("2026:10:12 09:00:00"))],
    );
    let original = std::fs::read(&jpeg).unwrap();
    // A file of the same name is already in Reject.
    std::fs::write(reject.join("IMG_0001.JPG"), b"earlier reject").unwrap();
    let home = Arc::new(SqliteCatalog::open(&dir.path().join("catalog.sqlite")).unwrap());
    let session = Arc::new(SqliteCatalog::open(&dir.path().join("session.sqlite")).unwrap());
    home.save_settings(&Settings {
        open_folder: Some(review.clone()),
        reject_folder: Some(reject.clone()),
        ..Default::default()
    })
    .unwrap();
    let api = api(&session, &home, &dir.path().join("cache"));
    api.run_imports();
    let [id] = photo_ids(&api)[..] else {
        panic!("one photo")
    };

    let result = api.call("reject_photo", json!({ "photo_id": id })).unwrap();

    assert_eq!(result["file_name"], "IMG_0001 (2).JPG");
    assert!(!jpeg.exists());
    assert_eq!(
        std::fs::read(reject.join("IMG_0001 (2).JPG")).unwrap(),
        original
    );
    assert_eq!(
        std::fs::read(reject.join("IMG_0001.JPG")).unwrap(),
        b"earlier reject"
    );
    assert!(photo_ids(&api).is_empty());
    let op = home
        .operation(result["operation"].as_i64().unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(op.state, OperationState::Committed);

    let undone = api.call("undo_last", Value::Null).unwrap();

    assert_eq!(undone["restored"], jpeg.display().to_string());
    assert_eq!(std::fs::read(&jpeg).unwrap(), original);
    assert!(!reject.join("IMG_0001 (2).JPG").exists());
    assert_eq!(photo_ids(&api), [undone["photo_id"].as_i64().unwrap()]);
    assert_eq!(
        home.operation(op.id).unwrap().unwrap().state,
        OperationState::Undone
    );
    assert_eq!(api.call("undo_last", Value::Null).unwrap(), Value::Null);
    // Nothing else was left behind.
    let names = |d: &Path| -> Vec<String> {
        let mut n: Vec<String> = std::fs::read_dir(d)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        n.sort();
        n
    };
    assert_eq!(names(&review), ["IMG_0001.JPG"]);
    assert_eq!(names(&reject), ["IMG_0001.JPG"]);
}
