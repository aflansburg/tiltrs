//! EXIF handling: orientation, passthrough, sanitising.

mod common;

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use common::{Lcg, THUMB_MARKER, exif_blob, gradient, write, write_jpeg_with_exif};
use exif::{In, Tag, Value};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageEncoder, ImageReader, Rgb, RgbImage};
use tiltrs_core::*;

/// A 40x20 picture: grey with a white 8x8 block in the top-left corner.
fn marked() -> DynamicImage {
    let mut img = RgbImage::from_pixel(40, 20, Rgb([40, 40, 40]));
    for y in 0..8 {
        for x in 0..8 {
            img.put_pixel(x, y, Rgb([255, 255, 255]));
        }
    }
    DynamicImage::ImageRgb8(img)
}

fn brightness(img: &DynamicImage, x: u32, y: u32) -> u8 {
    img.to_rgb8().get_pixel(x, y).0[1]
}

#[test]
fn orientation_1_to_8_is_applied() {
    // Where the stored top-left corner ends up, as (right?, bottom?).
    let corner = [
        (false, false),
        (true, false),
        (true, true),
        (false, true),
        (false, false),
        (true, false),
        (true, true),
        (false, true),
    ];
    let dir = tempfile::tempdir().unwrap();
    for (i, (right, bottom)) in corner.into_iter().enumerate() {
        let o = (i + 1) as u16;
        let path = write_jpeg_with_exif(
            dir.path(),
            &format!("o{o}.jpg"),
            &marked(),
            exif_blob(o, "Maker"),
        );
        let img = load(&path).unwrap();
        let expect = if o >= 5 {
            Size::new(20, 40)
        } else {
            Size::new(40, 20)
        };
        assert_eq!(img.size(), expect, "orientation {o}");

        let pixels = render(&img, &EditParams::identity(img.size())).unwrap();
        let (w, h) = (expect.width, expect.height);
        let bright_at = |r: bool, b: bool| {
            let x = if r { w - 4 } else { 3 };
            let y = if b { h - 4 } else { 3 };
            brightness(&pixels, x, y)
        };
        for r in [false, true] {
            for b in [false, true] {
                let v = bright_at(r, b);
                if (r, b) == (right, bottom) {
                    assert!(v > 200, "orientation {o}: marker missing, got {v}");
                } else {
                    assert!(
                        v < 100,
                        "orientation {o}: stray bright pixel at ({r},{b}): {v}"
                    );
                }
            }
        }
    }
}

fn container_exif(path: &Path) -> exif::Exif {
    let mut reader = BufReader::new(File::open(path).unwrap());
    exif::Reader::new()
        .read_from_container(&mut reader)
        .unwrap()
}

fn orientation_of(path: &Path) -> Orientation {
    let mut dec = ImageReader::open(path)
        .unwrap()
        .with_guessed_format()
        .unwrap()
        .into_decoder()
        .unwrap();
    dec.orientation().unwrap()
}

fn assert_clean_exif(path: &Path, size: Size) {
    assert_eq!(orientation_of(path), Orientation::NoTransforms, "{path:?}");
    let exif = container_exif(path);
    let make = exif
        .get_field(Tag::Make, In::PRIMARY)
        .expect("Make survives");
    match &make.value {
        Value::Ascii(v) => assert_eq!(v[0], b"Maker"),
        other => panic!("unexpected Make value {other:?}"),
    }
    let o = exif
        .get_field(Tag::Orientation, In::PRIMARY)
        .expect("orientation tag");
    assert_eq!(o.value.get_uint(0), Some(1));
    let x = exif.get_field(Tag::PixelXDimension, In::PRIMARY).unwrap();
    let y = exif.get_field(Tag::PixelYDimension, In::PRIMARY).unwrap();
    assert_eq!(x.value.get_uint(0), Some(size.width), "{path:?}");
    assert_eq!(y.value.get_uint(0), Some(size.height), "{path:?}");
    assert!(
        exif.get_field(Tag::JPEGInterchangeFormat, In::THUMBNAIL)
            .is_none()
    );
    assert!(exif.fields().all(|f| f.ifd_num != In::THUMBNAIL));
    assert!(
        !exif.buf().windows(16).any(|w| w == THUMB_MARKER),
        "{path:?}: thumbnail bytes left"
    );
}

