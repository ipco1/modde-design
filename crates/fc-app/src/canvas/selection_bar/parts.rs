//! The parts every floating bar is built from (pen `eGS4e` sections 2, 4 and 5; rules in
//! `docs/design/menus-and-bars.md`): `BarButton`, `BarMenuButton` (icon + caret), `BarColor`, `BarTextMenu` /
//! `BarSelect`, `BarField` and `BarDivider`, the dark popover a bar button opens, and what popovers hold: colour
//! dots (24 px on 28 px cells, a 2 px accent ring on the current one, the rainbow custom dot), list rows (24 px, a
//! check and the accent fill on the current value), tabs and a HEX field. Always dark, in both themes (`overlay/*`).
//!
//! A tooltip written `"Bold\tCtrl+B"` shows its shortcut after the label in grey (pen `Tooltip`).
//!
//! A popover is not an egui `Popup`: an open `Popup` hides the bar (`bar_kind`), so the bar remembers which of its
//! popovers is open ([`open_popover`], [`toggle_popover`]) and [`popover`] draws it next to its button.

use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::TooltipExt;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Order, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use fc_core::Rgba;

/// The bar: 40 px high, radius 12, 8 px padding and 8 px between the parts of a group (FigJam).
pub const BAR_HEIGHT: f32 = 40.0;
pub const BAR_PADDING: f32 = 8.0;
pub const BAR_GAP_INSIDE: f32 = 8.0;
const BAR_RADIUS: u8 = 12;
/// A button: 24 px square, radius 4, a 16 px icon.
pub const BUTTON_SIDE: f32 = 24.0;
const BUTTON_RADIUS: u8 = 4;
const ICON_SIDE: f32 = 16.0;
/// The caret of a menu button: 10 px, 4 px from the right edge (6 px on a `BarSelect`).
const CARET_SIDE: f32 = 10.0;
const CARET_INSET: f32 = 4.0;
const SELECT_CARET_INSET: f32 = 6.0;
/// `BarMenuButton`: 38 × 24, the icon 6 px from the left, 2 px before the caret.
const MENU_BUTTON_WIDTH: f32 = 38.0;
const MENU_BUTTON_ICON_INSET: f32 = 6.0;
/// `BarColor`: 40 × 24, an 18 px swatch 4 px from the left with a 30 % white edge.
const COLOR_WIDTH: f32 = 40.0;
const SWATCH_DIAMETER: f32 = 18.0;
const SWATCH_INSET: f32 = 4.0;
/// `BarTextMenu` and `BarSelect`: the label 8 px from the left.
const LABEL_INSET: f32 = 8.0;
/// `BarField`: 8 px side padding.
const FIELD_PADDING: f32 = 8.0;
/// Popovers sit 8 px from the bar.
const POPOVER_GAP: f32 = 8.0;
/// A submenu opens 4 px beside its row, its first row level with it (the menus' rule).
const SUBMENU_GAP: f32 = 4.0;
/// A colour cell: 28 px with a 24 px dot, a 2 px accent ring on the current one, 4 px between cells.
pub const CELL_SIDE: f32 = 28.0;
const DOT_DIAMETER: f32 = 24.0;
const RING_WIDTH: f32 = 2.0;
pub const CELL_GAP: f32 = 4.0;
/// A highlight is a 20 px rounded square, not a dot (pen `Pop/Text colour`).
const HIGHLIGHT_SIDE: f32 = 20.0;
/// A list row: 24 px high (taller for a big text style), 8 px side padding, a 12 px check, the label 26 px in.
pub const ROW_HEIGHT: f32 = 24.0;
const ROW_PADDING: f32 = 8.0;
const CHECK_SIDE: f32 = 12.0;
const ROW_ICON_SIDE: f32 = 16.0;
const ROW_LEAD: f32 = 26.0;
/// A popover tab ("Fill", "Transparent", "No fill"): 24 px, 8 px padding, a 14 px icon 6 px before the label.
const TAB_ICON_SIDE: f32 = 14.0;
const TAB_GAP: f32 = 6.0;
/// Segments of the rainbow custom-colour dot.
const RAINBOW_SEGMENTS: usize = 36;
/// Width of the HEX field under a palette.
const HEX_FIELD_WIDTH: f32 = 96.0;

