//! Choice controls from the kit: `Checkbox` (checked, unchecked, indeterminate), `Radio`, `SegmentedControl` (text
//! or icon segments), panel `Tabs` and `Slider`.
//!
//! They return the egui `Response`; `changed()` is set when the value changes. The caller turns a change into a
//! Command when it edits the model.

use super::{BadgeKind, TooltipExt, badge, focus_ring};
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};

/// Side of a checkbox box and of a radio circle (`Checkbox`, `Radio`).
const CHOICE_SIDE: f32 = 16.0;
/// Gap between the box and its label.
const CHOICE_LABEL_GAP: f32 = 8.0;
/// Height of a segmented control and of a tab (`SegmentedControl`, `Tabs`).
const SEGMENT_HEIGHT: f32 = 24.0;
/// Inset of the selected segment inside the track.
const SEGMENT_INSET: f32 = 2.0;
/// Text inset left and right in a segment or a tab.
const SEGMENT_PADDING_X: f32 = 8.0;
/// Width of an icon-only segment.
const ICON_SEGMENT_WIDTH: f32 = 28.0;
/// Height of the top bar's mode switcher track (`ModeSwitcher`).
const MODE_SWITCHER_HEIGHT: f32 = 28.0;
/// Gap between a segment's icon, its word and its "Soon" badge.
const SEGMENT_ICON_GAP: f32 = 6.0;
/// Gap between tabs, and between a tab's label and its count.
const TAB_GAP: f32 = 4.0;
const TAB_COUNT_GAP: f32 = 6.0;

// ---------------------------------------------------------------------------------------------------------------
// Checkbox and radio
// ---------------------------------------------------------------------------------------------------------------

/// What a checkbox shows. `Mixed` is the indeterminate state: some of the selection is checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckState {
    Unchecked,
    Checked,
    Mixed,
}

/// Checkbox with an optional label (`Checkbox`): an accent box with a white check when checked. Clicking flips
/// `is_checked`.
pub fn checkbox(ui: &mut Ui, is_checked: &mut bool, label: &str) -> Response {
    let state = if *is_checked { CheckState::Checked } else { CheckState::Unchecked };
    let mut response = checkbox_state(ui, state, label);
    if response.clicked() {
        *is_checked = !*is_checked;
        response.mark_changed();
    }
    response
}

/// Checkbox that shows `state` and only reports clicks: the caller decides what a click on `Mixed` does (usually
/// "check all").
pub fn checkbox_state(ui: &mut Ui, state: CheckState, label: &str) -> Response {
    let (rect, response, box_rect) = allocate_choice(ui, label);
    let is_checked = state == CheckState::Checked;
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), is_checked, label));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    paint_checkbox(ui, box_rect, state, &response);
    paint_choice_label(ui, rect, label);
    response
}

/// Paints the kit's checkbox box in `box_rect` (16 px) showing `state`, for a row that takes the click itself (a
/// filter row in a menu). `response` is that row's: its hover and press tint the box.
pub fn paint_checkbox(ui: &Ui, box_rect: Rect, state: CheckState, response: &Response) {
    let palette = theme::palette();
    let is_enabled = ui.is_enabled();
    let is_on = state != CheckState::Unchecked;
    let painter = ui.painter();
    let radius = CornerRadius::same(theme::RADIUS_SM);
    match (is_enabled, is_on) {
        (true, true) => {
            painter.rect_filled(box_rect, radius, pick_accent(response));
        }
        (false, _) => {
            painter.rect_filled(box_rect, radius, palette.bg_input);
        }
        (true, false) => {
            painter.rect_filled(box_rect, radius, palette.bg_panel);
            let border = if response.hovered() { palette.icon_secondary } else { palette.border_strong };
            painter.rect_stroke(box_rect, radius, Stroke::new(1.0, border), StrokeKind::Inside);
        }
    }
    let mark_color = if is_enabled { palette.icon_on_accent } else { palette.icon_disabled };
    let mark_rect = box_rect.shrink(2.0);
    match state {
        CheckState::Checked => icons::paint(painter, mark_rect, Icon::Check, mark_color),
        CheckState::Mixed => icons::paint(painter, mark_rect, Icon::Minus, mark_color),
        CheckState::Unchecked => {}
    }
    focus_ring(ui, response, box_rect, theme::RADIUS_SM);
}

