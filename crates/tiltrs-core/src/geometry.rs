//! Pure geometry: crop validity, fitting, dragging and preview quads.
//!
//! This module has no I/O and no `image` types. See the crate docs for the
//! coordinate systems.

/// Integer pixel size of an image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Size {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

impl Size {
    /// Build a size from width and height.
    pub const fn new(width: u32, height: u32) -> Size {
        Size { width, height }
    }
    /// Width and height exchanged.
    pub const fn transposed(self) -> Size {
        Size {
            width: self.height,
            height: self.width,
        }
    }
    /// width / height.
    pub fn aspect(self) -> f64 {
        self.width as f64 / self.height as f64
    }
}

/// Axis-aligned rectangle in the crop frame (see crate docs): centre + size,
/// in full-resolution pixels of the oriented image, origin at the image centre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CropRect {
    /// Centre, x.
    pub cx: f64,
    /// Centre, y.
    pub cy: f64,
    /// Width.
    pub w: f64,
    /// Height.
    pub h: f64,
}

impl CropRect {
    /// The whole oriented image: `{0, 0, W, H}`. Valid only at angle 0.
    pub fn full(oriented: Size) -> CropRect {
        CropRect {
            cx: 0.0,
            cy: 0.0,
            w: oriented.width as f64,
            h: oriented.height as f64,
        }
    }
    /// Left edge.
    pub fn left(&self) -> f64 {
        self.cx - self.w / 2.0
    }
    /// Right edge.
    pub fn right(&self) -> f64 {
        self.cx + self.w / 2.0
    }
    /// Top edge.
    pub fn top(&self) -> f64 {
        self.cy - self.h / 2.0
    }
    /// Bottom edge.
    pub fn bottom(&self) -> f64 {
        self.cy + self.h / 2.0
    }
    /// The same picture region after the view turns 90 degrees.
    /// Clockwise: `(cx, cy, w, h) -> (-cy, cx, h, w)`.
    /// Counter-clockwise: `(cx, cy, w, h) -> (cy, -cx, h, w)`.
    pub fn quarter_turned(self, clockwise: bool) -> CropRect {
        if clockwise {
            CropRect {
                cx: -self.cy,
                cy: self.cx,
                w: self.h,
                h: self.w,
            }
        } else {
            CropRect {
                cx: self.cy,
                cy: -self.cx,
                w: self.h,
                h: self.w,
            }
        }
    }

    fn from_edges(left: f64, top: f64, right: f64, bottom: f64) -> CropRect {
        CropRect {
            cx: (left + right) / 2.0,
            cy: (top + bottom) / 2.0,
            w: right - left,
            h: bottom - top,
        }
    }

    fn is_finite(&self) -> bool {
        self.cx.is_finite() && self.cy.is_finite() && self.w.is_finite() && self.h.is_finite()
    }
}

/// Largest absolute fine angle in degrees.
pub const MAX_ANGLE_DEG: f64 = 45.0;
/// Step of the fine angle in degrees.
pub const ANGLE_STEP_DEG: f64 = 0.1;
/// Minimum crop width/height in full-resolution pixels (less if the image is smaller).
pub const MIN_CROP_PX: f64 = 16.0;
/// Tolerance, in pixels, used by `crop_fits`.
pub const FIT_EPS: f64 = 1e-6;

/// Non-destructive edit description. The UI owns it; core applies it at save.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EditParams {
    /// Clockwise 90-degree turns, always 0..=3.
    pub quarter_turns: u8,
    /// Fine rotation in degrees, clockwise positive, in [-45, 45], multiple of 0.1.
    pub angle_deg: f64,
    /// Crop in the crop frame. Must satisfy `crop_fits`.
    pub crop: CropRect,
}

impl EditParams {
    /// No turns, angle 0, crop = the full image.
    pub fn identity(upright: Size) -> EditParams {
        EditParams {
            quarter_turns: 0,
            angle_deg: 0.0,
            crop: CropRect::full(upright),
        }
    }

    /// True when saving would not change any pixel.
    pub fn is_identity(&self, upright: Size) -> bool {
        if self.quarter_turns != 0
            || !self.angle_deg.is_finite()
            || self.angle_deg.abs() >= 1e-9
            || !self.crop.is_finite()
        {
            return false;
        }
        let (w, h) = (upright.width as f64, upright.height as f64);
        self.output_size() == upright
            && (self.crop.left() + w / 2.0).round() == 0.0
            && (self.crop.top() + h / 2.0).round() == 0.0
    }

