//! The Draft top bar (pen `TopBar/draft/short` and `/truncated` in `06 · Barras y paneles`; screens D-02, D-07,
//! E-01, E-05): the app menu, the left-panel toggle, the mode switcher, the breadcrumb with back and forward, the
//! project's people, notifications, Share, present, the zoom menu and the right-panel toggle. 44 px tall, docked
//! across the window. Under [`COMPACT_BAR_WIDTH`] (E-05) the modes show icons only and notifications, present and
//! zoom move into a "⋮" menu.
//!
//! It also owns the hidden interface (D-13, Ctrl+\\): both panels and the top bar go away, and a small pill in the
//! window's top-left corner ([`show_restore_pill`]) brings them back.
//!
//! The bar changes the model only through the functions it calls (undo, redo, new project, import), which dispatch
//! Commands. Panel visibility, zoom and the minimap are fields of the live `view_set`; the hidden interface, the
//! open menus and the Share modal are UI-only view state.

mod share;

use crate::app::FrankApp;
use crate::breadcrumb;
use crate::icons::{self, Icon};
use crate::shortcuts::{Binding, Keys, Scope, command};
use crate::theme::{self, ThemeMode};
use crate::widgets::{self, AvatarPerson, ButtonKind, ButtonSize, IconButtonSize, MenuRowKind};
use eframe::egui::{
    self, Align, Align2, Color32, Id, Key, Layout, Popup, Rect, Response, Sense, Stroke, Ui, UiBuilder, Vec2, pos2,
    vec2,
};
use fc_core::color::palette::{PALETTE, PaletteGroup};
use fc_core::project_info::Person;
use std::sync::Mutex;

/// Ctrl+\ hides or shows the interface (D-13).
pub const BINDINGS: &[Binding] =
    &[Binding { keys: Keys::Consume(&[command(Key::Backslash)]), scope: Scope::App, run: toggle_interface }];

/// Padding left and right of the bar.
const BAR_PADDING_X: f32 = 12.0;
/// Gap between groups of the bar (logo, panel toggle, modes, breadcrumb; people, bell, Share...).
const GROUP_GAP: f32 = 8.0;
/// Under this bar width the bar is compact (E-05): icon-only modes, a "⋮" menu for the rarer controls.
// ponytail: 1100 px is my reading of the pen's compact frame (1024 wide); switch to the kit's `is_compact` helper
// once it exists, so every area changes layout at the same width.
const COMPACT_BAR_WIDTH: f32 = 1100.0;
/// The app logo: a 20 px rounded square with the glyph inside.
const LOGO_SIZE: f32 = 20.0;
const LOGO_GLYPH_SIZE: f32 = 12.0;
const CARET_SIZE: f32 = 12.0;
/// The logo menu button: 4 px, logo, 4 px, caret, 4 px.
const LOGO_BUTTON_WIDTH: f32 = 44.0;
/// Height of the bar's controls that aren't icon buttons (logo menu, mode switcher, zoom menu).
const CONTROL_HEIGHT: f32 = 32.0;
/// Mode switcher (`ModeSwitcher`): a 28 px track with 24 px segments.
const MODE_TRACK_HEIGHT: f32 = 28.0;
const MODE_TRACK_PADDING: f32 = 2.0;
const MODE_SEGMENT_PADDING_X: f32 = 8.0;
const MODE_ICON_GAP: f32 = 6.0;
const MODE_BADGE_GAP: f32 = 6.0;
const AVATAR_DIAMETER: f32 = 24.0;
/// Avatars before the "+N" (one in a compact bar, as in E-05).
const AVATARS_SHOWN: usize = 3;
const AVATARS_SHOWN_COMPACT: usize = 1;
const MENU_WIDTH: f32 = 240.0;
/// One zoom-in or zoom-out step of the zoom menu, the same as the zoom pill's buttons.
const ZOOM_STEP: f32 = 1.25;
/// The zoom menu button: "100%" and a caret.
const ZOOM_BUTTON_WIDTH: f32 = 64.0;
/// Where the restore pill sits from the window's top-left corner (D-13).
const RESTORE_PILL_MARGIN: f32 = 16.0;
const RESTORE_PILL_PADDING: i8 = 4;

