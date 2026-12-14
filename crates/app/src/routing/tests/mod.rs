//! Reject and Undo through the command API, on the in-memory file system.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::api::{Api, ApiError, ApiErrorCode};
use crate::ports::catalog::PhotoCatalog;
use crate::ports::fs::FileSystem;
use crate::ports::journal::{FileState, Operation, OperationJournal, OperationState};
use crate::ports::settings::SettingsStore;
use crate::settings::Settings;
use crate::testing::{FakeMetadata, MemFs, TestWorld};

mod crash;
mod errors;
mod failures;
mod paper;
mod print;
mod print_burst;
mod print_crash;
mod print_resolve;
mod print_undo;
mod printed;
mod recover;
mod recover_cases;
mod recover_resolve;
mod reprint;
mod reprint_crash;

/// Review holds a JPEG, a RAW+JPEG pair with a sidecar, and a JPEG in a
/// subfolder; Reject is empty.
pub(super) fn review() -> MemFs {
    MemFs::new()
        .file("/review/IMG_1.JPG", b"\xFF\xD8jpeg one\xFF\xD9")
        .file("/review/IMG_2.CR3", b"raw two")
        .file("/review/IMG_2.JPG", b"\xFF\xD8jpeg two\xFF\xD9")
        .file("/review/IMG_2.CR3.xmp", b"xmp two")
        .file("/review/sub/IMG_3.JPG", b"\xFF\xD8jpeg three\xFF\xD9")
        .dir("/reject")
}

/// `fs` catalogued, with Review open and the Reject folder set.
pub(super) fn station(fs: MemFs) -> (TestWorld, Api) {
    let world = TestWorld::new(fs, FakeMetadata::default());
    world
        .settings
        .save_settings(&Settings {
            open_folder: Some("/review".into()),
            reject_folder: Some("/reject".into()),
            ..Default::default()
        })
        .unwrap();
    let api = Api::new(world.context()).unwrap();
    api.run_imports();
    (world, api)
}

/// The id of the photo whose main file is `path` (relative to Review).
pub(super) fn id(world: &TestWorld, path: &str) -> i64 {
    world
        .catalog
        .all_photos()
        .unwrap()
        .into_iter()
        .find(|p| p.assets.primary().path == Path::new(path))
        .unwrap_or_else(|| panic!("{path} is not catalogued"))
        .id
        .0
}

pub(super) fn reject(api: &Api, id: i64) -> Result<Value, ApiError> {
    api.call("reject_photo", json!({ "photo_id": id }))
}

pub(super) fn undo(api: &Api) -> Result<Value, ApiError> {
    api.call("undo_last", json!({}))
}

pub(super) fn files(world: &TestWorld, dir: &str) -> Vec<String> {
    world
        .fs
        .files_under(Path::new(dir))
        .iter()
        .map(|p| {
            p.strip_prefix(dir)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        })
        .map(|p| p.trim_start_matches('/').to_owned())
        .collect()
}

pub(super) fn operations(world: &TestWorld) -> Vec<Operation> {
    world.catalog.operations.lock().unwrap().clone()
}

fn catalogued(world: &TestWorld) -> Vec<String> {
    let mut paths: Vec<String> = world
        .catalog
        .all_photos()
        .unwrap()
        .iter()
        .map(|p| p.assets.primary().path.to_string_lossy().replace('\\', "/"))
        .collect();
    paths.sort();
    paths
}

#[test]
fn rejects_a_photo_with_all_its_files_and_undoes_it() {
    for (photo, rejected) in [
        ("IMG_1.JPG", &["IMG_1.JPG"][..]),
        ("IMG_2.CR3", &["IMG_2.CR3", "IMG_2.CR3.xmp", "IMG_2.JPG"]),
        ("sub/IMG_3.JPG", &["IMG_3.JPG"]),
    ] {
        let (world, api) = station(review());
        let before = world.fs.snapshot();

        let result = reject(&api, id(&world, photo)).unwrap();

        let name = Path::new(photo).file_name().unwrap().to_str().unwrap();
        assert_eq!(result["file_name"], name, "{photo}");
        assert_eq!(files(&world, "/reject"), rejected, "{photo}");
        assert!(!catalogued(&world).contains(&photo.to_owned()), "{photo}");
        assert_eq!(catalogued(&world).len(), 2);
        let op = &operations(&world)[0];
        assert_eq!(op.state, OperationState::Committed);
        assert!(op.files.iter().all(|f| f.state == FileState::Done));
        // Same bytes, under the same names.
        for f in &op.files {
            assert_eq!(
                world.fs.read(f.dst.as_ref().unwrap()),
                before.get(&f.src).cloned()
            );
        }

        let undone = undo(&api).unwrap();

        assert_eq!(world.fs.snapshot(), before, "{photo}");
        assert_eq!(undone["kind"], "reject");
        assert_eq!(restored(&undone), format!("/review/{photo}"));
        assert_eq!(undone["photo_id"], id(&world, photo));
        assert_eq!(catalogued(&world).len(), 3);
        let ops = operations(&world);
        assert_eq!(
            (ops[0].state, ops[1].state, ops[1].undoes),
            (
                OperationState::Undone,
                OperationState::Committed,
                Some(ops[0].id)
            )
        );
        assert_eq!(undo(&api).unwrap(), Value::Null);
    }
}

