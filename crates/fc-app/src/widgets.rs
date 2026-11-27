//! Shared chrome components from the interface kit (`kiroween thing.pen`, frame `03 · Componentes base`).
//!
//! This file has buttons, icon and tool buttons, switch, badges, avatars, panel sections, property rows, menu rows,
//! separators and the frames. The rest is split by topic and re-exported here, so every component is
//! `widgets::<name>`:
//! - `fields`: `Input` (text, prefix, unit, search), `NumberInput`, `select`, `color_chip`, `color_field`.
//! - `choices`: `checkbox`, `radio`, `segmented`, `tabs`, `slider`.
//! - `hints`: kit tooltips (`TooltipExt::tooltip`, `tooltip_with_shortcut`) and `shortcut_keys`.
//! - `surfaces`: `empty_state`, `popover_frame`, `modal_title_bar`, `modal_footer`, `collapsible_section`,
//!   `skeleton_block`.
//!
//! Toasts live in `toast.rs` and the banner under the top bar in `banner.rs`.
//!
//! Every UI module builds its chrome from these, so equal things look equal. Colours and sizes come from `theme.rs`.
//! Each function allocates its own space and returns the `Response`; the caller adds a tooltip with
//! `.tooltip(..)` (dark, as the kit) unless the function takes one. Nothing here changes the model.

#![expect(dead_code, reason = "the interface pass is switching the UI modules to these components")]

mod choices;
mod fields;
mod hints;
mod surfaces;

#[expect(unused_imports, reason = "the UI modules switch to these as the interface pass lands; drop this then")]
pub use choices::*;
pub use fields::*;
pub use hints::*;
#[expect(unused_imports, reason = "the UI modules switch to these as the interface pass lands; drop this then")]
pub use surfaces::*;

use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};

/// Height of a medium button (`Button/*/md`).
pub const BUTTON_HEIGHT_MD: f32 = 32.0;
/// Height of a small button (`Button/*/sm`).
pub const BUTTON_HEIGHT_SM: f32 = 24.0;
/// Inner padding left and right of a button label, medium and small.
const BUTTON_PADDING_X_MD: f32 = 12.0;
const BUTTON_PADDING_X_SM: f32 = 8.0;
/// Gap between a button's leading icon and its label.
const BUTTON_ICON_GAP: f32 = 6.0;
/// Switch track size (`switch/*`).
const SWITCH_SIZE: Vec2 = vec2(28.0, 16.0);
/// Height of a badge pill (`Badge/*`).
const BADGE_HEIGHT: f32 = 16.0;
/// Height of a menu row (`MenuItem/*`).
pub const MENU_ROW_HEIGHT: f32 = 28.0;
/// Height of a panel property row (`PropertyRow/*`).
pub const PROPERTY_ROW_HEIGHT: f32 = 28.0;
/// Height of a panel section header (`PanelSection/*`).
pub const SECTION_HEADER_HEIGHT: f32 = 32.0;
/// Panel content inset left and right (`PanelSection`).
pub const PANEL_INSET: f32 = 16.0;

// ---------------------------------------------------------------------------------------------------------------
// Buttons
// ---------------------------------------------------------------------------------------------------------------

/// Which button of the kit (`Button/<kind>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// The one accent action of a view: Compartir, Crear, Nuevo proyecto.
    Primary,
    /// Neutral filled action: Cancelar.
    Secondary,
    /// Text-only action in bars and panels.
    Ghost,
    /// Destructive confirmation: Borrar, Mover a la papelera.
    Danger,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonSize {
    Small,
    Medium,
}

impl ButtonSize {
    fn height(self) -> f32 {
        match self {
            ButtonSize::Small => BUTTON_HEIGHT_SM,
            ButtonSize::Medium => BUTTON_HEIGHT_MD,
        }
    }

    fn padding_x(self) -> f32 {
        match self {
            ButtonSize::Small => BUTTON_PADDING_X_SM,
            ButtonSize::Medium => BUTTON_PADDING_X_MD,
        }
    }

