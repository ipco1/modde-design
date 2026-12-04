//! The Draft top bar (pen `TopBar/draft/short` and `/truncated` in `06 · Barras y paneles`; screens D-02, D-07,
//! E-01, E-05): the app menu, the left-panel toggle, the mode switcher, the breadcrumb with back and forward, the
//! project's people, notifications, Share, present, the zoom menu and the right-panel toggle. 44 px tall, docked
//! across the window. In a compact window ([`theme::is_compact`], E-05) the modes show icons only and
//! notifications, present and zoom move into a "⋮" menu.
//!
//! It also owns when the panels go away on their own (`panels.rs`): the hidden interface (D-13, Ctrl+\\), where a
//! small pill in the window's top-left corner ([`show_restore_pill`]) brings them back, and the compact window.
//!
//! The bar changes the model only through the functions it calls (undo, redo, new project, import), which dispatch
//! Commands. Panel visibility, the hidden interface, zoom and the minimap are fields of the live `view_set`; the
//! open menus and the Share modal are UI-only view state, kept in [`TopBarState`] (`FrankApp::topbar_ui`).

mod panels;
mod share;

pub use panels::{OpenPanels, follow_window_width, is_interface_hidden, open_panels, set_interface_hidden, toggle_interface};

use crate::app::FrankApp;
use crate::breadcrumb;
use crate::icons::{self, Icon};
use crate::shortcuts::{Binding, Keys, Scope, command};
use crate::theme::{self, ThemeMode};
use crate::widgets::{
    self, AvatarPerson, ButtonKind, ButtonSize, IconButtonSize, MenuRowKind, Segment, SegmentContent, SegmentedKind,
    TooltipExt,
};
use eframe::egui::{
    self, Align, Align2, Color32, Id, Key, Layout, Popup, Rect, Response, Sense, Stroke, Ui, UiBuilder, Vec2, pos2,
    vec2,
};

/// Ctrl+\ hides or shows the interface (D-13).
pub const BINDINGS: &[Binding] = &[
    Binding {
        id: "view.hide_interface",
        name: "Hide the interface",
        group: crate::shortcuts::Group::View,
        keys: Keys::Consume(&[command(Key::Backslash)]),
        scope: Scope::App,
        run: toggle_interface,
    },
    Binding {
        id: "app.quit",
        name: "Quit",
        group: crate::shortcuts::Group::App,
        keys: Keys::Consume(&[command(Key::Q)]),
        scope: Scope::Always,
        run: request_quit,
    },
];

/// Ctrl+Q (app menu › Quit): closes the window on this frame, through [`close_if_quit_requested`].
fn request_quit(app: &mut FrankApp) {
    app.topbar_ui.is_quit_requested = true;
}

/// Closes the window when Ctrl+Q was pressed. Call once per frame, after the shortcuts. Closing saves everything
/// first (`FrankApp::on_exit`).
pub fn close_if_quit_requested(app: &mut FrankApp, ctx: &egui::Context) {
    if std::mem::take(&mut app.topbar_ui.is_quit_requested) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

/// Padding left and right of the bar.
const BAR_PADDING_X: f32 = 12.0;
/// Gap between groups of the bar (logo, panel toggle, modes, breadcrumb; people, bell, Share...).
const GROUP_GAP: f32 = 8.0;
/// The app logo: a 20 px rounded square with the glyph inside.
const LOGO_SIZE: f32 = 20.0;
const CARET_SIZE: f32 = 12.0;
/// The logo menu button: 4 px, logo, 4 px, caret, 4 px.
const LOGO_BUTTON_WIDTH: f32 = 44.0;
/// Height of the bar's controls that aren't icon buttons (logo menu, mode switcher, zoom menu).
const CONTROL_HEIGHT: f32 = 32.0;
const AVATAR_DIAMETER: f32 = 24.0;
/// Avatars before the "+N" (one in a compact bar, as in E-05).
const AVATARS_SHOWN: usize = 3;
const AVATARS_SHOWN_COMPACT: usize = 1;
const MENU_WIDTH: f32 = 240.0;
/// One zoom-in or zoom-out step of the zoom menu, the same as the zoom pill's buttons.
const ZOOM_STEP: f32 = 1.25;
/// The zoom menu button: "100%" and a caret.
const ZOOM_BUTTON_WIDTH: f32 = 64.0;
/// Room kept after the breadcrumb for "← Back to Draft" in a design space (kit G-01).
const BACK_TO_DRAFT_WIDTH: f32 = 112.0;
/// Where the restore pill sits from the window's top-left corner (D-13).
const RESTORE_PILL_MARGIN: f32 = 16.0;
const RESTORE_PILL_PADDING: i8 = 4;

/// The right-panel toggle: Phosphor `sidebar-simple` mirrored, so the panel it shows is on the right like the one
/// it toggles. Phosphor has no right-hand sidebar icon.
pub(crate) const SIDEBAR_RIGHT_SVG: &[u8] = concat!(
    r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" fill="currentColor">"#,
    r#"<g transform="matrix(-1 0 0 1 256 0)"><path d="M216,40H40A16,16,0,0,0,24,56V200a16,16,0,0,0,16,16H216"#,
    r#"a16,16,0,0,0,16-16V56A16,16,0,0,0,216,40ZM40,56H80V200H40ZM216,200H96V56H216V200Z"/></g></svg>"#,
)
.as_bytes();

/// The bar's view state that lives between frames (`FrankApp::topbar_ui`).
pub struct TopBarState {
    /// Set while the interface is hidden (D-13), with the panels that were open before.
    hidden: Option<panels::PutAway>,
    /// Set while the window is compact (E-05), with the panels that were docked before it got narrow.
    compact: Option<panels::PutAway>,
    share: share::ShareState,
    /// Ctrl+Q was pressed: the window closes on this frame (a binding has no context to close it with).
    is_quit_requested: bool,
}

impl Default for TopBarState {
    fn default() -> Self {
        Self::new()
    }
}

/// The modes of the app (`ModeSwitcher`). Draft is every board; Design is a design space (`design/`), so the
/// switcher shows Design while one is open and opens the board's design space from Draft; Motion animates the
/// frames of a design space (`motion/`), opened from either.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Draft,
    Design,
    Motion,
}

