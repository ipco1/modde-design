//! The bottom panel, After Effects style (MO7, pen M-02 to M-06): open composition tabs and the Render queue tab
//! across the top; under a composition tab, the layer list on the left and the time area on the right, scrolling
//! together row by row (`rows.rs`), or the graph editor in place of the time area (`graph.rs`, Shift+F3); the footer
//! with the frame render time and the time zoom.
//!
//! Time maps to x through `TimelineState::{scroll_ms, px_per_ms}`; the first frame a composition shows fits it.

pub mod columns;
pub mod graph;
pub mod groups;
pub mod key_time;
pub mod graph_curves;
pub mod markers;
pub mod navigate;
pub mod reorder;
pub mod rows;
pub mod select;
pub mod snap;
pub mod summary;
pub mod switches;

use super::edit::KeyRef;
use super::{BottomTab, composition};
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, IconButtonSize};
use eframe::egui::{self, Align2, Rect, Sense, Ui, Vec2, pos2, vec2};
use fc_core::Id;
use fc_core::motion::composition::{Composition, Property};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

const TABS_HEIGHT: f32 = 32.0;
const HEADER_HEIGHT: f32 = 32.0;
pub const FOOTER_HEIGHT: f32 = 28.0;
/// Width of the layer list with every column shown (points); the headless tests find the list's left edge with it.
/// The list's real width is `columns::Columns::layout`'s: narrower with columns hidden.
#[cfg(test)]
pub const LIST_WIDTH: f32 = 664.0;
/// How far the time zoom goes in past fitting the composition.
pub const MAX_ZOOM_IN: f32 = 40.0;
/// Two presses of U or S this close are one double press (UU, SS: After Effects' "modified" and "selected").
pub const DOUBLE_PRESS: std::time::Duration = std::time::Duration::from_millis(400);
const ZOOM_SLIDER_WIDTH: f32 = 200.0;
/// The switches/modes toggle's centre in the footer (points from its left edge), after the render time text.
const FOOTER_TOGGLE_X: f32 = 232.0;
const TAB_MAX_WIDTH: f32 = 200.0;
/// How far left of the graph toggle the maximize button sits (points).
const MAXIMIZE_OFFSET: f32 = 28.0;

/// A key that reveals properties and means more when pressed twice quickly: U (then UU) and S (then SS).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevealPress {
    Animated,
    Scale,
}

/// The timeline's view state.
#[derive(Default)]
pub struct TimelineState {
    /// Points per millisecond; 0 until the first frame fits the composition.
    pub px_per_ms: f32,
    /// The composition time at the time area's left edge.
    pub scroll_ms: f32,
    /// The composition the zoom was fitted to.
    fitted_to: Option<Id>,
    /// Layers whose rows are open (their properties and children).
    pub expanded: HashSet<Id>,
    /// Properties shown per layer by P, S, R, T, A and U (After Effects' "reveal"), in place of the animated ones.
    pub revealed: HashMap<Id, Vec<Property>>,
    pub selected_keys: Vec<KeyRef>,
    pub drag: Option<rows::TimeDrag>,
    /// The last pick whip drop the core refused: the layer whose whip it was and why (the properties panel's Layer
    /// section shows it until the next switch change).
    pub whip_refusal: Option<(Id, String)>,
    /// The graph editor replaces the time area (Shift+F3).
    pub shows_graph: bool,
    /// The graph editor's curves, framing and drag (MO12).
    pub graph: graph::GraphState,
    /// Layers shown alone in the viewer (view state, MO8.2).
    pub solo: HashSet<Id>,
    /// The rows, rebuilt when the board, the composition or the open rows change.
    pub rows: rows::RowCache,
    /// The time area's rect last frame, for keys that need it (D brings the playhead into view).
    pub area: super::LastRect,
    /// The easing menu a right-click on a key opened: its keys and where.
    pub easing_menu: Option<(Vec<KeyRef>, egui::Pos2)>,
    /// The menu opened this frame, so the click that opened it doesn't also close it.
    pub is_easing_menu_new: bool,
    /// Markers and the work area: the selected marker, a drag, the open popover.
    pub markers: markers::MarkerUiState,
    /// Which columns the layer list shows (MO8.2.1, MO7.5.2).
    pub columns: columns::Columns,
    /// The layer whose name is being typed in its row (MO8.2), with the text so far.
    pub renaming: Option<(Id, String)>,
    /// What the drag in progress shifts by after the grid and the snap targets: the rows draw it, and it is what
    /// a release sends (`snap.rs`).
    pub shown_delta_ms: f32,
    /// The magnet and the targets of the drag in progress.
    pub snap: snap::SnapState,
    /// Which property groups the user opened or closed, by layer (MO9.2).
    pub groups: groups::GroupChoices,
    /// The layer last clicked, where Shift+click starts a range (MO8.6).
    pub layer_anchor: Option<Id>,
    /// The rectangle of a marquee in progress, for the rows that draw keys inside it (MO10.3).
    pub marquee_rect: Option<Rect>,
    /// The panel fills the window under the toolbar, the viewer reduced (MO7.6, the ` key).
    pub is_maximized: bool,
    /// The pointer was over the panel last frame, so the ` key means this panel (MO7.6).
    pub is_hovered: bool,
    /// The last U or S press, for UU and SS.
    pub last_reveal: Option<(RevealPress, Instant)>,
}

