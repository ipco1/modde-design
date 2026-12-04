//! The header over the layers (kit `BottomPanel/Motion/layers`), two rows of 32 points.
//!
//! Over the layer list: the time code, the layer search, the snap controls and the three buttons of the whole panel
//! (shy, motion blur, stretch); under them the column titles (`Timeline/ColumnHeader`), whose right-click menu shows
//! and hides columns (MO8.2.1). Over the time area: the time navigator (a slim overview of what the zoom shows, drag
//! it to scroll, drag its ends to zoom) and the ruler with the work area and the markers (`rows::paint_ruler`).
//!
//! The three buttons are view state, as the layer's solo: shy hides the layers marked shy from the list (MO8.3.1,
//! it never touches a render), motion blur is the composition's switch (MO18.1, a command), stretch makes a drag on a
//! bar's end stretch its keys in time as Alt+drag does (MO8.4.3).

use super::columns::{Column, Layout};
use super::rows::{self, EYE_COLUMN_X, NUMBER_X};
use super::{TIME_ORIGIN, navigate, snap};
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, IconButtonSize};
use eframe::egui::{self, Align2, CornerRadius, Rect, Sense, Ui, Vec2, pos2, vec2};
use fc_core::motion::composition::Composition;

pub const CONTROLS_HEIGHT: f32 = 32.0;
pub const COLUMNS_HEIGHT: f32 = 32.0;
pub const HEIGHT: f32 = CONTROLS_HEIGHT + COLUMNS_HEIGHT;
/// Where the layer search starts and how wide it is at most (kit: 81 and 200).
const SEARCH_X: f32 = 81.0;
const SEARCH_WIDTH: f32 = 200.0;
const SEARCH_MIN_WIDTH: f32 = 72.0;
/// The three buttons: 24 each, 8 apart, the last one 8 from the list's edge.
const BUTTON: f32 = theme::ICON_BUTTON_SIZE;
const BUTTON_GAP: f32 = 8.0;
/// The snap controls' width: the magnet, a gap and the grid menu (`snap::footer_controls`).
const SNAP_WIDTH: f32 = BUTTON + 8.0 + 96.0;
const NAVIGATOR_TRACK_HEIGHT: f32 = 8.0;
/// How near an end of the navigator's bar a press is to count as grabbing the end.
const NAVIGATOR_HANDLE: f32 = 8.0;
/// The bar is never narrower than this, so a deep zoom still leaves something to grab.
const NAVIGATOR_MIN_BAR: f32 = 16.0;

/// The header: both rows over the list and the time area.
pub fn show(app: &mut FrankApp, ui: &mut Ui, rect: Rect, composition: &Composition) {
    let layout = app.motion_ui.timeline.columns.layout();
    let controls = Rect::from_min_size(rect.min, vec2(rect.width(), CONTROLS_HEIGHT));
    let titles = Rect::from_min_max(pos2(rect.left(), controls.bottom()), rect.max);
    let list_right = rect.left() + layout.width;
    ui.painter().hline(rect.x_range(), controls.bottom(), egui::Stroke::new(1.0, theme::border_subtle()));
    controls_row(app, ui, Rect::from_min_max(controls.min, pos2(list_right, controls.bottom())), composition);
    let list_titles = Rect::from_min_max(titles.min, pos2(list_right, titles.max.y));
    column_titles(app, ui, list_titles, &layout);
    let navigator_row = Rect::from_min_max(pos2(list_right, controls.top()), pos2(rect.right(), controls.bottom()));
    navigator(app, ui, navigator_row, composition.duration_ms);
    rows::paint_ruler(app, ui, Rect::from_min_max(pos2(list_right, titles.top()), rect.max), composition);
}

