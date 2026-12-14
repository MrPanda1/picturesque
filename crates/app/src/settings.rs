//! User settings: the station's folders, printing, series, ranking and
//! how photos are shown.

mod folders;

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use picturesque_core::photo::PairView;
use picturesque_core::ranking::RankWeights;
use picturesque_core::series::SeriesThresholds;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::ports::catalog::CatalogError;
use crate::ports::fs::FileSystem;
use crate::ports::settings::SettingsStore;

pub use folders::{CopySettings, check_review};

/// User settings. Missing fields in stored settings take their defaults,
/// and fields no longer known (settings of removed features) are ignored,
/// so settings can change without a migration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct Settings {
    /// When photos form a series.
    pub series: SeriesSettings,
    /// How the best photo of a series is chosen.
    pub ranking: RankingSettings,
    /// Watched import folders.
    pub import: ImportSettings,
    /// First-run help already shown.
    pub onboarding: OnboardingSettings,
    /// The printer's paper (and ink) pack: prints per pack and how many
    /// were left when last set (ADR-0024).
    pub paper: PaperSettings,
    /// The folder being reviewed in place, reopened at startup; `None`
    /// while no folder is open (ADR-0013).
    #[ts(type = "string | null")]
    pub open_folder: Option<PathBuf>,
    /// Folders culled in place, most recently opened first.
    pub recent_folders: Vec<RecentFolder>,
    /// Which file of a RAW+JPEG pair the grid and loupe show.
    #[ts(type = "\"image\" | \"raw\"")]
    pub pair_view: PairView,
    /// Where print copies are written for the printer software; `None`
    /// until chosen. The Review folder is `open_folder`.
    #[ts(type = "string | null")]
    pub print_folder: Option<PathBuf>,
    /// Where rejected originals go; `None` until chosen.
    #[ts(type = "string | null")]
    pub reject_folder: Option<PathBuf>,
    /// Where printed originals go; `None` until chosen.
    #[ts(type = "string | null")]
    pub completed_folder: Option<PathBuf>,
    /// Where print copies are written and checked before they are moved
    /// into Print: on Print's volume, outside the other folders. `None`
    /// until chosen.
    #[ts(type = "string | null")]
    pub staging_folder: Option<PathBuf>,
    /// How many copies a print makes.
    pub copies: CopySettings,
    /// Move to the next photo after printing or rejecting.
    pub auto_advance: bool,
    /// Ask before rejecting a photo.
    pub confirm_reject: bool,
    /// Ask how many copies before printing, starting from the copy count
    /// shown on the Review screen.
    pub confirm_copies: bool,
    /// Printing a photo also rejects the other photos of its series; the
    /// print dialog's checkbox starts from this (ADR-0023).
    pub reject_rest: bool,
    /// Show photos upright from their EXIF orientation; off shows the
    /// stored pixels as they are. Originals are never changed.
    pub apply_orientation: bool,
    /// Reopen the Review folder at startup; off starts with no folder
    /// open, the folder still first in `recent_folders`.
    pub reopen_last_folder: bool,
    /// Open the window maximised (desktop app only).
    pub start_maximized: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            series: SeriesSettings::default(),
            ranking: RankingSettings::default(),
            import: ImportSettings::default(),
            onboarding: OnboardingSettings::default(),
            paper: PaperSettings::default(),
            open_folder: None,
            recent_folders: Vec::new(),
            pair_view: PairView::default(),
            print_folder: None,
            reject_folder: None,
            completed_folder: None,
            staging_folder: None,
            copies: CopySettings::default(),
            auto_advance: true,
            confirm_reject: false,
            confirm_copies: true,
            reject_rest: true,
            apply_orientation: true,
            reopen_last_folder: true,
            start_maximized: true,
        }
    }
}

/// A folder culled in place, for the list of recent folders.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RecentFolder {
    #[ts(type = "string")]
    pub path: PathBuf,
    /// When it was last opened, in seconds since the Unix epoch.
    #[ts(type = "number")]
    pub opened_at: i64,
}

/// First-run guidance the user has seen (`docs/getting-started`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct OnboardingSettings {
    /// The culling tour was finished or skipped.
    pub tour_done: bool,
}

