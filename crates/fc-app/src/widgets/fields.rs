//! Field controls from the kit: `Input` (text and search; default, hover, focus, disabled), `Select` (a field that
//! opens a menu of options), the colour chip and `ColorField`. Number fields are egui `DragValue`s dressed by
//! `widgets::drag_value`.
//!
//! Every field is 24 tall (32 in modals, [`FieldSize::Large`]) on `bg/input`, with `radius/sm` (the pen's `Input` and
//! `Select`), a `border/default` edge on hover and a 1 px accent outline while focused or open. They edit the value they are given and return the egui `Response` (`changed()` when the
//! value changed); the caller turns a change into a Command when it edits the model.

use super::{MenuRowKind, focus_ring, menu_frame, menu_row};
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{
    self, Align2, AsIdSalt, Color32, CornerRadius, IdSalt, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
    pos2, vec2,
};

/// Text inset left and right inside a field.
const FIELD_PADDING_X: f32 = 8.0;
/// Corner radius of a 24 px field and a select (pen `Input`, `Select`: `radius/sm`).
pub(super) const FIELD_RADIUS: u8 = theme::RADIUS_SM;
/// Corner radius of a 32 px field in a modal.
const LARGE_FIELD_RADIUS: u8 = theme::RADIUS_MD;
/// A select's caret (pen `Select`: a 16 px `caret-down`, 4 px from the right edge and 4 px after the value).
const SELECT_CARET_SIDE: f32 = 16.0;
const SELECT_PADDING_RIGHT: f32 = 4.0;
const SELECT_CARET_GAP: f32 = 4.0;
/// Gap between the search icon and the text.
const FIELD_AFFIX_GAP: f32 = 6.0;
/// Width a field takes when the caller doesn't set one and the row has more room.
const FIELD_DEFAULT_WIDTH: f32 = 160.0;
/// Side of a colour chip (`ColorChip`).
pub const COLOR_CHIP_SIDE: f32 = 16.0;
/// Side of one checkerboard square behind a translucent colour.
const CHECKER_SIDE: f32 = 4.0;
/// A colour this close to the surface gets a hairline so the chip doesn't vanish (`ColorChip/light`): the
/// largest channel difference to the surface, out of 255.
const CHIP_EDGE_THRESHOLD: u8 = 24;
/// Width of the opacity text in a colour field ("100%").
const COLOR_FIELD_OPACITY_WIDTH: f32 = 36.0;
/// Height of the variable-name pill inside a colour field.
const VARIABLE_PILL_HEIGHT: f32 = 16.0;

// ---------------------------------------------------------------------------------------------------------------
// Input
// ---------------------------------------------------------------------------------------------------------------

/// What sits around a field's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Affix {
    None,
    /// The magnifying glass before the text (`Input/search`).
    Search,
}

/// How tall a field is: 24 in panels and bars, 32 in modals (`Input/lg`, H-05), where its text is 13 px.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FieldSize {
    #[default]
    Medium,
    Large,
}

impl FieldSize {
    fn height(self) -> f32 {
        match self {
            FieldSize::Medium => theme::FIELD_HEIGHT,
            FieldSize::Large => theme::FIELD_HEIGHT_LG,
        }
    }

    fn font(self) -> egui::FontId {
        match self {
            FieldSize::Medium => theme::regular(theme::UI_SM),
            FieldSize::Large => theme::regular(theme::UI_MD),
        }
    }

    fn radius(self) -> u8 {
        match self {
            FieldSize::Medium => FIELD_RADIUS,
            FieldSize::Large => LARGE_FIELD_RADIUS,
        }
    }
}

/// A one-line text field (`Input`). Build it, then `show` it:
///
/// ```ignore
/// widgets::Input::new(&mut name).hint("Board name").show(ui);
/// widgets::Input::search(&mut query).hint("Search boards").width(ui.available_width()).show(ui);
/// ```
pub struct Input<'a> {
    text: &'a mut String,
    affix: Affix,
    hint: &'a str,
    width: Option<f32>,
    id_salt: Option<IdSalt>,
    size: FieldSize,
}

impl<'a> Input<'a> {
    pub fn new(text: &'a mut String) -> Self {
        let size = FieldSize::Medium;
        Self { text, affix: Affix::None, hint: "", width: None, id_salt: None, size }
    }