struct ModeInfo {
    mode: Mode,
    icon: Icon,
    label: &'static str,
    /// Why the mode can't be picked yet, for its tooltip. `None` for a mode that works.
    unavailable: Option<&'static str>,
}

const MODES: [ModeInfo; 3] = [
    ModeInfo { mode: Mode::Draft, icon: Icon::NotePencil, label: "Draft", unavailable: None },
    // Design is available where there is a design space to open; `mode_switcher` says so per board.
    ModeInfo { mode: Mode::Design, icon: Icon::BoundingBox, label: "Design", unavailable: None },
    ModeInfo { mode: Mode::Motion, icon: Icon::FilmStrip, label: "Motion", unavailable: None },
];

/// What a click in the bar asks for, applied after the bar is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Home,
    NewProject,
    Import,
    /// Open recent › a board.
    OpenBoard(fc_core::BoardId),
    OpenDocumentTab,
    OpenProject,
    /// Adds a fresh copy of the sample project and opens it.
    OpenSampleProject,
    /// Paste an invite link someone sent (`collab::ui::ask_for_invite`).
    JoinLiveSession,
    ToggleEditingLock,
    Undo,
    Redo,
    /// Preferences › Theme ›.
    Theme(MenuTheme),
    /// Preferences › Show undo and redo buttons.
    ToggleUndoRedo,
    /// Preferences › Reduce motion: turns it on or off (no longer following the system).
    ToggleReduceMotion,
    /// Settings… and the Help entries that open a section.
    OpenSettings(crate::settings::Section),
    /// Help entries that open a page in the browser.
    OpenLink(&'static str),
    /// Help › Welcome tour: the onboarding again.
    WelcomeTour,
    Quit,
    ToggleProjects,
    ToggleInspector,
    OpenShare,
    /// The "⋮" menu's Notifications: the list under the window's top-right corner.
    OpenNotifications,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ZoomFit,
    ZoomSelection,
    ToggleMinimap,
    HideInterface,
    ShowInterface,
    /// The mode switcher's Draft (back to the board a design space lives on) or Design (its design space).
    SwitchMode(Mode),
    BackToDraft,
}

/// The app menu's Preferences › Theme › choices (pen `iyM71`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MenuTheme {
    Light,
    Dark,
    System,
}

/// Boards listed in Open recent ›.
const RECENT_BOARDS_SHOWN: usize = 8;

/// Draws the bar into the top panel's `ui`.
pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    let bar = ui.max_rect();
    let is_compact = theme::is_compact(ui.ctx());
    let inner = bar.shrink2(vec2(BAR_PADDING_X, 0.0));
    let mut actions = Vec::new();

    let mut right = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::right_to_left(Align::Center)));
    right.spacing_mut().item_spacing = Vec2::ZERO;
    right_group(app, &mut right, is_compact, &mut actions);
    let right_width = right.min_rect().width();

    let mut left = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::left_to_right(Align::Center)));
    left.spacing_mut().item_spacing = Vec2::ZERO;
    left_group(app, &mut left, is_compact, &mut actions);
    let back_width = if crate::design::is_design_board(app) { BACK_TO_DRAFT_WIDTH + GROUP_GAP } else { 0.0 };
    let breadcrumb_width = left.available_width() - right_width - GROUP_GAP - back_width;
    breadcrumb::show(app, &mut left, breadcrumb_width);
    if back_width > 0.0 {
        left.add_space(GROUP_GAP);
        let back_icon = Some(Icon::ArrowLeft);
        let back = widgets::button(&mut left, ButtonKind::Ghost, ButtonSize::Small, back_icon, "Back to Draft");
        if back.tooltip("Open the board this design space lives on").clicked() {
            actions.push(Action::BackToDraft);
        }
    }

    let ctx = ui.ctx().clone();
    for action in actions {
        apply(app, &ctx, action);
    }
}