impl TimelineState {
    /// The x of composition time `time_ms` in the time area.
    pub fn x_of(&self, time_ms: f32) -> f32 {
        self.area.0.left() + (time_ms - self.scroll_ms) * self.px_per_ms
    }

    /// The composition time at `x`.
    pub fn time_at(&self, x: f32) -> f32 {
        self.scroll_ms + (x - self.area.0.left()) / self.px_per_ms.max(f32::EPSILON)
    }
}

pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    // The panel keeps the height it was given (or dragged to); the children below paint into it without
    // allocating, so claim it here.
    ui.set_min_height(ui.available_height());
    let rect = ui.max_rect();
    app.motion_ui.timeline.is_hovered = ui.rect_contains_pointer(rect);
    let tabs_rect = Rect::from_min_size(rect.min, vec2(rect.width(), TABS_HEIGHT));
    let mut tabs_ui = ui.new_child(egui::UiBuilder::new().max_rect(tabs_rect));
    tabs(app, &mut tabs_ui);
    ui.painter().hline(rect.x_range(), tabs_rect.bottom(), egui::Stroke::new(1.0, theme::border()));
    markers::popover(app, ui.ctx());
    let body = Rect::from_min_max(pos2(rect.left(), tabs_rect.bottom()), rect.max);
    let mut body_ui = ui.new_child(egui::UiBuilder::new().max_rect(body));
    match app.motion_ui.bottom_tab {
        BottomTab::RenderQueue => super::render::queue_tab(app, &mut body_ui),
        BottomTab::Timeline => timeline_body(app, &mut body_ui),
    }
}

/// Composition tabs, the Render queue tab, and the graph editor toggle on the right.
fn tabs(app: &mut FrankApp, ui: &mut Ui) {
    let rect = ui.max_rect();
    let mut x = rect.left() + 8.0;
    let mut open = None;
    let mut close = None;
    for frame in app.motion_ui.tabs.clone() {
        // Named Frame · Composition (pen `Timeline/CompTab`), so two frames' Hovers never look alike.
        let Some(name) = app.doc.timeline.composition_by_id(frame).map(|composition| tab_label(&app.doc, composition))
        else {
            continue;
        };
        let is_active = app.motion_ui.active == Some(frame) && app.motion_ui.bottom_tab == BottomTab::Timeline;
        let tab = tab_button(ui, &mut x, rect, Icon::FilmSlate, &name, is_active, true);
        if tab.clicked {
            open = Some(frame);
        }
        if tab.closed {
            close = Some(frame);
        }
    }
    let is_queue = app.motion_ui.bottom_tab == BottomTab::RenderQueue;
    let queue_left = x;
    if tab_button(ui, &mut x, rect, Icon::ListBullets, "Render queue", is_queue, false).clicked {
        app.motion_ui.bottom_tab = BottomTab::RenderQueue;
    }
    // A composition dragged from the browser onto the tab is queued (MO23.1).
    let queue_tab = Rect::from_min_max(pos2(queue_left, rect.top()), pos2(x, rect.bottom()));
    super::render::accept_drop(app, ui, queue_tab);
    if let Some(frame) = open {
        app.motion_ui.bottom_tab = BottomTab::Timeline;
        super::open_tab(app, frame);
    }
    if let Some(frame) = close {
        super::close_tab(app, frame);
    }
    maximize_button(app, ui, rect);
    let toggle_rect = Rect::from_center_size(pos2(rect.right() - 20.0, rect.center().y), Vec2::splat(theme::ICON_BUTTON_SIZE));
    let mut toggle_ui = ui.new_child(egui::UiBuilder::new().max_rect(toggle_rect));
    let shows_graph = app.motion_ui.timeline.shows_graph;
    let tooltip = crate::shortcuts::with_hint(if shows_graph { "Layer bars" } else { "Graph editor" }, "motion.graph_editor");
    if widgets::icon_button(&mut toggle_ui, Icon::ChartLine, IconButtonSize::Small, shows_graph, &tooltip).clicked() {
        app.motion_ui.timeline.shows_graph = !shows_graph;
    }
}

