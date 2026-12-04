//! The kit's `NumberInput` (`Input` with a unit): the number at the left of the field and its unit at the right. The
//! pointer drags the value like a slider (Shift is ten times faster, Alt ten times finer), and a click turns the field
//! into a text box that takes a number or an arithmetic expression (`10*2`, `50%`, see `number_entry`).
//!
//! The field edits the value it is given and says so with `Response::changed()`; the caller turns a change into a
//! Command when it edits the model.
//!
//! [`number_input_labelled`] is the panels' version (kit `Input/prefix`, the Design and Motion property fields): the
//! same field with a word or an icon inside its left end ("X 120", "◑ 100%") and 12 point text, so the label never
//! sits outside the field.

use super::{TooltipExt, fields, number_entry, overlay};
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{
    self, Align2, AsIdSalt, Color32, CornerRadius, CursorIcon, Id, Key, Margin, Painter, Rect, Response, Sense, Stroke,
    StrokeKind, Ui, pos2, text::CCursor, text::CCursorRange, vec2,
};
use std::ops::RangeInclusive;

/// Space between the field's edge and its text, left and right (the kit's `Input` padding).
const PADDING_X: f32 = 8.0;
/// Gap between the number and the unit.
const UNIT_GAP: f32 = 4.0;
/// Gap between a panel field's label and its number (kit `Input/prefix`: 6).
const PREFIX_GAP: f32 = 6.0;
/// Side of an icon label.
const PREFIX_ICON_SIDE: f32 = 16.0;
/// Shift makes a drag this many times faster, Alt this many times slower.
const FAST_DRAG: f64 = 10.0;
const FINE_DRAG: f64 = 0.1;

/// What a [`number_input`] shows and accepts.
pub struct NumberSpec<'a> {
    /// The values it takes; a drag stops at the ends and a typed value is moved into them.
    pub range: RangeInclusive<f64>,
    /// How much one point of horizontal drag changes the value.
    pub speed: f64,
    /// Digits after the point; the value is rounded to them.
    pub decimals: usize,
    /// The unit at the right edge ("px"); empty for none.
    pub unit: &'a str,
    /// Shown for the value 0 ("Auto"); empty to show the number.
    pub zero_text: &'a str,
}

impl NumberSpec<'_> {
    /// A whole number between `min` and `max`, one per point dragged.
    pub fn whole(min: u32, max: u32) -> Self {
        NumberSpec { range: f64::from(min)..=f64::from(max), speed: 1.0, decimals: 0, unit: "", zero_text: "" }
    }

    /// The number as the field shows it.
    fn text_of(&self, value: f64) -> String {
        if value == 0.0 && !self.zero_text.is_empty() {
            return self.zero_text.to_owned();
        }
        format!("{value:.decimals$}", decimals = self.decimals)
    }

    /// `value` rounded to the digits the field shows and moved into the range.
    fn settled(&self, value: f64) -> f64 {
        let scale = 10_f64.powi(i32::try_from(self.decimals).unwrap_or(0));
        ((value * scale).round() / scale).clamp(*self.range.start(), *self.range.end())
    }
}

/// What labels a panel number field from the inside.
#[derive(Clone, Copy)]
pub enum FieldPrefix<'a> {
    /// Nothing: the number starts at the field's left padding (a size field next to a select).
    None,
    /// A word or letter in the secondary colour ("X", "W", "Min W").
    Text(&'a str),
    /// A Phosphor icon.
    Icon(Icon),
    /// A glyph the field paints itself, for the ones Phosphor and the fonts lack (a corner arc, an angle).
    Glyph(fn(&Painter, Rect, Color32)),
}

/// The inside of a panel number field around its number: a label at the left end and a unit attached to the number.
#[derive(Clone, Copy)]
pub struct FieldLabel<'a> {
    pub prefix: FieldPrefix<'a>,
    /// Written right after the number while the field rests ("%", "°"). Typing takes the number alone.
    pub suffix: &'a str,
    /// Said on hover while nothing is wrong with what was typed ("Line height"); empty for none.
    pub tip: &'a str,
}

