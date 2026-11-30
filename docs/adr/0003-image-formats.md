# 0003. Image formats

Status: Accepted
Date: 2026-11-29

## Context

The app must open and save common image files. A file must keep its format after an edit.

## Decision

Support JPEG, PNG, WebP, TIFF and BMP through the `image` crate. The extensions are jpg, jpeg, png, webp, tif, tiff and bmp (case-insensitive). The app saves a file in the format it was loaded from. The app does not support HEIC or RAW.

`load` takes the format from the file content. The extension is the fallback. A file with a `.jpg` extension that holds PNG data loads as `Format::Png`.

The encoders are:

| Format | Encoder |
|---|---|
| JPEG | `JpegEncoder::new_with_quality(w, 92)` |
| PNG | `PngEncoder::new_with_quality(w, CompressionType::Default, FilterType::Adaptive)` |
| WebP | `WebPEncoder::new_lossless(w)` |
| TIFF | `TiffEncoder::new(w)` |
| BMP | `BmpEncoder::new(&mut w)` |

`to_encodable` converts La to Rgba for TIFF. The JPEG, WebP and BMP encoders convert to 8-bit.

## Consequences

- Accepted limit: `image` has no lossy WebP encoder. A lossy WebP source becomes a lossless file, often several times larger. The alternative is the `webp` crate (libwebp, C code).
- Accepted limit: `image` default decoder limits apply (about 512 MiB allocation). A larger file shows a load error, not a crash.
- Accepted limit: TIFF output loses EXIF tags. See ADR 0008.
- Accepted limit: alpha is interpolated without premultiplication. Transparent images can show slight fringes on rotated edges. See ADR 0005.
- Render keeps bit depth and colour type.
