//! Saves must not lose data that the user did not agree to lose.

mod common;

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

use common::*;
use image::codecs::png::PngEncoder;
use image::codecs::tiff::TiffEncoder;
use image::{DynamicImage, ImageDecoder, ImageEncoder, ImageReader};
use tiltrs_core::{
    CropRect, EditParams, Error, Format, Handle, LoadedImage, SaveMode, Size, crop_fits, drag_crop,
    fit_crop, load, save,
};

fn picture() -> DynamicImage {
    DynamicImage::ImageRgb8(smooth(64, 48))
}

fn half(img: &LoadedImage) -> EditParams {
    let size = img.size();
    EditParams {
        crop: CropRect {
            cx: 0.0,
            cy: 0.0,
            w: f64::from(size.width) / 2.0,
            h: f64::from(size.height) / 2.0,
        },
        ..EditParams::identity(size)
    }
}

/// Overwrite is refused and the file keeps its bytes; a copy still works.
fn assert_refused(path: &Path) {
    let before = fs::read(path).unwrap();
    let img = load(path).unwrap();
    let result = save(&img, &half(&img), SaveMode::Overwrite);
    assert!(
        matches!(result, Err(Error::SaveRefused { .. })),
        "{result:?}"
    );
    assert_eq!(fs::read(path).unwrap(), before);
    save(&img, &half(&img), SaveMode::Copy).unwrap();
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

/// Append one IFD0 entry to a little-endian TIFF by moving IFD0 to the end.
fn add_tiff_entry(path: &Path, tag: u16, kind: u16, data: &[u8]) {
    let mut b = fs::read(path).unwrap();
    let ifd = u32_at(&b, 4) as usize;
    let n = u16::from_le_bytes([b[ifd], b[ifd + 1]]) as usize;
    let mut entries: Vec<[u8; 12]> = (0..n)
        .map(|i| b[ifd + 2 + i * 12..][..12].try_into().unwrap())
        .collect();
    let data_at = b.len() as u32;
    b.extend_from_slice(data);
    if b.len() % 2 == 1 {
        b.push(0);
    }
    let mut e = [0u8; 12];
    e[..2].copy_from_slice(&tag.to_le_bytes());
    e[2..4].copy_from_slice(&kind.to_le_bytes());
    e[4..8].copy_from_slice(&(data.len() as u32).to_le_bytes());
    e[8..].copy_from_slice(&data_at.to_le_bytes());
    entries.push(e);
    entries.sort_by_key(|e| u16::from_le_bytes([e[0], e[1]]));
    let new_ifd = b.len() as u32;
    b.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    entries.iter().for_each(|e| b.extend_from_slice(e));
    b.extend_from_slice(&[0; 4]);
    b[4..8].copy_from_slice(&new_ifd.to_le_bytes());
    fs::write(path, b).unwrap();
}

#[test]
fn multi_page_tiff_is_not_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "a.tif", Format::Tiff, &picture());
    let mut b = fs::read(&path).unwrap();
    let ifd = u32_at(&b, 4) as usize;
    let n = u16::from_le_bytes([b[ifd], b[ifd + 1]]) as usize;
    // Link IFD0 to a copy of itself at the end of the file: a second page.
    let next_at = ifd + 2 + n * 12;
    let page = b[ifd..next_at + 4].to_vec();
    b.resize(b.len().next_multiple_of(2), 0);
    let second = b.len() as u32;
    b.extend(page);
    b[next_at..next_at + 4].copy_from_slice(&second.to_le_bytes());
    fs::write(&path, b).unwrap();
    assert_refused(&path);
}

#[test]
fn animated_png_is_not_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "a.png", Format::Png, &picture());
    let mut b = fs::read(&path).unwrap();
    // acTL after IHDR: one frame, infinite loop, with its CRC.
    let mut chunk = vec![0, 0, 0, 8];
    chunk.extend_from_slice(b"acTL\0\0\0\x01\0\0\0\0");
    chunk.extend_from_slice(&crc32(&chunk[4..]).to_be_bytes());
    b.splice(33..33, chunk);
    fs::write(&path, b).unwrap();
    assert_refused(&path);
}

fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |crc, &byte| {
        (0..8).fold(crc ^ u32::from(byte), |c, _| {
            (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg())
        })
    })
}

#[test]
fn truncated_jpeg_is_not_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "a.jpg", Format::Jpeg, &picture());
    let b = fs::read(&path).unwrap();
    fs::write(&path, &b[..b.len() - 40]).unwrap();
    assert_refused(&path);
}

#[test]
fn file_that_changed_after_load_is_not_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "a.png", Format::Png, &picture());
    let img = load(&path).unwrap();
    fs::write(&path, b"another program wrote this").unwrap();
    for params in [half(&img), EditParams::identity(img.size())] {
        let result = save(&img, &params, SaveMode::Overwrite);
        assert!(matches!(result, Err(Error::SaveRefused { .. })));
    }
    assert_eq!(fs::read(&path).unwrap(), b"another program wrote this");

    fs::remove_file(&path).unwrap();
    assert!(save(&img, &half(&img), SaveMode::Overwrite).is_err());
    assert!(!path.exists());
}

#[test]
fn identity_copy_after_an_overwrite_writes_the_loaded_pixels() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "a.png", Format::Png, &picture());
    let img = load(&path).unwrap();
    save(&img, &half(&img), SaveMode::Overwrite).unwrap();
    let out = save(&img, &EditParams::identity(img.size()), SaveMode::Copy).unwrap();
    assert_eq!(load(&out.path).unwrap().size(), Size::new(64, 48));
}

#[test]
fn read_only_file_is_not_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "a.png", Format::Png, &picture());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
    assert_refused(&path);
}

#[test]
fn copy_never_replaces_the_original_through_a_link() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "a.png", Format::Png, &picture());
    let before = fs::read(&path).unwrap();
    symlink(".", dir.path().join("edited")).unwrap();
    let img = load(&path).unwrap();
    let out = save(&img, &half(&img), SaveMode::Copy).unwrap();
    assert_ne!(out.path.file_name(), path.file_name());
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn tiff_reports_lost_metadata_and_keeps_its_icc_profile() {
    let dir = tempfile::tempdir().unwrap();
    let mut icc = vec![0u8; 128];
    icc[16..20].copy_from_slice(b"RGB ");

    let path = write(dir.path(), "icc.tif", Format::Tiff, &picture());
    add_tiff_entry(&path, 34675, 7, &icc);
    let img = load(&path).unwrap();
    let out = save(&img, &half(&img), SaveMode::Copy).unwrap();
    assert!(out.metadata_preserved);
    assert!(
        fs::read(&out.path)
            .unwrap()
            .windows(icc.len())
            .any(|w| w == icc)
    );

    let path = write(dir.path(), "make.tif", Format::Tiff, &picture());
    add_tiff_entry(&path, 271, 2, b"CameraMaker\0");
    let img = load(&path).unwrap();
    let out = save(&img, &half(&img), SaveMode::Copy).unwrap();
    assert!(!out.metadata_preserved);
}

#[test]
fn icc_profile_for_another_colour_space_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let mut icc = vec![0u8; 128];
    icc[16..20].copy_from_slice(b"CMYK");
    let path = dir.path().join("a.png");
    let mut enc = PngEncoder::new(fs::File::create(&path).unwrap());
    enc.set_icc_profile(icc).unwrap();
    picture().write_with_encoder(enc).unwrap();
    let img = load(&path).unwrap();
    let out = save(&img, &half(&img), SaveMode::Copy).unwrap();
    assert!(!out.metadata_preserved);
    let mut saved = ImageReader::open(&out.path)
        .unwrap()
        .into_decoder()
        .unwrap();
    assert_eq!(saved.icc_profile().unwrap(), None);
}

#[test]
fn orientation_in_a_prefixed_exif_blob_is_applied() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.png");
    let mut blob = b"Exif\0\0".to_vec();
    blob.extend(exif_blob(6, "Maker"));
    let mut enc = PngEncoder::new(fs::File::create(&path).unwrap());
    enc.set_exif_metadata(blob).unwrap();
    picture().write_with_encoder(enc).unwrap();
    assert_eq!(load(&path).unwrap().size(), Size::new(48, 64));
}

