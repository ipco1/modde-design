//! Frankencanvas: Milanote + Storyflow + Pen + basic Motion, stitched onto one canvas.

mod app;
mod boards;
mod breadcrumb;
mod canvas;
mod clipboard;
mod color_picker;
mod dashboard;
mod demo;
mod icons;
mod image_viewer;
mod import;
mod inspector;
mod media;
mod net;
mod page_editor;
mod projects;
mod remote;
mod resume;
mod richtext;
mod shortcuts;
mod story;
mod theme;
mod tool;
mod toolbar;
mod web;

use eframe::egui;

fn main() -> eframe::Result {
    // Optional argument: project folder (default: $FRANKENCANVAS_HOME or ~/Documents/Frankencanvas).
    let path = std::env::args().nth(1).map(std::path::PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Frankencanvas")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([960.0, 600.0]),
        event_loop_builder: x11_for_drag_and_drop(),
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

/// winit 0.30 has no OS file drag & drop on Wayland, so prefer X11 (XWayland) when it is available.
/// Set `FRANKENCANVAS_WAYLAND=1` to keep native Wayland (drops won't work there).
#[cfg(target_os = "linux")]
fn x11_for_drag_and_drop() -> Option<eframe::EventLoopBuilderHook> {
    use winit::platform::x11::EventLoopBuilderExtX11;
    if std::env::var_os("DISPLAY").is_none() || std::env::var_os("FRANKENCANVAS_WAYLAND").is_some() {
        return None;
    }
    Some(Box::new(|b| {
        b.with_x11();
    }))
}

#[cfg(not(target_os = "linux"))]
fn x11_for_drag_and_drop() -> Option<eframe::EventLoopBuilderHook> {
    None
}
