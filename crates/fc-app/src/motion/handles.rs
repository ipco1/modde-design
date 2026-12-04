//! Scale and resize handles of the selected layer in the viewer (MO4.2), the eight of Design's selection box.
//!
//! - **Dragging a handle scales** the layer around its anchor (After Effects' way: the Select tool scales). A corner
//!   stretches both ways and Shift keeps the ratio; an edge stretches one way. The factors become `scale_x` and
//!   `scale_y` keys, or one `scale` key for a proportional corner, at the playhead (MO10.2: scale has no plain
//!   design edit, so it is always a key).
//! - **Ctrl (⌘) + drag resizes** (Figma's handle): the opposite edge stays put, Alt resizes from the centre. On a
//!   layer that isn't animated and sits as designed it is Design's own resize (what is inside follows its
//!   constraints). Otherwise it writes `width` and `height` keys, and `x` and `y` keys that hold the far edge.
//!
//! Both previews run on the posed copy, so the picture follows the pointer before anything is sent.

// ponytail: handles act on a single selected layer; several layers scale through the panel or keys. Which of scale
// or resize is the plain drag is the owner's call: the spec (MO2.1.1) says V scales, Design's handles resize. The
// kit (`MbAyr`, `smUKp`) draws no handles for Motion, so these are Design's squares (white, selection blue).

use super::edit::{self, Change};
use super::{MotionTool, viewer};
use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, StrokeKind, Vec2};
use fc_core::design_tree::spec::NodeRef;
use fc_core::design_tree::transform::ResizeOp;
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, WorldBox};
use fc_core::motion::composition::{KeyValue, MAX_SCALE, Property};
use fc_core::{Command, Id, V2, v2};
use std::collections::HashSet;

/// The handle squares (points).
const HANDLE_SIZE: f32 = 8.0;
/// How near the pointer must be to grab a handle (points).
const HANDLE_REACH: f32 = 8.0;
/// A handle this close to the anchor (world units) can't set a scale: the ratio would blow up.
const MIN_PIVOT_DISTANCE: f32 = 2.0;
/// Smallest factor a drag scales to; a flip needs a value below 0, which keys don't take.
const MIN_FACTOR: f32 = 0.01;
/// The smallest side a resize leaves (world units), as Design's.
const MIN_SIDE: f32 = 1.0;
/// A node whose posed and designed numbers are this close counts as at rest (world units).
const REST_TOLERANCE: f32 = 0.01;

/// One of the eight handles: which side of the box it sits on, `-1` (left, top), `0` or `1` (right, bottom) on each
/// axis, never both 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handle {
    pub x: i8,
    pub y: i8,
}

pub const HANDLES: [Handle; 8] = [
    Handle { x: -1, y: -1 },
    Handle { x: 0, y: -1 },
    Handle { x: 1, y: -1 },
    Handle { x: 1, y: 0 },
    Handle { x: 1, y: 1 },
    Handle { x: 0, y: 1 },
    Handle { x: -1, y: 1 },
    Handle { x: -1, y: 0 },
];

impl Handle {
    pub fn is_corner(self) -> bool {
        self.x != 0 && self.y != 0
    }
}

/// What a handle drag does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Scale,
    Resize,
}

/// A handle drag in progress.
#[derive(Clone, Debug)]
pub struct HandleDrag {
    pub node: Id,
    handle: Handle,
    pub mode: Mode,
    /// Where the pointer was when it started (world).
    start: V2,
    /// The handle's place at the start (world).
    grabbed: V2,
    /// The anchor (scale) or the point that stays put (resize), world.
    pivot: V2,
    /// The layer's turn, which the handle axes follow.
    angle: f32,
    /// The layer's scale at the start, which turns a world distance into a design one.
    scale: f32,
    /// The layer's box in world units at the start.
    box_size: V2,
    /// Posed items the preview changes: the layer, and what is inside it when scaling.
    affected: Vec<usize>,
    /// Scale mode: the factor along the layer's x and y so far, and whether one `scale` key says it.
    factor: V2,
    is_proportional: bool,
    /// Resize mode: how far the handle went along the layer's x and y (world units), and whether the centre stays.
    moved: V2,
    is_from_centre: bool,
}

fn dot(a: V2, b: V2) -> f32 {
    a.x * b.x + a.y * b.y
}

