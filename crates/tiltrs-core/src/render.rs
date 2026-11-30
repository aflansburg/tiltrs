//! Rotate-and-crop rendering at full resolution.

use image::{DynamicImage, ImageBuffer, Pixel, Primitive};
use num_traits::ToPrimitive;

use crate::error::{Error, Result};
use crate::geometry::{CropRect, EditParams, Size, crop_fits};
use crate::load::LoadedImage;

/// Check `params` against the upright size. Used by `render` and `save`.
pub(crate) fn validate(upright: Size, params: &EditParams) -> Result<()> {
    if params.quarter_turns > 3 {
        return Err(Error::InvalidParams(format!(
            "quarter_turns must be 0..=3, got {}",
            params.quarter_turns
        )));
    }
    let oriented = params.oriented_size(upright);
    if !crop_fits(oriented, params.angle_deg, &params.crop) {
        return Err(Error::InvalidParams(format!(
            "crop {:?} does not fit the {}x{} image at {} degrees",
            params.crop, oriented.width, oriented.height, params.angle_deg
        )));
    }
    Ok(())
}

/// Apply `params` to the full-resolution pixels. Bilinear interpolation; a pure
/// pixel copy when `angle_deg == 0`. Returns `InvalidParams` if
/// `quarter_turns > 3` or `!crop_fits(..)`. Every output pixel comes from
/// inside the source image.
pub fn render(image: &LoadedImage, params: &EditParams) -> Result<DynamicImage> {
    validate(image.size(), params)?;
    let rotated;
    let oriented: &DynamicImage = match params.quarter_turns {
        0 => &image.pixels,
        1 => {
            rotated = image.pixels.rotate90();
            &rotated
        }
        2 => {
            rotated = image.pixels.rotate180();
            &rotated
        }
        _ => {
            rotated = image.pixels.rotate270();
            &rotated
        }
    };
    let (w, h) = (oriented.width(), oriented.height());
    let crop = params.crop;
    let out = params.output_size();

    if params.angle_deg.abs() < 1e-9 {
        let out_w = out.width.min(w);
        let out_h = out.height.min(h);
        let x0 = (crop.left() + f64::from(w) / 2.0)
            .round()
            .clamp(0.0, f64::from(w - out_w)) as u32;
        let y0 = (crop.top() + f64::from(h) / 2.0)
            .round()
            .clamp(0.0, f64::from(h - out_h)) as u32;
        return Ok(oriented.crop_imm(x0, y0, out_w, out_h));
    }

    let angle = params.angle_deg;
    let (ow, oh) = (out.width, out.height);
    Ok(match oriented {
        DynamicImage::ImageLuma8(b) => {
            DynamicImage::ImageLuma8(resample(b, &crop, angle, ow, oh, true))
        }
        DynamicImage::ImageLumaA8(b) => {
            DynamicImage::ImageLumaA8(resample(b, &crop, angle, ow, oh, true))
        }
        DynamicImage::ImageRgb8(b) => {
            DynamicImage::ImageRgb8(resample(b, &crop, angle, ow, oh, true))
        }
        DynamicImage::ImageRgba8(b) => {
            DynamicImage::ImageRgba8(resample(b, &crop, angle, ow, oh, true))
        }
        DynamicImage::ImageLuma16(b) => {
            DynamicImage::ImageLuma16(resample(b, &crop, angle, ow, oh, true))
        }
        DynamicImage::ImageLumaA16(b) => {
            DynamicImage::ImageLumaA16(resample(b, &crop, angle, ow, oh, true))
        }
        DynamicImage::ImageRgb16(b) => {
            DynamicImage::ImageRgb16(resample(b, &crop, angle, ow, oh, true))
        }
        DynamicImage::ImageRgba16(b) => {
            DynamicImage::ImageRgba16(resample(b, &crop, angle, ow, oh, true))
        }
        DynamicImage::ImageRgb32F(b) => {
            DynamicImage::ImageRgb32F(resample(b, &crop, angle, ow, oh, false))
        }
        DynamicImage::ImageRgba32F(b) => {
            DynamicImage::ImageRgba32F(resample(b, &crop, angle, ow, oh, false))
        }
        other => DynamicImage::ImageRgba8(resample(&other.to_rgba8(), &crop, angle, ow, oh, true)),
    })
}

/// Inverse-map every output pixel into `src` and blend four taps bilinearly.
/// `integer` selects round-to-nearest with clamping to the channel range.
fn resample<P>(
    src: &ImageBuffer<P, Vec<P::Subpixel>>,
    crop: &CropRect,
    angle_deg: f64,
    out_w: u32,
    out_h: u32,
    integer: bool,
) -> ImageBuffer<P, Vec<P::Subpixel>>
where
    P: Pixel,
    P::Subpixel: Primitive,
{
    let (w, h) = (src.width() as usize, src.height() as usize);
    let nch = usize::from(P::CHANNEL_COUNT);
    let raw = src.as_raw();
    let (s, c) = angle_deg.to_radians().sin_cos();
    let (half_w, half_h) = (w as f64 / 2.0, h as f64 / 2.0);
    let max_value = if integer {
        <P::Subpixel as Primitive>::DEFAULT_MAX_VALUE
            .to_f32()
            .unwrap_or(f32::MAX)
    } else {
        f32::MAX
    };
    let to_f32 = |v: P::Subpixel| v.to_f32().unwrap_or(0.0);

    let mut out = ImageBuffer::<P, Vec<P::Subpixel>>::new(out_w, out_h);
    for (i, j, pixel) in out.enumerate_pixels_mut() {
        let px = crop.left() + (f64::from(i) + 0.5) * crop.w / f64::from(out_w);
        let py = crop.top() + (f64::from(j) + 0.5) * crop.h / f64::from(out_h);
        let vx = c * px + s * py;
        let vy = -s * px + c * py;
        let fx = vx + half_w - 0.5;
        let fy = vy + half_h - 0.5;
        let (x0f, y0f) = (fx.floor(), fy.floor());
        let (tx, ty) = ((fx - x0f) as f32, (fy - y0f) as f32);
        let clamp = |v: f64, n: usize| v.clamp(0.0, (n - 1) as f64) as usize;
        let (xa, xb) = (clamp(x0f, w), clamp(x0f + 1.0, w));
        let (ya, yb) = (clamp(y0f, h), clamp(y0f + 1.0, h));
        let base = |x: usize, y: usize| (y * w + x) * nch;
        let (i00, i10, i01, i11) = (base(xa, ya), base(xb, ya), base(xa, yb), base(xb, yb));
        for (ch, dst) in pixel.channels_mut().iter_mut().enumerate() {
            let top = to_f32(raw[i00 + ch]) * (1.0 - tx) + to_f32(raw[i10 + ch]) * tx;
            let bottom = to_f32(raw[i01 + ch]) * (1.0 - tx) + to_f32(raw[i11 + ch]) * tx;
            let v = top * (1.0 - ty) + bottom * ty;
            let v = if integer {
                (v + 0.5).clamp(0.0, max_value).floor()
            } else {
                v
            };
            *dst = num_traits::NumCast::from(v)
                .unwrap_or(<P::Subpixel as Primitive>::DEFAULT_MIN_VALUE);
        }
    }
    out
}
