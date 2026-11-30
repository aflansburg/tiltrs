//! Pure geometry tests.

mod common;

use common::Lcg;
use tiltrs_core::*;

const ASPECTS: [Option<f64>; 6] = [
    None,
    Some(1.0),
    Some(4.0 / 3.0),
    Some(3.0 / 2.0),
    Some(16.0 / 9.0),
    Some(0.75),
];

fn rand_dim(rng: &mut Lcg) -> u32 {
    if rng.next_f64() < 0.3 {
        rng.int(1, 60)
    } else {
        rng.int(1, 8000)
    }
}

fn rand_size(rng: &mut Lcg) -> Size {
    Size::new(rand_dim(rng), rand_dim(rng))
}

fn rand_angle(rng: &mut Lcg) -> f64 {
    quantize_angle(f64::from(rng.int(0, 900)) / 10.0 - 45.0)
}

fn rand_aspect(rng: &mut Lcg) -> Option<f64> {
    ASPECTS[rng.int(0, 5) as usize]
}

fn rand_crop(rng: &mut Lcg, size: Size) -> CropRect {
    let m = f64::from(size.width.max(size.height));
    CropRect {
        cx: rng.range(-m, m),
        cy: rng.range(-m, m),
        w: rng.range(0.01, 2.0 * m),
        h: rng.range(0.01, 2.0 * m),
    }
}

fn close(a: &CropRect, b: &CropRect, eps: f64) -> bool {
    (a.cx - b.cx).abs() <= eps
        && (a.cy - b.cy).abs() <= eps
        && (a.w - b.w).abs() <= eps
        && (a.h - b.h).abs() <= eps
}

#[test]
fn fit_crop_fits_and_is_idempotent() {
    let mut rng = Lcg(1);
    for _ in 0..2000 {
        let size = rand_size(&mut rng);
        let angle = rand_angle(&mut rng);
        let aspect = rand_aspect(&mut rng);
        let crop = rand_crop(&mut rng, size);
        let once = fit_crop(size, angle, crop, aspect);
        assert!(
            crop_fits(size, angle, &once),
            "{size:?} {angle} {crop:?} {once:?}"
        );
        let twice = fit_crop(size, angle, once, aspect);
        assert!(close(&once, &twice, 1e-6), "{once:?} vs {twice:?}");
    }
}

#[test]
fn fit_crop_keeps_a_crop_that_fits() {
    let mut rng = Lcg(2);
    let mut kept = 0;
    for _ in 0..2000 {
        let size = rand_size(&mut rng);
        let angle = rand_angle(&mut rng);
        let big = max_crop(size, angle, None);
        let k = rng.range(0.05, 1.0);
        let crop = CropRect {
            cx: rng.range(-1.0, 1.0) * big.w * 0.1,
            cy: rng.range(-1.0, 1.0) * big.h * 0.1,
            w: big.w * k,
            h: big.h * k,
        };
        if crop_fits(size, angle, &crop) {
            kept += 1;
            assert_eq!(fit_crop(size, angle, crop, None), crop);
        }
    }
    assert!(kept > 200, "only {kept} cases fit");
}

#[test]
fn fit_crop_is_total() {
    let size = Size::new(100, 50);
    for bad in [f64::NAN, f64::INFINITY, -f64::INFINITY, 0.0, -5.0] {
        let crop = CropRect {
            cx: bad,
            cy: bad,
            w: bad,
            h: bad,
        };
        for aspect in ASPECTS {
            let r = fit_crop(size, 10.0, crop, aspect);
            assert!(crop_fits(size, 10.0, &r), "{bad} {r:?}");
        }
    }
    let r = fit_crop(size, f64::NAN, CropRect::full(size), None);
    assert!(r.w.is_finite() && r.h.is_finite());
}