/// Side of a checkbox box, for rows that paint one with [`paint_checkbox`].
pub const CHECKBOX_SIDE: f32 = CHOICE_SIDE;

/// Radio button with a label (`Radio`). Returns the response; the caller selects on `clicked()`.
pub fn radio(ui: &mut Ui, is_selected: bool, label: &str) -> Response {
    let (rect, response, circle_rect) = allocate_choice(ui, label);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, ui.is_enabled(), is_selected, label));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let palette = theme::palette();
    let painter = ui.painter();
    let center = circle_rect.center();
    let radius = CHOICE_SIDE / 2.0;
    match (ui.is_enabled(), is_selected) {
        (true, true) => {
            painter.circle_filled(center, radius, pick_accent(&response));
            painter.circle_filled(center, radius * 0.375, palette.icon_on_accent);
        }
        (false, _) => {
            painter.circle_filled(center, radius, palette.bg_input);
        }
        (true, false) => {
            let border = if response.hovered() { palette.icon_secondary } else { palette.border_strong };
            painter.circle(center, radius - 0.5, palette.bg_panel, Stroke::new(1.0, border));
        }
    }
    focus_ring(ui, &response, circle_rect, theme::RADIUS_LG);
    paint_choice_label(ui, rect, label);
    response
}

/// Radio for one value of `current`: selects `value` when clicked and marks the response changed.
pub fn radio_value<T: PartialEq>(ui: &mut Ui, current: &mut T, value: T, label: &str) -> Response {
    let mut response = radio(ui, *current == value, label);
    if response.clicked() && *current != value {
        *current = value;
        response.mark_changed();
    }
    response
}

fn pick_accent(response: &Response) -> Color32 {
    let palette = theme::palette();
    if response.is_pointer_button_down_on() {
        return palette.accent_pressed;
    }
    if response.hovered() {
        return palette.accent_hover;
    }
    palette.accent
}

/// The row of a checkbox or radio (24 tall), its response, and the 16 px box at its left.
fn allocate_choice(ui: &mut Ui, label: &str) -> (Rect, Response, Rect) {
    let label_width = if label.is_empty() {
        0.0
    } else {
        let galley = ui.painter().layout_no_wrap(label.to_owned(), theme::regular(theme::UI_MD), Color32::PLACEHOLDER);
        CHOICE_LABEL_GAP + galley.size().x
    };
    let size = vec2(CHOICE_SIDE + label_width, theme::FIELD_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let box_rect = Rect::from_min_size(pos2(rect.left(), rect.center().y - CHOICE_SIDE / 2.0), Vec2::splat(CHOICE_SIDE));
    (rect, response, box_rect)
}

fn paint_choice_label(ui: &Ui, rect: Rect, label: &str) {
    if label.is_empty() {
        return;
    }
    let color = if ui.is_enabled() { theme::text_primary() } else { theme::text_tertiary() };
    let pos = pos2(rect.left() + CHOICE_SIDE + CHOICE_LABEL_GAP, rect.center().y);
    ui.painter().text(pos, Align2::LEFT_CENTER, label, theme::regular(theme::UI_MD), color);
}

// ---------------------------------------------------------------------------------------------------------------
// Segmented control and tabs
// ---------------------------------------------------------------------------------------------------------------

/// What one segment shows: a word, an icon with its name (used as tooltip and accessible label), or both.
#[derive(Clone, Copy, Debug)]
pub enum SegmentContent<'a> {
    Text(&'a str),
    Icon(Icon, &'a str),
    /// An icon before the word (the mode switcher's "Draft").
    IconText(Icon, &'a str),
}

impl<'a> SegmentContent<'a> {
    fn name(self) -> &'a str {
        match self {
            SegmentContent::Text(text) | SegmentContent::Icon(_, text) | SegmentContent::IconText(_, text) => text,
        }
    }
}

/// One option of a segmented control.
#[derive(Clone, Copy, Debug)]
pub struct Segment<'a, T> {
    pub value: T,
    pub content: SegmentContent<'a>,
    /// Why the option can't be picked yet: the segment is disabled, shows a "Soon" badge after its word, and the
    /// reason is its tooltip. `None` for an option that works.
    pub unavailable: Option<&'a str>,
}

impl<'a, T> Segment<'a, T> {
    pub const fn new(value: T, content: SegmentContent<'a>) -> Self {
        Self { value, content, unavailable: None }
    }

    /// Disables the option with a "Soon" badge; `reason` is its tooltip ("Design mode is coming soon").
    pub fn unavailable(mut self, reason: &'a str) -> Self {
        self.unavailable = Some(reason);
        self
    }
}

/// Which kit component a segmented row is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentedKind {
    /// `SegmentedControl`: 24 tall, 12 px text (Home's view toggle, search tabs).
    Control,
    /// `ModeSwitcher` in the top bar: 28 tall, 13 px text, the chosen mode's icon in the accent.
    ModeSwitcher,
}