    /// Size of the oriented image `O` for these params.
    pub fn oriented_size(&self, upright: Size) -> Size {
        if self.quarter_turns % 2 == 1 {
            upright.transposed()
        } else {
            upright
        }
    }

    /// One more 90-degree turn. Turns the crop with the picture; keeps `angle_deg`.
    pub fn with_quarter_turn(self, clockwise: bool) -> EditParams {
        let q = self.quarter_turns % 4;
        EditParams {
            quarter_turns: if clockwise { (q + 1) % 4 } else { (q + 3) % 4 },
            angle_deg: self.angle_deg,
            crop: self.crop.quarter_turned(clockwise),
        }
    }

    /// `(round(crop.w).max(1), round(crop.h).max(1))`.
    pub fn output_size(&self) -> Size {
        Size {
            width: self.crop.w.round().max(1.0) as u32,
            height: self.crop.h.round().max(1.0) as u32,
        }
    }
}

/// Clamp to [-45, 45] and round to the nearest 0.1 (`(a * 10).round() / 10`).
pub fn quantize_angle(angle_deg: f64) -> f64 {
    if angle_deg.is_nan() {
        return 0.0;
    }
    let a = angle_deg.clamp(-MAX_ANGLE_DEG, MAX_ANGLE_DEG);
    // Adding 0.0 turns a negative zero into a positive zero.
    (a * 10.0).round() / 10.0 + 0.0
}

/// Image dimensions as f64, never below one pixel.
fn dims(oriented: Size) -> (f64, f64) {
    (oriented.width.max(1) as f64, oriented.height.max(1) as f64)
}

/// Sine and cosine of the angle; a non-finite angle counts as zero.
fn sin_cos(angle_deg: f64) -> (f64, f64) {
    if angle_deg.is_finite() {
        angle_deg.to_radians().sin_cos()
    } else {
        (0.0, 1.0)
    }
}

/// `R(-theta) * (x, y)`: crop frame to image frame.
fn to_image_frame(s: f64, c: f64, x: f64, y: f64) -> (f64, f64) {
    (c * x + s * y, -s * x + c * y)
}

/// `R(theta) * (x, y)`: image frame to crop frame.
fn to_crop_frame(s: f64, c: f64, x: f64, y: f64) -> (f64, f64) {
    (c * x - s * y, s * x + c * y)
}

/// A usable aspect ratio, or `None`.
fn sane_aspect(aspect: Option<f64>) -> Option<f64> {
    aspect.filter(|r| r.is_finite() && *r > 0.0)
}

/// True when all four corners of `crop` are inside the oriented image rotated
/// by `angle_deg` (tolerance `FIT_EPS`) and `w`, `h` are finite and > 0.
pub fn crop_fits(oriented: Size, angle_deg: f64, crop: &CropRect) -> bool {
    if !angle_deg.is_finite() || !crop.is_finite() || crop.w <= 0.0 || crop.h <= 0.0 {
        return false;
    }
    let (w0, h0) = dims(oriented);
    let (s, c) = sin_cos(angle_deg);
    let (cc, ss) = (c.abs(), s.abs());
    let (a, b) = (crop.w / 2.0, crop.h / 2.0);
    let (ux, uy) = to_image_frame(s, c, crop.cx, crop.cy);
    ux.abs() + a * cc + b * ss <= w0 / 2.0 + FIT_EPS
        && uy.abs() + a * ss + b * cc <= h0 / 2.0 + FIT_EPS
}