    /// The field's height: [`FieldSize::Large`] in modals.
    pub fn size(mut self, size: FieldSize) -> Self {
        self.size = size;
        self
    }

    /// A search field: the magnifying glass, then the text.
    pub fn search(text: &'a mut String) -> Self {
        Self { affix: Affix::Search, ..Self::new(text) }
    }

    /// Grey text shown while the field is empty.
    pub fn hint(mut self, hint: &'a str) -> Self {
        self.hint = hint;
        self
    }

    /// The field's width; without one it fills the row up to 160.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Keeps the field's focus and cursor when its position in the layout changes between frames.
    pub fn id_salt(mut self, id_salt: impl AsIdSalt) -> Self {
        self.id_salt = Some(IdSalt::new(id_salt));
        self
    }

    /// Draws the field. `changed()` is set when the text changed; `lost_focus()` when editing ended.
    pub fn show(self, ui: &mut Ui) -> Response {
        let width = self.width.unwrap_or_else(|| ui.available_width().min(FIELD_DEFAULT_WIDTH));
        let (rect, _) = ui.allocate_exact_size(vec2(width, self.size.height()), Sense::hover());
        // The frame goes under the text but depends on the text edit's focus, so its slot is taken now and
        // filled once the text edit has run.
        let frame_slot = ui.painter().add(Shape::Noop);
        let font = self.size.font();
        let text_rect = paint_affix(ui, rect, self.affix);
        let mut edit = egui::TextEdit::singleline(self.text)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .font(font)
            .text_color(field_text_color(ui))
            .hint_text(egui::RichText::new(tr(self.hint)).color(hint_color(ui)))
            .desired_width(text_rect.width())
            .align(Align2::LEFT_CENTER);
        if let Some(id_salt) = self.id_salt {
            edit = edit.id_salt(id_salt);
        }
        let response = ui.place(text_rect, edit);
        let frame = field_frame(ui, rect, &response, self.size.radius());
        ui.painter().set(frame_slot, frame);
        response
    }
}

/// Paints the search icon inside `rect`, if any; returns the rect left for the text.
fn paint_affix(ui: &Ui, rect: Rect, affix: Affix) -> Rect {
    let palette = theme::palette();
    let inner = rect.shrink2(vec2(FIELD_PADDING_X, 0.0));
    let painter = ui.painter();
    match affix {
        Affix::None => inner,
        Affix::Search => {
            let icon_color = if ui.is_enabled() { palette.icon_secondary } else { palette.icon_disabled };
            let icon_rect = Rect::from_min_size(
                pos2(inner.left(), inner.center().y - theme::ICON_SIZE / 2.0),
                Vec2::splat(theme::ICON_SIZE),
            );
            icons::paint(painter, icon_rect, Icon::MagnifyingGlass, icon_color);
            inner.with_min_x(inner.left() + theme::ICON_SIZE + FIELD_AFFIX_GAP)
        }
    }
}

fn field_text_color(ui: &Ui) -> Color32 {
    if ui.is_enabled() { theme::text_primary() } else { theme::text_tertiary() }
}

/// Hints are readable text (`text/secondary`, 4.5:1 on `bg/input`); only a disabled field fades them.
fn hint_color(ui: &Ui) -> Color32 {
    if ui.is_enabled() { theme::text_secondary() } else { theme::text_tertiary() }
}

/// The field's background in its state (`Input`): `bg/input`, with a `border/default` edge on hover, the panel
/// fill with a 1 px accent outline while focused, plain `bg/input` when disabled.
fn field_frame(ui: &Ui, rect: Rect, response: &Response, radius: u8) -> Shape {
    let palette = theme::palette();
    let radius = CornerRadius::same(radius);
    if response.has_focus() {
        let stroke = Stroke::new(1.0, palette.accent);
        return Shape::Rect(egui::epaint::RectShape::new(rect, radius, palette.bg_panel, stroke, StrokeKind::Inside));
    }
    let is_hovered = ui.is_enabled() && ui.rect_contains_pointer(rect);
    let outline = field_edge(ui, is_hovered).unwrap_or(Stroke::NONE);
    Shape::Rect(egui::epaint::RectShape::new(rect, radius, palette.bg_input, outline, StrokeKind::Inside))
}

/// The edge of an idle field: `border/default` while hovered (pen `Input/hover`), else [`field_outline`].
pub(super) fn field_edge(ui: &Ui, is_hovered: bool) -> Option<Stroke> {
    if is_hovered {
        return Some(Stroke::new(1.0, theme::palette().border_default));
    }
    field_outline(ui)
}

