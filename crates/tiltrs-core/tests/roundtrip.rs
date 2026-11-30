//! Render, scan, load and save round trips.

mod common;

use std::fs;
use std::path::Path;

use common::{gradient, smooth, split, write};
use image::{DynamicImage, GenericImageView, ImageBuffer, Luma, Rgb, RgbImage, Rgba};
use tiltrs_core::*;

const ALL_FORMATS: [(Format, &str); 5] = [
    (Format::Jpeg, "a.jpg"),
    (Format::Png, "a.png"),
    (Format::WebP, "a.webp"),
    (Format::Tiff, "a.tif"),
    (Format::Bmp, "a.bmp"),
];

fn mean_abs_error(a: &DynamicImage, b: &DynamicImage) -> f64 {
    assert_eq!(a.dimensions(), b.dimensions());
    let (a, b) = (a.to_rgb8(), b.to_rgb8());
    let total: u64 = a
        .as_raw()
        .iter()
        .zip(b.as_raw())
        .map(|(x, y)| u64::from(x.abs_diff(*y)))
        .sum();
    total as f64 / a.as_raw().len() as f64
}

/// Crop with whole-pixel edges: left/top as image coordinates.
fn pixel_crop(oriented: Size, x0: u32, y0: u32, w: u32, h: u32) -> CropRect {
    CropRect {
        cx: f64::from(x0) + f64::from(w) / 2.0 - f64::from(oriented.width) / 2.0,
        cy: f64::from(y0) + f64::from(h) / 2.0 - f64::from(oriented.height) / 2.0,
        w: f64::from(w),
        h: f64::from(h),
    }
}

#[test]
fn identity_render_equals_source() {
    let dir = tempfile::tempdir().unwrap();
    let src = DynamicImage::ImageRgb8(gradient(64, 48));
    let path = write(dir.path(), "a.png", Format::Png, &src);
    let img = load(&path).unwrap();
    let out = render(&img, &EditParams::identity(img.size())).unwrap();
    assert_eq!(out, src);
}

#[test]
fn angle_zero_crop_equals_crop_imm() {
    let dir = tempfile::tempdir().unwrap();
    let src = DynamicImage::ImageRgb8(gradient(64, 48));
    let path = write(dir.path(), "a.png", Format::Png, &src);
    let img = load(&path).unwrap();
    let params = EditParams {
        quarter_turns: 0,
        angle_deg: 0.0,
        crop: pixel_crop(img.size(), 5, 3, 20, 10),
    };
    assert_eq!(render(&img, &params).unwrap(), src.crop_imm(5, 3, 20, 10));
}

#[test]
fn quarter_turn_puts_first_pixel_on_top() {
    let dir = tempfile::tempdir().unwrap();
    let a = Rgb([200u8, 10, 10]);
    let b = Rgb([10u8, 10, 200]);
    let mut src = RgbImage::new(2, 1);
    src.put_pixel(0, 0, a);
    src.put_pixel(1, 0, b);
    let path = write(
        dir.path(),
        "a.png",
        Format::Png,
        &DynamicImage::ImageRgb8(src),
    );
    let img = load(&path).unwrap();
    let params = EditParams::identity(img.size()).with_quarter_turn(true);
    let out = render(&img, &params).unwrap().to_rgb8();
    assert_eq!(out.dimensions(), (1, 2));
    assert_eq!(*out.get_pixel(0, 0), a);
    assert_eq!(*out.get_pixel(0, 1), b);
    // Counter-clockwise: A at the bottom.
    let params = EditParams::identity(img.size()).with_quarter_turn(false);
    let out = render(&img, &params).unwrap().to_rgb8();
    assert_eq!(*out.get_pixel(0, 0), b);
    assert_eq!(*out.get_pixel(0, 1), a);
}

