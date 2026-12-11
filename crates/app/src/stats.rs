//! Library statistics: which cameras and lenses produce keepers, and which
//! focal lengths each camera is used at.

use picturesque_core::metadata::Camera;
use serde::Serialize;
use ts_rs::TS;

use crate::library::{CameraKey, Counted};

/// Below this many photos, a camera's or lens's keeper rate is too noisy
/// to compare; such gear is listed after the rest.
pub const MIN_PHOTOS: usize = 20;

/// Photos by decision.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct KeeperCounts {
    pub photos: usize,
    pub picks: usize,
    pub rejects: usize,
}

impl KeeperCounts {
    /// Share of photos that are picks, 0–1 (0 without photos).
    pub fn keeper_rate(&self) -> f32 {
        if self.photos == 0 {
            0.0
        } else {
            self.picks as f32 / self.photos as f32
        }
    }
}

/// Photos taken with one camera, as the catalog counts them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CameraUsage {
    pub key: CameraKey,
    pub counts: KeeperCounts,
    /// Photos per focal length (rounded to whole millimetres), any order.
    pub focal_lengths: Vec<Counted<u32>>,
}

/// Photos taken with one lens, as the catalog counts them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LensUsage {
    pub lens: String,
    pub counts: KeeperCounts,
}

/// What the catalog counts for the statistics.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GearUsage {
    /// Every photo in the library.
    pub all: KeeperCounts,
    pub cameras: Vec<CameraUsage>,
    pub lenses: Vec<LensUsage>,
}

/// A camera or lens with how its photos were decided.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct GearStats {
    /// Display name.
    pub label: String,
    /// The camera as stored, on camera rows.
    pub camera: Option<CameraKey>,
    /// The lens, on lens rows.
    pub lens: Option<String>,
    pub counts: KeeperCounts,
    /// Share of photos picked, 0–1.
    pub keeper_rate: f32,
    /// Fewer than `MIN_PHOTOS` photos: too few to compare; listed last.
    pub few_photos: bool,
    /// Photos per focal length in millimetres, most used first (cameras
    /// only; empty for lenses and cameras that record none).
    pub focal_lengths: Vec<Counted<u32>>,
}

/// Result of `library_stats`.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct LibraryStats {
    /// Every photo in the library.
    pub all: KeeperCounts,
    pub keeper_rate: f32,
    /// Most successful first: by keeper rate, then by photos; gear with
    /// few photos last.
    pub cameras: Vec<GearStats>,
    pub lenses: Vec<GearStats>,
    /// The `few_photos` threshold.
    pub min_photos: usize,
}

impl GearStats {
    fn new(label: String, counts: KeeperCounts) -> Self {
        Self {
            label,
            camera: None,
            lens: None,
            counts,
            keeper_rate: counts.keeper_rate(),
            few_photos: counts.photos < MIN_PHOTOS,
            focal_lengths: Vec::new(),
        }
    }
}

impl std::ops::AddAssign for KeeperCounts {
    fn add_assign(&mut self, other: Self) {
        self.photos += other.photos;
        self.picks += other.picks;
        self.rejects += other.rejects;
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
                if c.counts.photos > most_used[i] {
                    most_used[i] = c.counts.photos;
                    g.camera = Some(c.key);
                }
                g.counts += c.counts;
                merge_focal(&mut g.focal_lengths, c.focal_lengths);
            }
            None => {
                most_used.push(c.counts.photos);
                cameras.push(GearStats {
                    camera: Some(c.key),
                    focal_lengths: c.focal_lengths,
                    ..GearStats::new(label, c.counts)
                });
            }
        }
    }
    let mut lenses: Vec<GearStats> = Vec::new();
    for l in usage.lenses {
        let label = l.lens.trim().to_owned();
        match lenses.iter_mut().find(|g| g.label == label) {
            Some(g) => g.counts += l.counts,
            None => lenses.push(GearStats {
                lens: Some(l.lens),
                ..GearStats::new(label, l.counts)
            }),
        }
    }
    for g in cameras.iter_mut().chain(lenses.iter_mut()) {
        // Rates and the threshold follow the merged counts.
        *g = GearStats {
            keeper_rate: g.counts.keeper_rate(),
            few_photos: g.counts.photos < MIN_PHOTOS,
            ..g.clone()
        };
        g.focal_lengths
            .sort_by(|a, b| b.count.cmp(&a.count).then(a.value.cmp(&b.value)));
    }
    rank(&mut cameras);
    rank(&mut lenses);
    LibraryStats {
        all: usage.all,
        keeper_rate: usage.all.keeper_rate(),
        cameras,
        lenses,
        min_photos: MIN_PHOTOS,
    }
}