/// The printer's paper pack (ADR-0024). Prints left are `left` minus the
/// paper used since it was set: the journal's total now less `used_then`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct PaperSettings {
    /// Prints one pack of paper and ink makes, 1–9999.
    pub per_pack: u32,
    /// Prints left when the count was last set.
    pub left: u32,
    /// Paper the journal had counted as used when the count was set.
    #[ts(type = "number")]
    pub used_then: i64,
}

impl Default for PaperSettings {
    fn default() -> Self {
        Self {
            per_pack: 150,
            left: 150,
            used_then: 0,
        }
    }
}

/// Import settings for the open folder (ADR-0018).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct ImportSettings {
    /// How often watched folders are scanned again, in minutes, 0–1440;
    /// 0 rescans only when the folder reports a change.
    pub rescan_minutes: u32,
}

impl Default for ImportSettings {
    fn default() -> Self {
        Self { rescan_minutes: 5 }
    }
}

/// How much each score counts when choosing the best photo of a series
/// (`docs/features/series.rst`). Only the ratios matter.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct RankingSettings {
    pub sharpness: f64,
    pub exposure: f64,
    pub noise: f64,
}

impl Default for RankingSettings {
    fn default() -> Self {
        // RankWeights::default(), written as f64 so it serializes exactly.
        Self {
            sharpness: 0.6,
            exposure: 0.3,
            noise: 0.1,
        }
    }
}

impl RankingSettings {
    pub fn weights(self) -> RankWeights {
        RankWeights {
            sharpness: self.sharpness as f32,
            exposure: self.exposure as f32,
            noise: self.noise as f32,
        }
    }
}

/// When photos form a series (`docs/features/series.rst`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct SeriesSettings {
    /// Longest pause between consecutive shots of a series, 1–3600 s.
    pub max_gap_seconds: u32,
    /// Most perceptual-hash bits a photo may differ from the series'
    /// latest photos, 0–32.
    pub max_distance: u32,
}

impl Default for SeriesSettings {
    fn default() -> Self {
        let d = SeriesThresholds::default();
        Self {
            max_gap_seconds: d.max_gap_seconds,
            max_distance: d.max_distance,
        }
    }
}

impl SeriesSettings {
    pub fn thresholds(self) -> SeriesThresholds {
        SeriesThresholds {
            max_gap_seconds: self.max_gap_seconds,
            max_distance: self.max_distance,
        }
    }
}

/// A change to some settings; absent fields are left as they are. A
/// folder given as `null` is cleared.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
#[ts(export)]
pub struct SettingsUpdate {
    #[ts(optional)]
    pub series: Option<SeriesSettings>,
    #[ts(optional)]
    pub ranking: Option<RankingSettings>,
    #[ts(optional)]
    pub import: Option<ImportSettings>,
    #[ts(optional)]
    pub onboarding: Option<OnboardingSettings>,
    /// Prints per pack of paper, 1–9999. The count left is set with
    /// `set_paper_left`.
    #[ts(optional)]
    pub paper_per_pack: Option<u32>,
    #[ts(type = "\"image\" | \"raw\"", optional)]
    pub pair_view: Option<PairView>,
    #[serde(with = "folders::present")]
    #[ts(type = "string | null", optional)]
    pub print_folder: Option<Option<PathBuf>>,
    #[serde(with = "folders::present")]
    #[ts(type = "string | null", optional)]
    pub reject_folder: Option<Option<PathBuf>>,
    #[serde(with = "folders::present")]
    #[ts(type = "string | null", optional)]
    pub completed_folder: Option<Option<PathBuf>>,
    #[serde(with = "folders::present")]
    #[ts(type = "string | null", optional)]
    pub staging_folder: Option<Option<PathBuf>>,
    #[ts(optional)]
    pub copies: Option<CopySettings>,
    #[ts(optional)]
    pub auto_advance: Option<bool>,
    #[ts(optional)]
    pub confirm_reject: Option<bool>,
    #[ts(optional)]
    pub confirm_copies: Option<bool>,
    #[ts(optional)]
    pub reject_rest: Option<bool>,
    #[ts(optional)]
    pub apply_orientation: Option<bool>,
    #[ts(optional)]
    pub reopen_last_folder: Option<bool>,
    #[ts(optional)]
    pub start_maximized: Option<bool>,
}

