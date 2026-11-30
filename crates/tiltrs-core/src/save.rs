//! Writing results to disk.

use std::borrow::Cow;
use std::fs;
use std::io::{BufWriter, ErrorKind, Seek, Write};
use std::path::{Path, PathBuf};

use image::codecs::bmp::BmpEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::codecs::tiff::TiffEncoder;
use image::codecs::webp::WebPEncoder;
use image::{DynamicImage, ImageEncoder};
use tempfile::NamedTempFile;

use crate::error::{Error, Result};
use crate::exif;
use crate::format::Format;
use crate::geometry::{EditParams, Size};
use crate::load::LoadedImage;
use crate::render::{render, validate};
use crate::source::Fingerprint;

/// JPEG quality used for every JPEG save.
const JPEG_QUALITY: u8 = 92;

/// Where `save` writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SaveMode {
    /// Write `<source dir>/edited/<source file name>`; create `edited/` if absent.
    /// Never replaces a file: if the name is taken, add `-1`, `-2` and so on.
    Copy,
    /// Replace the source file.
    Overwrite,
}

/// What `save` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveOutcome {
    /// The file that was written (or left in place for an identity overwrite).
    pub path: PathBuf,
    /// Size of the saved picture.
    pub size: Size,
    /// False when the source had metadata that the saved file does not carry.
    pub metadata_preserved: bool,
}

/// First choice for a copy: `<parent of source>/edited/<file name of source>`.
pub fn save_copy_path(source: &Path) -> PathBuf {
    let parent = source.parent().unwrap_or_else(|| Path::new(""));
    parent
        .join("edited")
        .join(source.file_name().unwrap_or_default())
}

/// Render and write. In both modes the data goes to a temporary file in the
/// destination directory, is fsynced, then renamed over the destination
/// (atomic). On error the destination is unchanged and the temp file is removed.
/// The saved file has no GPS data in its EXIF.
///
/// Returns `SaveRefused` when an overwrite would lose data: the source changed
/// since `load`, is read-only, is incomplete, is CMYK or holds several images.
pub fn save(image: &LoadedImage, params: &EditParams, mode: SaveMode) -> Result<SaveOutcome> {
    validate(image.size(), params)?;
    let source = image.path();
    if mode == SaveMode::Overwrite {
        check_overwrite(image)?;
    }
    let identity =
        params.is_identity(image.size()) && image.source_was_upright && !image.may_have_gps;

    let dest = match mode {
        SaveMode::Copy => save_copy_path(source),
        // Write through a symbolic link, not over it.
        SaveMode::Overwrite => fs::canonicalize(source).unwrap_or_else(|_| source.to_path_buf()),
    };
    if identity && mode == SaveMode::Overwrite {
        return Ok(SaveOutcome {
            path: dest,
            size: image.size(),
            metadata_preserved: true,
        });
    }
    let dest_dir = match dest.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let io_err = |path: &Path| {
        let path = path.to_path_buf();
        move |source| Error::Io { path, source }
    };
    if mode == SaveMode::Copy {
        fs::create_dir_all(&dest_dir).map_err(io_err(&dest_dir))?;
    }

    let mut tmp = tempfile::Builder::new()
        .prefix(".tiltrs-")
        .tempfile_in(&dest_dir)
        .map_err(io_err(&dest_dir))?;

    let (size, metadata_preserved) = if identity && is_unchanged(image) {
        // Same pixels, same orientation: copy the bytes, no re-encode.
        fs::copy(source, tmp.path()).map_err(io_err(source))?;
        (image.size(), true)
    } else {
        let rendered = render(image, params)?;
        let size = Size::new(rendered.width(), rendered.height());
        let mut writer = BufWriter::new(tmp.as_file_mut());
        let preserved = encode(image, &rendered, &mut writer, &dest)?;
        writer.flush().map_err(io_err(&dest))?;
        drop(writer);
        (size, preserved)
    };

    tmp.as_file().sync_all().map_err(io_err(&dest))?;
    if let Ok(meta) = fs::metadata(source) {
        tmp.as_file()
            .set_permissions(meta.permissions())
            .map_err(io_err(&dest))?;
    }
    if mode == SaveMode::Overwrite {
        // The encode took time; look again just before the replacement.
        check_overwrite(image)?;
    }
    let dest = match mode {
        SaveMode::Overwrite => match tmp.persist(&dest) {
            Ok(_) => dest,
            Err(e) => return Err(io_err(&dest)(e.error)),
        },
        SaveMode::Copy => persist_new(tmp, &dest)?,
    };
    Ok(SaveOutcome {
        path: dest,
        size,
        metadata_preserved,
    })
}

fn refused(path: &Path, reason: &'static str) -> Error {
    Error::SaveRefused {
        path: path.to_path_buf(),
        reason,
    }
}

/// True when the source on disk is still the file that was loaded.
fn is_unchanged(image: &LoadedImage) -> bool {
    fs::metadata(image.path()).is_ok_and(|m| Fingerprint::of(&m) == image.fingerprint)
}

fn check_overwrite(image: &LoadedImage) -> Result<()> {
    let path = image.path();
    if let Some(reason) = image.overwrite_block {
        return Err(refused(path, reason));
    }
    if !is_unchanged(image) {
        return Err(refused(path, "it changed on disk after it was opened"));
    }
    if fs::metadata(path).is_ok_and(|m| m.permissions().readonly()) {
        return Err(refused(path, "it is read-only"));
    }
    Ok(())
}

