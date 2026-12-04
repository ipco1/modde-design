//! The user's own preferences, the same in every project (DR18): the interface theme (light or dark), the undo and
//! redo buttons, the keyboard shortcut set, the 12 or 24 hour clock, how new boards start (grid, zoom), and the font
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
//! rest is `prefs_set` (live), which calls [`apply_set`] like the Settings window (`settings/`).
//!
//! Preferences that change the egui context (the interface scale, reduced motion, a theme that follows the
//! computer) take effect in [`apply_to_context`], which the shell calls once per frame: `apply_set` has no context,
//! and an agent's `prefs_set` arrives the same way.

use crate::theme::{self, ThemeMode};
use eframe::egui;
pub use fc_core::motion::time_entry::TimeUnits;
pub use fc_core::remote::{
    DateFormat, KeyboardLayout, Language, NumberFormat, ReduceMotion, ShortcutSet, SlideTransition, StartPlace,
    WeekStart,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock};

/// Forces the theme for one run: `light` or `dark`.
pub const THEME_ENV: &str = "FRANKENCANVAS_THEME";
/// Any value but empty or `0` turns decorative motion off for one run.
pub const REDUCED_MOTION_ENV: &str = "FRANKENCANVAS_REDUCED_MOTION";
const FILE_NAME: &str = "prefs.json";
/// Families the font picker remembers as recently used.
pub const MAX_RECENT_FONTS: usize = 8;
/// The interface scales Settings › Appearance offers are 90, 100, 110 and 125 %; an agent may pick any in between.
pub const MIN_INTERFACE_SCALE: f32 = 0.9;
pub const MAX_INTERFACE_SCALE: f32 = 1.25;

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
    /// Shortcuts turned off as the first version of the file named them, by their keys ("Ctrl+D"). Only read: on
    /// load they move to `shortcuts_off` (`shortcuts::user_set::migrate_legacy`), and the file never writes them.
    #[serde(default, skip_serializing)]
    pub disabled_shortcuts: BTreeSet<String>,
    /// New boards show the dot grid.
    #[serde(default = "is_on")]
    pub new_board_shows_grid: bool,
    /// The zoom new boards open with the first time (1 = 100 %). `None`: fitted to their content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_board_start_zoom: Option<f32>,
    /// Font families picked last, newest first, at most [`MAX_RECENT_FONTS`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recent_fonts: Vec<String>,
    // Each Settings track adds its fields under its own heading, so parallel work merges cleanly.
    // -- General, Appearance, About --
    /// What the app shows when it opens: the board open last, or Home.
    #[serde(default)]
    pub opens_on_start: StartPlace,
    /// Each board opens with the zoom and position it had last time.
    #[serde(default = "is_on")]
    pub restores_board_view: bool,
    /// The folder that holds every project, used from the next start. `None`: the default
    /// (`$FRANKENCANVAS_HOME` or `~/Documents/Frankencanvas`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projects_folder: Option<String>,
    /// Look for a newer version on GitHub when the app opens.
    #[serde(default = "is_on")]
    pub checks_for_updates: bool,
    /// The theme follows the computer's light or dark setting; `theme` then holds the one shown last.
    #[serde(default)]
    pub theme_follows_system: bool,
    /// Size of panels, menus and text (egui's zoom factor), [`MIN_INTERFACE_SCALE`]–[`MAX_INTERFACE_SCALE`].
    #[serde(default = "default_interface_scale")]
    pub interface_scale: f32,
    /// Whether the interface animates.
    #[serde(default)]
    pub reduce_motion: ReduceMotion,

    // -- Keyboard shortcuts --
    /// The shortcut set in use: the default (After Effects) or the user's custom set.
    #[serde(default)]
    pub shortcut_set: ShortcutSet,
    #[serde(default)]
    pub keyboard_layout: KeyboardLayout,
    /// The longest gap between the two presses of a double press (MO27.1.8), in milliseconds.
    #[serde(default = "default_double_press_ms")]
    pub double_press_ms: u32,
    /// The custom set's keys, by shortcut id: every chord that fires it ("Ctrl+J"); an empty list means no keys.
    /// Shortcuts not named keep their defaults.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub custom_shortcuts: BTreeMap<String, Vec<String>>,
    /// The custom set's shortcuts turned off, by id.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub shortcuts_off: BTreeSet<String>,
    /// Every shortcut, only in `prefs_set`'s answer to `lists_shortcuts`: never read from or written to the file,
    /// and empty in the preferences in use.
    #[serde(default, skip_deserializing, skip_serializing_if = "Vec::is_empty")]
    pub shortcuts: Vec<crate::shortcuts::user_set::ShortcutListing>,
    /// The name of the custom set (`custom_shortcuts` and `shortcuts_off` are its keys): "Custom" until the user
    /// renames it. While the default set is in use it is the set a change goes into.
    #[serde(default = "default_shortcut_set_name")]
    pub shortcut_set_name: String,
    /// The other sets the user saved (Settings › Keyboard shortcuts › Save as…), by name. Switching to one swaps
    /// it with the custom set above.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub saved_shortcut_sets: BTreeMap<String, crate::shortcuts::user_set::SavedShortcutSet>,
    /// The names of every set (the default one, the custom one, the saved ones), only in `prefs_set`'s answer.
    #[serde(default, skip_deserializing, skip_serializing_if = "Vec::is_empty")]
    pub shortcut_sets: Vec<String>,
    /// Shortcuts of a Motion panel that cover an app or mode shortcut's keys (MO27.1.4), only in `prefs_set`'s
    /// answer. A warning: the keys still work.
    #[serde(default, skip_deserializing, skip_serializing_if = "Vec::is_empty")]
    pub shortcut_warnings: Vec<String>,

    // -- Canvas, Media, Storage --
    /// The minimap shows in the board's corner.
    #[serde(default = "is_on")]
    pub shows_minimap: bool,
    /// New boards snap moved items to their grid.
    #[serde(default = "is_on")]
    pub new_board_snaps_to_grid: bool,
    /// Moved items snap to the edges and centres of the items around them.
    #[serde(default = "is_on")]
    pub snaps_to_items: bool,
    #[serde(default)]
    pub snaps_to_pixels: bool,
    #[serde(default = "is_on")]
    pub shows_pixel_grid: bool,
    /// Design's rulers on the canvas's top and left edges. Off by default; View › Rulers or Shift+R turns them on.
    #[serde(default)]
    pub shows_rulers: bool,
    #[serde(default)]
    pub shows_pixel_preview: bool,
    #[serde(default)]
    pub shows_design_outlines: bool,
    #[serde(default = "is_on")]
    pub highlights_design_layers: bool,
    #[serde(default)]
    pub opens_context_menu_on_ctrl_click: bool,
    /// Double-clicking empty canvas adds a note.
    #[serde(default = "is_on")]
    pub double_click_adds_note: bool,
    /// A creation tool stays picked after it adds something.
    #[serde(default)]
    pub keeps_tool_after_use: bool,
    /// Growing cards push the cards below them, and a dropped wall opens its row (DR4.13).
    #[serde(default = "is_on")]
    pub avoids_overlaps: bool,
    /// Helpers (DR18): a note past `PAGE_SUGGESTION_WORDS` words offers to become a page (DR5.1.3).
    #[serde(default = "is_on")]
    pub suggests_page_for_long_notes: bool,
    /// Helpers: an untitled to-do list shows a title made from its tasks (DR5.13.3).
    #[serde(default = "is_on")]
    pub suggests_todo_title: bool,
    /// Helpers: a to-do list's title row has a bin that deletes its done tasks (DR5.13.4).
    #[serde(default = "is_on")]
    pub shows_done_tasks_bin: bool,
    /// One arrow key moves the selection this far (world units), [`MIN_NUDGE`]–[`MAX_NUDGE`].
    #[serde(default = "default_nudge_small")]
    pub nudge_small_px: f32,
    /// Shift + an arrow key moves the selection this far (world units), [`MIN_NUDGE`]–[`MAX_NUDGE`].
    #[serde(default = "default_nudge_big")]
    pub nudge_big_px: f32,
    /// Videos that play at once, [`MIN_PLAYING_VIDEOS`]–[`MAX_PLAYING_VIDEOS`]; the hovered one plays on top.
    #[serde(default = "default_max_playing_videos")]
    pub max_playing_videos: u32,
    /// When GIFs move.
    #[serde(default)]
    pub gif_playback: GifPlayback,
    /// Whether a clicked video plays its sound.
    #[serde(default)]
    pub video_sound: VideoSound,
    /// What the app does with big imported images.
    #[serde(default)]
    pub image_import: ImageImport,

    // -- Agent and MCP, Notifications, Language and region --
    /// The server for agents answers (Settings › Agent and MCP). Stopped, the socket stays but refuses every
    /// request, so fc-mcp never falls back to editing the open project's file behind the app.
    #[serde(default = "is_on")]
    pub is_agent_server_on: bool,
    /// Agents may change the project; off, they can only read.
    #[serde(default = "is_on")]
    pub agents_can_edit: bool,
    /// The app asks before an agent deletes items, a board, a link or trash entries.
    #[serde(default = "is_on")]
    pub asks_before_agent_deletes: bool,
    /// A labelled pointer shows where an agent just worked on the open board.
    #[serde(default = "is_on")]
    pub shows_agent_cursor: bool,
    /// Agents seen before, for "Last seen" in Settings › Agent and MCP. Not a `prefs_set` field: the app writes it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub known_agents: Vec<crate::remote::KnownAgent>,
    /// The collaboration server of someone who runs their own, in place of "Host on this computer" in the Share
    /// window (`docs/design/collab-server.md` §10). Hidden on purpose (owner, 2026-12-03): no Settings row and not a
    /// `prefs_set` field, so agents can't point the app at another server. `FRANKENCANVAS_SERVER` overrides it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collab_server: Option<String>,
    /// Reminders of the user's tasks, and tasks an agent assigns to them, show a notice.
    #[serde(default = "is_on")]
    pub notifies_task_reminders: bool,
    /// A notice when an agent ends a turn that changed something.
    #[serde(default = "is_on")]
    pub notifies_agent_finished: bool,
    /// A notice when an agent comments on a board.
    #[serde(default = "is_on")]
    pub notifies_comments: bool,
    /// A notice when a render of the Motion queue ends (MO23.5.1).
    #[serde(default = "is_on")]
    pub notifies_render_finished: bool,
    /// A short chime with every notice.
    #[serde(default)]
    pub plays_notification_sound: bool,
    /// Notices also go to the computer's notifications.
    #[serde(default = "is_on")]
    pub shows_desktop_notifications: bool,
    /// The interface language (`i18n`).
    #[serde(default)]
    pub language: Language,
    /// How dates read (`clock::date_label`).
    #[serde(default)]
    pub date_format: DateFormat,
    /// The first day of the calendar's weeks.
    #[serde(default)]
    pub week_start: WeekStart,
    /// How numbers read in tables and counts (`i18n::numbers`).
    #[serde(default)]
    pub number_format: NumberFormat,
    /// The currency of table columns that name none, as an ISO 4217 code (`EUR`). `None`: the one of the number
    /// format's region.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,

    // -- Draft: duplicating, drawing and presenting --
    /// Helpers: duplicating items offers to make them synced copies (DR4.6).
    #[serde(default = "is_on")]
    pub offers_synced_copy_on_duplicate: bool,
    /// Draw mode starts with the ink effect on (DR5.17.2).
    #[serde(default = "is_on")]
    pub draws_with_ink_effect: bool,
    /// Draw mode starts with the magnet on (DR5.17.5).
    #[serde(default = "is_on")]
    pub draws_with_magnet: bool,
    /// How a presentation moves between slides (DR13.3).
    #[serde(default)]
    pub slide_transition: SlideTransition,

    // -- Motion --
    /// How Motion shows times and what a bare typed number means (MO27.2).
    #[serde(default)]
    pub time_units: TimeUnits,
    /// Length of a composition the app makes from a frame (MO27.2), in milliseconds.
    #[serde(default = "default_composition_duration_ms")]
    pub default_composition_duration_ms: f32,
    /// Frames per second of a composition the app makes from a frame (MO27.2).
    #[serde(default = "default_composition_fps")]
    pub default_composition_fps: f32,
    /// A drag in the timeline sticks to the playhead, keys, layer ends and markers without Shift (MO27.2).
    // ponytail: off by default because MO5.6 and MO10.4 say Shift makes the thing stick.
    #[serde(default)]
    pub snaps_in_time: bool,

    // -- You, and the onboarding --
    /// Your colour among the person colours (`widgets::person_color`): your cursor's in a live session and the one
    /// the Join window starts with. 0 to [`crate::widgets::PERSON_COLOR_COUNT`] - 1.
    #[serde(default)]
    pub cursor_color: u8,
    /// The first-run onboarding was finished or skipped, so an empty projects folder doesn't show it again. Not a
    /// `prefs_set` field: the app writes it (Help › Welcome tour shows it again on demand).
    #[serde(default)]
    pub has_finished_onboarding: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            theme: ThemeMode::default(),
            shows_undo_redo: true,
            uses_24_hour_clock: true,
            disabled_shortcuts: BTreeSet::new(),
            new_board_shows_grid: true,
            new_board_start_zoom: None,
            recent_fonts: Vec::new(),
            // Each Settings track adds its fields under its own heading, so parallel work merges cleanly.
            // -- General, Appearance, About --
            opens_on_start: StartPlace::default(),
            restores_board_view: true,
            projects_folder: None,
            checks_for_updates: true,
            theme_follows_system: false,
            interface_scale: default_interface_scale(),
            reduce_motion: ReduceMotion::default(),

            // -- Keyboard shortcuts --
            shortcut_set: ShortcutSet::default(),
            keyboard_layout: KeyboardLayout::default(),
            double_press_ms: default_double_press_ms(),
            custom_shortcuts: BTreeMap::new(),
            shortcuts_off: BTreeSet::new(),
            shortcuts: Vec::new(),
            shortcut_set_name: default_shortcut_set_name(),
            saved_shortcut_sets: BTreeMap::new(),
            shortcut_sets: Vec::new(),
            shortcut_warnings: Vec::new(),

            // -- Canvas, Media, Storage --
            shows_minimap: true,
            new_board_snaps_to_grid: true,
            snaps_to_items: true,
            snaps_to_pixels: false,
            shows_pixel_grid: true,
            shows_rulers: false,
            shows_pixel_preview: false,
            shows_design_outlines: false,
            highlights_design_layers: true,
            opens_context_menu_on_ctrl_click: false,
            double_click_adds_note: true,
            keeps_tool_after_use: false,
            avoids_overlaps: true,
            suggests_page_for_long_notes: true,
            suggests_todo_title: true,
            shows_done_tasks_bin: true,
            nudge_small_px: default_nudge_small(),
            nudge_big_px: default_nudge_big(),
            max_playing_videos: default_max_playing_videos(),
            gif_playback: GifPlayback::default(),
            video_sound: VideoSound::default(),
            image_import: ImageImport::default(),

            // -- Agent and MCP, Notifications, Language and region --
            is_agent_server_on: true,
            agents_can_edit: true,
            asks_before_agent_deletes: true,
            shows_agent_cursor: true,
            known_agents: Vec::new(),
            collab_server: None,
            notifies_task_reminders: true,
            notifies_agent_finished: true,
            notifies_comments: true,
            notifies_render_finished: true,
            plays_notification_sound: false,
            shows_desktop_notifications: true,
            language: Language::default(),
            date_format: DateFormat::default(),
            week_start: WeekStart::default(),
            number_format: NumberFormat::default(),
            currency: None,

            // -- Draft: duplicating, drawing and presenting --
            offers_synced_copy_on_duplicate: true,
            draws_with_ink_effect: true,
            draws_with_magnet: true,
            slide_transition: SlideTransition::default(),

            // -- Motion --
            time_units: TimeUnits::default(),
            default_composition_duration_ms: default_composition_duration_ms(),
            default_composition_fps: default_composition_fps(),
            snaps_in_time: false,

            // -- You, and the onboarding --
            cursor_color: 0,
            has_finished_onboarding: false,
        }
    }
}

