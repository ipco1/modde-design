//! Crash reports. A panic anywhere is appended to `crash.log` in the project folder, with the thread, the place
//! and a backtrace. A panic on the UI thread, which takes the window down, also shows a message box that says
//! where the log is, so a person who ran a release build (no console on Windows) can send it.
//!
//! A stack overflow is not a panic and never reaches the hook; `build.rs` gives the Windows main thread the same
//! 8 MB stack Linux and macOS have, so the UI thread doesn't overflow where it wouldn't on the others.

use std::io::Write;
use std::panic::PanicHookInfo;
use std::path::{Path, PathBuf};

/// Name of the log in the project folder.
const LOG_FILE: &str = "crash.log";

/// Installs the hook. Call it first in `main`, before the window opens. The default hook still runs after ours,
/// so a console (a debug build, a terminal) prints the panic as usual.
pub fn install(project_root: &Path) {
    let log_path = project_root.join(LOG_FILE);
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let report = report(info);
        let written = append(&log_path, &report);
        let is_ui_thread = std::thread::current().name() == Some("main");
        if is_ui_thread {
            show_dialog(&report, written.then_some(log_path.as_path()));
        }
        default_hook(info);
    }));
}

fn report(info: &PanicHookInfo<'_>) -> String {
    let thread = std::thread::current();
    let thread_name = thread.name().unwrap_or("unnamed");
    let message = panic_message(info);
    let place = info.location().map(|location| location.to_string()).unwrap_or_else(|| "unknown place".into());
    let backtrace = std::backtrace::Backtrace::force_capture();
    let version = env!("CARGO_PKG_VERSION");
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let secs_since_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default();
    format!(
        "--- Frankencanvas {version} ({os} {arch}) crashed at unix time {secs_since_epoch}\n\
         thread '{thread_name}' panicked at {place}:\n{message}\n\nbacktrace:\n{backtrace}\n"
    )
}

fn panic_message(info: &PanicHookInfo<'_>) -> String {
    if let Some(text) = info.payload().downcast_ref::<&str>() {
        return (*text).to_owned();
    }
    if let Some(text) = info.payload().downcast_ref::<String>() {
        return text.clone();
    }
    "(no message)".to_owned()
}

/// Appends the report to the log. Returns whether it was written; a crash report can't fail louder than the crash.
fn append(log_path: &Path, report: &str) -> bool {
    if let Some(folder) = log_path.parent()
        && std::fs::create_dir_all(folder).is_err()
    {
        return false;
    }
    let file = std::fs::OpenOptions::new().create(true).append(true).open(log_path);
    let Ok(mut file) = file else { return false };
    file.write_all(report.as_bytes()).is_ok()
}

fn show_dialog(report: &str, log_path: Option<&Path>) {
    let where_to_find = match log_path {
        Some(path) => format!("The details are in:\n{}\n\nPlease send that file.", path.display()),
        None => "The details could not be saved; they follow.".to_owned(),
    };
    // The first lines are the version, the place and the message; the backtrace stays in the file.
    let summary: String = report.lines().take(4).collect::<Vec<_>>().join("\n");
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Frankencanvas crashed")
        .set_description(format!("{where_to_find}\n\n{summary}"))
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}

/// The folder `main` opens: the one given on the command line, else the default project root.
pub fn project_root(from_args: Option<&PathBuf>) -> PathBuf {
    from_args.cloned().unwrap_or_else(fc_core::project::default_root)
}