// ponytail: the pen kit has no maximize control; an icon button beside the graph toggle stands in.
/// The button left of the graph toggle that makes the panel fill the window and back (MO7.6, the ` key).
fn maximize_button(app: &mut FrankApp, ui: &mut Ui, tabs: Rect) {
    let rect = Rect::from_center_size(pos2(tabs.right() - 20.0 - MAXIMIZE_OFFSET, tabs.center().y), Vec2::splat(theme::ICON_BUTTON_SIZE));
    let mut button_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    let is_maximized = app.motion_ui.timeline.is_maximized;
    let (icon, tooltip) = if is_maximized {
        (Icon::ArrowsIn, "Restore the panel (`)")
    } else {
        (Icon::ArrowsOut, "Maximize the panel (`)")
    };
    if widgets::icon_button(&mut button_ui, icon, IconButtonSize::Small, false, tooltip).clicked() {
        app.motion_ui.timeline.is_maximized = !is_maximized;
    }
}

/// A tab's label: the frame's name and the composition's ("Button · Hover"), or the one name when they are the
/// same (a frame's only composition keeps its name).
fn tab_label(doc: &fc_core::Document, composition: &fc_core::motion::Composition) -> String {
    let frame_name = doc.item(composition.frame).map(|item| item.name.as_str()).unwrap_or_default();
    if frame_name == composition.name || frame_name.is_empty() {
        return composition.name.clone();
    }
    format!("{frame_name} · {}", composition.name)
}

struct TabClick {
    clicked: bool,
    closed: bool,
}

fn tab_button(ui: &mut Ui, x: &mut f32, row: Rect, icon: Icon, label: &str, is_active: bool, has_close: bool) -> TabClick {
    let font = if is_active { theme::semibold(theme::UI_SM) } else { theme::regular(theme::UI_SM) };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, theme::text_primary());
    let close_room = if has_close { 20.0 } else { 0.0 };
    let width = (galley.size().x + 40.0 + close_room).min(TAB_MAX_WIDTH);
    let rect = Rect::from_min_size(pos2(*x, row.top()), vec2(width, row.height()));
    *x += width + 4.0;
    let response = ui.interact(rect, ui.scope_id().with(("motion-tab", label)), Sense::click());
    let painter = ui.painter();
    if response.hovered() && !is_active {
        painter.rect_filled(rect.shrink(2.0), theme::RADIUS_MD, theme::palette().bg_hover);
    }
    let icon_rect = Rect::from_center_size(pos2(rect.left() + 14.0, rect.center().y), Vec2::splat(theme::ICON_SIZE));
    icons::paint(painter, icon_rect, icon, theme::icon_default());
    let color = if is_active { theme::text_primary() } else { theme::text_secondary() };
    let text_rect = Rect::from_min_max(pos2(icon_rect.right() + 6.0, rect.top()), pos2(rect.right() - close_room - 4.0, rect.bottom()));
    painter.with_clip_rect(text_rect).galley(pos2(text_rect.left(), rect.center().y - galley.size().y * 0.5), galley, color);
    if is_active {
        painter.hline(rect.x_range(), rect.bottom() - 1.0, egui::Stroke::new(2.0, theme::accent()));
    }
    let mut closed = false;
    if has_close {
        let close_rect = Rect::from_center_size(pos2(rect.right() - 14.0, rect.center().y), Vec2::splat(16.0));
        let close = ui.interact(close_rect, ui.scope_id().with(("motion-tab-close", label)), Sense::click());
        let close_color = if close.hovered() { theme::icon_default() } else { theme::icon_secondary() };
        icons::paint(ui.painter(), close_rect.shrink(2.0), Icon::X, close_color);
        closed = close.on_hover_text(crate::shortcuts::with_hint("Close the tab", "motion.close_tab")).clicked();
    }
    TabClick { clicked: response.clicked() && !closed, closed }
}