fn is_on() -> bool {
    true
}

fn default_interface_scale() -> f32 {
    1.0
}

/// After Effects' own gap for UU and SS.
pub const DEFAULT_DOUBLE_PRESS_MS: u32 = 400;
/// The range `double_press_ms` may take.
pub const DOUBLE_PRESS_MS_RANGE: std::ops::RangeInclusive<u32> = 150..=1000;

fn default_double_press_ms() -> u32 {
    DEFAULT_DOUBLE_PRESS_MS
}

/// Three capital ASCII letters: how ISO 4217 writes a currency (`EUR`, `COP`).
pub(crate) fn is_currency_code(code: &str) -> bool {
    code.len() == CURRENCY_CODE_LETTERS && code.bytes().all(|byte| byte.is_ascii_uppercase())
}

const CURRENCY_CODE_LETTERS: usize = 3;

fn default_shortcut_set_name() -> String {
    crate::shortcuts::user_set::DEFAULT_CUSTOM_SET_NAME.to_owned()
}

fn default_composition_duration_ms() -> f32 {
    fc_core::motion::composition::DEFAULT_DURATION_MS
}

fn default_composition_fps() -> f32 {
    fc_core::motion::composition::DEFAULT_FPS
}

/// A projects folder Settings may switch to: an absolute path to a folder that exists.
fn check_projects_folder(folder: &Path) -> Result<(), String> {
    if !folder.is_absolute() {
        return Err(format!("projects_folder must be an absolute path, not {}", folder.display()));
    }
    if !folder.is_dir() {
        return Err(format!("projects_folder {} is not a folder", folder.display()));
    }
    Ok(())
}