impl FieldLabel<'_> {
    /// How much of the field's left end the label takes, with the gap before the number.
    fn width(&self, ui: &Ui) -> f32 {
        let label = match self.prefix {
            FieldPrefix::None => return 0.0,
            FieldPrefix::Text(text) => {
                ui.painter().layout_no_wrap(text.to_owned(), panel_font(), Color32::PLACEHOLDER).size().x
            }
            FieldPrefix::Icon(_) | FieldPrefix::Glyph(_) => PREFIX_ICON_SIDE,
        };
        label + PREFIX_GAP
    }

    fn paint(&self, ui: &Ui, rect: Rect) {
        let color = if ui.is_enabled() { overlay::secondary_text(ui) } else { theme::text_tertiary() };
        let left = rect.left() + PADDING_X;
        let painter = ui.painter();
        match self.prefix {
            FieldPrefix::None => {}
            FieldPrefix::Text(text) => {
                painter.text(pos2(left, rect.center().y), Align2::LEFT_CENTER, text, panel_font(), color);
            }
            FieldPrefix::Icon(icon) => icons::paint(painter, icon_square(rect, left), icon, color),
            FieldPrefix::Glyph(glyph) => glyph(painter, icon_square(rect, left), color),
        }
    }
}

/// The square an icon label is painted in, `left` from the field's edge, centred on its height.
fn icon_square(rect: Rect, left: f32) -> Rect {
    Rect::from_min_size(pos2(left, rect.center().y - PREFIX_ICON_SIDE / 2.0), egui::Vec2::splat(PREFIX_ICON_SIDE))
}

/// The panel field's text: the kit's 12 point `Input` text.
fn panel_font() -> egui::FontId {
    theme::regular(theme::UI_SM)
}

/// What the field remembers while it is typed into.
#[derive(Clone)]
struct Typing {
    text: String,
}

/// A drag in progress: the value it began with.
#[derive(Clone, Copy)]
struct Dragging {
    start: f64,
}

/// The field `width` wide and 24 tall. `id_salt` tells it apart from the others of its `Ui`.
pub fn number_input(
    ui: &mut Ui,
    id_salt: impl AsIdSalt,
    value: &mut f64,
    spec: &NumberSpec<'_>,
    width: f32,
) -> Response {
    number_input_in(ui, id_salt, value, spec, None, width)
}

/// [`number_input`] as a panel field (`Input/prefix`): `label` inside its left end, 12 point text, and a typed
/// value that can't be read is marked with the danger edge and says why on hover until the next edit.
pub fn number_input_labelled(
    ui: &mut Ui,
    id_salt: impl AsIdSalt,
    value: &mut f64,
    spec: &NumberSpec<'_>,
    label: &FieldLabel<'_>,
    width: f32,
) -> Response {
    number_input_in(ui, id_salt, value, spec, Some(label), width)
}

fn number_input_in(
    ui: &mut Ui,
    id_salt: impl AsIdSalt,
    value: &mut f64,
    spec: &NumberSpec<'_>,
    label: Option<&FieldLabel<'_>>,
    width: f32,
) -> Response {
    let id = ui.make_persistent_id(id_salt);
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, theme::FIELD_HEIGHT), Sense::click_and_drag());
    response.widget_info(|| egui::WidgetInfo::drag_value(ui.is_enabled(), *value));
    let typing: Option<Typing> = ui.data(|data| data.get_temp(id));
    match typing {
        Some(typing) => type_into(ui, id, rect, &mut response, value, (spec, label), typing),
        None => {
            drag_or_click(ui, id, &mut response, value, spec);
            if ui.is_rect_visible(rect) {
                paint(ui, id, rect, &response, spec.text_of(*value), (spec.unit, label));
            }
        }
    }
    match (typing_error(ui, id), label) {
        (Some(message), Some(_)) => response.tooltip(message),
        (None, Some(label)) if !label.tip.is_empty() => response.tooltip(label.tip),
        _ => response,
    }
}

/// Why the last typed text was not taken, until the user types again.
fn typing_error(ui: &Ui, id: Id) -> Option<&'static str> {
    ui.data(|data| data.get_temp(id.with("error")))
}

/// Drags the value with the pointer, or starts typing on a click.
fn drag_or_click(ui: &mut Ui, id: Id, response: &mut Response, value: &mut f64, spec: &NumberSpec<'_>) {
    if !ui.is_enabled() {
        return;
    }
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    }
    if response.drag_started() {
        ui.data_mut(|data| data.insert_temp(id, Dragging { start: *value }));
    }
    if response.dragged()
        && let Some(Dragging { start }) = ui.data(|data| data.get_temp(id))
    {
        let origin = ui.input(|input| input.pointer.press_origin());
        let now = response.interact_pointer_pos();
        if let (Some(origin), Some(now)) = (origin, now) {
            let pace = ui.input(|input| match (input.modifiers.shift, input.modifiers.alt) {
                (true, false) => FAST_DRAG,
                (false, true) => FINE_DRAG,
                _ => 1.0,
            });
            let dragged = spec.settled(start + f64::from(now.x - origin.x) * spec.speed * pace);
            if dragged != *value {
                *value = dragged;
                response.mark_changed();
            }
        }
    }
    if response.drag_stopped() {
        ui.data_mut(|data| data.remove::<Dragging>(id));
    }
    if response.clicked() {
        ui.data_mut(|data| data.remove::<&'static str>(id.with("error")));
        let text = if *value == 0.0 && !spec.zero_text.is_empty() { "0".to_owned() } else { spec.text_of(*value) };
        ui.data_mut(|data| data.insert_temp(id, Typing { text }));
    }
}

