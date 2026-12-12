//! The station's output folders and printing settings (SRD §3, §11), and
//! the rules that keep the four folders (and the staging folder) apart.

use std::path::{Path, PathBuf};

use picturesque_core::paths::{Relation, relation};
use serde::{Deserialize, Deserializer, Serialize};
use ts_rs::TS;

use super::{Settings, SettingsError};
use crate::ports::fs::{FileSystem, is_absolute};

/// How many copies a print makes (SRD §6.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct CopySettings {
    /// Copies each photo starts with, 1 to `max`.
    pub default: u32,
    /// Most copies of one photo, 1–99.
    pub max: u32,
}

impl Default for CopySettings {
    fn default() -> Self {
        Self {
            default: 1,
            max: 99,
        }
    }
}

impl CopySettings {
    pub(super) fn validate(self) -> Result<Self, SettingsError> {
        if !(1..=99).contains(&self.max) {
            return Err(SettingsError::Invalid(format!(
                "The maximum number of copies must be 1–99, got {}.",
                self.max
            )));
        }
        if !(1..=self.max).contains(&self.default) {
            return Err(SettingsError::Invalid(format!(
                "The default number of copies must be 1–{} (the maximum), got {}.",
                self.max, self.default
            )));
        }
        Ok(self)
    }
}

/// Reads a field that may be present as `null`: absent stays `None`
/// (unchanged, through `#[serde(default)]`), `null` becomes `Some(None)`
/// (cleared).
pub(super) mod present {
    use super::{Deserialize, Deserializer};

    pub fn deserialize<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
    where
        D: Deserializer<'de>,
        T: Deserialize<'de>,
    {
        T::deserialize(d).map(Some)
    }
}

/// Changes to the output folders: `None` leaves one as it is,
/// `Some(None)` clears it.
pub(super) struct FolderUpdate {
    pub print: Option<Option<PathBuf>>,
    pub reject: Option<Option<PathBuf>>,
    pub completed: Option<Option<PathBuf>>,
    pub staging: Option<Option<PathBuf>>,
}

/// Applies `update` to `settings` if the resulting folders are valid:
/// every newly chosen folder is an absolute path to a writable folder, no
/// two of Review, Print, Reject, Completed and Staging are the same or
/// inside one another, and Staging is on Print's volume.
pub(super) fn apply(
    settings: &mut Settings,
    update: FolderUpdate,
    fs: &dyn FileSystem,
) -> Result<(), SettingsError> {
    if update.print.is_none()
        && update.reject.is_none()
        && update.completed.is_none()
        && update.staging.is_none()
    {
        return Ok(());
    }
    let mut next = settings.clone();
    for (name, change, slot) in [
        ("Print", update.print, &mut next.print_folder),
        ("Reject", update.reject, &mut next.reject_folder),
        ("Completed", update.completed, &mut next.completed_folder),
        ("Staging", update.staging, &mut next.staging_folder),
    ] {
        let Some(folder) = change else { continue };
        if let Some(path) = &folder {
            check_output(name, path, fs)?;
        }
        *slot = folder;
    }
    apart(&named(&next, next.open_folder.as_deref())).map_err(SettingsError::Invalid)?;
    if let (Some(print), Some(staging)) = (&next.print_folder, &next.staging_folder) {
        let same = fs.same_volume(print, staging).map_err(|reason| {
            SettingsError::Invalid(format!(
                "Cannot tell whether the Staging folder `{}` is on the same drive as the Print folder `{}`: {reason}.",
                staging.display(),
                print.display()
            ))
        })?;
        if !same {
            return Err(SettingsError::Invalid(format!(
                "The Staging folder `{}` must be on the same drive as the Print folder `{}`, so print copies appear in Print complete. Choose a Staging folder on that drive.",
                staging.display(),
                print.display()
            )));
        }
    }
    *settings = next;
    Ok(())
}

/// Whether `review` can be opened as the Review folder next to the
/// output folders in `settings`.
pub fn check_review(review: &Path, settings: &Settings) -> Result<(), String> {
    apart(&named(settings, Some(review)))
        .map_err(|e| format!("{e} Open another folder, or change the folders in Settings."))
}

fn check_output(name: &str, path: &Path, fs: &dyn FileSystem) -> Result<(), SettingsError> {
    if !is_absolute(path) {
        return Err(SettingsError::Invalid(format!(
            "The {name} folder must be a full path, such as `D:\\{name}`; got `{}`.",
            path.display()
        )));
    }
    fs.probe_writable_dir(path).map_err(|reason| {
        SettingsError::Invalid(format!(
            "The {name} folder `{}` cannot be used: {reason}. Choose an existing folder you can write to.",
            path.display()
        ))
    })
}

fn named<'a>(settings: &'a Settings, review: Option<&'a Path>) -> Vec<(&'static str, &'a Path)> {
    [
        ("Review", review),
        ("Print", settings.print_folder.as_deref()),
        ("Reject", settings.reject_folder.as_deref()),
        ("Completed", settings.completed_folder.as_deref()),
        ("Staging", settings.staging_folder.as_deref()),
    ]
    .into_iter()
    .filter_map(|(name, path)| path.map(|p| (name, p)))
    .collect()
}

/// Fails if two of `folders` are the same or one is inside another.
fn apart(folders: &[(&str, &Path)]) -> Result<(), String> {
    let ignore_case = cfg!(windows);
    for (i, &(a, pa)) in folders.iter().enumerate() {
        for &(b, pb) in &folders[i + 1..] {
            let (outer, inner) = match relation(pa, pb, ignore_case) {
                Relation::Apart => continue,
                Relation::Same => {
                    return Err(format!(
                        "The {a} and {b} folders must be different folders; both are `{}`.",
                        pa.display()
                    ));
                }
                Relation::Inside => ((b, pb), (a, pa)),
                Relation::Contains => ((a, pa), (b, pb)),
            };
            return Err(format!(
                "The {} folder `{}` is inside the {} folder `{}`. Choose folders that are not inside one another.",
                inner.0,
                inner.1.display(),
                outer.0,
                outer.1.display()
            ));
        }
    }
    Ok(())
}