#[test]
fn max_crop_is_tight_and_keeps_aspect() {
    let mut rng = Lcg(3);
    for _ in 0..2000 {
        let size = rand_size(&mut rng);
        let angle = rand_angle(&mut rng);
        let aspect = rand_aspect(&mut rng);
        let m = max_crop(size, angle, aspect);
        assert!(
            crop_fits(size, angle, &m),
            "{size:?} {angle} {aspect:?} {m:?}"
        );
        let bigger = CropRect {
            w: m.w * 1.001,
            h: m.h * 1.001,
            ..m
        };
        assert!(
            !crop_fits(size, angle, &bigger),
            "{size:?} {angle} {aspect:?} {m:?}"
        );
        if let Some(r) = aspect {
            assert!((m.w / m.h - r).abs() <= 1e-9 * r.max(1.0), "{m:?} {r}");
        }
        let mirrored = max_crop(size, -angle, aspect);
        assert!(close(&m, &mirrored, 1e-9));
    }
}

#[test]
fn max_crop_check_values() {
    let m = max_crop(Size::new(100, 100), 45.0, None);
    assert!(
        (m.w - 70.7107).abs() < 1e-3 && (m.h - 70.7107).abs() < 1e-3,
        "{m:?}"
    );
    let m = max_crop(Size::new(200, 100), 30.0, None);
    assert!(
        (m.w - 100.0).abs() < 1e-3 && (m.h - 57.735).abs() < 1e-3,
        "{m:?}"
    );
    for (w, h) in [(1, 1), (640, 480), (480, 640), (8000, 3)] {
        let m = max_crop(Size::new(w, h), 0.0, None);
        assert!((m.w - f64::from(w)).abs() < 1e-6 && (m.h - f64::from(h)).abs() < 1e-6);
        assert_eq!((m.cx, m.cy), (0.0, 0.0));
    }
}

#[test]
fn max_crop_beyond_45_degrees_still_fits() {
    for angle in [46.0, 60.0, 90.0, -75.0] {
        let size = Size::new(300, 200);
        let m = max_crop(size, angle, None);
        assert!(crop_fits(size, angle, &m), "{angle} {m:?}");
        assert!(m.w > 1.0 && m.h > 1.0);
    }
}

#[test]
fn crop_fits_matches_brute_force() {
    let mut rng = Lcg(4);
    let mut checked = 0;
    for _ in 0..4000 {
        let size = rand_size(&mut rng);
        let angle = rand_angle(&mut rng);
        let big = max_crop(size, angle, None);
        let crop = CropRect {
            cx: rng.range(-0.6, 0.6) * f64::from(size.width),
            cy: rng.range(-0.6, 0.6) * f64::from(size.height),
            w: big.w * rng.range(0.1, 1.3),
            h: big.h * rng.range(0.1, 1.3),
        };
        let (s, c) = angle.to_radians().sin_cos();
        let mut excess = f64::MIN;
        for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let px = crop.cx + sx * crop.w / 2.0;
            let py = crop.cy + sy * crop.h / 2.0;
            let vx = c * px + s * py;
            let vy = -s * px + c * py;
            excess = excess
                .max(vx.abs() - f64::from(size.width) / 2.0)
                .max(vy.abs() - f64::from(size.height) / 2.0);
        }
        if excess.abs() < 1e-5 {
            continue;
        }
        checked += 1;
        assert_eq!(
            crop_fits(size, angle, &crop),
            excess < 0.0,
            "{size:?} {angle} {crop:?}"
        );
    }
    assert!(checked > 1000);
}

#[test]
fn crop_fits_rejects_bad_numbers() {
    let size = Size::new(100, 100);
    let ok = CropRect {
        cx: 0.0,
        cy: 0.0,
        w: 10.0,
        h: 10.0,
    };
    assert!(crop_fits(size, 0.0, &ok));
    assert!(!crop_fits(size, f64::NAN, &ok));
    assert!(!crop_fits(size, 0.0, &CropRect { w: 0.0, ..ok }));
    assert!(!crop_fits(size, 0.0, &CropRect { h: -1.0, ..ok }));
    assert!(!crop_fits(size, 0.0, &CropRect { cx: f64::NAN, ..ok }));
    assert!(!crop_fits(
        size,
        0.0,
        &CropRect {
            w: f64::INFINITY,
            ..ok
        }
    ));
}