/// Draws the Share modal while it is open. The shell calls it every frame, whether or not the bar is shown.
pub fn show_share(app: &mut FrankApp, ctx: &egui::Context) {
    if !app.topbar_ui.share.is_open() {
        return;
    }
    let mut share = std::mem::take(&mut app.topbar_ui.share);
    share::show(app, ctx, &mut share);
    app.topbar_ui.share = share;
}

/// While the interface is hidden (D-13): a small pill in the top-left corner of `ui`'s rect (the window) with the
/// app menu and the button that brings the interface back. Draws nothing while the interface is shown.
pub fn show_restore_pill(app: &mut FrankApp, ui: &mut Ui) {
    if !is_interface_hidden(app) {
        return;
    }
    let ctx = ui.ctx().clone();
    let corner = ui.max_rect().min + Vec2::splat(RESTORE_PILL_MARGIN);
    let mut actions = Vec::new();
    egui::Area::new(Id::unique("fc-topbar-restore"))
        .order(egui::Order::Foreground)
        .fixed_pos(corner)
        .show(&ctx, |ui| {
            pill_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    logo_menu(app, ui, &mut actions);
                    let tooltip = "Show the interface (Ctrl+\\)";
                    let button = widgets::icon_button(ui, Icon::SidebarSimple, IconButtonSize::Large, false, tooltip);
                    if button.clicked() {
                        actions.push(Action::ShowInterface);
                    }
                });
            });
        });
    for action in actions {
        apply(app, &ctx, action);
    }
}

/// Whether the Share modal is open, so canvas keys (Delete, arrows) don't act on the board under it.
pub fn covers_canvas(app: &FrankApp) -> bool {
    app.topbar_ui.share.is_open()
}

// ---------------------------------------------------------------------------------------------------------------
// Left: app menu, left-panel toggle, modes
// ---------------------------------------------------------------------------------------------------------------

fn left_group(app: &mut FrankApp, ui: &mut Ui, is_compact: bool, actions: &mut Vec<Action>) {
    logo_menu(app, ui, actions);
    ui.add_space(GROUP_GAP);
    let projects_tooltip = if app.show_projects { "Hide the projects panel" } else { "Show the projects panel" };
    // Not drawn active while the panel is open (pen D-02): the open panel says so.
    let toggle = widgets::icon_button(ui, Icon::SidebarSimple, IconButtonSize::Large, false, projects_tooltip);
    if toggle.clicked() {
        actions.push(Action::ToggleProjects);
    }
    ui.add_space(GROUP_GAP);
    if let Some(mode) = mode_switcher(app, ui, is_compact) {
        actions.push(Action::SwitchMode(mode));
    }
    ui.add_space(GROUP_GAP);
    widgets::vertical_separator(ui, 20.0);
    ui.add_space(GROUP_GAP);
}

/// The logo with a caret; opens the app menu (pen `Zn6xX`): New ›, Open recent ›, Undo, Redo, View ›,
/// Preferences › (`GIOVn`, with Theme › `iyM71`), Help ›, Settings…, Quit.
fn logo_menu(app: &mut FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let (rect, response) = ui.allocate_exact_size(vec2(LOGO_BUTTON_WIDTH, CONTROL_HEIGHT), Sense::click());
    let response = response.tooltip("Menu");
    if ui.is_rect_visible(rect) {
        let palette = theme::palette();
        let painter = ui.painter();
        let is_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
        let fill = hover_fill(&response, is_open);
        painter.rect_filled(rect, theme::RADIUS_MD, fill);
        widgets::focus_ring(ui, &response, rect, theme::RADIUS_MD);
        let logo_center = pos2(rect.left() + 4.0 + LOGO_SIZE / 2.0, rect.center().y);
        let logo = Rect::from_center_size(logo_center, Vec2::splat(LOGO_SIZE));
        widgets::paint_logo(painter, logo);
        let caret_center = pos2(logo.right() + 4.0 + CARET_SIZE / 2.0, rect.center().y);
        let caret = Rect::from_center_size(caret_center, Vec2::splat(CARET_SIZE));
        icons::paint(painter, caret, Icon::CaretDown, palette.icon_secondary);
    }
    let is_locked = crate::present::is_locked(app);
    let can_undo = !is_locked && app.journal.can_undo_own(&fc_core::Author::User);
    let can_redo = !is_locked && app.journal.can_redo_own(&fc_core::Author::User);
    let menu = Popup::menu(&response).frame(widgets::overlay::menu_frame()).style(widgets::overlay::menu_style());
    menu.width(MENU_WIDTH).show(|ui| {
        crate::canvas::menu::setup(ui);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        use crate::canvas::menu::submenu;
        submenu(ui, "New", true, |ui| {
            menu_entry(ui, actions, "New project…", "", Action::NewProject);
            ui.add_enabled_ui(!is_locked, |ui| {
                menu_entry(ui, actions, "Import files…", "", Action::Import);
            });
        });
        submenu(ui, "Open recent", true, |ui| open_recent_rows(app, ui, actions));
        menu_entry(ui, actions, "Open project…", "", Action::OpenProject);
        // ponytail: the kit's app menu (`Zn6xX`) has no sample row; it sits beside Open project….
        menu_entry(ui, actions, "Open sample project", "", Action::OpenSampleProject);
        menu_entry(ui, actions, "Join live session…", "", Action::JoinLiveSession);
        menu_entry(ui, actions, "Open current board in tab", "", Action::OpenDocumentTab);
        menu_separator(ui);
        ui.add_enabled_ui(can_undo, |ui| {
            menu_entry(ui, actions, "Undo", "Ctrl+Z", Action::Undo);
        });
        ui.add_enabled_ui(can_redo, |ui| {
            menu_entry(ui, actions, "Redo", "Ctrl+Shift+Z", Action::Redo);
        });
        menu_separator(ui);
        submenu(ui, "View", true, |ui| {
            let projects = if app.show_projects { "Hide the projects panel" } else { "Show the projects panel" };
            menu_entry(ui, actions, projects, "", Action::ToggleProjects);
            menu_entry(ui, actions, "Hide interface", "Ctrl+\\", Action::HideInterface);
            // ponytail: the window menu also exposes the existing Draft control so Design can reach it.
            let lock = if is_locked { "Unlock editing" } else { "Lock editing" };
            menu_entry(ui, actions, lock, "", Action::ToggleEditingLock);
        });
        submenu(ui, "Preferences", true, |ui| preferences_rows(app, ui, actions));
        submenu(ui, "Help", true, |ui| help_rows(ui, actions));
        menu_separator(ui);
        menu_entry(ui, actions, "Settings…", "Ctrl+,", Action::OpenSettings(app.settings.section));
        menu_separator(ui);
        menu_entry(ui, actions, "Quit", "Ctrl+Q", Action::Quit);
    });
}

