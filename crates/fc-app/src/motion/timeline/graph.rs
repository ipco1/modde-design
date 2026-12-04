//! The graph editor (MO12, pen M-04): in place of the time area, the value of properties over time. Each animated
//! number is a curve (a position has one for each axis), coloured by property; its keys are points that move in
//! time and in value, and a selected key shows the bezier handles of the segments next to it to drag.
//!
//! Which curves show (MO12.4): the properties of the selected keys or layers, or every animated one; a legend lists
//! them and a click hides one. The height fits the visible values unless the user framed it (MO12.5): *Fit all*,
//! *Fit selection*, and *Auto height* going back to the automatic fit.
//!
//! The graph's type (MO12.2) is *Value* or *Speed*: the speed view draws how fast each property changes (units per
//! second) and its handles are After Effects' influence (width) and speed (height), `velocity_in` / `velocity_out`.
//! *Reference* (MO12.4.1) draws the other graph dimmed behind the one being edited. A key's handles are joined
//! (editing one side gives the other the same speed) unless Alt-dragged, which breaks them (MO12.1.2).
//!
//! Every gesture is one command on release (`edit/keys.rs`): dragging keys is `keys_move` and `keys_set`, a handle
//! is `keys_interpolation_set`, Reverse is `keys_reverse`. While a drag is on, the curve is drawn from a copy of its
//! track with the change applied, so the model moves once.

use super::graph_curves::{self as curves, CurveId, Scope};
use super::rows;
use crate::app::FrankApp;
use crate::motion::edit::keys::{self, Handle};
use crate::motion::edit::{self, KeyRef};
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, Segment, SegmentContent};
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2};
use fc_core::motion::composition::{Composition, Key, KeyValue, PropertyTrack};
use fc_core::motion::easing::Interpolation;
use fc_core::motion::velocity::{self, HandleMode, SideEdit, Velocity};
use std::collections::HashSet;

/// Points a curve is sampled at across the visible time.
const SAMPLES: usize = 160;
const PADDING: f32 = 16.0;
const TOOLBAR_HEIGHT: f32 = 32.0;
const GRID_LINES: usize = 4;
const KEY_RADIUS: f32 = 4.0;
const HANDLE_SIZE: f32 = 8.0;
const LEGEND_ROW_HEIGHT: f32 = 18.0;
/// A bezier handle a third of the way along its segment is the straight line (the same rule as a path's handles).
const LINEAR_OUT: [f32; 2] = [1.0 / 3.0, 1.0 / 3.0];
const LINEAR_IN: [f32; 2] = [2.0 / 3.0, 2.0 / 3.0];
/// Share of its colour the reference graph's lines keep (MO12.4.1).
const REFERENCE_OPACITY: f32 = 0.35;
/// How far a dragged handle's y may go either way, in units of the segment's change.
const HANDLE_Y_LIMIT: f32 = 3.0;

/// What the graph draws (MO12.2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GraphKind {
    /// The property's value over time.
    #[default]
    Value,
    /// How fast it changes, in units per second.
    Speed,
}

/// The graph editor's view state.
#[derive(Default)]
pub struct GraphState {
    pub scope: Scope,
    /// Value or speed graph (view only: no command).
    pub kind: GraphKind,
    /// Draws the other graph dimmed behind (MO12.4.1; view only).
    pub has_reference: bool,
    /// The speed range the user framed in the speed graph; `None`: it fits the curves in view.
    pub framed_speed: Option<(f32, f32)>,
    /// The Keyframe Velocity dialog (Ctrl+Shift+K), while it is open.
    pub velocity_dialog: Option<crate::motion::velocity_dialog::VelocityDialog>,
    /// Curves the legend hid.
    pub hidden: HashSet<CurveId>,
    /// The value range the user framed; `None`: it fits the visible curves on every frame (auto height).
    pub framed: Option<(f32, f32)>,
    /// Where the plot was last drawn and the values at its bottom and top (the headless tests aim at keys with it).
    pub last_plot: Option<(Rect, f32, f32)>,
    drag: Option<GraphDrag>,
}

/// A drag in progress. The value range stays where it was when the drag began.
#[derive(Clone, Debug)]
enum GraphDrag {
    /// Selected keys move; the keys of `grabbed`'s property change value too.
    Keys { grabbed: KeyRef, delta_ms: f32, delta_value: f32, view: (f32, f32) },
    /// A segment's handle follows the pointer.
    Handle { segment: CurveSegment, side: Handle, handle: [f32; 2], is_broken: bool, view: (f32, f32) },
    /// A key's influence and speed handle in the speed graph; `span_ms` is the length of the segment it reaches into.
    Speed { key: KeyRef, side: Handle, velocity: Velocity, is_broken: bool, span_ms: f32, view: (f32, f32) },
}

/// The segment between two keys of one track, in composition time and value.
#[derive(Clone, Copy, Debug, PartialEq)]
struct CurveSegment {
    curve: CurveId,
    start_ms: f32,
    end_ms: f32,
    start_value: f32,
    end_value: f32,
}

/// What the toolbar asked for.
enum Action {
    FitAll,
    FitSelection,
    AutoHeight,
    Reverse,
    /// The easing menu of the selected keys, opened at this point (the kit's `Graph/Toolbar` easing presets).
    EasingMenu(Pos2),
    /// Keyframe Velocity for the selected keys.
    Velocity,
    CopyCss,
}