/// A photo arriving after the newest was rejected gets a new id, so its
/// image URL is not the rejected photo's, which the web view may still
/// hold (station testing, note 3).
#[test]
fn a_photo_arriving_after_a_reject_never_takes_its_id() {
    let (world, api) = station(review());
    let newest = world
        .catalog
        .all_photos()
        .unwrap()
        .iter()
        .map(|p| p.id.0)
        .max()
        .unwrap();
    reject(&api, newest).unwrap();

    world
        .fs
        .write(Path::new("/review/IMG_4.JPG"), b"\xFF\xD8jpeg four\xFF\xD9");
    api.run_imports();

    assert!(id(&world, "IMG_4.JPG") > newest);
}

#[test]
fn name_collisions_give_every_file_of_the_photo_the_same_new_stem() {
    for (taken, photo, expected) in [
        (&["IMG_1.JPG"][..], "IMG_1.JPG", &["IMG_1 (2).JPG"][..]),
        (
            &["IMG_1.JPG", "IMG_1 (2).JPG"],
            "IMG_1.JPG",
            &["IMG_1 (3).JPG"],
        ),
        // One taken name moves the whole pair, sidecar included.
        (
            &["IMG_2.JPG"],
            "IMG_2.CR3",
            &["IMG_2 (2).CR3", "IMG_2 (2).CR3.xmp", "IMG_2 (2).JPG"],
        ),
        // A partial copy left by a crash counts as taken.
        (
            &["IMG_1.JPG.picturesque-partial"],
            "IMG_1.JPG",
            &["IMG_1 (2).JPG"],
        ),
    ] {
        let mut fs = review();
        for name in taken {
            fs = fs.file(&format!("/reject/{name}"), b"someone else's");
        }
        let (world, api) = station(fs);

        let result = reject(&api, id(&world, photo)).unwrap();

        let mut got = files(&world, "/reject");
        got.retain(|f| !taken.contains(&f.as_str()));
        assert_eq!(got, expected, "{taken:?}");
        assert_eq!(result["file_name"], expected[0]);
        for name in taken {
            assert_eq!(
                world.fs.read(&Path::new("/reject").join(name)).unwrap(),
                b"someone else's"
            );
        }
    }
}

#[test]
fn undo_renames_on_a_collision_in_review_and_catalogues_the_photo_again() {
    let (world, api) = station(review());
    reject(&api, id(&world, "IMG_2.CR3")).unwrap();
    // A new photo with the same name arrived meanwhile.
    world.fs.write(
        Path::new("/review/IMG_2.JPG"),
        b"\xFF\xD8new arrival\xFF\xD9",
    );
    api.run_imports();

    let undone = undo(&api).unwrap();

    assert_eq!(restored(&undone), "/review/IMG_2 (2).CR3");
    assert_eq!(
        world.fs.read(Path::new("/review/IMG_2.JPG")).unwrap(),
        b"\xFF\xD8new arrival\xFF\xD9"
    );
    assert_eq!(
        world.fs.read(Path::new("/review/IMG_2 (2).JPG")).unwrap(),
        b"\xFF\xD8jpeg two\xFF\xD9"
    );
    assert!(world.fs.exists(Path::new("/review/IMG_2 (2).CR3.xmp")));
    assert!(files(&world, "/reject").is_empty());
    assert_eq!(undone["photo_id"], id(&world, "IMG_2 (2).CR3"));
    assert_eq!(
        catalogued(&world),
        ["IMG_1.JPG", "IMG_2 (2).CR3", "IMG_2.JPG", "sub/IMG_3.JPG"]
    );
}