/// The selected layer and its posed transform, when handles apply (one layer, Select tool).
fn target(app: &FrankApp) -> Option<(Id, fc_core::model::Transform)> {
    if app.motion_ui.tool != MotionTool::Select || app.motion_ui.viewer.create_tool != viewer::CreateTool::None {
        return None;
    }
    let selected = edit::selected_nodes(app);
    let [node] = selected.as_slice() else { return None };
    let item = app.motion_ui.posed.doc.item(*node)?;
    Some((*node, item.transform))
}

/// A handle's place in the world: `transform`'s box point, turned and scaled as the layer is.
fn handle_world(transform: &fc_core::model::Transform, handle: Handle) -> V2 {
    let half = transform.size * 0.5;
    transform.local_to_world(v2(f32::from(handle.x) * half.x, f32::from(handle.y) * half.y))
}

/// The handle under `pointer` (screen), if the selection has handles.
pub fn handle_at(app: &FrankApp, rect: Rect, pointer: Pos2) -> Option<Handle> {
    let (_, transform) = target(app)?;
    let cam = app.motion_ui.viewer.cam;
    HANDLES
        .into_iter()
        .map(|handle| (handle, cam.to_screen(rect, handle_world(&transform, handle)).distance(pointer)))
        .filter(|(_, distance)| *distance <= HANDLE_REACH)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(handle, _)| handle)
}

/// Starts dragging `handle` from `press` (world): scaling, or resizing with Ctrl (⌘).
pub fn begin(app: &mut FrankApp, handle: Handle, press: V2, is_resize: bool) -> Option<HandleDrag> {
    let (node, transform) = target(app)?;
    let grabbed = handle_world(&transform, handle);
    let centre = transform.pos;
    let box_size = transform.size * transform.scale;
    let axes = [v2(1.0, 0.0).rotate(transform.rotation), v2(0.0, 1.0).rotate(transform.rotation)];
    let far_edge = centre - axes[0] * (f32::from(handle.x) * box_size.x * 0.5) - axes[1] * (f32::from(handle.y) * box_size.y * 0.5);
    let anchor = app.motion_ui.posed.anchor_of(node).unwrap_or(centre);
    let posed = &app.motion_ui.posed.doc;
    // A resize changes the layer's own box; a scale carries what is inside it.
    let affected_ids: HashSet<Id> = if is_resize { HashSet::from([node]) } else { viewer::inside_frame(posed, node) };
    let affected = posed.items.iter().enumerate().filter(|(_, item)| affected_ids.contains(&item.id)).map(|(index, _)| index);
    Some(HandleDrag {
        node,
        handle,
        mode: if is_resize { Mode::Resize } else { Mode::Scale },
        start: press,
        grabbed,
        pivot: if is_resize { far_edge } else { anchor },
        angle: transform.rotation,
        scale: transform.scale.max(f32::EPSILON),
        box_size,
        affected: affected.collect(),
        factor: v2(1.0, 1.0),
        is_proportional: false,
        moved: V2::ZERO,
        is_from_centre: false,
    })
}

/// The pointer's distance from the pivot along `axis`, over the handle's at the start; 1 where the handle sits on
/// the pivot's line.
fn ratio(drag: &HandleDrag, pointer: V2, axis: V2) -> f32 {
    let before = dot(drag.grabbed - drag.pivot, axis);
    if before.abs() < MIN_PIVOT_DISTANCE {
        return 1.0;
    }
    (dot(pointer - drag.pivot, axis) / before).clamp(MIN_FACTOR, MAX_SCALE)
}

/// Follows the pointer (world); Shift keeps a corner's ratio, Alt resizes from the centre.
pub fn update(drag: &mut HandleDrag, pointer: V2, modifiers: egui::Modifiers) {
    let axes = [v2(1.0, 0.0).rotate(drag.angle), v2(0.0, 1.0).rotate(drag.angle)];
    drag.is_proportional = modifiers.shift && drag.handle.is_corner();
    drag.is_from_centre = modifiers.alt;
    match drag.mode {
        Mode::Scale => {
            let x = if drag.handle.x != 0 { ratio(drag, pointer, axes[0]) } else { 1.0 };
            let y = if drag.handle.y != 0 { ratio(drag, pointer, axes[1]) } else { 1.0 };
            drag.factor = v2(x, y);
            if drag.is_proportional {
                let diagonal = drag.grabbed - drag.pivot;
                let length_squared = dot(diagonal, diagonal);
                if length_squared > MIN_PIVOT_DISTANCE * MIN_PIVOT_DISTANCE {
                    let along = dot(pointer - drag.pivot, diagonal) / length_squared;
                    let along = along.clamp(MIN_FACTOR, MAX_SCALE);
                    drag.factor = v2(along, along);
                }
            }
        }
        Mode::Resize => {
            let moved = pointer - drag.start;
            drag.moved = v2(dot(moved, axes[0]) * f32::from(drag.handle.x.abs()), dot(moved, axes[1]) * f32::from(drag.handle.y.abs()));
        }
    }
}