/// Why settings could not be read or changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsError {
    /// The requested change is not valid; the message says why and what to do.
    Invalid(String),
    Storage(CatalogError),
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(msg) => f.write_str(msg),
            Self::Storage(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for SettingsError {}

impl From<CatalogError> for SettingsError {
    fn from(e: CatalogError) -> Self {
        Self::Storage(e)
    }
}

/// Reads and validates changes to [`Settings`].
pub struct SettingsService {
    store: Arc<dyn SettingsStore>,
    fs: Arc<dyn FileSystem>,
}

impl fmt::Debug for SettingsService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SettingsService").finish_non_exhaustive()
    }
}

impl SettingsService {
    pub fn new(store: Arc<dyn SettingsStore>, fs: Arc<dyn FileSystem>) -> Self {
        Self { store, fs }
    }

    pub fn get(&self) -> Result<Settings, SettingsError> {
        Ok(self.store.load_settings()?)
    }

    /// Validates and saves `update`, returning the resulting settings.
    /// Nothing is saved if any field is invalid.
    pub fn update(&self, update: SettingsUpdate) -> Result<Settings, SettingsError> {
        let mut settings = self.store.load_settings()?;
        if let Some(series) = update.series {
            if !(1..=3600).contains(&series.max_gap_seconds) {
                return Err(SettingsError::Invalid(format!(
                    "The longest pause in a series must be 1–3600 seconds, got {}.",
                    series.max_gap_seconds
                )));
            }
            if series.max_distance > 32 {
                return Err(SettingsError::Invalid(format!(
                    "The similarity limit for series must be 0–32, got {}.",
                    series.max_distance
                )));
            }
            settings.series = series;
        }
        if let Some(ranking) = update.ranking {
            if !ranking.weights().is_valid() {
                return Err(SettingsError::Invalid(
                    "Ranking weights must be zero or more, and at least one must be above zero."
                        .into(),
                ));
            }
            settings.ranking = ranking;
        }
        if let Some(import) = update.import {
            if import.rescan_minutes > 1440 {
                return Err(SettingsError::Invalid(format!(
                    "Watched folders must be rescanned at least once a day (0–1440 minutes), got {}.",
                    import.rescan_minutes
                )));
            }
            settings.import = import;
        }
        if let Some(onboarding) = update.onboarding {
            settings.onboarding = onboarding;
        }
        if let Some(n) = update.paper_per_pack {
            if !(1..=9999).contains(&n) {
                return Err(SettingsError::Invalid(format!(
                    "Prints per pack of paper must be 1–9999, got {n}."
                )));
            }
            settings.paper.per_pack = n;
        }
        if let Some(view) = update.pair_view {
            settings.pair_view = view;
        }
        if let Some(copies) = update.copies {
            settings.copies = copies.validate()?;
        }
        if let Some(on) = update.auto_advance {
            settings.auto_advance = on;
        }
        if let Some(on) = update.confirm_reject {
            settings.confirm_reject = on;
        }
        if let Some(on) = update.confirm_copies {
            settings.confirm_copies = on;
        }
        if let Some(on) = update.reject_rest {
            settings.reject_rest = on;
        }
        if let Some(on) = update.apply_orientation {
            settings.apply_orientation = on;
        }
        if let Some(on) = update.reopen_last_folder {
            settings.reopen_last_folder = on;
        }
        if let Some(on) = update.start_maximized {
            settings.start_maximized = on;
        }
        folders::apply(
            &mut settings,
            folders::FolderUpdate {
                print: update.print_folder,
                reject: update.reject_folder,
                completed: update.completed_folder,
                staging: update.staging_folder,
            },
            self.fs.as_ref(),
        )?;
        self.store.save_settings(&settings)?;
        Ok(settings)
    }
}

#[cfg(test)]
pub(crate) mod tests;