/// The largest-area crop centred on the image centre that fits.
/// `aspect` = required w/h, or `None` for the free-form maximum.
pub fn max_crop(oriented: Size, angle_deg: f64, aspect: Option<f64>) -> CropRect {
    let aspect = sane_aspect(aspect);
    let angle = if angle_deg.is_finite() {
        angle_deg
    } else {
        0.0
    };
    let (s, c) = sin_cos(angle);
    let (cc, ss) = (c.abs(), s.abs());
    if cc < ss {
        // Beyond 45 degrees the same picture is the transposed image turned
        // back by 90 degrees. The crop frame stays the same.
        let reduced = angle - 90.0 * angle.signum();
        return max_crop(oriented.transposed(), reduced, aspect);
    }
    let (w0, h0) = dims(oriented);
    let (w, h) = match aspect {
        None => {
            if ss < 1e-12 {
                return CropRect {
                    cx: 0.0,
                    cy: 0.0,
                    w: w0,
                    h: h0,
                };
            }
            let (long, short) = (w0.max(h0), w0.min(h0));
            if short <= 2.0 * ss * cc * long || (ss - cc).abs() < 1e-12 {
                let x = short / 2.0;
                if w0 >= h0 {
                    (x / ss, x / cc)
                } else {
                    (x / cc, x / ss)
                }
            } else {
                let d = cc * cc - ss * ss;
                ((w0 * cc - h0 * ss) / d, (h0 * cc - w0 * ss) / d)
            }
        }
        Some(r) => {
            let h = (w0 / (r * cc + ss)).min(h0 / (r * ss + cc));
            (r * h, h)
        }
    };
    let k = 1.0 - 1e-12;
    CropRect {
        cx: 0.0,
        cy: 0.0,
        w: w * k,
        h: h * k,
    }
}

/// The nearest valid crop to `crop`. Order of operations:
/// 1. if `aspect` is given, change w/h to that ratio and keep the area;
/// 2. scale the size down uniformly, only as far as necessary to fit somewhere;
/// 3. move the centre the minimum distance (in the image frame) to fit.
///
/// Total and idempotent; the result always satisfies `crop_fits`.
pub fn fit_crop(oriented: Size, angle_deg: f64, crop: CropRect, aspect: Option<f64>) -> CropRect {
    let aspect = sane_aspect(aspect);
    let angle = if angle_deg.is_finite() {
        angle_deg
    } else {
        0.0
    };
    // 1. Sanitise.
    let fallback = max_crop(oriented, angle, aspect);
    let pick = |v: f64, f: f64| if v.is_finite() { v } else { f };
    // Far beyond any valid crop, but small enough that the area cannot overflow.
    let limit = 1e6 * f64::from(oriented.width.max(oriented.height).max(1));
    let mut r = CropRect {
        cx: pick(crop.cx, fallback.cx).clamp(-limit, limit),
        cy: pick(crop.cy, fallback.cy).clamp(-limit, limit),
        w: pick(crop.w, fallback.w).clamp(1e-3, limit),
        h: pick(crop.h, fallback.h).clamp(1e-3, limit),
    };
    // 2. Aspect ratio, keeping the area.
    if let Some(a) = aspect
        && (r.w / r.h - a).abs() > 1e-9 * a
    {
        let area = r.w * r.h;
        r.h = (area / a).sqrt();
        r.w = a * r.h;
    }
    if crop_fits(oriented, angle, &r) {
        return r;
    }
    // 3. Uniform shrink.
    let (w0, h0) = dims(oriented);
    let (s, c) = sin_cos(angle);
    let (cc, ss) = (c.abs(), s.abs());
    let (a, b) = (r.w / 2.0, r.h / 2.0);
    let k = 1.0f64
        .min((w0 / 2.0) / (a * cc + b * ss))
        .min((h0 / 2.0) / (a * ss + b * cc));
    if k < 1.0 {
        let k = k * (1.0 - 1e-12);
        r.w *= k;
        r.h *= k;
    }
    // 4. Centre clamp in the image frame.
    let (a, b) = (r.w / 2.0, r.h / 2.0);
    let mx = (w0 / 2.0 - a * cc - b * ss).max(0.0);
    let my = (h0 / 2.0 - a * ss - b * cc).max(0.0);
    let (ux, uy) = to_image_frame(s, c, r.cx, r.cy);
    let (cx, cy) = to_crop_frame(s, c, ux.clamp(-mx, mx), uy.clamp(-my, my));
    r.cx = cx;
    r.cy = cy;
    r
}

/// Part of the crop rectangle that the pointer holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Handle {
    /// The inside of the rectangle.
    Move,
    /// Top edge.
    N,
    /// Bottom edge.
    S,
    /// Right edge.
    E,
    /// Left edge.
    W,
    /// Top-right corner.
    NE,
    /// Top-left corner.
    NW,
    /// Bottom-right corner.
    SE,
    /// Bottom-left corner.
    SW,
}