impl SegmentedKind {
    fn track_height(self) -> f32 {
        match self {
            SegmentedKind::Control => SEGMENT_HEIGHT,
            SegmentedKind::ModeSwitcher => MODE_SWITCHER_HEIGHT,
        }
    }

    fn font(self) -> egui::FontId {
        match self {
            SegmentedKind::Control => theme::medium(theme::UI_SM),
            SegmentedKind::ModeSwitcher => theme::medium(theme::UI_MD),
        }
    }

    fn icon_segment_width(self) -> f32 {
        match self {
            SegmentedKind::Control => ICON_SEGMENT_WIDTH,
            SegmentedKind::ModeSwitcher => self.track_height() - SEGMENT_INSET * 2.0,
        }
    }
}

/// Segmented control (`SegmentedControl`, 2 to 4 options): a grey track, the selected segment raised on it.
/// Clicking a segment sets `current`; the returned response is the whole control, `changed()` when it changed.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, current: &mut T, segments: &[Segment<'_, T>]) -> Response {
    segmented_as(ui, SegmentedKind::Control, current, segments)
}

/// [`segmented`] drawn as the kit component `kind`.
pub fn segmented_as<T: PartialEq + Copy>(
    ui: &mut Ui,
    kind: SegmentedKind,
    current: &mut T,
    segments: &[Segment<'_, T>],
) -> Response {
    let widths: Vec<f32> = segments.iter().map(|segment| segment_width(ui, kind, segment)).collect();
    let width = widths.iter().sum::<f32>() + SEGMENT_INSET * 2.0;
    // The whole control is allocated once and each segment only senses its part of it, so in a right-to-left row
    // the next widget starts after the control instead of over its left segments.
    let (track, mut control) = ui.allocate_exact_size(vec2(width, kind.track_height()), Sense::hover());
    super::fields::paint_field_fill(ui, track, theme::bg_input());
    let segment_height = kind.track_height() - SEGMENT_INSET * 2.0;
    let mut x = track.left() + SEGMENT_INSET;
    for (index, (segment, segment_width)) in segments.iter().zip(widths).enumerate() {
        let rect = Rect::from_min_size(pos2(x, track.top() + SEGMENT_INSET), vec2(segment_width, segment_height));
        x += segment_width;
        let is_selected = *current == segment.value;
        let sense = if segment.unavailable.is_none() { Sense::click() } else { Sense::hover() };
        let response = ui.interact(rect, control.id.with(index), sense);
        paint_segment(ui, kind, rect, &response, segment, is_selected);
        if response.clicked() && !is_selected && segment.unavailable.is_none() {
            *current = segment.value;
            control.mark_changed();
        }
    }
    control
}

fn segment_width<T>(ui: &Ui, kind: SegmentedKind, segment: &Segment<'_, T>) -> f32 {
    let measure = |text: &str| ui.painter().layout_no_wrap(text.to_owned(), kind.font(), Color32::PLACEHOLDER).size().x;
    let content = match segment.content {
        SegmentContent::Icon(..) => return kind.icon_segment_width(),
        SegmentContent::Text(text) => measure(text),
        SegmentContent::IconText(_, text) => theme::ICON_SIZE + SEGMENT_ICON_GAP + measure(text),
    };
    let badge = match segment.unavailable {
        Some(_) => SEGMENT_ICON_GAP + super::badge_width(ui.painter(), super::SOON),
        None => 0.0,
    };
    content + badge + SEGMENT_PADDING_X * 2.0
}

fn paint_segment<T>(
    ui: &Ui,
    kind: SegmentedKind,
    rect: Rect,
    response: &Response,
    segment: &Segment<'_, T>,
    is_selected: bool,
) {
    let palette = theme::palette();
    let is_available = ui.is_enabled() && segment.unavailable.is_none();
    let name = segment.content.name();
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, is_available, is_selected, name));
    let painter = ui.painter();
    let radius = CornerRadius::same(theme::RADIUS_SM);
    if is_selected {
        painter.add(theme::shadow_sm().as_shape(rect, radius));
        painter.rect_filled(rect, radius, selected_segment_fill(palette));
    } else if response.hovered() && is_available {
        painter.rect_filled(rect, radius, palette.bg_hover);
    }
    focus_ring(ui, response, rect, theme::RADIUS_SM);
    let color = match (is_available, is_selected) {
        // A disabled option may use the tertiary colour; its "Soon" badge carries the readable text.
        (false, false) => palette.text_tertiary,
        (_, true) => palette.text_primary,
        (true, false) => palette.text_secondary,
    };
    let icon_color = match (is_available, is_selected, kind) {
        (false, false, _) => palette.icon_disabled,
        (_, true, SegmentedKind::ModeSwitcher) => palette.accent,
        (_, true, SegmentedKind::Control) => palette.text_primary,
        (true, false, SegmentedKind::ModeSwitcher) => palette.icon_default,
        (true, false, SegmentedKind::Control) => palette.text_secondary,
    };
    let text_left = match segment.content {
        SegmentContent::Icon(icon, _) => {
            let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(theme::ICON_SIZE));
            icons::paint(painter, icon_rect, icon, icon_color);
            None
        }
        SegmentContent::Text(text) => Some((rect.left() + SEGMENT_PADDING_X, text)),
        SegmentContent::IconText(icon, text) => {
            let icon_min = pos2(rect.left() + SEGMENT_PADDING_X, rect.center().y - theme::ICON_SIZE / 2.0);
            let icon_rect = Rect::from_min_size(icon_min, Vec2::splat(theme::ICON_SIZE));
            icons::paint(painter, icon_rect, icon, icon_color);
            Some((icon_rect.right() + SEGMENT_ICON_GAP, text))
        }
    };
    if let Some((left, text)) = text_left {
        let label = painter.text(pos2(left, rect.center().y), Align2::LEFT_CENTER, text, kind.font(), color);
        if segment.unavailable.is_some() {
            let badge_left = pos2(label.right() + SEGMENT_ICON_GAP, rect.center().y);
            super::paint_badge(painter, badge_left, BadgeKind::Soon, super::SOON);
        }
    }
    let tooltip = match (segment.unavailable, segment.content) {
        (Some(reason), _) => reason,
        (None, SegmentContent::Icon(_, name)) => name,
        (None, SegmentContent::Text(_) | SegmentContent::IconText(..)) => "",
    };
    response.clone().tooltip(tooltip);
}