/// The hairline a field fill needs where it would vanish: the dark theme's `bg/input` is the same grey as
/// `bg/elevated`, so a field inside a window, modal, menu or popup gets a `border/default` edge there. Not inside a
/// Ui tagged [`FLAT_FIELDS`]: the Settings window draws its dark fields flat, as the pen does.
// ponytail: the pen gives dark inputs no edge (it only draws them on panels); the edge is our call, drop it if the
// pen gets a darker dark `bg/input`.
pub(super) fn field_outline(ui: &Ui) -> Option<Stroke> {
    let palette = theme::palette();
    if palette.bg_input != palette.bg_elevated || !is_on_elevated_surface(ui) || has_flat_fields(ui) {
        return None;
    }
    Some(Stroke::new(1.0, palette.border_default))
}

/// The tag of a Ui whose fields are drawn flat in the dark theme (no [`field_outline`]), as the pen draws the
/// Settings window's selects and segmented controls (`50 · Settings`, dark `jQdaP`).
pub const FLAT_FIELDS: &str = "fc-flat-fields";

fn has_flat_fields(ui: &Ui) -> bool {
    ui.stack().iter().any(|frame| frame.tags().contains(FLAT_FIELDS))
}

/// Whether `ui` sits on `bg/elevated`: inside a window, modal, menu, popup or picker.
fn is_on_elevated_surface(ui: &Ui) -> bool {
    use egui::UiKind;
    ui.stack().iter().any(|frame| {
        matches!(frame.kind(), Some(UiKind::Window | UiKind::Modal | UiKind::Menu | UiKind::Popup | UiKind::Picker))
    })
}

/// Paints `rect` as an idle field fill with corner `radius`, with [`field_outline`] when it needs one.
pub(super) fn paint_field_fill(ui: &Ui, rect: Rect, radius: u8, fill: Color32) {
    let painter = ui.painter();
    painter.rect_filled(rect, radius, fill);
    if let Some(outline) = field_outline(ui) {
        painter.rect_stroke(rect, radius, outline, StrokeKind::Inside);
    }
}

/// `bg/input` with the hover overlay on top, as one opaque colour.
fn hovered_input(palette: &theme::Palette) -> Color32 {
    let overlay = palette.bg_hover;
    let alpha = f32::from(overlay.a()) / 255.0;
    let unmultiplied = egui::Rgba::from(overlay).to_opaque();
    let base = egui::Rgba::from(palette.bg_input);
    Color32::from(base * (1.0 - alpha) + unmultiplied * alpha)
}

// ---------------------------------------------------------------------------------------------------------------
// Select
// ---------------------------------------------------------------------------------------------------------------

/// One option of a [`select`].
#[derive(Clone, Copy, Debug)]
pub struct SelectOption<'a, T> {
    pub value: T,
    pub label: &'a str,
}

/// A select field (`Select`): shows the current option's label and a caret; a click opens a menu of the options
/// with a check on the current one. `changed()` when the user picked another option.
pub fn select<T: PartialEq + Copy>(
    ui: &mut Ui,
    id_salt: impl AsIdSalt,
    current: &mut T,
    options: &[SelectOption<'_, T>],
    width: f32,
) -> Response {
    let label = options.iter().find(|option| option.value == *current).map_or("", |option| option.label);
    let mut picked = None;
    let mut response = select_menu(ui, id_salt, label, width, |ui| {
        for option in options {
            let kind = if option.value == *current { MenuRowKind::Checked } else { MenuRowKind::Default };
            if menu_row(ui, kind, None, option.label, "").clicked() {
                picked = Some(option.value);
                ui.close();
            }
        }
    });
    if let Some(value) = picked
        && value != *current
    {
        *current = value;
        response.mark_changed();
    }
    response
}

/// A select field whose menu the caller fills (for options with icons, headers or separators). `label` is what
/// the closed field shows. Close the menu from inside with `ui.close()`.
pub fn select_menu(
    ui: &mut Ui,
    id_salt: impl AsIdSalt,
    label: &str,
    width: f32,
    add_contents: impl FnOnce(&mut Ui),
) -> Response {
    let popup_id = ui.make_persistent_id(id_salt).with("fc-select");
    let is_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    let response = select_field(ui, label, width, is_open);
    egui::Popup::menu(&response)
        .id(popup_id)
        .frame(menu_frame())
        .width(width)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_min_width(width - 8.0);
            add_contents(ui);
        });
    response
}