/// Where button `index` (0 shy, 1 motion blur, 2 stretch) is, for a list whose left edge is `list_left` and whose top
/// row starts at `controls_top` (the headless tests click them).
#[cfg(test)]
pub fn button_center(index: usize, list_left: f32, list_width: f32, controls_top: f32) -> egui::Pos2 {
    let x = buttons_left(list_width) + index as f32 * (BUTTON + BUTTON_GAP) + BUTTON * 0.5;
    pos2(list_left + x, controls_top + CONTROLS_HEIGHT * 0.5)
}

/// The left edge of the first of the three buttons, from the list's left edge.
fn buttons_left(list_width: f32) -> f32 {
    list_width - BUTTON_GAP - 3.0 * BUTTON - 2.0 * BUTTON_GAP
}

fn controls_row(app: &mut FrankApp, ui: &mut Ui, row: Rect, composition: &Composition) {
    let code = super::super::bars::time_label(app.motion_ui.playhead_ms, composition.fps);
    let code = ui.painter().layout_no_wrap(code, theme::mono(theme::UI_MD), theme::accent_text());
    // The kit's search starts at 81; a time code wider than the kit's 65 pushes it right.
    let search_left = row.left() + (8.0 + code.size().x + 8.0).max(SEARCH_X);
    ui.painter().galley(pos2(row.left() + 8.0, row.center().y - code.size().y * 0.5), code, theme::accent_text());
    let buttons_left = row.left() + buttons_left(row.width());
    let snap_left = buttons_left - BUTTON_GAP - SNAP_WIDTH;
    search_field(app, ui, row, search_left, snap_left);
    // ponytail: the kit's list header has no snap controls; the magnet and the grid menu moved here from the footer,
    // which the kit leaves for the render time, the switches button and the zoom.
    snap::footer_controls(app, ui, snap_left, row);
    let small = IconButtonSize::Small;
    let timeline = &mut app.motion_ui.timeline;
    let mut button_at = |index: usize| {
        let left = buttons_left + index as f32 * (BUTTON + BUTTON_GAP);
        ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_center_size(pos2(left + BUTTON * 0.5, row.center().y), Vec2::splat(BUTTON))))
    };
    let shy_tip = "Hide the layers marked shy (the shy switch in a layer's row marks one; renders keep them)";
    if widgets::icon_button(&mut button_at(0), Icon::EyeClosed, small, timeline.hides_shy, shy_tip).clicked() {
        timeline.hides_shy = !timeline.hides_shy;
    }
    let is_blur_on = composition.motion_blur.is_on;
    let blur_tip = if is_blur_on {
        "Motion blur is on for the layers that have it (click to turn off)"
    } else {
        "Motion blur is off for the whole composition (click to turn on)"
    };
    let blur = widgets::icon_button(&mut button_at(1), Icon::Wind, small, is_blur_on, blur_tip);
    let stretch_tip = "Stretch: dragging a layer's end stretches its keys in time instead of trimming (Alt does it too)";
    if widgets::icon_button(&mut button_at(2), Icon::ArrowsOutLineHorizontal, small, timeline.is_stretch_mode, stretch_tip).clicked() {
        timeline.is_stretch_mode = !timeline.is_stretch_mode;
    }
    if blur.clicked() {
        super::super::layer_columns::toggle_composition_blur(app);
    }
}

/// The layer search: only the layers whose names hold the text (and the layers around them) stay in the list.
fn search_field(app: &mut FrankApp, ui: &mut Ui, row: Rect, left: f32, snap_left: f32) {
    let width = (snap_left - 8.0 - left).clamp(SEARCH_MIN_WIDTH, SEARCH_WIDTH);
    let field = Rect::from_min_size(pos2(left, row.center().y - theme::FIELD_HEIGHT * 0.5), vec2(width, theme::FIELD_HEIGHT));
    let mut field_ui = ui.new_child(egui::UiBuilder::new().max_rect(field));
    let response = widgets::Input::search(&mut app.motion_ui.timeline.search)
        .hint("Search")
        .width(width)
        .id_salt("motion-layer-search")
        .show(&mut field_ui);
    if std::mem::take(&mut app.motion_ui.timeline.focus_search) {
        response.request_focus();
    }
}

