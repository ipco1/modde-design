//! Home's top bar (pen `HomeTopBar`, H-01..H-06): the app's mark and name (back to the board), the search field
//! that opens the search box under it (Ctrl+K, H-06), New project, the theme toggle, notifications and the user.

use super::Action;
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme::{self, ThemeMode};
use crate::widgets::{self, AvatarPerson, ButtonKind, ButtonSize, IconButtonSize, TooltipExt};
use eframe::egui::{self, Align, Align2, Layout, Rect, Sense, Ui, UiBuilder, Vec2, pos2, vec2};
use fc_core::color::palette::{PALETTE, PaletteGroup};
use fc_core::ids::PersonId;

const BAR_PADDING_X: f32 = 16.0;
/// The app mark (pen `Brand/mark`) and the diamond inside it.
const LOGO_SIZE: f32 = 24.0;
const LOGO_GLYPH_SIZE: f32 = 14.0;
const LOGO_NAME_GAP: f32 = 8.0;
// ponytail: the pen says "Nombre de la app"; the name is the project's working title.
const APP_NAME: &str = "Frankencanvas";
/// The search field (pen: 480 × 32), centred on the bar when it fits.
const SEARCH_WIDTH: f32 = 480.0;
const SEARCH_HEIGHT: f32 = 32.0;
/// Narrower than this, the field gives way to a search icon button.
const SEARCH_MIN_WIDTH: f32 = 200.0;
const SEARCH_PADDING_X: f32 = 10.0;
const SEARCH_ICON_GAP: f32 = 8.0;
/// Between the bar's groups and the search field.
const GROUP_GAP: f32 = 24.0;
/// Between the icon buttons on the right.
const BUTTON_GAP: f32 = 8.0;
const AVATAR_DIAMETER: f32 = 24.0;

/// Draws the bar into `ui`, which covers the bar's rect.
pub(super) fn show(app: &mut FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let bar = ui.max_rect();
    ui.painter().rect_filled(bar, 0.0, theme::bg_panel());
    let inner = bar.shrink2(vec2(BAR_PADDING_X, 0.0));

    let mut right = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::right_to_left(Align::Center)));
    right.spacing_mut().item_spacing.x = BUTTON_GAP;
    user_avatar(app, &mut right);
    notifications(&mut right);
    theme_toggle(app, &mut right);
    let new_project = widgets::button(&mut right, ButtonKind::Primary, ButtonSize::Medium, Some(Icon::Plus), "New project");
    if new_project.clicked() {
        actions.push(Action::NewProject);
    }
    let right_edge = right.min_rect().left();

    let brand_edge = brand(ui, inner, actions);
    let room = egui::Rangef::new(brand_edge + GROUP_GAP, right_edge - GROUP_GAP);
    search(app, ui, bar, room, actions);
}

/// The mark and the app's name; a click goes back to the board. Returns the x where it ends.
fn brand(ui: &mut Ui, inner: Rect, actions: &mut Vec<Action>) -> f32 {
    let name = ui.painter().layout_no_wrap(APP_NAME.to_owned(), theme::semibold(theme::UI_LG), theme::text_primary());
    let width = LOGO_SIZE + LOGO_NAME_GAP + name.size().x;
    let rect = Rect::from_min_size(pos2(inner.left(), inner.center().y - LOGO_SIZE / 2.0), vec2(width, LOGO_SIZE));
    let response = ui.allocate_rect(rect, Sense::click()).tooltip("Back to the board (Esc)");
    let logo = Rect::from_min_size(rect.min, Vec2::splat(LOGO_SIZE));
    paint_logo(ui.painter(), logo);
    let name_pos = pos2(logo.right() + LOGO_NAME_GAP, rect.center().y - name.size().y / 2.0);
    ui.painter().galley(name_pos, name, theme::text_primary());
    widgets::focus_ring(ui, &response, rect, theme::RADIUS_SM);
    if response.clicked() {
        actions.push(Action::Close);
    }
    rect.right()
}

/// The app mark (pen `Brand/mark`): a dark rounded square with a diamond, inverted in dark mode.
// ponytail: the same mark the board screen's top bar draws; share one painter once the brand pass lands.
fn paint_logo(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(rect, theme::RADIUS_SM, theme::text_primary());
    let glyph = Rect::from_center_size(rect.center(), Vec2::splat(LOGO_GLYPH_SIZE));
    icons::paint(painter, glyph, Icon::Diamond, theme::bg_panel());
}

