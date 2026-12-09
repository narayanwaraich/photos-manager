pub mod derivatives;
pub mod queue;
pub mod vips;

use std::fmt;
use std::path::Path;
use std::str::FromStr;
use thiserror::Error;

pub const MAX_DECODE_PIXELS: u64 = 200_000_000;
pub const PROCESSOR_VERSION: i64 = 1;

#[derive(Debug, Error)]
pub enum ImageProcessorError {
    #[error("Image processing error: {0}")]
    Processing(String),
    #[error("Input file not found: {0}")]
    FileNotFound(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Safe, non-leaking error classification for on-demand derivative generation (spec §7.1, D28).
/// Carries no paths and no libvips error text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum DerivativeGenError {
    #[error("Original file cannot be accessed")]
    OriginalUnreadable,
    #[error("Image dimensions exceed safety limit")]
    TooManyPixels,
    #[error("Image failed to decode")]
    DecodeFailed,
    #[error("Cache write failed")]
    IoFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DerivativeKind {
    ThumbGrid,
    Preview,
    /// Internal-only cached JPEG extracted from a Tier 1 RAW file; never served over `asset-thumb`.
    RawPreview,
}

impl DerivativeKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::ThumbGrid => "thumb_grid",
            Self::Preview => "preview",
            Self::RawPreview => "raw_preview",
        }
    }

    pub fn extension(&self) -> &'static str {
        match self {
            Self::RawPreview => "jpg",
            Self::ThumbGrid | Self::Preview => "webp",
        }
    }

    pub fn max_edge(&self) -> u32 {
        match self {
            Self::ThumbGrid => 256,
            Self::Preview | Self::RawPreview => 2048,
        }
    }

    pub fn quality(&self) -> i32 {
        match self {
            Self::ThumbGrid => 80,
            Self::Preview | Self::RawPreview => 85,
        }
    }

    pub fn options(&self) -> ThumbnailGenOptions {
        ThumbnailGenOptions {
            max_edge: self.max_edge(),
            quality: self.quality(),
        }
    }
}

impl fmt::Display for DerivativeKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl FromStr for DerivativeKind {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "thumb_grid" => Ok(Self::ThumbGrid),
            "preview" => Ok(Self::Preview),
            _ => Err(()),
        }
    }
}

#[cfg(test)]
mod kind_tests {
    use super::*;

    #[test]
    fn raw_preview_kind_is_internal_only_and_rejected_by_url_parser() {
        assert_eq!(DerivativeKind::RawPreview.as_str(), "raw_preview");
        assert_eq!(DerivativeKind::RawPreview.extension(), "jpg");
        assert!(DerivativeKind::from_str("raw_preview").is_err());
        assert_eq!(
            DerivativeKind::from_str("thumb_grid"),
            Ok(DerivativeKind::ThumbGrid)
        );
        assert_eq!(
            DerivativeKind::from_str("preview"),
            Ok(DerivativeKind::Preview)
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThumbnailGenOptions {
    pub max_edge: u32,
    pub quality: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThumbnailResult {
    pub width: u32,
    pub height: u32,
}

/// Enforces the spec §7.1 200-megapixel safety limit before full pixel decoding.
pub fn check_pixel_limit(width: u32, height: u32) -> Result<(), DerivativeGenError> {
    if width == 0 || height == 0 {
        return Err(DerivativeGenError::DecodeFailed);
    }
    let pixels = u64::from(width).saturating_mul(u64::from(height));
    if pixels > MAX_DECODE_PIXELS {
        return Err(DerivativeGenError::TooManyPixels);
    }
    Ok(())
}

/// ImageProcessor trait (spec §3.3) for thumbnails, resize, and orientation correction.
pub trait ImageProcessor: Send + Sync {
    /// Reads input_path, applies EXIF orientation upright, and writes a WebP thumbnail
    /// to output_path where the longest edge does not exceed max_edge.
    fn generate_thumbnail(
        &self,
        input_path: &Path,
        output_path: &Path,
        max_edge: u32,
    ) -> Result<ThumbnailResult, ImageProcessorError>;

    /// Reads header dimensions, enforces the 200 MP cap, generates a sRGB upright WebP
    /// derivative with metadata stripped, fsyncs a temporary `.webp` file, and atomically
    /// renames it onto `output_path`. Never exposes paths or libvips text in errors.
    fn generate_derivative_atomic(
        &self,
        input_path: &Path,
        output_path: &Path,
        options: ThumbnailGenOptions,
    ) -> Result<ThumbnailResult, DerivativeGenError>;

    /// Queries whether a particular loader operation (e.g. "jpegload", "pngload", "heifload") is supported.
    fn is_loader_supported(&self, loader: &str) -> bool;

    /// Returns list of supported standard image loader codecs at runtime.
    fn query_supported_loaders(&self) -> Vec<String>;
}
