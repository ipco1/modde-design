//! The rows of the Design properties panel (kit `Props/*`): number fields with their label inside, side by side and
//! filling the 216 point column (two of 104, or two of 88 and a 24 button), icon buttons, and the paint rows (a colour
//! field, an eye and a minus). Every width is worked out from the column's own width, so a row never goes past it.

use super::panel::ROW_GAP;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ColorFieldValue, FieldLabel, FieldPrefix, IconButtonSize, NumberSpec};
use eframe::egui::{self, AsIdSalt, Color32, Painter, Rect, Response, Ui};
use std::ops::RangeInclusive;

/// Space between the buttons of a group (the align buttons, the flips).
pub(in crate::inspector) const BUTTON_GAP: f32 = 2.0;
/// Space between a paint row's field and its eye and minus.
const PAINT_GAP: f32 = 4.0;
/// The largest number any field takes before its own range narrows it (a field with no limit of its own).
const UNBOUNDED: f64 = 1.0e7;

/// A row of one line (24 high), its items `ROW_GAP` apart.
pub(in crate::inspector) fn row<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = ROW_GAP;
        ui.set_min_height(theme::FIELD_HEIGHT);
        add(ui)
    })
    .inner
}

/// A row of buttons that sit close together (`BUTTON_GAP`).
pub(in crate::inspector) fn button_group<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = BUTTON_GAP;
        ui.set_min_height(theme::ICON_BUTTON_SIZE);
        add(ui)
    })
    .inner
}

/// The width of each of two fields side by side in the column (kit: 104 in a 216 column).
pub(in crate::inspector) fn half(ui: &Ui) -> f32 {
    ((ui.available_width() - ROW_GAP) / 2.0).max(0.0)
}

/// The width of each of two fields followed by an icon button (kit: 88 in a 216 column).
pub(in crate::inspector) fn half_with_button(ui: &Ui) -> f32 {
    ((ui.available_width() - 2.0 * ROW_GAP - theme::ICON_BUTTON_SIZE) / 2.0).max(0.0)
}

/// What a number field shows and takes, built from its label.
pub(in crate::inspector) struct Num<'a> {
    prefix: FieldPrefix<'a>,
    suffix: &'a str,
    speed: f64,
    range: RangeInclusive<f64>,
    decimals: usize,
    zero_text: &'a str,
    tip: &'a str,
}

impl<'a> Num<'a> {
    fn with(prefix: FieldPrefix<'a>) -> Self {
        Self { prefix, suffix: "", speed: 1.0, range: -UNBOUNDED..=UNBOUNDED, decimals: 0, zero_text: "", tip: "" }
    }

    /// A field with no label (the size next to the weight).
    pub fn bare() -> Self {
        Self::with(FieldPrefix::None)
    }

    /// A field labelled with a letter or a word ("X", "W", "Min W").
    pub fn text(label: &'a str) -> Self {
        Self::with(FieldPrefix::Text(label))
    }

    /// A field labelled with an icon.
    pub fn icon(icon: Icon) -> Self {
        Self::with(FieldPrefix::Icon(icon))
    }

    /// A field labelled with a glyph the panel paints (`glyphs.rs`).
    pub fn glyph(glyph: fn(&Painter, Rect, Color32)) -> Self {
        Self::with(FieldPrefix::Glyph(glyph))
    }

    /// How much one point of drag changes the value.
    pub fn speed(mut self, speed: f64) -> Self {
        self.speed = speed;
        self
    }

    pub fn range(mut self, range: RangeInclusive<f32>) -> Self {
        self.range = f64::from(*range.start())..=f64::from(*range.end());
        self
    }

    /// Digits after the point.
    pub fn decimals(mut self, decimals: usize) -> Self {
        self.decimals = decimals;
        self
    }

    /// Written after the number ("%", "°").
    pub fn suffix(mut self, suffix: &'a str) -> Self {
        self.suffix = suffix;
        self
    }

    /// The word shown for 0 ("Auto", "All").
    pub fn zero_text(mut self, zero_text: &'a str) -> Self {
        self.zero_text = zero_text;
        self
    }

    pub fn tip(mut self, tip: &'a str) -> Self {
        self.tip = tip;
        self
    }
}

/// A number field `width` wide. Edits `value`; returns whether the user changed it. `id` tells it apart from the
/// others on the panel (the layer and what the field is).
pub(in crate::inspector) fn number(ui: &mut Ui, id: impl AsIdSalt, value: &mut f32, num: &Num<'_>, width: f32) -> bool {
    let spec = NumberSpec {
        range: num.range.clone(),
        speed: num.speed,
        decimals: num.decimals,
        unit: "",
        zero_text: num.zero_text,
    };
    let label = FieldLabel { prefix: num.prefix, suffix: num.suffix, tip: num.tip };
    let mut shown = f64::from(*value);
    let response = widgets::number_input_labelled(ui, id, &mut shown, &spec, &label, width);
    if !response.changed() {
        return false;
    }
    *value = shown as f32;
    true
}

