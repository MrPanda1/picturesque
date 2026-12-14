//! Print, Reject and Undo on the real file system and SQLite catalog.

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
        settle: picturesque_app::pipeline::SETTLE,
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

#[test]
fn prints_a_photo_and_undoes_it() {
    let dir = tempfile::tempdir().unwrap();
    let folder = |name: &str| {
        let p = dir.path().join(name);
        std::fs::create_dir_all(&p).unwrap();
        p
    };
    let (review, print, completed, staging) = (
        folder("Review"),
        folder("Print"),
        folder("Completed"),
        folder("Staging"),
    );
    let jpeg = review.join("IMG_0002.jpg");
    write_jpeg(
        &jpeg,
        16,
        12,
        &[(Tag::DateTimeOriginal, Text("2026:10:12 09:00:00"))],
    );
    let original = std::fs::read(&jpeg).unwrap();
    std::fs::write(print.join("IMG_0002_001.jpg"), b"printed yesterday").unwrap();
    let home = Arc::new(SqliteCatalog::open(&dir.path().join("catalog.sqlite")).unwrap());
    let session = Arc::new(SqliteCatalog::open(&dir.path().join("session.sqlite")).unwrap());
    home.save_settings(&Settings {
        open_folder: Some(review.clone()),
        print_folder: Some(print.clone()),
        completed_folder: Some(completed.clone()),
        staging_folder: Some(staging.clone()),
        ..Default::default()
    })
    .unwrap();
    let api = api(&session, &home, &dir.path().join("cache"));
    api.run_imports();
    let [id] = photo_ids(&api)[..] else {
        panic!("one photo")
    };

    let result = api
        .call("print_photo", json!({ "photo_id": id, "copies": 2 }))
        .unwrap();

    assert_eq!(
        result["file_names"],
        json!(["IMG_0002_002.jpg", "IMG_0002_003.jpg"])
    );
    for name in ["IMG_0002_002.jpg", "IMG_0002_003.jpg"] {
        assert_eq!(std::fs::read(print.join(name)).unwrap(), original);
    }
    assert_eq!(
        std::fs::read(completed.join("IMG_0002.jpg")).unwrap(),
        original
    );
    assert!(!jpeg.exists());
    assert_eq!(std::fs::read_dir(&staging).unwrap().count(), 0);
    assert!(photo_ids(&api).is_empty());

    let undone = api.call("undo_last", Value::Null).unwrap();

    assert_eq!(undone["kind"], "print");
    assert_eq!(undone["consumed"], json!([]));
    assert_eq!(std::fs::read(&jpeg).unwrap(), original);
    assert_eq!(std::fs::read_dir(&completed).unwrap().count(), 0);
    let left: Vec<_> = std::fs::read_dir(&print)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, ["IMG_0002_001.jpg"]);
    assert_eq!(photo_ids(&api), [undone["photo_id"].as_i64().unwrap()]);
}

#[test]
fn recovers_an_interrupted_reject_at_startup() {
    use picturesque_app::ports::fs::FileSystem;
    use picturesque_app::ports::journal::{
        FileAction, FileState, FileStep, NewOperation, OperationKind,
    };
    use picturesque_infra::fs::StdFileSystem;

    let dir = tempfile::tempdir().unwrap();
    let (review, reject) = (dir.path().join("Review"), dir.path().join("Reject"));
    std::fs::create_dir_all(&reject).unwrap();
    std::fs::create_dir_all(&review).unwrap();
    let jpeg = review.join("IMG_0003.JPG");
    write_jpeg(&jpeg, 16, 12, &[]);
    let original = std::fs::read(&jpeg).unwrap();
    let (hash, size) = StdFileSystem.hash_file(&jpeg).unwrap();
    let home = Arc::new(SqliteCatalog::open(&dir.path().join("catalog.sqlite")).unwrap());
    let session = Arc::new(SqliteCatalog::open(&dir.path().join("session.sqlite")).unwrap());
    home.save_settings(&Settings {
        open_folder: Some(review.clone()),
        reject_folder: Some(reject.clone()),
        ..Default::default()
    })
    .unwrap();
    // A move across drives stopped after the copy was renamed into place,
    // before the original was removed; a second copy was cut short.
    let dst = reject.join("IMG_0003.JPG");
    let op = home
        .begin(&NewOperation {
            kind: OperationKind::Reject,
            undoes: None,
            photo_id: None,
            photo_name: "IMG_0003.JPG".into(),
            copies: None,
            batch: None,
            files: vec![FileStep {
                seq: 0,
                action: FileAction::Move,
                src: jpeg.clone(),
                temp: Some(reject.join("IMG_0003.JPG.picturesque-partial")),
                dst: Some(dst.clone()),
                hash,
                size,
                state: FileState::Planned,
            }],
        })
        .unwrap();
    home.set_file(op, 0, FileState::Placed).unwrap();
    std::fs::copy(&jpeg, &dst).unwrap();
    let partial = review.join("IMG_0003.JPG.picturesque-partial");
    std::fs::write(&partial, &original[..original.len() / 2]).unwrap();

    let api = api(&session, &home, &dir.path().join("cache"));
    api.recover();

    assert_eq!(
        home.operation(op).unwrap().unwrap().state,
        OperationState::Committed
    );
    assert_eq!(std::fs::read(&dst).unwrap(), original);
    assert!(!jpeg.exists() && !partial.exists());
    assert_eq!(
        api.call("recovery_report", Value::Null).unwrap(),
        json!(["Finished rejecting IMG_0003.JPG after an unexpected stop."])
    );
    api.run_imports();
    assert!(photo_ids(&api).is_empty());
}