pub fn show(app: &mut FrankApp, ui: &mut Ui, rect: Rect, composition: &Composition) {
    ui.painter().rect_filled(rect, 0.0, theme::bg_canvas());
    let toolbar_rect = Rect::from_min_size(rect.min, vec2(rect.width(), TOOLBAR_HEIGHT));
    let action = toolbar(app, ui, toolbar_rect);
    let candidates = curves::candidates(app, composition, app.motion_ui.timeline.graph.scope);
    let shown: Vec<CurveId> =
        candidates.iter().copied().filter(|curve| !app.motion_ui.timeline.graph.hidden.contains(curve)).collect();
    let body = Rect::from_min_max(pos2(rect.left(), toolbar_rect.bottom()), rect.max);
    if candidates.is_empty() {
        let text = "Select a layer with animated numbers, or a key, to see its graph";
        ui.painter().text(body.center(), Align2::CENTER_CENTER, text, theme::regular(theme::UI_SM), theme::text_secondary());
        return;
    }
    apply_action(app, ui, composition, &shown, action);
    let kind = app.motion_ui.timeline.graph.kind;
    let view = view_range(app, composition, &shown, body);
    let plot = Plot::new(body, view);
    app.motion_ui.timeline.graph.last_plot = Some((plot.area, plot.low, plot.high));
    draw_grid(ui, &plot, body);
    let mut events = Vec::new();
    if app.motion_ui.timeline.graph.has_reference {
        draw_reference(app, ui, composition, body, &shown, kind);
    }
    for curve in &shown {
        draw_curve(app, ui, composition, &plot, kind, *curve, &mut events);
    }
    legend(app, ui, body, &candidates);
    handle_events(app, &plot, events);
    // A drag whose widget went away (a curve hidden, the layer deleted) still ends when the button comes up.
    if !ui.input(|input| input.pointer.primary_down()) {
        end_drag(app);
    }
}

fn end_drag(app: &mut FrankApp) {
    match app.motion_ui.timeline.graph.drag {
        Some(GraphDrag::Keys { .. }) => end_key_drag(app),
        Some(GraphDrag::Handle { .. }) => end_handle_drag(app),
        Some(GraphDrag::Speed { .. }) => end_speed_drag(app),
        None => {}
    }
}

/// The graph's mapping between values and screen y, and times and screen x.
struct Plot {
    area: Rect,
    low: f32,
    high: f32,
}

impl Plot {
    fn new(body: Rect, (low, high): (f32, f32)) -> Plot {
        Plot { area: body.shrink(PADDING), low, high }
    }

    fn span(&self) -> f32 {
        (self.high - self.low).max(1e-3)
    }

    fn y_of(&self, value: f32) -> f32 {
        self.area.bottom() - (value - self.low) / self.span() * self.area.height()
    }

    fn value_at(&self, y: f32) -> f32 {
        self.low + (self.area.bottom() - y) / self.area.height().max(1.0) * self.span()
    }

    /// Points of screen y for one unit of value.
    fn px_per_value(&self) -> f32 {
        self.area.height().max(1.0) / self.span()
    }
}

/// The range the graph shows: where a drag began, what the user framed, or what fits the curves in view.
fn view_range(app: &FrankApp, composition: &Composition, shown: &[CurveId], body: Rect) -> (f32, f32) {
    let graph = &app.motion_ui.timeline.graph;
    match &graph.drag {
        Some(GraphDrag::Keys { view, .. } | GraphDrag::Handle { view, .. } | GraphDrag::Speed { view, .. }) => return *view,
        None => {}
    }
    let framed = match graph.kind {
        GraphKind::Value => graph.framed,
        GraphKind::Speed => graph.framed_speed,
    };
    if let Some(framed) = framed {
        return framed;
    }
    let timeline = &app.motion_ui.timeline;
    let from_ms = timeline.time_at(body.left()).max(0.0);
    let to_ms = timeline.time_at(body.right()).min(composition.duration_ms);
    range_of(composition, shown, graph.kind, from_ms, to_ms)
}

/// The range of `kind`'s graph for `curves` between two times.
fn range_of(composition: &Composition, curves: &[CurveId], kind: GraphKind, from_ms: f32, to_ms: f32) -> (f32, f32) {
    match kind {
        GraphKind::Value => curves::value_range(composition, curves, from_ms, to_ms),
        GraphKind::Speed => curves::speed_range(composition, curves, from_ms, to_ms),
    }
}

// ------------------------------------------------------------------ toolbar

