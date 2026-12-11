use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::NaiveDateTime;
use picturesque_core::metadata::{CaptureMetadata, CaptureTime};

use super::*;
use crate::settings::Settings;
use crate::testing::{FakeMetadata, MemFs, TestWorld};

mod in_place;
mod jobs;
mod sources;

pub(super) fn taken(s: &str) -> CaptureMetadata {
    CaptureMetadata {
        captured_at: Some(CaptureTime::new(
            NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").unwrap(),
            None,
        )),
        ..Default::default()
    }
}

pub(super) fn scan_all(p: &ImportPipeline) {
    p.scan_now(&HashSet::from([None]));
}

pub(super) fn stages(p: &ImportPipeline) -> Vec<(String, JobStage)> {
    let mut jobs: Vec<(String, JobStage)> = p
        .jobs(JobFilter::All, 100, None, &|_| (false, [0, 0]))
        .unwrap()
        .into_iter()
        .map(|j| (j.file_name, j.stage))
        .collect();
    jobs.sort_by(|a, b| a.0.cmp(&b.0));
    jobs
}

pub(super) fn failure(p: &ImportPipeline) -> String {
    let failed = p
        .jobs(JobFilter::Failed, 10, None, &|_| (false, [0, 0]))
        .unwrap();
    assert_eq!(failed.len(), 1, "{:?}", stages(p));
    failed[0].error.clone().unwrap()
}

pub(super) fn eventually(what: &str, check: impl Fn() -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    while !check() {
        assert!(std::time::Instant::now() < deadline, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// `folder` opened for culling in place, holding `fs`'s files.
pub(super) fn open_world(fs: MemFs, metadata: FakeMetadata, folder: &str) -> TestWorld {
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

/// A folder culled in place (ADR-0013): a darktable-style sidecar for the
/// pair, and a JPEG in a subfolder.
pub(super) fn in_place_world() -> TestWorld {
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

pub(super) fn asset_paths(world: &TestWorld) -> Vec<String> {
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