/// The closed select field alone (`Select`: label, caret, accent edge while `is_open`), for a select whose list the
/// caller draws itself. Inside a popover that has to stay open the list can't be a popup: egui keeps one popup
/// open at a time, so a menu opened from the popover would close it.
pub fn select_field(ui: &mut Ui, label: &str, width: f32, is_open: bool) -> Response {
    let label = tr(label);
    let (rect, response) = ui.allocate_exact_size(vec2(width, theme::FIELD_HEIGHT), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, ui.is_enabled(), label));
    if ui.is_rect_visible(rect) {
        paint_select(ui, rect, &response, label, is_open);
    }
    response
}

fn paint_select(ui: &Ui, rect: Rect, response: &Response, label: &str, is_open: bool) {
    let palette = theme::palette();
    let is_enabled = ui.is_enabled();
    let painter = ui.painter();
    let radius = CornerRadius::same(FIELD_RADIUS);
    // Pen `Select`: `bg/input` in every state; open adds the accent outline. A hover shows the field's edge.
    let edge = if is_open {
        Some(Stroke::new(1.0, palette.accent))
    } else {
        field_edge(ui, is_enabled && response.hovered())
    };
    painter.rect_filled(rect, radius, palette.bg_input);
    if let Some(edge) = edge {
        painter.rect_stroke(rect, radius, edge, StrokeKind::Inside);
    }
    focus_ring(ui, response, rect, FIELD_RADIUS);
    let text_color = if is_enabled { palette.text_primary } else { palette.text_tertiary };
    let caret = if is_open { Icon::CaretUp } else { Icon::CaretDown };
    let caret_color = if is_enabled { palette.icon_secondary } else { palette.icon_disabled };
    let caret_rect = select_caret_rect(rect);
    icons::paint(painter, caret_rect, caret, caret_color);
    let text_clip = rect.with_max_x(caret_rect.left() - SELECT_CARET_GAP);
    let text_pos = pos2(rect.left() + FIELD_PADDING_X, rect.center().y);
    painter.with_clip_rect(text_clip).text(
        text_pos,
        Align2::LEFT_CENTER,
        label,
        theme::regular(theme::UI_SM),
        text_color,
    );
}

/// Where a select's caret sits in the field `rect`.
fn select_caret_rect(rect: Rect) -> Rect {
    let center = pos2(rect.right() - SELECT_PADDING_RIGHT - SELECT_CARET_SIDE / 2.0, rect.center().y);
    Rect::from_center_size(center, Vec2::splat(SELECT_CARET_SIDE))
}

// ---------------------------------------------------------------------------------------------------------------
// Colour chip and colour field
// ---------------------------------------------------------------------------------------------------------------

/// Paints a colour chip into `rect`. `surface` is the fill behind it, which decides whether it needs an edge.
pub fn paint_color_chip(painter: &egui::Painter, rect: Rect, color: Color32, surface: Color32) {
    let radius = CornerRadius::same(theme::RADIUS_SM);
    if color.a() < u8::MAX {
        paint_checkerboard(painter, rect);
    }
    painter.rect_filled(rect, radius, color);
    if needs_chip_edge(color, surface) {
        painter.rect_stroke(rect, radius, Stroke::new(1.0, theme::border_strong()), StrokeKind::Inside);
    }
}

/// Whether a chip of `color` on `surface` needs a hairline to be seen: translucent, or within
/// `CHIP_EDGE_THRESHOLD` of the surface on every channel.
fn needs_chip_edge(color: Color32, surface: Color32) -> bool {
    if color.a() < u8::MAX {
        return true;
    }
    let difference = [
        color.r().abs_diff(surface.r()),
        color.g().abs_diff(surface.g()),
        color.b().abs_diff(surface.b()),
    ];
    difference.into_iter().max().unwrap_or(0) < CHIP_EDGE_THRESHOLD
}

