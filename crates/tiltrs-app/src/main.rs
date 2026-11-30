//! tiltrs: crop and fine-rotate images.

mod app;
mod canvas;
mod dialogs;
mod keys;
mod panels;
mod session;
mod worker;

use eframe::egui;

fn main() -> eframe::Result {
    env_logger::init();
    let initial_dir = std::env::args_os()
        .nth(1)
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_dir());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("tiltrs")
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([800.0, 560.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        "tiltrs",
        options,
        Box::new(move |cc| Ok(Box::new(app::TiltrsApp::new(cc, initial_dir)))),
    )
}