/// The header, the rows (or the graph) and the footer of the shown composition.
fn timeline_body(app: &mut FrankApp, ui: &mut Ui) {
    let rect = ui.max_rect();
    let Some(composition) = composition(app).cloned() else {
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, "Open a composition from the browser", theme::regular(theme::UI_MD), theme::text_secondary());
        return;
    };
    let list_width = app.motion_ui.timeline.columns.layout().width;
    let area_left = rect.left() + list_width;
    let header = Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + HEADER_HEIGHT));
    let footer = Rect::from_min_max(pos2(rect.left(), rect.bottom() - FOOTER_HEIGHT), rect.max);
    let middle = Rect::from_min_max(pos2(rect.left(), header.bottom()), pos2(rect.right(), footer.top()));
    let timeline = &mut app.motion_ui.timeline;
    timeline.area = super::LastRect(Rect::from_min_max(pos2(area_left, header.top()), pos2(rect.right(), footer.top())));
    if timeline.fitted_to != Some(composition.id()) || timeline.px_per_ms <= 0.0 {
        timeline.fitted_to = Some(composition.id());
        fit(timeline, composition.duration_ms);
    }
    let painter = ui.painter();
    painter.vline(area_left, middle.y_range(), egui::Stroke::new(1.0, theme::border()));
    painter.hline(rect.x_range(), header.bottom(), egui::Stroke::new(1.0, theme::border()));
    painter.hline(rect.x_range(), footer.top(), egui::Stroke::new(1.0, theme::border()));
    let time_area = Rect::from_min_max(pos2(area_left, header.top()), pos2(rect.right(), footer.top()));
    navigate::handle(app, ui, time_area, composition.duration_ms);
    rows::header(app, ui, header, &composition);
    if app.motion_ui.timeline.shows_graph {
        let list = Rect::from_min_max(middle.min, pos2(area_left, middle.bottom()));
        let graph_rect = Rect::from_min_max(pos2(area_left, middle.top()), middle.max);
        rows::rows(app, ui, list, &composition, rows::Part::ListOnly);
        graph::show(app, ui, graph_rect, &composition);
    } else {
        rows::rows(app, ui, middle, &composition, rows::Part::Both);
    }
    accept_nest_drop(app, ui, middle, &composition);
    navigate::space_pan(app, ui, Rect::from_min_max(pos2(area_left, middle.top()), middle.max), composition.duration_ms);
    markers::shade_outside_work_area(app, ui, time_area, &composition);
    rows::playhead(app, ui, &composition, time_area);
    footer_bar(app, ui, footer, composition.duration_ms);
}

/// A composition dragged from the browser and released over the layers nests into this one, its bar starting at
/// the frame under the pointer (MO3.6; over the layer list, at the playhead).
pub fn accept_nest_drop(app: &mut FrankApp, ui: &Ui, rows_rect: Rect, composition: &Composition) {
    let ctx = ui.ctx();
    let Some(pointer) = ctx.pointer_hover_pos().filter(|pointer| rows_rect.contains(*pointer)) else { return };
    let is_dragging = egui::DragAndDrop::has_payload_of_type::<super::browser::NestDrag>(ctx);
    if is_dragging {
        ui.painter().rect_stroke(rows_rect, 0.0, egui::Stroke::new(2.0, theme::accent()), egui::StrokeKind::Inside);
    }
    if !ctx.input(|input| input.pointer.any_released()) {
        return;
    }
    let Some(dragged) = egui::DragAndDrop::take_payload::<super::browser::NestDrag>(ctx) else { return };
    let timeline = &app.motion_ui.timeline;
    let start_ms = if pointer.x >= timeline.area.0.left() {
        composition.grid_snap(timeline.time_at(pointer.x))
    } else {
        app.motion_ui.playhead_ms
    };
    super::edit::nest_composition(app, dragged.0, start_ms);
}