const HANDLES: [Handle; 9] = [
    Handle::Move,
    Handle::N,
    Handle::S,
    Handle::E,
    Handle::W,
    Handle::NE,
    Handle::NW,
    Handle::SE,
    Handle::SW,
];

#[test]
fn drag_crop_invariants() {
    let mut rng = Lcg(5);
    for _ in 0..3000 {
        let size = Size::new(rng.int(20, 8000), rng.int(20, 8000));
        let angle = rand_angle(&mut rng);
        let aspect = rand_aspect(&mut rng);
        let start = rand_crop(&mut rng, size);
        let handle = HANDLES[rng.int(0, 8) as usize];
        let s0 = fit_crop(size, angle, start, aspect);
        let m = f64::from(size.width.max(size.height));
        let (dx, dy) = (rng.range(-m, m), rng.range(-m, m));
        let r = drag_crop(size, angle, start, handle, dx, dy, aspect);
        let ctx = format!("{size:?} {angle} {aspect:?} {handle:?} {dx} {dy} {s0:?} {r:?}");

        assert!(crop_fits(size, angle, &r), "{ctx}");
        if let Some(a) = aspect {
            assert!((r.w / r.h - a).abs() <= 1e-9 * a, "{ctx}");
        }
        let eps = 1e-6;
        if handle == Handle::Move {
            assert!(
                (r.w - s0.w).abs() < eps && (r.h - s0.h).abs() < eps,
                "{ctx}"
            );
        } else {
            assert!(r.w >= MIN_CROP_PX.min(s0.w) - eps, "{ctx}");
            assert!(r.h >= MIN_CROP_PX.min(s0.h) - eps, "{ctx}");
            let fixed_left = matches!(handle, Handle::E | Handle::NE | Handle::SE);
            let fixed_right = matches!(handle, Handle::W | Handle::NW | Handle::SW);
            let fixed_top = matches!(handle, Handle::S | Handle::SE | Handle::SW);
            let fixed_bottom = matches!(handle, Handle::N | Handle::NE | Handle::NW);
            if fixed_left {
                assert!((r.left() - s0.left()).abs() < eps, "{ctx}");
            }
            if fixed_right {
                assert!((r.right() - s0.right()).abs() < eps, "{ctx}");
            }
            if fixed_top {
                assert!((r.top() - s0.top()).abs() < eps, "{ctx}");
            }
            if fixed_bottom {
                assert!((r.bottom() - s0.bottom()).abs() < eps, "{ctx}");
            }
        }

        let zero = drag_crop(size, angle, start, handle, 0.0, 0.0, aspect);
        assert!(close(&zero, &s0, 1e-9), "{ctx}");
    }
}

#[test]
fn drag_crop_far_drag_ends_on_the_boundary() {
    let mut rng = Lcg(6);
    for _ in 0..1500 {
        let size = Size::new(rng.int(50, 8000), rng.int(50, 8000));
        let angle = rand_angle(&mut rng);
        let aspect = rand_aspect(&mut rng);
        let big = max_crop(size, angle, aspect);
        let start = CropRect {
            w: big.w * rng.range(0.2, 0.7),
            h: big.h * rng.range(0.2, 0.7),
            ..big
        };
        let handle = HANDLES[rng.int(0, 8) as usize];
        let far = 1e7;
        let dx = match handle {
            Handle::E | Handle::NE | Handle::SE => far,
            Handle::W | Handle::NW | Handle::SW => -far,
            Handle::Move => far,
            _ => 0.0,
        };
        let dy = match handle {
            Handle::S | Handle::SE | Handle::SW => far,
            Handle::N | Handle::NE | Handle::NW => -far,
            Handle::Move => far,
            _ => 0.0,
        };
        let r = drag_crop(size, angle, start, handle, dx, dy, aspect);
        assert!(crop_fits(size, angle, &r));
        let grown = CropRect {
            w: r.w + 1.0,
            h: r.h + 1.0,
            ..r
        };
        assert!(
            !crop_fits(size, angle, &grown),
            "{size:?} {angle} {aspect:?} {handle:?} {r:?}"
        );
    }
}