/// Home, then the boards opened last (Open recent ›).
fn open_recent_rows(app: &FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    menu_entry(ui, actions, "Home", "Ctrl+Shift+H", Action::Home);
    let mut boards: Vec<fc_core::BoardId> = Vec::new();
    for recent in crate::resume::recent(app) {
        let board = recent.target.board();
        if !boards.contains(&board) && app.ws.board(board).is_some() {
            boards.push(board);
        }
        if boards.len() == RECENT_BOARDS_SHOWN {
            break;
        }
    }
    if boards.is_empty() {
        return;
    }
    menu_separator(ui);
    for board in boards {
        let Some(name) = app.ws.board(board).map(|board| board.name.clone()) else { continue };
        if widgets::menu_row(ui, MenuRowKind::Default, None, &name, "").clicked() {
            actions.push(Action::OpenBoard(board));
            ui.close();
        }
    }
}

/// Preferences › (pen `GIOVn`): the Canvas section's quick switches, the undo and redo buttons, reduce motion,
/// Theme ›, then the way into the shortcuts and Settings.
fn preferences_rows(app: &mut FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    crate::settings::preferences_menu_canvas_rows(app, ui);
    let prefs = crate::prefs::get();
    if crate::canvas::menu::toggle_entry(ui, prefs.shows_undo_redo, "Show undo and redo buttons") {
        actions.push(Action::ToggleUndoRedo);
        ui.close();
    }
    let is_motion_reduced = theme::prefers_reduced_motion(ui.ctx());
    if crate::canvas::menu::toggle_entry(ui, is_motion_reduced, "Reduce motion") {
        actions.push(Action::ToggleReduceMotion);
        ui.close();
    }
    menu_separator(ui);
    crate::canvas::menu::submenu(ui, "Theme", true, |ui| {
        let current = match (prefs.theme_follows_system, theme::mode()) {
            (true, _) => MenuTheme::System,
            (false, ThemeMode::Light) => MenuTheme::Light,
            (false, ThemeMode::Dark) => MenuTheme::Dark,
        };
        for (choice, label) in [(MenuTheme::Light, "Light"), (MenuTheme::Dark, "Dark"), (MenuTheme::System, "System")] {
            if crate::canvas::menu::toggle_entry(ui, choice == current, label) {
                actions.push(Action::Theme(choice));
                ui.close();
            }
        }
    });
    crate::settings::preferences_menu_nudge_row(app, ui);
    menu_separator(ui);
    let keyboard = Action::OpenSettings(crate::settings::Section::Keyboard);
    menu_entry(ui, actions, "Keyboard shortcuts…", "?", keyboard);
    menu_entry(ui, actions, "Settings…", "Ctrl+,", Action::OpenSettings(app.settings.section));
}

