//! How long a photo takes to show up while a camera transfer is still
//! running (station testing, note 4), with every real adapter. Ignored:
//! wall-clock timings, run by hand with
//! `cargo test -p picturesque-infra --release --test arrival_latency -- --ignored --nocapture`.

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use picturesque_app::api::{Api, AppContext};
use picturesque_app::ports::events::{AppEvent, EventSink};
use picturesque_app::ports::settings::SettingsStore;
use picturesque_app::ports::watcher::{ChangeHandler, FolderWatcher};
use picturesque_app::settings::Settings;
use picturesque_infra::catalog::SqliteCatalog;
use picturesque_infra::fs::StdFileSystem;
use picturesque_infra::images::{VipsDecoder, VipsPixels};
use picturesque_infra::metadata::ExifMetadataReader;
use picturesque_infra::watcher::NotifyWatcher;
use serde_json::{Value, json};

const PHOTOS: usize = 20;
const CHUNKS: usize = 16;
const CHUNK_PAUSE: Duration = Duration::from_millis(30);

/// The real watcher, noting when each change reaches the pipeline.
struct Timed {
    inner: NotifyWatcher,
    events: Arc<Mutex<Vec<Instant>>>,
}

impl FolderWatcher for Timed {
    fn watch(&self, folders: &[PathBuf], changed: ChangeHandler) -> Vec<(PathBuf, String)> {
        let events = Arc::clone(&self.events);
        self.inner.watch(
            folders,
            Arc::new(move |folder: &Path| {
                events.lock().unwrap().push(Instant::now());
                changed(folder);
            }),
        )
    }
}

/// When the UI learns of each imported photo: `pipeline_progress` with a
/// higher `imported` count (the grid refreshes on it).
#[derive(Default)]
struct Told(Mutex<Vec<(Instant, usize)>>);

impl EventSink for Told {
    fn emit(&self, event: &AppEvent) {
        if let AppEvent::PipelineProgress(status) = event {
            let mut told = self.0.lock().unwrap();
            if told.last().is_none_or(|&(_, n)| n < status.imported) {
                told.push((Instant::now(), status.imported));
            }
        }
    }
}

/// A camera-sized JPEG (6000×4000, detailed so it is several MB).
fn camera_jpeg() -> Vec<u8> {
    let img = image::RgbImage::from_fn(6000, 4000, |x, y| {
        let n = (x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503)) as u8;
        image::Rgb([n, (x / 23) as u8 ^ n, (y / 17) as u8])
    });
    let mut out = Vec::new();
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Jpeg)
        .unwrap();
    out
}

#[derive(Default, Clone, Copy)]
struct Times {
    written: Option<Instant>,
    queued: Option<Instant>,
    imported: Option<Instant>,
    thumbnail: Option<Instant>,
}