/// Shift+;: the whole composition fits the time area.
pub fn fit(timeline: &mut TimelineState, duration_ms: f32) {
    let width = (timeline.area.0.width() - 24.0).max(40.0);
    timeline.px_per_ms = width / duration_ms.max(1.0);
    timeline.scroll_ms = 0.0;
}

/// `=` and `-` zoom the time around the playhead.
pub fn zoom_by(app: &mut FrankApp, factor: f32) {
    let Some(duration_ms) = composition(app).map(|composition| composition.duration_ms) else { return };
    let timeline = &mut app.motion_ui.timeline;
    let anchor_x = timeline.x_of(app.motion_ui.playhead_ms);
    navigate::zoom_around(timeline, duration_ms, factor, anchor_x);
}

/// D: scrolls the time area so the playhead is in view.
pub fn show_playhead(app: &mut FrankApp) {
    let playhead_ms = app.motion_ui.playhead_ms;
    let timeline = &mut app.motion_ui.timeline;
    let visible_ms = timeline.area.0.width() / timeline.px_per_ms.max(f32::EPSILON);
    timeline.scroll_ms = (playhead_ms - visible_ms * 0.5).max(0.0);
}

/// The footer's switches/modes toggle (MO7.5.2, F4): which group of columns the layer list shows.
fn columns_toggle(app: &mut FrankApp, ui: &mut Ui, footer: Rect) {
    let center = pos2(footer.left() + FOOTER_TOGGLE_X, footer.center().y);
    let mut toggle_ui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_center_size(center, Vec2::splat(theme::ICON_BUTTON_SIZE))));
    let view = app.motion_ui.timeline.columns.view;
    let is_filtered = view != columns::ColumnView::All;
    let tooltip = crate::shortcuts::with_hint(&format!("Columns: {}", view.label()), "motion.switches_and_modes");
    if widgets::icon_button(&mut toggle_ui, Icon::Columns, IconButtonSize::Small, is_filtered, &tooltip).clicked() {
        app.motion_ui.timeline.columns.cycle_view();
    }
}

fn footer_bar(app: &mut FrankApp, ui: &mut Ui, rect: Rect, duration_ms: f32) {
    let painter = ui.painter();
    let text = format!("Frame render time: {:.1} ms", app.motion_ui.frame_render_ms);
    painter.text(pos2(rect.left() + 12.0, rect.center().y), Align2::LEFT_CENTER, text, theme::regular(theme::UI_XS), theme::text_secondary());
    columns_toggle(app, ui, rect);
    // The snap controls follow the columns toggle, so neither moves with the render time text's width.
    let snap_left = rect.left() + FOOTER_TOGGLE_X + theme::ICON_BUTTON_SIZE * 0.5 + 8.0;
    snap::footer_controls(app, ui, snap_left, rect);
    let slider_rect = Rect::from_min_max(pos2(rect.right() - ZOOM_SLIDER_WIDTH - 48.0, rect.top()), pos2(rect.right() - 12.0, rect.bottom()));
    let mut slider_ui = ui.new_child(egui::UiBuilder::new().max_rect(slider_rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let timeline = &mut app.motion_ui.timeline;
    let fitted = (timeline.area.0.width() - 24.0).max(40.0) / duration_ms.max(1.0);
    let mut zoom = timeline.px_per_ms / fitted;
    icons::paint(slider_ui.painter(), Rect::from_center_size(pos2(slider_rect.left() + 8.0, rect.center().y), Vec2::splat(14.0)), Icon::MagnifyingGlassMinus, theme::icon_secondary());
    slider_ui.add_space(20.0);
    let slider = egui::Slider::new(&mut zoom, 1.0..=MAX_ZOOM_IN).logarithmic(true).show_value(false);
    let response = slider_ui.add_sized(vec2(ZOOM_SLIDER_WIDTH, 16.0), slider).on_hover_text("Time zoom (= and -, Shift+; fits)");
    if response.changed() {
        timeline.px_per_ms = fitted * zoom;
    }
}