#[test]
fn huge_dimensions_in_a_small_file_are_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "a.jpg", Format::Jpeg, &picture());
    let mut b = fs::read(&path).unwrap();
    let sof = b.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
    b[sof + 5..sof + 9].fill(0xFF);
    fs::write(&path, b).unwrap();
    assert!(matches!(load(&path), Err(Error::Decode { .. })));
}

#[test]
fn a_blocked_axis_does_not_stop_a_free_corner_drag() {
    let size = Size::new(400, 300);
    let full = CropRect::full(size);
    let r = drag_crop(size, 0.0, full, Handle::SE, 1.0, -100.0, None);
    assert!((r.w - 400.0).abs() < 1e-6 && (r.h - 200.0).abs() < 1e-6);
    let mid = CropRect {
        cx: 0.0,
        cy: 0.0,
        w: 300.0,
        h: 200.0,
    };
    let r = drag_crop(size, 0.0, mid, Handle::SE, 1000.0, 20.0, None);
    assert!((r.right() - 200.0).abs() < 1e-3 && (r.h - 220.0).abs() < 1e-3);
}

#[test]
fn fit_crop_accepts_extreme_sizes() {
    let size = Size::new(100, 50);
    for v in [1e100, 1e160, f64::MAX] {
        let crop = CropRect {
            cx: v,
            cy: -v,
            w: v,
            h: v,
        };
        for aspect in [None, Some(1.5)] {
            let r = fit_crop(size, 10.0, crop, aspect);
            assert!(crop_fits(size, 10.0, &r), "{v} {aspect:?} {r:?}");
        }
    }
}

#[test]
fn plain_tiff_can_be_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.tif");
    picture()
        .write_with_encoder(TiffEncoder::new(fs::File::create(&path).unwrap()))
        .unwrap();
    let img = load(&path).unwrap();
    assert!(
        save(&img, &half(&img), SaveMode::Overwrite)
            .unwrap()
            .metadata_preserved
    );
}

#[test]
fn copy_never_replaces_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "a.png", Format::Png, &picture());
    let edited = dir.path().join("edited");
    fs::create_dir(&edited).unwrap();
    fs::write(edited.join("a.png"), b"keep me").unwrap();
    let img = load(&path).unwrap();
    for name in ["a-1.png", "a-2.png"] {
        let out = save(&img, &half(&img), SaveMode::Copy).unwrap();
        assert_eq!(out.path, edited.join(name));
    }
    assert_eq!(fs::read(edited.join("a.png")).unwrap(), b"keep me");
}

/// An EXIF blob with a GPS IFD whose coordinates are 24 marker bytes.
fn gps_blob() -> Vec<u8> {
    let mut b = b"II*\0\x08\0\0\0\x01\0".to_vec();
    b.extend(0x8825u16.to_le_bytes());
    b.extend([4, 0, 1, 0, 0, 0, 26, 0, 0, 0]); // LONG, count 1, GPS IFD at 26
    b.extend([0; 4]);
    b.extend([1, 0, 2, 0, 5, 0, 3, 0, 0, 0, 44, 0, 0, 0]); // latitude at 44
    b.extend([0; 4]);
    b.extend([0xCD; 24]);
    b
}

#[test]
fn saved_files_have_no_gps_data() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_jpeg_with_exif(dir.path(), "a.jpg", &picture(), gps_blob());
    let has_gps = |p: &Path| {
        let b = fs::read(p).unwrap();
        b.windows(24).any(|w| w == [0xCD; 24])
    };
    assert!(has_gps(&path));
    let img = load(&path).unwrap();
    // Also when the user changed nothing: no plain byte copy.
    for params in [half(&img), EditParams::identity(img.size())] {
        let out = save(&img, &params, SaveMode::Copy).unwrap();
        assert!(!has_gps(&out.path));
        assert!(out.metadata_preserved);
    }
    save(&img, &EditParams::identity(img.size()), SaveMode::Overwrite).unwrap();
    assert!(!has_gps(&path));
}
