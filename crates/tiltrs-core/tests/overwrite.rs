//! Overwrite behaviour and failure safety.

mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use common::{gradient, write};
use image::DynamicImage;
use tiltrs_core::*;

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn crop_params(img: &LoadedImage) -> EditParams {
    let s = img.size();
    EditParams {
        crop: CropRect {
            cx: 0.0,
            cy: 0.0,
            w: f64::from(s.width) / 2.0,
            h: f64::from(s.height) / 2.0,
        },
        ..EditParams::identity(s)
    }
}

#[test]
fn overwrite_replaces_the_file_and_keeps_mode() {
    for (format, name) in [
        (Format::Png, "a.png"),
        (Format::Jpeg, "a.jpg"),
        (Format::WebP, "a.webp"),
        (Format::Tiff, "a.tif"),
        (Format::Bmp, "a.bmp"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = write(
            dir.path(),
            name,
            format,
            &DynamicImage::ImageRgb8(gradient(64, 48)),
        );
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        write(
            dir.path(),
            "other.png",
            Format::Png,
            &DynamicImage::ImageRgb8(gradient(8, 8)),
        );
        let before = names(dir.path());

        let img = load(&path).unwrap();
        let out = save(&img, &crop_params(&img), SaveMode::Overwrite).unwrap();
        assert_eq!(out.size, Size::new(32, 24));
        assert_eq!(
            fs::canonicalize(&out.path).unwrap(),
            fs::canonicalize(&path).unwrap()
        );

        assert_eq!(load(&path).unwrap().size(), Size::new(32, 24), "{name}");
        assert_eq!(names(dir.path()), before, "{name}: stray files");
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o640, "{name}");
    }
}

#[test]
fn overwrite_through_a_symlink_keeps_the_link() {
    let dir = tempfile::tempdir().unwrap();
    let real = write(
        dir.path(),
        "real.png",
        Format::Png,
        &DynamicImage::ImageRgb8(gradient(40, 40)),
    );
    let link = dir.path().join("link.png");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let img = load(&link).unwrap();
    save(&img, &crop_params(&img), SaveMode::Overwrite).unwrap();
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(load(&real).unwrap().size(), Size::new(20, 20));
}

#[test]
fn failed_overwrite_leaves_everything_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("ro");
    fs::create_dir(&sub).unwrap();
    let path = write(
        &sub,
        "a.png",
        Format::Png,
        &DynamicImage::ImageRgb8(gradient(64, 48)),
    );
    let original = fs::read(&path).unwrap();
    let img = load(&path).unwrap();

    fs::set_permissions(&sub, fs::Permissions::from_mode(0o555)).unwrap();
    // The superuser ignores directory modes; skip then.
    let can_write_anyway = fs::File::create(sub.join(".probe")).is_ok();
    let result = if can_write_anyway {
        None
    } else {
        Some(save(&img, &crop_params(&img), SaveMode::Overwrite))
    };
    let names_after = names(&sub);
    fs::set_permissions(&sub, fs::Permissions::from_mode(0o755)).unwrap();
    if can_write_anyway {
        eprintln!("skipped: directory modes are not enforced for this user");
        return;
    }

    let err = result.unwrap().unwrap_err();
    assert!(matches!(err, Error::Io { .. }), "{err:?}");
    assert_eq!(fs::read(&path).unwrap(), original);
    assert_eq!(names_after, vec!["a.png".to_string()]);
}

#[test]
fn failed_copy_leaves_no_temp_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        "a.png",
        Format::Png,
        &DynamicImage::ImageRgb8(gradient(64, 48)),
    );
    // A file named `edited` blocks the output directory.
    fs::write(dir.path().join("edited"), b"in the way").unwrap();
    let img = load(&path).unwrap();
    let err = save(&img, &crop_params(&img), SaveMode::Copy).unwrap_err();
    assert!(matches!(err, Error::Io { .. }), "{err:?}");
    assert_eq!(
        names(dir.path()),
        vec!["a.png".to_string(), "edited".to_string()]
    );
}

#[test]
fn identity_overwrite_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        "a.jpg",
        Format::Jpeg,
        &DynamicImage::ImageRgb8(gradient(64, 48)),
    );
    let bytes = fs::read(&path).unwrap();
    let mtime = fs::metadata(&path).unwrap().modified().unwrap();
    let img = load(&path).unwrap();
    let out = save(&img, &EditParams::identity(img.size()), SaveMode::Overwrite).unwrap();
    assert_eq!(out.size, img.size());
    assert!(out.metadata_preserved);
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), mtime);
    assert_eq!(names(dir.path()), vec!["a.jpg".to_string()]);
}
