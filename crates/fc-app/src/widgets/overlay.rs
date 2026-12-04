//! Dark menus (pen `ContextMenu` / `MenuItem` / `MenuSeparator` / `MenuHeader`, rules in
//! `docs/design/menus-and-bars.md`): menus are dark in both themes, like Figma's. A 240 px surface with radius 12
//! and 8 px padding; 24 px rows with an 11 px Medium label, the shortcut on the right in the secondary grey, no
//! icons; the hovered row is filled with the accent.
//!
//! A menu turns dark with [`menu_frame`] and [`menu_style`] on its `Popup`. The style carries over to its submenus,
//! and the shared rows (`widgets::menu_row`, `menu_header`, `menu_separator`) see it through [`is_dark_menu`], so
//! a menu built from them needs nothing else. egui's own widgets inside it (a label, a checkbox) get light text from
//! the style.

use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, Align2, Color32, Rect, Response, Sense, Stroke, Ui, Vec2, pos2, vec2};

/// Height of a row (`MenuItem`, 24 px) and its side padding (8 px).
const ROW_HEIGHT: f32 = 24.0;
const ROW_PADDING_X: f32 = 8.0;
/// The check mark's column in a menu with checkable rows: 16 px, then 8 px before the label.
const CHECK_COLUMN: f32 = 16.0 + 8.0;
const CHECK_SIZE: f32 = 12.0;
const CARET_SIZE: f32 = 12.0;
/// A row's own icon (`MenuItem` with its `Icon` slot on) and the gap before the label.
const ICON_SIZE: f32 = 16.0;
const ICON_GAP: f32 = 8.0;
/// The trailing badge of a row (`Badge/beta`): a pill 16 px high with 6 px beside its text.
const BADGE_HEIGHT: f32 = 16.0;
const BADGE_PADDING_X: f32 = 6.0;
/// Opacity of the badge's accent fill (the pen's 10 % is too faint on the dark surface; this is 15 %).
// ponytail: differs from the kit (`accent/subtle` at 10 %, text `accent/text`): on `overlay/bg` the kit's #C94A00 text
// reaches only 3.5:1, so the badge text is the accent itself (4.9:1) over a 15 % accent fill.
const BADGE_FILL_ALPHA: u8 = 38;
/// `MenuSeparator`: 8 px above and below a 1 px line.
const SEPARATOR_PADDING_Y: f32 = 8.0;
/// `MenuHeader`: 4 px above and below an 11 px label (14 px line).
const HEADER_HEIGHT: f32 = 4.0 + 14.0 + 4.0;
/// The surface's padding (`space/8`).
const MENU_PADDING: i8 = 8;
/// The padding of [`compact_menu_frame`].
pub const COMPACT_MENU_PADDING: i8 = 4;

/// The frame of a dark menu (`ContextMenu`): `overlay/bg`, radius 12, 8 px padding, the overlay edge and shadow.
pub fn menu_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::overlay_bg())
        .stroke(Stroke::new(1.0, theme::overlay_border()))
        .corner_radius(theme::RADIUS_XL)
        .shadow(shadow())
        .inner_margin(egui::Margin::same(MENU_PADDING))
}

/// The frame of a dark popover menu (`Popover/EffectMenu`): `overlay/bg`, radius 8 and 4 px padding, so its 24 px rows
/// run almost to the edge. The context menus use [`menu_frame`].
pub fn compact_menu_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::overlay_bg())
        .stroke(Stroke::new(1.0, theme::overlay_border()))
        .corner_radius(theme::RADIUS_LG)
        .shadow(shadow())
        .inner_margin(egui::Margin::same(COMPACT_MENU_PADDING))
}