/// How the box's sides change in a resize: the side length in world units after the drag, per axis.
fn resized_sides(drag: &HandleDrag) -> V2 {
    let share = if drag.is_from_centre { 2.0 } else { 1.0 };
    let side = |length: f32, direction: i8, moved: f32| {
        (length + share * f32::from(direction) * moved).max(MIN_SIDE * drag.scale)
    };
    v2(side(drag.box_size.x, drag.handle.x, drag.moved.x), side(drag.box_size.y, drag.handle.y, drag.moved.y))
}

/// Shows the drag on the posed copy before it becomes keys.
pub fn preview(app: &mut FrankApp, drag: &HandleDrag) {
    match drag.mode {
        Mode::Scale => app.motion_ui.posed.restretch(&drag.affected, drag.pivot, drag.angle, drag.factor),
        Mode::Resize => {
            let sides = resized_sides(drag);
            let factor = v2(sides.x / drag.box_size.x.max(f32::EPSILON), sides.y / drag.box_size.y.max(f32::EPSILON));
            let pivot = if drag.is_from_centre { app.motion_ui.posed.doc.item(drag.node).map_or(drag.pivot, |item| item.transform.pos) } else { drag.pivot };
            app.motion_ui.posed.restretch(&drag.affected, pivot, drag.angle, factor);
        }
    }
}

/// Ends the drag: keys at the playhead, or Design's resize where nothing is animated.
pub fn finish(app: &mut FrankApp, drag: HandleDrag) {
    match drag.mode {
        Mode::Scale => write_scale(app, &drag),
        Mode::Resize => write_resize(app, &drag),
    }
}

fn write_scale(app: &mut FrankApp, drag: &HandleDrag) {
    let Some(composition) = super::composition(app).cloned() else { return };
    let time_ms = app.motion_ui.playhead_ms;
    // A proportional drag (Shift) scales both axes by the same factor.
    let factor_y = if drag.is_proportional { drag.factor.x } else { drag.factor.y };
    let factors = [(Property::ScaleX, drag.factor.x), (Property::ScaleY, factor_y)];
    for (property, factor) in factors.into_iter().filter(|(_, factor)| *factor != 1.0) {
        let KeyValue::Number(now) = edit::current_value(app, &composition, drag.node, property, time_ms) else {
            continue;
        };
        let key = KeyValue::Number((now * factor).clamp(MIN_FACTOR, MAX_SCALE));
        edit::set_value(app, drag.node, property, Change { key, design_step: None });
    }
}

fn write_resize(app: &mut FrankApp, drag: &HandleDrag) {
    if drag.moved == V2::ZERO {
        return;
    }
    let Some(composition) = super::composition(app).cloned() else { return };
    let time_ms = app.motion_ui.playhead_ms;
    let sides = resized_sides(drag);
    let change = v2((sides.x - drag.box_size.x) / drag.scale, (sides.y - drag.box_size.y) / drag.scale);
    let is_still = !app.motion_ui.is_recording
        && [Property::Width, Property::Height, Property::X, Property::Y]
            .iter()
            .all(|property| !edit::is_animated(&composition, drag.node, *property));
    if is_still && is_at_rest(app, drag.node) && drag.angle.abs() < REST_TOLERANCE {
        design_resize(app, drag.node, drag.handle, change, drag.is_from_centre);
        return;
    }
    // The centre moves half of what the dragged edge does, so the far edge holds (nothing with Alt).
    let axes = [v2(1.0, 0.0).rotate(drag.angle), v2(0.0, 1.0).rotate(drag.angle)];
    let half = if drag.is_from_centre { 0.0 } else { 0.5 };
    let shift = axes[0] * (drag.moved.x * half) + axes[1] * (drag.moved.y * half);
    let steps = [(Property::Width, change.x), (Property::Height, change.y), (Property::X, shift.x), (Property::Y, shift.y)];
    for (property, step) in steps {
        if step.abs() < f32::EPSILON {
            continue;
        }
        let KeyValue::Number(now) = edit::current_value(app, &composition, drag.node, property, time_ms) else { continue };
        edit::set_value(app, drag.node, property, Change { key: KeyValue::Number(now + step), design_step: None });
    }
}