#[test]
fn undo_catalogues_the_restored_photo_at_once_while_arrivals_settle() {
    let world = TestWorld::new(review(), FakeMetadata::default());
    world
        .settings
        .save_settings(&Settings {
            open_folder: Some("/review".into()),
            reject_folder: Some("/reject".into()),
            ..Default::default()
        })
        .unwrap();
    let api = Api::new(crate::api::AppContext {
        settle: std::time::Duration::from_millis(300),
        ..world.context()
    })
    .unwrap();
    api.run_imports();
    reject(&api, id(&world, "IMG_1.JPG")).unwrap();

    let undone = undo(&api).unwrap();

    assert_eq!(undone["photo_id"], id(&world, "IMG_1.JPG"));
}

#[test]
fn undo_steps_back_through_earlier_rejects() {
    let (world, api) = station(review());
    let before = world.fs.snapshot();
    for photo in ["IMG_1.JPG", "sub/IMG_3.JPG"] {
        reject(&api, id(&world, photo)).unwrap();
    }

    assert_eq!(restored(&undo(&api).unwrap()), "/review/sub/IMG_3.JPG");
    assert_eq!(restored(&undo(&api).unwrap()), "/review/IMG_1.JPG");
    assert_eq!(undo(&api).unwrap(), Value::Null);
    assert_eq!(world.fs.snapshot(), before);
}

#[test]
fn moves_across_volumes_by_copy_check_and_delete() {
    let (world, api) = station(review().volume("/reject"));
    let before = world.fs.snapshot();

    reject(&api, id(&world, "IMG_2.CR3")).unwrap();

    assert_eq!(
        files(&world, "/reject"),
        ["IMG_2.CR3", "IMG_2.CR3.xmp", "IMG_2.JPG"]
    );
    assert_eq!(files(&world, "/review"), ["IMG_1.JPG", "sub/IMG_3.JPG"]);
    assert!(
        operations(&world)[0]
            .files
            .iter()
            .all(|f| f.state == FileState::Done)
    );

    undo(&api).unwrap();

    assert_eq!(world.fs.snapshot(), before);
}

#[test]
fn undo_restores_to_the_original_folder_while_another_is_open() {
    let (world, api) = station(review().dir("/other"));
    reject(&api, id(&world, "IMG_1.JPG")).unwrap();
    let mut settings = world.settings.load_settings().unwrap();
    settings.open_folder = Some("/other".into());
    world.settings.save_settings(&settings).unwrap();

    let undone = undo(&api).unwrap();

    assert_eq!(restored(&undone), "/review/IMG_1.JPG");
    assert_eq!(undone["photo_id"], Value::Null);
    assert!(world.fs.exists(Path::new("/review/IMG_1.JPG")));
}

#[test]
fn nothing_to_undo_is_null_and_unknown_photos_are_not_found() {
    let (world, api) = station(review());
    assert_eq!(undo(&api).unwrap(), Value::Null);
    assert_eq!(reject(&api, 999).unwrap_err().code, ApiErrorCode::NotFound);
    assert_eq!(
        api.call("reject_photo", json!({})).unwrap_err().code,
        ApiErrorCode::InvalidArguments
    );
    assert!(world.catalog.open_operations().unwrap().is_empty());
}

#[test]
fn partial_copies_are_not_photos() {
    use picturesque_core::media::MediaFormat;
    let partial = crate::routing::partial(Path::new("IMG_1.JPG"));
    assert_eq!(partial, Path::new("IMG_1.JPG.picturesque-partial"));
    assert_eq!(
        MediaFormat::from_file_name(&partial.to_string_lossy()),
        None
    );
}

#[test]
fn routing_errors_serialize_with_their_own_code() {
    let err = ApiError::new(ApiErrorCode::RoutingFailed, "x");
    assert_eq!(serde_json::to_value(err).unwrap()["code"], "routing_failed");
}

/// The restored path of an undo, `/`-separated on every platform.
pub(super) fn restored(undone: &Value) -> String {
    undone["restored"].as_str().unwrap().replace('\\', "/")
}

/// The bytes at `path`, if any.
pub(super) fn at(world: &TestWorld, path: &Path) -> Option<Vec<u8>> {
    world.fs.read(path)
}

pub(super) fn path(p: &str) -> PathBuf {
    PathBuf::from(p)
}