#[test]
fn drag_crop_move_slides_along_the_boundary() {
    let size = Size::new(400, 300);
    let start = CropRect {
        cx: 0.0,
        cy: 0.0,
        w: 100.0,
        h: 100.0,
    };
    let r = drag_crop(size, 0.0, start, Handle::Move, 1e6, 20.0, None);
    assert!((r.right() - 200.0).abs() < 1e-6);
    assert!((r.cy - 20.0).abs() < 1e-6);
}

#[test]
fn drag_crop_free_resize_example() {
    let size = Size::new(400, 300);
    let start = CropRect::full(size);
    let r = drag_crop(size, 0.0, start, Handle::E, -100.0, 0.0, None);
    assert!((r.left() + 200.0).abs() < 1e-9 && (r.right() - 100.0).abs() < 1e-9);
    // Dragging past the opposite edge stops at the minimum size.
    let r = drag_crop(size, 0.0, start, Handle::E, -1e6, 0.0, None);
    assert!((r.w - MIN_CROP_PX).abs() < 1e-9);
}

#[test]
fn quarter_turns() {
    let mut rng = Lcg(7);
    for _ in 0..500 {
        let size = rand_size(&mut rng);
        let angle = rand_angle(&mut rng);
        let crop = fit_crop(size, angle, rand_crop(&mut rng, size), None);
        let start = EditParams {
            quarter_turns: 0,
            angle_deg: angle,
            crop,
        };
        let mut p = start;
        let mut oriented = size;
        for turn in 1..=4u8 {
            p = p.with_quarter_turn(true);
            oriented = oriented.transposed();
            assert_eq!(p.quarter_turns, turn % 4);
            assert_eq!(p.oriented_size(size), oriented);
            assert!(
                crop_fits(oriented, angle, &p.crop),
                "{size:?} {angle} turn {turn}"
            );
        }
        assert!(close(&p.crop, &crop, 1e-9));
        assert_eq!(p.angle_deg, angle);

        let there = start.with_quarter_turn(true);
        let back = there.with_quarter_turn(false);
        assert_eq!(back.quarter_turns, 0);
        assert!(close(&back.crop, &crop, 1e-9));
        let ccw = start.with_quarter_turn(false);
        assert_eq!(ccw.quarter_turns, 3);
        assert!(crop_fits(size.transposed(), angle, &ccw.crop));
    }
}

#[test]
fn quarter_turned_formula() {
    let c = CropRect {
        cx: 1.0,
        cy: 2.0,
        w: 3.0,
        h: 4.0,
    };
    assert_eq!(
        c.quarter_turned(true),
        CropRect {
            cx: -2.0,
            cy: 1.0,
            w: 4.0,
            h: 3.0
        }
    );
    assert_eq!(
        c.quarter_turned(false),
        CropRect {
            cx: 2.0,
            cy: -1.0,
            w: 4.0,
            h: 3.0
        }
    );
}

