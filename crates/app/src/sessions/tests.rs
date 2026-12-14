use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::json;

use super::{ContextFactory, Host, PRUNE_AFTER_SECONDS};
use crate::api::{ApiErrorCode, AppContext};
use crate::ports::catalog::PhotoCatalog;
use crate::ports::events::AppEvent;
use crate::ports::fs::FileSystem;
use crate::ports::settings::SettingsStore;
use crate::settings::{RecentFolder, Settings};
use crate::testing::{FakeMetadata, MemFs, MemoryCatalog, MemoryPipelineStore, TestWorld};

/// A session's catalog and import queue.
type Stores = (Arc<MemoryCatalog>, Arc<MemoryPipelineStore>);

/// One shared world (files, settings, events); a catalog per folder that
/// is kept, so reopening a folder finds its photos again.
struct Factory {
    world: TestWorld,
    catalogs: Mutex<HashMap<Option<PathBuf>, Stores>>,
    pruned: Mutex<Vec<Vec<PathBuf>>>,
}

impl ContextFactory for Factory {
    fn context(&self, folder: Option<&Path>) -> Result<AppContext, String> {
        let (catalog, pipeline) = self
            .catalogs
            .lock()
            .unwrap()
            .entry(folder.map(Path::to_path_buf))
            .or_default()
            .clone();
        Ok(AppContext {
            catalog,
            pipeline_store: pipeline,
            ..self.world.context()
        })
    }

    fn prune(&self, keep: &[PathBuf]) {
        self.pruned.lock().unwrap().push(keep.to_vec());
    }
}

const NOW: i64 = 1_800_000_000;

fn factory() -> Arc<Factory> {
    let fs = MemFs::new()
        .file("/shoot/IMG_1.JPG", b"\xFF\xD8one\xFF\xD9")
        .file("/shoot/IMG_2.JPG", b"\xFF\xD8two\xFF\xD9")
        .file("/other/IMG_3.JPG", b"\xFF\xD8three\xFF\xD9");
    let world = TestWorld::new(fs, FakeMetadata::default());
    Arc::new(Factory {
        world,
        catalogs: Mutex::default(),
        pruned: Mutex::default(),
    })
}

fn host(f: &Arc<Factory>) -> Host {
    Host::start_at(f.clone(), f.world.settings.clone(), || NOW).unwrap()
}

