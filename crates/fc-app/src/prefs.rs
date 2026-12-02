//! The user's own preferences, the same in every project (DR18): the interface theme (light or dark), the undo and
//! redo buttons, shortcuts turned off, the 12 or 24 hour clock, how new boards start (grid, zoom), and the font
//! families picked last (the font picker lists them first).
//!
//! They live outside any project folder, in `$XDG_CONFIG_HOME/frankencanvas/prefs.json` (or
//! `~/.config/frankencanvas/prefs.json`), so opening someone else's project never changes them. The file is read
//! once at startup ([`apply_at_startup`]) and written by one saver thread whenever a preference changes. A missing or
//! broken file means the defaults.
//!
//! Environment overrides for one run, read at startup only:
//! - `FRANKENCANVAS_THEME=light|dark` starts in that theme whatever the file says. Toggling still works and is
//!   saved as usual.
//! - `FRANKENCANVAS_REDUCED_MOTION=1` turns decorative motion off (egui has no OS "reduce motion" query).
//!
//! MCP parity: the theme is `view_set`'s `theme` field (live), which calls [`set_theme`] like the theme button; the
//! rest is `prefs_set` (live), which calls [`apply_set`] like the Preferences window (`prefs_window.rs`).

use crate::theme::{self, ThemeMode};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock};

/// Forces the theme for one run: `light` or `dark`.
pub const THEME_ENV: &str = "FRANKENCANVAS_THEME";
/// Any value but empty or `0` turns decorative motion off for one run.
pub const REDUCED_MOTION_ENV: &str = "FRANKENCANVAS_REDUCED_MOTION";
const FILE_NAME: &str = "prefs.json";
/// Families the font picker remembers as recently used.
pub const MAX_RECENT_FONTS: usize = 8;

/// What `prefs.json` holds. Unknown keys are ignored and missing ones take their default, so older and newer
/// versions of the app can share the file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prefs {
    #[serde(default)]
    pub theme: ThemeMode,
    /// Undo and redo buttons in the canvas's top-left corner.
    #[serde(default = "is_on")]
    pub shows_undo_redo: bool,
    /// Times read 21:30 (on) or 9:30 PM (off).
    #[serde(default = "is_on")]
    pub uses_24_hour_clock: bool,
    /// Keyboard shortcuts turned off, by the keys that fire them as the shortcuts window shows them ("Ctrl+D").
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub disabled_shortcuts: BTreeSet<String>,
    /// New boards show the dot grid.
    #[serde(default)]
    pub new_board_shows_grid: bool,
    /// The zoom new boards open with the first time (1 = 100 %). `None`: 100 %.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_board_start_zoom: Option<f32>,
    /// Font families picked last, newest first, at most [`MAX_RECENT_FONTS`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recent_fonts: Vec<String>,
    // Each Settings track adds its fields under its own heading, so parallel work merges cleanly.
    // -- General, Appearance, About --

    // -- Keyboard shortcuts --

    // -- Canvas, Media, Storage --

    // -- Agent and MCP, Notifications, Language and region --
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            theme: ThemeMode::default(),
            shows_undo_redo: true,
            uses_24_hour_clock: true,
            disabled_shortcuts: BTreeSet::new(),
            new_board_shows_grid: false,
            new_board_start_zoom: None,
            recent_fonts: Vec::new(),
            // Each Settings track adds its fields under its own heading, so parallel work merges cleanly.
            // -- General, Appearance, About --

            // -- Keyboard shortcuts --

            // -- Canvas, Media, Storage --

            // -- Agent and MCP, Notifications, Language and region --
        }
    }
}

fn is_on() -> bool {
    true
}

/// The preferences in use this run (the theme also lives in `theme`, which paints with it).
fn current() -> &'static Mutex<Prefs> {
    static CURRENT: OnceLock<Mutex<Prefs>> = OnceLock::new();
    CURRENT.get_or_init(|| Mutex::new(Prefs::default()))
}

/// A copy of the preferences in use.
pub fn get() -> Prefs {
    current().lock().map(|prefs| prefs.clone()).unwrap_or_default()
}

/// Changes the preferences in use and saves them.
pub fn update(change: impl FnOnce(&mut Prefs)) {
    let saved = {
        let Ok(mut prefs) = current().lock() else { return };
        change(&mut prefs);
        prefs.theme = theme::mode();
        prefs.clone()
    };
    save_in_background(saved);
}