#[test]
fn image_quad_uvs_and_positions() {
    let size = Size::new(40, 20);
    let q0 = image_quad(size, 0, 0.0);
    let expected = [(-20.0, -10.0), (20.0, -10.0), (20.0, 10.0), (-20.0, 10.0)];
    for (v, e) in q0.iter().zip(expected) {
        assert!((v.pos[0] - e.0).abs() < 1e-12 && (v.pos[1] - e.1).abs() < 1e-12);
    }
    let uv = |q: u8| image_quad(size, q, 0.0).map(|v| v.uv);
    assert_eq!(uv(0), [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
    // q = 1: the oriented top-left shows the upright bottom-left.
    assert_eq!(uv(1), [[0.0, 1.0], [0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]);
    assert_eq!(uv(2), [[1.0, 1.0], [0.0, 1.0], [0.0, 0.0], [1.0, 0.0]]);
    assert_eq!(uv(3), [[1.0, 0.0], [1.0, 1.0], [0.0, 1.0], [0.0, 0.0]]);
    // q = 1 swaps the oriented size.
    let q1 = image_quad(size, 1, 0.0);
    assert!((q1[0].pos[0] + 10.0).abs() < 1e-12 && (q1[0].pos[1] + 20.0).abs() < 1e-12);
}

#[test]
fn image_quad_positive_angle_is_clockwise() {
    let q = image_quad(Size::new(40, 20), 0, 90.0);
    // The top-left corner (-20, -10) turns clockwise to the top-right (10, -20).
    assert!((q[0].pos[0] - 10.0).abs() < 1e-9 && (q[0].pos[1] + 20.0).abs() < 1e-9);
}

#[test]
fn quantize_angle_cases() {
    assert_eq!(quantize_angle(0.04), 0.0);
    assert_eq!(quantize_angle(0.05), 0.1);
    assert_eq!(quantize_angle(-0.04), 0.0);
    assert_eq!(quantize_angle(50.0), 45.0);
    assert_eq!(quantize_angle(-50.0), -45.0);
    assert_eq!(quantize_angle(12.34), 12.3);
    assert_eq!(quantize_angle(f64::NAN), 0.0);
    assert_eq!(quantize_angle(f64::INFINITY), 45.0);
}

#[test]
fn aspect_preset_table() {
    let o = Size::new(300, 200);
    let table = [
        (AspectPreset::Free, "Free", None, None),
        (
            AspectPreset::Original,
            "Original",
            Some(1.5),
            Some(1.0 / 1.5),
        ),
        (AspectPreset::Square, "1:1", Some(1.0), Some(1.0)),
        (AspectPreset::FourThree, "4:3", Some(4.0 / 3.0), Some(0.75)),
        (AspectPreset::ThreeTwo, "3:2", Some(1.5), Some(2.0 / 3.0)),
        (
            AspectPreset::SixteenNine,
            "16:9",
            Some(16.0 / 9.0),
            Some(9.0 / 16.0),
        ),
    ];
    assert_eq!(AspectPreset::ALL.len(), table.len());
    for (preset, label, plain, swapped) in table {
        assert_eq!(preset.label(), label);
        assert_eq!(preset.ratio(o, false), plain);
        assert_eq!(preset.ratio(o, true), swapped);
    }
}

#[test]
fn edit_params_basics() {
    let u = Size::new(640, 480);
    let id = EditParams::identity(u);
    assert!(id.is_identity(u));
    assert_eq!(id.output_size(), u);
    assert_eq!(id.oriented_size(u), u);
    assert!(crop_fits(u, 0.0, &id.crop));

    assert!(!id.with_quarter_turn(true).is_identity(u));
    assert!(
        !EditParams {
            angle_deg: 0.1,
            ..id
        }
        .is_identity(u)
    );
    let cropped = EditParams {
        crop: CropRect {
            w: 600.0,
            ..id.crop
        },
        ..id
    };
    assert!(!cropped.is_identity(u));
    let shifted = EditParams {
        crop: CropRect {
            w: 600.0,
            cx: 20.0,
            ..id.crop
        },
        ..id
    };
    assert!(!shifted.is_identity(u));

    let odd = EditParams {
        crop: CropRect {
            cx: 0.0,
            cy: 0.0,
            w: 0.2,
            h: 99.5,
        },
        ..id
    };
    assert_eq!(odd.output_size(), Size::new(1, 100));
    assert_eq!(id.with_quarter_turn(true).oriented_size(u), u.transposed());
}

#[test]
fn size_helpers() {
    let s = Size::new(30, 20);
    assert_eq!(s.transposed(), Size::new(20, 30));
    assert_eq!(s.aspect(), 1.5);
    let c = CropRect::full(s);
    assert_eq!(
        (c.left(), c.right(), c.top(), c.bottom()),
        (-15.0, 15.0, -10.0, 10.0)
    );
}