    fn font_size(self) -> f32 {
        match self {
            ButtonSize::Small => theme::UI_SM,
            ButtonSize::Medium => theme::UI_MD,
        }
    }
}

/// Fill, hairline and label colour of a button in its current state (`Button/<kind>`, default · hover · pressed ·
/// disabled). Only `Secondary` has a hairline.
fn button_colors(kind: ButtonKind, response: &Response, is_enabled: bool) -> (Color32, Color32) {
    let (fill, _, text) = button_look(kind, response, is_enabled);
    (fill, text)
}

fn button_look(kind: ButtonKind, response: &Response, is_enabled: bool) -> (Color32, Option<Color32>, Color32) {
    let palette = theme::palette();
    let is_pressed = response.is_pointer_button_down_on();
    let is_hovered = response.hovered();
    if !is_enabled {
        return match kind {
            ButtonKind::Primary | ButtonKind::Danger => (palette.bg_pressed, None, palette.text_tertiary),
            ButtonKind::Secondary => (Color32::TRANSPARENT, Some(palette.border_default), palette.text_tertiary),
            ButtonKind::Ghost => (Color32::TRANSPARENT, None, palette.text_tertiary),
        };
    }
    match kind {
        ButtonKind::Primary => {
            let fill = pick(is_pressed, is_hovered, palette.accent_pressed, palette.accent_hover, palette.accent);
            (fill, None, palette.text_on_accent)
        }
        ButtonKind::Danger => {
            let pressed = darken(palette.danger, DANGER_PRESSED_DARKEN);
            let hovered = darken(palette.danger, DANGER_HOVER_DARKEN);
            (pick(is_pressed, is_hovered, pressed, hovered, palette.danger), None, palette.text_on_accent)
        }
        ButtonKind::Secondary => {
            let fill = pick(is_pressed, is_hovered, palette.bg_pressed, palette.bg_hover, Color32::TRANSPARENT);
            (fill, Some(palette.border_default), palette.text_primary)
        }
        ButtonKind::Ghost => {
            let fill = pick(is_pressed, is_hovered, palette.bg_pressed, palette.bg_hover, Color32::TRANSPARENT);
            (fill, None, palette.text_primary)
        }
    }
}

/// How much darker the danger fill gets on hover and while pressed (the pen has no `danger/hover` variable).
const DANGER_HOVER_DARKEN: f32 = 0.1;
const DANGER_PRESSED_DARKEN: f32 = 0.2;

/// `color` moved `amount` (0..=1) of the way to black, for hover and pressed tones of a solid fill.
fn darken(color: Color32, amount: f32) -> Color32 {
    color.lerp_to_gamma(Color32::BLACK, amount)
}

fn pick(is_pressed: bool, is_hovered: bool, pressed: Color32, hovered: Color32, idle: Color32) -> Color32 {
    if is_pressed {
        return pressed;
    }
    if is_hovered {
        return hovered;
    }
    idle
}

/// A text button with an optional leading icon (`Button/<kind>/<size>`). Disabled when the `Ui` is disabled.
pub fn button(ui: &mut Ui, kind: ButtonKind, size: ButtonSize, icon: Option<Icon>, label: &str) -> Response {
    let font = theme::medium(size.font_size());
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, Color32::PLACEHOLDER);
    let icon_width = if icon.is_some() { theme::ICON_SIZE + BUTTON_ICON_GAP } else { 0.0 };
    let width = size.padding_x() * 2.0 + icon_width + galley.size().x;
    let (rect, response) = ui.allocate_exact_size(vec2(width, size.height()), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let (fill, hairline, text_color) = button_look(kind, &response, ui.is_enabled());
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_MD, fill);
    if let Some(hairline) = hairline {
        painter.rect_stroke(rect, theme::RADIUS_MD, Stroke::new(1.0, hairline), StrokeKind::Inside);
    }
    focus_ring(ui, &response, rect, theme::RADIUS_MD);
    let mut x = rect.left() + size.padding_x();
    if let Some(icon) = icon {
        let icon_top = rect.center().y - theme::ICON_SIZE / 2.0;
        let icon_rect = Rect::from_min_size(pos2(x, icon_top), Vec2::splat(theme::ICON_SIZE));
        icons::paint(painter, icon_rect, icon, text_color);
        x += icon_width;
    }
    painter.galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, text_color);
    response
}