/// How a bar button looks besides hover and press.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonState {
    #[default]
    Rest,
    /// A toggle that is set (Bold on): the accent fill.
    On,
    /// The selection disagrees (*judgment:* the accent at 30 %, FigJam shows nothing).
    Mixed,
    /// Applies but can't run now; its tooltip says why.
    Disabled,
    /// Its popover is showing: the hover fill stays.
    Open,
}

/// The bar's surface: `overlay/bg`, radius 12, 8 px padding, the overlay edge and shadow.
pub fn bar_frame() -> egui::Frame {
    crate::widgets::overlay::menu_frame()
        .corner_radius(CornerRadius::same(BAR_RADIUS))
        .inner_margin(egui::Margin::same(BAR_PADDING as i8))
}

/// `BarButton`: an icon button. Returns its response; `clicked()` does nothing when disabled.
pub fn button(ui: &mut Ui, icon: Icon, tooltip: &str, state: ButtonState) -> Response {
    let (rect, response) = allocate(ui, vec2(BUTTON_SIDE, BUTTON_SIDE), state, tooltip);
    paint_background(ui, rect, &response, state);
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(ICON_SIDE));
    icons::paint(ui.painter(), icon_rect, icon, foreground(state));
    response
}

/// `BarMenuButton`: an icon and a caret; opens a popover.
pub fn menu_button(ui: &mut Ui, icon: Icon, tooltip: &str, state: ButtonState) -> Response {
    let (rect, response) = allocate(ui, vec2(MENU_BUTTON_WIDTH, BUTTON_SIDE), state, tooltip);
    paint_background(ui, rect, &response, state);
    let icon_min = pos2(rect.left() + MENU_BUTTON_ICON_INSET, rect.center().y - ICON_SIDE / 2.0);
    icons::paint(ui.painter(), Rect::from_min_size(icon_min, Vec2::splat(ICON_SIDE)), icon, foreground(state));
    paint_caret(ui, rect, CARET_INSET, state);
    response
}

/// `BarColor`: an 18 px swatch and a caret. `color` is `None` when the selection mixes colours (an empty ring),
/// and a fully transparent colour is "no fill" (a ring with a slash).
pub fn color(ui: &mut Ui, color: Option<Color32>, tooltip: &str, state: ButtonState) -> Response {
    let (rect, response) = allocate(ui, vec2(COLOR_WIDTH, BUTTON_SIDE), state, tooltip);
    paint_background(ui, rect, &response, state);
    let center = pos2(rect.left() + SWATCH_INSET + SWATCH_DIAMETER / 2.0, rect.center().y);
    let radius = SWATCH_DIAMETER / 2.0;
    let painter = ui.painter();
    let ring = Stroke::new(1.0, theme::overlay_text_secondary());
    match color {
        Some(color) if color.a() > 0 => {
            painter.circle_filled(center, radius, color);
            painter.circle_stroke(center, radius - 0.5, Stroke::new(1.0, swatch_edge()));
        }
        Some(_) => {
            painter.circle_stroke(center, radius - 0.5, ring);
            let slash = vec2(6.0, -6.0);
            painter.line_segment([center - slash, center + slash], ring);
        }
        None => {
            painter.circle_stroke(center, radius - 0.5, ring);
        }
    }
    paint_caret(ui, rect, CARET_INSET, state);
    response
}

/// `BarTextMenu` and `BarSelect`: a label and a caret, `width` wide. Plain (`is_strong` false) it is the 44 px
/// "Aa" menu (14 px regular); strong it is the 136 px text-style select (11 px semibold). A `Mixed` select greys its
/// label.
pub fn text_menu(ui: &mut Ui, label: &str, width: f32, is_strong: bool, tooltip: &str, state: ButtonState) -> Response {
    let (rect, response) = allocate(ui, vec2(width, BUTTON_SIDE), state, tooltip);
    let background = if state == ButtonState::Mixed { ButtonState::Rest } else { state };
    paint_background(ui, rect, &response, background);
    let (font, caret_inset) = if is_strong {
        (theme::semibold(theme::UI_XS), SELECT_CARET_INSET)
    } else {
        (theme::regular(theme::UI_LG), CARET_INSET)
    };
    let text_color = if state == ButtonState::Mixed { theme::overlay_text_secondary() } else { foreground(state) };
    let text_pos = pos2(rect.left() + LABEL_INSET, rect.center().y);
    ui.painter().text(text_pos, Align2::LEFT_CENTER, label, font, text_color);
    paint_caret(ui, rect, caret_inset, background);
    response
}