/// Help ›: the shortcuts, the documentation, what changed, About.
fn help_rows(ui: &mut Ui, actions: &mut Vec<Action>) {
    let keyboard = Action::OpenSettings(crate::settings::Section::Keyboard);
    menu_entry(ui, actions, "Keyboard shortcuts…", "?", keyboard);
    let help = Action::OpenLink(crate::settings::HELP_PAGE);
    menu_entry(ui, actions, "Help and documentation", "", help);
    let releases = Action::OpenLink(crate::settings::updates::RELEASES_PAGE);
    menu_entry(ui, actions, "What's new", "", releases);
    // ponytail: the kit's Help menu has no tour row; it sits after What's new.
    menu_entry(ui, actions, "Welcome tour", "", Action::WelcomeTour);
    menu_separator(ui);
    let about = format!("About {}", crate::settings::APP_NAME);
    menu_entry(ui, actions, &about, "", Action::OpenSettings(crate::settings::Section::About));
}

/// The mode switcher (`ModeSwitcher`). Returns the mode picked this frame. Design is on while a design space is
/// open; from Draft it opens the board's design space, or makes one with a Desktop frame when there is none. Motion shows a
/// "Soon" badge and says why in its tooltip. Compact (E-05), the modes are icons named by their tooltip.
fn mode_switcher(app: &FrankApp, ui: &mut Ui, is_compact: bool) -> Option<Mode> {
    let is_design = crate::design::is_design_board(app);
    let active = if crate::motion::is_active(app) {
        Mode::Motion
    } else if is_design {
        Mode::Design
    } else {
        Mode::Draft
    };
    let segments: Vec<Segment<'_, Mode>> = MODES
        .iter()
        .map(|info| {
            let content = if is_compact {
                SegmentContent::Icon(info.icon, info.label)
            } else {
                SegmentContent::IconText(info.icon, info.label)
            };
            let mode_color = match info.mode {
                Mode::Draft => theme::mode_draft(),
                Mode::Design => theme::mode_design(),
                Mode::Motion => theme::mode_motion(),
            };
            let segment = Segment::new(info.mode, content).chosen_icon(mode_color);
            match info.unavailable {
                Some(reason) => segment.unavailable(reason),
                None => segment,
            }
        })
        .collect();
    let mut current = active;
    let response = widgets::segmented_as(ui, SegmentedKind::ModeSwitcher, &mut current, &segments);
    crate::onboarding::note_target(ui.ctx(), crate::onboarding::Target::ModeSwitcher, response.rect);
    if response.changed() { Some(current) } else { None }
}

// ---------------------------------------------------------------------------------------------------------------
// Right: people, notifications, Share, present, zoom, right-panel toggle (laid out right to left)
// ---------------------------------------------------------------------------------------------------------------

fn right_group(app: &mut FrankApp, ui: &mut Ui, is_compact: bool, actions: &mut Vec<Action>) {
    let inspector_tooltip = if app.show_inspector { "Hide the properties panel" } else { "Show the properties panel" };
    if sidebar_right_button(ui, inspector_tooltip).clicked() {
        actions.push(Action::ToggleInspector);
    }
    ui.add_space(GROUP_GAP);
    if is_compact {
        overflow_menu(app, ui, actions);
    } else {
        zoom_menu(app, ui, actions);
        ui.add_space(GROUP_GAP);
        present_button(ui);
    }
    ui.add_space(GROUP_GAP);
    let share = widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, None, "Share");
    crate::onboarding::note_target(ui.ctx(), crate::onboarding::Target::Share, share.rect);
    if share.clicked() {
        actions.push(Action::OpenShare);
    }
    if !is_compact {
        ui.add_space(GROUP_GAP);
        crate::reminders::bell(app, ui);
    }
    ui.add_space(GROUP_GAP);
    let max_shown = if is_compact { AVATARS_SHOWN_COMPACT } else { AVATARS_SHOWN };
    people(app, ui, max_shown);
    if sync_chip(app, ui) {
        actions.push(Action::OpenShare);
    }
}

/// The live session's status next to the avatars: a dot and "Synced", "Syncing 3", "Offline" or "Rejected", with
/// the reason on hover. Returns whether it was clicked (it opens the Share window). Nothing outside a live room.
// ponytail: no kit component for this chip yet (`Collab/PresenceAvatar` is the nearest): built from a pill frame,
// a status dot and the small label.
fn sync_chip(app: &FrankApp, ui: &mut Ui) -> bool {
    use crate::collab::status::SyncStatus;
    let Some(status) = crate::collab::status_of(app, std::time::Instant::now()) else { return false };
    let dot = match &status {
        SyncStatus::Synced => theme::success(),
        SyncStatus::Syncing(_) | SyncStatus::Connecting => theme::warning(),
        SyncStatus::Offline => theme::text_tertiary(),
        SyncStatus::Rejected(_) | SyncStatus::Closed(_) => theme::danger(),
    };
    let galley = ui.painter().layout_no_wrap(
        crate::i18n::tr(&status.label()).to_owned(),
        theme::medium(theme::UI_XS),
        theme::text_secondary(),
    );
    let size = vec2(galley.size().x + 8.0 + 8.0 + 8.0 + 4.0, theme::FIELD_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, theme::RADIUS_MD, theme::bg_hover());
    }
    ui.painter().circle_filled(egui::pos2(rect.left() + 12.0, rect.center().y), 4.0, dot);
    ui.painter().galley(egui::pos2(rect.left() + 22.0, rect.center().y - galley.size().y / 2.0), galley, theme::text_secondary());
    response.clone().tooltip(&status.detail());
    response.clicked()
}

