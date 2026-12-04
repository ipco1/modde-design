//! Choice controls from the kit: `Checkbox` (checked, unchecked), `Radio`, `SegmentedControl` (text or icon
//! segments) and panel `Tabs`.
//!
//! They return the egui `Response`; `changed()` is set when the value changes. The caller turns a change into a
//! Command when it edits the model.

use super::{BadgeKind, TooltipExt, badge, focus_ring};
use crate::i18n::tr;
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
/// The Settings window's segments (pen `50 · Settings`, Interface scale and Time format): 10 px of padding, 2 px
/// apart.
const SETTINGS_SEGMENT_PADDING_X: f32 = 10.0;
const SETTINGS_SEGMENT_GAP: f32 = 2.0;
/// Corner radius of a segmented control's track (pen `SegmentedControl`, Settings' `Segmented`: 6).
const SEGMENTED_TRACK_RADIUS: u8 = theme::RADIUS_MD;
/// Width of an icon-only segment.
const ICON_SEGMENT_WIDTH: f32 = 28.0;
/// The properties panel's rows (pen `Props/Layout` direction, `Props/Typography` align and resize): a segment is 32
/// wide and 2 px from the next, so four of them are 138 wide in the 216 column.
const PROPS_SEGMENT_WIDTH: f32 = 32.0;
const PROPS_SEGMENT_GAP: f32 = 2.0;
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

/// What a checkbox shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckState {
    Unchecked,
    Checked,
    /// Several things with different answers: the accent box with a dash (the kit's mixed input state).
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
    let label = tr(label);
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
            let border = if response.hovered() { palette.icon_secondary } else { palette.border_control };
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
    let label = tr(label);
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
            let border = if response.hovered() { palette.icon_secondary } else { palette.border_control };
            painter.circle(center, radius - 0.5, palette.bg_panel, Stroke::new(1.0, border));
        }
    }
    focus_ring(ui, &response, circle_rect, theme::RADIUS_LG);
    paint_choice_label(ui, rect, label);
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
    let box_rect = Rect::from_min_size(
        pos2(rect.left(), rect.center().y - CHOICE_SIDE / 2.0),
        Vec2::splat(CHOICE_SIDE),
    );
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
    /// A glyph the caller paints in the icon's square (a line cap, a line join: Phosphor has none), with its name for
    /// the tooltip and the accessible label.
    Glyph(fn(&egui::Painter, Rect, Color32), &'a str),
}

impl<'a> SegmentContent<'a> {
    fn name(self) -> &'a str {
        match self {
            SegmentContent::Text(text)
            | SegmentContent::Icon(_, text)
            | SegmentContent::IconText(_, text)
            | SegmentContent::Glyph(_, text) => text,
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
    /// The icon colour while this segment is chosen in a `ModeSwitcher` (the mode's `mode/*` colour). `None` uses
    /// the accent.
    pub chosen_icon: Option<Color32>,
}

impl<'a, T> Segment<'a, T> {
    pub const fn new(value: T, content: SegmentContent<'a>) -> Self {
        Self { value, content, unavailable: None, chosen_icon: None }
    }

    /// Paints the icon in `color` while the segment is chosen (`ModeSwitcher`: each mode in its brand colour).
    pub fn chosen_icon(mut self, color: Color32) -> Self {
        self.chosen_icon = Some(color);
        self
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
    /// `ModeSwitcher` in the top bar: 28 tall, 13 px text, the chosen mode's icon in its `mode/*` colour.
    ModeSwitcher,
    /// The Settings window's rows (pen `50 · Settings`): 24 tall, 11 px Medium text, segments 2 px apart, the
    /// chosen one on `bg/panel`.
    Settings,
    /// The Design properties panel's rows (pen `Props/*`): 24 tall, segments 32 wide and 2 px apart, the chosen one
    /// raised like `Control`'s.
    Props,
}

impl SegmentedKind {
    fn track_height(self) -> f32 {
        match self {
            SegmentedKind::Control | SegmentedKind::Settings | SegmentedKind::Props => SEGMENT_HEIGHT,
            SegmentedKind::ModeSwitcher => MODE_SWITCHER_HEIGHT,
        }
    }

    fn font(self) -> egui::FontId {
        match self {
            SegmentedKind::Control | SegmentedKind::Props => theme::medium(theme::UI_SM),
            SegmentedKind::ModeSwitcher => theme::medium(theme::UI_MD),
            SegmentedKind::Settings => theme::medium(theme::UI_XS),
        }
    }

    fn icon_segment_width(self) -> f32 {
        match self {
            SegmentedKind::Control | SegmentedKind::Settings => ICON_SEGMENT_WIDTH,
            SegmentedKind::Props => PROPS_SEGMENT_WIDTH,
            SegmentedKind::ModeSwitcher => self.track_height() - SEGMENT_INSET * 2.0,
        }
    }

    fn padding_x(self) -> f32 {
        match self {
            SegmentedKind::Control | SegmentedKind::ModeSwitcher | SegmentedKind::Props => SEGMENT_PADDING_X,
            SegmentedKind::Settings => SETTINGS_SEGMENT_PADDING_X,
        }
    }

    /// Space between two segments.
    fn gap(self) -> f32 {
        match self {
            SegmentedKind::Control | SegmentedKind::ModeSwitcher => 0.0,
            SegmentedKind::Settings => SETTINGS_SEGMENT_GAP,
            SegmentedKind::Props => PROPS_SEGMENT_GAP,
        }
    }