/// `BarField`: a number field (a Design text size), `width` wide (48 in the pen). Drag or type; returns the
/// response of egui's `DragValue`. It has the accent edge while it is being typed in.
pub fn field(ui: &mut Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>, suffix: &str, width: f32) -> Response {
    let mut response = None;
    ui.scope(|ui| {
        let style = ui.style_mut();
        style.override_font_id = Some(theme::regular(theme::UI_XS));
        style.spacing.button_padding = vec2(FIELD_PADDING, 0.0);
        let visuals = &mut style.visuals;
        visuals.override_text_color = Some(theme::overlay_text());
        visuals.extreme_bg_color = theme::overlay_field();
        visuals.text_edit_bg_color = Some(theme::overlay_field());
        visuals.selection.stroke = Stroke::new(1.0, theme::accent());
        for widget in [&mut visuals.widgets.inactive, &mut visuals.widgets.hovered, &mut visuals.widgets.active] {
            widget.bg_fill = theme::overlay_field();
            widget.weak_bg_fill = theme::overlay_field();
            widget.bg_stroke = Stroke::NONE;
            widget.corner_radius = CornerRadius::same(BUTTON_RADIUS);
            widget.expansion = 0.0;
        }
        let added = ui.add_sized(
            vec2(width, BUTTON_SIDE),
            egui::DragValue::new(value).range(range).suffix(suffix).speed(0.5),
        );
        if added.has_focus() {
            let edge = Stroke::new(1.0, theme::accent());
            ui.painter().rect_stroke(added.rect, CornerRadius::same(BUTTON_RADIUS), edge, StrokeKind::Inside);
        }
        response = Some(added);
    });
    response.expect("the scope always runs")
}

/// `BarDivider`: a full-height 1 px line between groups.
pub fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(1.0, BUTTON_SIDE), Sense::hover());
    // Full height: through the bar's padding, edge to edge.
    let full = rect.expand2(vec2(0.0, (BAR_HEIGHT - BUTTON_SIDE) / 2.0));
    ui.painter().vline(rect.center().x, full.y_range(), Stroke::new(1.0, theme::overlay_line()));
}

// ------------------------------------------------------------------ popovers

/// Which of the bar's popovers is open (its name), if any.
pub fn open_popover(ctx: &egui::Context) -> Option<&'static str> {
    ctx.data(|data| data.get_temp(popover_state_id()))
}

/// Opens `name` (closing any other), or closes it when it is the open one. Call it on a menu button's click.
pub fn toggle_popover(ctx: &egui::Context, name: &'static str) {
    let next = if open_popover(ctx) == Some(name) { None } else { Some(name) };
    set_open_popover(ctx, next);
}

/// Closes the open popover (after a pick, or when the selection changes).
pub fn close_popover(ctx: &egui::Context) {
    set_open_popover(ctx, None);
}

/// The state a menu button shows: `Open` while its popover is, else `state`.
pub fn state_for(ctx: &egui::Context, name: &'static str, state: ButtonState) -> ButtonState {
    if open_popover(ctx) == Some(name) { ButtonState::Open } else { state }
}

/// Draws the popover `name` when it is open: a dark surface 8 px above the bar (or below it when the bar is under
/// the selection), left-aligned with `anchor`. A click outside the popover and its button closes it. Inside, the
/// shared menu rows (`widgets::menu_row`) take the dark menu look.
pub fn popover(ui: &Ui, name: &'static str, anchor: &Response, is_below: bool, add: impl FnOnce(&mut Ui)) {
    let ctx = ui.ctx().clone();
    if open_popover(&ctx) != Some(name) {
        return;
    }
    let (pivot, at) = if is_below {
        (Align2::LEFT_TOP, pos2(anchor.rect.left(), anchor.rect.bottom() + POPOVER_GAP + BAR_PADDING))
    } else {
        (Align2::LEFT_BOTTOM, pos2(anchor.rect.left(), anchor.rect.top() - POPOVER_GAP - BAR_PADDING))
    };
    let area = egui::Area::new(popover_state_id().with(name))
        .order(Order::Foreground)
        .pivot(pivot)
        .fixed_pos(at)
        .constrain(true)
        .show(&ctx, |ui| {
            crate::widgets::overlay::menu_style().apply(ui.style_mut());
            crate::widgets::overlay::menu_frame().show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(CELL_GAP, CELL_GAP);
                add(ui);
            });
        });
    let clicked_elsewhere = ctx.input(|input| input.pointer.any_click())
        && !area.response.contains_pointer()
        && !anchor.contains_pointer()
        && !is_over_submenu(&ctx);
    if clicked_elsewhere {
        close_popover(&ctx);
    }
}