/// Size of an icon-only button: 24 in panels and bars (`IconButton/24`), 32 for the top bar (`IconButton/32`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconButtonSize {
    Small,
    Large,
}

impl IconButtonSize {
    fn side(self) -> f32 {
        match self {
            IconButtonSize::Small => theme::ICON_BUTTON_SIZE,
            IconButtonSize::Large => theme::TOOL_BUTTON_SIZE,
        }
    }
}

/// Icon-only button (`IconButton`): a 16 px icon in a 24 or 32 px square, `radius/sm`. `is_active` marks a
/// toggled-on state (a panel that is open): pressed fill, as the top bar's panel toggles in the pen. Always pass a
/// tooltip: icon-only controls need a name. Disabled when the `Ui` is; the tooltip still shows then.
pub fn icon_button(ui: &mut Ui, icon: Icon, size: IconButtonSize, is_active: bool, tooltip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size.side()), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), is_active, tooltip));
    if ui.is_rect_visible(rect) {
        paint_icon_button(ui, rect, &response, icon, is_active);
    }
    response.tooltip(tooltip)
}

/// Icon button that opens a menu (`IconButton/menu yes`): the small marker in the bottom-right corner says so.
/// `is_open` keeps it pressed while its menu is open.
pub fn icon_menu_button(ui: &mut Ui, icon: Icon, size: IconButtonSize, is_open: bool, tooltip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size.side()), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::ComboBox, ui.is_enabled(), is_open, tooltip));
    if ui.is_rect_visible(rect) {
        let color = paint_icon_button(ui, rect, &response, icon, is_open);
        paint_flyout_marker(ui.painter(), rect, color);
    }
    response.tooltip(tooltip)
}

/// Paints an icon button's fill, focus ring and icon; returns the icon colour.
fn paint_icon_button(ui: &Ui, rect: Rect, response: &Response, icon: Icon, is_active: bool) -> Color32 {
    let palette = theme::palette();
    let is_enabled = ui.is_enabled();
    let is_pressed = response.is_pointer_button_down_on();
    let fill = if !is_enabled {
        Color32::TRANSPARENT
    } else {
        pick(is_active || is_pressed, response.hovered(), palette.bg_pressed, palette.bg_hover, Color32::TRANSPARENT)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_SM, fill);
    focus_ring(ui, response, rect, theme::RADIUS_SM);
    let color = if is_enabled { palette.icon_default } else { palette.icon_disabled };
    icons::paint(painter, Rect::from_center_size(rect.center(), Vec2::splat(theme::ICON_SIZE)), icon, color);
    color
}

/// The 4 px triangle in the bottom-right corner of a button that opens a menu or a flyout.
fn paint_flyout_marker(painter: &egui::Painter, rect: Rect, color: Color32) {
    let corner = rect.right_bottom() + vec2(-FLYOUT_MARKER_INSET, -FLYOUT_MARKER_INSET);
    let points = vec![
        corner,
        corner + vec2(-FLYOUT_MARKER_SIZE, 0.0),
        corner + vec2(0.0, -FLYOUT_MARKER_SIZE),
    ];
    painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
}

/// Size of the flyout triangle and its distance from the button's corner.
const FLYOUT_MARKER_SIZE: f32 = 4.0;
const FLYOUT_MARKER_INSET: f32 = 4.0;

/// Canvas tool button (`ToolButton`, 32×32). The active tool is an accent fill with a white icon.
/// `has_flyout` draws the small caret of a tool group that opens a flyout.
pub fn tool_button(ui: &mut Ui, icon: Icon, is_active: bool, has_flyout: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(theme::TOOL_BUTTON_SIZE), Sense::click_and_drag());
    if ui.is_rect_visible(rect) {
        paint_tool_button(ui, rect, &response, icon, is_active, has_flyout);
    }
    response
}

