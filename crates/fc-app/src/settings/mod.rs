//! The Settings window (pen `50 · Settings`, `x4w1M`; doc `docs/design/settings-account-collab.md` part 1).
//!
//! A modal over a dimmed board, opened with `Ctrl+,`, the app menu's "Settings…" or the canvas menu's
//! "Preferences…". A list of sections on the left, grouped App · Connections · Help (plus Account at the top); the
//! open section scrolls on the right. Every change applies at once: there is no Save button.
//!
//! Each section is one file with a `show(app, ui)`. The rows are preferences (`prefs.rs`), so MCP parity is
//! `prefs_set` (live), which runs the same [`crate::prefs::apply_set`] the rows call. Actions that are not
//! preferences (empty the trash, clear the cache) go through their own Command or are UI-only, as each section's
//! module doc says.

mod about;
mod account;
mod agent;
mod appearance;
mod canvas;
mod general;
mod keyboard;
mod media;
mod notifications;
mod region;
pub(crate) mod rows;
mod storage;
#[cfg(test)]
pub(crate) mod tests;

use crate::app::FrankApp;
use crate::icons::Icon;
use crate::shortcuts::{Binding, Keys, Scope};
use crate::theme;
use crate::widgets;
use eframe::egui::{self, Id, Key, KeyboardShortcut, Modifiers, Ui, vec2};

/// The window's size (pen: 880 × 620).
const WINDOW_WIDTH: f32 = 880.0;
const WINDOW_HEIGHT: f32 = 620.0;
/// The section list on the left (pen: 216 px).
const NAV_WIDTH: f32 = 216.0;

/// `Ctrl+,` opens Settings, from anywhere but a text field.
pub const BINDINGS: &[Binding] = &[Binding {
    keys: Keys::Consume(&[KeyboardShortcut::new(Modifiers::COMMAND, Key::Comma)]),
    scope: Scope::App,
    run: open,
}];

/// One page of the window, in the order of the list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Section {
    Account,
    #[default]
    General,
    Appearance,
    Canvas,
    Media,
    Keyboard,
    Notifications,
    Region,
    Agent,
    Storage,
    About,
}

impl Section {
    pub fn label(self) -> &'static str {
        match self {
            Section::Account => "Account",
            Section::General => "General",
            Section::Appearance => "Appearance",
            Section::Canvas => "Canvas",
            Section::Media => "Media",
            Section::Keyboard => "Keyboard shortcuts",
            Section::Notifications => "Notifications",
            Section::Region => "Language and region",
            Section::Agent => "Agent and MCP",
            Section::Storage => "Storage",
            Section::About => "About",
        }
    }

    // ponytail: icons picked from the ones the app has; match them to the pen's nav icons.
    pub fn icon(self) -> Icon {
        match self {
            Section::Account => Icon::User,
            Section::General => Icon::GearSix,
            Section::Appearance => Icon::CircleHalf,
            Section::Canvas => Icon::SquaresFour,
            Section::Media => Icon::Image,
            Section::Keyboard => Icon::Keyboard,
            Section::Notifications => Icon::Bell,
            Section::Region => Icon::Globe,
            Section::Agent => Icon::PlugsConnected,
            Section::Storage => Icon::Tray,
            Section::About => Icon::Info,
        }
    }
}

/// The list on the left: a group title (empty for the Account group's own header) and its sections.
const GROUPS: &[(&str, &[Section])] = &[
    ("Account", &[Section::Account]),
    (
        "App",
        &[
            Section::General,
            Section::Appearance,
            Section::Canvas,
            Section::Media,
            Section::Keyboard,
            Section::Notifications,
            Section::Region,
        ],
    ),
    ("Connections", &[Section::Agent, Section::Storage]),
    ("Help", &[Section::About]),
];

/// Whether the window is open and what it shows. UI state only: nothing here is saved or shared.
#[derive(Default)]
pub struct SettingsState {
    pub is_open: bool,
    pub section: Section,
    /// The Keyboard shortcuts section's state (search, the row being recorded).
    #[expect(dead_code, reason = "the shortcuts section's search and recording are being built")]
    pub keyboard: keyboard::KeyboardState,
}

/// Opens the window on the section it showed last.
pub fn open(app: &mut FrankApp) {
    app.settings.is_open = true;
}

/// Opens the window on `section` (the app menu's "Keyboard shortcuts…", the account menu).
#[cfg_attr(not(test), expect(dead_code, reason = "the app menu's entries into a section call it; being built"))]
pub fn open_at(app: &mut FrankApp, section: Section) {
    app.settings.is_open = true;
    app.settings.section = section;
}

pub fn is_open(app: &FrankApp) -> bool {
    app.settings.is_open
}

/// Draws the window while it is open. Esc and a click on the dimmed board close it.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    if !app.settings.is_open {
        return;
    }
    let modal = egui::Modal::new(Id::unique("fc-settings"))
        .frame(widgets::modal_frame().inner_margin(egui::Margin::ZERO))
        .backdrop_color(theme::overlay_scrim())
        .show(ctx, |ui| {
            ui.set_width(WINDOW_WIDTH);
            ui.set_height(WINDOW_HEIGHT);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                nav(app, ui);
                content(app, ui);
            });
        });
    if modal.should_close() {
        app.settings.is_open = false;
    }
}

fn nav(app: &mut FrankApp, ui: &mut Ui) {
    ui.allocate_ui(vec2(NAV_WIDTH, WINDOW_HEIGHT), |ui| {
        ui.set_width(NAV_WIDTH);
        ui.vertical(|ui| {
            ui.add_space(16.0);
            for (group, sections) in GROUPS {
                rows::group_header(ui, group);
                for &section in *sections {
                    let is_selected = app.settings.section == section;
                    if rows::nav_item(ui, section.icon(), section.label(), is_selected).clicked() {
                        app.settings.section = section;
                    }
                }
            }
        });
    });
}

fn content(app: &mut FrankApp, ui: &mut Ui) {
    let width = WINDOW_WIDTH - NAV_WIDTH;
    ui.allocate_ui(vec2(width, WINDOW_HEIGHT), |ui| {
        ui.set_width(width);
        egui::ScrollArea::vertical().id_salt("fc-settings-content").auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::new().inner_margin(egui::Margin::symmetric(32, 24)).show(ui, |ui| {
                rows::page_title(ui, app.settings.section.label());
                match app.settings.section {
                    Section::Account => account::show(app, ui),
                    Section::General => general::show(app, ui),
                    Section::Appearance => appearance::show(app, ui),
                    Section::Canvas => canvas::show(app, ui),
                    Section::Media => media::show(app, ui),
                    Section::Keyboard => keyboard::show(app, ui),
                    Section::Notifications => notifications::show(app, ui),
                    Section::Region => region::show(app, ui),
                    Section::Agent => agent::show(app, ui),
                    Section::Storage => storage::show(app, ui),
                    Section::About => about::show(app, ui),
                }
            });
        });
    });
}

/// The canvas rows of the app menu's Preferences › submenu, which the top bar's app menu shows.
#[expect(dead_code, reason = "the app menu's Preferences submenu calls it; being built")]
pub(crate) fn preferences_menu_canvas_rows(app: &mut FrankApp, ui: &mut Ui) {
    canvas::preferences_menu_rows(app, ui);
}

/// Applies a preference change from a row; a refusal shows in the status line.
pub(crate) fn apply(app: &mut FrankApp, set: &fc_core::remote::PrefsSet) {
    if *set == fc_core::remote::PrefsSet::default() {
        return;
    }
    if let Err(message) = crate::prefs::apply_set(set) {
        app.status = message;
    }
}