/// A submenu of a popover's `row` ("Convert to ›"): open while the pointer is on the row or on the submenu, 4 px
/// to the row's right with its first row level with it. Draw the row with `MenuRowKind::Submenu`.
pub fn submenu(ui: &Ui, row: &Response, add: impl FnOnce(&mut Ui)) {
    let ctx = ui.ctx().clone();
    let state_id = row.id.with("bar_submenu");
    let was_open = ctx.data(|data| data.get_temp::<bool>(state_id)).unwrap_or(false);
    if !(was_open || row.hovered()) {
        return;
    }
    let menu_padding = BAR_PADDING;
    let at = pos2(row.rect.right() + menu_padding + SUBMENU_GAP, row.rect.top() - menu_padding);
    let area = egui::Area::new(state_id).order(Order::Foreground).fixed_pos(at).constrain(true).show(&ctx, |ui| {
        crate::widgets::overlay::menu_style().apply(ui.style_mut());
        crate::widgets::overlay::menu_frame().show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            add(ui);
        });
    });
    // The pointer crosses the gap between the row and the submenu on its way there.
    let bridge = row.rect.union(area.response.rect).expand(SUBMENU_GAP);
    let is_open = ctx.pointer_hover_pos().is_some_and(|pointer| bridge.contains(pointer));
    ctx.data_mut(|data| {
        data.insert_temp(state_id, is_open);
        data.insert_temp(submenu_hover_id(), is_open);
    });
}

/// A thin line across a popover between its tabs and its colours.
pub fn popover_line(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme::overlay_line());
}

/// A colour dot: a 24 px circle of `fill` on a 28 px cell, ringed in the accent when `is_current`.
pub fn color_dot(ui: &mut Ui, fill: Color32, is_current: bool, tooltip: &str) -> Response {
    let (rect, response) = cell(ui, is_current, tooltip);
    ui.painter().circle_filled(rect.center(), DOT_DIAMETER / 2.0, fill);
    ui.painter().circle_stroke(rect.center(), DOT_DIAMETER / 2.0 - 0.5, Stroke::new(1.0, swatch_edge()));
    response
}

/// A highlight swatch: a 20 px rounded square of `fill` on a 28 px cell (the highlight row of the text colours).
pub fn highlight_dot(ui: &mut Ui, fill: Color32, is_current: bool, tooltip: &str) -> Response {
    let (rect, response) = cell(ui, is_current, tooltip);
    let square = Rect::from_center_size(rect.center(), Vec2::splat(HIGHLIGHT_SIDE));
    let corners = CornerRadius::same(BUTTON_RADIUS);
    ui.painter().rect_filled(square, corners, fill);
    let edge = Stroke::new(1.0, Color32::from_white_alpha(0x26));
    ui.painter().rect_stroke(square, corners, edge, StrokeKind::Inside);
    response
}

/// An icon in a colour cell ("No highlight" is `EyeSlash`).
pub fn icon_dot(ui: &mut Ui, icon: Icon, is_current: bool, tooltip: &str) -> Response {
    let (rect, response) = cell(ui, is_current, tooltip);
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(ICON_SIDE));
    icons::paint(ui.painter(), icon_rect, icon, theme::overlay_text_secondary());
    response
}

/// The rainbow "Custom colour" dot (an angular gradient through the hues), ringed when the colour is custom.
pub fn custom_dot(ui: &mut Ui, is_current: bool) -> Response {
    let (rect, response) = cell(ui, is_current, "Custom colour");
    let center = rect.center();
    let radius = DOT_DIAMETER / 2.0;
    let mut mesh = egui::Mesh::default();
    for segment in 0..RAINBOW_SEGMENTS {
        let point = |index: usize| {
            let angle = index as f32 / RAINBOW_SEGMENTS as f32 * std::f32::consts::TAU;
            center + radius * vec2(angle.sin(), -angle.cos())
        };
        let hue = (segment as f32 + 0.5) / RAINBOW_SEGMENTS as f32;
        let color: Color32 = egui::ecolor::Hsva::new(hue, 0.7, 1.0, 1.0).into();
        let first = mesh.vertices.len() as u32;
        mesh.colored_vertex(center, color);
        mesh.colored_vertex(point(segment), color);
        mesh.colored_vertex(point(segment + 1), color);
        mesh.add_triangle(first, first + 1, first + 2);
    }
    ui.painter().add(egui::Shape::mesh(mesh));
    response
}