/// The right-panel toggle: Phosphor `sidebar-simple` mirrored, so the panel it shows is on the right like the one
/// it toggles. Phosphor has no right-hand sidebar icon.
const SIDEBAR_RIGHT_SVG: &[u8] = concat!(
    r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" fill="currentColor">"#,
    r#"<g transform="matrix(-1 0 0 1 256 0)"><path d="M216,40H40A16,16,0,0,0,24,56V200a16,16,0,0,0,16,16H216"#,
    r#"a16,16,0,0,0,16-16V56A16,16,0,0,0,216,40ZM40,56H80V200H40ZM216,200H96V56H216V200Z"/></g></svg>"#,
)
.as_bytes();

/// The bar's view state that lives between frames.
pub struct TopBarState {
    /// Set while the interface is hidden (D-13), with the panels that were open before.
    hidden: Option<HiddenPanels>,
    share: share::ShareState,
}

/// The panels that were open when the interface was hidden, opened again when it comes back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct HiddenPanels {
    had_projects: bool,
    had_inspector: bool,
}

// ponytail: the bar's state is a process-wide static because shortcut bindings get only `&mut FrankApp` and the
// lead owns its fields. Move it to a `FrankApp::topbar_ui: TopBarState` field (and `with_state` to that field)
// when the lead adds it. One window per process, so one state is right for now.
static STATE: Mutex<TopBarState> = Mutex::new(TopBarState { hidden: None, share: share::ShareState::CLOSED });

/// The modes of the app (`ModeSwitcher`). Only Draft exists; Design and Motion are shown disabled with "Soon"
/// (E-01), so the user sees where the app is going without a control that pretends to work.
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
    // ponytail: Design (pen `G-01..G-13`) and Motion aren't built; they stay disabled until they are.
    ModeInfo {
        mode: Mode::Design,
        icon: Icon::PenNib,
        label: "Design",
        unavailable: Some("Design mode is coming soon"),
    },
    ModeInfo { mode: Mode::Motion, icon: Icon::FilmStrip, label: "Motion", unavailable: Some("Motion is coming soon") },
];

/// What a click in the bar asks for, applied after the bar is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Home,
    NewProject,
    Import,
    Undo,
    Redo,
    ToggleTheme,
    ToggleProjects,
    ToggleInspector,
    OpenShare,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ZoomFit,
    ZoomSelection,
    ToggleMinimap,
    HideInterface,
    ShowInterface,
}

/// Draws the bar into the top panel's `ui`, and the Share modal when it is open.
pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    let bar = ui.max_rect();
    let is_compact = bar.width() < COMPACT_BAR_WIDTH;
    let inner = bar.shrink2(vec2(BAR_PADDING_X, 0.0));
    let mut actions = Vec::new();

    let mut right = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::right_to_left(Align::Center)));
    right.spacing_mut().item_spacing = Vec2::ZERO;
    right_group(app, &mut right, is_compact, &mut actions);
    let right_width = right.min_rect().width();

    let mut left = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::left_to_right(Align::Center)));
    left.spacing_mut().item_spacing = Vec2::ZERO;
    left_group(app, &mut left, is_compact, &mut actions);
    let breadcrumb_width = left.available_width() - right_width - GROUP_GAP;
    breadcrumb::show(app, &mut left, breadcrumb_width);

    let ctx = ui.ctx().clone();
    with_state(|state| share::show(app, &ctx, &mut state.share));
    for action in actions {
        apply(app, &ctx, action);
    }
}

/// While the interface is hidden (D-13): a small pill in the top-left corner of `ui`'s rect (the window) with the
/// app menu and the button that brings the interface back. Draws nothing while the interface is shown.
#[expect(dead_code, reason = "the shell calls it once the lead wires D-13; see docs/agents/history/ui-topbar.md")]
pub fn show_restore_pill(app: &mut FrankApp, ui: &mut Ui) {
    if !is_interface_hidden() {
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

/// Whether the interface is hidden (D-13). The shell skips the top bar while it is.
#[expect(dead_code, reason = "the shell calls it once the lead wires D-13; see docs/agents/history/ui-topbar.md")]
pub fn is_interface_hidden() -> bool {
    with_state(|state| state.hidden.is_some())
}

/// Ctrl+\: hides the top bar and both panels, or brings them back.
pub fn toggle_interface(app: &mut FrankApp) {
    with_state(|state| {
        let is_hidden = state.hidden.is_some();
        set_hidden(state, app, !is_hidden);
    });
}

/// Hides or shows the interface, for a caller that knows which it wants (a live `view_set` field).
pub fn set_interface_hidden(app: &mut FrankApp, is_hidden: bool) {
    with_state(|state| set_hidden(state, app, is_hidden));
}

/// Whether the Share modal is open, so canvas keys (Delete, arrows) don't act on the board under it.
#[expect(
    dead_code,
    reason = "`shortcuts::is_canvas_covered` calls it once the lead adds it; see docs/agents/history/ui-topbar.md"
)]
pub fn covers_canvas() -> bool {
    with_state(|state| state.share.is_open())
}

