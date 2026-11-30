# 0008. Metadata handling

Status: Accepted
Date: 2026-11-29

## Context

Photos carry EXIF data, an orientation tag and an ICC profile. The saved image must look right and must not keep stale data. The options are `little_exif` and the `image` crate alone.

## Decision

- Apply the EXIF orientation to the pixels at load. The saved EXIF orientation is 1.
- Use the `image` crate alone. No EXIF crate. `ImageDecoder::exif_metadata()` returns the raw blob for JPEG, PNG and WebP. `Orientation::remove_from_exif_chunk` sets orientation to 1. `ImageEncoder::set_exif_metadata` and `set_icc_profile` work for the JPEG, PNG and WebP encoders. Unsupported results are ignored.
- The app passes the EXIF blob and the ICC profile through, except for the changes below. This keeps MakerNotes and unknown tags.
- `little_exif` (0.6.x, pre-1.0) parses and re-serialises, so it can drop tags. It also needs a second pass over the written file. That conflicts with the single temp-file-then-rename write.
- A private `exif.rs` sanitiser (bounds-checked, never panics, drops a blob without a readable IFD0):
  - patches `PixelXDimension` (`0xA002`) and `PixelYDimension` (`0xA003`) to the output size;
  - zero-fills the embedded thumbnail (IFD1 tags `0x0201` and `0x0202`) and sets the IFD0 next-IFD offset to 0, so no uncropped thumbnail leaks;
  - for JPEG, drops the EXIF when `blob.len() > 65_527` and reports the loss.
- JPEG quality is 92.

## Consequences

- Accepted limit: TIFF output loses EXIF tags, because the `image` TIFF encoder writes none. BMP has no EXIF. The save toast reports a loss that the app detects.
- Fallback if TIFF metadata matters: add `little_exif` for TIFF only, applied to the temp file before the rename.
- Accepted limit: other metadata, such as XMP or IPTC, is not carried over.
- Finder regenerates previews because the thumbnail is removed.

## Update 2026-11-30: report more metadata loss

- `SaveOutcome::metadata_preserved` replaces `exif_preserved`. It is false if EXIF, XMP or an ICC profile is lost, and if a TIFF loses IPTC. It does not detect IPTC in other formats, PNG text or DPI values.
- The `image` crate returns no EXIF and no ICC profile for TIFF. `tiltrs-core` reads the TIFF tags itself. It keeps the ICC profile and reports lost EXIF.
- `tiltrs-core` drops an ICC profile that does not match the color space of the pixels.
- `tiltrs-core` removes the GPS IFD from the EXIF of every saved file, because the photos can go to public listings. It does not copy XMP on a re-encode. It does not read MakerNotes, which may hold a location in some files.