/// Paints a tool button into an already allocated `rect` (for bars that lay out their own hit areas).
pub fn paint_tool_button(ui: &Ui, rect: Rect, response: &Response, icon: Icon, is_active: bool, has_flyout: bool) {
    let palette = theme::palette();
    let is_pressed = response.is_pointer_button_down_on();
    let (fill, color) = if is_active {
        (palette.accent, palette.icon_on_accent)
    } else if is_pressed {
        (palette.bg_pressed, palette.icon_default)
    } else if response.hovered() {
        (palette.bg_hover, palette.icon_default)
    } else {
        (Color32::TRANSPARENT, palette.icon_default)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_MD, fill);
    focus_ring(ui, response, rect, theme::RADIUS_MD);
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(theme::ICON_SIZE_LG));
    icons::paint(painter, icon_rect, icon, color);
    if has_flyout {
        paint_flyout_marker(painter, rect, color);
    }
}

/// Draws the 2 px accent focus ring outside `rect` while the widget has keyboard focus.
pub fn focus_ring(ui: &Ui, response: &Response, rect: Rect, radius: u8) {
    if !response.has_focus() {
        return;
    }
    let ring = rect.expand(theme::FOCUS_RING_OFFSET);
    let stroke = Stroke::new(theme::FOCUS_RING_WIDTH, theme::accent());
    ui.painter().rect_stroke(ring, radius, stroke, StrokeKind::Outside);
}

// ---------------------------------------------------------------------------------------------------------------
// Toggles and badges
// ---------------------------------------------------------------------------------------------------------------

/// Switch with a label on its right (`switch/*`). Returns the response of the whole row; `changed()` is set when
/// the value flips. The caller turns the change into a Command when it edits the model.
pub fn switch(ui: &mut Ui, is_on: &mut bool, label: &str) -> Response {
    let font = theme::regular(theme::UI_MD);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, theme::text_primary());
    let gap = if label.is_empty() { 0.0 } else { 8.0 };
    let width = SWITCH_SIZE.x + gap + galley.size().x;
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, theme::FIELD_HEIGHT), Sense::click());
    if response.clicked() {
        *is_on = !*is_on;
        response.mark_changed();
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, ui.is_enabled(), *is_on, label));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let palette = theme::palette();
    let is_enabled = ui.is_enabled();
    let track = Rect::from_min_size(pos2(rect.left(), rect.center().y - SWITCH_SIZE.y / 2.0), SWITCH_SIZE);
    let track_fill = match (is_enabled, *is_on) {
        (false, _) => palette.bg_pressed,
        (true, true) => palette.accent,
        (true, false) => palette.border_strong,
    };
    let text_color = if is_enabled { palette.text_primary } else { palette.text_tertiary };
    let painter = ui.painter();
    painter.rect_filled(track, CornerRadius::same(8), track_fill);
    let knob_x = if *is_on { track.right() - 8.0 } else { track.left() + 8.0 };
    // The knob is white in both themes, like the text on the accent.
    painter.circle_filled(pos2(knob_x, track.center().y), 6.0, palette.text_on_accent);
    focus_ring(ui, &response, track, 8);
    let text_pos = pos2(track.right() + gap, rect.center().y - galley.size().y / 2.0);
    painter.galley(text_pos, galley, text_color);
    response
}

/// Which badge of the kit (`Badge/*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadgeKind {
    /// "Pronto": a feature that isn't available yet.
    Soon,
    /// "Beta".
    Beta,
    /// A count, accent filled.
    Count,
}