fn with_state<R>(change: impl FnOnce(&mut TopBarState) -> R) -> R {
    // A panic while the lock was held leaves only view state behind, which is still usable.
    let mut state = STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    change(&mut state)
}

/// Hiding remembers which panels were open; showing opens them again. A panel opened meanwhile (an agent's
/// `view_set`, a font card opening the inspector) stays open.
fn set_hidden(state: &mut TopBarState, app: &mut FrankApp, is_hidden: bool) {
    match (is_hidden, state.hidden) {
        (true, None) => {
            state.hidden = Some(HiddenPanels { had_projects: app.show_projects, had_inspector: app.show_inspector });
            app.show_projects = false;
            app.show_inspector = false;
        }
        (false, Some(panels)) => {
            state.hidden = None;
            app.show_projects |= panels.had_projects;
            app.show_inspector |= panels.had_inspector;
        }
        (true, Some(_)) | (false, None) => {}
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Left: app menu, left-panel toggle, modes
// ---------------------------------------------------------------------------------------------------------------

fn left_group(app: &mut FrankApp, ui: &mut Ui, is_compact: bool, actions: &mut Vec<Action>) {
    logo_menu(app, ui, actions);
    ui.add_space(GROUP_GAP);
    let projects_tooltip = if app.show_projects { "Hide the projects panel" } else { "Show the projects panel" };
    let is_open = app.show_projects;
    let toggle = widgets::icon_button(ui, Icon::SidebarSimple, IconButtonSize::Large, is_open, projects_tooltip);
    if toggle.clicked() {
        actions.push(Action::ToggleProjects);
    }
    ui.add_space(GROUP_GAP);
    mode_switcher(ui, Mode::Draft, is_compact);
    ui.add_space(GROUP_GAP);
    widgets::vertical_separator(ui, 20.0);
    ui.add_space(GROUP_GAP);
}

/// The logo with a caret; opens the app menu (Home, New project, Import, Undo, Redo, theme, shortcuts).
fn logo_menu(app: &FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let (rect, response) = ui.allocate_exact_size(vec2(LOGO_BUTTON_WIDTH, CONTROL_HEIGHT), Sense::click());
    let response = response.on_hover_text("Menu");
    if ui.is_rect_visible(rect) {
        let palette = theme::palette();
        let painter = ui.painter();
        let is_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
        let fill = hover_fill(&response, is_open);
        painter.rect_filled(rect, theme::RADIUS_MD, fill);
        widgets::focus_ring(ui, &response, rect, theme::RADIUS_MD);
        let logo_center = pos2(rect.left() + 4.0 + LOGO_SIZE / 2.0, rect.center().y);
        let logo = Rect::from_center_size(logo_center, Vec2::splat(LOGO_SIZE));
        paint_logo(painter, logo);
        let caret_center = pos2(logo.right() + 4.0 + CARET_SIZE / 2.0, rect.center().y);
        let caret = Rect::from_center_size(caret_center, Vec2::splat(CARET_SIZE));
        icons::paint(painter, caret, Icon::CaretDown, palette.icon_secondary);
    }
    let can_undo = app.journal.can_undo_own(&fc_core::Author::User);
    let can_redo = app.journal.can_redo_own(&fc_core::Author::User);
    Popup::menu(&response).frame(widgets::menu_frame()).width(MENU_WIDTH).show(|ui| {
        ui.set_min_width(MENU_WIDTH);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        menu_action(ui, actions, Icon::House, "Home", "Ctrl+Shift+H", Action::Home);
        menu_action(ui, actions, Icon::FolderPlus, "New project…", "", Action::NewProject);
        menu_action(ui, actions, Icon::UploadSimple, "Import files…", "", Action::Import);
        menu_separator(ui);
        ui.add_enabled_ui(can_undo, |ui| {
            menu_action(ui, actions, Icon::ArrowCounterClockwise, "Undo", "Ctrl+Z", Action::Undo);
        });
        ui.add_enabled_ui(can_redo, |ui| {
            menu_action(ui, actions, Icon::ArrowClockwise, "Redo", "Ctrl+Shift+Z", Action::Redo);
        });
        menu_separator(ui);
        let (theme_icon, theme_label) = match theme::mode() {
            ThemeMode::Light => (Icon::Moon, "Dark theme"),
            ThemeMode::Dark => (Icon::Sun, "Light theme"),
        };
        menu_action(ui, actions, theme_icon, theme_label, "", Action::ToggleTheme);
        menu_action(ui, actions, Icon::SidebarSimple, "Hide interface", "Ctrl+\\", Action::HideInterface);
        // ponytail: there is no shortcut sheet yet (the bindings have no names to list); the row says so.
        ui.add_enabled_ui(false, |ui| {
            widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::Keyboard), "Keyboard shortcuts", "Soon")
                .on_disabled_hover_text("A list of every shortcut is coming soon");
        });
    });
}

