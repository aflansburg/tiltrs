//! Drive the real app without a window: real workers and real files.

use std::time::Duration;

use eframe::egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, vec2};
use tiltrs_core::image::{Rgb, RgbImage, image_dimensions};
use tiltrs_core::{image_quad, quantize_angle};

use super::*;

struct Harness {
    ctx: egui::Context,
    app: TiltrsApp,
    frame: eframe::Frame,
    time: f64,
}

impl Harness {
    fn open(dir: &Path) -> Harness {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        Harness {
            app: TiltrsApp::new(&cc, Some(dir.to_path_buf())),
            ctx,
            frame: eframe::Frame::_new_kittest(),
            time: 0.0,
        }
    }

    fn step(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
            events,
            time: Some(self.time),
            ..Default::default()
        };
        let (app, frame) = (&mut self.app, &mut self.frame);
        let output = self.ctx.run_ui(input, |ui| eframe::App::ui(app, ui, frame));
        // There is no renderer to take the texture updates.
        std::mem::forget(output);
    }

    fn session(&mut self) -> &mut Session<TextureHandle> {
        match &mut self.app.state {
            AppState::Browsing(s) => s,
            AppState::NoFolder { .. } => panic!("no folder is open"),
        }
    }

    /// Step until the current image is ready and no save is pending.
    fn settle(&mut self) {
        for _ in 0..4000 {
            self.step(vec![]);
            let ready = matches!(self.session().view, ViewState::Ready { .. });
            if ready && self.app.pending_saves == 0 {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the app did not settle");
    }

    fn press(&mut self, key: Key) {
        self.step(tap(key, Modifiers::NONE).to_vec());
    }

    fn press_overwrite(&mut self) {
        self.step(tap(Key::S, Modifiers::SHIFT).to_vec());
    }

    fn shown_path(&mut self) -> PathBuf {
        match &self.session().view {
            ViewState::Ready { image, .. } => image.path().to_path_buf(),
            _ => panic!("not ready"),
        }
    }
}

fn key_event(key: Key, modifiers: Modifiers, pressed: bool) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false, // egui sets this: a press without a release repeats
        modifiers,
    }
}

/// Press and release.
fn tap(key: Key, modifiers: Modifiers) -> [Event; 2] {
    [
        key_event(key, modifiers, true),
        key_event(key, modifiers, false),
    ]
}

/// A folder with one 400x300 image for each name.
fn folder(names: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for name in names {
        RgbImage::from_fn(400, 300, |x, y| Rgb([x as u8, y as u8, (x ^ y) as u8]))
            .save(dir.path().join(name))
            .unwrap();
    }
    dir
}

fn dims(dir: &tempfile::TempDir, name: &str) -> (u32, u32) {
    image_dimensions(dir.path().join(name)).unwrap()
}

#[test]
fn late_load_from_another_folder_is_dropped() {
    let (a, b) = (folder(&["a.png"]), folder(&["b.png"]));
    let mut h = Harness::open(a.path());
    // The load of `a` finishes while the folder dialog blocks the UI thread.
    std::thread::sleep(Duration::from_millis(300));
    let ctx = h.ctx.clone();
    h.app.open_dir(&ctx, b.path());
    h.settle();
    assert_eq!(h.shown_path(), b.path().join("b.png"));
}

#[test]
fn overwrite_needs_a_second_key_press() {
    let a = folder(&["a.png", "b.png"]);
    let mut h = Harness::open(a.path());
    h.settle();
    h.press(Key::CloseBracket);
    let enter_down = key_event(Key::Enter, Modifiers::NONE, true);
    let mut events = tap(Key::S, Modifiers::SHIFT).to_vec();
    events.push(enter_down.clone());
    h.step(events);
    assert!(h.app.overlay.is_some());
    assert_eq!(h.app.pending_saves, 0);
    h.step(vec![enter_down]);
    assert_eq!(h.app.pending_saves, 0, "a held Enter must not confirm");
    h.step(vec![key_event(Key::Enter, Modifiers::NONE, false)]);
    h.press(Key::Enter);
    h.settle();
    assert_eq!(dims(&a, "a.png"), (300, 400));
    assert_eq!(h.session().index, 1);
}

#[test]
fn enter_on_a_focused_button_does_not_confirm() {
    let a = folder(&["a.png"]);
    let mut h = Harness::open(a.path());
    h.settle();
    h.press(Key::CloseBracket);
    // Collect the widgets of the right panel; Overwrite is the second-lowest.
    let mut widgets = Vec::new();
    for _ in 0..40 {
        h.press(Key::Tab);
        h.step(vec![]);
        if let Some(id) = h.ctx.memory(|m| m.focused())
            && let Some(r) = h.ctx.read_response(id)
            && r.rect.min.x > 930.0
        {
            widgets.push((r.rect.min.y, id));
        }
    }
    widgets.sort_by(|a, b| a.0.total_cmp(&b.0));
    widgets.dedup_by_key(|w| w.1);
    let (_, overwrite) = widgets[widgets.len() - 2];
    h.ctx.memory_mut(|m| m.request_focus(overwrite));
    h.step(vec![]);
    h.press(Key::Enter);
    assert!(h.app.overlay.is_some());
    h.step(vec![]);
    assert_eq!(h.app.pending_saves, 0);
}

#[test]
fn enter_on_the_focused_checkbox_does_not_confirm() {
    let a = folder(&["a.png"]);
    let mut h = Harness::open(a.path());
    h.settle();
    h.press(Key::CloseBracket);
    h.press_overwrite();
    h.step(vec![]);
    h.press(Key::Tab);
    h.step(vec![]);
    h.press(Key::Enter);
    assert!(!h.app.skip_overwrite_confirm);
    assert_eq!(h.app.pending_saves, 0);
}