impl Handle {
    /// Horizontal side: `Some(true)` east, `Some(false)` west.
    fn x_side(self) -> Option<bool> {
        match self {
            Handle::E | Handle::NE | Handle::SE => Some(true),
            Handle::W | Handle::NW | Handle::SW => Some(false),
            _ => None,
        }
    }
    /// Vertical side: `Some(true)` south, `Some(false)` north.
    fn y_side(self) -> Option<bool> {
        match self {
            Handle::S | Handle::SE | Handle::SW => Some(true),
            Handle::N | Handle::NE | Handle::NW => Some(false),
            _ => None,
        }
    }
}

/// The crop for a pointer drag. `start` is the crop when the drag began;
/// `(dx, dy)` is the total pointer movement since then, in crop-frame pixels.
/// Resize handles keep the opposite edge/corner fixed and stop at the image
/// boundary; `Move` slides along the boundary. With `aspect`, w/h is kept.
/// The result always satisfies `crop_fits`. Zero movement returns `start`
/// (after `fit_crop`).
pub fn drag_crop(
    oriented: Size,
    angle_deg: f64,
    start: CropRect,
    handle: Handle,
    dx: f64,
    dy: f64,
    aspect: Option<f64>,
) -> CropRect {
    let aspect = sane_aspect(aspect);
    let dx = if dx.is_finite() { dx } else { 0.0 };
    let dy = if dy.is_finite() { dy } else { 0.0 };
    let s0 = fit_crop(oriented, angle_deg, start, aspect);
    if handle == Handle::Move {
        let moved = CropRect {
            cx: s0.cx + dx,
            cy: s0.cy + dy,
            ..s0
        };
        return fit_crop(oriented, angle_deg, moved, aspect);
    }
    if dx == 0.0 && dy == 0.0 {
        return s0;
    }
    let (lf, tp, rt, bt) = (s0.left(), s0.top(), s0.right(), s0.bottom());
    let min_x = MIN_CROP_PX.min(s0.w);
    let min_y = MIN_CROP_PX.min(s0.h);
    let xs = handle.x_side();
    let ys = handle.y_side();

    let desired = match aspect {
        None => {
            let (mut l, mut t, mut r, mut b) = (lf, tp, rt, bt);
            match xs {
                Some(true) => r = (rt + dx).max(lf + min_x),
                Some(false) => l = (lf + dx).min(rt - min_x),
                None => {}
            }
            match ys {
                Some(true) => b = (bt + dy).max(tp + min_y),
                Some(false) => t = (tp + dy).min(bt - min_y),
                None => {}
            }
            CropRect::from_edges(l, t, r, b)
        }
        Some(ratio) => {
            // Anchor (fixed) and moving coordinates, per axis.
            let ax = if xs == Some(true) { lf } else { rt };
            let ay = if ys == Some(true) { tp } else { bt };
            let mvx = if xs == Some(true) { rt } else { lf };
            let mvy = if ys == Some(true) { bt } else { tp };
            let sx = if xs == Some(true) { 1.0 } else { -1.0 };
            let sy = if ys == Some(true) { 1.0 } else { -1.0 };
            let rw = min_x.max(sx * (mvx + dx - ax));
            let rh = min_y.max(sy * (mvy + dy - ay));
            let (w, h) = match (xs, ys) {
                (Some(_), Some(_)) => {
                    let w = rw.max(rh * ratio);
                    (w, w / ratio)
                }
                (Some(_), None) => {
                    let w = rw.max(min_y * ratio);
                    (w, w / ratio)
                }
                _ => {
                    let h = rh.max(min_x / ratio);
                    (h * ratio, h)
                }
            };
            let cx = match xs {
                Some(_) => ax + sx * w / 2.0,
                None => s0.cx,
            };
            let cy = match ys {
                Some(_) => ay + sy * h / 2.0,
                None => s0.cy,
            };
            CropRect { cx, cy, w, h }
        }
    };

    let joint = furthest_fit(oriented, angle_deg, s0, desired);
    if aspect.is_some() || xs.is_none() || ys.is_none() {
        return joint;
    }
    // Free corner: an axis that reached the boundary must not hold the other one.
    let along_x = CropRect {
        cx: desired.cx,
        w: desired.w,
        ..joint
    };
    let after_x = furthest_fit(oriented, angle_deg, joint, along_x);
    let along_y = CropRect {
        cy: desired.cy,
        h: desired.h,
        ..after_x
    };
    furthest_fit(oriented, angle_deg, after_x, along_y)
}