/// The app logo (pen `Brand/mark`): a dark rounded square with a diamond, inverted in dark mode.
// ponytail: the pen's mark (a diamond in a square), drawn from tokens; a real logo comes with the brand pass.
fn paint_logo(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(rect, theme::RADIUS_SM, theme::text_primary());
    let glyph = Rect::from_center_size(rect.center(), Vec2::splat(LOGO_GLYPH_SIZE));
    icons::paint(painter, glyph, Icon::Diamond, theme::bg_panel());
}

/// The mode switcher (`ModeSwitcher`). Only `active` is clickable today, so the widget returns nothing.
// ponytail: move to widgets.rs as the kit's `SegmentedControl` once it lands there.
fn mode_switcher(ui: &mut Ui, active: Mode, is_compact: bool) {
    let segments: Vec<(Rect, &ModeInfo)> = {
        let mut x = MODE_TRACK_PADDING;
        MODES
            .iter()
            .map(|info| {
                let width = segment_width(ui, info, is_compact);
                let segment = Rect::from_min_size(pos2(x, MODE_TRACK_PADDING), vec2(width, theme::FIELD_HEIGHT));
                x += width;
                (segment, info)
            })
            .collect()
    };
    let track_width = segments.last().map_or(0.0, |(segment, _)| segment.right()) + MODE_TRACK_PADDING;
    let (track, _) = ui.allocate_exact_size(vec2(track_width, MODE_TRACK_HEIGHT), Sense::hover());
    let palette = theme::palette();
    ui.painter().rect_filled(track, theme::RADIUS_MD, palette.bg_input);
    for (segment, info) in segments {
        let rect = segment.translate(track.min.to_vec2());
        let is_active = info.mode == active;
        let sense = if info.unavailable.is_none() { Sense::click() } else { Sense::hover() };
        let response = ui.interact(rect, ui.scope_id().with(("fc-mode", info.label)), sense);
        paint_segment(ui, rect, &response, info, is_active, is_compact);
        match info.unavailable {
            Some(reason) => {
                response.on_hover_text(reason);
            }
            None if is_compact => {
                response.on_hover_text(info.label);
            }
            None => {}
        }
    }
}

fn segment_width(ui: &Ui, info: &ModeInfo, is_compact: bool) -> f32 {
    if is_compact {
        return theme::FIELD_HEIGHT;
    }
    let label = ui.painter().layout_no_wrap(info.label.to_owned(), theme::medium(theme::UI_MD), Color32::PLACEHOLDER);
    let mut width = MODE_SEGMENT_PADDING_X * 2.0 + theme::ICON_SIZE + MODE_ICON_GAP + label.size().x;
    if info.unavailable.is_some() {
        width += MODE_BADGE_GAP + soon_badge_width(ui);
    }
    width
}