fn cropped(img: &LoadedImage) -> EditParams {
    let m = max_crop(img.size(), 3.0, None);
    EditParams {
        angle_deg: 3.0,
        crop: CropRect {
            w: m.w * 0.8,
            h: m.h * 0.8,
            ..m
        },
        ..EditParams::identity(img.size())
    }
}

fn write_with_exif(dir: &Path, format: Format) -> std::path::PathBuf {
    let img = DynamicImage::ImageRgb8(gradient(64, 48));
    let blob = exif_blob(6, "Maker");
    match format {
        Format::Jpeg => write_jpeg_with_exif(dir, "e.jpg", &img, blob),
        Format::Png => {
            let path = dir.join("e.png");
            let mut enc = image::codecs::png::PngEncoder::new(File::create(&path).unwrap());
            enc.set_exif_metadata(blob).unwrap();
            img.write_with_encoder(enc).unwrap();
            path
        }
        Format::WebP => {
            let path = dir.join("e.webp");
            let mut enc =
                image::codecs::webp::WebPEncoder::new_lossless(File::create(&path).unwrap());
            enc.set_exif_metadata(blob).unwrap();
            img.write_with_encoder(enc).unwrap();
            path
        }
        _ => unreachable!(),
    }
}

#[test]
fn exif_is_passed_through_and_sanitised() {
    for format in [Format::Jpeg, Format::Png, Format::WebP] {
        for mode in [SaveMode::Copy, SaveMode::Overwrite] {
            let dir = tempfile::tempdir().unwrap();
            let path = write_with_exif(dir.path(), format);
            let img = load(&path).unwrap();
            // The orientation tag (6) turned the picture; the stored size is 64x48.
            assert_eq!(img.size(), Size::new(48, 64), "{format:?}");
            let params = cropped(&img);
            let out = save(&img, &params, mode).unwrap();
            assert!(out.metadata_preserved, "{format:?}");
            assert_clean_exif(&out.path, out.size);
            assert_eq!(load(&out.path).unwrap().size(), out.size);
        }
    }
}

#[test]
fn identity_save_of_rotated_source_still_bakes_orientation() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_jpeg_with_exif(dir.path(), "r.jpg", &marked(), exif_blob(6, "Maker"));
    let img = load(&path).unwrap();
    // Orientation was not 1, so the identity shortcut must not copy bytes.
    let out = save(&img, &EditParams::identity(img.size()), SaveMode::Copy).unwrap();
    assert_eq!(out.size, Size::new(20, 40));
    assert_clean_exif(&out.path, out.size);
}

#[test]
fn source_without_exif_reports_preserved() {
    let dir = tempfile::tempdir().unwrap();
    for (format, name) in [
        (Format::Tiff, "a.tif"),
        (Format::Bmp, "a.bmp"),
        (Format::Png, "a.png"),
    ] {
        let path = write(
            dir.path(),
            name,
            format,
            &DynamicImage::ImageRgb8(gradient(32, 32)),
        );
        let img = load(&path).unwrap();
        let params = EditParams {
            crop: CropRect {
                w: 20.0,
                ..CropRect::full(img.size())
            },
            ..EditParams::identity(img.size())
        };
        assert!(
            save(&img, &params, SaveMode::Copy)
                .unwrap()
                .metadata_preserved
        );
    }
}

#[test]
fn garbage_exif_never_panics() {
    let dir = tempfile::tempdir().unwrap();
    let img = DynamicImage::ImageRgb8(gradient(16, 16));
    let seed = exif_blob(3, "Maker");
    let mut rng = Lcg(99);
    for round in 0..1000 {
        let blob: Vec<u8> = match round % 3 {
            0 => (0..rng.int(1, 150))
                .map(|_| rng.int(0, 255) as u8)
                .collect(),
            1 => seed[..rng.int(1, seed.len() as u32 - 1) as usize].to_vec(),
            _ => {
                let mut s = seed.clone();
                for _ in 0..rng.int(1, 5) {
                    let i = rng.int(0, s.len() as u32 - 1) as usize;
                    s[i] = rng.int(0, 255) as u8;
                }
                s
            }
        };
        let path = write_jpeg_with_exif(dir.path(), "g.jpg", &img, blob);
        if let Ok(loaded) = load(&path) {
            let params = EditParams {
                crop: CropRect {
                    w: 10.0,
                    ..CropRect::full(loaded.size())
                },
                ..EditParams::identity(loaded.size())
            };
            let _ = save(&loaded, &params, SaveMode::Copy);
        }
    }
}
