//! The user's own preferences, the same in every project: today the interface theme (light or dark).
//!
//! They live outside any project folder, in `$XDG_CONFIG_HOME/frankencanvas/prefs.json` (or
//! `~/.config/frankencanvas/prefs.json`), so opening someone else's project never changes them. The file is read
//! once at startup ([`apply_at_startup`]) and written on a worker thread whenever a preference changes. A missing or
//! broken file means the defaults.
//!
//! Environment overrides for one run, read at startup only:
//! - `FRANKENCANVAS_THEME=light|dark` starts in that theme whatever the file says. Toggling still works and is
//!   saved as usual.
//! - `FRANKENCANVAS_REDUCED_MOTION=1` turns decorative motion off (egui has no OS "reduce motion" query).
//!
//! MCP parity: the theme is `view_set`'s `theme` field (live), which calls [`set_theme`] like the theme button.

use crate::app::FrankApp;
use crate::theme::{self, ThemeMode};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Forces the theme for one run: `light` or `dark`.
pub const THEME_ENV: &str = "FRANKENCANVAS_THEME";
/// Any value but empty or `0` turns decorative motion off for one run.
pub const REDUCED_MOTION_ENV: &str = "FRANKENCANVAS_REDUCED_MOTION";
const FILE_NAME: &str = "prefs.json";

/// What `prefs.json` holds. Unknown keys are ignored and missing ones take their default, so older and newer
/// versions of the app can share the file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prefs {
    #[serde(default)]
    pub theme: ThemeMode,
}

/// Reads the saved preferences and the environment, and applies them to `ctx`. Call once, after `theme::apply`.
pub fn apply_at_startup(ctx: &egui::Context) {
    let saved = prefs_path().map(|path| load(&path)).unwrap_or_default();
    let forced = std::env::var(THEME_ENV).ok();
    theme::set_mode(ctx, startup_theme(forced.as_deref(), &saved));
    let reduced = std::env::var(REDUCED_MOTION_ENV).ok();
    if is_reduced_motion_requested(reduced.as_deref()) {
        theme::set_reduced_motion(ctx, true);
    }
}

/// Switches between light and dark (the moon/sun button, the app menu's theme entry) and saves the choice.
/// `app` is the same argument every app action takes; the preference itself lives outside the project.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the top bar's logo menu and Home's top bar wire their moon/sun buttons to it")
)]
pub fn toggle_theme(_app: &mut FrankApp, ctx: &egui::Context) {
    let next = match theme::mode() {
        ThemeMode::Light => ThemeMode::Dark,
        ThemeMode::Dark => ThemeMode::Light,
    };
    set_theme(ctx, next);
}

/// Shows `mode` from the next frame on and saves it as the user's preference.
pub fn set_theme(ctx: &egui::Context, mode: ThemeMode) {
    if theme::mode() != mode {
        theme::set_mode(ctx, mode);
        ctx.request_repaint();
    }
    save_in_background();
}

/// The theme to start in: the environment's when it names one, else the saved one.
fn startup_theme(forced: Option<&str>, saved: &Prefs) -> ThemeMode {
    forced.and_then(parse_theme).unwrap_or(saved.theme)
}

/// `light` or `dark`, in any case and with spaces around it. Anything else is no theme.
fn parse_theme(value: &str) -> Option<ThemeMode> {
    match value.trim().to_ascii_lowercase().as_str() {
        "light" => Some(ThemeMode::Light),
        "dark" => Some(ThemeMode::Dark),
        _ => None,
    }
}

fn is_reduced_motion_requested(value: Option<&str>) -> bool {
    value.is_some_and(|value| !value.trim().is_empty() && value.trim() != "0")
}

/// Where `prefs.json` lives. Tests never touch the user's real file.
fn prefs_path() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    let config = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => PathBuf::from(std::env::var_os("HOME")?).join(".config"),
    };
    Some(config.join("frankencanvas").join(FILE_NAME))
}

/// The preferences in `path`; the defaults when the file is missing or isn't valid JSON.
fn load(path: &Path) -> Prefs {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Prefs::default();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

/// Writes `prefs` to `path` through a temporary file, so a crash mid-write never leaves half a file.
fn save(path: &Path, prefs: &Prefs) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string_pretty(prefs).map_err(std::io::Error::other)?;
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, text)?;
    std::fs::rename(&temporary, path)
}

/// Saves the current preferences on a worker thread (no file I/O on the UI thread). Each save reads the values when
/// it runs, under one lock, so quick toggles always leave the last choice on disk.
fn save_in_background() {
    static SAVING: Mutex<()> = Mutex::new(());
    let Some(path) = prefs_path() else {
        return;
    };
    std::thread::spawn(move || {
        let _one_at_a_time = SAVING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let prefs = Prefs { theme: theme::mode() };
        if let Err(error) = save(&path, &prefs) {
            eprintln!("prefs: could not save {}: {error}", path.display());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos();
        std::env::temp_dir().join(format!("fc-prefs-{tag}-{}-{nanos}", std::process::id()))
    }

    #[test]
    fn saved_prefs_load_back_and_a_broken_file_means_the_defaults() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("frankencanvas").join(FILE_NAME);
        assert_eq!(load(&path), Prefs::default(), "no file yet");
        save(&path, &Prefs { theme: ThemeMode::Dark }).unwrap();
        assert_eq!(load(&path).theme, ThemeMode::Dark);
        std::fs::write(&path, "{ not json").unwrap();
        assert_eq!(load(&path), Prefs::default());
        std::fs::write(&path, r#"{"theme":"dark","from_a_newer_app":true}"#).unwrap();
        assert_eq!(load(&path).theme, ThemeMode::Dark, "unknown keys are ignored");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_environment_forces_the_theme_only_when_it_names_one() {
        let saved = Prefs { theme: ThemeMode::Dark };
        assert_eq!(startup_theme(None, &saved), ThemeMode::Dark);
        assert_eq!(startup_theme(Some(" Light "), &saved), ThemeMode::Light);
        assert_eq!(startup_theme(Some("sepia"), &saved), ThemeMode::Dark);
        assert_eq!(startup_theme(Some("dark"), &Prefs::default()), ThemeMode::Dark);
    }

    #[test]
    fn reduced_motion_is_requested_by_any_value_but_empty_or_zero() {
        assert!(is_reduced_motion_requested(Some("1")));
        assert!(is_reduced_motion_requested(Some("yes")));
        assert!(!is_reduced_motion_requested(Some("0")));
        assert!(!is_reduced_motion_requested(Some("")));
        assert!(!is_reduced_motion_requested(None));
    }

    #[test]
    fn toggling_the_theme_flips_it_and_flips_it_back() {
        let _mode = theme::lock_mode_for_test();
        let ctx = egui::Context::default();
        let dir = temp_dir("toggle");
        let mut app = FrankApp::new(Some(dir.clone()));
        theme::set_mode(&ctx, ThemeMode::Light);
        toggle_theme(&mut app, &ctx);
        assert_eq!(theme::mode(), ThemeMode::Dark);
        toggle_theme(&mut app, &ctx);
        assert_eq!(theme::mode(), ThemeMode::Light);
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