/// Most successful first; gear with few photos after the rest.
fn rank(gear: &mut [GearStats]) {
    gear.sort_by(|a, b| {
        a.few_photos
            .cmp(&b.few_photos)
            .then(b.keeper_rate.total_cmp(&a.keeper_rate))
            .then(b.counts.photos.cmp(&a.counts.photos))
            .then_with(|| a.label.cmp(&b.label))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counts(photos: usize, picks: usize) -> KeeperCounts {
        KeeperCounts {
            photos,
            picks,
            rejects: 0,
        }
    }

    fn camera(model: &str, counts: KeeperCounts, focal: &[(u32, usize)]) -> CameraUsage {
        CameraUsage {
            key: CameraKey {
                make: "Canon".into(),
                model: model.into(),
            },
            counts,
            focal_lengths: focal
                .iter()
                .map(|&(value, count)| Counted { value, count })
                .collect(),
        }
    }

    #[test]
    fn keeper_rate_counts_picks() {
        assert_eq!(counts(10, 5).keeper_rate(), 0.5);
        assert_eq!(counts(0, 0).keeper_rate(), 0.0);
    }

    #[test]
    fn ranks_by_keeper_rate_with_few_photos_last() {
        let stats = summarize(GearUsage {
            all: counts(250, 80),
            cameras: vec![
                camera("EOS R5", counts(100, 30), &[]),
                camera("EOS R6", counts(100, 40), &[]),
                // 100%, but only 3 photos.
                camera("EOS M50", counts(3, 3), &[]),
                camera("EOS RP", counts(47, 7), &[]),
            ],
            lenses: vec![],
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
        assert!(stats.cameras[3].few_photos);
        assert!(!stats.cameras[0].few_photos);
        assert_eq!(stats.cameras[0].keeper_rate, 0.4);
        assert_eq!(stats.keeper_rate, 80.0 / 250.0);
        assert_eq!(stats.min_photos, MIN_PHOTOS);
    }

    #[test]
    fn equal_rates_rank_the_more_used_gear_first() {
        let stats = summarize(GearUsage {
            all: KeeperCounts::default(),
            cameras: vec![],
            lenses: vec![
                LensUsage {
                    lens: "RF 50mm".into(),
                    counts: counts(40, 10),
                },
                LensUsage {
                    lens: "RF 35mm".into(),
                    counts: counts(80, 20),
                },
            ],
        });
        assert_eq!(stats.lenses[0].lens.as_deref(), Some("RF 35mm"));
        assert_eq!(stats.lenses[0].label, "RF 35mm");
        assert!(stats.lenses[0].camera.is_none());
    }

    #[test]
    fn lists_focal_lengths_most_used_first() {
        let stats = summarize(GearUsage {
            all: KeeperCounts::default(),
            cameras: vec![camera(
                "EOS R5",
                counts(30, 0),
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
            all: KeeperCounts::default(),
            cameras: vec![
                camera("EOS R5", counts(15, 3), &[(35, 10), (50, 5)]),
                camera("Canon EOS R5", counts(10, 4), &[(35, 4), (85, 6)]),
            ],
            lenses: vec![
                LensUsage {
                    lens: "RF50".into(),
                    counts: counts(12, 6),
                },
                LensUsage {
                    lens: "RF50 ".into(),
                    counts: counts(12, 0),
                },
            ],
        });
        assert_eq!(stats.cameras.len(), 1);
        let r5 = &stats.cameras[0];
        assert_eq!(r5.label, "Canon EOS R5");
        assert_eq!(r5.counts, counts(25, 7));
        // Enough photos together, and the rate follows the sum.
        assert!(!r5.few_photos);
        assert_eq!(r5.keeper_rate, 7.0 / 25.0);
        // The more used spelling.
        assert_eq!(r5.camera.as_ref().map(|k| k.model.as_str()), Some("EOS R5"));
        let focal: Vec<(u32, usize)> = r5
            .focal_lengths
            .iter()
            .map(|f| (f.value, f.count))
            .collect();
        assert_eq!(focal, [(35, 14), (85, 6), (50, 5)]);

        assert_eq!(stats.lenses.len(), 1);
        assert_eq!(stats.lenses[0].counts.photos, 24);
        assert!(!stats.lenses[0].few_photos);
    }
}