/// The raised segment's fill: `bg/elevated`, lifted with `bg/pressed` where the track (`bg/input`) is the same grey
/// (the dark theme), so the chosen option still shows.
fn selected_segment_fill(palette: &theme::Palette) -> Color32 {
    if palette.bg_elevated == palette.bg_input {
        return super::over(palette.bg_pressed, palette.bg_elevated);
    }
    palette.bg_elevated
}

/// One panel tab; `count` adds the accent count badge (the left panel's "Unsorted 4").
#[derive(Clone, Copy, Debug)]
pub struct Tab<'a, T> {
    pub value: T,
    pub label: &'a str,
    pub count: Option<usize>,
    /// Shown on hover when not empty ("What waits on this board without a place on its canvas").
    pub tooltip: &'a str,
}

/// Panel tabs (`Tabs`): the active tab is a grey pill with semibold text, the others secondary text. Clicking a tab
/// sets `current`; the returned response is the row, `changed()` when it changed.
pub fn tabs<T: PartialEq + Copy>(ui: &mut Ui, current: &mut T, tabs: &[Tab<'_, T>]) -> Response {
    let mut changed = false;
    let mut row = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = TAB_GAP;
            for tab in tabs {
                let is_active = *current == tab.value;
                if paint_tab(ui, tab, is_active).tooltip(tab.tooltip).clicked() && !is_active {
                    *current = tab.value;
                    changed = true;
                }
            }
        })
        .response;
    if changed {
        row.mark_changed();
    }
    row
}