/// A small pill label. Returns its response for tooltips.
pub fn badge(ui: &mut Ui, kind: BadgeKind, text: &str) -> Response {
    let palette = theme::palette();
    let (fill, color) = match kind {
        BadgeKind::Soon => (palette.bg_pressed, palette.text_secondary),
        BadgeKind::Beta => (palette.accent_subtle, palette.accent_text),
        BadgeKind::Count => (palette.accent, palette.text_on_accent),
    };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), theme::medium(theme::UI_XS), color);
    // A one-digit count is a circle; longer text grows the pill.
    let size = vec2((galley.size().x + 12.0).max(BADGE_HEIGHT), BADGE_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), fill);
    painter.galley(rect.center() - galley.size() / 2.0, galley, color);
    response
}

/// A status pill (`StatusBadge`): a dot in the status colour and its name, on a faint fill. Used for project status.
/// `color` is the status colour (content, so it stays as given).
pub fn status_badge(ui: &mut Ui, color: Color32, text: &str) -> Response {
    let text_color = theme::text_secondary();
    let galley = ui.painter().layout_no_wrap(text.to_owned(), theme::regular(theme::UI_XS), text_color);
    let size = vec2(STATUS_DOT_X + STATUS_TEXT_GAP + galley.size().x + STATUS_PADDING_X, BADGE_HEIGHT + 2.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_SM, theme::bg_hover());
    let dot = pos2(rect.left() + STATUS_DOT_X, rect.center().y);
    painter.circle_filled(dot, STATUS_DOT_RADIUS, color);
    let text_pos = pos2(dot.x + STATUS_TEXT_GAP, rect.center().y - galley.size().y / 2.0);
    painter.galley(text_pos, galley, text_color);
    response
}

/// Status pill layout: the dot's centre from the left edge, its radius, the gap to the name, the right padding.
const STATUS_DOT_X: f32 = 8.0;
const STATUS_DOT_RADIUS: f32 = 3.0;
const STATUS_TEXT_GAP: f32 = 6.0;
const STATUS_PADDING_X: f32 = 6.0;

// ---------------------------------------------------------------------------------------------------------------
// People
// ---------------------------------------------------------------------------------------------------------------

/// One person for an avatar: their initials and their colour (people colour is content, not chrome).
#[derive(Clone, Debug)]
pub struct AvatarPerson {
    pub initials: String,
    pub color: Color32,
}

/// Paints a round avatar with initials (`Avatar/initials/<size>`) centred on `center`. `diameter` is 20, 24 or 32.
pub fn paint_avatar(painter: &egui::Painter, center: egui::Pos2, diameter: f32, person: &AvatarPerson) {
    let radius = diameter / 2.0;
    painter.circle(center, radius, person.color, Stroke::new(1.5, theme::bg_panel()));
    let font_size = if diameter <= 20.0 { 9.0 } else { theme::UI_XS };
    // Initials are white on the person's colour in both themes (the people palette is picked for it).
    let font = theme::semibold(font_size);
    painter.text(center, Align2::CENTER_CENTER, &person.initials, font, theme::text_on_accent());
}

/// Overlapping avatars (`AvatarStack`): up to `max_shown`, then a grey "+N".
pub fn avatar_stack(ui: &mut Ui, people: &[AvatarPerson], diameter: f32, max_shown: usize) -> Response {
    let shown = people.len().min(max_shown);
    let extra = people.len() - shown;
    let step = diameter * 0.7;
    let slots = shown + usize::from(extra > 0);
    let width = if slots == 0 { 0.0 } else { diameter + step * (slots - 1) as f32 };
    let (rect, response) = ui.allocate_exact_size(vec2(width, diameter), Sense::hover());
    let painter = ui.painter();
    for (index, person) in people.iter().take(shown).enumerate() {
        let center = pos2(rect.left() + diameter / 2.0 + step * index as f32, rect.center().y);
        paint_avatar(painter, center, diameter, person);
    }
    if extra > 0 {
        let more = AvatarPerson { initials: format!("+{extra}"), color: theme::border_strong() };
        let center = pos2(rect.left() + diameter / 2.0 + step * shown as f32, rect.center().y);
        paint_avatar(painter, center, diameter, &more);
    }
    response
}

// ---------------------------------------------------------------------------------------------------------------
// Panels and menus
// ---------------------------------------------------------------------------------------------------------------