/// The field as a text box: Enter or a click away sets the value, Escape keeps it.
fn type_into(
    ui: &mut Ui,
    id: Id,
    rect: Rect,
    response: &mut Response,
    value: &mut f64,
    (spec, label): (&NumberSpec<'_>, Option<&FieldLabel<'_>>),
    mut typing: Typing,
) {
    let edit_id = id.with("text");
    let is_first_frame = !ui.memory(|memory| memory.has_focus(edit_id));
    let unit_width = unit_width(ui, spec.unit);
    paint_frame(ui, rect, true, false);
    paint_unit(ui, rect, spec.unit);
    let label_width = label.map_or(0.0, |label| {
        label.paint(ui, rect);
        label.width(ui)
    });
    let text_rect = Rect::from_min_max(
        pos2(rect.left() + PADDING_X + label_width, rect.top()),
        pos2(rect.right() - PADDING_X - unit_width, rect.bottom()),
    );
    let edit = egui::TextEdit::singleline(&mut typing.text)
        .id(edit_id)
        .font(if label.is_some() { panel_font() } else { font() })
        .text_color(text_color(ui))
        .frame(egui::Frame::NONE)
        .margin(Margin::ZERO)
        .align(Align2::LEFT_CENTER)
        .desired_width(text_rect.width());
    let edited = ui.put(text_rect, edit);
    if is_first_frame {
        edited.request_focus();
        let length = typing.text.chars().count();
        let mut state = egui::TextEdit::load_state(ui.ctx(), edit_id).unwrap_or_default();
        state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(length))));
        state.store(ui.ctx(), edit_id);
    }
    if edited.lost_focus() && !is_first_frame {
        let is_escape = ui.input(|input| input.key_pressed(Key::Escape));
        ui.data_mut(|data| data.remove::<Typing>(id));
        let is_percent = spec.unit == "%" || label.is_some_and(|label| label.suffix == "%");
        if !is_escape {
            match number_entry::evaluate(&typing.text, *value, is_percent) {
                Ok(typed) => {
                    let typed = spec.settled(typed);
                    if typed != *value {
                        *value = typed;
                        response.mark_changed();
                    }
                }
                Err(message) => {
                    ui.data_mut(|data| {
                        data.insert_temp::<&'static str>(id.with("error"), message);
                    });
                }
            }
        }
        return;
    }
    ui.data_mut(|data| data.insert_temp(id, typing));
}