/// Puts `family` first in the recently used fonts (the font picker). Like every preference, it stays on this
/// computer.
pub fn note_recent_font(family: &str) {
    let family = family.trim();
    if family.is_empty() {
        return;
    }
    update(|prefs| {
        prefs.recent_fonts.retain(|known| !known.eq_ignore_ascii_case(family));
        prefs.recent_fonts.insert(0, family.to_owned());
        prefs.recent_fonts.truncate(MAX_RECENT_FONTS);
    });
}

/// Whether the shortcut fired by `keys` (as the shortcuts window writes them) is on.
pub fn is_shortcut_on(keys: &str) -> bool {
    current().lock().map_or(true, |prefs| !prefs.disabled_shortcuts.contains(keys))
}

/// A time of day (`HH:MM`) as the user reads times: as it is on the 24 hour clock, else `9:30 AM`.
pub fn time_label(time: &str) -> String {
    let uses_24 = current().lock().map_or(true, |prefs| prefs.uses_24_hour_clock);
    format_time(time, uses_24)
}

fn format_time(time: &str, uses_24_hour_clock: bool) -> String {
    if uses_24_hour_clock {
        return time.to_owned();
    }
    let Some((hours, minutes)) = time.split_once(':') else { return time.to_owned() };
    let Ok(hours) = hours.parse::<u32>() else { return time.to_owned() };
    let half = if hours < 12 { "AM" } else { "PM" };
    let twelve = match hours % 12 {
        0 => 12,
        other => other,
    };
    format!("{twelve}:{minutes} {half}")
}

/// The board settings a new board gets from the preferences, as a `board_update` for it, or `None` when they are
/// the defaults.
pub fn new_board_update(board: fc_core::BoardId) -> Option<fc_core::board_settings::BoardUpdate> {
    let prefs = get();
    if !prefs.new_board_shows_grid && prefs.new_board_start_zoom.is_none() {
        return None;
    }
    Some(fc_core::board_settings::BoardUpdate {
        board,
        grid_shown: prefs.new_board_shows_grid.then_some(true),
        start_zoom: prefs.new_board_start_zoom.map(Some),
        ..Default::default()
    })
}

/// Applies a `prefs_set` (the Settings window and MCP live mode) and answers the preferences now in use. A refused
/// value changes nothing.
pub fn apply_set(set: &fc_core::remote::PrefsSet) -> Result<Prefs, String> {
    check(set)?;
    update(|prefs| patch(prefs, set));
    Ok(get())
}

/// Refuses values out of range, with a message for the user or the agent.
fn check(set: &fc_core::remote::PrefsSet) -> Result<(), String> {
    if let Some(Some(zoom)) = set.new_board_start_zoom
        && !(MIN_START_ZOOM..=MAX_START_ZOOM).contains(&zoom)
    {
        return Err(format!("new_board_start_zoom must be {MIN_START_ZOOM}–{MAX_START_ZOOM}"));
    }
    // Each Settings track adds its checks under its own heading, so parallel work merges cleanly.
    // -- General, Appearance, About --

    // -- Keyboard shortcuts --

    // -- Canvas, Media, Storage --

    // -- Agent and MCP, Notifications, Language and region --

    Ok(())
}

/// Writes the fields `set` carries into `prefs`. Pure, so tests can check it without the shared preferences.
pub(crate) fn patch(prefs: &mut Prefs, set: &fc_core::remote::PrefsSet) {
    fc_core::patch::set(&mut prefs.shows_undo_redo, &set.shows_undo_redo);
    fc_core::patch::set(&mut prefs.uses_24_hour_clock, &set.uses_24_hour_clock);
    fc_core::patch::set(&mut prefs.new_board_shows_grid, &set.new_board_shows_grid);
    if let Some(zoom) = set.new_board_start_zoom {
        prefs.new_board_start_zoom = zoom;
    }
    if let Some(disabled) = &set.disabled_shortcuts {
        prefs.disabled_shortcuts = disabled.iter().cloned().collect();
    }
    // Each Settings track adds its fields under its own heading, so parallel work merges cleanly.
    // -- General, Appearance, About --

    // -- Keyboard shortcuts --

    // -- Canvas, Media, Storage --

    // -- Agent and MCP, Notifications, Language and region --
}

/// The start zooms a board accepts (`board_update`'s range).
const MIN_START_ZOOM: f32 = 0.05;
const MAX_START_ZOOM: f32 = 8.0;

/// Reads the saved preferences and the environment, and applies them to `ctx`. Call once, after `theme::apply`.
pub fn apply_at_startup(ctx: &egui::Context) {
    let saved = prefs_path().map(|path| load(&path)).unwrap_or_default();
    let forced = std::env::var(THEME_ENV).ok();
    theme::set_mode(ctx, startup_theme(forced.as_deref(), &saved));
    if let Ok(mut prefs) = current().lock() {
        *prefs = saved;
    }
    let reduced = std::env::var(REDUCED_MOTION_ENV).ok();
    if is_reduced_motion_requested(reduced.as_deref()) {
        theme::set_reduced_motion(ctx, true);
    }
}

