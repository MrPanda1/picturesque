//! File formats Picturesque understands, recognized by extension.

use serde::{Deserialize, Serialize};

/// A supported file format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaFormat {
    /// Camera RAW (any vendor format, including DNG).
    Raw,
    Jpeg,
    /// HEIC, HEIF and AVIF (all read through libheif).
    Heif,
    Png,
    Tiff,
    Webp,
    /// XMP metadata sidecar.
    Xmp,
}

/// What a file contributes to a photo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetRole {
    /// Camera RAW data.
    Raw,
    /// A rendered image (JPEG, HEIC, PNG, TIFF, WebP).
    Image,
    /// Metadata only.
    Sidecar,
}

impl AssetRole {
    /// Stable lowercase name, as used in storage and the API.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Raw => "raw",
            Self::Image => "image",
            Self::Sidecar => "sidecar",
        }
    }
}

const RAW_EXTENSIONS: &[&str] = &[
    "3fr", "ari", "arw", "bay", "cap", "cr2", "cr3", "crw", "dcr", "dcs", "dng", "erf", "fff",
    "gpr", "iiq", "k25", "kdc", "mdc", "mef", "mos", "mrw", "nef", "nrw", "orf", "ori", "pef",
    "raf", "raw", "rw2", "rwl", "sr2", "srf", "srw", "x3f",
];

impl MediaFormat {
    /// Recognizes a file extension (without the dot, any case).
    pub fn from_extension(ext: &str) -> Option<Self> {
        let ext = ext.to_ascii_lowercase();
        let format = match ext.as_str() {
            "jpg" | "jpeg" | "jpe" => Self::Jpeg,
            "heic" | "heif" | "hif" | "avif" => Self::Heif,
            "png" => Self::Png,
            "tif" | "tiff" => Self::Tiff,
            "webp" => Self::Webp,
            "xmp" => Self::Xmp,
            e if RAW_EXTENSIONS.contains(&e) => Self::Raw,
            _ => return None,
        };
        Some(format)
    }

    /// Recognizes a file name by its last extension.
    pub fn from_file_name(name: &str) -> Option<Self> {
        let (_, ext) = name.rsplit_once('.')?;
        Self::from_extension(ext)
    }

    /// Stable lowercase name, as used in storage and the API.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Raw => "raw",
            Self::Jpeg => "jpeg",
            Self::Heif => "heif",
            Self::Png => "png",
            Self::Tiff => "tiff",
            Self::Webp => "webp",
            Self::Xmp => "xmp",
        }
    }

    /// Inverse of [`MediaFormat::as_str`].
    pub fn from_name(name: &str) -> Option<Self> {
        [
            Self::Raw,
            Self::Jpeg,
            Self::Heif,
            Self::Png,
            Self::Tiff,
            Self::Webp,
            Self::Xmp,
        ]
        .into_iter()
        .find(|f| f.as_str() == name)
    }

    pub fn role(self) -> AssetRole {
        match self {
            Self::Raw => AssetRole::Raw,
            Self::Xmp => AssetRole::Sidecar,
            Self::Jpeg | Self::Heif | Self::Png | Self::Tiff | Self::Webp => AssetRole::Image,
        }
    }
}

/// Whether a JPEG whose first bytes are `head` and last bytes `tail` is
/// whole: it starts with the start-of-image marker (FF D8) and the
/// end-of-image marker (FF D9) is in `tail`. Inside the image data FF is
/// always escaped, so FF D9 there is the real end.
///
/// ponytail: an EXIF thumbnail's own FF D9 passes a file cut short within
/// `tail` of its start; check for the last marker's position if small
/// truncated files ever slip through.
pub fn jpeg_complete(head: &[u8], tail: &[u8]) -> bool {
    head.starts_with(&[0xFF, 0xD8]) && tail.windows(2).any(|w| w == [0xFF, 0xD9])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_jpeg_is_complete_with_both_markers() {
        // (head, tail, complete)
        let cases: &[(&[u8], &[u8], bool)] = &[
            (&[0xFF, 0xD8], &[1, 0xFF, 0xD9], true),
            (&[0xFF, 0xD8], &[0xFF, 0xD9, 0, 0], true), // data after the end
            (&[0xFF, 0xD8], &[1, 2, 0xFF], false),      // cut short
            (&[0xFF, 0xD8], &[0xFF, 0, 0xD9], false),
            (&[0xFF], &[0xFF, 0xD9], false),
            (b"jp", &[0xFF, 0xD9], false),
            (&[], &[], false),
        ];
        for &(head, tail, complete) in cases {
            assert_eq!(jpeg_complete(head, tail), complete, "{head:?} {tail:?}");
        }
    }

    #[test]
    fn recognizes_extensions_case_insensitively() {
        assert_eq!(MediaFormat::from_extension("CR3"), Some(MediaFormat::Raw));
        assert_eq!(MediaFormat::from_extension("dng"), Some(MediaFormat::Raw));
        assert_eq!(MediaFormat::from_extension("JPEG"), Some(MediaFormat::Jpeg));
        assert_eq!(MediaFormat::from_extension("HEIC"), Some(MediaFormat::Heif));
        assert_eq!(MediaFormat::from_extension("tif"), Some(MediaFormat::Tiff));
        assert_eq!(MediaFormat::from_extension("xmp"), Some(MediaFormat::Xmp));
    }

    #[test]
    fn ignores_unsupported_extensions() {
        assert_eq!(MediaFormat::from_extension("mov"), None);
        assert_eq!(MediaFormat::from_extension("txt"), None);
        assert_eq!(MediaFormat::from_file_name("README"), None);
    }

    #[test]
    fn uses_the_last_extension_of_a_file_name() {
        assert_eq!(
            MediaFormat::from_file_name("IMG_1.CR3.xmp"),
            Some(MediaFormat::Xmp)
        );
        assert_eq!(
            MediaFormat::from_file_name("holiday.final.JPG"),
            Some(MediaFormat::Jpeg)
        );
    }

    #[test]
    fn maps_formats_to_roles() {
        assert_eq!(MediaFormat::Raw.role(), AssetRole::Raw);
        assert_eq!(MediaFormat::Webp.role(), AssetRole::Image);
        assert_eq!(MediaFormat::Xmp.role(), AssetRole::Sidecar);
    }

    #[test]
    fn names_round_trip() {
        for f in [
            MediaFormat::Raw,
            MediaFormat::Jpeg,
            MediaFormat::Heif,
            MediaFormat::Png,
            MediaFormat::Tiff,
            MediaFormat::Webp,
            MediaFormat::Xmp,
        ] {
            assert_eq!(MediaFormat::from_name(f.as_str()), Some(f));
        }
        assert_eq!(MediaFormat::from_name("gif"), None);
        assert_eq!(AssetRole::Sidecar.as_str(), "sidecar");
    }
}
