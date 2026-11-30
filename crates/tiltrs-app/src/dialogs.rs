//! Overwrite confirmation modal and toasts.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, Event, Frame, Id, Key, Order, RichText, Sense};

const INFO_SECS: u64 = 3;
const ERROR_SECS: u64 = 8;

/// The open overwrite confirmation.
#[derive(Debug, Clone)]
pub struct ConfirmOverwrite {
    /// The file the user wants to overwrite.
    pub path: PathBuf,
    /// State of the "Don't ask again" checkbox.
    pub dont_ask: bool,
}

/// What the user did with the modal in this frame.
pub enum ModalOutcome {
    Open,
    Confirm,
    Cancel,
}

/// Show the modal. Esc and a click outside cancel. Enter confirms, unless a
/// widget has the keyboard focus: then Enter belongs to that widget.
pub fn confirm_overwrite(
    ctx: &egui::Context,
    file_name: &str,
    state: &mut ConfirmOverwrite,
) -> ModalOutcome {
    let mut outcome = ModalOutcome::Open;
    let widget_focused = ctx.memory(|m| m.focused().is_some());
    let modal = egui::Modal::new(Id::unique("confirm_overwrite")).show(ctx, |ui| {
        ui.set_width(340.0);
        ui.heading("Overwrite original?");
        ui.add_space(8.0);
        ui.label(format!(
            "{file_name} will be replaced. You cannot undo this."
        ));
        ui.add_space(8.0);
        ui.checkbox(&mut state.dont_ask, "Don't ask again this session");
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Cancel").clicked() {
                outcome = ModalOutcome::Cancel;
            }
            if ui.button(RichText::new("Overwrite").strong()).clicked() {
                outcome = ModalOutcome::Confirm;
            }
        });
    });
    if matches!(outcome, ModalOutcome::Open) {
        if !widget_focused && enter_pressed(ctx) {
            outcome = ModalOutcome::Confirm;
        } else if modal.should_close() {
            outcome = ModalOutcome::Cancel;
        }
    }
    outcome
}

/// True for a new press of Enter. A held key does not count.
fn enter_pressed(ctx: &egui::Context) -> bool {
    ctx.input(|i| {
        i.events.iter().any(|e| {
            matches!(
                e,
                Event::Key {
                    key: Key::Enter,
                    pressed: true,
                    repeat: false,
                    ..
                }
            )
        })
    })
}

/// Kind of toast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Error,
}

struct Toast {
    text: String,
    kind: ToastKind,
    expires: Instant,
}

/// A stack of short messages at the bottom centre.
#[derive(Default)]
pub struct Toasts {
    items: Vec<Toast>,
}

impl Toasts {
    /// Add a toast. Info lasts 3 s and errors last 8 s.
    pub fn push(&mut self, text: impl Into<String>, kind: ToastKind) {
        let secs = match kind {
            ToastKind::Info => INFO_SECS,
            ToastKind::Error => ERROR_SECS,
        };
        self.items.push(Toast {
            text: text.into(),
            kind,
            expires: Instant::now() + Duration::from_secs(secs),
        });
    }

    /// Draw the toasts. A click dismisses one.
    pub fn show(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        self.items.retain(|t| t.expires > now);
        if self.items.is_empty() {
            return;
        }
        let mut dismissed = None;
        egui::Area::new(Id::unique("toasts"))
            .order(Order::Tooltip)
            .movable(false)
            .anchor(Align2::CENTER_BOTTOM, [0.0, -36.0])
            .show(ctx, |ui| {
                for (i, toast) in self.items.iter().enumerate() {
                    let fill = match toast.kind {
                        ToastKind::Info => Color32::from_rgb(0x2b, 0x2b, 0x2b),
                        ToastKind::Error => Color32::from_rgb(0x6e, 0x23, 0x23),
                    };
                    let inner = Frame::popup(ui.style()).fill(fill).show(ui, |ui| {
                        ui.add(
                            egui::Label::new(RichText::new(&toast.text).color(Color32::WHITE))
                                .sense(Sense::click()),
                        )
                    });
                    if inner.inner.clicked() {
                        dismissed = Some(i);
                    }
                }
            });
        if let Some(i) = dismissed {
            self.items.remove(i);
        }
        if let Some(next) = self.items.iter().map(|t| t.expires).min() {
            ctx.request_repaint_after(next.saturating_duration_since(now));
        }
    }
}