/// The last rectangle that fits on the straight path from `from`, which fits,
/// to `to`. The set of valid rectangles is convex, so bisection finds it.
fn furthest_fit(oriented: Size, angle_deg: f64, from: CropRect, to: CropRect) -> CropRect {
    if crop_fits(oriented, angle_deg, &to) {
        return to;
    }
    let lerp = |t: f64| CropRect {
        cx: from.cx + t * (to.cx - from.cx),
        cy: from.cy + t * (to.cy - from.cy),
        w: from.w + t * (to.w - from.w),
        h: from.h + t * (to.h - from.h),
    };
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    for _ in 0..40 {
        let mid = (lo + hi) / 2.0;
        if crop_fits(oriented, angle_deg, &lerp(mid)) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lerp(lo)
}

/// Named crop aspect ratios offered by the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AspectPreset {
    /// No constraint.
    Free,
    /// The aspect of the oriented image.
    Original,
    /// 1:1.
    Square,
    /// 4:3.
    FourThree,
    /// 3:2.
    ThreeTwo,
    /// 16:9.
    SixteenNine,
}

impl AspectPreset {
    /// Every preset, in display order.
    pub const ALL: [AspectPreset; 6] = [
        AspectPreset::Free,
        AspectPreset::Original,
        AspectPreset::Square,
        AspectPreset::FourThree,
        AspectPreset::ThreeTwo,
        AspectPreset::SixteenNine,
    ];

    /// "Free", "Original", "1:1", "4:3", "3:2", "16:9".
    pub fn label(self) -> &'static str {
        match self {
            AspectPreset::Free => "Free",
            AspectPreset::Original => "Original",
            AspectPreset::Square => "1:1",
            AspectPreset::FourThree => "4:3",
            AspectPreset::ThreeTwo => "3:2",
            AspectPreset::SixteenNine => "16:9",
        }
    }

    /// Required w/h. `Free` -> `None`. `Original` -> `oriented.aspect()`.
    /// The fixed presets are landscape (4/3, 3/2, 16/9). `swapped` inverts the
    /// ratio (portrait/landscape swap); no effect on `Free` and `Square`.
    pub fn ratio(self, oriented: Size, swapped: bool) -> Option<f64> {
        let r = match self {
            AspectPreset::Free => return None,
            AspectPreset::Square => return Some(1.0),
            AspectPreset::Original => {
                if oriented.width == 0 || oriented.height == 0 {
                    return None;
                }
                oriented.aspect()
            }
            AspectPreset::FourThree => 4.0 / 3.0,
            AspectPreset::ThreeTwo => 3.0 / 2.0,
            AspectPreset::SixteenNine => 16.0 / 9.0,
        };
        Some(if swapped { 1.0 / r } else { r })
    }
}

/// One corner of the picture for the preview mesh.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QuadVertex {
    /// Position in the crop frame (full-resolution pixels, origin = image centre).
    pub pos: [f64; 2],
    /// Texture coordinate in the UPRIGHT preview texture, 0..=1.
    pub uv: [f32; 2],
}

/// The four corners of the oriented, rotated image, in the order TL, TR, BR, BL
/// of the oriented image. Draw as triangles (0,1,2) and (0,2,3). The UI
/// multiplies `pos` by its zoom and adds the canvas centre; nothing else.
pub fn image_quad(upright: Size, quarter_turns: u8, angle_deg: f64) -> [QuadVertex; 4] {
    let q = (quarter_turns % 4) as usize;
    let oriented = if q % 2 == 1 {
        upright.transposed()
    } else {
        upright
    };
    let (w, h) = dims(oriented);
    let (s, c) = sin_cos(angle_deg);
    let corners = [
        (-w / 2.0, -h / 2.0),
        (w / 2.0, -h / 2.0),
        (w / 2.0, h / 2.0),
        (-w / 2.0, h / 2.0),
    ];
    let uv_upright = [[0.0f32, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    std::array::from_fn(|i| {
        let (x, y) = to_crop_frame(s, c, corners[i].0, corners[i].1);
        QuadVertex {
            pos: [x, y],
            uv: uv_upright[(i + 3 * q) % 4],
        }
    })
}