#[test]
fn positive_angle_turns_clockwise() {
    let dir = tempfile::tempdir().unwrap();
    let src = DynamicImage::ImageRgb8(split(200, 200));
    let path = write(dir.path(), "a.png", Format::Png, &src);
    let img = load(&path).unwrap();
    for (angle, above_is_black) in [(10.0, true), (-10.0, false)] {
        let oriented = img.size();
        let params = EditParams {
            quarter_turns: 0,
            angle_deg: angle,
            crop: max_crop(oriented, angle, None),
        };
        let out = render(&img, &params).unwrap().to_rgb8();
        let (cx, cy) = (out.width() / 2, out.height() / 2);
        let above = out.get_pixel(cx, cy - 40).0[0];
        let below = out.get_pixel(cx, cy + 40).0[0];
        let (want_above, want_below) = if above_is_black { (0, 255) } else { (255, 0) };
        assert_eq!((above, below), (want_above, want_below), "angle {angle}");
    }
}

#[test]
fn rotated_render_has_no_empty_corners() {
    let dir = tempfile::tempdir().unwrap();
    let magenta = Rgb([255u8, 0, 255]);
    let src = DynamicImage::ImageRgb8(RgbImage::from_pixel(120, 80, magenta));
    let path = write(dir.path(), "a.png", Format::Png, &src);
    let img = load(&path).unwrap();
    for q in 0..4u8 {
        let mut base = EditParams::identity(img.size());
        for _ in 0..q {
            base = base.with_quarter_turn(true);
        }
        let oriented = base.oriented_size(img.size());
        for step in -9..=9 {
            let angle = f64::from(step) * 5.0;
            for aspect in [None, Some(1.0), Some(16.0 / 9.0)] {
                let params = EditParams {
                    angle_deg: angle,
                    crop: max_crop(oriented, angle, aspect),
                    ..base
                };
                let out = render(&img, &params).unwrap().to_rgb8();
                assert_eq!(out.dimensions(), {
                    let s = params.output_size();
                    (s.width, s.height)
                });
                assert!(
                    out.pixels().all(|p| *p == magenta),
                    "q {q} angle {angle} aspect {aspect:?}"
                );
            }
        }
    }
}

#[test]
fn invalid_params_are_errors() {
    let dir = tempfile::tempdir().unwrap();
    let src = DynamicImage::ImageRgb8(gradient(64, 48));
    let path = write(dir.path(), "a.png", Format::Png, &src);
    let img = load(&path).unwrap();
    let id = EditParams::identity(img.size());

    let too_many = EditParams {
        quarter_turns: 4,
        ..id
    };
    assert!(matches!(
        render(&img, &too_many),
        Err(Error::InvalidParams(_))
    ));
    assert!(matches!(
        save(&img, &too_many, SaveMode::Copy),
        Err(Error::InvalidParams(_))
    ));

    let too_wide = EditParams {
        crop: CropRect { w: 65.0, ..id.crop },
        ..id
    };
    assert!(matches!(
        render(&img, &too_wide),
        Err(Error::InvalidParams(_))
    ));
    let tilted = EditParams {
        angle_deg: 5.0,
        ..id
    };
    assert!(matches!(
        render(&img, &tilted),
        Err(Error::InvalidParams(_))
    ));
    let nan = EditParams {
        crop: CropRect {
            cx: f64::NAN,
            ..id.crop
        },
        ..id
    };
    assert!(matches!(render(&img, &nan), Err(Error::InvalidParams(_))));
    // A failed save must not create `edited/`.
    assert!(!dir.path().join("edited").exists());
}

