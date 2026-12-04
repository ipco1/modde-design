//! The bottom panel, After Effects style (MO7, pen M-02 to M-06): open composition tabs and the Render queue tab
//! across the top; under a composition tab, the header (`header.rs`: timecode, layer search, snap, the shy, motion
//! blur and stretch buttons and the column titles over the list; the time navigator and the ruler over the time
//! area), the layer list on the left and the time area on the right, scrolling together row by row (`rows.rs`), or
//! the graph editor in place of the time area (`graph.rs`, Shift+F3); the footer (`footer.rs`) with the frame render
//! time, the switches and modes button and the time zoom.
//!
//! Time maps to x through `TimelineState::{scroll_ms, px_per_ms}` after a lead-in of [`TIME_ORIGIN`] points (the kit's
//! first key and bar start 12 points in, so a key at 0 isn't cut); the first frame a composition shows fits it.

pub mod columns;
pub mod dimensions;
mod footer;
pub mod graph;
pub mod groups;
pub mod header;
pub mod key_glyph;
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
pub const FOOTER_HEIGHT: f32 = 28.0;
/// Where time 0 sits in the time area (points from its left edge): the kit's bars and first keys start 12 points in.
pub const TIME_ORIGIN: f32 = 12.0;
/// Width of the layer list with the default columns shown (points, the kit's 640); the headless tests find the
/// list's left edge with it. The list's real width is `columns::Columns::layout`'s: narrower with columns hidden.
#[cfg(test)]
pub const LIST_WIDTH: f32 = 640.0;
/// How far the time zoom goes in past fitting the composition.
pub const MAX_ZOOM_IN: f32 = 40.0;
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
    /// What the header's search field holds: only the layers whose names hold it (and the layers around them) show.
    pub search: String,
    /// Ctrl+F asked for the search field: the header focuses it on the next frame it draws.
    pub focus_search: bool,
    /// Layers marked shy by their row's switch (view state, MO8.3.1), and whether the header's shy button hides them.
    pub shy: HashSet<Id>,
    pub hides_shy: bool,
    /// The header's stretch button: dragging a bar's end stretches its keys in time, as Alt+drag does (MO8.4.3).
    pub is_stretch_mode: bool,
}

impl TimelineState {
    /// The x of composition time `time_ms` in the time area.
    pub fn x_of(&self, time_ms: f32) -> f32 {
        self.area.0.left() + TIME_ORIGIN + (time_ms - self.scroll_ms) * self.px_per_ms
    }

    /// `time` (a row's time area) cut to the composition's 0..`duration_ms`, `margin` points past each end so a key or
    /// a flag at the very start or end stays whole. Every bar, key and marker of the layer rows paints inside it, so
    /// nothing shows before 0 s or after the end whatever a layer's in point, offset or the zoom is.
    pub fn composition_clip(&self, time: Rect, duration_ms: f32, margin: f32) -> Rect {
        let left = self.x_of(0.0) - margin;
        let right = self.x_of(duration_ms) + margin;
        Rect::from_min_max(pos2(time.left().max(left), time.top()), pos2(time.right().min(right), time.bottom()))
    }

    /// The composition time at `x`.
    pub fn time_at(&self, x: f32) -> f32 {
        self.scroll_ms + (x - self.area.0.left() - TIME_ORIGIN) / self.px_per_ms.max(f32::EPSILON)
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
        let is_provisional = app.motion_ui.provisional_tab == Some(frame);
        let tab = tab_button(ui, &mut x, rect, Icon::FilmSlate, &name, TabLook { is_active, is_provisional }, true);
        if tab.clicked {
            open = Some(frame);
        }
        if tab.closed {
            close = Some(frame);
        }
    }
    let is_queue = app.motion_ui.bottom_tab == BottomTab::RenderQueue;
    let queue_left = x;
    if tab_button(ui, &mut x, rect, Icon::ListBullets, "Render queue", TabLook { is_active: is_queue, is_provisional: false }, false).clicked {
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
    let (icon, name) = if is_maximized { (Icon::ArrowsIn, "Restore the panel") } else { (Icon::ArrowsOut, "Maximize the panel") };
    let tooltip = crate::shortcuts::with_hint(name, "motion.maximize_panel");
    if widgets::icon_button(&mut button_ui, icon, IconButtonSize::Small, false, &tooltip).clicked() {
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

/// How a tab is drawn: the shown one underlined, and a provisional one (a single click in the browser, MO7.1.1) in
/// italics until it is kept.
#[derive(Clone, Copy)]
struct TabLook {
    is_active: bool,
    is_provisional: bool,
}

fn tab_button(ui: &mut Ui, x: &mut f32, row: Rect, icon: Icon, label: &str, look: TabLook, has_close: bool) -> TabClick {
    let TabLook { is_active, is_provisional } = look;
    let font = if is_active { theme::semibold(theme::UI_SM) } else { theme::regular(theme::UI_SM) };
    let galley = if is_provisional {
        let mut job = egui::text::LayoutJob::simple_singleline(label.to_owned(), font, theme::text_primary());
        job.sections[0].format.italics = true;
        ui.painter().layout_job(job)
    } else {
        ui.painter().layout_no_wrap(label.to_owned(), font, theme::text_primary())
    };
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
    let header = Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + header::HEIGHT));
    let footer = Rect::from_min_max(pos2(rect.left(), rect.bottom() - FOOTER_HEIGHT), rect.max);
    let middle = Rect::from_min_max(pos2(rect.left(), header.bottom()), pos2(rect.right(), footer.top()));
    // The time area starts at the ruler, under the navigator: the playhead and the shade start there too.
    let time_area = Rect::from_min_max(pos2(area_left, rect.top() + header::CONTROLS_HEIGHT), pos2(rect.right(), footer.top()));
    let timeline = &mut app.motion_ui.timeline;
    timeline.area = super::LastRect(time_area);
    if timeline.fitted_to != Some(composition.id()) || timeline.px_per_ms <= 0.0 {
        timeline.fitted_to = Some(composition.id());
        fit(timeline, composition.duration_ms);
    }
    let painter = ui.painter();
    painter.vline(area_left, rect.top()..=footer.top(), egui::Stroke::new(1.0, theme::border()));
    painter.hline(rect.x_range(), header.bottom(), egui::Stroke::new(1.0, theme::border()));
    painter.hline(rect.x_range(), footer.top(), egui::Stroke::new(1.0, theme::border()));
    navigate::handle(app, ui, time_area, composition.duration_ms);
    header::show(app, ui, header, &composition);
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
    footer::show(app, ui, footer, composition.duration_ms);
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
