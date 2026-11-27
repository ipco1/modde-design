//! The web video mini player (DR5.8.1): a YouTube or Vimeo card plays in a small window of its own, the browser's
//! app window (`--app`), with no tabs or address bar, the size of a card. It is the provider's official player.
//!
//! egui can't host a web page, and a webview crate (`wry`) is a heavy dependency for one window
//! (`docs/agents/recommendations-2026-11-23.md`, option A). Chromium-based browsers (Chromium, Chrome, Brave, Edge,
//! Vivaldi) open such a window from the command line, so the player is one process start. Without one of them,
//! the video opens in the default browser as before.
// ponytail: the window doesn't follow the card or the camera, and a second video opens a second window. Option B
// (a webview over the card) replaces this if the owner wants the video inside the board.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

/// Browsers that open an app window with `--app=<url>`, in the order they are looked for on `PATH`.
const APP_WINDOW_BROWSERS: &[&str] = &[
    "chromium",
    "chromium-browser",
    "google-chrome-stable",
    "google-chrome",
    "brave",
    "brave-browser",
    "microsoft-edge",
    "vivaldi",
];
/// The player window's size (pixels): 16:9 with room for the title bar.
const PLAYER_WIDTH_PX: u32 = 640;
const PLAYER_HEIGHT_PX: u32 = 400;

/// Opens `url` in a mini player window. `false` when no browser here can open one (then the caller opens the
/// default browser).
pub fn play(url: &str) -> bool {
    let Some(browser) = app_window_browser() else { return false };
    let spawned = Command::new(browser)
        .arg(format!("--app={url}"))
        .arg(format!("--window-size={PLAYER_WIDTH_PX},{PLAYER_HEIGHT_PX}"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    // The browser keeps running on its own; the child handle is dropped without waiting, like `open_url` does.
    spawned.is_ok()
}

/// Whether a mini player can open on this machine (the menu says "Play in mini player" then).
pub fn is_available() -> bool {
    app_window_browser().is_some()
}

/// The first browser of [`APP_WINDOW_BROWSERS`] on `PATH`, looked up once per run.
fn app_window_browser() -> Option<&'static Path> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOUND.get_or_init(|| find_on_path(APP_WINDOW_BROWSERS, &std::env::var_os("PATH")?)).as_deref()
}

/// The first of `names` that is a file in one of the `path` directories.
fn find_on_path(names: &[&str], path: &std::ffi::OsStr) -> Option<PathBuf> {
    let directories: Vec<PathBuf> = std::env::split_paths(path).collect();
    names.iter().find_map(|name| directories.iter().map(|directory| directory.join(name)).find(|file| file.is_file()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_browser_in_the_list_wins_over_the_order_of_path() {
        let root = std::env::temp_dir().join(format!("fc-player-{}", std::process::id()));
        let (first, second) = (root.join("a"), root.join("b"));
        std::fs::create_dir_all(&first).unwrap();
        std::fs::create_dir_all(&second).unwrap();
        std::fs::write(first.join("brave"), "").unwrap();
        std::fs::write(second.join("chromium"), "").unwrap();
        let path = std::env::join_paths([&first, &second]).unwrap();
        assert_eq!(find_on_path(&["chromium", "brave"], &path), Some(second.join("chromium")));
        assert_eq!(find_on_path(&["vivaldi"], &path), None);
        let _ = std::fs::remove_dir_all(&root);
    }
}