/// Move `tmp` to `first_choice`, or to a numbered name if that name is taken.
fn persist_new(mut tmp: NamedTempFile, first_choice: &Path) -> Result<PathBuf> {
    let mut dest = first_choice.to_path_buf();
    for n in 1.. {
        match tmp.persist_noclobber(&dest) {
            Ok(_) => break,
            Err(e) if e.error.kind() == ErrorKind::AlreadyExists => tmp = e.file,
            Err(e) => {
                return Err(Error::Io {
                    path: dest,
                    source: e.error,
                });
            }
        }
        let mut name = first_choice.file_stem().unwrap_or_default().to_os_string();
        name.push(format!("-{n}"));
        if let Some(ext) = first_choice.extension() {
            name.push(".");
            name.push(ext);
        }
        dest.set_file_name(name);
    }
    Ok(dest)
}

/// Convert colour types that the encoder for `format` cannot take.
fn to_encodable(img: &DynamicImage, format: Format) -> Cow<'_, DynamicImage> {
    match (format, img) {
        (Format::Tiff, DynamicImage::ImageLumaA8(_)) => {
            Cow::Owned(DynamicImage::ImageRgba8(img.to_rgba8()))
        }
        (Format::Tiff, DynamicImage::ImageLumaA16(_)) => {
            Cow::Owned(DynamicImage::ImageRgba16(img.to_rgba16()))
        }
        // JPEG, WebP and BMP convert to 8 bit themselves.
        _ => Cow::Borrowed(img),
    }
}

/// Encode `rendered` into `w` in the format of the source. Returns whether all
/// source metadata was carried over.
fn encode<W: Write + Seek>(
    source: &LoadedImage,
    rendered: &DynamicImage,
    mut w: W,
    dest: &Path,
) -> Result<bool> {
    let format = source.format();
    let img = to_encodable(rendered, format);
    let img: &DynamicImage = &img;
    let size = Size::new(img.width(), img.height());

    let mut exif_blob = source
        .exif
        .as_deref()
        .and_then(|b| exif::sanitise_for_save(b, size));
    if format == Format::Jpeg
        && exif_blob
            .as_ref()
            .is_some_and(|b| b.len() > exif::JPEG_MAX_EXIF)
    {
        exif_blob = None;
    }
    let had_exif = source.exif.is_some();
    let had_icc = source.icc.is_some();
    let mut exif_carried = false;
    let mut icc_carried = false;
    let icc = source.icc.clone();

    macro_rules! with_metadata {
        ($enc:expr) => {{
            let mut enc = $enc;
            if let Some(icc) = icc {
                icc_carried = enc.set_icc_profile(icc).is_ok();
            }
            if let Some(blob) = exif_blob {
                exif_carried = enc.set_exif_metadata(blob).is_ok();
            }
            img.write_with_encoder(enc)
        }};
    }

    let result = match format {
        Format::Jpeg => with_metadata!(JpegEncoder::new_with_quality(&mut w, JPEG_QUALITY)),
        Format::Png => with_metadata!(PngEncoder::new_with_quality(
            &mut w,
            CompressionType::Default,
            FilterType::Adaptive
        )),
        Format::WebP => with_metadata!(WebPEncoder::new_lossless(&mut w)),
        Format::Tiff => with_metadata!(TiffEncoder::new(&mut w)),
        Format::Bmp => img.write_with_encoder(BmpEncoder::new(&mut w)),
    };
    result.map_err(|source| Error::Encode {
        path: dest.to_path_buf(),
        source,
    })?;
    Ok(!source.loses_metadata && (!had_exif || exif_carried) && (!had_icc || icc_carried))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::CropRect;

    fn fake(format: Format, dir: &Path) -> LoadedImage {
        LoadedImage {
            path: dir.join("x.bin"),
            format,
            pixels: DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
                32,
                32,
                image::Rgb([9, 9, 9]),
            )),
            exif: Some(b"II*\0\x08\0\0\0\0\0\0\0\0\0".to_vec()),
            icc: None,
            source_was_upright: true,
            loses_metadata: false,
            may_have_gps: false,
            overwrite_block: None,
            fingerprint: Fingerprint::of(&fs::metadata(dir).unwrap()),
        }
    }

    /// Neither the TIFF nor the BMP encoder can carry EXIF.
    #[test]
    fn tiff_and_bmp_report_lost_exif() {
        let dir = tempfile::tempdir().unwrap();
        for (format, expect) in [
            (Format::Tiff, false),
            (Format::Bmp, false),
            (Format::Png, true),
            (Format::WebP, true),
            (Format::Jpeg, true),
        ] {
            let img = fake(format, dir.path());
            let params = EditParams {
                crop: CropRect {
                    w: 16.0,
                    ..CropRect::full(img.size())
                },
                ..EditParams::identity(img.size())
            };
            let out = save(&img, &params, SaveMode::Copy).unwrap();
            assert_eq!(out.metadata_preserved, expect, "{format:?}");
        }
    }

    #[test]
    fn oversized_jpeg_exif_is_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let mut img = fake(Format::Jpeg, dir.path());
        let mut big = vec![0u8; exif::JPEG_MAX_EXIF + 1];
        big[..8].copy_from_slice(b"II*\0\x08\0\0\0");
        img.exif = Some(big);
        let params = EditParams {
            crop: CropRect {
                w: 16.0,
                ..CropRect::full(img.size())
            },
            ..EditParams::identity(img.size())
        };
        assert!(
            !save(&img, &params, SaveMode::Copy)
                .unwrap()
                .metadata_preserved
        );
    }
}