/// [`number`] for a count (columns, rows, corners).
pub(in crate::inspector) fn whole(ui: &mut Ui, id: impl AsIdSalt, value: &mut u32, num: &Num<'_>, width: f32) -> bool {
    let mut shown = *value as f32;
    if !number(ui, id, &mut shown, num, width) {
        return false;
    }
    *value = shown.round().max(0.0) as u32;
    true
}

/// A 24 icon button; `is_on` paints it switched on. Returns whether it was clicked.
pub(in crate::inspector) fn icon_button(ui: &mut Ui, icon: Icon, tooltip: &str, is_on: bool) -> bool {
    widgets::icon_button(ui, icon, IconButtonSize::Small, is_on, tooltip).clicked()
}

/// What a paint row has besides its colour field.
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::inspector) struct PaintButtons {
    /// `Some(is_visible)` puts an eye on the row.
    pub eye: Option<bool>,
    /// Puts a minus on the row.
    pub can_remove: bool,
}

/// What the user did on a paint row.
pub(in crate::inspector) struct PaintRow {
    /// The colour field: a click opens the colour picker (or the variable list).
    pub field: Response,
    pub is_eye_clicked: bool,
    pub is_remove_clicked: bool,
}

/// A paint row (kit `Props/Fill` rows): the colour field with the swatch, the hex or variable and the opacity, then
/// the eye and the minus. The field takes what the buttons leave of the column.
pub(in crate::inspector) fn paint_row(ui: &mut Ui, value: &ColorFieldValue<'_>, buttons: PaintButtons) -> PaintRow {
    field_row(ui, buttons, |ui, width| {
        widgets::color_field(ui, value, width).on_hover_cursor(egui::CursorIcon::PointingHand)
    })
}

/// A row of one field and, after it, the eye and the minus `buttons` asks for. `add_field` draws the field in the
/// width the buttons leave.
pub(in crate::inspector) fn field_row(
    ui: &mut Ui,
    buttons: PaintButtons,
    add_field: impl FnOnce(&mut Ui, f32) -> Response,
) -> PaintRow {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = PAINT_GAP;
        ui.set_min_height(theme::FIELD_HEIGHT);
        let count = usize::from(buttons.eye.is_some()) + usize::from(buttons.can_remove);
        let taken = count as f32 * (theme::ICON_BUTTON_SIZE + PAINT_GAP);
        let width = (ui.available_width() - taken).max(0.0);
        let field = add_field(ui, width);
        let mut is_eye_clicked = false;
        if let Some(is_visible) = buttons.eye {
            let eye = if is_visible { Icon::Eye } else { Icon::EyeSlash };
            is_eye_clicked = icon_button(ui, eye, "Show or hide", false);
        }
        let is_remove_clicked = buttons.can_remove && icon_button(ui, Icon::Minus, "Remove", false);
        PaintRow { field, is_eye_clicked, is_remove_clicked }
    })
    .inner
}

/// A field that shows what a row holds ("Drop shadow") with its icon, and opens its settings on a click (kit
/// `Props/Effects` rows). `width` wide, 24 high.
pub(in crate::inspector) fn label_field(ui: &mut Ui, icon: Icon, label: &str, width: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, theme::FIELD_HEIGHT), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let palette = theme::palette();
    let fill = if response.hovered() && ui.is_enabled() { palette.bg_hover } else { palette.bg_input };
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_MD, fill);
    let icon_rect = Rect::from_min_size(
        egui::pos2(rect.left() + LABEL_FIELD_INSET, rect.center().y - theme::ICON_SIZE / 2.0),
        egui::Vec2::splat(theme::ICON_SIZE),
    );
    let color = if ui.is_enabled() { palette.text_primary } else { palette.text_tertiary };
    crate::icons::paint(painter, icon_rect, icon, palette.icon_secondary);
    let text_left = icon_rect.right() + ROW_GAP;
    let clip = Rect::from_x_y_ranges(text_left..=rect.right() - LABEL_FIELD_INSET, rect.y_range());
    let position = egui::pos2(text_left, rect.center().y);
    painter.with_clip_rect(clip).text(position, egui::Align2::LEFT_CENTER, label, theme::regular(theme::UI_SM), color);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Space between a label field's edge and its icon.
const LABEL_FIELD_INSET: f32 = 4.0;

/// A small secondary button as wide as the column (24 high), greyed out unless `is_enabled`. Returns whether it was
/// clicked. For the actions the kit has no place for ("Edit points", "Export as SVG…").
pub(in crate::inspector) fn small_wide_button(ui: &mut Ui, label: &str, is_enabled: bool) -> bool {
    let width = ui.available_width();
    let button = ui.add_enabled_ui(is_enabled, |ui| {
        widgets::sized_button(ui, widgets::ButtonKind::Secondary, widgets::ButtonSize::Small, None, label, width)
    });
    button.inner.clicked()
}
