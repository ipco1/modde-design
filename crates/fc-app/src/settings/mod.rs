//! The Settings window (pen `50 · Settings`, `x4w1M`; doc `docs/design/settings-account-collab.md` part 1).
//!
//! A modal over a dimmed board (S-01), opened with `Ctrl+,` or the app menu's "Settings…" (also under
//! Preferences ›). A 48 px header with the title and Close; under it the list of sections on the left, grouped
//! Account · App · Connections · Help, and the open section scrolling on the right. Every change applies at once:
//! there is no Save button.
//!
//! Each section is one file with a `show(app, ui)`. The rows are preferences (`prefs.rs`), so MCP parity is
//! `prefs_set` (live), which runs the same [`crate::prefs::apply_set`] the rows call. Actions that are not
//! preferences (empty the trash, clear the cache) go through their own Command or are UI-only, as each section's
//! module doc says.

mod about;
mod account;
pub(crate) mod agent;
pub(crate) mod appearance;
mod canvas;
mod general;
mod keyboard;
mod media;
mod motion;
mod notifications;
mod region;
pub(crate) mod rows;
#[cfg(test)]
mod shell_tests;
mod storage;
#[cfg(test)]
mod app_tests;
#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod i18n_coverage_tests;
pub(crate) mod updates;

pub(crate) use agent::mcp_config;
#[cfg(test)]
pub(crate) use agent::mcp_config_for;

use crate::app::FrankApp;
use crate::icons::Icon;
use crate::shortcuts::{Binding, Keys, Scope};
use crate::theme;
use crate::widgets::{self, IconButtonSize};
use eframe::egui::{self, Id, Key, KeyboardShortcut, Modifiers, Rect, Sense, Ui, pos2, vec2};

/// The window's size (pen: 880 × 620).
const WINDOW_WIDTH: f32 = 880.0;
const WINDOW_HEIGHT: f32 = 620.0;
/// The header with the title and Close (pen: 48 px, 20 px left padding, the close button 8 px from the right).
const HEADER_HEIGHT: f32 = 48.0;
const HEADER_PADDING_LEFT: f32 = 20.0;
const HEADER_PADDING_RIGHT: f32 = 8.0;
const CLOSE_BUTTON_SIZE: f32 = 32.0;
/// The section list on the left (pen: 216 px, 8 px above the first group).
const NAV_WIDTH: f32 = 216.0;
const NAV_PADDING_TOP: f32 = 8.0;
/// From the window's bottom edge to the bottom of its lowest toast (pen `LCZli`: a 40 px toast at y 560 of 620).
const TOAST_BOTTOM_INSET: f32 = 20.0;
/// The open section's padding (pen: 8 top, 32 sides, 24 bottom).
const CONTENT_MARGIN: egui::Margin = egui::Margin { left: 32, right: 32, top: 8, bottom: 24 };

/// The app's name where people read it (code names stay Frankencanvas until the rename).
pub const APP_NAME: &str = "Modde";
/// The repository: help, releases, the licence and new issues live there.
pub const REPOSITORY: &str = "https://github.com/ipco1/kiroween1";
/// Help and documentation: the repository's README.
pub const HELP_PAGE: &str = "https://github.com/ipco1/kiroween1#readme";

/// `Ctrl+,` opens Settings, from anywhere but a text field.
pub const BINDINGS: &[Binding] = &[Binding {
    id: "app.settings",
    name: "Settings",
    group: crate::shortcuts::Group::App,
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
    Motion,
    Keyboard,
    Notifications,
    Region,
    Agent,
    Storage,
    About,
}

impl Section {
    /// The name in the list. Account reads "Sign in" while nobody is signed in (always, until there is a server).
    pub fn label(self) -> &'static str {
        match self {
            Section::Account => "Sign in",
            Section::General => "General",
            Section::Appearance => "Appearance",
            Section::Canvas => "Canvas",
            Section::Media => "Media",
            Section::Motion => "Motion",
            Section::Keyboard => "Keyboard shortcuts",
            Section::Notifications => "Notifications",
            Section::Region => "Language and region",
            Section::Agent => "Agent and MCP",
            Section::Storage => "Storage",
            Section::About => "About",
        }
    }

    /// The list's icons, as the pen's `Settings/NavItem` instances use them.
    pub fn icon(self) -> Icon {
        match self {
            Section::Account => Icon::UserCircle,
            Section::General => Icon::Gear,
            Section::Appearance => Icon::Sun,
            Section::Canvas => Icon::DotsNine,
            Section::Media => Icon::VideoCamera,
            Section::Motion => Icon::FilmSlate,
            Section::Keyboard => Icon::Keyboard,
            Section::Notifications => Icon::BellRinging,
            Section::Region => Icon::Translate,
            Section::Agent => Icon::Robot,
            Section::Storage => Icon::HardDrives,
            Section::About => Icon::Info,
        }
    }
}