/// The light and dark squares behind a translucent chip, from the theme's greys.
pub fn paint_checkerboard(painter: &egui::Painter, rect: Rect) {
    let palette = theme::palette();
    painter.rect_filled(rect, theme::RADIUS_SM, palette.bg_panel);
    let columns = (rect.width() / CHECKER_SIDE).ceil() as usize;
    let rows = (rect.height() / CHECKER_SIDE).ceil() as usize;
    let clipped = painter.with_clip_rect(rect);
    for row in 0..rows {
        for column in (row % 2..columns).step_by(2) {
            let min = rect.min + vec2(column as f32 * CHECKER_SIDE, row as f32 * CHECKER_SIDE);
            clipped.rect_filled(Rect::from_min_size(min, Vec2::splat(CHECKER_SIDE)), 0.0, palette.border_strong);
        }
    }
}

/// What a [`color_field`] shows.
#[derive(Clone, Copy, Debug)]
pub struct ColorFieldValue<'a> {
    pub color: Color32,
    /// The hex (`0E7C7B`) or, when `is_variable`, the name of the colour it points at (`accent/default`).
    pub label: &'a str,
    /// The colour comes from a named colour (a project colour, a palette name): the label shows in a pill.
    pub is_variable: bool,
    /// Opacity in percent, shown on the right; `None` hides it.
    pub opacity_percent: Option<u8>,
}

