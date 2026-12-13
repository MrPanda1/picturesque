//! Cached thumbnails and previews of photos.
//!
//! Images are keyed by the content hash of the file they are made from,
//! which never changes, and by whether they are turned upright (the
//! `apply_orientation` setting), so cached images never go stale. Bumping
//! [`CACHE_VERSION`] discards every cached image (for example after
//! changing sizes or quality).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use picturesque_core::hash::ContentHash;
use picturesque_core::media::MediaFormat;
use picturesque_core::metadata::Orientation;
use picturesque_core::photo::{PairView, Photo, PhotoId};
use serde::Deserialize;
use ts_rs::TS;

use crate::ports::catalog::{CatalogError, PhotoCatalog};
use crate::ports::fs::FileSystem;
use crate::ports::images::ImageDecoder;
use crate::ports::settings::SettingsStore;

/// Version of the cache layout and rendering settings.
pub const CACHE_VERSION: u32 = 1;

/// The image sizes Picturesque caches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ImageSize {
    /// Grid tiles (longest edge 512 px: sharp at 256 px on high-DPI screens).
    Grid,
    /// Loupe and analysis (longest edge 2048 px).
    Preview,
    /// Full resolution, for 100% zoom; generated only when asked for.
    Full,
}

impl ImageSize {
    pub fn max_edge(self) -> u32 {
        match self {
            Self::Grid => 512,
            Self::Preview => 2048,
            // Rendering never enlarges, so this keeps the source size.
            Self::Full => 65_535,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Grid => "grid",
            Self::Preview => "preview",
            Self::Full => "full",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [Self::Grid, Self::Preview, Self::Full]
            .into_iter()
            .find(|s| s.name() == name)
    }
}

/// Why an image could not be provided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThumbnailError {
    NotFound(PhotoId),
    /// A file outside the catalog is gone or holds other contents now.
    FileGone(PathBuf),
    NoFolder,
    /// The source could not be decoded; the message says why.
    Decode(String),
    Storage(CatalogError),
}

impl std::fmt::Display for ThumbnailError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound(id) => write!(f, "There is no photo {}.", id.0),
            Self::FileGone(path) => write!(
                f,
                "{} is no longer there as it was printed.",
                path.display()
            ),
            Self::NoFolder => f.write_str("No folder is open."),
            Self::Decode(e) => write!(f, "Cannot decode the photo: {e}"),
            Self::Storage(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for ThumbnailError {}

impl From<CatalogError> for ThumbnailError {
    fn from(e: CatalogError) -> Self {
        Self::Storage(e)
    }
}

/// Provides cached images, generating them on first use.
pub struct ThumbnailService {
    catalog: Arc<dyn PhotoCatalog>,
    settings: Arc<dyn SettingsStore>,
    fs: Arc<dyn FileSystem>,
    decoder: Arc<dyn ImageDecoder>,
    cache_dir: PathBuf,
    prefilling: AtomicBool,
    prefill_again: AtomicBool,
    /// Set by [`ThumbnailService::stop`].
    stopped: AtomicBool,
}

impl std::fmt::Debug for ThumbnailService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ThumbnailService")
            .field("cache_dir", &self.cache_dir)
            .finish_non_exhaustive()
    }
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

impl ThumbnailService {
    pub fn new(
        catalog: Arc<dyn PhotoCatalog>,
        settings: Arc<dyn SettingsStore>,
        fs: Arc<dyn FileSystem>,
        decoder: Arc<dyn ImageDecoder>,
        cache_dir: PathBuf,
    ) -> Self {
        Self {
            catalog,
            settings,
            fs,
            decoder,
            cache_dir,
            prefilling: AtomicBool::new(false),
            prefill_again: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
        }
    }

    /// Where the image of `size` for content `hash` is cached; `upright`
    /// images are turned by their EXIF orientation, the others keep the
    /// stored pixels (and have a different file name, so a changed setting
    /// renders them anew and the web view's ETag changes with it).
    pub fn cache_path(&self, hash: &ContentHash, size: ImageSize, upright: bool) -> PathBuf {
        let hex = hash.to_hex();
        let suffix = if upright { "" } else { "-stored" };
        self.cache_dir
            .join(format!("v{CACHE_VERSION}"))
            .join(size.name())
            .join(&hex[..2])
            .join(format!("{hex}{suffix}.jpg"))
    }

    /// Which file of a RAW+JPEG pair is shown, from the settings.
    pub fn pair_view(&self) -> Result<PairView, ThumbnailError> {
        Ok(self.settings.load_settings()?.pair_view)
    }

    /// Whether photos are shown upright (the `apply_orientation` setting).
    pub fn upright(&self) -> Result<bool, ThumbnailError> {
        Ok(self.settings.load_settings()?.apply_orientation)
    }

    /// The cached image of a photo's `view` file, generated if missing,
    /// `upright` or as stored.
    pub fn image(
        &self,
        id: PhotoId,
        size: ImageSize,
        view: PairView,
        upright: bool,
    ) -> Result<PathBuf, ThumbnailError> {
        let photo = self
            .catalog
            .photo(id)?
            .ok_or(ThumbnailError::NotFound(id))?;
        let root = self
            .settings
            .load_settings()?
            .open_folder
            .ok_or(ThumbnailError::NoFolder)?;
        self.ensure(&root, &photo, size, view, upright)
    }