fn paint_segment(ui: &Ui, rect: Rect, response: &Response, info: &ModeInfo, is_active: bool, is_compact: bool) {
    let palette = theme::palette();
    let painter = ui.painter();
    let is_available = info.unavailable.is_none();
    if is_active {
        painter.add(theme::shadow_sm().as_shape(rect, theme::RADIUS_SM));
        painter.rect_filled(rect, theme::RADIUS_SM, palette.bg_elevated);
    } else if is_available && response.hovered() {
        painter.rect_filled(rect, theme::RADIUS_SM, palette.bg_hover);
    }
    let (icon_color, text_color) = match (is_active, is_available) {
        (true, _) => (palette.accent, palette.text_primary),
        (false, true) => (palette.icon_default, palette.text_secondary),
        // Disabled controls may use the tertiary colours; the "Soon" badge carries the readable text.
        (false, false) => (palette.icon_disabled, palette.text_tertiary),
    };
    if is_compact {
        let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(theme::ICON_SIZE));
        icons::paint(painter, icon_rect, info.icon, icon_color);
        return;
    }
    let mut x = rect.left() + MODE_SEGMENT_PADDING_X;
    let icon_min = pos2(x, rect.center().y - theme::ICON_SIZE / 2.0);
    let icon_rect = Rect::from_min_size(icon_min, Vec2::splat(theme::ICON_SIZE));
    icons::paint(painter, icon_rect, info.icon, icon_color);
    x = icon_rect.right() + MODE_ICON_GAP;
    let label = painter.layout_no_wrap(info.label.to_owned(), theme::medium(theme::UI_MD), text_color);
    let label_width = label.size().x;
    painter.galley(pos2(x, rect.center().y - label.size().y / 2.0), label, text_color);
    if !is_available {
        let badge_left = x + label_width + MODE_BADGE_GAP;
        paint_soon_badge(ui, pos2(badge_left, rect.center().y));
    }
}

/// Width of the kit's "Soon" badge (`Badge/soon`), measured the way `widgets::badge` lays it out.
fn soon_badge_width(ui: &Ui) -> f32 {
    let galley = ui.painter().layout_no_wrap("Soon".to_owned(), theme::medium(theme::UI_XS), Color32::PLACEHOLDER);
    galley.size().x + 12.0
}

/// Paints the "Soon" badge with its left edge at `left_center`, inside a segment that owns the hover.
// ponytail: a painted copy of `widgets::badge(BadgeKind::Soon)`, which allocates its own space; ask the kit for a
// `paint_badge(painter, rect, kind, text)` and use it here.
fn paint_soon_badge(ui: &Ui, left_center: egui::Pos2) {
    let palette = theme::palette();
    let width = soon_badge_width(ui);
    let rect = Rect::from_min_size(pos2(left_center.x, left_center.y - 8.0), vec2(width, 16.0));
    ui.painter().rect_filled(rect, 8.0, palette.bg_pressed);
    let font = theme::medium(theme::UI_XS);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, "Soon", font, palette.text_secondary);
}

// ---------------------------------------------------------------------------------------------------------------
// Right: people, notifications, Share, present, zoom, right-panel toggle (laid out right to left)
// ---------------------------------------------------------------------------------------------------------------

fn right_group(app: &mut FrankApp, ui: &mut Ui, is_compact: bool, actions: &mut Vec<Action>) {
    let inspector_tooltip = if app.show_inspector { "Hide the properties panel" } else { "Show the properties panel" };
    if sidebar_right_button(ui, app.show_inspector, inspector_tooltip).clicked() {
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
    if widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, None, "Share").clicked() {
        actions.push(Action::OpenShare);
    }
    if !is_compact {
        ui.add_space(GROUP_GAP);
        notifications_button(ui);
    }
    ui.add_space(GROUP_GAP);
    let max_shown = if is_compact { AVATARS_SHOWN_COMPACT } else { AVATARS_SHOWN };
    people(app, ui, max_shown);
}

/// The right-panel toggle, the kit's `IconButton/32` with the mirrored sidebar icon.
// ponytail: copies `widgets::icon_button`'s look because that takes an `Icon`; ask the kit for an icon button that
// takes an SVG (or a mirrored flag) and use it here.
fn sidebar_right_button(ui: &mut Ui, is_active: bool, tooltip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(theme::TOOL_BUTTON_SIZE), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), is_active, tooltip));
    if ui.is_rect_visible(rect) {
        let palette = theme::palette();
        let fill = if is_active || response.is_pointer_button_down_on() {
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
    response.on_hover_text(tooltip)
}

/// "100% ⌄": zoom in, out, to 100 %, to fit, to the selection, and the minimap (the same view changes as the
/// zoom pill and the live `view_set`).
fn zoom_menu(app: &FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let (rect, response) = ui.allocate_exact_size(vec2(ZOOM_BUTTON_WIDTH, CONTROL_HEIGHT), Sense::click());
    let response = response.on_hover_text("Zoom");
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
        widgets::icon_button(ui, Icon::Play, IconButtonSize::Large, false, "Present")
            .on_disabled_hover_text("Present: coming soon");
    });
}