/// The style of a dark menu and of the submenus it opens: their frame, and light text for egui's own widgets.
pub fn menu_style() -> egui::style::StyleModifier {
    egui::style::StyleModifier::from(|style: &mut egui::Style| {
        let visuals = &mut style.visuals;
        visuals.dark_mode = true;
        visuals.window_fill = theme::overlay_bg();
        visuals.panel_fill = theme::overlay_bg();
        visuals.window_stroke = Stroke::new(1.0, theme::overlay_border());
        visuals.menu_corner_radius = egui::CornerRadius::same(theme::RADIUS_XL);
        visuals.popup_shadow = shadow();
        visuals.override_text_color = Some(theme::overlay_text());
        let text = Stroke::new(1.0, theme::overlay_text());
        for widget in [
            &mut visuals.widgets.noninteractive,
            &mut visuals.widgets.inactive,
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.active,
            &mut visuals.widgets.open,
        ] {
            widget.fg_stroke = text;
        }
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, theme::overlay_line());
        visuals.extreme_bg_color = theme::overlay_field();
        visuals.text_edit_bg_color = Some(theme::overlay_field());
        visuals.widgets.hovered.weak_bg_fill = theme::accent();
        visuals.widgets.hovered.bg_fill = theme::accent();
        style.spacing.menu_margin = egui::Margin::same(MENU_PADDING);
    })
}

/// Whether `ui` is inside a dark menu (its style came from [`menu_style`]).
pub fn is_dark_menu(ui: &Ui) -> bool {
    let visuals = ui.visuals();
    visuals.window_fill == theme::overlay_bg() && visuals.override_text_color == Some(theme::overlay_text())
}

/// The pen's two-layer menu shadow, as one egui shadow.
fn shadow() -> egui::Shadow {
    egui::Shadow { offset: [0, 4], blur: 14, spread: 0, color: theme::overlay_shadow() }
}

/// What a row of a dark menu shows (`MenuItem/<type>`).
pub(super) struct Row<'a> {
    pub kind: super::MenuRowKind,
    pub label: &'a str,
    pub shortcut: &'a str,
    /// The icon before the label. The context menus have none; the effect menu does.
    pub icon: Option<Icon>,
    /// A small pill after the label ("Beta"), in place of the shortcut.
    pub badge: Option<&'a str>,
}

/// A row with an icon and an optional trailing badge (the pen's `Popover/EffectMenu` rows). The same dark row as
/// [`menu_row`], so the check column, hover and disabled looks match the rest of the dark menus.
pub fn icon_row(ui: &mut Ui, kind: super::MenuRowKind, icon: Icon, label: &str, badge: Option<&str>) -> Response {
    menu_row(ui, &Row { kind, label, shortcut: "", icon: Some(icon), badge })
}

/// One row of a dark menu. Rows of a menu that has checkable rows (checked or not) leave the check column empty,
/// so every label in that menu starts at the same x.
pub(super) fn menu_row(ui: &mut Ui, row: &Row<'_>) -> Response {
    use super::MenuRowKind;
    let width = ui.available_width().max(160.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, ROW_HEIGHT), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), row.label));
    let is_checkable = matches!(row.kind, MenuRowKind::Checked | MenuRowKind::Unchecked);
    let has_check_column = note_check_column(ui, is_checkable);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let is_enabled = ui.is_enabled();
    let is_highlighted = is_enabled && response.hovered();
    let painter = ui.painter();
    if is_highlighted {
        painter.rect_filled(rect, theme::RADIUS_SM, theme::accent());
    }
    let text_color = if is_enabled { theme::overlay_text() } else { theme::overlay_text_disabled() };
    let secondary = match (is_enabled, is_highlighted) {
        (false, _) => theme::overlay_text_disabled(),
        (true, true) => theme::overlay_text(),
        (true, false) => theme::overlay_text_secondary(),
    };
    let mut label_left = rect.left() + ROW_PADDING_X;
    if has_check_column {
        if row.kind == MenuRowKind::Checked {
            let check_center = pos2(label_left + CHECK_COLUMN / 2.0 - 4.0, rect.center().y);
            let check = Rect::from_center_size(check_center, Vec2::splat(CHECK_SIZE));
            icons::paint(painter, check, Icon::Check, text_color);
        }
        label_left += CHECK_COLUMN;
    }
    let font = theme::medium(theme::UI_XS);
    if let Some(icon) = row.icon {
        let icon_rect = Rect::from_min_size(pos2(label_left, rect.center().y - ICON_SIZE / 2.0), Vec2::splat(ICON_SIZE));
        icons::paint(painter, icon_rect, icon, text_color);
        label_left += ICON_SIZE + ICON_GAP;
    }
    painter.text(pos2(label_left, rect.center().y), Align2::LEFT_CENTER, row.label, font.clone(), text_color);
    let right = pos2(rect.right() - ROW_PADDING_X, rect.center().y);
    if let Some(badge) = row.badge {
        paint_badge(painter, right, badge, is_enabled, is_highlighted);
    } else if row.kind == MenuRowKind::Submenu {
        let caret = Rect::from_center_size(right - vec2(CARET_SIZE / 2.0, 0.0), Vec2::splat(CARET_SIZE));
        icons::paint(painter, caret, Icon::CaretRight, secondary);
    } else if !row.shortcut.is_empty() {
        painter.text(right, Align2::RIGHT_CENTER, row.shortcut, font, secondary);
    }
    response
}