/// Set when a preference changed, so the next [`apply_to_context`] applies the scale and reduced motion.
static CONTEXT_IS_STALE: AtomicBool = AtomicBool::new(true);
/// A copy of `theme_follows_system`, read every frame without taking the preferences' lock.
static FOLLOWS_SYSTEM_THEME: AtomicBool = AtomicBool::new(false);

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
        FOLLOWS_SYSTEM_THEME.store(prefs.theme_follows_system, Ordering::Relaxed);
        mirror_region_preferences(&prefs);
        prefs.clone()
    };
    CONTEXT_IS_STALE.store(true, Ordering::Relaxed);
    save_in_background(saved);
}

/// Hands the interface language, the number format and the default currency to `i18n`, which reads them without
/// taking the preferences' lock every frame.
fn mirror_region_preferences(prefs: &Prefs) {
    crate::i18n::set_saved_language(prefs.language);
    crate::i18n::numbers::set_saved_format(prefs.number_format);
    crate::i18n::numbers::set_saved_currency(prefs.currency.as_deref());
}

/// The helpers of Settings › Canvas › Helpers (DR18): small suggestions the board makes while you work. Cards read
/// them once per frame (`CardPaint::helpers`), so a switch costs no lock per card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Helpers {
    /// A long note offers to become a page (format bar, item menu).
    pub suggests_page_for_long_notes: bool,
    /// An untitled to-do list shows a title made from its tasks.
    pub suggests_todo_title: bool,
    /// A to-do list's title row has a bin for its done tasks.
    pub shows_done_tasks_bin: bool,
}