/// Notifications, disabled: reminders show as notices in the corner, and there is no list of them to open yet.
// ponytail: enable when `reminders.rs` keeps a list of past notices to open from here (DR8.2, DR10.7).
fn notifications_button(ui: &mut Ui) {
    ui.add_enabled_ui(false, |ui| {
        widgets::icon_button(ui, Icon::Bell, IconButtonSize::Large, false, "Notifications")
            .on_disabled_hover_text("Notifications: coming soon. Reminders show in the bottom-right corner.");
    });
}

/// The compact bar's "⋮" menu: zoom and the minimap, then notifications and present (both "Soon").
fn overflow_menu(app: &FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let response = widgets::icon_button(ui, Icon::DotsThreeVertical, IconButtonSize::Large, false, "More");
    Popup::menu(&response).frame(widgets::menu_frame()).width(MENU_WIDTH).show(|ui| {
        ui.set_min_width(MENU_WIDTH);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        widgets::menu_header(ui, &format!("Zoom · {}", zoom_label(app.canvas.cam.zoom)));
        zoom_rows(app, ui, actions);
        menu_separator(ui);
        ui.add_enabled_ui(false, |ui| {
            widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::Bell), "Notifications", "Soon");
            widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::Play), "Present", "Soon");
        });
    });
}

/// The people of the workspace as an avatar stack (`AvatarStack`), their names on hover.
fn people(app: &FrankApp, ui: &mut Ui, max_shown: usize) {
    let people = &app.ws.people;
    let avatars: Vec<AvatarPerson> = people.iter().map(|person| avatar_of(people, person)).collect();
    let response = widgets::avatar_stack(ui, &avatars, AVATAR_DIAMETER, max_shown);
    response.on_hover_ui(|ui| {
        for person in people {
            ui.label(&person.name);
        }
    });
}

/// A person's avatar: up to two initials on a colour picked by their place in the people list.
fn avatar_of(people: &[Person], person: &Person) -> AvatarPerson {
    AvatarPerson { initials: initials(&person.name), color: person_color(people, person) }
}

/// "Sebastian Castro" → "SC", "ana" → "A", "" → "?".
fn initials(name: &str) -> String {
    let letters: String = name.split_whitespace().take(2).filter_map(|word| word.chars().next()).collect();
    if letters.is_empty() { "?".to_owned() } else { letters.to_uppercase() }
}