#[test]
#[ignore = "wall-clock measurement, run by hand"]
fn photos_show_soon_after_their_own_transfer() {
    let dir = tempfile::tempdir().unwrap();
    let review = dir.path().join("Review");
    std::fs::create_dir_all(&review).unwrap();
    let catalog = Arc::new(SqliteCatalog::open(&dir.path().join("catalog.sqlite")).unwrap());
    catalog
        .save_settings(&Settings {
            open_folder: Some(review.clone()),
            ..Default::default()
        })
        .unwrap();
    let events = Arc::new(Mutex::new(Vec::new()));
    let told = Arc::new(Told::default());
    let api = Arc::new(
        Api::new(AppContext {
            settle: picturesque_app::pipeline::SETTLE,
            pipeline_store: catalog.clone(),
            journal: catalog.clone(),
            watcher: Arc::new(Timed {
                inner: NotifyWatcher::new(),
                events: Arc::clone(&events),
            }),
            settings_store: catalog.clone(),
            catalog: catalog.clone(),
            fs: Arc::new(StdFileSystem),
            metadata: Arc::new(ExifMetadataReader),
            events: told.clone(),
            decoder: Arc::new(VipsDecoder),
            pixels: Arc::new(VipsPixels),
            analyzers: picturesque_app::analysis::default_analyzers(),
            cache_dir: dir.path().join("cache"),
        })
        .unwrap(),
    );
    api.start_background_work();
    let jpeg = camera_jpeg();
    eprintln!("photo size: {:.1} MB", jpeg.len() as f64 / 1e6);

    let times = Arc::new(Mutex::new(vec![Times::default(); PHOTOS]));
    let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let watcher = {
        let (api, times, done) = (Arc::clone(&api), Arc::clone(&times), Arc::clone(&done));
        std::thread::spawn(move || {
            while !done.load(std::sync::atomic::Ordering::Acquire) {
                let jobs = api.call("pipeline_jobs", json!({ "limit": 500 })).unwrap();
                let now = Instant::now();
                let mut times = times.lock().unwrap();
                for job in jobs.as_array().unwrap() {
                    let name = job["file_name"].as_str().unwrap();
                    let Some(i) = name
                        .strip_prefix("IMG_")
                        .and_then(|n| n.strip_suffix(".JPG"))
                        .and_then(|n| n.parse::<usize>().ok())
                    else {
                        continue;
                    };
                    let t = &mut times[i];
                    t.queued.get_or_insert(now);
                    if job["stage"] == "imported" {
                        t.imported.get_or_insert(now);
                    }
                    if job["thumbnail"] == Value::Bool(true) {
                        t.thumbnail.get_or_insert(now);
                    }
                }
                drop(times);
                std::thread::sleep(Duration::from_millis(20));
            }
        })
    };

    let start = Instant::now();
    for i in 0..PHOTOS {
        let mut bytes = jpeg.clone();
        bytes.extend_from_slice(&(i as u32).to_le_bytes());
        let mut file = std::fs::File::create(review.join(format!("IMG_{i:04}.JPG"))).unwrap();
        for chunk in bytes.chunks(bytes.len().div_ceil(CHUNKS)) {
            file.write_all(chunk).unwrap();
            file.flush().unwrap();
            std::thread::sleep(CHUNK_PAUSE);
        }
        drop(file);
        times.lock().unwrap()[i].written = Some(Instant::now());
    }
    let transfer = start.elapsed();
    let deadline = Instant::now() + Duration::from_secs(120);
    while times.lock().unwrap().iter().any(|t| t.thumbnail.is_none()) {
        assert!(Instant::now() < deadline, "timed out");
        std::thread::sleep(Duration::from_millis(50));
    }
    done.store(true, std::sync::atomic::Ordering::Release);
    watcher.join().unwrap();
    api.shutdown();

    let first_event = events.lock().unwrap().first().copied();
    eprintln!(
        "transfer {:.2}s; watcher events {}, first {:.2}s after start",
        transfer.as_secs_f64(),
        events.lock().unwrap().len(),
        first_event.map_or(f64::NAN, |e| (e - start).as_secs_f64())
    );
    // Imports finish in order; the UI knows of photo i once told of i + 1.
    let told_at = |i: usize| {
        told.0
            .lock()
            .unwrap()
            .iter()
            .find(|&&(_, n)| n > i)
            .map(|&(t, _)| t)
    };
    eprintln!("photo  written  +queued  +imported  +told  +thumbnail  (s, from its own write)");
    let ms = |a: Instant, b: Option<Instant>| b.map_or(f64::NAN, |b| (b - a).as_secs_f64());
    let mut worst = 0.0f64;
    for (i, t) in times.lock().unwrap().iter().enumerate() {
        let w = t.written.unwrap();
        let shown = ms(w, t.thumbnail).max(ms(w, told_at(i)));
        worst = worst.max(shown);
        eprintln!(
            "{i:5}  {:7.2}  {:7.2}  {:9.2}  {:5.2}  {:10.2}",
            (w - start).as_secs_f64(),
            ms(w, t.queued),
            ms(w, t.imported),
            ms(w, told_at(i)),
            ms(w, t.thumbnail),
        );
    }
    eprintln!("worst write -> told and thumbnail ready: {worst:.2}s");
}