/// The right-panel toggle, the kit's `IconButton/32` with the mirrored sidebar icon.
// ponytail: copies `widgets::icon_button`'s look because that takes an `Icon`; ask the kit for an icon button that
// takes an SVG (or a mirrored flag) and use it here.
fn sidebar_right_button(ui: &mut Ui, tooltip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(theme::TOOL_BUTTON_SIZE), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), tooltip));
    if ui.is_rect_visible(rect) {
        let palette = theme::palette();
        let fill = if response.is_pointer_button_down_on() {
            palette.bg_pressed
        } else if response.hovered() {
            palette.bg_hover
        } else {
            Color32::TRANSPARENT
        };
        let painter = ui.painter();
        painter.rect_filled(rect, theme::RADIUS_MD, fill);
        widgets::focus_ring(ui, &response, rect, theme::RADIUS_MD);
        let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(theme::ICON_SIZE));
        icons::paint_svg(painter, icon_rect, "topbar-sidebar-right", SIDEBAR_RIGHT_SVG, palette.icon_default);
    }
    response.tooltip(tooltip)
}

/// "100% ⌄": zoom in, out, to 100 %, to fit, to the selection, and the minimap (the same view changes as the
/// zoom pill and the live `view_set`).
fn zoom_menu(app: &FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let (rect, response) = ui.allocate_exact_size(vec2(ZOOM_BUTTON_WIDTH, CONTROL_HEIGHT), Sense::click());
    let response = response.tooltip("Zoom");
    if ui.is_rect_visible(rect) {
        let palette = theme::palette();
        let painter = ui.painter();
        let is_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
        painter.rect_filled(rect, theme::RADIUS_MD, hover_fill(&response, is_open));
        widgets::focus_ring(ui, &response, rect, theme::RADIUS_MD);
        let percent = zoom_label(app.canvas.cam.zoom);
        let caret_center = pos2(rect.right() - 6.0 - CARET_SIZE / 2.0, rect.center().y);
        let caret = Rect::from_center_size(caret_center, Vec2::splat(CARET_SIZE));
        let text_right = pos2(caret.left() - 4.0, rect.center().y);
        painter.text(text_right, Align2::RIGHT_CENTER, percent, theme::medium(theme::UI_MD), palette.text_primary);
        icons::paint(painter, caret, Icon::CaretDown, palette.icon_secondary);
    }
    Popup::menu(&response).frame(widgets::menu_frame()).width(MENU_WIDTH).show(|ui| {
        ui.set_min_width(MENU_WIDTH);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        zoom_rows(app, ui, actions);
    });
}

fn zoom_rows(app: &FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    menu_action(ui, actions, Icon::MagnifyingGlassPlus, "Zoom in", "", Action::ZoomIn);
    menu_action(ui, actions, Icon::MagnifyingGlassMinus, "Zoom out", "", Action::ZoomOut);
    menu_action(ui, actions, Icon::MagnifyingGlass, "Zoom to 100%", "Shift+0", Action::ZoomReset);
    menu_action(ui, actions, Icon::CornersOut, "Zoom to fit", "Shift+1", Action::ZoomFit);
    let has_selection = !app.sel.items.is_empty();
    ui.add_enabled_ui(has_selection, |ui| {
        menu_action(ui, actions, Icon::ArrowsIn, "Zoom to selection", "Shift+2", Action::ZoomSelection);
    });
    menu_separator(ui);
    let minimap_kind = if app.canvas.view.prefs.is_minimap_shown { MenuRowKind::Checked } else { MenuRowKind::Default };
    if widgets::menu_row(ui, minimap_kind, None, "Show minimap", "").clicked() {
        actions.push(Action::ToggleMinimap);
    }
}

/// The zoom as the bar shows it: "100%".
fn zoom_label(zoom: f32) -> String {
    format!("{:.0}%", zoom * 100.0)
}

/// Present (pen `TopBar` play button), disabled: there is no presentation mode yet.
// ponytail: present mode (story playback full screen) isn't built; the button says so instead of hiding.
fn present_button(ui: &mut Ui) {
    ui.add_enabled_ui(false, |ui| {
        widgets::icon_button(ui, Icon::Play, IconButtonSize::Large, false, "Present: coming soon");
    });
}