fn paint_tab<T>(ui: &mut Ui, tab: &Tab<'_, T>, is_active: bool) -> Response {
    let palette = theme::palette();
    let font = if is_active { theme::semibold(theme::UI_SM) } else { theme::regular(theme::UI_SM) };
    let color = if is_active { palette.text_primary } else { palette.text_secondary };
    let galley = ui.painter().layout_no_wrap(tab.label.to_owned(), font, color);
    let count_text = tab.count.map(|count| count.to_string());
    let count_width = match &count_text {
        Some(text) => {
            let count_galley = ui.painter().layout_no_wrap(text.clone(), theme::medium(theme::UI_XS), color);
            TAB_COUNT_GAP + (count_galley.size().x + 12.0).max(16.0)
        }
        None => 0.0,
    };
    let width = galley.size().x + count_width + SEGMENT_PADDING_X * 2.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, SEGMENT_HEIGHT), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, ui.is_enabled(), is_active, tab.label));
    let fill = if is_active || response.hovered() { palette.bg_hover } else { Color32::TRANSPARENT };
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_MD, fill);
    focus_ring(ui, &response, rect, theme::RADIUS_MD);
    let text_pos = pos2(rect.left() + SEGMENT_PADDING_X, rect.center().y - galley.size().y / 2.0);
    painter.galley(text_pos, galley.clone(), color);
    if let Some(text) = count_text {
        let badge_left = text_pos.x + galley.size().x + TAB_COUNT_GAP;
        let badge_rect = Rect::from_min_max(pos2(badge_left, rect.top()), pos2(rect.right(), rect.bottom()));
        let layout = egui::Layout::left_to_right(egui::Align::Center);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(badge_rect).layout(layout));
        badge(&mut child, BadgeKind::Count, &text);
    }
    response
}

// ---------------------------------------------------------------------------------------------------------------
// Slider
// ---------------------------------------------------------------------------------------------------------------

/// Slider (`Slider`): an accent fill up to a white knob on a grey rail. `unit` (such as `"%"`) shows the value in a
/// field on the right (`withField`); empty hides it. Drag or click the rail, or use ←/→ while it has focus.
/// `changed()` while the value moves.
pub fn slider(ui: &mut Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>, unit: &str) -> Response {
    let (min, max) = (*range.start(), *range.end());
    let width = ui.available_width().min(SLIDER_DEFAULT_WIDTH);
    let rail_width = if unit.is_empty() { width } else { (width - SLIDER_FIELD_WIDTH - 8.0).max(SLIDER_MIN_WIDTH) };
    let (rect, mut response) =
        ui.allocate_exact_size(vec2(rail_width, theme::FIELD_HEIGHT), Sense::click_and_drag());
    response.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), f64::from(*value), ""));
    let rail = rect.shrink2(vec2(SLIDER_KNOB_RADIUS, 0.0));
    let before = *value;
    if let Some(pointer) = response.interact_pointer_pos() {
        let t = ((pointer.x - rail.left()) / rail.width()).clamp(0.0, 1.0);
        *value = min + (max - min) * t;
    }
    if response.has_focus() {
        let step = (max - min) / SLIDER_KEY_STEPS;
        let is_left = ui.input(|input| input.key_pressed(egui::Key::ArrowLeft));
        let is_right = ui.input(|input| input.key_pressed(egui::Key::ArrowRight));
        if is_left {
            *value = (*value - step).max(min);
        }
        if is_right {
            *value = (*value + step).min(max);
        }
    }
    if *value != before {
        response.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        paint_slider(ui, &response, rail, (*value - min) / (max - min).max(f32::EPSILON));
    }
    if unit.is_empty() {
        return response;
    }
    let field = super::NumberInput::new(value).unit(unit).range(min..=max).width(SLIDER_FIELD_WIDTH);
    response | field.show(ui)
}