/// The HEX field a palette shows under its dots while "Custom colour" is open. Returns the colour typed, once it
/// reads as one.
pub fn custom_color_field(ui: &mut Ui, id_salt: &str, current: Rgba) -> Option<Rgba> {
    let id = ui.make_persistent_id(("bar_custom_color", id_salt));
    let shown = fc_core::color::Color16::from(current).to_hex();
    let mut text = ui.data(|data| data.get_temp::<String>(id)).unwrap_or(shown);
    let response = crate::widgets::Input::new(&mut text).hint("#RRGGBB").width(HEX_FIELD_WIDTH).id_salt(id).show(ui);
    let picked = if response.changed() { fc_core::color::Color16::from_hex(&text).map(Rgba::from) } else { None };
    if response.has_focus() {
        ui.data_mut(|data| data.insert_temp(id, text));
    } else {
        ui.data_mut(|data| data.remove::<String>(id));
    }
    picked
}

/// A list row of a popover (text style, font, list, speed…): 24 px high (or `height` for a big style), `width`
/// wide, a check and the accent fill on the current value, an optional 16 px icon, and the label in `font`.
pub fn list_row(
    ui: &mut Ui,
    label: &str,
    icon: Option<Icon>,
    font: FontId,
    size: Vec2,
    is_current: bool,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter();
    let corners = CornerRadius::same(BUTTON_RADIUS);
    if is_current {
        painter.rect_filled(rect, corners, theme::accent());
    } else if response.hovered() {
        // ponytail: the pen shows no hover on list rows; the dark surface's hover fill, as on bar buttons.
        painter.rect_filled(rect, corners, theme::overlay_hover());
    }
    if is_current {
        let check_min = pos2(rect.left() + ROW_PADDING, rect.center().y - CHECK_SIDE / 2.0);
        icons::paint(painter, Rect::from_min_size(check_min, Vec2::splat(CHECK_SIDE)), Icon::Check, theme::overlay_text());
    }
    let mut x = rect.left() + ROW_LEAD;
    if let Some(icon) = icon {
        let icon_min = pos2(x, rect.center().y - ROW_ICON_SIDE / 2.0);
        icons::paint(painter, Rect::from_min_size(icon_min, Vec2::splat(ROW_ICON_SIDE)), icon, theme::overlay_text());
        x += ROW_ICON_SIDE + TAB_GAP;
    }
    painter.text(pos2(x, rect.center().y), Align2::LEFT_CENTER, label, font, theme::overlay_text());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, is_current, label));
    response
}

/// A popover tab ("Fill", "Transparent", "No fill"): an optional 14 px icon and an 11 px label; the current one has
/// the accent fill.
pub fn tab(ui: &mut Ui, icon: Option<Icon>, label: &str, is_current: bool) -> Response {
    let font = theme::medium(theme::UI_XS);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, theme::overlay_text());
    let icon_width = if icon.is_some() { TAB_ICON_SIDE + TAB_GAP } else { 0.0 };
    let width = ROW_PADDING * 2.0 + icon_width + galley.size().x;
    let (rect, response) = ui.allocate_exact_size(vec2(width, BUTTON_SIDE), Sense::click());
    let corners = CornerRadius::same(BUTTON_RADIUS);
    if is_current {
        ui.painter().rect_filled(rect, corners, theme::accent());
    } else if response.hovered() {
        ui.painter().rect_filled(rect, corners, theme::overlay_hover());
    }
    let mut x = rect.left() + ROW_PADDING;
    if let Some(icon) = icon {
        let icon_min = pos2(x, rect.center().y - TAB_ICON_SIDE / 2.0);
        icons::paint(ui.painter(), Rect::from_min_size(icon_min, Vec2::splat(TAB_ICON_SIDE)), icon, theme::overlay_text());
        x += icon_width;
    }
    ui.painter().galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, theme::overlay_text());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, is_current, label));
    response
}

