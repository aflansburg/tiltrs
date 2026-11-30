//! Draws the 1024x1024 placeholder app icon. Usage: gen_icon <out.png>

use tiltrs_core::image::{Rgba, RgbaImage};

const SIZE: u32 = 1024;

/// Signed distance to a rounded box centred at the origin (negative inside).
fn sd_round_box(x: f32, y: f32, half: f32, radius: f32) -> f32 {
    let qx = x.abs() - (half - radius);
    let qy = y.abs() - (half - radius);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius
}

/// Signed distance to an axis-aligned box with half extents (hx, hy).
fn sd_box(x: f32, y: f32, hx: f32, hy: f32) -> f32 {
    let qx = x.abs() - hx;
    let qy = y.abs() - hy;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0)
}

fn blend(dst: &mut Rgba<u8>, src: [u8; 3], coverage: f32) {
    let c = coverage.clamp(0.0, 1.0);
    for (d, s) in dst.0.iter_mut().zip(src) {
        *d = (f32::from(*d) * (1.0 - c) + f32::from(s) * c).round() as u8;
    }
    let a = f32::from(dst.0[3]) / 255.0;
    dst.0[3] = ((a + (1.0 - a) * c) * 255.0).round() as u8;
}

fn main() {
    let out = std::env::args().nth(1).expect("usage: gen_icon <out.png>");
    let mut img = RgbaImage::from_pixel(SIZE, SIZE, Rgba([0, 0, 0, 0]));
    let centre = SIZE as f32 / 2.0;
    let (sin, cos) = 8.0_f32.to_radians().sin_cos();

    for py in 0..SIZE {
        for px in 0..SIZE {
            let x = px as f32 + 0.5 - centre;
            let y = py as f32 + 0.5 - centre;
            let pixel = img.get_pixel_mut(px, py);

            // Background: rounded square with a margin.
            let bg = sd_round_box(x, y, 412.0, 185.0);
            blend(pixel, [28, 30, 38], 0.5 - bg);
            let inside = (0.5 - bg).clamp(0.0, 1.0);

            // White outline tilted 8 degrees.
            let rx = x * cos + y * sin;
            let ry = -x * sin + y * cos;
            let d = sd_box(rx, ry, 300.0, 230.0);
            blend(pixel, [255, 255, 255], (0.5 - (d.abs() - 14.0)) * inside);

            // Axis-aligned accent crop frame.
            let f = sd_box(x, y, 190.0, 140.0);
            blend(pixel, [255, 176, 32], (0.5 - (f.abs() - 10.0)) * inside);
        }
    }
    img.save(&out).expect("write png");
}
