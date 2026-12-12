//! Checks before anything moves: the photo's files are still in Review
//! as shown, and the drives have room (SRD §9.2).

use std::path::{Path, PathBuf};

use super::{RoutingError, RoutingService, check_unchanged, file_name};

impl RoutingService {
    /// Checks each source still holds the file shown. A file changed or
    /// unreadable fails with `fail` (the photo is still in Review); a file
    /// or the whole Review folder gone (moved, deleted, its drive
    /// unplugged) is refused saying nothing was moved.
    pub(super) fn check_sources(
        &self,
        root: &Path,
        assets: &[&picturesque_core::photo::Asset],
        doing: &str,
        fail: &dyn Fn(String) -> RoutingError,
    ) -> Result<Vec<(PathBuf, u64)>, RoutingError> {
        let refuse = |reason: String| {
            RoutingError::Failed(format!("Could not {doing}: {reason}. Nothing was moved."))
        };
        if !self.fs.exists(root) {
            return Err(refuse(format!(
                "the Review folder `{}` cannot be found; reconnect its drive, then try again",
                root.display()
            )));
        }
        let mut sources = Vec::new();
        for asset in assets {
            let src = root.join(&asset.path);
            if !self.fs.exists(&src) {
                return Err(refuse(format!(
                    "{} is no longer in the Review folder; it was moved or deleted outside the app",
                    file_name(&src)
                )));
            }
            let size = check_unchanged(self.fs.as_ref(), &src, &asset.hash, "the Review folder")
                .map_err(fail)?;
            sources.push((src, size));
        }
        Ok(sources)
    }

    /// Why `needs` (bytes to write into each named folder) do not fit, if
    /// they do not. Folders on one drive share its free space. A drive
    /// whose free space cannot be read is not checked: the copy itself
    /// still fails safely.
    pub(super) fn short_of_space(&self, needs: &[(&str, &Path, u64)]) -> Option<String> {
        let mut drives: Vec<(&str, &Path, u64)> = Vec::new();
        for &(name, dir, bytes) in needs.iter().filter(|n| n.2 > 0) {
            match drives
                .iter_mut()
                .find(|d| self.fs.same_volume(d.1, dir) == Ok(true))
            {
                Some(drive) => drive.2 += bytes,
                None => drives.push((name, dir, bytes)),
            }
        }
        drives.into_iter().find_map(|(name, dir, bytes)| {
            let free = self.fs.available_space(dir).ok()?;
            (free < bytes).then(|| {
                format!(
                    "the drive of the {name} folder `{}` has {} free and this needs {}; free some space there",
                    dir.display(),
                    size(free),
                    size(bytes)
                )
            })
        })
    }
}

/// `bytes` for the operator, as Windows Explorer shows sizes.
fn size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["bytes", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} bytes")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}
