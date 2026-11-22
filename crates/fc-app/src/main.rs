//! Frankencanvas: Milanote + Storyflow + Pen + basic Motion, stitched onto one canvas.

mod app;
mod breadcrumb;
mod canvas;
mod demo;
mod icons;
mod import;
mod inspector;
mod media;
mod projects;
mod story;
mod theme;
mod toolbar;

use eframe::egui;

fn main() -> eframe::Result {
    // Optional argument: project folder (default: $FRANKENCANVAS_HOME or ~/Documents/Frankencanvas).
    let path = std::env::args().nth(1).map(std::path::PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Frankencanvas")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([960.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Frankencanvas",
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(app::FrankApp::new(path)))
        }),
    )
}