#[test]
fn sixteen_bit_and_alpha_survive() {
    let dir = tempfile::tempdir().unwrap();
    let wide = ImageBuffer::<Rgb<u16>, _>::from_fn(60, 40, |x, y| {
        Rgb([(x * 1000) as u16, (y * 1000) as u16, 40000])
    });
    let path = write(
        dir.path(),
        "wide.png",
        Format::Png,
        &DynamicImage::ImageRgb16(wide),
    );
    let img = load(&path).unwrap();
    let rotated = EditParams {
        angle_deg: 7.0,
        crop: max_crop(img.size(), 7.0, None),
        ..EditParams::identity(img.size())
    };
    assert!(matches!(
        render(&img, &rotated).unwrap(),
        DynamicImage::ImageRgb16(_)
    ));
    let out = save(&img, &rotated, SaveMode::Copy).unwrap();
    let reread = image::open(&out.path).unwrap();
    assert!(
        matches!(reread, DynamicImage::ImageRgb16(_)),
        "{:?}",
        reread.color()
    );

    let grey = ImageBuffer::<Luma<u16>, _>::from_fn(30, 30, |x, _| Luma([(x * 2000) as u16]));
    let path = write(
        dir.path(),
        "grey.png",
        Format::Png,
        &DynamicImage::ImageLuma16(grey),
    );
    let img = load(&path).unwrap();
    let params = EditParams {
        angle_deg: -3.0,
        crop: max_crop(img.size(), -3.0, None),
        ..EditParams::identity(img.size())
    };
    assert!(matches!(
        render(&img, &params).unwrap(),
        DynamicImage::ImageLuma16(_)
    ));

    let alpha =
        ImageBuffer::<Rgba<u8>, _>::from_fn(50, 50, |x, y| Rgba([x as u8, y as u8, 7, 128]));
    let path = write(
        dir.path(),
        "alpha.png",
        Format::Png,
        &DynamicImage::ImageRgba8(alpha),
    );
    let img = load(&path).unwrap();
    let params = EditParams {
        angle_deg: 12.0,
        crop: max_crop(img.size(), 12.0, None),
        ..EditParams::identity(img.size())
    };
    let out = render(&img, &params).unwrap();
    assert!(matches!(out, DynamicImage::ImageRgba8(_)));
    assert!(out.to_rgba8().pixels().all(|p| p.0[3] == 128));
    let saved = save(&img, &params, SaveMode::Copy).unwrap();
    let reread = image::open(&saved.path).unwrap();
    assert!(reread.color().has_alpha());
}

#[test]
fn preview_scales_down_only() {
    let dir = tempfile::tempdir().unwrap();
    let src = DynamicImage::ImageRgb8(gradient(200, 100));
    let path = write(dir.path(), "a.png", Format::Png, &src);
    let img = load(&path).unwrap();
    assert_eq!(img.size(), Size::new(200, 100));
    assert_eq!(img.format(), Format::Png);
    assert_eq!(img.path(), path);
    let p = img.preview(50);
    assert_eq!((p.width, p.height), (50, 25));
    assert_eq!(p.rgba.len(), 50 * 25 * 4);
    let p = img.preview(1000);
    assert_eq!((p.width, p.height), (200, 100));
    assert_eq!(&p.rgba[0..4], &[0, 0, 0, 255]);
    let p = img.preview(0);
    assert!(p.width >= 1 && p.height >= 1);
}

#[test]
fn round_trip_each_format() {
    for (format, name) in ALL_FORMATS {
        let dir = tempfile::tempdir().unwrap();
        let fixture = if format == Format::Jpeg {
            smooth(64, 48)
        } else {
            gradient(64, 48)
        };
        let path = write(dir.path(), name, format, &DynamicImage::ImageRgb8(fixture));
        let img = load(&path).unwrap();
        assert_eq!(img.format(), format, "{name}");

        for angle in [0.0, 6.5] {
            let params = EditParams {
                quarter_turns: 0,
                angle_deg: angle,
                crop: if angle == 0.0 {
                    pixel_crop(img.size(), 4, 6, 40, 30)
                } else {
                    let m = max_crop(img.size(), angle, None);
                    CropRect {
                        w: m.w * 0.9,
                        h: m.h * 0.9,
                        ..m
                    }
                },
            };
            let outcome = save(&img, &params, SaveMode::Copy).unwrap();
            assert_eq!(
                outcome.path.parent(),
                Some(dir.path().join("edited").as_path())
            );
            assert_eq!(outcome.size, params.output_size());
            assert!(outcome.metadata_preserved);
            let back = load(&outcome.path).unwrap();
            assert_eq!(back.format(), format, "{name}");
            assert_eq!(back.size(), params.output_size(), "{name} {angle}");

            let want = render(&img, &params).unwrap();
            let got = image::open(&outcome.path).unwrap();
            if format == Format::Jpeg {
                let mae = mean_abs_error(&want, &got);
                assert!(mae < 4.0, "{name} {angle} mae {mae}");
            } else {
                assert_eq!(want.to_rgb8(), got.to_rgb8(), "{name} {angle}");
            }
        }
    }
}