/// A person's colour, the solid palette colour at their place in the list (as the to-do chips pick it), in its
/// dark variant so the white initials keep their contrast.
// ponytail: the to-do chips' `person_fill` picks the light variant; share one helper once people get a colour of
// their own (DR10).
fn person_color(people: &[Person], person: &Person) -> Color32 {
    let position = people.iter().position(|known| known.id == person.id).unwrap_or(0);
    let mut solids = PALETTE.iter().filter(|entry| entry.group == PaletteGroup::Solid);
    let count = solids.clone().count().max(1);
    match solids.nth(position % count) {
        Some(entry) => theme::color(entry.dark, 1.0),
        None => theme::border_strong(),
    }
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

fn apply(app: &mut FrankApp, ctx: &egui::Context, action: Action) {
    match action {
        Action::Home => crate::dashboard::open(app),
        Action::NewProject => crate::dashboard::apply(app, crate::dashboard::Action::NewProject),
        Action::Import => {
            let rect = app.canvas.rect;
            let at = app.canvas.cam.to_world(rect, rect.center());
            crate::import::open_upload_dialog(app, at);
        }
        Action::Undo => app.undo(),
        Action::Redo => app.redo(),
        Action::ToggleTheme => toggle_theme(ctx),
        Action::ToggleProjects => app.show_projects = !app.show_projects,
        Action::ToggleInspector => app.show_inspector = !app.show_inspector,
        Action::OpenShare => with_state(|state| state.share.open(app)),
        Action::ZoomIn => zoom_by(app, ZOOM_STEP),
        Action::ZoomOut => zoom_by(app, 1.0 / ZOOM_STEP),
        Action::ZoomReset => app.canvas.set_zoom_centered(1.0),
        Action::ZoomFit => app.canvas.fit_requested = true,
        Action::ZoomSelection => app.canvas.view.fit_selection_requested = true,
        Action::ToggleMinimap => {
            let prefs = &mut app.canvas.view.prefs;
            prefs.is_minimap_shown = !prefs.is_minimap_shown;
        }
        Action::HideInterface => set_interface_hidden(app, true),
        Action::ShowInterface => set_interface_hidden(app, false),
    }
}

/// Zooms around the centre of the canvas; the camera clamps to its zoom range.
fn zoom_by(app: &mut FrankApp, factor: f32) {
    let zoom = app.canvas.cam.zoom * factor;
    app.canvas.set_zoom_centered(zoom);
}

/// Switches light and dark for this session.
// ponytail: stub until the kit's `toggle_theme(app, ctx)` lands (it also saves the preference); call it here then.
fn toggle_theme(ctx: &egui::Context) {
    let next = match theme::mode() {
        ThemeMode::Light => ThemeMode::Dark,
        ThemeMode::Dark => ThemeMode::Light,
    };
    theme::set_mode(ctx, next);
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::ids::PersonId;

    fn app(name: &str) -> FrankApp {
        let dir = std::env::temp_dir().join(format!("fc-topbar-{name}-{}", std::process::id()));
        FrankApp::new(Some(dir))
    }

    fn state() -> TopBarState {
        TopBarState { hidden: None, share: share::ShareState::CLOSED }
    }

    #[test]
    fn hiding_the_interface_closes_both_panels_and_showing_it_reopens_the_ones_that_were_open() {
        let mut app = app("hide");
        let mut state = state();
        app.show_projects = true;
        app.show_inspector = false;
        set_hidden(&mut state, &mut app, true);
        assert!(!app.show_projects && !app.show_inspector);
        assert!(state.hidden.is_some());
        set_hidden(&mut state, &mut app, false);
        assert!(app.show_projects, "the projects panel was open");
        assert!(!app.show_inspector, "the inspector was closed and stays closed");
        assert!(state.hidden.is_none());
    }

    #[test]
    fn hiding_twice_keeps_the_panels_of_the_first_time() {
        let mut app = app("hide-twice");
        let mut state = state();
        app.show_projects = true;
        set_hidden(&mut state, &mut app, true);
        set_hidden(&mut state, &mut app, true);
        set_hidden(&mut state, &mut app, false);
        assert!(app.show_projects);
    }

    #[test]
    fn a_panel_opened_while_hidden_stays_open_when_the_interface_comes_back() {
        let mut app = app("hide-agent");
        let mut state = state();
        app.show_projects = false;
        app.show_inspector = false;
        set_hidden(&mut state, &mut app, true);
        app.show_inspector = true; // an agent's view_set
        set_hidden(&mut state, &mut app, false);
        assert!(app.show_inspector);
        assert!(!app.show_projects);
    }

    #[test]
    fn initials_are_the_first_letters_of_two_words() {
        assert_eq!(initials("Sebastian Castro Vega"), "SC");
        assert_eq!(initials("ana"), "A");
        assert_eq!(initials("  "), "?");
    }

    #[test]
    fn a_person_keeps_one_colour_and_neighbours_differ() {
        let people = vec![
            Person { id: PersonId::LOCAL, name: "Me".into() },
            Person { id: PersonId(7), name: "Ana".into() },
        ];
        assert_eq!(person_color(&people, &people[0]), person_color(&people, &people[0]));
        assert_ne!(person_color(&people, &people[0]), person_color(&people, &people[1]));
    }

    #[test]
    fn zoom_reads_as_a_whole_percentage() {
        assert_eq!(zoom_label(1.0), "100%");
        assert_eq!(zoom_label(0.754), "75%");
    }

    #[test]
    fn only_draft_is_available() {
        let available_modes = MODES.iter().filter(|info| info.unavailable.is_none());
        let available: Vec<Mode> = available_modes.map(|info| info.mode).collect();
        assert_eq!(available, vec![Mode::Draft]);
    }
}