/// Switches between light and dark (the moon/sun button, the app menu's theme entry) and saves the choice.
pub fn toggle_theme(ctx: &egui::Context) {
    let next = match theme::mode() {
        ThemeMode::Light => ThemeMode::Dark,
        ThemeMode::Dark => ThemeMode::Light,
    };
    set_theme(ctx, next);
}

/// Shows `mode` from the next frame on and saves it as the user's preference. Asking for the mode already shown
/// does nothing, so an agent repeating `view_set` with the same theme writes no file.
pub fn set_theme(ctx: &egui::Context, mode: ThemeMode) {
    if theme::mode() == mode {
        return;
    }
    theme::set_mode(ctx, mode);
    ctx.request_repaint();
    update(|prefs| prefs.theme = mode);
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

/// Hands `prefs` to the one saver thread (no file I/O on the UI thread), started on the first save. The thread
/// writes only the newest preferences it has, so quick toggles leave the last choice on disk and never queue up
/// more than one write.
fn save_in_background(prefs: Prefs) {
    static SAVER: OnceLock<Option<Sender<Prefs>>> = OnceLock::new();
    let Some(path) = prefs_path() else {
        return;
    };
    let saver = SAVER.get_or_init(|| start_saver(path));
    if let Some(sender) = saver {
        // The saver only stops when the app does; a failed send then loses nothing that matters.
        let _ = sender.send(prefs);
    }
}

/// Starts the saver thread writing to `path`. `None` when the thread can't start (the preference then isn't saved
/// this run, which the user sees as the old theme next time; nothing else breaks).
fn start_saver(path: PathBuf) -> Option<Sender<Prefs>> {
    let (sender, receiver) = std::sync::mpsc::channel::<Prefs>();
    let spawned = std::thread::Builder::new().name("fc-prefs".to_owned()).spawn(move || {
        while let Ok(mut prefs) = receiver.recv() {
            while let Ok(newer) = receiver.try_recv() {
                prefs = newer;
            }
            if let Err(error) = save(&path, &prefs) {
                eprintln!("prefs: could not save {}: {error}", path.display());
            }
        }
    });
    match spawned {
        Ok(_) => Some(sender),
        Err(error) => {
            eprintln!("prefs: could not start the saver: {error}");
            None
        }
    }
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
        save(&path, &Prefs { theme: ThemeMode::Dark, ..Prefs::default() }).unwrap();
        assert_eq!(load(&path).theme, ThemeMode::Dark);
        std::fs::write(&path, "{ not json").unwrap();
        assert_eq!(load(&path), Prefs::default());
        std::fs::write(&path, r#"{"theme":"dark","from_a_newer_app":true}"#).unwrap();
        assert_eq!(load(&path).theme, ThemeMode::Dark, "unknown keys are ignored");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_environment_forces_the_theme_only_when_it_names_one() {
        let saved = Prefs { theme: ThemeMode::Dark, ..Prefs::default() };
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
        let ctx = egui::Context::default();
        theme::set_mode(&ctx, ThemeMode::Light);
        toggle_theme(&ctx);
        assert_eq!(theme::mode(), ThemeMode::Dark);
        toggle_theme(&ctx);
        assert_eq!(theme::mode(), ThemeMode::Light);
    }

    #[test]
    fn the_12_hour_clock_reads_noon_and_midnight_as_twelve() {
        assert_eq!(format_time("21:30", true), "21:30");
        assert_eq!(format_time("21:30", false), "9:30 PM");
        assert_eq!(format_time("00:05", false), "12:05 AM");
        assert_eq!(format_time("12:00", false), "12:00 PM");
        assert_eq!(format_time("not a time", false), "not a time");
    }

    #[test]
    fn a_file_from_before_the_new_preferences_keeps_their_defaults() {
        let prefs: Prefs = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
        assert!(prefs.shows_undo_redo);
        assert!(prefs.uses_24_hour_clock);
        assert!(prefs.disabled_shortcuts.is_empty());
    }

    #[test]
    fn setting_the_theme_already_shown_changes_nothing() {
        let ctx = egui::Context::default();
        theme::set_mode(&ctx, ThemeMode::Dark);
        set_theme(&ctx, ThemeMode::Dark);
        assert_eq!(theme::mode(), ThemeMode::Dark);
        theme::set_mode(&ctx, ThemeMode::Light);
    }
}