/// The field at rest: number left, unit right; a panel field has its label before the number and its suffix after.
fn paint(
    ui: &Ui,
    id: Id,
    rect: Rect,
    response: &Response,
    number: String,
    (unit, label): (&str, Option<&FieldLabel<'_>>),
) {
    let has_error = label.is_some() && typing_error(ui, id).is_some();
    paint_frame(ui, rect, response.hovered() || response.dragged(), has_error);
    let color = if ui.is_enabled() { text_color(ui) } else { theme::text_tertiary() };
    let (left, text, text_font) = match label {
        Some(label) => {
            label.paint(ui, rect);
            (rect.left() + PADDING_X + label.width(ui), format!("{number}{}", label.suffix), panel_font())
        }
        None => (rect.left() + PADDING_X, number, font()),
    };
    // A number wider than its field is cut off at the field's edge, never past it.
    let clip = Rect::from_min_max(pos2(left, rect.top()), pos2(rect.right() - PADDING_X / 2.0, rect.bottom()));
    ui.painter().with_clip_rect(clip).text(pos2(left, rect.center().y), Align2::LEFT_CENTER, text, text_font, color);
    paint_unit(ui, rect, unit);
}

/// The field's fill and edge, as the kit's `Input`: the input grey, a hairline on hover, the accent while typed into,
/// the danger colour while a typed value is refused.
fn paint_frame(ui: &Ui, rect: Rect, is_active: bool, has_error: bool) {
    let palette = theme::palette();
    let is_dark_menu = overlay::is_dark_menu(ui);
    let fill = if is_dark_menu { theme::overlay_field() } else { palette.bg_input };
    let outline = fields::field_outline(ui).unwrap_or(Stroke::NONE);
    let edge = if has_error {
        Stroke::new(1.0, theme::danger())
    } else if is_active && ui.is_enabled() && !is_dark_menu {
        fields::field_edge(ui, true).unwrap_or(outline)
    } else {
        outline
    };
    let radius = CornerRadius::same(fields::FIELD_RADIUS);
    ui.painter().rect(rect, radius, fill, edge, StrokeKind::Inside);
}

fn paint_unit(ui: &Ui, rect: Rect, unit: &str) {
    if unit.is_empty() {
        return;
    }
    let color = if ui.is_enabled() { overlay::secondary_text(ui) } else { theme::text_tertiary() };
    ui.painter().text(pos2(rect.right() - PADDING_X, rect.center().y), Align2::RIGHT_CENTER, unit, font(), color);
}

/// Room the unit takes at the right, with the gap before it.
fn unit_width(ui: &Ui, unit: &str) -> f32 {
    if unit.is_empty() {
        return 0.0;
    }
    let galley = ui.painter().layout_no_wrap(unit.to_owned(), font(), egui::Color32::PLACEHOLDER);
    galley.size().x + UNIT_GAP
}

fn font() -> egui::FontId {
    theme::regular(theme::UI_MD)
}

/// The number's colour: the primary text, or white in a dark menu.
fn text_color(ui: &Ui) -> egui::Color32 {
    if overlay::is_dark_menu(ui) { theme::overlay_text() } else { theme::text_primary() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A field 120 points wide at the top left of the frame, with `value`.
    struct Harness {
        ctx: egui::Context,
        value: f64,
        changes: usize,
        /// The field's label when it is a panel field.
        label: Option<FieldLabel<'static>>,
        /// Why the last typed text was refused, as the field has it after the last frame.
        error: Option<&'static str>,
    }

    const FIELD_WIDTH: f32 = 120.0;

    impl Harness {
        fn new(value: f64) -> Self {
            let ctx = egui::Context::default();
            crate::theme::apply(&ctx);
            let mut harness = Harness { ctx, value, changes: 0, label: None, error: None };
            harness.frame(vec![], &NumberSpec::whole(0, 100)); // the app's fonts load one frame after `apply`
            harness
        }

        fn frame(&mut self, events: Vec<egui::Event>, spec: &NumberSpec<'_>) {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 200.0))),
                events,
                ..Default::default()
            };
            let mut value = self.value;
            let mut changed = false;
            let mut error = None;
            let label = self.label.as_ref();
            let mut output = self.ctx.run_ui(input, |ui| {
                changed = number_input_in(ui, "field", &mut value, spec, label, FIELD_WIDTH).changed();
                error = typing_error(ui, ui.make_persistent_id("field"));
            });
            output.textures_delta.clear(); // no renderer in tests
            self.value = value;
            self.error = error;
            self.changes += usize::from(changed);
        }

        fn at(x: f32) -> egui::Pos2 {
            pos2(x, theme::FIELD_HEIGHT * 0.5 + 8.0)
        }

        fn press(&mut self, x: f32, spec: &NumberSpec<'_>) {
            let pos = Self::at(x);
            self.frame(vec![egui::Event::PointerMoved(pos)], spec);
            let event = egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            };
            self.frame(vec![event], spec);
        }

        fn release(&mut self, x: f32, spec: &NumberSpec<'_>) {
            let event = egui::Event::PointerButton {
                pos: Self::at(x),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            };
            self.frame(vec![event], spec);
        }

        fn drag(&mut self, from: f32, to: f32, spec: &NumberSpec<'_>) {
            self.press(from, spec);
            self.frame(vec![egui::Event::PointerMoved(Self::at((from + to) * 0.5))], spec);
            self.frame(vec![egui::Event::PointerMoved(Self::at(to))], spec);
            self.release(to, spec);
        }

        fn click(&mut self, x: f32, spec: &NumberSpec<'_>) {
            self.press(x, spec);
            self.release(x, spec);
            self.frame(vec![], spec);
        }

        fn key(&mut self, key: Key, spec: &NumberSpec<'_>) {
            let event = |pressed| egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            };
            self.frame(vec![event(true)], spec);
            self.frame(vec![event(false)], spec);
        }
    }

    #[test]
    fn dragging_the_field_changes_the_value_by_the_distance_and_stays_in_range() {
        let mut harness = Harness::new(40.0);
        let spec = NumberSpec { unit: "px", ..NumberSpec::whole(8, 100) };
        harness.drag(60.0, 75.0, &spec);
        assert_eq!(harness.value, 55.0, "15 points right is +15 at one per point");
        assert!(harness.changes > 0);
        harness.drag(100.0, 10.0, &spec);
        assert_eq!(harness.value, 8.0, "a drag stops at the lowest value");
    }

    #[test]
    fn a_click_without_a_drag_leaves_the_value_alone() {
        let mut harness = Harness::new(24.0);
        let spec = NumberSpec { unit: "px", ..NumberSpec::whole(4, 400) };
        harness.click(60.0, &spec);
        assert_eq!(harness.value, 24.0);
        assert_eq!(harness.changes, 0, "opening the field to type changes nothing");
    }

    #[test]
    fn typing_a_number_or_an_expression_and_pressing_enter_sets_it_within_the_range() {
        let mut harness = Harness::new(24.0);
        let spec = NumberSpec { unit: "px", ..NumberSpec::whole(4, 400) };
        harness.click(60.0, &spec);
        harness.frame(vec![egui::Event::Text("10*2".into())], &spec);
        harness.key(Key::Enter, &spec);
        assert_eq!(harness.value, 20.0, "the whole old text was selected, so the typed one replaced it");
        harness.click(60.0, &spec);
        harness.frame(vec![egui::Event::Text("9000".into())], &spec);
        harness.key(Key::Enter, &spec);
        assert_eq!(harness.value, 400.0, "a value past the range is moved to its end");
    }

    #[test]
    fn escape_keeps_the_old_value_and_a_text_that_is_not_a_number_is_dropped() {
        let mut harness = Harness::new(24.0);
        let spec = NumberSpec::whole(4, 400);
        harness.click(60.0, &spec);
        harness.frame(vec![egui::Event::Text("77".into())], &spec);
        harness.key(Key::Escape, &spec);
        assert_eq!(harness.value, 24.0, "Escape cancels");
        harness.click(60.0, &spec);
        harness.frame(vec![egui::Event::Text("abc".into())], &spec);
        harness.key(Key::Enter, &spec);
        assert_eq!(harness.value, 24.0, "words are not a number");
    }

    #[test]
    fn a_value_is_rounded_to_the_digits_the_field_shows_and_zero_can_read_as_a_word() {
        let spec = NumberSpec { decimals: 1, ..NumberSpec::whole(0, 10) };
        assert_eq!(spec.settled(2.449), 2.4);
        assert_eq!(spec.text_of(2.4), "2.4");
        let columns = NumberSpec { zero_text: "Auto", ..NumberSpec::whole(0, 12) };
        assert_eq!(columns.text_of(0.0), "Auto");
        assert_eq!(columns.text_of(3.0), "3");
    }

    /// A panel field: "X" before the number and a "%" after it.
    fn percent_field(value: f64) -> Harness {
        let mut harness = Harness::new(value);
        harness.label = Some(FieldLabel { prefix: FieldPrefix::Text("X"), suffix: "%", tip: "Horizontal" });
        harness
    }

    #[test]
    fn a_panel_field_with_a_label_takes_typed_values_like_a_plain_one() {
        let mut harness = percent_field(50.0);
        let spec = NumberSpec::whole(0, 100);
        harness.drag(60.0, 70.0, &spec);
        assert_eq!(harness.value, 60.0, "the label does not take the drag");
        harness.click(60.0, &spec);
        harness.frame(vec![egui::Event::Text("20+5".into())], &spec);
        harness.key(Key::Enter, &spec);
        assert_eq!(harness.value, 25.0);
        assert_eq!(harness.error, None);
    }

    #[test]
    fn a_panel_field_says_why_a_typed_text_was_refused_until_the_next_edit() {
        let mut harness = percent_field(50.0);
        let spec = NumberSpec::whole(0, 100);
        harness.click(60.0, &spec);
        harness.frame(vec![egui::Event::Text("abc".into())], &spec);
        harness.key(Key::Enter, &spec);
        assert_eq!(harness.value, 50.0, "the old value stays");
        assert!(harness.error.is_some(), "the field keeps the reason for its danger edge");
        harness.click(60.0, &spec);
        assert_eq!(harness.error, None, "opening the field again clears it");
    }
}