#[test]
fn file_with_a_pending_overwrite_is_not_editable() {
    let a = folder(&["a.png", "b.png"]);
    let mut h = Harness::open(a.path());
    h.settle();
    h.app.skip_overwrite_confirm = true;
    h.press(Key::CloseBracket);
    h.press_overwrite();
    let path = a.path().join("a.png");
    assert!(h.app.pending_overwrites.contains(&path));
    // Make the save look slow: hold its result back while the user returns.
    h.session().prev();
    let ctx = h.ctx.clone();
    h.app.start_load(&ctx);
    assert!(matches!(h.session().view, ViewState::Loading { .. }));
    h.settle();
    assert!(h.app.pending_overwrites.is_empty());
    let size = match &h.session().view {
        ViewState::Ready { image, .. } => image.size(),
        _ => unreachable!(),
    };
    assert_eq!((size.width, size.height), (300, 400));
    assert_eq!(h.session().edits[&0], FileEdit::new(size));
}

#[test]
fn reopened_folder_shows_the_overwritten_file() {
    let a = folder(&["a.png"]);
    let mut h = Harness::open(a.path());
    h.settle();
    h.app.skip_overwrite_confirm = true;
    h.press(Key::CloseBracket);
    h.press_overwrite();
    let ctx = h.ctx.clone();
    h.app.open_dir(&ctx, a.path());
    h.settle();
    assert!(
        matches!(&h.session().view, ViewState::Ready { image, .. } if image.size() == Size::new(300, 400))
    );
}

#[test]
fn dialog_blocks_other_actions_in_the_same_frame() {
    let a = folder(&["a.png", "b.png"]);
    let mut h = Harness::open(a.path());
    h.settle();
    let mut events = tap(Key::S, Modifiers::SHIFT).to_vec();
    events.extend(tap(Key::Space, Modifiers::NONE));
    h.step(events);
    assert!(h.app.overlay.is_some());
    assert_eq!(h.session().index, 0);
}

#[test]
fn opening_an_empty_folder_closes_the_dialog() {
    let (a, empty) = (folder(&["a.png"]), folder(&[]));
    let mut h = Harness::open(a.path());
    h.settle();
    h.press_overwrite();
    let ctx = h.ctx.clone();
    h.app.open_dir(&ctx, empty.path());
    assert!(h.app.overlay.is_none());
}

#[test]
fn held_save_key_saves_once_and_keys_keep_their_order() {
    let a = folder(&["a.png", "b.png", "c.png"]);
    let mut h = Harness::open(a.path());
    h.settle();
    let s_down = key_event(Key::S, Modifiers::NONE, true);
    let mut events = vec![s_down.clone()];
    events.extend(tap(Key::ArrowRight, Modifiers::NONE));
    h.step(events);
    h.settle();
    assert!(a.path().join("edited/a.png").exists());
    assert_eq!(h.session().index, 2);
    h.step(vec![s_down]);
    h.settle();
    assert!(!a.path().join("edited/c.png").exists());
}

#[test]
fn idle_controls_do_not_change_the_angle() {
    let ctx = egui::Context::default();
    for i in -450..=450 {
        let angle = quantize_angle(f64::from(i) / 10.0);
        for _ in 0..2 {
            let mut actions = Vec::new();
            let mut thirds = true;
            let output = ctx.run_ui(RawInput::default(), |ui| {
                actions = panels::right_panel(
                    ui,
                    Controls {
                        enabled: true,
                        angle,
                        aspect: tiltrs_core::AspectPreset::Free,
                        swapped: false,
                        thirds: &mut thirds,
                    },
                );
            });
            std::mem::forget(output);
            assert!(actions.is_empty(), "{angle}: {actions:?}");
        }
    }
}

#[test]
fn crop_drag_works_at_fine_angles_and_survives_an_interruption() {
    for angle in [0.0, 0.2, 0.3, 1.1, 5.0] {
        let a = folder(&["a.png"]);
        let mut h = Harness::open(a.path());
        h.settle();
        let ctx = h.ctx.clone();
        h.app.apply(&ctx, Action::SetAngle(angle));
        h.step(vec![]);
        h.step(vec![]);
        let before = h.session().edits[&0].params.crop;
        // Only the left edge matters, so approximate positions are enough.
        let quad = image_quad(Size::new(400, 300), 0, angle);
        let extent = |i: usize| quad.iter().map(|v| v.pos[i].abs()).fold(0.0, f64::max) * 2.0;
        let z = ((940.0 - 48.0) / extent(0)).min((750.0 - 48.0) / extent(1));
        let x = (470.0 + z * before.left()) as f32;
        h.step(vec![Event::PointerMoved(Pos2::new(x, 400.0))]);
        h.step(vec![Event::PointerButton {
            pos: Pos2::new(x, 400.0),
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        }]);
        for d in [30.0, 60.0, 100.0] {
            h.step(vec![Event::PointerMoved(Pos2::new(x + d, 400.0))]);
        }
        let dragged = h.session().edits[&0];
        assert!(dragged.params.crop.w < before.w - 10.0, "angle {angle}");
        assert_eq!(dragged.desired_crop, Some(dragged.params.crop));
        // The dialog ends the drag; the crop must stay.
        h.press_overwrite();
        h.step(vec![]);
        h.press(Key::Escape);
        assert_eq!(h.session().edits[&0], dragged);
    }
}
