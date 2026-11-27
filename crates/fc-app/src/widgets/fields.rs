//! Field controls from the kit: `Input` (text, prefix, unit, search; default, hover, focus, disabled, mixed),
//! `NumberInput`, `Select` (a field that opens a menu of options), `ColorChip` and `ColorField`.
//!
//! Every field is 24 tall (32 in modals, [`FieldSize::Large`]) on `bg/input`, with `radius/md` and a 1 px accent
//! outline while focused. They edit the value they are given and return the egui `Response` (`changed()` when the
//! value changed); the caller turns a change into a Command when it edits the model.

use super::{MenuRowKind, focus_ring, menu_frame, menu_row};
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{
    self, Align2, AsIdSalt, Color32, CornerRadius, IdSalt, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
    pos2, vec2,
};
use std::ops::RangeInclusive;

/// Text inset left and right inside a field.
const FIELD_PADDING_X: f32 = 8.0;
/// Gap between a prefix (or the search icon) and the text, and between the text and a unit.
const FIELD_AFFIX_GAP: f32 = 6.0;
/// Width a field takes when the caller doesn't set one and the row has more room.
const FIELD_DEFAULT_WIDTH: f32 = 160.0;
/// What a field shows when the selection holds different values (`Input/mixed`).
pub const MIXED_TEXT: &str = "Mixed";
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
enum Affix<'a> {
    None,
    /// A short secondary label before the text: `X`, `W`, an angle sign.
    Prefix(&'a str),
    /// A secondary unit after the text: `%`, `px`.
    Unit(&'a str),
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
}

/// A one-line text field (`Input`). Build it, then `show` it:
///
/// ```ignore
/// widgets::Input::new(&mut name).hint("Board name").show(ui);
/// widgets::Input::search(&mut query).hint("Search boards").width(ui.available_width()).show(ui);
/// widgets::Input::new(&mut x).prefix("X").show(ui);
/// ```
pub struct Input<'a> {
    text: &'a mut String,
    affix: Affix<'a>,
    hint: &'a str,
    width: Option<f32>,
    is_mixed: bool,
    id_salt: Option<IdSalt>,
    size: FieldSize,
}

