//! Image mesh, crop overlay, handle hit-testing and drag.
//!
//! The crop frame is the screen frame up to scale and offset, so the only math
//! here is that scale and offset. All geometry comes from `tiltrs_core`.

use eframe::egui::{
    self, Color32, CursorIcon, Mesh, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, TextureId, Ui,
    Vec2, epaint::Vertex,
};
use tiltrs_core::{CropRect, Handle, Size, drag_crop, image_quad};

use crate::session::FileEdit;

/// Hit radius around handles, in points.
const HIT_RADIUS: f32 = 10.0;
/// Free space on each side of the rotated image, in points.
const MARGIN: f32 = 24.0;
/// Canvas background, `#1e1e1e`.
pub const BACKGROUND: Color32 = Color32::from_rgb(0x1e, 0x1e, 0x1e);

/// A drag in progress.
#[derive(Debug, Clone, Copy)]
struct Drag {
    handle: Handle,
    start_crop: CropRect,
    start_pos: Pos2,
}

/// State that lives between frames.
#[derive(Debug, Default)]
pub struct CanvasState {
    drag: Option<Drag>,
}

impl CanvasState {
    /// Forget any drag, for example after a file change.
    pub fn cancel_drag(&mut self) {
        self.drag = None;
    }
}

/// What the canvas needs for one frame.
pub struct CanvasInput<'a> {
    pub texture: TextureId,
    /// Size of the upright image.
    pub upright: Size,
    pub edit: &'a mut FileEdit,
    pub thirds: bool,
    /// False while a modal is open.
    pub enabled: bool,
}

/// The cursor for a handle.
fn cursor_for(handle: Handle) -> CursorIcon {
    match handle {
        Handle::Move => CursorIcon::Move,
        Handle::N => CursorIcon::ResizeNorth,
        Handle::S => CursorIcon::ResizeSouth,
        Handle::E => CursorIcon::ResizeEast,
        Handle::W => CursorIcon::ResizeWest,
        Handle::NE => CursorIcon::ResizeNorthEast,
        Handle::NW => CursorIcon::ResizeNorthWest,
        Handle::SE => CursorIcon::ResizeSouthEast,
        Handle::SW => CursorIcon::ResizeSouthWest,
    }
}

/// Which part of the crop rectangle `p` holds: corners, then edges, then inside.
fn hit_test(crop: Rect, p: Pos2) -> Option<Handle> {
    let corners = [
        (crop.left_top(), Handle::NW),
        (crop.right_top(), Handle::NE),
        (crop.right_bottom(), Handle::SE),
        (crop.left_bottom(), Handle::SW),
    ];
    let nearest_corner = corners
        .iter()
        .map(|&(c, h)| (c.distance(p), h))
        .filter(|&(d, _)| d <= HIT_RADIUS)
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, handle)) = nearest_corner {
        return Some(handle);
    }
    let in_x = p.x >= crop.min.x && p.x <= crop.max.x;
    let in_y = p.y >= crop.min.y && p.y <= crop.max.y;
    let edges = [
        (in_x, (p.y - crop.min.y).abs(), Handle::N),
        (in_x, (p.y - crop.max.y).abs(), Handle::S),
        (in_y, (p.x - crop.max.x).abs(), Handle::E),
        (in_y, (p.x - crop.min.x).abs(), Handle::W),
    ];
    let nearest_edge = edges
        .iter()
        .filter(|&&(inside, d, _)| inside && d <= HIT_RADIUS)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some(&(_, _, handle)) = nearest_edge {
        return Some(handle);
    }
    crop.contains(p).then_some(Handle::Move)
}

