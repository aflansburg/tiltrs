//! `TiltrsApp`: the `eframe::App` impl and the top-level layout.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use eframe::egui::{
    self, CentralPanel, ColorImage, Frame, RichText, TextureHandle, TextureOptions,
};
use tiltrs_core::{SaveMode, Size};

use crate::canvas::{self, CanvasInput, CanvasState};
use crate::dialogs::{self, ConfirmOverwrite, ModalOutcome, ToastKind, Toasts};
use crate::keys::{self, Action};
use crate::panels::{self, Controls, TopInfo};
use crate::session::{FileEdit, Session, ViewState};
use crate::worker::{LoadRequest, SaveRequest, SaveResult, Workers};

/// Largest preview edge, in pixels.
const PREVIEW_MAX_EDGE: u32 = 2048;
/// Most saves that can wait. Each one holds a full-resolution image in memory.
const MAX_PENDING_SAVES: usize = 8;

enum AppState {
    /// No folder, or an empty folder (the message says so).
    NoFolder {
        message: Option<String>,
    },
    Browsing(Session<TextureHandle>),
}

/// The application.
pub struct TiltrsApp {
    state: AppState,
    workers: Workers,
    overlay: Option<ConfirmOverwrite>,
    toasts: Toasts,
    skip_overwrite_confirm: bool,
    thirds: bool,
    canvas: CanvasState,
    pending_saves: usize,
    /// Files whose overwrite is not finished. They are not loaded until it is.
    pending_overwrites: HashSet<PathBuf>,
    /// Number of the last load. It never restarts, not even in a new folder.
    generation: u64,
    /// The user closed the window while saves were pending.
    closing: bool,
}

impl TiltrsApp {
    /// Create the app. A folder path in `initial_dir` opens at start.
    pub fn new(cc: &eframe::CreationContext<'_>, initial_dir: Option<PathBuf>) -> TiltrsApp {
        let mut app = TiltrsApp {
            state: AppState::NoFolder { message: None },
            workers: Workers::spawn(&cc.egui_ctx),
            overlay: None,
            toasts: Toasts::default(),
            skip_overwrite_confirm: false,
            thirds: true,
            canvas: CanvasState::default(),
            pending_saves: 0,
            pending_overwrites: HashSet::new(),
            generation: 0,
            closing: false,
        };
        if let Some(dir) = initial_dir {
            app.open_dir(&cc.egui_ctx, &dir);
        }
        app
    }

    // ---- folder and loading -------------------------------------------------