/// Whether the layer's posed placement is its design (nothing animated moves it at the playhead).
fn is_at_rest(app: &FrankApp, node: Id) -> bool {
    let (Some(posed), Some(design)) = (app.motion_ui.posed.doc.item(node), app.doc.item(node)) else { return false };
    let (posed, design) = (posed.transform, design.transform);
    (posed.pos - design.pos).length() < REST_TOLERANCE
        && (posed.size - design.size).length() < REST_TOLERANCE
        && (posed.scale - design.scale).abs() < REST_TOLERANCE
        && (posed.rotation - design.rotation).abs() < REST_TOLERANCE
}

/// Design's resize of an unrotated layer by `change` (design units added to its width and height) from `handle`:
/// the far edge holds, or the centre with `is_from_centre`.
fn design_resize(app: &mut FrankApp, node: Id, handle: Handle, change: V2, is_from_centre: bool) {
    let Some(item) = app.doc.item(node) else { return };
    let from = item.transform.aabb();
    let size = from.max - from.min;
    let share = if is_from_centre { 2.0 } else { 1.0 };
    let width = (size.x + share * f32::from(handle.x) * change.x).max(MIN_SIDE);
    let height = (size.y + share * f32::from(handle.y) * change.y).max(MIN_SIDE);
    let left = if is_from_centre { from.min.x - (width - size.x) * 0.5 } else if handle.x < 0 { from.max.x - width } else { from.min.x };
    let top = if is_from_centre { from.min.y - (height - size.y) * 0.5 } else if handle.y < 0 { from.max.y - height } else { from.min.y };
    resize_box(app, node, WorldBox { x: left, y: top, width, height });
}

/// Design's resize of `node` to the world box `to` (what is inside follows its constraints or auto layout).
pub fn resize_box(app: &mut FrankApp, node: Id, to: WorldBox) {
    let Some(item) = app.doc.item(node) else { return };
    let from = item.transform.aabb();
    let from = WorldBox { x: from.min.x, y: from.min.y, width: from.max.x - from.min.x, height: from.max.y - from.min.y };
    let resize = ResizeOp { nodes: vec![NodeRef::Id(node)], from, to };
    let apply = DesignApply { board: app.current, ops: vec![DesignOp::Resize(resize)] };
    let _ = app.dispatch(Command::Design(DesignCommand::Apply(apply)));
}

/// The panel's Width and Height fields at rest (no keys): Design's resize with the top-left corner held.
pub fn design_resize_by(app: &mut FrankApp, node: Id, property: Property, step: f32) -> bool {
    let Some(item) = app.doc.item(node) else { return false };
    let from = item.transform.aabb();
    let size = from.max - from.min;
    let (width, height) = match property {
        Property::Width => ((size.x + step).max(MIN_SIDE), size.y),
        Property::Height => (size.x, (size.y + step).max(MIN_SIDE)),
        _ => return false,
    };
    resize_box(app, node, WorldBox { x: from.min.x, y: from.min.y, width, height });
    true
}

/// Draws the handles of the selected layer (not while another gesture is going on).
pub fn paint(app: &FrankApp, painter: &egui::Painter, rect: Rect) {
    if app.motion_ui.viewer.drag.is_some() {
        return;
    }
    let Some((_, transform)) = target(app) else { return };
    let cam = app.motion_ui.viewer.cam;
    let stroke = Stroke::new(1.5, theme::selection_box());
    for handle in HANDLES {
        let center = cam.to_screen(rect, handle_world(&transform, handle));
        let square = Rect::from_center_size(center, Vec2::splat(HANDLE_SIZE));
        painter.rect(square, 1.0, Color32::WHITE, stroke, StrokeKind::Inside);
    }
}
