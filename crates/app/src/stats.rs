//! Statistics for the open folder: which cameras and lenses its photos
//! were taken with, and which focal lengths each camera is used at.

use picturesque_core::metadata::Camera;
use serde::Serialize;
use ts_rs::TS;

use crate::library::{CameraKey, Counted};

/// Photos taken with one camera, as the catalog counts them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CameraUsage {
    pub key: CameraKey,
    pub photos: usize,
    /// Photos per focal length (rounded to whole millimetres), any order.
    pub focal_lengths: Vec<Counted<u32>>,
}

/// Photos taken with one lens, as the catalog counts them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LensUsage {
    pub lens: String,
    pub photos: usize,
}

/// What the catalog counts for the statistics.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GearUsage {
    /// Every photo in the folder.
    pub photos: usize,
    pub cameras: Vec<CameraUsage>,
    pub lenses: Vec<LensUsage>,
}

/// A camera or lens with how many photos were taken with it.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct GearStats {
    /// Display name.
    pub label: String,
    /// The camera as stored, on camera rows.
    pub camera: Option<CameraKey>,
    /// The lens, on lens rows.
    pub lens: Option<String>,
    pub photos: usize,
    /// Photos per focal length in millimetres, most used first (cameras
    /// only; empty for lenses and cameras that record none).
    pub focal_lengths: Vec<Counted<u32>>,
}

/// Result of `library_stats`.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct LibraryStats {
    /// Every photo in the folder.
    pub photos: usize,
    /// Most used first.
    pub cameras: Vec<GearStats>,
    pub lenses: Vec<GearStats>,
}

impl GearStats {
    fn new(label: String, photos: usize) -> Self {
        Self {
            label,
            camera: None,
            lens: None,
            photos,
            focal_lengths: Vec::new(),
        }
    }
}

/// Adds `more` into `into` (photos per focal length).
fn merge_focal(into: &mut Vec<Counted<u32>>, more: Vec<Counted<u32>>) {
    for f in more {
        match into.iter_mut().find(|c| c.value == f.value) {
            Some(c) => c.count += f.count,
            None => into.push(f),
        }
    }
}

/// Labels and ranks what the catalog counted. Gear stored under different
/// names that display the same (`Canon`/`EOS R5` and `Canon`/`Canon EOS
/// R5`) is one row; its `camera` is the most used of the spellings.
pub fn summarize(usage: GearUsage) -> LibraryStats {
    let mut cameras: Vec<GearStats> = Vec::new();
    let mut most_used: Vec<usize> = Vec::new();
    for c in usage.cameras {
        let label = Camera::new(&c.key.make, &c.key.model).display_name();
        match cameras.iter().position(|g| g.label == label) {
            Some(i) => {
                let g = &mut cameras[i];
                if c.photos > most_used[i] {
                    most_used[i] = c.photos;
                    g.camera = Some(c.key);
                }
                g.photos += c.photos;
                merge_focal(&mut g.focal_lengths, c.focal_lengths);
            }
            None => {
                most_used.push(c.photos);
                cameras.push(GearStats {
                    camera: Some(c.key),
                    focal_lengths: c.focal_lengths,
                    ..GearStats::new(label, c.photos)
                });
            }
        }
    }
    let mut lenses: Vec<GearStats> = Vec::new();
    for l in usage.lenses {
        let label = l.lens.trim().to_owned();
        match lenses.iter_mut().find(|g| g.label == label) {
            Some(g) => g.photos += l.photos,
            None => lenses.push(GearStats {
                lens: Some(l.lens),
                ..GearStats::new(label, l.photos)
            }),
        }
    }
    for g in &mut cameras {
        g.focal_lengths
            .sort_by(|a, b| b.count.cmp(&a.count).then(a.value.cmp(&b.value)));
    }
    rank(&mut cameras);
    rank(&mut lenses);
    LibraryStats {
        photos: usage.photos,
        cameras,
        lenses,
    }
}

/// Most used first; ties by name.
fn rank(gear: &mut [GearStats]) {
    gear.sort_by(|a, b| b.photos.cmp(&a.photos).then_with(|| a.label.cmp(&b.label)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera(model: &str, photos: usize, focal: &[(u32, usize)]) -> CameraUsage {
        CameraUsage {
            key: CameraKey {
                make: "Canon".into(),
                model: model.into(),
            },
            photos,
            focal_lengths: focal
                .iter()
                .map(|&(value, count)| Counted { value, count })
                .collect(),
        }
    }

    fn lens(name: &str, photos: usize) -> LensUsage {
        LensUsage {
            lens: name.into(),
            photos,
        }
    }

    #[test]
    fn ranks_gear_by_photos_then_name() {
        let stats = summarize(GearUsage {
            photos: 250,
            cameras: vec![
                camera("EOS R5", 100, &[]),
                camera("EOS M50", 3, &[]),
                camera("EOS R6", 120, &[]),
                camera("EOS RP", 100, &[]),
            ],
            lenses: vec![lens("RF 50mm", 40), lens("RF 35mm", 80)],
        });
        let order: Vec<&str> = stats.cameras.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(
            order,
            [
                "Canon EOS R6",
                "Canon EOS R5",
                "Canon EOS RP",
                "Canon EOS M50"
            ]
        );
        assert_eq!(stats.photos, 250);
        assert_eq!(stats.lenses[0].lens.as_deref(), Some("RF 35mm"));
        assert!(stats.lenses[0].camera.is_none());
    }

    #[test]
    fn lists_focal_lengths_most_used_first() {
        let stats = summarize(GearUsage {
            photos: 30,
            cameras: vec![camera(
                "EOS R5",
                30,
                &[(70, 5), (24, 12), (35, 12), (50, 1)],
            )],
            lenses: vec![],
        });
        let focal: Vec<(u32, usize)> = stats.cameras[0]
            .focal_lengths
            .iter()
            .map(|c| (c.value, c.count))
            .collect();
        assert_eq!(focal, [(24, 12), (35, 12), (70, 5), (50, 1)]);
        assert_eq!(
            stats.cameras[0].camera.as_ref().map(|k| k.model.as_str()),
            Some("EOS R5")
        );
    }

    #[test]
    fn merges_gear_that_displays_the_same() {
        let stats = summarize(GearUsage {
            photos: 25,
            cameras: vec![
                camera("EOS R5", 15, &[(35, 10), (50, 5)]),
                camera("Canon EOS R5", 10, &[(35, 4), (85, 6)]),
            ],
            lenses: vec![lens("RF50", 12), lens("RF50 ", 12)],
        });
        assert_eq!(stats.cameras.len(), 1);
        let r5 = &stats.cameras[0];
        assert_eq!(r5.label, "Canon EOS R5");
        assert_eq!(r5.photos, 25);
        // The more used spelling.
        assert_eq!(r5.camera.as_ref().map(|k| k.model.as_str()), Some("EOS R5"));
        let focal: Vec<(u32, usize)> = r5
            .focal_lengths
            .iter()
            .map(|f| (f.value, f.count))
            .collect();
        assert_eq!(focal, [(35, 14), (85, 6), (50, 5)]);

        assert_eq!(stats.lenses.len(), 1);
        assert_eq!(stats.lenses[0].photos, 24);
    }
}