/// Panel section header (`PanelSection`): semibold title on the left, an optional trailing icon action on the
/// right (for example a "+"). Returns the trailing action's response when there is one.
pub fn section_header(ui: &mut Ui, title: &str, action: Option<(Icon, &str)>) -> Option<Response> {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, SECTION_HEADER_HEIGHT), Sense::hover());
    let painter = ui.painter();
    let text_pos = pos2(rect.left(), rect.center().y);
    painter.text(text_pos, Align2::LEFT_CENTER, title, theme::semibold(theme::UI_SM), theme::text_primary());
    let (icon, tooltip) = action?;
    let button_rect =
        Rect::from_center_size(pos2(rect.right() - theme::ICON_BUTTON_SIZE / 2.0, rect.center().y), Vec2::splat(24.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(button_rect));
    Some(icon_button(&mut child, icon, IconButtonSize::Small, false, tooltip))
}

/// Property row (`PropertyRow`): a secondary label in the first third, then `add` fills the rest.
pub fn property_row<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.set_min_height(PROPERTY_ROW_HEIGHT);
        let label_width = (ui.available_width() / 3.0).max(56.0);
        let (rect, _) = ui.allocate_exact_size(vec2(label_width, PROPERTY_ROW_HEIGHT), Sense::hover());
        let font = theme::regular(theme::UI_SM);
        let text_pos = pos2(rect.left(), rect.center().y);
        ui.painter().text(text_pos, Align2::LEFT_CENTER, label, font, theme::text_secondary());
        add(ui)
    })
    .inner
}

/// Full-width hairline between panel sections.
pub fn separator(ui: &mut Ui) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(1.0, theme::border()));
}

/// Vertical hairline between groups in a bar, `height` tall.
pub fn vertical_separator(ui: &mut Ui, height: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(9.0, height), Sense::hover());
    ui.painter().vline(rect.center().x, rect.y_range(), Stroke::new(1.0, theme::border()));
}

/// What a menu row looks like (`MenuItem/<kind>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuRowKind {
    Default,
    /// Shows a check mark in the icon slot.
    Checked,
    /// Shows a caret on the right; the caller opens the submenu.
    Submenu,
    /// Red label: destructive actions.
    Danger,
}

/// One menu row: optional icon, label, and a shortcut hint on the right (`MenuItem`). 28 tall, full width.
pub fn menu_row(ui: &mut Ui, kind: MenuRowKind, icon: Option<Icon>, label: &str, shortcut: &str) -> Response {
    let width = ui.available_width().max(160.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, MENU_ROW_HEIGHT), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let palette = theme::palette();
    let painter = ui.painter();
    if response.hovered() && ui.is_enabled() {
        painter.rect_filled(rect, theme::RADIUS_SM, palette.bg_hover);
    }
    let text_color = match (ui.is_enabled(), kind) {
        (false, _) => palette.text_tertiary,
        (true, MenuRowKind::Danger) => palette.danger,
        (true, MenuRowKind::Default | MenuRowKind::Checked | MenuRowKind::Submenu) => palette.text_primary,
    };
    let icon_color = match (ui.is_enabled(), kind) {
        (false, _) => palette.icon_disabled,
        (true, MenuRowKind::Danger) => palette.danger,
        (true, MenuRowKind::Default | MenuRowKind::Checked | MenuRowKind::Submenu) => palette.icon_default,
    };
    let shortcut_color = if ui.is_enabled() { palette.text_secondary } else { palette.text_tertiary };
    let icon_rect = Rect::from_center_size(pos2(rect.left() + 16.0, rect.center().y), Vec2::splat(theme::ICON_SIZE));
    match (kind, icon) {
        (MenuRowKind::Checked, _) => icons::paint(painter, icon_rect, Icon::Check, icon_color),
        (_, Some(icon)) => icons::paint(painter, icon_rect, icon, icon_color),
        (_, None) => {}
    }
    let label_pos = pos2(rect.left() + 32.0, rect.center().y);
    painter.text(label_pos, Align2::LEFT_CENTER, label, theme::regular(theme::UI_MD), text_color);
    let right = pos2(rect.right() - 8.0, rect.center().y);
    if kind == MenuRowKind::Submenu {
        let caret_rect = Rect::from_center_size(right - vec2(6.0, 0.0), Vec2::splat(12.0));
        icons::paint(painter, caret_rect, Icon::CaretRight, palette.icon_secondary);
    } else if !shortcut.is_empty() {
        painter.text(right, Align2::RIGHT_CENTER, shortcut, theme::regular(theme::UI_SM), shortcut_color);
    }
    response
}