impl Default for Helpers {
    fn default() -> Self {
        Helpers::of(&Prefs::default())
    }
}

impl Helpers {
    pub fn of(prefs: &Prefs) -> Self {
        Helpers {
            suggests_page_for_long_notes: prefs.suggests_page_for_long_notes,
            suggests_todo_title: prefs.suggests_todo_title,
            shows_done_tasks_bin: prefs.shows_done_tasks_bin,
        }
    }
}

/// The helpers in use, without copying the rest of the preferences.
pub fn helpers() -> Helpers {
    current().lock().map_or_else(|_| Helpers::default(), |prefs| Helpers::of(&prefs))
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

/// Reads the preferences in use without copying them: for the code that asks one small thing every frame (a key
/// held, the time units), where [`get`]'s copy of every map would cost more than the question.
pub fn with<R>(read: impl FnOnce(&Prefs) -> R) -> R {
    match current().lock() {
        Ok(prefs) => read(&prefs),
        Err(_) => read(&Prefs::default()),
    }
}

/// How Motion shows times now (MO27.2).
pub fn time_units() -> TimeUnits {
    with(|prefs| prefs.time_units)
}

/// Whether a drag in Motion's timeline sticks to targets when the footer's magnet wasn't touched this session.
pub fn snaps_in_time() -> bool {
    with(|prefs| prefs.snaps_in_time)
}

/// The length (ms) and fps a composition made from a frame gets (MO27.2).
pub fn new_composition_defaults() -> (f32, f32) {
    with(|prefs| (prefs.default_composition_duration_ms, prefs.default_composition_fps))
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
    let is_default = !prefs.new_board_shows_grid && !prefs.new_board_snaps_to_grid;
    if is_default && prefs.new_board_start_zoom.is_none() {
        return None;
    }
    Some(fc_core::board_settings::BoardUpdate {
        board,
        grid_shown: prefs.new_board_shows_grid.then_some(true),
        snaps_to_grid: prefs.new_board_snaps_to_grid.then_some(true),
        start_zoom: prefs.new_board_start_zoom.map(Some),
        ..Default::default()
    })
}

/// Applies a `prefs_set` (the Settings window and MCP live mode) and answers the preferences now in use. A refused
/// value changes nothing.
pub fn apply_set(set: &fc_core::remote::PrefsSet) -> Result<Prefs, String> {
    check(set)?;
    update(|prefs| patch(prefs, set));
    let mut answer = get();
    if set.lists_shortcuts == Some(true) {
        answer.shortcuts = crate::shortcuts::user_set::listing(&answer);
    }
    answer.shortcut_sets = crate::shortcuts::user_set::set_names(&answer);
    answer.shortcut_warnings = crate::shortcuts::user_set::warnings(&answer);
    Ok(answer)
}

/// Refuses values out of range, with a message for the user or the agent.
pub(crate) fn check(set: &fc_core::remote::PrefsSet) -> Result<(), String> {
    if let Some(Some(zoom)) = set.new_board_start_zoom
        && !(MIN_START_ZOOM..=MAX_START_ZOOM).contains(&zoom)
    {
        return Err(format!("new_board_start_zoom must be {MIN_START_ZOOM}–{MAX_START_ZOOM}"));
    }
    // Each Settings track adds its checks under its own heading, so parallel work merges cleanly.
    // -- General, Appearance, About --
    if let Some(scale) = set.interface_scale
        && !(MIN_INTERFACE_SCALE..=MAX_INTERFACE_SCALE).contains(&scale)
    {
        return Err(format!("interface_scale must be {MIN_INTERFACE_SCALE}–{MAX_INTERFACE_SCALE}"));
    }
    if let Some(Some(folder)) = &set.projects_folder {
        check_projects_folder(Path::new(folder))?;
    }

    // -- Keyboard shortcuts --
    crate::shortcuts::user_set::check(&get(), set)?;
    if let Some(ms) = set.double_press_ms
        && !DOUBLE_PRESS_MS_RANGE.contains(&ms)
    {
        return Err(format!(
            "double_press_ms must be {}–{}",
            DOUBLE_PRESS_MS_RANGE.start(),
            DOUBLE_PRESS_MS_RANGE.end()
        ));
    }

    // -- Canvas, Media, Storage --
    for (name, step) in [("nudge_small_px", set.nudge_small_px), ("nudge_big_px", set.nudge_big_px)] {
        if let Some(step) = step
            && !(MIN_NUDGE..=MAX_NUDGE).contains(&step)
        {
            return Err(format!("{name} must be {MIN_NUDGE}–{MAX_NUDGE}"));
        }
    }
    if let Some(count) = set.max_playing_videos
        && !(MIN_PLAYING_VIDEOS..=MAX_PLAYING_VIDEOS).contains(&count)
    {
        return Err(format!("max_playing_videos must be {MIN_PLAYING_VIDEOS}–{MAX_PLAYING_VIDEOS}"));
    }

    // -- Motion --
    if let Some(duration_ms) = set.default_composition_duration_ms
        && !(MIN_DEFAULT_DURATION_MS..=fc_core::motion::composition::MAX_DURATION_MS).contains(&duration_ms)
    {
        let max_ms = fc_core::motion::composition::MAX_DURATION_MS;
        return Err(format!("default_composition_duration_ms must be {MIN_DEFAULT_DURATION_MS}–{max_ms}"));
    }
    if let Some(fps) = set.default_composition_fps
        && !(fc_core::motion::composition::MIN_FPS..=fc_core::motion::composition::MAX_FPS).contains(&fps)
    {
        let (min, max) = (fc_core::motion::composition::MIN_FPS, fc_core::motion::composition::MAX_FPS);
        return Err(format!("default_composition_fps must be {min}–{max}"));
    }

    // -- You, and the onboarding --
    if let Some(color) = set.cursor_color
        && usize::from(color) >= crate::widgets::PERSON_COLOR_COUNT
    {
        let last = crate::widgets::PERSON_COLOR_COUNT - 1;
        return Err(format!("cursor_color must be 0–{last}, one of the person colours"));
    }

    // -- Agent and MCP, Notifications, Language and region --
    // Nearly every field is a switch or a closed list (serde refuses unknown names), so nothing is out of range. Who
    // may set the agent access fields is checked where agents' requests arrive (`remote.rs`), not here: the
    // Settings rows set them through this same path.
    if let Some(Some(code)) = &set.currency
        && !is_currency_code(code)
    {
        return Err(format!("currency must be a three-letter ISO 4217 code such as EUR or COP, not {code:?}"));
    }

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
    // Each Settings track adds its fields under its own heading, so parallel work merges cleanly.
    // -- General, Appearance, About --
    fc_core::patch::set(&mut prefs.opens_on_start, &set.opens_on_start);
    fc_core::patch::set(&mut prefs.restores_board_view, &set.restores_board_view);
    fc_core::patch::set(&mut prefs.checks_for_updates, &set.checks_for_updates);
    fc_core::patch::set(&mut prefs.theme_follows_system, &set.theme_follows_system);
    fc_core::patch::set(&mut prefs.interface_scale, &set.interface_scale);
    fc_core::patch::set(&mut prefs.reduce_motion, &set.reduce_motion);
    if let Some(folder) = &set.projects_folder {
        prefs.projects_folder = folder.clone();
    }

    // -- Keyboard shortcuts --
    crate::shortcuts::user_set::patch(prefs, set);
    fc_core::patch::set(&mut prefs.keyboard_layout, &set.keyboard_layout);
    fc_core::patch::set(&mut prefs.double_press_ms, &set.double_press_ms);

    // -- Canvas, Media, Storage --
    fc_core::patch::set(&mut prefs.shows_minimap, &set.shows_minimap);
    fc_core::patch::set(&mut prefs.new_board_snaps_to_grid, &set.new_board_snaps_to_grid);
    fc_core::patch::set(&mut prefs.snaps_to_items, &set.snaps_to_items);
    fc_core::patch::set(&mut prefs.snaps_to_pixels, &set.snaps_to_pixels);
    fc_core::patch::set(&mut prefs.shows_pixel_grid, &set.shows_pixel_grid);
    fc_core::patch::set(&mut prefs.shows_rulers, &set.shows_rulers);
    fc_core::patch::set(&mut prefs.shows_pixel_preview, &set.shows_pixel_preview);
    fc_core::patch::set(&mut prefs.shows_design_outlines, &set.shows_design_outlines);
    fc_core::patch::set(&mut prefs.highlights_design_layers, &set.highlights_design_layers);
    fc_core::patch::set(&mut prefs.opens_context_menu_on_ctrl_click, &set.opens_context_menu_on_ctrl_click);
    fc_core::patch::set(&mut prefs.double_click_adds_note, &set.double_click_adds_note);
    fc_core::patch::set(&mut prefs.keeps_tool_after_use, &set.keeps_tool_after_use);
    fc_core::patch::set(&mut prefs.avoids_overlaps, &set.avoids_overlaps);
    fc_core::patch::set(&mut prefs.suggests_page_for_long_notes, &set.suggests_page_for_long_notes);
    fc_core::patch::set(&mut prefs.suggests_todo_title, &set.suggests_todo_title);
    fc_core::patch::set(&mut prefs.shows_done_tasks_bin, &set.shows_done_tasks_bin);
    fc_core::patch::set(&mut prefs.nudge_small_px, &set.nudge_small_px);
    fc_core::patch::set(&mut prefs.nudge_big_px, &set.nudge_big_px);
    fc_core::patch::set(&mut prefs.max_playing_videos, &set.max_playing_videos);
    fc_core::patch::set(&mut prefs.gif_playback, &set.gif_playback);
    fc_core::patch::set(&mut prefs.video_sound, &set.video_sound);
    fc_core::patch::set(&mut prefs.image_import, &set.image_import);

    // -- Agent and MCP, Notifications, Language and region --
    fc_core::patch::set(&mut prefs.is_agent_server_on, &set.is_agent_server_on);
    fc_core::patch::set(&mut prefs.agents_can_edit, &set.agents_can_edit);
    fc_core::patch::set(&mut prefs.asks_before_agent_deletes, &set.asks_before_agent_deletes);
    fc_core::patch::set(&mut prefs.shows_agent_cursor, &set.shows_agent_cursor);
    fc_core::patch::set(&mut prefs.notifies_task_reminders, &set.notifies_task_reminders);
    fc_core::patch::set(&mut prefs.notifies_agent_finished, &set.notifies_agent_finished);
    fc_core::patch::set(&mut prefs.notifies_comments, &set.notifies_comments);
    fc_core::patch::set(&mut prefs.notifies_render_finished, &set.notifies_render_finished);
    fc_core::patch::set(&mut prefs.plays_notification_sound, &set.plays_notification_sound);
    fc_core::patch::set(&mut prefs.shows_desktop_notifications, &set.shows_desktop_notifications);
    fc_core::patch::set(&mut prefs.language, &set.language);
    fc_core::patch::set(&mut prefs.date_format, &set.date_format);
    fc_core::patch::set(&mut prefs.week_start, &set.week_start);
    fc_core::patch::set(&mut prefs.number_format, &set.number_format);
    if let Some(currency) = &set.currency {
        prefs.currency = currency.clone();
    }

    // -- Draft: duplicating, drawing and presenting --
    fc_core::patch::set(&mut prefs.offers_synced_copy_on_duplicate, &set.offers_synced_copy_on_duplicate);
    fc_core::patch::set(&mut prefs.draws_with_ink_effect, &set.draws_with_ink_effect);
    fc_core::patch::set(&mut prefs.draws_with_magnet, &set.draws_with_magnet);
    fc_core::patch::set(&mut prefs.slide_transition, &set.slide_transition);

    // -- Motion --
    fc_core::patch::set(&mut prefs.time_units, &set.time_units);
    fc_core::patch::set(&mut prefs.default_composition_duration_ms, &set.default_composition_duration_ms);
    fc_core::patch::set(&mut prefs.default_composition_fps, &set.default_composition_fps);
    fc_core::patch::set(&mut prefs.snaps_in_time, &set.snaps_in_time);

    // -- You, and the onboarding --
    fc_core::patch::set(&mut prefs.cursor_color, &set.cursor_color);
}

/// Shortest composition Settings › Motion accepts as the default: under a tenth of a second, a render is a still.
const MIN_DEFAULT_DURATION_MS: f32 = 100.0;

/// The start zooms a board accepts (`board_update`'s range).
const MIN_START_ZOOM: f32 = 0.05;
const MAX_START_ZOOM: f32 = 8.0;

// The preferences of Settings › Canvas, Media and Storage: their types, ranges and defaults.
pub use fc_core::remote::{GifPlayback, ImageImport, VideoSound};
/// Nudge steps the Canvas section accepts (world units). Figma's are 1 and 10.
pub const MIN_NUDGE: f32 = 0.1;
pub const MAX_NUDGE: f32 = 1_000.0;
/// Videos that may play at once (Settings › Media). Each is an ffmpeg process and a texture upload per frame.
// ponytail: 12 is my ceiling for a laptop with 1080p sources; the pen's slider shows 6 a bit past its middle.
pub const MIN_PLAYING_VIDEOS: u32 = 1;
pub const MAX_PLAYING_VIDEOS: u32 = 12;

fn default_nudge_small() -> f32 {
    1.0
}

fn default_nudge_big() -> f32 {
    10.0
}

fn default_max_playing_videos() -> u32 {
    6
}

/// Reads the saved preferences and the environment, and applies them to `ctx`. Call once, after `theme::apply`.
pub fn apply_at_startup(ctx: &egui::Context) {
    let saved = prefs_path().map(|path| load(&path)).unwrap_or_default();
    let forced = std::env::var(THEME_ENV).ok();
    theme::set_mode(ctx, startup_theme(forced.as_deref(), &saved));
    FOLLOWS_SYSTEM_THEME.store(saved.theme_follows_system && forced.is_none(), Ordering::Relaxed);
    mirror_region_preferences(&saved);
    if let Ok(mut prefs) = current().lock() {
        *prefs = saved;
    }
    CONTEXT_IS_STALE.store(true, Ordering::Relaxed);
    apply_to_context(ctx);
}

/// Applies the preferences that live in the egui context: the interface scale and reduced motion after a change,
/// and, while the theme follows the computer, the computer's theme. Call once per frame; it costs two atomic reads
/// when nothing changed.
pub fn apply_to_context(ctx: &egui::Context) {
    if FOLLOWS_SYSTEM_THEME.load(Ordering::Relaxed)
        && let Some(system) = ctx.input(|input| input.raw.system_theme)
    {
        let mode = match system {
            egui::Theme::Light => ThemeMode::Light,
            egui::Theme::Dark => ThemeMode::Dark,
        };
        show_theme(ctx, mode);
    }
    if !CONTEXT_IS_STALE.swap(false, Ordering::Relaxed) {
        return;
    }
    let prefs = get();
    if (ctx.zoom_factor() - prefs.interface_scale).abs() > f32::EPSILON {
        ctx.set_zoom_factor(prefs.interface_scale);
    }
    let reduced = std::env::var(REDUCED_MOTION_ENV).ok();
    let wants_reduced_motion = is_motion_reduced(prefs.reduce_motion, reduced.as_deref());
    if theme::prefers_reduced_motion(ctx) != wants_reduced_motion {
        theme::set_reduced_motion(ctx, wants_reduced_motion);
    }
}

/// Whether the interface stops animating, for the user's choice and the environment's request.
// ponytail: "the system" is `FRANKENCANVAS_REDUCED_MOTION` only (egui has no OS query); read the OS setting
// (Windows' animation effects, macOS' reduce motion, GNOME's enable-animations) when a platform crate is added.
fn is_motion_reduced(choice: ReduceMotion, environment: Option<&str>) -> bool {
    match choice {
        ReduceMotion::On => true,
        ReduceMotion::Off => false,
        ReduceMotion::FollowSystem => is_reduced_motion_requested(environment),
    }
}

/// The projects folder saved in Settings, for `main` to open when no folder is passed on the command line. `None`
/// when there is none or it is gone (the default folder then opens).
pub fn saved_projects_folder() -> Option<PathBuf> {
    let saved = load(&prefs_path()?);
    let folder = PathBuf::from(saved.projects_folder?);
    folder.is_dir().then_some(folder)
}

/// Switches between light and dark (the moon/sun button, the app menu's theme entry) and saves the choice.
pub fn toggle_theme(ctx: &egui::Context) {
    let next = match theme::mode() {
        ThemeMode::Light => ThemeMode::Dark,
        ThemeMode::Dark => ThemeMode::Light,
    };
    set_theme(ctx, next);
}

/// Shows `mode` from the next frame on and saves it as the user's preference; the theme stops following the
/// computer. Asking for the mode already shown (and already chosen) does nothing, so an agent repeating `view_set`
/// with the same theme writes no file.
pub fn set_theme(ctx: &egui::Context, mode: ThemeMode) {
    let follows_system = FOLLOWS_SYSTEM_THEME.load(Ordering::Relaxed);
    if theme::mode() == mode && !follows_system {
        return;
    }
    theme::set_mode(ctx, mode);
    ctx.request_repaint();
    update(|prefs| {
        prefs.theme = mode;
        prefs.theme_follows_system = false;
    });
}

/// Shows `mode` while the theme follows the computer. Saves only when it changes.
fn show_theme(ctx: &egui::Context, mode: ThemeMode) {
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
        // Windows has no `HOME` unless a shell sets one; `USERPROFILE` is the same folder there.
        _ => PathBuf::from(home_dir()?).join(".config"),
    };
    Some(config.join("frankencanvas").join(FILE_NAME))
}

fn home_dir() -> Option<std::ffi::OsString> {
    let home = std::env::var_os("HOME").filter(|home| !home.is_empty());
    home.or_else(|| std::env::var_os("USERPROFILE").filter(|home| !home.is_empty()))
}

/// The preferences in `path`; the defaults when the file is missing or isn't valid JSON. An older file's
/// shortcuts turned off by their keys move to their ids.
pub(crate) fn load(path: &Path) -> Prefs {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Prefs::default();
    };
    let mut prefs: Prefs = serde_json::from_str(&text).unwrap_or_default();
    crate::shortcuts::user_set::migrate_legacy(&mut prefs);
    prefs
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
    fn reduce_motion_follows_the_environment_only_when_it_follows_the_system() {
        assert!(is_motion_reduced(ReduceMotion::On, None));
        assert!(!is_motion_reduced(ReduceMotion::Off, Some("1")));
        assert!(is_motion_reduced(ReduceMotion::FollowSystem, Some("1")));
        assert!(!is_motion_reduced(ReduceMotion::FollowSystem, None));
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

#[cfg(test)]
#[path = "prefs_region_tests.rs"]
mod region_tests;