/// The `Badge/beta` pill with its right edge at `right`. On the highlighted row it turns white over the accent.
fn paint_badge(painter: &egui::Painter, right: egui::Pos2, text: &str, is_enabled: bool, is_highlighted: bool) {
    let font = theme::medium(theme::UI_XS);
    let galley = painter.layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
    let width = (galley.size().x + BADGE_PADDING_X * 2.0).max(BADGE_HEIGHT);
    let pill = Rect::from_min_size(pos2(right.x - width, right.y - BADGE_HEIGHT / 2.0), vec2(width, BADGE_HEIGHT));
    let accent = theme::accent();
    let (fill, text_color) = match (is_enabled, is_highlighted) {
        (false, _) => (Color32::TRANSPARENT, theme::overlay_text_disabled()),
        (true, true) => (Color32::from_white_alpha(51), theme::overlay_text()),
        (true, false) => (Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), BADGE_FILL_ALPHA), accent),
    };
    painter.rect_filled(pill, BADGE_HEIGHT / 2.0, fill);
    painter.text(pill.center(), Align2::CENTER_CENTER, text, theme::medium(theme::UI_XS), text_color);
}

/// Records that this menu has a checkable row, and answers whether it had one last frame (a row can't know the
/// rows drawn after it). Each menu and submenu is its own layer, so the answer is per menu.
fn note_check_column(ui: &Ui, is_checkable: bool) -> bool {
    let id = egui::Id::unique(("fc-menu-check-column", ui.layer_id()));
    let had_column = ui.data(|data| data.get_temp::<bool>(id)).unwrap_or(false);
    if is_checkable && !had_column {
        ui.data_mut(|data| data.insert_temp(id, true));
        ui.ctx().request_discard("a menu found a checkable row");
        return true;
    }
    had_column
}

/// `MenuHeader`: a group title in the secondary grey.
pub(super) fn menu_header(ui: &mut Ui, title: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER_HEIGHT), Sense::hover());
    let pos = pos2(rect.left() + ROW_PADDING_X, rect.center().y);
    let font = theme::medium(theme::UI_XS);
    ui.painter().text(pos, Align2::LEFT_CENTER, title, font, theme::overlay_text_secondary());
}

/// `MenuSeparator`: a line across the menu, 8 px above and below.
pub(super) fn menu_separator(ui: &mut Ui) {
    let height = 2.0 * SEPARATOR_PADDING_Y + 1.0;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let line = Rect::from_min_size(pos2(rect.left(), rect.center().y - 0.5), vec2(rect.width(), 1.0));
    ui.painter().rect_filled(line, 0.0, theme::overlay_line());
}

/// The secondary text colour inside a dark menu, for notes a menu writes itself.
pub fn secondary_text(ui: &Ui) -> Color32 {
    if is_dark_menu(ui) { theme::overlay_text_secondary() } else { theme::text_secondary() }
}