    /// The cached image of a file outside the open folder (a printed
    /// photo in Completed), generated if missing. A file that is gone or
    /// no longer holds `hash` is not rendered: its image would be of
    /// other contents.
    pub fn image_of_file(
        &self,
        path: &Path,
        hash: &ContentHash,
        size: ImageSize,
        upright: bool,
    ) -> Result<PathBuf, ThumbnailError> {
        let cached = self.cache_path(hash, size, upright);
        if self.fs.exists(&cached) {
            return Ok(cached);
        }
        if !matches!(self.fs.hash_file(path), Ok((h, _)) if h == *hash) {
            return Err(ThumbnailError::FileGone(path.to_path_buf()));
        }
        // libvips reads the orientation from the file's own EXIF.
        let (cached, _) = self.render_cached(
            path,
            MediaFormat::Jpeg,
            Orientation::Normal,
            hash,
            size,
            upright,
        )?;
        Ok(cached)
    }

    fn ensure(
        &self,
        root: &Path,
        photo: &Photo,
        size: ImageSize,
        view: PairView,
        upright: bool,
    ) -> Result<PathBuf, ThumbnailError> {
        let asset = photo.assets.shown(view);
        let orientation = photo.metadata.orientation;
        let (path, source_size) = self.render_cached(
            &root.join(&asset.path),
            asset.format,
            orientation,
            &asset.hash,
            size,
            upright,
        )?;
        if photo.metadata.dimensions.is_none()
            && let Some((w, h)) = source_size
        {
            // Stored dimensions are pre-orientation.
            let (w, h) = if upright && orientation.swaps_dimensions() {
                (h, w)
            } else {
                (w, h)
            };
            self.catalog.set_dimensions(photo.id, w, h)?;
        }
        Ok(path)
    }

    /// The cached image of `source` (contents `hash`), rendered if
    /// missing; with the source's size when it was rendered now.
    fn render_cached(
        &self,
        source: &Path,
        format: MediaFormat,
        orientation: Orientation,
        hash: &ContentHash,
        size: ImageSize,
        upright: bool,
    ) -> Result<(PathBuf, Option<(u32, u32)>), ThumbnailError> {
        let path = self.cache_path(hash, size, upright);
        if self.fs.exists(&path) {
            return Ok((path, None));
        }
        let dir = path.parent().expect("cache path has a folder");
        self.fs
            .create_dir_all(dir)
            .map_err(ThumbnailError::Decode)?;
        // Concurrent requests for the same image each write their own temp
        // file; the first rename wins and the others are discarded.
        let tmp = dir.join(format!(
            ".{}.{}.tmp",
            std::process::id(),
            TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let rendered = self
            .decoder
            .render(source, format, orientation, upright, size.max_edge(), &tmp)
            .map_err(|e| {
                let _ = self.fs.remove_file(&tmp);
                ThumbnailError::Decode(e)
            })?;
        // Never remove an existing image: a reader may be about to open it.
        // If another thread got there first, its image is identical.
        if self.fs.rename_no_replace(&tmp, &path).is_err() {
            let _ = self.fs.remove_file(&tmp);
        }
        Ok((path, rendered.source_size))
    }

    /// Generates grid images for every photo that lacks one, on background
    /// threads. Does nothing if a prefill is already running.
    pub fn prefill_in_background(self: &Arc<Self>) {
        if self.stopped.load(Ordering::Acquire) {
            return;
        }
        // A request while a pass runs makes it run once more, so photos
        // imported meanwhile are not missed.
        self.prefill_again.store(true, Ordering::Release);
        if self.prefilling.swap(true, Ordering::AcqRel) {
            return;
        }
        let service = Arc::clone(self);
        std::thread::spawn(move || {
            loop {
                while service.prefill_again.swap(false, Ordering::AcqRel) {
                    service.prefill();
                }
                service.prefilling.store(false, Ordering::Release);
                // A request that came in just now, after the last check.
                if !service.prefill_again.load(Ordering::Acquire)
                    || service.prefilling.swap(true, Ordering::AcqRel)
                {
                    break;
                }
            }
        });
    }

    /// Stops background prefilling after the images being made now.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
    }

    /// Waits until a background prefill, if any, has finished (tests and
    /// tools).
    pub fn wait_for_prefill(&self) {
        while self.prefilling.load(Ordering::Acquire) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// Whether the disk holding the cache is (nearly) full, so images
    /// cannot be written.
    pub fn cache_full(&self) -> bool {
        const RESERVE: u64 = 64 * 1024 * 1024;
        self.fs
            .available_space(&self.cache_dir)
            .is_ok_and(|free| free < RESERVE)
    }

    /// Whether the photo's grid thumbnail of its `view` file exists.
    pub fn has_grid(&self, photo: &Photo, view: PairView, upright: bool) -> bool {
        self.fs
            .exists(&self.cache_path(&photo.assets.shown(view).hash, ImageSize::Grid, upright))
    }

    /// Generates missing grid images of the files the settings show, in
    /// parallel; returns how many were generated. Photos that fail to
    /// decode are skipped.
    pub fn prefill(&self) -> usize {
        let Ok(settings) = self.settings.load_settings() else {
            return 0;
        };
        let (Some(root), view, upright) = (
            settings.open_folder,
            settings.pair_view,
            settings.apply_orientation,
        ) else {
            return 0;
        };
        let Ok(photos) = self.catalog.all_photos() else {
            return 0;
        };
        let missing: Vec<&Photo> = photos
            .iter()
            .filter(|p| !self.has_grid(p, view, upright))
            .collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let done = std::sync::atomic::AtomicUsize::new(0);
        let workers = std::thread::available_parallelism()
            .map_or(2, |n| n.get())
            .clamp(1, 4);
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    loop {
                        if self.stopped.load(Ordering::Acquire) {
                            break;
                        }
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(photo) = missing.get(i) else { break };
                        if self
                            .ensure(&root, photo, ImageSize::Grid, view, upright)
                            .is_ok()
                        {
                            done.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                });
            }
        });
        done.into_inner()
    }
}

#[cfg(test)]
mod tests;
