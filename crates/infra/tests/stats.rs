use std::path::PathBuf;

use picturesque_app::ports::catalog::PhotoCatalog;
use picturesque_app::stats::summarize;
use picturesque_core::hash::ContentHash;
use picturesque_core::media::MediaFormat;
use picturesque_core::metadata::{Camera, CaptureMetadata, Exposure};
use picturesque_core::photo::{Asset, NewPhoto, PhotoAssets, PhotoId};
use picturesque_infra::catalog::SqliteCatalog;

const R5: Option<(&str, &str)> = Some(("Canon", "Canon EOS R5"));
const PHONE: Option<(&str, &str)> = Some(("Apple", "iPhone 15 Pro"));

fn insert(
    c: &SqliteCatalog,
    n: u8,
    camera: Option<(&str, &str)>,
    lens: Option<&str>,
    focal: Option<f32>,
) -> PhotoId {
    c.insert_photo(&NewPhoto {
        metadata: CaptureMetadata {
            camera: camera.map(|(make, model)| Camera::new(make, model)),
            lens: lens.map(str::to_owned),
            exposure: Exposure {
                focal_length_mm: focal,
                ..Default::default()
            },
            ..Default::default()
        },
        assets: PhotoAssets::new(vec![Asset {
            format: MediaFormat::Jpeg,
            path: PathBuf::from(format!("{n}.JPG")),
            size: u64::from(n),
            hash: ContentHash::from_bytes([n; 32]),
        }])
        .unwrap(),
    })
    .unwrap()
}

#[test]
fn counts_photos_per_camera_and_lens_and_focal_lengths_per_camera() {
    let c = SqliteCatalog::open_in_memory().unwrap();
    insert(&c, 1, R5, Some("RF50"), Some(50.0));
    insert(&c, 2, R5, Some("RF24-70"), Some(24.0));
    insert(&c, 3, R5, Some("RF24-70"), Some(24.4));
    insert(&c, 4, R5, Some("RF50"), Some(50.0));
    insert(&c, 7, R5, Some("RF50"), None);
    insert(&c, 5, PHONE, None, Some(6.86));
    // Neither camera nor lens: only in the total.
    insert(&c, 6, None, None, None);

    let usage = c.gear_usage().unwrap();
    assert_eq!(usage.photos, 7);

    let stats = summarize(usage);
    let cameras: Vec<(&str, usize)> = stats
        .cameras
        .iter()
        .map(|g| (g.label.as_str(), g.photos))
        .collect();
    assert_eq!(cameras, [("Canon EOS R5", 5), ("Apple iPhone 15 Pro", 1)]);
    let focal: Vec<(u32, usize)> = stats.cameras[0]
        .focal_lengths
        .iter()
        .map(|f| (f.value, f.count))
        .collect();
    assert_eq!(focal, [(24, 2), (50, 2)]);
    assert_eq!(stats.cameras[1].focal_lengths[0].value, 7);

    let lenses: Vec<(&str, usize)> = stats
        .lenses
        .iter()
        .map(|g| (g.label.as_str(), g.photos))
        .collect();
    assert_eq!(lenses, [("RF50", 3), ("RF24-70", 2)]);
    assert!(stats.lenses.iter().all(|l| l.focal_lengths.is_empty()));
}

#[test]
fn an_empty_library_has_no_gear() {
    let c = SqliteCatalog::open_in_memory().unwrap();
    let stats = summarize(c.gear_usage().unwrap());
    assert_eq!(stats.photos, 0);
    assert!(stats.cameras.is_empty() && stats.lenses.is_empty());
}