/// The compact bar's "⋮" menu: zoom and the minimap, then notifications (they open the list under the corner of
/// the window, as the bell does) and present ("Soon").
fn overflow_menu(app: &FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let response = widgets::icon_button(ui, Icon::DotsThreeVertical, IconButtonSize::Large, false, "More");
    Popup::menu(&response).frame(widgets::menu_frame()).width(MENU_WIDTH).show(|ui| {
        ui.set_min_width(MENU_WIDTH);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        widgets::menu_header(ui, &format!("Zoom · {}", zoom_label(app.canvas.cam.zoom)));
        zoom_rows(app, ui, actions);
        menu_separator(ui);
        let unread = crate::reminders::unread_count(app);
        let unread_label = if unread == 0 { String::new() } else { format!("{unread} new") };
        menu_action(ui, actions, Icon::Bell, "Notifications", &unread_label, Action::OpenNotifications);
        ui.add_enabled_ui(false, |ui| {
            widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::Play), "Present", "Soon");
        });
    });
}

/// The people of the workspace as an avatar stack (`AvatarStack`), their names on hover. In a live room: the
/// members who are online now, and this person.
fn people(app: &FrankApp, ui: &mut Ui, max_shown: usize) {
    let everyone = &app.ws.people;
    let online = crate::collab::online_people(app);
    let people: Vec<&fc_core::project_info::Person> =
        everyone.iter().filter(|person| online.as_ref().is_none_or(|online| online.contains(&person.id))).collect();
    let avatars: Vec<AvatarPerson> =
        people.iter().map(|person| widgets::person_avatar(everyone, person.id, &person.name)).collect();
    let response = widgets::avatar_stack(ui, &avatars, AVATAR_DIAMETER, max_shown);
    response.tooltip_ui(|ui| {
        for person in &people {
            ui.label(&person.name);
        }
    });
}

// ---------------------------------------------------------------------------------------------------------------
// Shared bits
// ---------------------------------------------------------------------------------------------------------------

/// One menu row that queues `action` and closes the menu when clicked.
fn menu_action(ui: &mut Ui, actions: &mut Vec<Action>, icon: Icon, label: &str, shortcut: &str, action: Action) {
    if widgets::menu_row(ui, MenuRowKind::Default, Some(icon), label, shortcut).clicked() {
        actions.push(action);
        ui.close();
    }
}

/// A menu row without an icon, as the app menu's rows are (pen `Zn6xX`).
fn menu_entry(ui: &mut Ui, actions: &mut Vec<Action>, label: &str, shortcut: &str, action: Action) {
    if widgets::menu_row(ui, MenuRowKind::Default, None, label, shortcut).clicked() {
        actions.push(action);
        ui.close();
    }
}

/// A hairline between groups of menu rows, with 4 px above and below.
fn menu_separator(ui: &mut Ui) {
    ui.add_space(4.0);
    widgets::separator(ui);
    ui.add_space(4.0);
}

/// Fill of a bar control that isn't a kit button: pressed while its menu is open, hover overlay on hover.
fn hover_fill(response: &Response, is_open: bool) -> Color32 {
    if is_open || response.is_pointer_button_down_on() {
        return theme::bg_pressed();
    }
    if response.hovered() {
        return theme::bg_hover();
    }
    Color32::TRANSPARENT
}

/// The restore pill's frame: a floating bar (`bg/panel`, hairline, `radius/lg`, `shadow/md`).
fn pill_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::bg_panel())
        .stroke(Stroke::new(1.0, theme::border()))
        .corner_radius(theme::RADIUS_LG)
        .shadow(theme::shadow_md())
        .inner_margin(egui::Margin::same(RESTORE_PILL_PADDING))
}

/// Opens the Share window for the open board.
pub fn open_share(app: &mut FrankApp) {
    let mut share = std::mem::take(&mut app.topbar_ui.share);
    share.open(app);
    app.topbar_ui.share = share;
    app.collab.share.reset_probes();
}

