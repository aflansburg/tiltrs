//! Decoding with metadata.

use std::fs::File;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits};

use crate::error::{Error, Result};
use crate::exif;
use crate::format::Format;
use crate::geometry::Size;
use crate::source::{self, Fingerprint};

/// A decoded full-resolution image, upright, with the metadata to carry over.
/// `Send + Sync`; share it with `Arc`.
#[derive(Debug)]
pub struct LoadedImage {
    pub(crate) path: PathBuf,
    pub(crate) format: Format,
    pub(crate) pixels: DynamicImage,
    pub(crate) exif: Option<Vec<u8>>,
    pub(crate) icc: Option<Vec<u8>>,
    pub(crate) source_was_upright: bool,
    /// The source has metadata that a re-encode cannot carry.
    pub(crate) loses_metadata: bool,
    /// The source may hold a location, so its bytes must not be copied.
    pub(crate) may_have_gps: bool,
    pub(crate) overwrite_block: Option<&'static str>,
    pub(crate) fingerprint: Fingerprint,
}

impl LoadedImage {
    /// Path of the source file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Format of the source file.
    pub fn format(&self) -> Format {
        self.format
    }

    /// Size of the upright image `U`.
    pub fn size(&self) -> Size {
        Size::new(self.pixels.width(), self.pixels.height())
    }

    /// Downscaled copy of `U` (no quarter turns, no rotation, no crop). The
    /// longest edge is at most `max_edge`; never upscaled.
    pub fn preview(&self, max_edge: u32) -> Preview {
        let (w, h) = (self.pixels.width(), self.pixels.height());
        let max_edge = max_edge.max(1);
        let longest = w.max(h);
        let rgba = if longest <= max_edge {
            self.pixels.to_rgba8()
        } else {
            let scale = f64::from(max_edge) / f64::from(longest);
            let nw = ((f64::from(w) * scale).round() as u32).clamp(1, max_edge);
            let nh = ((f64::from(h) * scale).round() as u32).clamp(1, max_edge);
            self.pixels
                .resize_exact(nw, nh, FilterType::Triangle)
                .to_rgba8()
        };
        Preview {
            width: rgba.width(),
            height: rgba.height(),
            rgba: rgba.into_raw(),
        }
    }
}

/// RGBA8, straight (non-premultiplied) alpha, row-major, `width * height * 4` bytes.
#[derive(Debug, Clone)]
pub struct Preview {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Pixel bytes.
    pub rgba: Vec<u8>,
}

/// Decode `path`, apply the EXIF orientation, keep EXIF (orientation reset to 1)
/// and the ICC profile. The format comes from the file content; the extension
/// is the fallback.
pub fn load(path: &Path) -> Result<LoadedImage> {
    let io_err = |source| Error::Io {
        path: path.to_path_buf(),
        source,
    };
    let decode_err = |source| Error::Decode {
        path: path.to_path_buf(),
        source,
    };
    let mut file = File::open(path).map_err(io_err)?;
    let fingerprint = Fingerprint::of(&file.metadata().map_err(io_err)?);
    let mut data = Vec::new();
    file.read_to_end(&mut data).map_err(io_err)?;

    let unsupported = || Error::UnsupportedFormat {
        path: path.to_path_buf(),
    };
    let mut reader = ImageReader::new(Cursor::new(data.as_slice()))
        .with_guessed_format()
        .map_err(io_err)?;
    let format = match reader.format() {
        Some(f) => Format::from_image_format(f),
        None => Format::from_path(path),
    }
    .ok_or_else(unsupported)?;
    reader.set_format(format.to_image_format());

    let mut decoder = reader.into_decoder().map_err(decode_err)?;
    Limits::default()
        .reserve(decoder.total_bytes())
        .map_err(decode_err)?;
    // Metadata errors are not fatal; the pixels decide whether the file loads.
    let mut exif = decoder
        .exif_metadata()
        .ok()
        .flatten()
        .map(exif::strip_prefix)
        .filter(|b| !b.is_empty());
    let xmp = decoder.xmp_metadata().ok().flatten();
    let decoder_icc = decoder.icc_profile().ok().flatten();
    let orientation = exif
        .as_deref_mut()
        .and_then(Orientation::remove_from_exif_chunk)
        .or_else(|| decoder.orientation().ok())
        .unwrap_or(Orientation::NoTransforms);
    let mut pixels = DynamicImage::from_decoder(decoder).map_err(decode_err)?;
    pixels.apply_orientation(orientation);

    let inspection = source::inspect(format, &data);
    let source_icc = decoder_icc.or(inspection.icc).filter(|b| !b.is_empty());
    let had_icc = source_icc.is_some();
    let icc = source_icc.filter(|b| source::icc_matches(b, pixels.color().has_color()));
    Ok(LoadedImage {
        path: path.to_path_buf(),
        format,
        loses_metadata: xmp.is_some() || inspection.hidden_metadata || (had_icc && icc.is_none()),
        may_have_gps: inspection.gps
            || exif.as_deref().is_some_and(exif::may_have_gps)
            || xmp.is_some_and(|x| x.windows(4).any(|w| w == b"GPSL")),
        pixels,
        exif,
        icc,
        source_was_upright: orientation == Orientation::NoTransforms,
        overwrite_block: inspection.overwrite_block,
        fingerprint,
    })
}