/// The list on the left: a group title and its sections.
const GROUPS: &[(&str, &[Section])] = &[
    ("Account", &[Section::Account]),
    (
        "App",
        &[
            Section::General,
            Section::Appearance,
            Section::Canvas,
            Section::Media,
            Section::Motion,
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
    pub keyboard: keyboard::KeyboardState,
    /// The last update check (General and About show it).
    pub updates: updates::UpdatesState,
    /// Where the window was drawn this frame, while it is open: its toasts and questions sit over it.
    pub window_rect: Option<Rect>,
    /// General › Projects folder › Change… was clicked: the picker opens after the frame ([`after_frame`]).
    pub wants_projects_folder: bool,
}

/// Opens the window on the section it showed last.
pub fn open(app: &mut FrankApp) {
    app.settings.is_open = true;
}

/// Opens the window on `section` (the app menu's "Keyboard shortcuts…", Help › About).
pub fn open_at(app: &mut FrankApp, section: Section) {
    app.settings.is_open = true;
    app.settings.section = section;
}

pub fn is_open(app: &FrankApp) -> bool {
    app.settings.is_open
}

/// Work that runs whether or not the window is open: the update check. Call once per frame.
pub fn poll(app: &mut FrankApp, ctx: &egui::Context) {
    updates::poll(&mut app.settings.updates, ctx);
}

/// Draws the window while it is open. Esc, Close and a click on the dimmed board close it.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    app.settings.window_rect = None;
    if !app.settings.is_open {
        return;
    }
    let mut is_closing = false;
    let modal = egui::Modal::new(Id::unique("fc-settings"))
        .frame(widgets::modal_frame().inner_margin(egui::Margin::ZERO))
        .backdrop_color(theme::overlay_scrim())
        .show(ctx, |ui| {
            ui.set_width(WINDOW_WIDTH);
            ui.set_height(WINDOW_HEIGHT);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let header_rect = header(ui);
            rows::divider(ui);
            ui.horizontal_top(|ui| {
                let body_height = WINDOW_HEIGHT - HEADER_HEIGHT - 1.0;
                nav(app, ui, body_height);
                vertical_separator(ui, body_height);
                content(app, ui, body_height);
            });
            // Last, so nothing in the window can sit over it in egui's hit test.
            is_closing = close_button(ui, header_rect);
        });
    if modal.should_close() || is_closing {
        app.settings.is_open = false;
        return;
    }
    app.settings.window_rect = Some(modal.response.rect);
}

/// Work that needs the app's native window, after the frame: the projects folder picker, opened over it.
pub fn after_frame(app: &mut FrankApp, window: &eframe::Frame) {
    general::pick_projects_folder(app, window);
}

/// Where toasts go while the window is open: the bottom centre of the lowest one, inside the window (pen
/// `LCZli`). `None` while it is closed.
pub fn toast_anchor(app: &FrankApp) -> Option<egui::Pos2> {
    let window = app.settings.window_rect?;
    Some(pos2(window.center().x, window.bottom() - TOAST_BOTTOM_INSET))
}

/// The header with its title. Returns its rect, for the Close button drawn after the rest of the window.
fn header(ui: &mut Ui) -> Rect {
    let (rect, _) = ui.allocate_exact_size(vec2(WINDOW_WIDTH, HEADER_HEIGHT), Sense::hover());
    let title_pos = pos2(rect.left() + HEADER_PADDING_LEFT, rect.center().y);
    let font = theme::semibold(theme::UI_MD);
    ui.painter().text(title_pos, egui::Align2::LEFT_CENTER, crate::i18n::tr("Settings"), font, theme::text_primary());
    rect
}

/// The header's Close button (32 × 32, 8 px from the right edge). Returns whether it was clicked.
fn close_button(ui: &mut Ui, header: Rect) -> bool {
    let close_rect = Rect::from_center_size(
        pos2(header.right() - HEADER_PADDING_RIGHT - CLOSE_BUTTON_SIZE / 2.0, header.center().y),
        egui::Vec2::splat(CLOSE_BUTTON_SIZE),
    );
    let builder = egui::UiBuilder::new().id_salt("fc-settings-close").max_rect(close_rect);
    let mut close_ui = ui.new_child(builder);
    widgets::icon_button(&mut close_ui, Icon::X, IconButtonSize::Large, false, "Close (Esc)").clicked()
}

fn nav(app: &mut FrankApp, ui: &mut Ui, height: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(NAV_WIDTH, height), Sense::hover());
    // The panel fill reaches the window's rounded bottom-left corner.
    let corner = egui::CornerRadius { sw: theme::RADIUS_XL, ..egui::CornerRadius::ZERO };
    ui.painter().rect_filled(rect, corner, theme::bg_panel());
    let mut list = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
    list.add_space(NAV_PADDING_TOP);
    // Pen: 2 px between the rows of the list.
    list.spacing_mut().item_spacing.y = 2.0;
    for (group, sections) in GROUPS {
        rows::group_header(&mut list, group);
        for &section in *sections {
            let is_selected = app.settings.section == section;
            if rows::nav_item(&mut list, section.icon(), section.label(), is_selected).clicked() {
                app.settings.section = section;
            }
        }
    }
}