#[test]
fn quarter_turned_save_has_swapped_size() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        "a.png",
        Format::Png,
        &DynamicImage::ImageRgb8(gradient(60, 40)),
    );
    let img = load(&path).unwrap();
    let params = EditParams::identity(img.size()).with_quarter_turn(true);
    let out = save(&img, &params, SaveMode::Copy).unwrap();
    assert_eq!(out.size, Size::new(40, 60));
    assert_eq!(load(&out.path).unwrap().size(), Size::new(40, 60));
}

#[test]
fn identity_copy_is_byte_identical() {
    for (format, name) in ALL_FORMATS {
        let dir = tempfile::tempdir().unwrap();
        let path = write(
            dir.path(),
            name,
            format,
            &DynamicImage::ImageRgb8(smooth(32, 24)),
        );
        let img = load(&path).unwrap();
        let out = save(&img, &EditParams::identity(img.size()), SaveMode::Copy).unwrap();
        assert_eq!(
            fs::read(&out.path).unwrap(),
            fs::read(&path).unwrap(),
            "{name}"
        );
        assert_eq!(out.size, img.size());
    }
}

#[test]
fn edited_dir_is_created_and_not_scanned() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        "a.png",
        Format::Png,
        &DynamicImage::ImageRgb8(gradient(64, 48)),
    );
    let img = load(&path).unwrap();
    assert!(!dir.path().join("edited").exists());
    assert_eq!(
        save_copy_path(&path),
        dir.path().join("edited").join("a.png")
    );

    let small = EditParams {
        crop: pixel_crop(img.size(), 0, 0, 10, 10),
        ..EditParams::identity(img.size())
    };
    let first = save(&img, &small, SaveMode::Copy).unwrap();
    assert!(dir.path().join("edited").is_dir());
    assert_eq!(load(&first.path).unwrap().size(), Size::new(10, 10));

    let bigger = EditParams {
        crop: pixel_crop(img.size(), 0, 0, 20, 12),
        ..EditParams::identity(img.size())
    };
    let second = save(&img, &bigger, SaveMode::Copy).unwrap();
    assert_eq!(second.path, dir.path().join("edited").join("a-1.png"));
    assert_eq!(load(&second.path).unwrap().size(), Size::new(20, 12));

    let mut names: Vec<_> = fs::read_dir(dir.path().join("edited"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, vec!["a-1.png".to_string(), "a.png".to_string()]);

    let scanned = scan_dir(dir.path()).unwrap();
    assert_eq!(scanned.len(), 1);
    assert_eq!(scanned[0].file_name, "a.png");
    assert_eq!(scanned[0].format, Format::Png);
    assert_eq!(scanned[0].path, path);
}

fn touch(dir: &Path, name: &str) {
    fs::write(dir.join(name), b"x").unwrap();
}

#[test]
fn scan_dir_natural_order_and_filters() {
    let dir = tempfile::tempdir().unwrap();
    for n in [
        "img10.jpg",
        "img2.jpg",
        "IMG1.PNG",
        "b.JPG",
        "c.tif",
        "d.tiff",
        "e.webp",
        "f.bmp",
        "g.jpeg",
    ] {
        touch(dir.path(), n);
    }
    for n in [".hidden.jpg", "notes.txt", "noext", "archive.png.zip"] {
        touch(dir.path(), n);
    }
    fs::create_dir(dir.path().join("sub.jpg")).unwrap();
    fs::create_dir(dir.path().join("sub")).unwrap();
    touch(&dir.path().join("sub"), "inner.jpg");

    let names: Vec<_> = scan_dir(dir.path())
        .unwrap()
        .into_iter()
        .map(|e| e.file_name)
        .collect();
    assert_eq!(
        names,
        [
            "b.JPG",
            "c.tif",
            "d.tiff",
            "e.webp",
            "f.bmp",
            "g.jpeg",
            "IMG1.PNG",
            "img2.jpg",
            "img10.jpg"
        ]
    );
    let entries = scan_dir(dir.path()).unwrap();
    let formats: Vec<_> = entries.iter().map(|e| e.format).collect();
    assert_eq!(formats[0], Format::Jpeg);
    assert_eq!(formats[1], Format::Tiff);
    assert!(entries.iter().all(|e| e.path.parent() == Some(dir.path())));
}