/// The column titles (kit `Timeline/ColumnHeader`): the three switches' icons, `#`, Source name, then each shown
/// column's title with the kit's 4 points of padding, and the switch columns' icons. A right-click shows the menu
/// that shows or hides columns.
fn column_titles(app: &mut FrankApp, ui: &mut Ui, row: Rect, layout: &Layout) {
    let menu = ui.interact(row, ui.scope_id().with("motion-columns-header"), Sense::click());
    menu.context_menu(|ui| super::columns::menu(ui, &mut app.motion_ui.timeline.columns));
    let painter = ui.painter();
    let icon_size = Vec2::splat(12.0);
    for (x, icon) in EYE_COLUMN_X.into_iter().zip([Icon::Eye, Icon::Headphones, Icon::Lock]) {
        icons::paint(painter, Rect::from_center_size(pos2(row.left() + x, row.center().y), icon_size), icon, theme::icon_secondary());
    }
    let title = |text: &str, x: f32| {
        painter.text(pos2(row.left() + x, row.center().y), Align2::LEFT_CENTER, text, theme::regular(theme::UI_XS), theme::text_secondary());
    };
    title("#", NUMBER_X);
    title("Source name", super::columns::NAME_X);
    for (column, text) in [(Column::Mode, "Mode"), (Column::Track, "T"), (Column::Matte, "Matte"), (Column::Parent, "Parent & Link")] {
        if let Some(x) = layout.x(column) {
            title(text, x + 4.0);
        }
    }
    for (column, icon) in [(Column::Shy, Icon::EyeClosed), (Column::Orient, Icon::Compass), (Column::MotionBlur, Icon::Wind), (Column::Preserve, Icon::Intersect)] {
        if let Some(x) = layout.center(column) {
            icons::paint(painter, Rect::from_center_size(pos2(row.left() + x, row.center().y), icon_size), icon, theme::icon_secondary());
        }
    }
}

/// The time navigator (kit `Time navigator`): a rail over the whole composition and a bar for the part the zoom
/// shows. Dragging the bar scrolls; dragging an end zooms with the other end where it is (After Effects).
fn navigator(app: &mut FrankApp, ui: &mut Ui, row: Rect, duration_ms: f32) {
    let track = Rect::from_min_size(
        pos2(row.left() + 8.0, row.center().y - NAVIGATOR_TRACK_HEIGHT * 0.5),
        vec2((row.width() - 16.0).max(1.0), NAVIGATOR_TRACK_HEIGHT),
    );
    let bar = navigator_bar(&app.motion_ui.timeline, track, duration_ms);
    let radius = CornerRadius::same(theme::RADIUS_SM);
    ui.painter().rect_filled(track, radius, theme::bg_input());
    ui.painter().rect_filled(bar, radius, theme::border_strong());
    let timeline = &mut app.motion_ui.timeline;
    let px_per_ms = timeline.px_per_ms.max(f32::EPSILON);
    let ms_per_track_point = duration_ms / track.width();
    let hit = |rect: Rect| rect.expand2(vec2(0.0, (CONTROLS_HEIGHT - NAVIGATOR_TRACK_HEIGHT) * 0.5));
    let body = ui.interact(hit(bar), ui.scope_id().with("motion-navigator"), Sense::drag());
    if body.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        navigate::scroll_by(timeline, duration_ms, body.drag_delta().x * ms_per_track_point);
    }
    let left_handle = Rect::from_center_size(pos2(bar.left(), bar.center().y), vec2(NAVIGATOR_HANDLE, CONTROLS_HEIGHT));
    let right_handle = Rect::from_center_size(pos2(bar.right(), bar.center().y), vec2(NAVIGATOR_HANDLE, CONTROLS_HEIGHT));
    let visible_ms = (timeline.area.0.width() - 2.0 * TIME_ORIGIN).max(1.0) / px_per_ms;
    for (is_left, handle) in [(true, left_handle), (false, right_handle)] {
        let response = ui.interact(handle, ui.scope_id().with(("motion-navigator-end", is_left)), Sense::drag());
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if !response.dragged() {
            continue;
        }
        // Moving an end by dx changes the span shown by dx: the end that stays is the zoom's anchor.
        let moved_ms = response.drag_delta().x * ms_per_track_point;
        let new_visible_ms = if is_left { visible_ms - moved_ms } else { visible_ms + moved_ms };
        if new_visible_ms < 1.0 {
            continue;
        }
        let anchor_ms = if is_left { timeline.scroll_ms + visible_ms } else { timeline.scroll_ms };
        let anchor_x = timeline.x_of(anchor_ms);
        navigate::zoom_around(timeline, duration_ms, visible_ms / new_visible_ms, anchor_x);
    }
}