/// Small caps-less group title inside a menu (`MenuHeader`).
pub fn menu_header(ui: &mut Ui, title: &str) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
    let pos = pos2(rect.left() + 8.0, rect.center().y);
    ui.painter().text(pos, Align2::LEFT_CENTER, title, theme::medium(theme::UI_XS), theme::text_secondary());
}

/// Hairline between groups of menu rows (`MenuSeparator`), with 4 px above and below.
pub fn menu_separator(ui: &mut Ui) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, MENU_SEPARATOR_HEIGHT), Sense::hover());
    let x_range = egui::Rangef::new(rect.left() - 4.0, rect.right() + 4.0);
    ui.painter().hline(x_range, rect.center().y, Stroke::new(1.0, theme::border()));
}

/// Height of a menu separator: the hairline and 4 px on each side.
const MENU_SEPARATOR_HEIGHT: f32 = 9.0;

/// The frame for menus (`Menu`): elevated fill, hairline, `radius/md`, `shadow/sm`, 4 px padding. Popovers use
/// [`popover_frame`].
pub fn menu_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::bg_elevated())
        .stroke(Stroke::new(1.0, theme::border()))
        .corner_radius(theme::RADIUS_MD)
        .shadow(theme::shadow_sm())
        .inner_margin(egui::Margin::same(4))
}

/// The frame for modals: elevated fill, `radius/xl`, `shadow/lg`, 24 px padding.
pub fn modal_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::bg_elevated())
        .stroke(Stroke::new(1.0, theme::border()))
        .corner_radius(theme::RADIUS_XL)
        .shadow(theme::shadow_lg())
        .inner_margin(egui::Margin::same(24))
}

/// A docked side panel or bar: panel fill, no radius, no shadow (the pen docks panels against the window edges and
/// separates them from the canvas with one hairline, which the caller's `egui::Panel` draws).
pub fn docked_frame() -> egui::Frame {
    egui::Frame::new().fill(theme::bg_panel()).inner_margin(egui::Margin::ZERO)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_primary_button_is_the_accent_until_disabled() {
        let ctx = egui::Context::default();
        let mut colors = None;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let response = ui.allocate_response(vec2(10.0, 10.0), Sense::click());
            colors = Some((
                button_colors(ButtonKind::Primary, &response, true),
                button_colors(ButtonKind::Primary, &response, false),
            ));
        });
        output.textures_delta.clear(); // no renderer in tests
        let ((enabled_fill, enabled_text), (disabled_fill, _)) = colors.expect("the frame ran");
        assert_eq!(enabled_fill, theme::accent());
        assert_eq!(enabled_text, theme::palette().text_on_accent);
        assert_ne!(disabled_fill, theme::accent());
    }

    #[test]
    fn an_avatar_stack_shows_a_plus_count_past_its_limit() {
        let ctx = egui::Context::default();
        let people: Vec<AvatarPerson> =
            (0..5).map(|_| AvatarPerson { initials: "SC".into(), color: Color32::RED }).collect();
        let mut width = 0.0;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            width = avatar_stack(ui, &people, 24.0, 3).rect.width();
        });
        output.textures_delta.clear(); // no renderer in tests
        // Three avatars and the "+2" pill, each 70% of the previous one's width further right.
        assert!((width - (24.0 + 24.0 * 0.7 * 3.0)).abs() < 0.5, "width was {width}");
    }
}
