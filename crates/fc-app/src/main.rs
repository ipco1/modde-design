#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")] // Release builds on Windows open no console window.
//! Frankencanvas: Milanote + Storyflow + Pen + basic Motion, stitched onto one canvas.

mod app;
mod autosave;
mod banner;
mod board_export;
mod boards;
mod breadcrumb;
mod calendar;
mod canvas;
mod clipboard;
mod clock;
mod crash;
mod color_picker;
mod dashboard;
mod demo;
mod design;
mod fresh_path;
mod icons;
mod image_viewer;
mod import;
mod inspector;
mod media;
mod motion;
mod my_tasks;
mod net;
mod organise;
mod page_editor;
mod prefs;
mod prefs_window;
mod settings;
mod present;
mod projects;
mod reminders;
mod remote;
mod resume;
mod richtext;
mod search;
mod shortcuts;
mod story;
mod swatch_font;
mod task_fields;
mod templates;
mod theme;
mod toast;
mod tool;
mod toolbar;
mod topbar;
mod trash;
mod versions;
mod web;
mod widgets;

use eframe::egui;

fn main() -> eframe::Result {
    // First, while the app has one thread: see programs (FFmpeg, Poppler) installed after this shell opened.
    fresh_path::refresh();
    // Optional arguments: project folder (default: $FRANKENCANVAS_HOME or ~/Documents/Frankencanvas), and a board
    // link (`fc://board/<id>/<slug>` or `--board <id>`) to open.
    let args: Vec<String> = std::env::args().skip(1).collect();
    let launch = fc_core::deep_link::read_args(&args);
    let link_error = launch.link_error;
    let link = launch.link;
    let from_args = launch.folder.map(std::path::PathBuf::from);
    // A folder on the command line wins over the one picked in Settings › General.
    let path = from_args.or_else(prefs::saved_projects_folder);
    let root = crash::project_root(path.as_ref());
    crash::install(&root);
    // One app per project folder: a second launch (the system starting us for an fc:// link) hands its link to the
    // first and ends here, instead of running a second process that would overwrite the first one's saves.
    let guard = match boards::instance::start(&root, link.as_ref()) {
        boards::instance::Launch::First(guard) => guard,
        boards::instance::Launch::HandedOver => return Ok(()),
        boards::instance::Launch::NotResponding => {
            report_unresponsive_app(&root);
            return Ok(());
        }
    };
    let holds_lock = guard.holds_lock();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Frankencanvas")
            // Opens maximized, filling the screen with its title bar kept, like Adobe's apps (owner). The size below
            // is what the window takes when the user restores it.
            .with_maximized(true)
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([960.0, 600.0]),
        event_loop_builder: x11_for_drag_and_drop(),
        ..Default::default()
    };
    eframe::run_native(
        "Frankencanvas",
        options,
        Box::new(move |cc| {
            theme::apply(&cc.egui_ctx);
            // The user's theme (and reduced motion) before the first frame, so the window never flashes light.
            prefs::apply_at_startup(&cc.egui_ctx);
            let mut app = app::FrankApp::new(path);
            if holds_lock
                && let Some(inbox) = boards::instance::watch_inbox(&root, &cc.egui_ctx)
            {
                boards::set_inbox(&mut app, inbox);
            }
            if let Some(reason) = link_error {
                app.status = reason;
            }
            if let Some(link) = link
                && let Err(reason) = boards::deep_link::open(&mut app, &link)
            {
                app.status = reason;
            }
            Ok(Box::new(app))
        }),
    )
}

/// Another app holds the project folder but didn't answer a second launch. The line on stderr is for a terminal; the
/// dialog is for someone who clicked a link (a release build on Windows has no console).
fn report_unresponsive_app(root: &std::path::Path) {
    let message = format!("Modde is open on this folder but not responding: {}", root.display());
    eprintln!("{message}");
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Warning)
        .set_title("Modde")
        .set_description(format!("{message}\n\nClose it from the task manager and try again."))
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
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