/// A square icon tile of a popover grid (the Shape list: 36 px, radius 6, a 20 px icon; the accent on the current).
pub fn tile(ui: &mut Ui, icon: Icon, side: f32, icon_side: f32, is_current: bool, tooltip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
    let corners = CornerRadius::same(theme::RADIUS_MD);
    if is_current {
        ui.painter().rect_filled(rect, corners, theme::accent());
    } else if response.hovered() {
        ui.painter().rect_filled(rect, corners, theme::overlay_hover());
    }
    icons::paint(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(icon_side)), icon, theme::overlay_text());
    response.tooltip(tooltip)
}

/// A palette colour's name as a tooltip shows it: "red" → "Red".
pub fn color_name(name: &str) -> String {
    let mut chars = name.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

fn popover_state_id() -> egui::Id {
    egui::Id::unique("selection_bar_popover")
}

/// Whether the pointer was over a bar submenu last frame (a click there must not close its popover first).
fn is_over_submenu(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp::<bool>(submenu_hover_id())).unwrap_or(false)
}

fn submenu_hover_id() -> egui::Id {
    egui::Id::unique("selection_bar_submenu_hover")
}

fn set_open_popover(ctx: &egui::Context, name: Option<&'static str>) {
    ctx.data_mut(|data| match name {
        Some(name) => {
            data.insert_temp(popover_state_id(), name);
        }
        None => {
            data.remove::<&'static str>(popover_state_id());
            data.insert_temp(submenu_hover_id(), false);
        }
    });
}

/// A 28 px colour cell: the overlay hover behind it when hovered, the 2 px accent ring when current.
fn cell(ui: &mut Ui, is_current: bool, tooltip: &str) -> (Rect, Response) {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(CELL_SIDE), Sense::click());
    if response.hovered() && !is_current {
        // ponytail: the pen draws no hover on a dot; a faint disc behind it, like the bar's hover fill.
        ui.painter().circle_filled(rect.center(), CELL_SIDE / 2.0, theme::overlay_hover());
    }
    if is_current {
        let ring = Stroke::new(RING_WIDTH, theme::accent());
        ui.painter().circle_stroke(rect.center(), CELL_SIDE / 2.0 - RING_WIDTH / 2.0, ring);
    }
    let response = response.tooltip(tooltip);
    (rect, response)
}

fn allocate(ui: &mut Ui, size: Vec2, state: ButtonState, tooltip: &str) -> (Rect, Response) {
    let sense = if state == ButtonState::Disabled { Sense::hover() } else { Sense::click() };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let (label, shortcut) = tooltip.split_once('\t').unwrap_or((tooltip, ""));
    (rect, response.tooltip_with_shortcut(label, shortcut))
}

fn paint_background(ui: &Ui, rect: Rect, response: &Response, state: ButtonState) {
    let fill = match state {
        ButtonState::On => Some(theme::accent()),
        ButtonState::Mixed => Some(theme::accent().gamma_multiply(0.3)),
        ButtonState::Open => Some(theme::overlay_hover()),
        ButtonState::Disabled => None,
        ButtonState::Rest if response.is_pointer_button_down_on() => Some(theme::overlay_pressed()),
        ButtonState::Rest if response.hovered() => Some(theme::overlay_hover()),
        ButtonState::Rest => None,
    };
    if let Some(fill) = fill {
        ui.painter().rect_filled(rect, CornerRadius::same(BUTTON_RADIUS), fill);
    }
}

fn foreground(state: ButtonState) -> Color32 {
    if state == ButtonState::Disabled { theme::overlay_text_disabled() } else { theme::overlay_text() }
}

/// The caret: secondary grey, white on the accent of an `On` button, disabled grey on a disabled one.
fn paint_caret(ui: &Ui, rect: Rect, inset: f32, state: ButtonState) {
    let caret = Rect::from_center_size(pos2(rect.right() - inset - CARET_SIDE / 2.0, rect.center().y), Vec2::splat(CARET_SIDE));
    let color = match state {
        ButtonState::Disabled => theme::overlay_text_disabled(),
        ButtonState::On => theme::overlay_text(),
        _ => theme::overlay_text_secondary(),
    };
    icons::paint(ui.painter(), caret, Icon::CaretDown, color);
}

/// The edge of a swatch: white at 30 %, so a dark colour still reads on the dark bar.
fn swatch_edge() -> Color32 {
    Color32::from_white_alpha(0x4D)
}
