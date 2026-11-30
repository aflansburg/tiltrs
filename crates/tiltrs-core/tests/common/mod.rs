//! Fixture generators. Nothing here is committed as a binary file.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageEncoder, ImageFormat, Rgb, RgbImage};
use tiltrs_core::Format;

/// `pixel(x, y) = (x, y, x ^ y)` so every pixel is unique up to 256x256.
pub fn gradient(w: u32, h: u32) -> RgbImage {
    RgbImage::from_fn(w, h, |x, y| Rgb([x as u8, y as u8, (x ^ y) as u8]))
}

/// A smooth image that survives JPEG well.
pub fn smooth(w: u32, h: u32) -> RgbImage {
    RgbImage::from_fn(w, h, |x, y| {
        Rgb([
            (x * 255 / w.max(1)) as u8,
            (y * 255 / h.max(1)) as u8,
            ((x + y) * 255 / (w + h).max(1)) as u8,
        ])
    })
}

/// Left half black, right half white.
pub fn split(w: u32, h: u32) -> RgbImage {
    RgbImage::from_fn(w, h, |x, _| {
        if x < w / 2 {
            Rgb([0, 0, 0])
        } else {
            Rgb([255, 255, 255])
        }
    })
}

/// Write `img` in `format` into `dir/name`.
pub fn write(dir: &Path, name: &str, format: Format, img: &DynamicImage) -> PathBuf {
    let path = dir.join(name);
    match format {
        Format::Jpeg => {
            let file = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
            img.write_with_encoder(JpegEncoder::new_with_quality(file, 95))
                .unwrap();
        }
        Format::Png => img.save_with_format(&path, ImageFormat::Png).unwrap(),
        Format::WebP => img.save_with_format(&path, ImageFormat::WebP).unwrap(),
        Format::Tiff => img.save_with_format(&path, ImageFormat::Tiff).unwrap(),
        Format::Bmp => img.save_with_format(&path, ImageFormat::Bmp).unwrap(),
    }
    path
}

/// The 16 marker bytes inside the fake thumbnail.
pub const THUMB_MARKER: [u8; 16] = [0xAB; 16];

/// A hand-built little-endian TIFF blob (no `Exif\0\0` prefix).
///
/// IFD0: Make, Orientation, Exif IFD pointer. Exif IFD: PixelXDimension and
/// PixelYDimension (LONG, 999 x 888). IFD1: thumbnail offset and length that
/// point at `THUMB_MARKER`.
pub fn exif_blob(orientation: u16, make: &str) -> Vec<u8> {
    fn entry(tag: u16, kind: u16, count: u32, value: u32) -> Vec<u8> {
        let mut e = Vec::new();
        e.extend_from_slice(&tag.to_le_bytes());
        e.extend_from_slice(&kind.to_le_bytes());
        e.extend_from_slice(&count.to_le_bytes());
        e.extend_from_slice(&value.to_le_bytes());
        e
    }
    let mut make_bytes = make.as_bytes().to_vec();
    make_bytes.push(0);
    if make_bytes.len() % 2 == 1 {
        make_bytes.push(0);
    }
    let ifd0_at = 8u32;
    let ifd0_len = 2 + 3 * 12 + 4;
    let make_at = ifd0_at + ifd0_len;
    let exif_at = make_at + make_bytes.len() as u32;
    let exif_len = 2 + 2 * 12 + 4;
    let ifd1_at = exif_at + exif_len;
    let ifd1_len = 2 + 2 * 12 + 4;
    let thumb_at = ifd1_at + ifd1_len;

    let mut b = Vec::new();
    b.extend_from_slice(b"II");
    b.extend_from_slice(&42u16.to_le_bytes());
    b.extend_from_slice(&ifd0_at.to_le_bytes());
    b.extend_from_slice(&3u16.to_le_bytes());
    b.extend(entry(0x010F, 2, (make.len() + 1) as u32, make_at));
    b.extend(entry(0x0112, 3, 1, u32::from(orientation)));
    b.extend(entry(0x8769, 4, 1, exif_at));
    b.extend_from_slice(&ifd1_at.to_le_bytes());
    b.extend_from_slice(&make_bytes);
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend(entry(0xA002, 4, 1, 999));
    b.extend(entry(0xA003, 4, 1, 888));
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend(entry(0x0201, 4, 1, thumb_at));
    b.extend(entry(0x0202, 4, 1, THUMB_MARKER.len() as u32));
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(&THUMB_MARKER);
    b
}

/// Write a JPEG that carries `blob` as its EXIF segment.
pub fn write_jpeg_with_exif(dir: &Path, name: &str, img: &DynamicImage, blob: Vec<u8>) -> PathBuf {
    let path = dir.join(name);
    let file = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
    let mut enc = JpegEncoder::new_with_quality(file, 95);
    enc.set_exif_metadata(blob).unwrap();
    img.write_with_encoder(enc).unwrap();
    path
}

/// Deterministic pseudo-random numbers.
pub struct Lcg(pub u64);

impl Lcg {
    /// Next value in `[0, 1)`.
    pub fn next_f64(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Uniform in `[lo, hi)`.
    pub fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next_f64()
    }

    /// Integer in `lo..=hi`.
    pub fn int(&mut self, lo: u32, hi: u32) -> u32 {
        lo + (self.next_f64() * f64::from(hi - lo + 1)) as u32
    }
}