    fn open_folder_dialog(&mut self, ctx: &egui::Context) {
        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
            self.open_dir(ctx, &dir);
        }
    }

    fn open_dir(&mut self, ctx: &egui::Context, dir: &Path) {
        match tiltrs_core::scan_dir(dir) {
            Err(e) => self.toasts.push(e.to_string(), ToastKind::Error),
            Ok(entries) if entries.is_empty() => {
                self.overlay = None;
                self.state = AppState::NoFolder {
                    message: Some(format!("No supported images in {}", dir.display())),
                };
            }
            Ok(entries) => {
                self.overlay = None;
                self.state = AppState::Browsing(Session::new(dir.to_path_buf(), entries));
                self.start_load(ctx);
            }
        }
    }

    /// Ask the loader for the current file. A file whose overwrite is pending
    /// stays in the loading state until the save finishes.
    fn start_load(&mut self, ctx: &egui::Context) {
        self.canvas.cancel_drag();
        let AppState::Browsing(s) = &mut self.state else {
            return;
        };
        let Some(path) = s.current_entry().map(|e| e.path.clone()) else {
            return;
        };
        self.generation += 1;
        let generation = self.generation;
        s.begin_load(generation);
        if self.pending_overwrites.contains(&path) {
            return;
        }
        let side = ctx.input(|i| i.max_texture_side);
        let max_edge = PREVIEW_MAX_EDGE.min(u32::try_from(side).unwrap_or(PREVIEW_MAX_EDGE));
        self.workers.request_load(LoadRequest {
            generation,
            path,
            max_edge,
        });
    }

    fn handle_drops(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if let Some(path) = dropped.into_iter().next() {
            if path.is_dir() {
                self.open_dir(ctx, &path);
            } else {
                self.toasts
                    .push("Drop a folder, not a file", ToastKind::Info);
            }
        }
    }

    fn poll_workers(&mut self, ctx: &egui::Context) {
        while let Some(r) = self.workers.try_recv_load() {
            let AppState::Browsing(s) = &mut self.state else {
                continue;
            };
            if !s.is_current(r.generation) {
                continue; // stale: skip the texture upload
            }
            let result = r.result.map(|(image, preview)| {
                let color = ColorImage::from_rgba_unmultiplied(
                    [preview.width as usize, preview.height as usize],
                    &preview.rgba,
                );
                let texture = ctx.load_texture(
                    format!("preview-{}", r.generation),
                    color,
                    TextureOptions::LINEAR,
                );
                (image, texture)
            });
            s.finish_load(r.generation, result);
        }

        while let Some(r) = self.workers.try_recv_save() {
            self.finish_save(ctx, r);
        }
    }

    fn finish_save(&mut self, ctx: &egui::Context, r: SaveResult) {
        self.pending_saves = self.pending_saves.saturating_sub(1);
        let name = file_name(&r.path);
        let saved = r.result.is_ok();
        match r.result {
            Ok(outcome) => {
                let mut text = format!("Saved {}", file_name(&outcome.path));
                if !outcome.metadata_preserved {
                    text.push_str(" (some metadata not kept)");
                }
                self.toasts.push(text, ToastKind::Info);
            }
            Err(e) => {
                // Keep the window open, so that the user can see the error.
                self.closing = false;
                log::error!("save failed for {name}: {e}");
                self.toasts
                    .push(format!("Save failed for {name}: {e}"), ToastKind::Error);
            }
        }
        let overwrite = r.mode == SaveMode::Overwrite;
        if overwrite {
            self.pending_overwrites.remove(&r.path);
        }
        let AppState::Browsing(s) = &mut self.state else {
            return;
        };
        let Some(index) = s.position(&r.path) else {
            return;
        };
        if saved {
            s.mark_saved(index);
            if overwrite {
                s.edits.remove(&index);
            }
        }
        if overwrite && index == s.index {
            self.start_load(ctx);
        }
    }

    /// Delay a window close until the pending saves finish.
    fn handle_close(&mut self, ctx: &egui::Context) {
        if self.pending_saves > 0 {
            if ctx.input(|i| i.viewport().close_requested()) {
                self.closing = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
        } else if self.closing {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    // ---- actions ------------------------------------------------------------

    fn apply(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::OpenFolder => self.open_folder_dialog(ctx),
            Action::Prev => self.navigate(ctx, false),
            Action::Next => self.navigate(ctx, true),
            Action::SaveCopy => {
                self.save(ctx, SaveMode::Copy);
            }
            Action::Overwrite => self.request_overwrite(ctx),
            Action::Skip => self.skip(ctx),
            Action::Reset => self.edit_current(|e, size| e.reset(size)),
            Action::Turn { clockwise } => self.edit_current(|e, _| e.quarter_turn(clockwise)),
            Action::Nudge(delta) => self.edit_current(|e, size| e.nudge(size, delta)),
            Action::SetAngle(angle) => self.edit_current(|e, size| e.set_angle(size, angle)),
            Action::SetAspect(preset) => self.edit_current(|e, size| e.set_aspect(size, preset)),
            Action::ToggleSwap => self.edit_current(|e, size| e.toggle_swap(size)),
        }
    }

    /// Change the edit of the current file. Does nothing unless an image is ready.
    fn edit_current(&mut self, f: impl FnOnce(&mut FileEdit, Size)) {
        let AppState::Browsing(s) = &mut self.state else {
            return;
        };
        let ViewState::Ready { image, .. } = &s.view else {
            return;
        };
        let size = image.size();
        if let Some(edit) = s.edits.get_mut(&s.index) {
            f(edit, size);
            self.canvas.cancel_drag();
        }
    }

    fn navigate(&mut self, ctx: &egui::Context, forward: bool) {
        let AppState::Browsing(s) = &mut self.state else {
            return;
        };
        let changed = if forward { s.next() } else { s.prev() };
        if changed {
            self.start_load(ctx);
        }
    }

    fn skip(&mut self, ctx: &egui::Context) {
        let AppState::Browsing(s) = &mut self.state else {
            return;
        };
        s.mark_skipped(s.index);
        if s.next() {
            self.start_load(ctx);
        }
    }

    fn request_overwrite(&mut self, ctx: &egui::Context) {
        let AppState::Browsing(s) = &self.state else {
            return;
        };
        if !matches!(s.view, ViewState::Ready { .. }) {
            return;
        }
        if self.skip_overwrite_confirm {
            self.save(ctx, SaveMode::Overwrite);
        } else if let Some(entry) = s.current_entry() {
            self.overlay = Some(ConfirmOverwrite {
                path: entry.path.clone(),
                dont_ask: false,
            });
            // Enter must go to the dialog, not to a button behind it.
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
        }
    }

    /// Queue a save of the current file, then go to the next file. Returns
    /// true if the save is in the queue.
    fn save(&mut self, ctx: &egui::Context, mode: SaveMode) -> bool {
        let AppState::Browsing(s) = &mut self.state else {
            return false;
        };
        let ViewState::Ready { image, .. } = &s.view else {
            return false;
        };
        let (Some(edit), Some(entry)) = (s.edits.get(&s.index), s.current_entry()) else {
            return false;
        };
        if image.path() != entry.path {
            log::error!("the image on screen is not the current file");
            return false;
        }
        if self.pending_saves >= MAX_PENDING_SAVES {
            self.toasts.push(
                "Too many saves are pending. Try again soon.",
                ToastKind::Error,
            );
            return false;
        }
        self.workers.submit_save(SaveRequest {
            image: image.clone(),
            params: edit.params,
            mode,
        });
        self.pending_saves += 1;
        let overwrite = mode == SaveMode::Overwrite;
        if overwrite {
            self.pending_overwrites.insert(entry.path.clone());
        }
        // On the last file, an overwrite still has to show the new file.
        if s.next() || overwrite {
            self.start_load(ctx);
        }
        true
    }

    // ---- drawing ------------------------------------------------------------

    fn draw(&mut self, ui: &mut egui::Ui, modal_open: bool) -> Vec<Action> {
        let mut actions = Vec::new();
        let pending = self.pending_saves;
        let background = Frame::NONE.fill(canvas::BACKGROUND);
        match &mut self.state {
            AppState::NoFolder { message } => {
                actions.extend(panels::top_bar(ui, None, !modal_open));
                panels::status_bar(ui, None, pending);
                CentralPanel::default().frame(background).show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(ui.available_height() / 3.0);
                        if let Some(m) = message {
                            ui.label(m.as_str());
                            ui.add_space(8.0);
                        }
                        if ui.button("Open Folder…").clicked() {
                            actions.push(Action::OpenFolder);
                        }
                        ui.add_space(8.0);
                        ui.label("or drop a folder here");
                    });
                });
            }
            AppState::Browsing(s) => {
                let ready = matches!(s.view, ViewState::Ready { .. });
                let edit_ref = s.edits.get(&s.index).filter(|_| ready);
                let info = TopInfo {
                    dir: &s.dir,
                    file_name: s.current_entry().map(|e| e.file_name.as_str()),
                    counter: s.counter_text(),
                    status: s.status_of(s.index),
                };
                actions.extend(panels::top_bar(ui, Some(info), !modal_open));
                panels::status_bar(ui, edit_ref.map(|e| e.params.output_size()), pending);
                let controls = Controls {
                    enabled: edit_ref.is_some() && !modal_open,
                    angle: edit_ref.map_or(0.0, |e| e.params.angle_deg),
                    aspect: edit_ref.map_or(tiltrs_core::AspectPreset::Free, |e| e.aspect),
                    swapped: edit_ref.is_some_and(|e| e.swapped),
                    thirds: &mut self.thirds,
                };
                actions.extend(panels::right_panel(ui, controls));

                let thirds = self.thirds;
                let canvas_state = &mut self.canvas;
                CentralPanel::default().frame(background).show(ui, |ui| {
                    match &s.view {
                        ViewState::Loading { .. } => {
                            ui.centered_and_justified(|ui| ui.spinner());
                        }
                        ViewState::Failed(message) => {
                            ui.centered_and_justified(|ui| {
                                ui.label(
                                    RichText::new(message.as_str())
                                        .color(egui::Color32::from_rgb(0xff, 0x80, 0x80)),
                                );
                            });
                        }
                        ViewState::Ready { image, texture } => {
                            if let Some(edit) = s.edits.get_mut(&s.index) {
                                canvas::show(
                                    ui,
                                    canvas_state,
                                    CanvasInput {
                                        texture: texture.id(),
                                        upright: image.size(),
                                        edit,
                                        thirds,
                                        enabled: !modal_open,
                                    },
                                );
                            }
                        }
                    };
                });
            }
        }
        actions
    }

    fn show_modal(&mut self, ctx: &egui::Context) {
        let Some(mut overlay) = self.overlay.take() else {
            return;
        };
        let name = file_name(&overlay.path);
        match dialogs::confirm_overwrite(ctx, &name, &mut overlay) {
            ModalOutcome::Open => self.overlay = Some(overlay),
            ModalOutcome::Cancel => {}
            ModalOutcome::Confirm => {
                let is_current = matches!(&self.state, AppState::Browsing(s)
                    if s.current_entry().is_some_and(|e| e.path == overlay.path));
                if is_current && self.save(ctx, SaveMode::Overwrite) {
                    self.skip_overwrite_confirm |= overlay.dont_ask;
                }
            }
        }
    }
}

/// File name of `path`, for messages.
fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

impl eframe::App for TiltrsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_drops(&ctx);
        self.poll_workers(&ctx);
        self.handle_close(&ctx);

        let modal_open = self.overlay.is_some();
        let mut actions = if modal_open {
            Vec::new()
        } else {
            keys::poll(&ctx)
        };
        actions.extend(self.draw(ui, modal_open));
        for action in actions {
            self.apply(&ctx, action);
            if self.overlay.is_some() {
                break; // the dialog is about this file; nothing else may act now
            }
        }

        // Not in the frame that opened it: the same key press would confirm it.
        if modal_open {
            self.show_modal(&ctx);
        } else if self.overlay.is_some() {
            ctx.request_repaint();
        }
        self.toasts.show(&ctx);
    }

    fn on_exit(&mut self) {
        self.workers.shutdown();
        while let Some(r) = self.workers.try_recv_save() {
            if let Err(e) = r.result {
                log::error!("save failed for {}: {e}", r.path.display());
            }
        }
    }
}

#[cfg(test)]
mod tests;
