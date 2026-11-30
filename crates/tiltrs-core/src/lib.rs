//! tiltrs-core: scan, load, crop, rotate and save images. No UI dependencies.
//!
//! # Coordinate systems
//!
//! * **Upright image `U`**: the decoded pixels after the EXIF orientation is
//!   applied. Size `(W0, H0)`. `LoadedImage` always holds `U`.
//! * **Oriented image `O`**: `U` rotated clockwise by `quarter_turns * 90` degrees
//!   (lossless). Size `(W, H)` = `(W0, H0)` when `quarter_turns` is even, else
//!   `(H0, W0)`.
//! * **Crop frame**: the output/screen-aligned frame. Origin = the centre of `O`.
//!   +x = right, +y = down. Unit = one full-resolution pixel of `O` (f64).
//!   `O` is rotated about the origin by `angle_deg`; a positive angle turns the
//!   picture clockwise as the user sees it. A point `v` of `O` (relative to its
//!   centre) appears in the crop frame at `p = R(angle) * v`, with
//!   `R(a) = [[cos a, -sin a], [sin a, cos a]]`.
//! * `CropRect` is axis-aligned in the crop frame, i.e. it is expressed AFTER
//!   the quarter turns and AFTER the fine rotation, in full-resolution pixels,
//!   not normalised. Quarter turns are applied first, the fine angle second.
//!   The total visual rotation is `quarter_turns * 90 + angle_deg` clockwise.
//! * The saved image is `round(crop.w) x round(crop.h)` pixels.

#![deny(missing_docs)]

mod error;
mod exif;
mod format;
mod geometry;
mod load;
mod render;
mod save;
mod scan;
mod source;

pub use error::{Error, Result};
pub use format::Format;
pub use geometry::{
    ANGLE_STEP_DEG, AspectPreset, CropRect, EditParams, FIT_EPS, Handle, MAX_ANGLE_DEG,
    MIN_CROP_PX, QuadVertex, Size, crop_fits, drag_crop, fit_crop, image_quad, max_crop,
    quantize_angle,
};
pub use image;
pub use load::{LoadedImage, Preview, load};
pub use render::render;
pub use save::{SaveMode, SaveOutcome, save, save_copy_path};
pub use scan::{ImageEntry, scan_dir};