#[test]
fn scan_dir_follows_symlinks() {
    let dir = tempfile::tempdir().unwrap();
    touch(dir.path(), "real.jpg");
    std::os::unix::fs::symlink(dir.path().join("real.jpg"), dir.path().join("link.jpg")).unwrap();
    std::os::unix::fs::symlink(
        dir.path().join("missing.jpg"),
        dir.path().join("broken.jpg"),
    )
    .unwrap();
    let names: Vec<_> = scan_dir(dir.path())
        .unwrap()
        .into_iter()
        .map(|e| e.file_name)
        .collect();
    assert_eq!(names, ["link.jpg", "real.jpg"]);
}

#[test]
fn scan_dir_missing_directory_is_read_dir_error() {
    let dir = tempfile::tempdir().unwrap();
    let err = scan_dir(&dir.path().join("nope")).unwrap_err();
    assert!(matches!(err, Error::ReadDir { .. }), "{err:?}");
}

#[test]
fn format_from_extension() {
    for (ext, f) in [
        ("jpg", Format::Jpeg),
        ("JPEG", Format::Jpeg),
        ("png", Format::Png),
        ("WebP", Format::WebP),
        ("tif", Format::Tiff),
        ("TIFF", Format::Tiff),
        ("bmp", Format::Bmp),
    ] {
        assert_eq!(Format::from_extension(ext), Some(f), "{ext}");
    }
    assert_eq!(Format::from_extension("gif"), None);
    assert_eq!(Format::from_extension(""), None);
    assert_eq!(Format::from_path(Path::new("/x/y.Jpg")), Some(Format::Jpeg));
    assert_eq!(Format::from_path(Path::new("/x/y")), None);
}

#[test]
fn content_beats_extension() {
    let dir = tempfile::tempdir().unwrap();
    let png = write(
        dir.path(),
        "real.png",
        Format::Png,
        &DynamicImage::ImageRgb8(gradient(16, 16)),
    );
    let liar = dir.path().join("liar.jpg");
    fs::copy(&png, &liar).unwrap();
    let img = load(&liar).unwrap();
    assert_eq!(img.format(), Format::Png);
    // Saved in the real format, under the same name.
    let out = save(
        &img,
        &EditParams {
            crop: pixel_crop(img.size(), 0, 0, 8, 8),
            ..EditParams::identity(img.size())
        },
        SaveMode::Copy,
    )
    .unwrap();
    assert_eq!(
        image::guess_format(&fs::read(&out.path).unwrap()).unwrap(),
        image::ImageFormat::Png
    );
}

#[test]
fn load_errors() {
    let dir = tempfile::tempdir().unwrap();
    let missing = load(&dir.path().join("none.png")).unwrap_err();
    assert!(matches!(missing, Error::Io { .. }), "{missing:?}");

    let junk = dir.path().join("junk.jpg");
    fs::write(&junk, b"this is not an image at all").unwrap();
    let err = load(&junk).unwrap_err();
    assert!(
        matches!(err, Error::Decode { .. } | Error::UnsupportedFormat { .. }),
        "{err:?}"
    );

    let unknown = dir.path().join("data.bin");
    fs::write(&unknown, b"xxxx").unwrap();
    assert!(matches!(
        load(&unknown).unwrap_err(),
        Error::UnsupportedFormat { .. }
    ));

    let truncated = write(
        dir.path(),
        "t.png",
        Format::Png,
        &DynamicImage::ImageRgb8(gradient(64, 64)),
    );
    let bytes = fs::read(&truncated).unwrap();
    fs::write(&truncated, &bytes[..bytes.len() / 2]).unwrap();
    assert!(load(&truncated).is_err());
}

#[test]
fn loaded_image_is_send_and_sync() {
    fn check<T: Send + Sync>() {}
    check::<LoadedImage>();
    check::<Preview>();
}