/// "Search projects (Ctrl+K)": looks like a search field and opens the search box over it. The box reads the
/// field's rect to sit exactly on it (H-06).
fn search(app: &mut FrankApp, ui: &mut Ui, bar: Rect, room: egui::Rangef, actions: &mut Vec<Action>) {
    let width = SEARCH_WIDTH.min(room.span());
    if width < SEARCH_MIN_WIDTH {
        app.search_ui.set_home_field(None);
        let rect = Rect::from_center_size(pos2(room.max - 16.0, bar.center().y), Vec2::splat(theme::TOOL_BUTTON_SIZE));
        let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
        if widgets::icon_button(&mut child, Icon::MagnifyingGlass, IconButtonSize::Large, false, "Search (Ctrl+K)")
            .clicked()
        {
            actions.push(Action::OpenSearch);
        }
        return;
    }
    let center_x = bar.center().x.clamp(room.min + width / 2.0, room.max - width / 2.0);
    let rect = Rect::from_center_size(pos2(center_x, bar.center().y), vec2(width, SEARCH_HEIGHT));
    app.search_ui.set_home_field(Some(rect));
    let response = ui.allocate_rect(rect, Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::SearchInput, true, "Search projects"));
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_MD, theme::bg_input());
    if response.hovered() {
        painter.rect_filled(rect, theme::RADIUS_MD, theme::bg_hover());
    }
    widgets::focus_ring(ui, &response, rect, theme::RADIUS_MD);
    let icon_rect = Rect::from_min_size(
        pos2(rect.left() + SEARCH_PADDING_X, rect.center().y - theme::ICON_SIZE / 2.0),
        Vec2::splat(theme::ICON_SIZE),
    );
    icons::paint(painter, icon_rect, Icon::MagnifyingGlass, theme::icon_secondary());
    let text_pos = pos2(icon_rect.right() + SEARCH_ICON_GAP, rect.center().y);
    let font = theme::regular(theme::UI_MD);
    let text = painter.text(text_pos, Align2::LEFT_CENTER, "Search projects", font.clone(), theme::text_secondary());
    let hint_pos = pos2(text.right() + SEARCH_ICON_GAP, rect.center().y);
    painter.text(hint_pos, Align2::LEFT_CENTER, "(Ctrl+K)", font, theme::text_secondary());
    if response.on_hover_cursor(egui::CursorIcon::Text).clicked() {
        actions.push(Action::OpenSearch);
    }
}

/// The moon (to dark) or the sun (to light). The choice is the user's preference, saved outside the project.
fn theme_toggle(app: &mut FrankApp, ui: &mut Ui) {
    let (icon, tooltip) = match theme::mode() {
        ThemeMode::Light => (Icon::Moon, "Dark theme"),
        ThemeMode::Dark => (Icon::Sun, "Light theme"),
    };
    if widgets::icon_button(ui, icon, IconButtonSize::Large, false, tooltip).clicked() {
        let ctx = ui.ctx().clone();
        crate::prefs::toggle_theme(app, &ctx);
    }
}

/// Notifications need other people's activity (DR10), so the bell is disabled.
// ponytail: disabled with "Soon" until there are notifications to list.
fn notifications(ui: &mut Ui) {
    ui.add_enabled_ui(false, |ui| {
        widgets::icon_button(ui, Icon::Bell, IconButtonSize::Large, false, "Notifications are coming soon");
    });
}

/// The local person's avatar. There are no accounts yet, so it only says who "you" are on this computer.
fn user_avatar(app: &FrankApp, ui: &mut Ui) {
    let name = app.ws.people.iter().find(|person| person.id == PersonId::LOCAL).map_or("Me", |person| &person.name);
    let person = AvatarPerson { initials: initials(name), color: local_person_color() };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(AVATAR_DIAMETER), Sense::hover());
    widgets::paint_avatar(ui.painter(), rect.center(), AVATAR_DIAMETER, &person);
    response.tooltip(&format!("{name}, on this computer. Accounts are coming soon"));
}

/// "Sebastian Castro" → "SC", "Me" → "M", "" → "?".
pub(super) fn initials(name: &str) -> String {
    let letters: String = name.split_whitespace().take(2).filter_map(|word| word.chars().next()).collect();
    if letters.is_empty() { "?".to_owned() } else { letters.to_uppercase() }
}

/// The local person's colour: the first solid of the palette, in its dark variant so white initials read on it
/// (the board screen's avatar stack gives the first person the same one).
// ponytail: a copy of the top bar's `person_color` for the first person; share one helper once people get a colour
// of their own (DR10).
pub(super) fn local_person_color() -> egui::Color32 {
    match PALETTE.iter().find(|entry| entry.group == PaletteGroup::Solid) {
        Some(entry) => theme::color(entry.dark, 1.0),
        None => theme::border_strong(),
    }
}
