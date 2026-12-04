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
mod collab;
mod clock;
mod crash;
mod color_picker;
mod dashboard;
mod demo;
mod design;
mod fresh_path;
mod i18n;
mod icons;
mod image_viewer;
mod import;
mod inspector;
mod media;
mod motion;
mod my_tasks;
mod net;
mod onboarding;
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
mod sample;
mod richtext;
mod search;
mod shortcuts;
mod shutdown;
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

/// First argument that runs the MCP server instead of the window: `modde-design mcp [--project <dir>] ...`. A project
/// folder that is literally called `mcp` opens as `./mcp`.
const MCP_MODE: &str = "mcp";
/// First argument that runs the live collaboration server: `modde-design serve [--bind ...] [--data ...]`, what
/// "Host on this computer" starts (`collab/host.rs`). A project folder called `serve` opens as `./serve`.
const SERVE_MODE: &str = "serve";

fn main() -> std::process::ExitCode {
    // First, while the app has one thread: see programs (FFmpeg, Poppler) installed after this shell opened. The MCP
    // server needs them too (video frames, PDF pages).
    fresh_path::refresh();
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Decided before anything else: `modde-design mcp` (an agent) and `serve` (Host) must never open a window, hand a link to an open one or
    // show the crash dialog. Its errors go to stderr, which the agent's host logs.
    match args.first().map(String::as_str) {
        Some(MCP_MODE) => return fc_mcp::run_stdio(args.into_iter().skip(1)),
        Some(SERVE_MODE) => return fc_server::run_cli(args.into_iter().skip(1).collect()),
        _ => {}
    }
    match run_app(&args) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("modde: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// Opens the window. Optional arguments: project folder (default: $FRANKENCANVAS_HOME or
/// ~/Documents/Frankencanvas), and a board link (`fc://board/<id>/<slug>` or `--board <id>`) to open.
fn run_app(args: &[String]) -> eframe::Result {
    // A link on the command line is never taken for a folder, and a link that does not parse is refused: the system
    // starts the app for every fc:// click, with text a web page chose (`fc_core::deep_link::read_args`).
    let launch = match fc_core::deep_link::read_args(args) {
        Ok(launch) => launch,
        Err(error) => return startup_error(error),
    };
    let activation = launch.link;
    let board = launch.board;
    let from_args = launch.folder.map(std::path::PathBuf::from);
    // A folder on the command line wins over the one picked in Settings › General.
    let path = from_args.or_else(prefs::saved_projects_folder);
    let root = crash::project_root(path.as_ref());
    #[cfg(windows)]
    let writer = match fc_core::project::WriterLease::acquire(&root) {
        Ok(writer) => writer,
        Err(error) => {
            if let Some(link) = activation {
                return remote::send_startup_link(&root, link).or_else(startup_error);
            }
            return startup_error(error);
        }
    };
    #[cfg(unix)]
    if let Some(link) = &activation
        && let Some(done) = hand_link_to_open_window(&root, link)
    {
        return done;
    }
    crash::install(&root);
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(settings::APP_NAME)
        // Opens maximized, filling the screen with its title bar kept, like Adobe's apps (owner). The size below
        // is what the window takes when the user restores it.
        .with_maximized(true)
        .with_inner_size([1440.0, 900.0])
        .with_min_inner_size([960.0, 600.0]);
    if let Some(icon) = widgets::logo_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }
    let options = eframe::NativeOptions {
        viewport,
        event_loop_builder: x11_for_drag_and_drop(),
        ..Default::default()
    };
    eframe::run_native(
        // The internal id (eframe's storage folder, the window class scripts look for), not a visible name: it
        // changes with the code rename.
        "Frankencanvas",
        options,
        Box::new(move |cc| {
            theme::apply(&cc.egui_ctx);
            // The user's theme (and reduced motion) before the first frame, so the window never flashes light.
            prefs::apply_at_startup(&cc.egui_ctx);
            // SIGTERM, SIGINT and SIGHUP close the window like Quit, so the last changes are saved.
            shutdown::watch(cc.egui_ctx.clone());
            let mut app = app::FrankApp::new(Some(root));
            #[cfg(windows)]
            {
                let server = remote::RemoteServer::start_windows(writer, cc.egui_ctx.clone());
                if let Some(note) = server.note() {
                    app.status = note.to_owned();
                }
                app.remote = Some(server);
            }
            if let Some(link) = activation {
                if let Err(error) = boards::open_link(&mut app, &link) {
                    app.status = error;
                }
            } else if let Some(board) = board {
                app.open_board(board);
            }
            Ok(Box::new(app))
        }),
    )
}

/// A second launch with a link (`xdg-open fc://board/3`) while a window has the project open: that window opens the
/// link and this process ends without a window of its own. `None` means no window answers, so this one starts.
#[cfg(unix)]
fn hand_link_to_open_window(root: &std::path::Path, link: &fc_core::board_info::LinkOpen) -> Option<eframe::Result> {
    use fc_net::link_socket::{Handover, send};
    match send(root, link) {
        Ok(Handover::Delivered) => Some(Ok(())),
        Ok(Handover::Refused(reason)) => Some(startup_error(reason)),
        Ok(Handover::NoWindow) => None,
        Err(error) => Some(startup_error(format!("Could not deliver the link to the open workspace: {error}"))),
    }
}

fn startup_error(error: String) -> eframe::Result {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Could not open workspace")
        .set_description(&error)
        .show();
    Err(eframe::Error::AppCreation(std::io::Error::other(error).into()))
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