fn apply(app: &mut FrankApp, ctx: &egui::Context, action: Action) {
    match action {
        Action::Home => crate::dashboard::open(app),
        Action::NewProject => crate::dashboard::apply(app, crate::dashboard::Action::NewProject),
        Action::Import => {
            if let Some(error) = crate::present::local_edit_refusal(app, None) {
                app.status = error.to_string();
            } else {
                crate::import::open_file_dialog(app);
            }
        }
        Action::Undo => app.undo(),
        Action::Redo => app.redo(),
        Action::OpenBoard(board) => app.open_board(board),
        Action::OpenProject => crate::boards::tabs::open_project(app),
        Action::OpenSampleProject => crate::dashboard::apply(app, crate::dashboard::Action::OpenSample),
        Action::JoinLiveSession => crate::collab::ui::ask_for_invite(app),
        Action::OpenDocumentTab => {
            let board = app.current;
            crate::boards::tabs::run(app, fc_core::remote::DocumentTabs::Open { board });
        }
        Action::ToggleEditingLock => {
            let was_locked = crate::present::is_board_locked(app, app.current);
            crate::present::set_locked(app, !was_locked);
        }
        Action::Theme(MenuTheme::Light) => crate::prefs::set_theme(ctx, ThemeMode::Light),
        Action::Theme(MenuTheme::Dark) => crate::prefs::set_theme(ctx, ThemeMode::Dark),
        Action::Theme(MenuTheme::System) => {
            let set = fc_core::remote::PrefsSet { theme_follows_system: Some(true), ..Default::default() };
            crate::settings::apply(app, &set);
        }
        Action::ToggleUndoRedo => {
            let shows = !crate::prefs::get().shows_undo_redo;
            let set = fc_core::remote::PrefsSet { shows_undo_redo: Some(shows), ..Default::default() };
            crate::settings::apply(app, &set);
        }
        Action::ToggleReduceMotion => {
            let next = if theme::prefers_reduced_motion(ctx) {
                crate::prefs::ReduceMotion::Off
            } else {
                crate::prefs::ReduceMotion::On
            };
            let set = fc_core::remote::PrefsSet { reduce_motion: Some(next), ..Default::default() };
            crate::settings::apply(app, &set);
        }
        Action::OpenSettings(section) => crate::settings::open_at(app, section),
        Action::OpenLink(url) => ctx.open_url(egui::OpenUrl::new_tab(url)),
        Action::WelcomeTour => crate::onboarding::open_tour(app),
        Action::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        Action::ToggleProjects => app.show_projects = !app.show_projects,
        Action::ToggleInspector => app.show_inspector = !app.show_inspector,
        Action::OpenShare => open_share(app),
        Action::OpenNotifications => crate::reminders::open_list(app, ctx),
        Action::ZoomIn => zoom_by(app, ZOOM_STEP),
        Action::ZoomOut => zoom_by(app, 1.0 / ZOOM_STEP),
        Action::ZoomReset => app.canvas.set_zoom_centered(1.0),
        Action::ZoomFit => app.canvas.fit_requested = true,
        Action::ZoomSelection => app.canvas.view.fit_selection_requested = true,
        Action::ToggleMinimap => {
            let is_shown = app.canvas.view.prefs.is_minimap_shown;
            crate::canvas::set_minimap_shown(app, !is_shown);
        }
        Action::HideInterface => set_interface_hidden(app, true),
        Action::ShowInterface => set_interface_hidden(app, false),
        Action::SwitchMode(Mode::Draft) | Action::BackToDraft => {
            crate::motion::leave(app);
            crate::design::back_to_draft(app);
        }
        Action::SwitchMode(Mode::Design) if crate::motion::is_active(app) => crate::motion::leave(app),
        Action::SwitchMode(Mode::Design) => crate::design::open_or_create_design_space(app),
        Action::SwitchMode(Mode::Motion) => crate::motion::enter(app),
    }
}

/// Zooms around the centre of the canvas; the camera clamps to its zoom range.
fn zoom_by(app: &mut FrankApp, factor: f32) {
    let zoom = app.canvas.cam.zoom * factor;
    app.canvas.set_zoom_centered(zoom);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_reads_as_a_whole_percentage() {
        assert_eq!(zoom_label(1.0), "100%");
        assert_eq!(zoom_label(0.754), "75%");
    }

    #[test]
    fn draft_design_and_motion_are_all_modes_and_none_says_soon() {
        let available_modes = MODES.iter().filter(|info| info.unavailable.is_none());
        let available: Vec<Mode> = available_modes.map(|info| info.mode).collect();
        assert_eq!(available, vec![Mode::Draft, Mode::Design, Mode::Motion]);
    }

    #[test]
    fn motion_from_a_draft_board_opens_a_design_space_and_animates_its_frame() {
        let dir = std::env::temp_dir().join(format!("fc-topbar-motion-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        apply(&mut app, &egui::Context::default(), Action::SwitchMode(Mode::Motion));
        assert!(crate::motion::is_active(&app), "Motion is on");
        let frame = app.motion_ui.active.expect("a composition is open");
        assert!(app.doc.timeline.composition(frame).is_some(), "made with composition_create");
        apply(&mut app, &egui::Context::default(), Action::SwitchMode(Mode::Design));
        assert!(!crate::motion::is_active(&app) && crate::design::is_design_board(&app), "Design on the same board");
    }

    #[test]
    fn design_on_a_board_without_a_design_space_makes_one_with_a_desktop_frame_and_opens_it() {
        let dir = std::env::temp_dir().join(format!("fc-topbar-design-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        let draft_board = app.current;
        apply(&mut app, &egui::Context::default(), Action::SwitchMode(Mode::Design));
        assert!(crate::design::is_design_board(&app), "the new design space is open");
        let space = app.current;
        assert_eq!(app.ws.board(space).unwrap().parent, Some(draft_board));
        let frame = app.doc.items.iter().find(|item| matches!(item.kind, fc_core::ItemKind::Frame(_))).unwrap();
        assert_eq!(frame.transform.size, fc_core::v2(1440.0, 1024.0));

        // Back on the board, Design opens the same space instead of making another.
        crate::design::back_to_draft(&mut app);
        apply(&mut app, &egui::Context::default(), Action::SwitchMode(Mode::Design));
        assert_eq!(app.current, space);
    }
}