impl<'a> Input<'a> {
    pub fn new(text: &'a mut String) -> Self {
        let size = FieldSize::Medium;
        Self { text, affix: Affix::None, hint: "", width: None, is_mixed: false, id_salt: None, size }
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

    /// A short label before the text (`X`, `W`).
    pub fn prefix(mut self, prefix: &'a str) -> Self {
        self.affix = Affix::Prefix(prefix);
        self
    }

    /// A unit after the text (`%`, `px`).
    pub fn unit(mut self, unit: &'a str) -> Self {
        self.affix = Affix::Unit(unit);
        self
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

    /// The selection holds different values: an empty field shows "Mixed" instead of its hint.
    pub fn mixed(mut self, is_mixed: bool) -> Self {
        self.is_mixed = is_mixed;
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
        let text_rect = paint_affix(ui, rect, self.affix, font.clone());
        let hint = if self.is_mixed { MIXED_TEXT } else { self.hint };
        let mut edit = egui::TextEdit::singleline(self.text)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .font(font)
            .text_color(field_text_color(ui))
            .hint_text(egui::RichText::new(hint).color(hint_color(ui)))
            .desired_width(text_rect.width())
            .align(Align2::LEFT_CENTER);
        if let Some(id_salt) = self.id_salt {
            edit = edit.id_salt(id_salt);
        }
        let response = ui.place(text_rect, edit);
        let frame = field_frame(ui, rect, &response);
        ui.painter().set(frame_slot, frame);
        response
    }
}

/// Paints the prefix, unit or search icon inside `rect`; returns the rect left for the text.
fn paint_affix(ui: &Ui, rect: Rect, affix: Affix<'_>, font: egui::FontId) -> Rect {
    let palette = theme::palette();
    let affix_color = if ui.is_enabled() { palette.text_secondary } else { palette.text_tertiary };
    let inner = rect.shrink2(vec2(FIELD_PADDING_X, 0.0));
    let painter = ui.painter();
    match affix {
        Affix::None => inner,
        Affix::Prefix(prefix) => {
            let galley = painter.layout_no_wrap(prefix.to_owned(), font, affix_color);
            let width = galley.size().x;
            painter.galley(pos2(inner.left(), inner.center().y - galley.size().y / 2.0), galley, affix_color);
            inner.with_min_x(inner.left() + width + FIELD_AFFIX_GAP)
        }
        Affix::Unit(unit) => {
            let galley = painter.layout_no_wrap(unit.to_owned(), font, affix_color);
            let width = galley.size().x;
            let unit_pos = pos2(inner.right() - width, inner.center().y - galley.size().y / 2.0);
            painter.galley(unit_pos, galley, affix_color);
            inner.with_max_x(inner.right() - width - FIELD_AFFIX_GAP)
        }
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

/// Hints and "Mixed" are readable text (`text/secondary`, 4.5:1 on `bg/input`); only a disabled field fades them.
fn hint_color(ui: &Ui) -> Color32 {
    if ui.is_enabled() { theme::text_secondary() } else { theme::text_tertiary() }
}

/// The field's background in its state (`Input`): `bg/input`, darker on hover, the panel fill with a 1 px accent
/// outline while focused, plain `bg/input` when disabled.
fn field_frame(ui: &Ui, rect: Rect, response: &Response) -> Shape {
    let palette = theme::palette();
    let radius = CornerRadius::same(theme::RADIUS_MD);
    if response.has_focus() {
        let stroke = Stroke::new(1.0, palette.accent);
        return Shape::Rect(egui::epaint::RectShape::new(rect, radius, palette.bg_panel, stroke, StrokeKind::Inside));
    }
    let is_hovered = ui.is_enabled() && ui.rect_contains_pointer(rect);
    let fill = if is_hovered { hovered_input(palette) } else { palette.bg_input };
    let outline = field_outline(ui).unwrap_or(Stroke::NONE);
    Shape::Rect(egui::epaint::RectShape::new(rect, radius, fill, outline, StrokeKind::Inside))
}

/// The hairline a field fill needs where it would vanish: the dark theme's `bg/input` is the same grey as
/// `bg/elevated`, so a field inside a window, modal, menu or popup gets a `border/default` edge there.
// ponytail: the pen gives dark inputs no edge (it only draws them on panels); the edge is our call, drop it if the
// pen gets a darker dark `bg/input`.
pub(super) fn field_outline(ui: &Ui) -> Option<Stroke> {
    let palette = theme::palette();
    if palette.bg_input != palette.bg_elevated || !is_on_elevated_surface(ui) {
        return None;
    }
    Some(Stroke::new(1.0, palette.border_default))
}

/// Whether `ui` sits on `bg/elevated`: inside a window, modal, menu, popup or picker.
fn is_on_elevated_surface(ui: &Ui) -> bool {
    use egui::UiKind;
    ui.stack().iter().any(|frame| {
        matches!(frame.kind(), Some(UiKind::Window | UiKind::Modal | UiKind::Menu | UiKind::Popup | UiKind::Picker))
    })
}

/// Paints `rect` as an idle field fill, with [`field_outline`] when it needs one.
pub(super) fn paint_field_fill(ui: &Ui, rect: Rect, fill: Color32) {
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_MD, fill);
    if let Some(outline) = field_outline(ui) {
        painter.rect_stroke(rect, theme::RADIUS_MD, outline, StrokeKind::Inside);
    }
}

/// `bg/input` with the hover overlay on top, as one opaque colour.
pub(super) fn hovered_input(palette: &theme::Palette) -> Color32 {
    let overlay = palette.bg_hover;
    let alpha = f32::from(overlay.a()) / 255.0;
    let unmultiplied = egui::Rgba::from(overlay).to_opaque();
    let base = egui::Rgba::from(palette.bg_input);
    Color32::from(base * (1.0 - alpha) + unmultiplied * alpha)
}

// ---------------------------------------------------------------------------------------------------------------
// Number input
// ---------------------------------------------------------------------------------------------------------------

/// A number field (`Input/prefix`, `Input/unit` with a number). Typing a number changes the value as soon as it
/// parses, clamped to the range; anything else is ignored and the field shows the value again when it loses focus.
/// ↑/↓ step the value by 1 (Shift: 10).
pub struct NumberInput<'a> {
    value: &'a mut f32,
    prefix: &'a str,
    unit: &'a str,
    range: RangeInclusive<f32>,
    decimals: usize,
    width: Option<f32>,
    is_mixed: bool,
    id_salt: Option<IdSalt>,
}

/// Steps of ↑/↓ in a number field, and with Shift held.
const NUMBER_STEP: f32 = 1.0;
const NUMBER_BIG_STEP: f32 = 10.0;

impl<'a> NumberInput<'a> {
    pub fn new(value: &'a mut f32) -> Self {
        Self {
            value,
            prefix: "",
            unit: "",
            range: f32::MIN..=f32::MAX,
            decimals: 0,
            width: None,
            is_mixed: false,
            id_salt: None,
        }
    }

    /// A short label before the number (`X`, `W`).
    pub fn prefix(mut self, prefix: &'a str) -> Self {
        self.prefix = prefix;
        self
    }

    /// A unit after the number (`%`, `px`).
    pub fn unit(mut self, unit: &'a str) -> Self {
        self.unit = unit;
        self
    }

    /// The values the field accepts; typed values outside are clamped.
    pub fn range(mut self, range: RangeInclusive<f32>) -> Self {
        self.range = range;
        self
    }

    /// Digits shown after the decimal point (trailing zeros are dropped). 0 by default.
    pub fn decimals(mut self, decimals: usize) -> Self {
        self.decimals = decimals;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// The selection holds different values: the field shows "Mixed" until the user types a number.
    pub fn mixed(mut self, is_mixed: bool) -> Self {
        self.is_mixed = is_mixed;
        self
    }

    pub fn id_salt(mut self, id_salt: impl AsIdSalt) -> Self {
        self.id_salt = Some(IdSalt::new(id_salt));
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        // The same salt names the text edit inside, so the buffer and the field share one id.
        let salt = self.id_salt.unwrap_or_else(|| IdSalt::new(ui.next_auto_id()));
        let buffer_id = ui.make_persistent_id(salt).with("fc-number-buffer");
        // While the field has focus it edits a text buffer kept in egui's memory, so a half-typed "1." survives.
        let stored: Option<String> = ui.data(|data| data.get_temp(buffer_id));
        let shown = format_number(*self.value, self.decimals);
        let mut text = match (&stored, self.is_mixed) {
            (Some(buffer), _) => buffer.clone(),
            (None, true) => String::new(),
            (None, false) => shown.clone(),
        };
        let mut input = Input::new(&mut text).mixed(self.is_mixed).id_salt(salt);
        input = if self.prefix.is_empty() { input } else { input.prefix(self.prefix) };
        input = if self.unit.is_empty() { input } else { input.unit(self.unit) };
        if let Some(width) = self.width {
            input = input.width(width);
        }
        let mut response = input.show(ui);
        let (min, max) = (*self.range.start(), *self.range.end());
        let before = *self.value;
        if response.changed()
            && let Some(typed) = parse_number(&text)
        {
            *self.value = typed.clamp(min, max);
        }
        if response.has_focus() {
            let step = arrow_step(ui);
            if step != 0.0 {
                *self.value = (*self.value + step).clamp(min, max);
                text = format_number(*self.value, self.decimals);
            }
            ui.data_mut(|data| data.insert_temp(buffer_id, text));
        } else if stored.is_some() {
            ui.data_mut(|data| data.remove::<String>(buffer_id));
        }
        if *self.value != before {
            response.mark_changed();
        }
        response
    }
}

/// ↑/↓ pressed this frame as a step: ±1, or ±10 with Shift; 0 when neither.
fn arrow_step(ui: &Ui) -> f32 {
    ui.input(|input| {
        let step = if input.modifiers.shift { NUMBER_BIG_STEP } else { NUMBER_STEP };
        if input.key_pressed(egui::Key::ArrowUp) {
            return step;
        }
        if input.key_pressed(egui::Key::ArrowDown) {
            return -step;
        }
        0.0
    })
}

/// `value` with at most `decimals` digits after the point and no trailing zeros: 12, 12.5, 0.25.
fn format_number(value: f32, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    if !text.contains('.') {
        return text;
    }
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// A typed number: spaces around it are fine, and a comma works as the decimal point.
fn parse_number(text: &str) -> Option<f32> {
    let value: f32 = text.trim().replace(',', ".").parse().ok()?;
    value.is_finite().then_some(value)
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
    let (rect, response) = ui.allocate_exact_size(vec2(width, theme::FIELD_HEIGHT), Sense::click());
    let popup_id = ui.make_persistent_id(id_salt).with("fc-select");
    let is_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, ui.is_enabled(), label));
    if ui.is_rect_visible(rect) {
        paint_select(ui, rect, &response, label, is_open);
    }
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

fn paint_select(ui: &Ui, rect: Rect, response: &Response, label: &str, is_open: bool) {
    let palette = theme::palette();
    let is_enabled = ui.is_enabled();
    let painter = ui.painter();
    let radius = CornerRadius::same(theme::RADIUS_MD);
    if is_open {
        painter.rect_filled(rect, radius, palette.bg_panel);
        painter.rect_stroke(rect, radius, Stroke::new(1.0, palette.accent), StrokeKind::Inside);
    } else {
        let is_hovered = is_enabled && response.hovered();
        paint_field_fill(ui, rect, if is_hovered { hovered_input(palette) } else { palette.bg_input });
    }
    focus_ring(ui, response, rect, theme::RADIUS_MD);
    let text_color = if is_enabled { palette.text_primary } else { palette.text_tertiary };
    let caret = if is_open { Icon::CaretUp } else { Icon::CaretDown };
    let caret_color = if is_enabled { palette.icon_secondary } else { palette.icon_disabled };
    let caret_rect =
        Rect::from_center_size(pos2(rect.right() - FIELD_PADDING_X - 6.0, rect.center().y), Vec2::splat(12.0));
    icons::paint(painter, caret_rect, caret, caret_color);
    let text_clip = rect.with_max_x(caret_rect.left() - FIELD_AFFIX_GAP);
    let text_pos = pos2(rect.left() + FIELD_PADDING_X, rect.center().y);
    painter.with_clip_rect(text_clip).text(
        text_pos,
        Align2::LEFT_CENTER,
        label,
        theme::regular(theme::UI_SM),
        text_color,
    );
}

// ---------------------------------------------------------------------------------------------------------------
// Colour chip and colour field
// ---------------------------------------------------------------------------------------------------------------

/// A 16 px colour swatch (`ColorChip`): solid; with a hairline when the colour is close to the surface it sits
/// on; on a checkerboard when translucent. Returns the response for clicks and tooltips.
pub fn color_chip(ui: &mut Ui, color: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(COLOR_CHIP_SIDE), Sense::click());
    if ui.is_rect_visible(rect) {
        paint_color_chip(ui.painter(), rect, color, theme::bg_panel());
        focus_ring(ui, &response, rect, theme::RADIUS_SM);
    }
    response
}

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
fn paint_checkerboard(painter: &egui::Painter, rect: Rect) {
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
    paint_field_fill(ui, rect, fill);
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

    #[test]
    fn numbers_drop_trailing_zeros_and_keep_the_decimals_asked_for() {
        assert_eq!(format_number(12.0, 0), "12");
        assert_eq!(format_number(12.5, 2), "12.5");
        assert_eq!(format_number(0.25, 2), "0.25");
        assert_eq!(format_number(3.0, 2), "3");
        assert_eq!(format_number(-4.0, 1), "-4");
    }

    #[test]
    fn a_typed_number_accepts_spaces_and_a_decimal_comma() {
        assert_eq!(parse_number(" 42 "), Some(42.0));
        assert_eq!(parse_number("1,5"), Some(1.5));
        assert_eq!(parse_number("abc"), None);
        assert_eq!(parse_number(""), None);
        assert_eq!(parse_number("inf"), None);
    }

    #[test]
    fn a_chip_close_to_its_surface_gets_an_edge() {
        let white = Color32::WHITE;
        assert!(needs_chip_edge(Color32::from_rgb(0xFA, 0xF5, 0xF0), white), "cream on white");
        assert!(!needs_chip_edge(Color32::from_rgb(0x0E, 0x7C, 0x7B), white), "teal on white");
        assert!(needs_chip_edge(Color32::from_rgba_unmultiplied(0x0E, 0x7C, 0x7B, 128), white), "translucent");
    }

    #[test]
    fn typing_a_number_changes_the_value_clamped_to_its_range() {
        let ctx = egui::Context::default();
        let mut value = 50.0_f32;
        let field_id = "opacity";
        // Frame 1 focuses the field; frame 2 types "250" into it.
        for frame in 0..3 {
            let mut input = egui::RawInput::default();
            if frame == 2 {
                input.events.push(egui::Event::Text("250".into()));
            }
            let mut output = ctx.run_ui(input, |ui| {
                let response = NumberInput::new(&mut value).unit("%").range(0.0..=100.0).id_salt(field_id).show(ui);
                if frame == 0 {
                    response.request_focus();
                }
                if frame == 1 {
                    // Select all so the typed text replaces "50".
                    if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), response.id) {
                        let all = egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(2),
                        );
                        state.cursor.set_char_range(Some(all));
                        state.store(ui.ctx(), response.id);
                    }
                }
            });
            output.textures_delta.clear(); // no renderer in tests
        }
        assert_eq!(value, 100.0);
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