/// Draw the canvas and handle crop dragging.
pub fn show(ui: &mut Ui, state: &mut CanvasState, input: CanvasInput<'_>) {
    let CanvasInput {
        texture,
        upright,
        edit,
        thirds,
        enabled,
    } = input;

    let sense = if enabled {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let (canvas, response) = ui.allocate_exact_size(ui.available_size(), sense);
    let painter = ui.painter_at(canvas);
    painter.rect_filled(canvas, 0.0, BACKGROUND);

    let q = edit.params.quarter_turns;
    let angle = edit.params.angle_deg;
    let oriented = edit.params.oriented_size(upright);
    let quad = image_quad(upright, q, angle);

    // Scale: points per full-resolution pixel.
    let bb_w = quad.iter().map(|v| v.pos[0].abs()).fold(0.0, f64::max) * 2.0;
    let bb_h = quad.iter().map(|v| v.pos[1].abs()).fold(0.0, f64::max) * 2.0;
    let zx = (canvas.width() - 2.0 * MARGIN) / bb_w.max(1.0) as f32;
    let zy = (canvas.height() - 2.0 * MARGIN) / bb_h.max(1.0) as f32;
    let z = zx.min(zy).max(1e-6);
    let center = canvas.center();
    let screen = |p: [f64; 2]| center + z * Vec2::new(p[0] as f32, p[1] as f32);
    let crop_rect = |c: &CropRect| {
        Rect::from_min_max(screen([c.left(), c.top()]), screen([c.right(), c.bottom()]))
    };

    // Input.
    if !enabled {
        state.drag = None;
    }
    if enabled {
        if response.drag_started()
            && let Some(origin) = ui.input(|i| i.pointer.press_origin())
            && let Some(handle) = hit_test(crop_rect(&edit.params.crop), origin)
        {
            state.drag = Some(Drag {
                handle,
                start_crop: edit.params.crop,
                start_pos: origin,
            });
        }
        if let Some(drag) = state.drag {
            if let Some(pos) = ui.input(|i| i.pointer.latest_pos()) {
                let delta = pos - drag.start_pos;
                let ratio = edit.ratio(upright);
                let new_crop = drag_crop(
                    oriented,
                    angle,
                    drag.start_crop,
                    drag.handle,
                    f64::from(delta.x / z),
                    f64::from(delta.y / z),
                    ratio,
                );
                if new_crop != edit.params.crop {
                    edit.params.crop = new_crop;
                    edit.desired_crop = Some(new_crop);
                }
            }
            if response.drag_stopped() || !ui.input(|i| i.pointer.any_down()) {
                state.drag = None;
            }
        }
        // Cursor.
        let cursor_handle = match state.drag {
            Some(drag) => Some(drag.handle),
            None => response
                .hover_pos()
                .and_then(|p| hit_test(crop_rect(&edit.params.crop), p)),
        };
        if let Some(handle) = cursor_handle {
            ui.ctx().set_cursor_icon(cursor_for(handle));
        }
    }

    // Image mesh.
    let mut mesh = Mesh::with_texture(texture);
    for v in &quad {
        mesh.vertices.push(Vertex {
            pos: screen(v.pos),
            uv: Pos2::new(v.uv[0], v.uv[1]),
            color: Color32::WHITE,
        });
    }
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.add(Shape::mesh(mesh));

    // Crop overlay.
    let crop = crop_rect(&edit.params.crop);
    let dim = Color32::from_black_alpha(140);
    let outside = [
        Rect::from_min_max(canvas.min, Pos2::new(canvas.max.x, crop.min.y)),
        Rect::from_min_max(Pos2::new(canvas.min.x, crop.max.y), canvas.max),
        Rect::from_min_max(
            Pos2::new(canvas.min.x, crop.min.y),
            Pos2::new(crop.min.x, crop.max.y),
        ),
        Rect::from_min_max(
            Pos2::new(crop.max.x, crop.min.y),
            Pos2::new(canvas.max.x, crop.max.y),
        ),
    ];
    for r in outside {
        painter.rect_filled(r, 0.0, dim);
    }
    painter.rect_stroke(
        crop,
        0.0,
        Stroke::new(1.0, Color32::WHITE),
        StrokeKind::Middle,
    );
    if thirds {
        let line = Stroke::new(1.0, Color32::from_white_alpha(90));
        for k in [1.0_f32, 2.0] {
            let x = crop.min.x + crop.width() * k / 3.0;
            let y = crop.min.y + crop.height() * k / 3.0;
            painter.line_segment([Pos2::new(x, crop.min.y), Pos2::new(x, crop.max.y)], line);
            painter.line_segment([Pos2::new(crop.min.x, y), Pos2::new(crop.max.x, y)], line);
        }
    }
    paint_handles(&painter, crop);
}

/// Corners as L-shapes, edges as short bars.
fn paint_handles(painter: &egui::Painter, crop: Rect) {
    let stroke = Stroke::new(3.0, Color32::WHITE);
    let arm_x = 16.0_f32.min(crop.width() / 2.0);
    let arm_y = 16.0_f32.min(crop.height() / 2.0);
    let corners = [
        (crop.left_top(), 1.0_f32, 1.0_f32),
        (crop.right_top(), -1.0, 1.0),
        (crop.right_bottom(), -1.0, -1.0),
        (crop.left_bottom(), 1.0, -1.0),
    ];
    for (c, sx, sy) in corners {
        painter.line_segment([c, Pos2::new(c.x + sx * arm_x, c.y)], stroke);
        painter.line_segment([c, Pos2::new(c.x, c.y + sy * arm_y)], stroke);
    }
    let bar_x = 12.0_f32.min(crop.width() / 4.0);
    let bar_y = 12.0_f32.min(crop.height() / 4.0);
    let c = crop.center();
    painter.line_segment(
        [
            Pos2::new(c.x - bar_x, crop.min.y),
            Pos2::new(c.x + bar_x, crop.min.y),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(c.x - bar_x, crop.max.y),
            Pos2::new(c.x + bar_x, crop.max.y),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(crop.min.x, c.y - bar_y),
            Pos2::new(crop.min.x, c.y + bar_y),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(crop.max.x, c.y - bar_y),
            Pos2::new(crop.max.x, c.y + bar_y),
        ],
        stroke,
    );
}