/// A colour field (`ColorField`): chip, hex or variable name, opacity. The whole field is one button; the caller
/// opens its picker on `clicked()` and adds the eye and remove icon buttons after it when the row has them.
pub fn color_field(ui: &mut Ui, value: &ColorFieldValue<'_>, width: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, theme::FIELD_HEIGHT), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), value.label));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let palette = theme::palette();
    let is_hovered = ui.is_enabled() && response.hovered();
    let fill = if is_hovered { hovered_input(palette) } else { palette.bg_input };
    paint_field_fill(ui, rect, theme::RADIUS_MD, fill);
    let painter = ui.painter();
    focus_ring(ui, &response, rect, theme::RADIUS_MD);
    let chip_rect = Rect::from_min_size(
        pos2(rect.left() + 4.0, rect.center().y - COLOR_CHIP_SIDE / 2.0),
        Vec2::splat(COLOR_CHIP_SIDE),
    );
    paint_color_chip(painter, chip_rect, value.color, fill);
    let text_color = if ui.is_enabled() { palette.text_primary } else { palette.text_tertiary };
    let font = theme::regular(theme::UI_SM);
    let mut text_right = rect.right() - FIELD_PADDING_X;
    if let Some(opacity) = value.opacity_percent {
        let opacity_pos = pos2(text_right, rect.center().y);
        let opacity_color = if ui.is_enabled() { palette.text_secondary } else { palette.text_tertiary };
        painter.text(opacity_pos, Align2::RIGHT_CENTER, format!("{opacity}%"), font.clone(), opacity_color);
        text_right -= COLOR_FIELD_OPACITY_WIDTH;
    }
    let text_left = chip_rect.right() + FIELD_PADDING_X;
    let clip = Rect::from_x_y_ranges(text_left..=text_right, rect.y_range());
    let clipped = painter.with_clip_rect(clip);
    let galley = clipped.layout_no_wrap(value.label.to_owned(), font, text_color);
    if value.is_variable {
        let pill = Rect::from_min_size(
            pos2(text_left - 2.0, rect.center().y - VARIABLE_PILL_HEIGHT / 2.0),
            vec2(galley.size().x + 8.0, VARIABLE_PILL_HEIGHT),
        );
        clipped.rect_filled(pill, theme::RADIUS_SM, palette.bg_pressed);
    }
    let text_x = if value.is_variable { text_left + 2.0 } else { text_left };
    clipped.galley(pos2(text_x, rect.center().y - galley.size().y / 2.0), galley, text_color);
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Pos2;

    #[test]
    fn a_chip_close_to_its_surface_gets_an_edge() {
        let white = Color32::WHITE;
        assert!(needs_chip_edge(Color32::from_rgb(0xFA, 0xF5, 0xF0), white), "cream on white");
        assert!(!needs_chip_edge(Color32::from_rgb(0x0E, 0x7C, 0x7B), white), "teal on white");
        assert!(needs_chip_edge(Color32::from_rgba_unmultiplied(0x0E, 0x7C, 0x7B, 128), white), "translucent");
    }

    #[test]
    fn a_dark_field_in_a_modal_gets_an_edge_unless_its_ui_draws_fields_flat() {
        let ctx = egui::Context::default();
        crate::theme::set_mode(&ctx, crate::theme::ThemeMode::Dark);
        let mut outlines = (None, None);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let modal = egui::UiStackInfo::new(egui::UiKind::Modal);
            ui.scope_builder(egui::UiBuilder::new().ui_stack_info(modal), |ui| {
                outlines.0 = field_outline(ui);
                let flat = egui::UiStackInfo::default().with_tag(FLAT_FIELDS);
                ui.scope_builder(egui::UiBuilder::new().ui_stack_info(flat), |ui| outlines.1 = field_outline(ui));
            });
        });
        output.textures_delta.clear(); // no renderer in tests
        assert!(outlines.0.is_some(), "dark bg/input on bg/elevated needs its edge");
        assert!(outlines.1.is_none(), "the Settings window draws it flat, as the pen does");
    }

    /// The rectangles painted in one frame of `add_contents`, with the pointer at `pointer`.
    fn painted_rects(pointer: Option<Pos2>, add_contents: impl FnMut(&mut Ui)) -> Vec<egui::epaint::RectShape> {
        let ctx = egui::Context::default();
        crate::theme::set_mode(&ctx, crate::theme::ThemeMode::Light);
        let mut add_contents = add_contents;
        let input = |events: Vec<egui::Event>| egui::RawInput { events, ..Default::default() };
        let mut first = ctx.run_ui(input(vec![]), &mut add_contents);
        first.textures_delta.clear(); // no renderer in tests
        let events = pointer.map(|pos| vec![egui::Event::PointerMoved(pos)]).unwrap_or_default();
        let mut output = ctx.run_ui(input(events), &mut add_contents);
        output.textures_delta.clear();
        let mut rects = Vec::new();
        for clipped in output.shapes {
            if let Shape::Rect(rect) = clipped.shape {
                rects.push(rect);
            }
        }
        rects
    }

    #[test]
    fn a_select_is_drawn_as_the_pens_select_with_radius_4_and_a_16_px_caret_4_px_from_the_edge() {
        let options = [SelectOption { value: 0, label: "The last board" }, SelectOption { value: 1, label: "Home" }];
        let mut field = Rect::NOTHING;
        let rects = painted_rects(None, |ui| {
            let mut current = 0;
            field = select(ui, "select", &mut current, &options, 176.0).rect;
        });
        let fill = rects.iter().find(|shape| shape.rect == field).expect("the field's fill");
        assert_eq!(fill.corner_radius, CornerRadius::same(theme::RADIUS_SM));
        assert_eq!(fill.fill, theme::palette().bg_input);
        let caret = select_caret_rect(field);
        assert_eq!(caret.size(), Vec2::splat(16.0));
        assert_eq!(field.right() - caret.right(), 4.0);
    }

    #[test]
    fn a_hovered_input_keeps_its_fill_and_shows_the_default_border_as_the_pen_does() {
        let mut field = Rect::NOTHING;
        let mut text = String::from("1 px");
        let mut add = |ui: &mut Ui| Input::new(&mut text).width(64.0).id_salt("nudge").show(ui).rect;
        painted_rects(None, |ui| field = add(ui));
        let pointer = field.center();
        let rects = painted_rects(Some(pointer), |ui| {
            add(ui);
        });
        // The response covers the text; the frame is the 8 px padding wider.
        let frame = rects.iter().find(|shape| shape.rect.contains_rect(field) && shape.fill != Color32::TRANSPARENT);
        let frame = frame.unwrap_or_else(|| panic!("the field's frame around {field:?} in {rects:?}"));
        let palette = theme::palette();
        assert_eq!(frame.fill, palette.bg_input);
        assert_eq!(frame.stroke, Stroke::new(1.0, palette.border_default));
        assert_eq!(frame.corner_radius, CornerRadius::same(theme::RADIUS_SM));
    }

    #[test]
    fn a_large_field_is_32_tall_for_modals() {
        let ctx = egui::Context::default();
        let mut heights = (0.0, 0.0);
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let mut text = String::new();
            let medium = Input::new(&mut text).id_salt("medium").show(ui);
            let large = Input::new(&mut text).size(FieldSize::Large).id_salt("large").show(ui);
            heights = (medium.rect.height(), large.rect.height());
        });
        output.textures_delta.clear(); // no renderer in tests
        assert_eq!(heights.0, theme::FIELD_HEIGHT);
        assert!(heights.1 <= theme::FIELD_HEIGHT_LG && heights.1 > theme::FIELD_HEIGHT, "{heights:?}");
    }
}