    fn selected_fill(self, palette: &theme::Palette) -> Color32 {
        match self {
            SegmentedKind::Control | SegmentedKind::ModeSwitcher | SegmentedKind::Props => {
                selected_segment_fill(palette)
            }
            SegmentedKind::Settings => palette.bg_panel,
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
    let translated = translated_segments(segments);
    let segments = translated.as_slice();
    let widths: Vec<f32> = segments.iter().map(|segment| segment_width(ui, kind, segment)).collect();
    let gaps = kind.gap() * segments.len().saturating_sub(1) as f32;
    let width = widths.iter().sum::<f32>() + gaps + SEGMENT_INSET * 2.0;
    // The whole control is allocated once and each segment only senses its part of it, so in a right-to-left row
    // the next widget starts after the control instead of over its left segments.
    let (track, mut control) = ui.allocate_exact_size(vec2(width, kind.track_height()), Sense::hover());
    super::fields::paint_field_fill(ui, track, SEGMENTED_TRACK_RADIUS, theme::bg_input());
    let segment_height = kind.track_height() - SEGMENT_INSET * 2.0;
    let mut x = track.left() + SEGMENT_INSET;
    for (index, (segment, segment_width)) in segments.iter().zip(widths).enumerate() {
        let rect = Rect::from_min_size(pos2(x, track.top() + SEGMENT_INSET), vec2(segment_width, segment_height));
        x += segment_width + kind.gap();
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

/// The segments with their words in the interface language. Their tooltips are translated where they show.
fn translated_segments<'a, T: Copy>(segments: &[Segment<'a, T>]) -> Vec<Segment<'a, T>> {
    let translate = |content: SegmentContent<'a>| match content {
        SegmentContent::Text(text) => SegmentContent::Text(tr(text)),
        SegmentContent::Icon(icon, name) => SegmentContent::Icon(icon, tr(name)),
        SegmentContent::IconText(icon, text) => SegmentContent::IconText(icon, tr(text)),
        SegmentContent::Glyph(glyph, name) => SegmentContent::Glyph(glyph, tr(name)),
    };
    segments.iter().map(|segment| Segment { content: translate(segment.content), ..*segment }).collect()
}

fn segment_width<T>(ui: &Ui, kind: SegmentedKind, segment: &Segment<'_, T>) -> f32 {
    let measure = |text: &str| ui.painter().layout_no_wrap(text.to_owned(), kind.font(), Color32::PLACEHOLDER).size().x;
    let content = match segment.content {
        SegmentContent::Icon(..) | SegmentContent::Glyph(..) => return kind.icon_segment_width(),
        SegmentContent::Text(text) => measure(text),
        SegmentContent::IconText(_, text) => theme::ICON_SIZE + SEGMENT_ICON_GAP + measure(text),
    };
    let badge = match segment.unavailable {
        Some(_) => SEGMENT_ICON_GAP + super::badge_width(ui.painter(), tr(super::SOON)),
        None => 0.0,
    };
    content + badge + kind.padding_x() * 2.0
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
        painter.rect_filled(rect, radius, kind.selected_fill(palette));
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
        (_, true, SegmentedKind::ModeSwitcher) => segment.chosen_icon.unwrap_or(palette.accent),
        (_, true, SegmentedKind::Control | SegmentedKind::Settings | SegmentedKind::Props) => palette.text_primary,
        (true, false, SegmentedKind::ModeSwitcher) => palette.icon_default,
        (true, false, SegmentedKind::Control | SegmentedKind::Settings | SegmentedKind::Props) => {
            palette.text_secondary
        }
    };
    let text_left = match segment.content {
        SegmentContent::Icon(icon, _) => {
            let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(theme::ICON_SIZE));
            icons::paint(painter, icon_rect, icon, icon_color);
            None
        }
        SegmentContent::Glyph(glyph, _) => {
            glyph(painter, Rect::from_center_size(rect.center(), Vec2::splat(theme::ICON_SIZE)), icon_color);
            None
        }
        SegmentContent::Text(text) => Some((rect.left() + kind.padding_x(), text)),
        SegmentContent::IconText(icon, text) => {
            let icon_min = pos2(rect.left() + kind.padding_x(), rect.center().y - theme::ICON_SIZE / 2.0);
            let icon_rect = Rect::from_min_size(icon_min, Vec2::splat(theme::ICON_SIZE));
            icons::paint(painter, icon_rect, icon, icon_color);
            Some((icon_rect.right() + SEGMENT_ICON_GAP, text))
        }
    };
    if let Some((left, text)) = text_left {
        let label = painter.text(pos2(left, rect.center().y), Align2::LEFT_CENTER, text, kind.font(), color);
        if segment.unavailable.is_some() {
            let badge_left = pos2(label.right() + SEGMENT_ICON_GAP, rect.center().y);
            super::paint_badge(painter, badge_left, BadgeKind::Soon, tr(super::SOON));
        }
    }
    let tooltip = match (segment.unavailable, segment.content) {
        (Some(reason), _) => reason,
        (None, SegmentContent::Icon(_, name) | SegmentContent::Glyph(_, name)) => name,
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
    let label = tr(tab.label);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, color);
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
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, ui.is_enabled(), is_active, label));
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
