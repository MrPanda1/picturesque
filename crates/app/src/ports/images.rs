//! Decoding photos into small upright JPEGs (ADR-0005).

use std::path::Path;

use picturesque_core::media::MediaFormat;
use picturesque_core::metadata::Orientation;

/// Result of rendering an image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rendered {
    /// Size of the written image.
    pub width: u32,
    pub height: u32,
    /// Full size of the source as written (upright, if asked for), when
    /// known. For RAW files this is the size of the embedded preview.
    pub source_size: Option<(u32, u32)>,
}

pub trait ImageDecoder: Send + Sync {
    /// Writes a JPEG of `source` to `dest`, its longest edge at most
    /// `max_edge` pixels (never enlarged). With `upright`, the image is
    /// turned upright: `orientation` is the photo's EXIF orientation,
    /// applied where the decoded pixels are not already upright (RAW
    /// previews). Without it, the stored pixels are kept as they are.
    fn render(
        &self,
        source: &Path,
        format: MediaFormat,
        orientation: Orientation,
        upright: bool,
        max_edge: u32,
        dest: &Path,
    ) -> Result<Rendered, String>;
}