/// Waits until the current session's background import has catalogued
/// `n` photos (it runs on its own threads, as in the app).
fn wait_for_photos(f: &Factory, host: &Host, n: u64) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while photos(f, host) != n {
        assert!(
            std::time::Instant::now() < deadline,
            "expected {n} photos, have {}",
            photos(f, host)
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// Photos in the current session's catalog.
fn photos(f: &Factory, host: &Host) -> u64 {
    let settings = host.call("get_settings", serde_json::Value::Null).unwrap();
    let folder = settings["open_folder"].as_str().map(PathBuf::from);
    f.catalogs.lock().unwrap()[&folder].0.photo_count().unwrap()
}

/// Paths of the current session's import sources.
fn sources(host: &Host) -> Vec<String> {
    let sources = host
        .call("list_import_sources", serde_json::Value::Null)
        .unwrap();
    sources
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["path"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn with_no_folder_open_nothing_is_imported_or_written() {
    let f = factory();
    let files = f.world.fs.files_under(Path::new("/"));

    let host = host(&f);
    std::thread::sleep(std::time::Duration::from_millis(100));

    let settings = host.call("get_settings", serde_json::Value::Null).unwrap();
    assert_eq!(settings["open_folder"], serde_json::Value::Null);
    assert!(sources(&host).is_empty());
    assert_eq!(photos(&f, &host), 0);
    assert_eq!(f.world.fs.files_under(Path::new("/")), files);
    host.shutdown();
}

#[test]
fn opening_a_folder_reviews_it_in_place_as_the_only_source() {
    let f = factory();
    let host = host(&f);

    let settings = host
        .call("open_folder", json!({ "path": "/shoot" }))
        .unwrap();

    assert_eq!(settings["open_folder"], "/shoot");
    assert_eq!(
        settings["recent_folders"],
        json!([{ "path": "/shoot", "opened_at": NOW }])
    );
    let home = f.world.settings.load_settings().unwrap();
    assert_eq!(home.open_folder, Some("/shoot".into()));
    assert_eq!(sources(&host), ["/shoot"]);
    wait_for_photos(&f, &host, 2);
    assert!(f.world.fs.exists(Path::new("/shoot/IMG_1.JPG")));
}

#[test]
fn switching_folders_replaces_the_source() {
    let f = factory();
    let host = host(&f);
    host.call("open_folder", json!({ "path": "/shoot" }))
        .unwrap();

    host.call("open_folder", json!({ "path": "/other" }))
        .unwrap();
    assert_eq!(sources(&host), ["/other"]);

    host.call("open_folder", json!({ "path": "/shoot" }))
        .unwrap();
    assert_eq!(sources(&host), ["/shoot"]);
}

#[test]
fn photos_stay_with_their_folder() {
    let f = factory();
    let host = host(&f);
    host.call("open_folder", json!({ "path": "/shoot" }))
        .unwrap();
    wait_for_photos(&f, &host, 2);

    host.call("open_folder", json!({ "path": "/other" }))
        .unwrap();
    wait_for_photos(&f, &host, 1);

    host.call("open_folder", json!({ "path": "/shoot" }))
        .unwrap();
    assert_eq!(photos(&f, &host), 2);
    let recent = &host.call("get_settings", serde_json::Value::Null).unwrap()["recent_folders"];
    assert_eq!(recent[0]["path"], "/shoot");
    assert_eq!(recent[1]["path"], "/other");
    assert_eq!(recent.as_array().unwrap().len(), 2);
}

#[test]
fn settings_changed_in_a_folder_apply_everywhere() {
    let f = factory();
    let host = host(&f);
    host.call("open_folder", json!({ "path": "/shoot" }))
        .unwrap();

    host.call("update_settings", json!({ "pair_view": "raw" }))
        .unwrap();
    host.call("open_folder", json!({ "path": "/other" }))
        .unwrap();

    let settings = host.call("get_settings", serde_json::Value::Null).unwrap();
    assert_eq!(settings["pair_view"], "raw");
    assert_eq!(settings["open_folder"], "/other");
}

#[test]
fn reopens_the_last_folder_at_start() {
    let f = factory();
    host(&f)
        .call("open_folder", json!({ "path": "/shoot" }))
        .unwrap();

    let again = host(&f);

    let settings = again.call("get_settings", serde_json::Value::Null).unwrap();
    assert_eq!(settings["open_folder"], "/shoot");
}

#[test]
fn starts_with_no_folder_open_when_reopening_is_off() {
    let f = factory();
    host(&f)
        .call("open_folder", json!({ "path": "/shoot" }))
        .unwrap();
    let mut settings = f.world.settings.load_settings().unwrap();
    settings.reopen_last_folder = false;
    f.world.settings.save_settings(&settings).unwrap();

    let again = host(&f);

    let settings = again.call("get_settings", serde_json::Value::Null).unwrap();
    assert_eq!(settings["open_folder"], serde_json::Value::Null);
    assert_eq!(settings["reopen_last_folder"], false);
    // One click away in the folder menu.
    assert_eq!(settings["recent_folders"][0]["path"], "/shoot");
    assert!(sources(&again).is_empty());
    again.shutdown();
}

#[test]
fn starts_with_no_folder_open_when_the_last_folder_is_gone() {
    let f = factory();
    host(&f)
        .call("open_folder", json!({ "path": "/shoot" }))
        .unwrap();
    f.world.fs.delete_dir(Path::new("/shoot"));

    let again = host(&f);

    let settings = again.call("get_settings", serde_json::Value::Null).unwrap();
    assert_eq!(settings["open_folder"], serde_json::Value::Null);
}

#[test]
fn refuses_folders_that_cannot_be_reviewed_in_place() {
    let f = factory();
    let host = host(&f);

    for (path, code) in [
        ("relative/path", ApiErrorCode::InvalidArguments),
        ("/missing", ApiErrorCode::InvalidArguments),
        ("/", ApiErrorCode::InvalidArguments),
    ] {
        let err = host
            .call("open_folder", json!({ "path": path }))
            .unwrap_err();
        assert_eq!(err.code, code, "{path}");
    }
    // Still no folder open.
    let settings = host.call("get_settings", serde_json::Value::Null).unwrap();
    assert_eq!(settings["open_folder"], serde_json::Value::Null);
}

#[test]
fn a_replaced_session_sends_no_more_events() {
    let f = factory();
    let host = host(&f);
    let old = host.api();
    host.call("open_folder", json!({ "path": "/shoot" }))
        .unwrap();
    let before = f.world.events.0.lock().unwrap().len();

    // Reports the idle session's series, unless silenced.
    old.recompute_series().unwrap();

    let events = f.world.events.0.lock().unwrap();
    let from_old = events[before..]
        .iter()
        .any(|e| matches!(e, AppEvent::SeriesChanged(_)));
    assert!(!from_old, "{:?}", &events[before..]);
}

#[test]
fn forgets_and_prunes_folders_not_opened_for_a_while() {
    let f = factory();
    let old = NOW - PRUNE_AFTER_SECONDS - 1;
    f.world
        .settings
        .save_settings(&Settings {
            recent_folders: vec![
                RecentFolder {
                    path: "/shoot".into(),
                    opened_at: NOW - 60,
                },
                RecentFolder {
                    path: "/other".into(),
                    opened_at: old,
                },
            ],
            ..Default::default()
        })
        .unwrap();

    let host = host(&f);

    assert_eq!(*f.pruned.lock().unwrap(), [vec![PathBuf::from("/shoot")]]);
    let recent = &host.call("get_settings", serde_json::Value::Null).unwrap()["recent_folders"];
    assert_eq!(recent.as_array().unwrap().len(), 1);
}

#[test]
fn refuses_a_review_folder_that_overlaps_an_output_folder() {
    let f = factory();
    f.world
        .settings
        .save_settings(&Settings {
            print_folder: Some("/shoot/print".into()),
            completed_folder: Some("/other".into()),
            ..Default::default()
        })
        .unwrap();
    let host = host(&f);

    for path in ["/shoot", "/other"] {
        let err = host
            .call("open_folder", json!({ "path": path }))
            .unwrap_err();
        assert_eq!(err.code, ApiErrorCode::InvalidArguments, "{path}");
        assert!(
            err.message.contains("is inside") || err.message.contains("different"),
            "{}",
            err.message
        );
    }
    let settings = host.call("get_settings", serde_json::Value::Null).unwrap();
    assert_eq!(settings["open_folder"], serde_json::Value::Null);
}

#[test]
fn starting_recovers_an_interrupted_reject_before_the_first_scan() {
    // Recovery runs whether or not the last folder is reopened.
    for reopen in [true, false] {
        recovers_an_interrupted_reject(reopen);
    }
}

fn recovers_an_interrupted_reject(reopen: bool) {
    use crate::ports::journal::{
        FileAction, FileState, FileStep, NewOperation, OperationJournal, OperationKind,
    };
    let f = factory();
    let (hash, size) = f.world.fs.hash_file(Path::new("/shoot/IMG_1.JPG")).unwrap();
    f.world
        .fs
        .write(Path::new("/reject/IMG_1.JPG"), b"\xFF\xD8one\xFF\xD9");
    // A reject across drives stopped after the copy was in place.
    let op = f
        .world
        .catalog
        .begin(&NewOperation {
            kind: OperationKind::Reject,
            undoes: None,
            photo_id: None,
            photo_name: "IMG_1.JPG".into(),
            copies: None,
            batch: None,
            files: vec![FileStep {
                seq: 0,
                action: FileAction::Move,
                src: "/shoot/IMG_1.JPG".into(),
                temp: Some("/reject/IMG_1.JPG.picturesque-partial".into()),
                dst: Some("/reject/IMG_1.JPG".into()),
                hash,
                size,
                state: FileState::Planned,
            }],
        })
        .unwrap();
    let mut settings = f.world.settings.load_settings().unwrap();
    settings.open_folder = Some("/shoot".into());
    settings.reject_folder = Some("/reject".into());
    settings.reopen_last_folder = reopen;
    f.world.settings.save_settings(&settings).unwrap();

    let host = host(&f);

    assert!(!f.world.fs.exists(Path::new("/shoot/IMG_1.JPG")));
    assert_eq!(
        host.call("recovery_report", json!({})).unwrap(),
        json!(["Finished rejecting IMG_1.JPG after an unexpected stop."])
    );
    assert_eq!(
        f.world.catalog.operation(op).unwrap().unwrap().state,
        crate::ports::journal::OperationState::Committed
    );
    // Only the photo left in Review is catalogued.
    wait_for_photos(&f, &host, u64::from(reopen));
    host.shutdown();
}