fn paint_slider(ui: &Ui, response: &Response, rail: Rect, fraction: f32) {
    let palette = theme::palette();
    let painter = ui.painter();
    let center_y = rail.center().y;
    let rail_rect = Rect::from_min_max(pos2(rail.left(), center_y - 2.0), pos2(rail.right(), center_y + 2.0));
    painter.rect_filled(rail_rect, CornerRadius::same(2), palette.bg_pressed);
    let knob_x = rail.left() + rail.width() * fraction.clamp(0.0, 1.0);
    let fill_color = if ui.is_enabled() { palette.accent } else { palette.icon_disabled };
    let fill_rect = Rect::from_min_max(rail_rect.min, pos2(knob_x, rail_rect.bottom()));
    painter.rect_filled(fill_rect, CornerRadius::same(2), fill_color);
    let knob = pos2(knob_x, center_y);
    let border = if response.hovered() || response.dragged() { palette.icon_secondary } else { palette.border_strong };
    painter.circle(knob, SLIDER_KNOB_RADIUS, palette.bg_elevated, Stroke::new(1.0, border));
    if response.has_focus() {
        let ring = Stroke::new(theme::FOCUS_RING_WIDTH, palette.accent);
        painter.circle_stroke(knob, SLIDER_KNOB_RADIUS + theme::FOCUS_RING_OFFSET + 1.0, ring);
    }
}

/// Width of a slider with no room limit, and the least its rail gets next to a value field.
const SLIDER_DEFAULT_WIDTH: f32 = 208.0;
const SLIDER_MIN_WIDTH: f32 = 64.0;
/// Width of a slider's value field.
const SLIDER_FIELD_WIDTH: f32 = 64.0;
/// Knob radius (a 12 px knob).
const SLIDER_KNOB_RADIUS: f32 = 6.0;
/// Arrow keys move the value by 1/`SLIDER_KEY_STEPS` of the range.
const SLIDER_KEY_STEPS: f32 = 100.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum View {
        Grid,
        List,
    }

    #[test]
    fn in_a_right_to_left_row_the_next_widget_starts_after_the_whole_control() {
        let ctx = egui::Context::default();
        let mut rects = None;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut view = View::Grid;
                let segments = [
                    Segment::new(View::Grid, SegmentContent::Icon(Icon::SquaresFour, "Grid")),
                    Segment::new(View::List, SegmentContent::Icon(Icon::List, "List")),
                ];
                let control = segmented(ui, &mut view, &segments);
                let (next, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                rects = Some((control.rect, next));
            });
        });
        output.textures_delta.clear(); // no renderer in tests
        let (control, next) = rects.expect("the frame ran");
        assert!(next.right() <= control.left(), "next {next:?} overlaps the control {control:?}");
    }

    #[test]
    fn an_unavailable_segment_is_wider_by_its_soon_badge() {
        let ctx = egui::Context::default();
        let mut widths = None;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let plain = Segment::new(View::Grid, SegmentContent::Text("Design"));
            let soon = plain.unavailable("Coming soon");
            let kind = SegmentedKind::Control;
            widths = Some((segment_width(ui, kind, &plain), segment_width(ui, kind, &soon)));
        });
        output.textures_delta.clear(); // no renderer in tests
        let (plain, soon) = widths.expect("the frame ran");
        assert!(soon > plain + 16.0, "plain {plain}, with badge {soon}");
    }
}