fn vertical_separator(ui: &mut Ui, height: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(1.0, height), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme::border_subtle());
}

fn content(app: &mut FrankApp, ui: &mut Ui, height: f32) {
    let width = WINDOW_WIDTH - NAV_WIDTH - 1.0;
    ui.allocate_ui_with_layout(vec2(width, height), egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.set_width(width);
        ui.set_height(height);
        egui::ScrollArea::vertical().id_salt("fc-settings-content").auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::new().inner_margin(CONTENT_MARGIN).show(ui, |ui| {
                ui.set_width(width - f32::from(CONTENT_MARGIN.left) - f32::from(CONTENT_MARGIN.right));
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                // The pen draws the window's fields flat in the dark theme too (dark `jQdaP`).
                let flat_fields = egui::UiStackInfo::default().with_tag(widgets::FLAT_FIELDS);
                ui.scope_builder(egui::UiBuilder::new().ui_stack_info(flat_fields), |ui| section_page(app, ui));
            });
        });
    });
}

/// The open section's rows.
fn section_page(app: &mut FrankApp, ui: &mut Ui) {
    match app.settings.section {
        Section::Account => account::show(app, ui),
        Section::General => general::show(app, ui),
        Section::Appearance => appearance::show(app, ui),
        Section::Canvas => canvas::show(app, ui),
        Section::Media => media::show(app, ui),
        Section::Motion => motion::show(app, ui),
        Section::Keyboard => keyboard::show(app, ui),
        Section::Notifications => notifications::show(app, ui),
        Section::Region => region::show(app, ui),
        Section::Agent => agent::show(app, ui),
        Section::Storage => storage::show(app, ui),
        Section::About => about::show(app, ui),
    }
}

/// The canvas rows of the app menu's Preferences › submenu, which the top bar's app menu shows.
pub(crate) fn preferences_menu_canvas_rows(app: &mut FrankApp, ui: &mut Ui) {
    canvas::preferences_menu_rows(app, ui);
}

/// Preferences › Nudge amount ›, which the top bar's app menu shows right under Theme ›.
pub(crate) fn preferences_menu_nudge_row(app: &mut FrankApp, ui: &mut Ui) {
    canvas::preferences_menu_nudge_row(app, ui);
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

/// Opens `url` in the browser (About's links, a newer version's page).
pub(crate) fn open_link(ui: &Ui, url: &str) {
    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
}

/// Shows `folder` in the system's file manager. A file manager that doesn't start only means nothing opens.
pub(crate) fn show_in_file_manager(folder: &std::path::Path) {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    // Nothing to report: the row shows the path, so the user can find the folder by hand.
    let _ = std::process::Command::new(program).arg(folder).spawn();
}