/// The navigator's bar inside `track`: where the time on screen sits in the whole composition.
fn navigator_bar(timeline: &super::TimelineState, track: Rect, duration_ms: f32) -> Rect {
    let visible_ms = (timeline.area.0.width() - 2.0 * TIME_ORIGIN).max(1.0) / timeline.px_per_ms.max(f32::EPSILON);
    let start = (timeline.scroll_ms / duration_ms.max(1.0)).clamp(0.0, 1.0);
    let end = ((timeline.scroll_ms + visible_ms) / duration_ms.max(1.0)).clamp(start, 1.0);
    let left = track.left() + start * track.width();
    let right = (track.left() + end * track.width()).max(left + NAVIGATOR_MIN_BAR).min(track.right());
    Rect::from_min_max(pos2((right - NAVIGATOR_MIN_BAR).min(left), track.top()), pos2(right, track.bottom()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::tests::Harness;
    use crate::motion::timeline::rows::{ROW_HEIGHT, Row};
    use crate::motion::timeline::TimelineState;
    use eframe::egui::{Modifiers, PointerButton, Pos2};
    use fc_core::Id;

    fn timeline(width: f32, px_per_ms: f32, scroll_ms: f32) -> TimelineState {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 100.0));
        TimelineState { area: crate::motion::LastRect(area), px_per_ms, scroll_ms, ..Default::default() }
    }

    #[test]
    fn the_navigator_bar_fills_the_rail_when_the_whole_composition_shows() {
        // 1000 ms fitted in 400 points with the lead-in on both sides: 376 points hold it.
        let timeline = timeline(400.0, 0.376, 0.0);
        let track = Rect::from_min_size(pos2(10.0, 0.0), vec2(300.0, 8.0));
        let bar = navigator_bar(&timeline, track, 1_000.0);
        assert_eq!((bar.left(), bar.right()), (10.0, 310.0));
    }

    #[test]
    fn the_navigator_bar_shows_where_a_zoomed_view_is() {
        // Zoomed in four times, a quarter of 1000 ms shows, starting at 500 ms.
        let timeline = timeline(400.0, 1.504, 500.0);
        let track = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 8.0));
        let bar = navigator_bar(&timeline, track, 1_000.0);
        assert!((bar.left() - 200.0).abs() < 0.5, "starts half way: {}", bar.left());
        assert!((bar.width() - 100.0).abs() < 0.5, "a quarter wide: {}", bar.width());
    }

    #[test]
    fn a_deep_zoom_still_leaves_a_bar_to_grab() {
        let timeline = timeline(400.0, 400.0, 100.0);
        let track = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 8.0));
        assert!(navigator_bar(&timeline, track, 1_000.0).width() >= NAVIGATOR_MIN_BAR);
    }

    fn ready(name: &str) -> Harness {
        let mut harness = Harness::new(name);
        harness.frame(vec![]);
        harness.frame(vec![]);
        harness
    }

    /// The layers the list shows, front first, with the numbers they carry.
    fn listed(harness: &mut Harness) -> Vec<(Id, usize)> {
        let composition = harness.composition().clone();
        let rows = rows::current_rows(&mut harness.app, &composition);
        rows.iter().filter_map(|row| match row {
            Row::Layer { node, number, .. } => Some((*node, *number)),
            _ => None,
        }).collect()
    }

    fn click(harness: &mut Harness, at: Pos2) {
        let button = |pressed| egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        harness.frame(vec![egui::Event::PointerMoved(at)]);
        harness.frame(vec![button(true)]);
        harness.frame(vec![button(false)]);
        harness.frame(vec![]);
    }

    /// Where the header's button `index` and the list's left edge are on screen.
    fn button_at(harness: &Harness, index: usize) -> Pos2 {
        let timeline = &harness.app.motion_ui.timeline;
        let width = timeline.columns.layout().width;
        button_center(index, timeline.area.0.left() - width, width, timeline.area.0.top() - CONTROLS_HEIGHT)
    }

    #[test]
    fn the_shy_button_takes_the_shy_layers_out_of_the_list_and_the_numbers_stay() {
        let mut harness = ready("shy-button");
        let (button, title, badge) = (harness.id("button"), harness.id("title"), harness.id("badge"));
        assert_eq!(listed(&mut harness), [(button, 1), (title, 2), (badge, 3)]);
        harness.app.motion_ui.timeline.shy.insert(button);
        harness.frame(vec![]);
        assert_eq!(listed(&mut harness).len(), 3, "a shy layer stays while the button is off");
        let at = button_at(&harness, 0);
        click(&mut harness, at);
        assert!(harness.app.motion_ui.timeline.hides_shy);
        assert_eq!(listed(&mut harness), [(title, 2), (badge, 3)], "the layer leaves, the others keep their numbers");
        click(&mut harness, at);
        assert_eq!(listed(&mut harness).len(), 3);
    }

    #[test]
    fn the_layer_search_keeps_the_layers_whose_names_hold_the_text() {
        let mut harness = ready("layer-search");
        let (title, badge) = (harness.id("title"), harness.id("badge"));
        harness.app.motion_ui.timeline.search = "tit".to_owned();
        harness.frame(vec![]);
        assert_eq!(listed(&mut harness), [(title, 2)]);
        harness.app.motion_ui.timeline.search = "BADGE".to_owned();
        harness.frame(vec![]);
        assert_eq!(listed(&mut harness), [(badge, 3)], "without regard to case");
        harness.app.motion_ui.timeline.search.clear();
        harness.frame(vec![]);
        assert_eq!(listed(&mut harness).len(), 3);
    }

    #[test]
    fn the_stretch_button_turns_a_bars_end_drag_into_a_stretch() {
        let mut harness = ready("stretch-button");
        let at = button_at(&harness, 2);
        click(&mut harness, at);
        assert!(harness.app.motion_ui.timeline.is_stretch_mode);
        click(&mut harness, at);
        assert!(!harness.app.motion_ui.timeline.is_stretch_mode);
    }

    #[test]
    fn the_t_box_mattes_the_layer_with_the_one_above_it_and_a_second_click_clears_it() {
        let mut harness = ready("t-box");
        let (title, badge) = (harness.id("title"), harness.id("badge"));
        let timeline = &harness.app.motion_ui.timeline;
        let layout = timeline.columns.layout();
        let index = listed(&mut harness).iter().position(|(node, _)| *node == badge).unwrap();
        let area = harness.app.motion_ui.timeline.area.0;
        let x = area.left() - layout.width + layout.center(crate::motion::timeline::columns::Column::Track).unwrap();
        let y = area.top() + 32.0 + (index as f32 + 0.5) * ROW_HEIGHT;
        click(&mut harness, pos2(x, y));
        let matte = harness.composition().layer(badge).and_then(|layer| layer.matte).expect("the box turned the matte on");
        assert_eq!(matte.source, title, "the layer listed above the badge is its matte");
        click(&mut harness, pos2(x, y));
        assert_eq!(harness.composition().layer(badge).and_then(|layer| layer.matte), None);
    }
}