// ponytail: the pen's graph editor frame (M-04) has no toolbar and no legend; this strip (which curves, fit all,
// fit selection, auto height, reverse) and the legend at the top right follow the ghost buttons and segmented
// control of the kit and After Effects' graph editor footer. Design them in the pen when the owner reviews.
// ponytail: the kit's `Graph/Toolbar` (graph type, fit, easing presets) wasn't read from the pen in this run:
// Value | Speed, Reference, Easing, Velocity… and Copy CSS are a segmented control and ghost buttons in the same
// strip, and the speed handles are the value handles' squares. Check them against the kit.
fn toolbar(app: &mut FrankApp, ui: &mut Ui, rect: Rect) -> Option<Action> {
    let mut action = None;
    let mut child = ui.new_child(
        egui::UiBuilder::new().max_rect(rect.shrink2(vec2(8.0, 4.0))).layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let scopes = [
        Segment::new(Scope::Selected, SegmentContent::Text("Selected")),
        Segment::new(Scope::Animated, SegmentContent::Text("All animated")),
    ];
    widgets::segmented(&mut child, &mut app.motion_ui.timeline.graph.scope, &scopes);
    let kinds = [
        Segment::new(GraphKind::Value, SegmentContent::Text("Value")),
        Segment::new(GraphKind::Speed, SegmentContent::Text("Speed")),
    ];
    widgets::segmented(&mut child, &mut app.motion_ui.timeline.graph.kind, &kinds);
    let reference = &mut app.motion_ui.timeline.graph.has_reference;
    let reference_kind = if *reference { ButtonKind::Secondary } else { ButtonKind::Ghost };
    let response = widgets::button(&mut child, reference_kind, ButtonSize::Small, None, "Reference")
        .on_hover_text("Draw the other graph (value or speed) dimmed behind this one");
    if response.clicked() {
        *reference = !*reference;
    }
    let easing = widgets::button(&mut child, ButtonKind::Ghost, ButtonSize::Small, None, "Easing")
        .on_hover_text("Easing presets for the selected keys");
    if easing.clicked() {
        action = Some(Action::EasingMenu(easing.rect.left_bottom()));
    }
    let buttons = [
        ("Velocity…", "Type the speed and influence of the selected keys (Ctrl+Shift+K)", Action::Velocity),
        ("Copy CSS", "Copy the selected key's segment as cubic-bezier(…) or steps(…)", Action::CopyCss),
        ("Fit all", "Frame every curve and its keys", Action::FitAll),
        ("Fit selection", "Frame the selected keys", Action::FitSelection),
        ("Auto height", "Fit the height to the curves in view as they change", Action::AutoHeight),
        ("Reverse", "Play the selected keys backwards", Action::Reverse),
    ];
    for (label, tooltip, wanted) in buttons {
        if widgets::button(&mut child, ButtonKind::Ghost, ButtonSize::Small, None, label).on_hover_text(tooltip).clicked() {
            action = Some(wanted);
        }
    }
    action
}

fn apply_action(app: &mut FrankApp, ui: &Ui, composition: &Composition, shown: &[CurveId], action: Option<Action>) {
    let Some(action) = action else { return };
    let kind = app.motion_ui.timeline.graph.kind;
    match action {
        Action::AutoHeight => {
            app.motion_ui.timeline.graph.framed = None;
            app.motion_ui.timeline.graph.framed_speed = None;
        }
        Action::FitAll => {
            let (from_ms, to_ms) = curves::time_span(composition, shown).unwrap_or((0.0, composition.duration_ms));
            frame(app, Some(range_of(composition, shown, kind, from_ms, to_ms)));
            fit_time(app, from_ms, to_ms);
        }
        Action::FitSelection => {
            let keys = app.motion_ui.timeline.selected_keys.clone();
            let first = keys.iter().map(|key| key.time_ms).fold(f32::INFINITY, f32::min);
            let last = keys.iter().map(|key| key.time_ms).fold(f32::NEG_INFINITY, f32::max);
            let range = match kind {
                GraphKind::Value => curves::selection_range(composition, &keys),
                // ponytail: the speed of the selection's span, sampled; a handle's tip may poke out of the frame.
                GraphKind::Speed => {
                    let touched: Vec<CurveId> = shown
                        .iter()
                        .copied()
                        .filter(|curve| keys.iter().any(|key| key.node == curve.node && key.property == curve.property))
                        .collect();
                    (!keys.is_empty()).then(|| curves::speed_range(composition, &touched, first, last))
                }
            };
            let Some(range) = range else { return };
            frame(app, Some(range));
            fit_time(app, first, last);
        }
        Action::EasingMenu(at) => {
            let keys = app.motion_ui.timeline.selected_keys.clone();
            app.motion_ui.timeline.easing_menu = Some((keys, at));
            app.motion_ui.timeline.is_easing_menu_new = true;
        }
        Action::Velocity => {
            let keys = app.motion_ui.timeline.selected_keys.clone();
            crate::motion::velocity_dialog::open(app, &keys);
        }
        Action::CopyCss => {
            let keys = app.motion_ui.timeline.selected_keys.clone();
            keys::copy_css(app, ui.ctx(), &keys);
        }
        Action::Reverse => {
            let keys = app.motion_ui.timeline.selected_keys.clone();
            let reversed = keys::reverse_keys(app, &keys);
            app.motion_ui.timeline.selected_keys = reversed;
        }
    }
}

/// Frames the graph being shown on `range` (`None`: back to the automatic fit).
fn frame(app: &mut FrankApp, range: Option<(f32, f32)>) {
    let graph = &mut app.motion_ui.timeline.graph;
    match graph.kind {
        GraphKind::Value => graph.framed = range,
        GraphKind::Speed => graph.framed_speed = range,
    }
}

/// Scrolls and zooms the time area so `from_ms` to `to_ms` fill it, with room on both sides.
fn fit_time(app: &mut FrankApp, from_ms: f32, to_ms: f32) {
    const MIN_SPAN_MS: f32 = 100.0;
    let timeline = &mut app.motion_ui.timeline;
    let span_ms = (to_ms - from_ms).max(MIN_SPAN_MS);
    let margin_ms = span_ms * 0.1;
    let width = (timeline.area.0.width() - 2.0 * PADDING).max(40.0);
    timeline.px_per_ms = width / (span_ms + 2.0 * margin_ms);
    timeline.scroll_ms = from_ms - margin_ms;
}

// ------------------------------------------------------------------ drawing

fn draw_grid(ui: &Ui, plot: &Plot, body: Rect) {
    let painter = ui.painter().with_clip_rect(body);
    for line in 0..=GRID_LINES {
        let value = plot.low + plot.span() * line as f32 / GRID_LINES as f32;
        let y = plot.y_of(value);
        painter.hline(body.x_range(), y, Stroke::new(1.0, theme::border_subtle()));
        let label = format!("{value:.1}");
        painter.text(pos2(body.left() + 4.0, y - 2.0), Align2::LEFT_BOTTOM, label, theme::regular(theme::UI_XS), theme::text_secondary());
    }
}

/// What a curve's keys and handles asked for this frame.
enum GraphEvent {
    SelectKey { key: KeyRef, is_adding: bool },
    BeginKeyDrag(KeyRef),
    DragKeys { delta: Vec2 },
    EndKeyDrag,
    BeginHandle { segment: CurveSegment, side: Handle, handle: [f32; 2], is_broken: bool },
    DragHandle { pointer: Pos2 },
    EndHandle,
    BeginSpeed { key: KeyRef, side: Handle, velocity: Velocity, is_broken: bool, span_ms: f32 },
    DragSpeed { pointer: Pos2 },
    EndSpeed,
    Menu { key: KeyRef, at: Pos2 },
}

/// The other graph, dimmed and not editable (MO12.4.1): the speed behind the value, or the value behind the speed.
/// It has a height of its own, fitted to the curves in view.
fn draw_reference(app: &FrankApp, ui: &Ui, composition: &Composition, body: Rect, shown: &[CurveId], kind: GraphKind) {
    let timeline = &app.motion_ui.timeline;
    let other = match kind {
        GraphKind::Value => GraphKind::Speed,
        GraphKind::Speed => GraphKind::Value,
    };
    let from_ms = timeline.time_at(body.left()).max(0.0);
    let to_ms = timeline.time_at(body.right()).min(composition.duration_ms);
    let plot = Plot::new(body, range_of(composition, shown, other, from_ms, to_ms));
    let painter = ui.painter().with_clip_rect(plot.area.expand(PADDING));
    for curve in shown {
        let Some(layer) = composition.layer(curve.node) else { continue };
        let Some(track) = layer.track(curve.property) else { continue };
        let points: Vec<Pos2> = (0..=SAMPLES)
            .map(|step| {
                let time_ms = from_ms + (to_ms - from_ms) * step as f32 / SAMPLES as f32;
                pos2(timeline.x_of(time_ms), plot.y_of(graph_value(track, layer.offset_ms, other, time_ms)))
            })
            .collect();
        let color = curves::color(curve.property).gamma_multiply(REFERENCE_OPACITY);
        painter.add(egui::Shape::line(points, Stroke::new(1.0, color)));
    }
}

/// What `kind`'s graph shows for `track` at composition time `time_ms`.
fn graph_value(track: &PropertyTrack, offset_ms: f32, kind: GraphKind, time_ms: f32) -> f32 {
    match kind {
        GraphKind::Value => match track.sample(time_ms - offset_ms) {
            Some(KeyValue::Number(number)) => number,
            _ => 0.0,
        },
        GraphKind::Speed => curves::speed_at(track, time_ms - offset_ms),
    }
}

fn draw_curve(
    app: &FrankApp, ui: &mut Ui, composition: &Composition, plot: &Plot, kind: GraphKind, curve: CurveId,
    events: &mut Vec<GraphEvent>,
) {
    let Some(layer) = composition.layer(curve.node) else { return };
    let Some(track) = layer.track(curve.property) else { return };
    let timeline = &app.motion_ui.timeline;
    let drag = timeline.graph.drag.as_ref();
    let original = track;
    let preview = previewed(track, layer.offset_ms, curve, timeline, drag, composition);
    let track = preview.as_ref().unwrap_or(track);
    let painter = ui.painter().with_clip_rect(plot.area.expand(PADDING));
    let color = curves::color(curve.property);
    let has_selection = timeline.selected_keys.iter().any(|key| key.node == curve.node && key.property == curve.property);
    let start_ms = timeline.time_at(plot.area.left()).max(0.0);
    let end_ms = timeline.time_at(plot.area.right()).min(composition.duration_ms);
    let sample = |time_ms: f32| graph_value(track, layer.offset_ms, kind, time_ms);
    let points: Vec<Pos2> = (0..=SAMPLES)
        .map(|step| {
            let time_ms = start_ms + (end_ms - start_ms) * step as f32 / SAMPLES as f32;
            pos2(timeline.x_of(time_ms), plot.y_of(sample(time_ms)))
        })
        .collect();
    let width = if has_selection { 2.0 } else { 1.5 };
    painter.add(egui::Shape::line(points, Stroke::new(width, color)));
    let by_ms = match drag {
        Some(GraphDrag::Keys { delta_ms, .. }) => edit::whole_frames(composition, *delta_ms),
        _ => 0.0,
    };
    for (index, key) in original.keys.iter().enumerate() {
        let KeyValue::Number(value) = key.value else { continue };
        let key_ref = KeyRef { node: curve.node, property: curve.property, time_ms: key.time_ms + layer.offset_ms };
        // The speed graph puts a key at the speed it passes with, as the preview of a drag leaves it.
        let value = match kind {
            GraphKind::Value => value,
            GraphKind::Speed => curves::speed_at(track, key.time_ms),
        };
        let is_selected = timeline.selected_keys.iter().any(|selected| rows::same_key(selected, &key_ref));
        // A selected key shows where the drag in progress would leave it.
        let (time_ms, value) = match (is_selected, drag) {
            (true, Some(GraphDrag::Keys { grabbed, delta_value, .. })) => {
                let moved = if curve.property == grabbed.property { keys::clamped(curve.property, value + delta_value) } else { value };
                (key_ref.time_ms + by_ms, moved)
            }
            _ => (key_ref.time_ms, value),
        };
        let center = pos2(timeline.x_of(time_ms), plot.y_of(value));
        // A key being dragged stays, so dragging it past the edge of the plot doesn't drop the drag.
        let is_grabbed = is_selected && matches!(drag, Some(GraphDrag::Keys { .. }));
        if !is_grabbed && !plot.area.expand(PADDING).contains(center) {
            continue;
        }
        let fill = if is_selected { color } else { theme::bg_panel() };
        painter.circle(center, KEY_RADIUS, fill, Stroke::new(1.5, color));
        key_interaction(app, ui, key_ref, center, kind == GraphKind::Value, events);
        let is_key_drag = matches!(drag, Some(GraphDrag::Keys { .. }));
        if is_selected && !is_key_drag {
            match kind {
                GraphKind::Value => draw_handles(app, ui, plot, original, layer.offset_ms, curve, index, color, events),
                GraphKind::Speed => draw_speed_handles(app, ui, plot, track, layer.offset_ms, curve, index, color, events),
            }
        }
    }
}

/// `can_drag`: the value graph moves keys; the speed graph only selects them (its y is a speed, not a value).
fn key_interaction(app: &FrankApp, ui: &mut Ui, key: KeyRef, center: Pos2, can_drag: bool, events: &mut Vec<GraphEvent>) {
    let salt = ("graph-key", key.node, key.property, (key.time_ms * 100.0).round() as i64);
    let hit = Rect::from_center_size(center, Vec2::splat(KEY_RADIUS * 3.0));
    let sense = if can_drag { Sense::click_and_drag() } else { Sense::click() };
    let response = ui.interact(hit, ui.scope_id().with(salt), sense);
    let is_adding = ui.input(|input| input.modifiers.shift || input.modifiers.command);
    if response.clicked() {
        events.push(GraphEvent::SelectKey { key, is_adding });
    }
    if response.drag_started() {
        // Grabbing a selected key keeps the selection, so the whole selection moves.
        if !is_selected(app, &key) {
            events.push(GraphEvent::SelectKey { key, is_adding });
        }
        events.push(GraphEvent::BeginKeyDrag(key));
    }
    if response.dragged() {
        events.push(GraphEvent::DragKeys { delta: response.drag_delta() });
    }
    if response.drag_stopped() {
        events.push(GraphEvent::EndKeyDrag);
    }
    if response.secondary_clicked() {
        events.push(GraphEvent::Menu { key, at: center });
    }
}

fn is_selected(app: &FrankApp, key: &KeyRef) -> bool {
    app.motion_ui.timeline.selected_keys.iter().any(|selected| rows::same_key(selected, key))
}

/// The handles of the segments on both sides of the key at `index`: a hold or a spring has none, and a segment
/// between equal values has nothing a handle could shape.
#[expect(clippy::too_many_arguments, reason = "one key's drawing inputs; a struct would only rename them")]
fn draw_handles(
    app: &FrankApp, ui: &mut Ui, plot: &Plot, track: &PropertyTrack, offset_ms: f32, curve: CurveId, index: usize,
    color: Color32, events: &mut Vec<GraphEvent>,
) {
    let timeline = &app.motion_ui.timeline;
    let segments = [(index.checked_sub(1), Handle::In), (Some(index), Handle::Out)];
    for (first, side) in segments {
        let Some(first) = first else { continue };
        let (Some(start), Some(end)) = (track.keys.get(first), track.keys.get(first + 1)) else { continue };
        let (KeyValue::Number(start_value), KeyValue::Number(end_value)) = (start.value, end.value) else { continue };
        let segment = CurveSegment {
            curve,
            start_ms: start.time_ms + offset_ms,
            end_ms: end.time_ms + offset_ms,
            start_value,
            end_value,
        };
        let Some(handle) = handle_of(start, end, side) else { continue };
        let owner = match side {
            Handle::Out => start,
            Handle::In => end,
        };
        if (end_value - start_value).abs() < 1e-4 || segment.end_ms - segment.start_ms < 1e-3 {
            continue;
        }
        let handle = match &timeline.graph.drag {
            Some(GraphDrag::Handle { segment: dragged, side: dragged_side, handle: moved, .. })
                if dragged == &segment && *dragged_side == side =>
            {
                *moved
            }
            _ => handle,
        };
        let (anchor, anchor_value) = match side {
            Handle::Out => (segment.start_ms, start_value),
            Handle::In => (segment.end_ms, end_value),
        };
        let at = pos2(
            timeline.x_of(segment.start_ms + handle[0] * (segment.end_ms - segment.start_ms)),
            plot.y_of(start_value + handle[1] * (end_value - start_value)),
        );
        let from = pos2(timeline.x_of(anchor), plot.y_of(anchor_value));
        let painter = ui.painter();
        painter.line_segment([from, at], Stroke::new(1.0, color));
        painter.rect_filled(Rect::from_center_size(at, Vec2::splat(HANDLE_SIZE)), 1.0, color);
        let salt = ("graph-handle", curve.node, curve.property, (segment.start_ms * 100.0).round() as i64, side == Handle::Out);
        let response = ui.interact(Rect::from_center_size(at, Vec2::splat(HANDLE_SIZE * 2.0)), ui.scope_id().with(salt), Sense::drag());
        if response.drag_started() {
            // Alt breaks the key's handles (MO12.1.2); a key already broken stays broken.
            let is_broken = ui.input(|input| input.modifiers.alt) || owner.is_broken;
            events.push(GraphEvent::BeginHandle { segment, side, handle, is_broken });
        }
        // The latest pointer position, not the one the widget saw a frame ago, so the drag lands where it was let go.
        if let Some(pointer) = ui.input(|input| input.pointer.latest_pos()).filter(|_| response.dragged()) {
            events.push(GraphEvent::DragHandle { pointer });
        }
        if response.drag_stopped() {
            events.push(GraphEvent::EndHandle);
        }
    }
}

/// The influence and speed handles of the key at `index` in the speed graph (MO12.2): each side with a speed has a
/// handle as far from the key as its influence reaches into the segment and as high as its speed.
#[expect(clippy::too_many_arguments, reason = "one key's drawing inputs; a struct would only rename them")]
fn draw_speed_handles(
    app: &FrankApp, ui: &mut Ui, plot: &Plot, track: &PropertyTrack, offset_ms: f32, curve: CurveId, index: usize,
    color: Color32, events: &mut Vec<GraphEvent>,
) {
    let timeline = &app.motion_ui.timeline;
    let Some(key) = track.keys.get(index) else { return };
    let key_ref = KeyRef { node: curve.node, property: curve.property, time_ms: key.time_ms + offset_ms };
    let this = pos2(timeline.x_of(key_ref.time_ms), plot.y_of(curves::speed_at(track, key.time_ms)));
    let sides = [
        (Handle::In, index.checked_sub(1).and_then(|before| velocity::Span::after(&track.keys, before)), -1.0),
        (Handle::Out, velocity::Span::after(&track.keys, index), 1.0),
    ];
    for (side, span, direction) in sides {
        let Some(span) = span else { continue };
        let known = match side {
            Handle::In => velocity::in_velocity(key.ease_in, span),
            Handle::Out => velocity::out_velocity(key.ease_out, span),
        };
        let Some(known) = known else { continue };
        let span_ms = span.seconds * 1_000.0;
        let velocity = match &timeline.graph.drag {
            Some(GraphDrag::Speed { key: dragged, side: dragged_side, velocity, .. })
                if rows::same_key(dragged, &key_ref) && *dragged_side == side =>
            {
                *velocity
            }
            _ => known,
        };
        let at = pos2(timeline.x_of(key_ref.time_ms + direction * velocity.influence / 100.0 * span_ms), plot.y_of(velocity.speed));
        let painter = ui.painter();
        painter.line_segment([this, at], Stroke::new(1.0, color));
        painter.rect_filled(Rect::from_center_size(at, Vec2::splat(HANDLE_SIZE)), 1.0, color);
        let salt = ("graph-speed", curve.node, curve.property, (key_ref.time_ms * 100.0).round() as i64, side == Handle::Out);
        let response = ui.interact(Rect::from_center_size(at, Vec2::splat(HANDLE_SIZE * 2.0)), ui.scope_id().with(salt), Sense::drag());
        if response.drag_started() {
            let is_broken = ui.input(|input| input.modifiers.alt) || key.is_broken;
            events.push(GraphEvent::BeginSpeed { key: key_ref, side, velocity: known, is_broken, span_ms });
        }
        // The latest pointer position, not the one the widget saw a frame ago, so the drag lands where it was let go.
        if let Some(pointer) = ui.input(|input| input.pointer.latest_pos()).filter(|_| response.dragged()) {
            events.push(GraphEvent::DragSpeed { pointer });
        }
        if response.drag_stopped() {
            events.push(GraphEvent::EndSpeed);
        }
    }
}

/// A segment's handle on one side, in the segment's unit square; `None` for a hold or a spring.
fn handle_of(start: &Key, end: &Key, side: Handle) -> Option<[f32; 2]> {
    let (interpolation, straight) = match side {
        Handle::Out => (start.ease_out, LINEAR_OUT),
        Handle::In => (end.ease_in, LINEAR_IN),
    };
    let is_stepped = |side: Interpolation| matches!(side, Interpolation::Hold | Interpolation::Spring(_) | Interpolation::Steps(_));
    if is_stepped(start.ease_out) || is_stepped(end.ease_in) {
        return None;
    }
    match interpolation {
        Interpolation::Bezier(handle) => Some(handle),
        Interpolation::Linear => Some(straight),
        Interpolation::Hold | Interpolation::Spring(_) | Interpolation::Steps(_) => None,
    }
}

/// The curve's track as the drag in progress would leave it, or `None` when this curve isn't affected.
fn previewed(
    track: &PropertyTrack, offset_ms: f32, curve: CurveId, timeline: &super::TimelineState, drag: Option<&GraphDrag>,
    composition: &Composition,
) -> Option<PropertyTrack> {
    match drag? {
        GraphDrag::Keys { grabbed, delta_ms, delta_value, .. } => {
            let by_ms = edit::whole_frames(composition, *delta_ms);
            let is_moved = |key: &Key| {
                let reference = KeyRef { node: curve.node, property: curve.property, time_ms: key.time_ms + offset_ms };
                timeline.selected_keys.iter().any(|selected| rows::same_key(selected, &reference))
            };
            if !track.keys.iter().any(is_moved) {
                return None;
            }
            let mut moved = PropertyTrack { property: track.property, keys: Vec::new() };
            let (still, going): (Vec<&Key>, Vec<&Key>) = track.keys.iter().partition(|key| !is_moved(key));
            for key in still {
                moved.insert(key.clone());
            }
            for key in going {
                let value = match key.value {
                    KeyValue::Number(number) if curve.property == grabbed.property => {
                        KeyValue::Number(keys::clamped(curve.property, number + delta_value))
                    }
                    other => other,
                };
                moved.insert(Key { time_ms: key.time_ms + by_ms, value, ..key.clone() });
            }
            Some(moved)
        }
        GraphDrag::Handle { segment, side, handle, is_broken, .. } => {
            if segment.curve != curve {
                return None;
            }
            let mut changed = track.clone();
            let first = changed.key_at(segment.start_ms - offset_ms)?;
            let side_value = Interpolation::Bezier(*handle);
            let owner = match side {
                Handle::Out => first,
                Handle::In => first + 1,
            };
            match side {
                Handle::Out => changed.keys.get_mut(first)?.ease_out = side_value,
                Handle::In => changed.keys.get_mut(first + 1)?.ease_in = side_value,
            }
            // A joined key's other side follows while the handle is dragged, as it will when it lands.
            let edit = SideEdit {
                velocity_in: None,
                velocity_out: None,
                handles: Some(handle_mode(*is_broken)),
                set_in: *side == Handle::In,
                set_out: *side == Handle::Out,
            };
            velocity::apply_to_key(&mut changed, owner, &edit).ok()?;
            Some(changed)
        }
        GraphDrag::Speed { key, side, velocity, is_broken, .. } => {
            if key.node != curve.node || key.property != curve.property {
                return None;
            }
            let mut changed = track.clone();
            let index = changed.key_at(key.time_ms - offset_ms)?;
            let edit = SideEdit {
                velocity_in: (*side == Handle::In).then_some(*velocity),
                velocity_out: (*side == Handle::Out).then_some(*velocity),
                handles: Some(handle_mode(*is_broken)),
                set_in: false,
                set_out: false,
            };
            velocity::apply_to_key(&mut changed, index, &edit).ok()?;
            Some(changed)
        }
    }
}

fn handle_mode(is_broken: bool) -> HandleMode {
    if is_broken { HandleMode::Broken } else { HandleMode::Joined }
}

/// The legend: a coloured line and the layer's name and property for each curve on offer; a click hides or shows it.
fn legend(app: &mut FrankApp, ui: &mut Ui, body: Rect, candidates: &[CurveId]) {
    let mut toggled = None;
    for (row, curve) in candidates.iter().enumerate() {
        let name = app.doc.item(curve.node).map(|item| item.name.as_str()).unwrap_or_default();
        let label = format!("{name} · {}", rows::label_of(curve.property));
        let is_hidden = app.motion_ui.timeline.graph.hidden.contains(curve);
        let y = body.top() + 8.0 + row as f32 * LEGEND_ROW_HEIGHT;
        let galley = ui.painter().layout_no_wrap(label, theme::regular(theme::UI_XS), if is_hidden { theme::text_tertiary() } else { theme::text_primary() });
        let row_rect = Rect::from_min_size(pos2(body.right() - galley.size().x - 32.0, y), vec2(galley.size().x + 24.0, LEGEND_ROW_HEIGHT));
        let response = ui.interact(row_rect, ui.scope_id().with(("graph-legend", curve.node, curve.property)), Sense::click());
        let color = if is_hidden { theme::icon_disabled() } else { curves::color(curve.property) };
        ui.painter().hline(row_rect.left()..=row_rect.left() + 16.0, row_rect.center().y, Stroke::new(2.0, color));
        ui.painter().galley(pos2(row_rect.left() + 22.0, row_rect.center().y - galley.size().y * 0.5), galley, theme::text_primary());
        if response.on_hover_text("Show or hide this curve").clicked() {
            toggled = Some(*curve);
        }
    }
    if let Some(curve) = toggled {
        let hidden = &mut app.motion_ui.timeline.graph.hidden;
        if !hidden.remove(&curve) {
            hidden.insert(curve);
        }
    }
}

// ------------------------------------------------------------------ events

fn handle_events(app: &mut FrankApp, plot: &Plot, events: Vec<GraphEvent>) {
    for event in events {
        match event {
            GraphEvent::SelectKey { key, is_adding } => select_key(app, key, is_adding),
            GraphEvent::BeginKeyDrag(grabbed) => {
                let view = (plot.low, plot.high);
                app.motion_ui.timeline.graph.drag = Some(GraphDrag::Keys { grabbed, delta_ms: 0.0, delta_value: 0.0, view });
            }
            GraphEvent::DragKeys { delta } => {
                let px_per_ms = app.motion_ui.timeline.px_per_ms.max(f32::EPSILON);
                if let Some(GraphDrag::Keys { delta_ms, delta_value, .. }) = &mut app.motion_ui.timeline.graph.drag {
                    *delta_ms += delta.x / px_per_ms;
                    *delta_value -= delta.y / plot.px_per_value();
                }
            }
            GraphEvent::EndKeyDrag => end_key_drag(app),
            GraphEvent::BeginHandle { segment, side, handle, is_broken } => {
                let view = (plot.low, plot.high);
                app.motion_ui.timeline.graph.drag = Some(GraphDrag::Handle { segment, side, handle, is_broken, view });
            }
            GraphEvent::DragHandle { pointer } => drag_handle(app, plot, pointer),
            GraphEvent::EndHandle => end_handle_drag(app),
            GraphEvent::BeginSpeed { key, side, velocity, is_broken, span_ms } => {
                let view = (plot.low, plot.high);
                app.motion_ui.timeline.graph.drag = Some(GraphDrag::Speed { key, side, velocity, is_broken, span_ms, view });
            }
            GraphEvent::DragSpeed { pointer } => drag_speed(app, plot, pointer),
            GraphEvent::EndSpeed => end_speed_drag(app),
            GraphEvent::Menu { key, at } => {
                app.motion_ui.timeline.selected_keys = vec![key];
                app.motion_ui.timeline.easing_menu = Some((vec![key], at));
                app.motion_ui.timeline.is_easing_menu_new = true;
            }
        }
    }
}

fn select_key(app: &mut FrankApp, key: KeyRef, is_adding: bool) {
    let selected = &mut app.motion_ui.timeline.selected_keys;
    let position = selected.iter().position(|other| rows::same_key(other, &key));
    match (is_adding, position) {
        (true, Some(position)) => {
            selected.remove(position);
        }
        (true, None) => selected.push(key),
        (false, Some(_)) => {}
        (false, None) => *selected = vec![key],
    }
    if !app.sel.items.contains(&key.node) {
        app.sel.set(key.node);
    }
}

fn end_key_drag(app: &mut FrankApp) {
    let Some(GraphDrag::Keys { grabbed, delta_ms, delta_value, .. }) = app.motion_ui.timeline.graph.drag.take() else {
        return;
    };
    let selected = app.motion_ui.timeline.selected_keys.clone();
    let moved = keys::drag_keys(app, &selected, grabbed.property, delta_ms, delta_value);
    app.motion_ui.timeline.selected_keys = moved;
}

/// The pointer's place in the segment's unit square: time across, value up.
fn drag_handle(app: &mut FrankApp, plot: &Plot, pointer: Pos2) {
    let timeline = &app.motion_ui.timeline;
    let Some(GraphDrag::Handle { segment, .. }) = &timeline.graph.drag else { return };
    let across = (timeline.time_at(pointer.x) - segment.start_ms) / (segment.end_ms - segment.start_ms);
    let up = (plot.value_at(pointer.y) - segment.start_value) / (segment.end_value - segment.start_value);
    let moved = [across.clamp(0.0, 1.0), up.clamp(-HANDLE_Y_LIMIT, HANDLE_Y_LIMIT)];
    if let Some(GraphDrag::Handle { handle, .. }) = &mut app.motion_ui.timeline.graph.drag {
        *handle = moved;
    }
}

fn end_handle_drag(app: &mut FrankApp) {
    let Some(GraphDrag::Handle { segment, side, handle, is_broken, .. }) = app.motion_ui.timeline.graph.drag.take() else {
        return;
    };
    let CurveSegment { curve, start_ms, end_ms, .. } = segment;
    keys::set_handle(app, (curve.node, curve.property, start_ms, end_ms), side, handle, handle_mode(is_broken));
}

/// The pointer's place in the speed graph: how far along the segment (the influence) and how high (the speed).
fn drag_speed(app: &mut FrankApp, plot: &Plot, pointer: Pos2) {
    let timeline = &app.motion_ui.timeline;
    let Some(GraphDrag::Speed { key, side, span_ms, .. }) = &timeline.graph.drag else { return };
    let reach_ms = match side {
        Handle::Out => timeline.time_at(pointer.x) - key.time_ms,
        Handle::In => key.time_ms - timeline.time_at(pointer.x),
    };
    let influence = (reach_ms / span_ms.max(1e-3) * 100.0).clamp(velocity::MIN_INFLUENCE, 100.0);
    let moved = Velocity { speed: plot.value_at(pointer.y), influence };
    if let Some(GraphDrag::Speed { velocity, .. }) = &mut app.motion_ui.timeline.graph.drag {
        *velocity = moved;
    }
}

fn end_speed_drag(app: &mut FrankApp) {
    let Some(GraphDrag::Speed { key, side, velocity, is_broken, .. }) = app.motion_ui.timeline.graph.drag.take() else {
        return;
    };
    let (velocity_in, velocity_out) = match side {
        Handle::In => (Some(velocity), None),
        Handle::Out => (None, Some(velocity)),
    };
    keys::set_velocity(app, &[key], velocity_in, velocity_out, Some(handle_mode(is_broken)));
}
