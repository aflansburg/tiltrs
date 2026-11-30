//! Top bar, right-hand controls and status bar.
//!
//! The panels do not change edit state. They return `Action` values.

use std::path::Path;

use eframe::egui::{self, Align, Color32, Layout, Panel, RichText, Slider, Ui};
use tiltrs_core::{AspectPreset, MAX_ANGLE_DEG, Size, quantize_angle};

use crate::keys::Action;
use crate::session::FileStatus;

const PANEL_WIDTH: f32 = 260.0;

/// What the top bar shows when a folder is open.
pub struct TopInfo<'a> {
    pub dir: &'a Path,
    pub file_name: Option<&'a str>,
    pub counter: String,
    pub status: FileStatus,
}

fn status_color(status: FileStatus) -> Color32 {
    match status {
        FileStatus::Untouched => Color32::from_gray(140),
        FileStatus::Edited => Color32::from_rgb(0x4c, 0xaf, 0x50),
        FileStatus::Skipped => Color32::from_rgb(0xff, 0xb3, 0x00),
    }
}

/// Top bar: open button, folder, file name, counter and status chip.
pub fn top_bar(ui: &mut Ui, info: Option<TopInfo<'_>>, enabled: bool) -> Vec<Action> {
    let mut actions = Vec::new();
    Panel::top("top_bar").show(ui, |ui| {
        ui.add_enabled_ui(enabled, |ui| {
            ui.horizontal(|ui| {
                if let Some(info) = &info {
                    // Right-aligned items first, then the folder path takes the rest.
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(info.status.label())
                                .color(Color32::BLACK)
                                .background_color(status_color(info.status)),
                        );
                        ui.label(&info.counter);
                        if let Some(name) = info.file_name {
                            ui.label(RichText::new(name).strong());
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            open_button(ui, &mut actions);
                            ui.add(egui::Label::new(info.dir.display().to_string()).truncate());
                        });
                    });
                } else {
                    open_button(ui, &mut actions);
                }
            });
        });
    });
    actions
}

fn open_button(ui: &mut Ui, actions: &mut Vec<Action>) {
    if ui.button("Open Folder…").clicked() {
        actions.push(Action::OpenFolder);
    }
}

/// Values the right panel shows.
pub struct Controls<'a> {
    /// False unless an image is ready.
    pub enabled: bool,
    pub angle: f64,
    pub aspect: AspectPreset,
    pub swapped: bool,
    pub thirds: &'a mut bool,
}

/// Right panel: rotate, crop, reset and save controls.
pub fn right_panel(ui: &mut Ui, c: Controls<'_>) -> Vec<Action> {
    let mut actions = Vec::new();
    Panel::right("controls")
        .exact_size(PANEL_WIDTH)
        .resizable(false)
        .show(ui, |ui| {
            ui.add_enabled_ui(c.enabled, |ui| {
                ui.heading("Rotate");
                let mut angle = c.angle;
                ui.horizontal(|ui| {
                    let slider = ui.add(
                        Slider::new(&mut angle, -MAX_ANGLE_DEG..=MAX_ANGLE_DEG)
                            .step_by(0.1)
                            .show_value(false),
                    );
                    if slider.drag_stopped() {
                        slider.surrender_focus();
                    }
                    ui.add(
                        egui::DragValue::new(&mut angle)
                            .range(-MAX_ANGLE_DEG..=MAX_ANGLE_DEG)
                            .speed(0.1)
                            .fixed_decimals(1)
                            .suffix("°"),
                    );
                });
                // The slider rewrites its value with a rounding error on every frame.
                let angle = quantize_angle(angle);
                if angle != c.angle {
                    actions.push(Action::SetAngle(angle));
                }
                ui.horizontal(|ui| {
                    if ui.button("⟲ 90°").clicked() {
                        actions.push(Action::Turn { clockwise: false });
                    }
                    if ui.button("⟳ 90°").clicked() {
                        actions.push(Action::Turn { clockwise: true });
                    }
                });

                ui.separator();
                ui.heading("Crop");
                ui.horizontal_wrapped(|ui| {
                    for preset in AspectPreset::ALL {
                        if ui
                            .selectable_label(c.aspect == preset, preset.label())
                            .clicked()
                        {
                            actions.push(Action::SetAspect(preset));
                        }
                    }
                });
                let can_swap = !matches!(c.aspect, AspectPreset::Free | AspectPreset::Square);
                ui.add_enabled_ui(can_swap, |ui| {
                    let label = if c.swapped {
                        "Swap orientation (swapped)"
                    } else {
                        "Swap orientation"
                    };
                    if ui.button(label).clicked() {
                        actions.push(Action::ToggleSwap);
                    }
                });
                ui.checkbox(c.thirds, "Rule of thirds");

                ui.separator();
                if ui.button("Reset").clicked() {
                    actions.push(Action::Reset);
                }

                ui.separator();
                ui.heading("Save");
                if ui.button("Save copy (S)").clicked() {
                    actions.push(Action::SaveCopy);
                }
                if ui.button("Overwrite… (⇧S)").clicked() {
                    actions.push(Action::Overwrite);
                }
                if ui.button("Skip (Space)").clicked() {
                    actions.push(Action::Skip);
                }
            });
        });
    actions
}

/// Bottom bar: output size and the number of pending saves.
pub fn status_bar(ui: &mut Ui, output: Option<Size>, pending_saves: usize) {
    Panel::bottom("status_bar").show(ui, |ui| {
        ui.horizontal(|ui| {
            match output {
                Some(size) => ui.label(format!("{} × {} px", size.width, size.height)),
                None => ui.label(""),
            };
            if pending_saves > 0 {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(format!("Saving {pending_saves}…"));
                });
            }
        });
    });
}
