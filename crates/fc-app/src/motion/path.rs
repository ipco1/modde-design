//! The selected layers' motion paths in the viewer (MO4.6, MO14.1, MO14.2).
//!
//! The path the position takes over the composition is drawn as dots at even steps of time (closer together where
//! the layer goes slower, so the easing shows, as in Figma Motion). Each **path point** (an instant where the layer
//! has both an `x` and a `y` key) gets a box and its two handles, the pen tool's way: dragging a handle bends the
//! path, previewed live and sent as `motion_path_set` on release (`edit::set_path_handle`); double-clicking a
//! point makes it a corner again (`edit::straighten_path_point`). Only the path's shape changes; the keys' times
//! and easing stay.

use super::edit::{self, PathSide};
use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, Pos2, Rect, Stroke, StrokeKind, Vec2};
use fc_core::motion::composition::{Composition, Key, KeyValue, Property, PropertyTrack, TimeLayer};
use fc_core::{Id, V2, v2};

/// Dots drawn along a path over the whole composition.
const PATH_SAMPLES: usize = 60;
/// Radius of a path dot, half the side of a point's box and radius of a handle's knob (points).
const PATH_DOT_RADIUS: f32 = 2.0;
const POINT_HALF: f32 = 3.5;
const HANDLE_RADIUS: f32 = 3.5;
/// How close the pointer must be to a handle or a point to grab it (points).
const GRAB_RADIUS: f32 = 7.0;

/// A handle being dragged: the point's layer and instant, the side, the handle when the drag began (pixels from
/// the point) and how far the pointer went (world units).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathDrag {
    pub node: Id,
    pub time_ms: f32,
    pub side: PathSide,
    pub start: V2,
    pub delta: V2,
}

impl PathDrag {
    /// The handle the drag makes, `[dx, dy]` pixels from the point.
    pub fn handle(&self) -> [f32; 2] {
        let handle = self.start + self.delta;
        [handle.x, handle.y]
    }
}

/// A point of a layer's path: where it is (world) and its handles (world offsets from it; `None` without a
/// neighbouring point on that side).
#[derive(Clone, Copy, Debug)]
struct PathPoint {
    time_ms: f32,
    world: V2,
    handle_in: Option<V2>,
    handle_out: Option<V2>,
}

/// The selected layers' paths, points and handles; a handle drag in progress shows its bend already.
pub fn paint(app: &FrankApp, painter: &egui::Painter, rect: Rect, drag: Option<&PathDrag>) {
    let Some(composition) = super::composition(app) else { return };
    let previewed = drag.map(|drag| with_handle(composition, drag));
    let composition = previewed.as_ref().unwrap_or(composition);
    let cam = app.motion_ui.viewer.cam;
    let accent = theme::accent();
    let line = Stroke::new(1.0, accent);
    for id in &app.sel.items {
        let Some(layer) = composition.layer(*id) else { continue };
        let has_position = layer.track(Property::X).is_some() || layer.track(Property::Y).is_some();
        let Some(item) = app.doc.item(*id).filter(|_| has_position) else { continue };
        let base = item.transform.pos;
        for step in 0..=PATH_SAMPLES {
            let time_ms = composition.duration_ms * step as f32 / PATH_SAMPLES as f32;
            let world = base + offset_at(layer, time_ms);
            painter.circle_filled(cam.to_screen(rect, world), PATH_DOT_RADIUS, accent.gamma_multiply(0.6));
        }
        for point in points(layer, base) {
            let at = cam.to_screen(rect, point.world);
            for handle in [point.handle_in, point.handle_out].into_iter().flatten() {
                let knob = cam.to_screen(rect, point.world + handle);
                painter.line_segment([at, knob], line);
                painter.circle(knob, HANDLE_RADIUS, theme::bg_panel(), line);
            }
            let square = Rect::from_center_size(at, Vec2::splat(POINT_HALF * 2.0));
            painter.rect(square, 0.0, theme::bg_panel(), Stroke::new(1.5, accent), StrokeKind::Middle);
        }
    }
}

/// The handle under `pointer` (screen) of a selected layer's path, as a drag that starts there.
pub fn handle_at(app: &FrankApp, rect: Rect, pointer: Pos2) -> Option<PathDrag> {
    // Hidden paths (Ctrl+Shift+H) can't be grabbed.
    if !app.motion_ui.viewer.aids.show_paths {
        return None;
    }
    let composition = super::composition(app)?;
    let cam = app.motion_ui.viewer.cam;
    for id in &app.sel.items {
        let (Some(layer), Some(item)) = (composition.layer(*id), app.doc.item(*id)) else { continue };
        for point in points(layer, item.transform.pos) {
            let sides = [(PathSide::In, point.handle_in), (PathSide::Out, point.handle_out)];
            for (side, handle) in sides {
                let Some(handle) = handle else { continue };
                let knob = cam.to_screen(rect, point.world + handle);
                if knob.distance(pointer) <= GRAB_RADIUS {
                    let drag = PathDrag { node: *id, time_ms: point.time_ms, side, start: handle, delta: V2::ZERO };
                    return Some(drag);
                }
            }
        }
    }
    None
}

/// The path point under `pointer` (screen) of a selected layer: its layer and composition time.
pub fn point_at(app: &FrankApp, rect: Rect, pointer: Pos2) -> Option<(Id, f32)> {
    if !app.motion_ui.viewer.aids.show_paths {
        return None;
    }
    let composition = super::composition(app)?;
    let cam = app.motion_ui.viewer.cam;
    for id in &app.sel.items {
        let (Some(layer), Some(item)) = (composition.layer(*id), app.doc.item(*id)) else { continue };
        let found = points(layer, item.transform.pos)
            .into_iter()
            .find(|point| cam.to_screen(rect, point.world).distance(pointer) <= GRAB_RADIUS);
        if let Some(point) = found {
            return Some((*id, point.time_ms));
        }
    }
    None
}

/// Ends a handle drag: the new handle as `motion_path_set`, if the pointer moved.
// ponytail: only the dragged side changes; the pen tool's mirrored twin (a smooth point stays smooth) and Alt to
// break it come when a person asks for them in MOP1's friction log.
pub fn finish(app: &mut FrankApp, drag: PathDrag) {
    if drag.delta == V2::ZERO {
        return;
    }
    edit::set_path_handle(app, drag.node, drag.time_ms, drag.side, Some(drag.handle()));
}

/// Where the layer's position is at composition time `time_ms`, relative to its design (along a bent path at its
/// even speed, as renders draw it).
fn offset_at(layer: &TimeLayer, time_ms: f32) -> V2 {
    fc_core::motion::spatial::position(layer, time_ms - layer.offset_ms)
}

/// The layer's path points (instants with both an `x` and a `y` key), its design centre at `base`.
fn points(layer: &TimeLayer, base: V2) -> Vec<PathPoint> {
    let (Some(x_track), Some(y_track)) = (layer.track(Property::X), layer.track(Property::Y)) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for (x_index, x_key) in x_track.keys.iter().enumerate() {
        let Some(y_index) = y_track.key_at(x_key.time_ms) else { continue };
        let (KeyValue::Number(x), KeyValue::Number(y)) = (x_key.value, y_track.keys[y_index].value) else { continue };
        let handle = |side: PathSide| {
            let x_part = axis_handle(x_track, x_index, side)?;
            let y_part = axis_handle(y_track, y_index, side)?;
            Some(v2(x_part, y_part))
        };
        found.push(PathPoint {
            time_ms: x_key.time_ms + layer.offset_ms,
            world: base + v2(x, y),
            handle_in: handle(PathSide::In),
            handle_out: handle(PathSide::Out),
        });
    }
    found
}

/// One axis's part of a key's handle on `side`: its own, else a third of the way to the neighbouring key (the
/// straight line); `None` without a neighbour there.
fn axis_handle(track: &PropertyTrack, index: usize, side: PathSide) -> Option<f32> {
    let key = &track.keys[index];
    let neighbour = match side {
        PathSide::In => track.keys.get(index.checked_sub(1)?)?,
        PathSide::Out => track.keys.get(index + 1)?,
    };
    let own = match side {
        PathSide::In => key.path_in,
        PathSide::Out => key.path_out,
    };
    let (KeyValue::Number(value), KeyValue::Number(other)) = (key.value, neighbour.value) else { return None };
    Some(own.unwrap_or((other - value) / 3.0))
}

/// `composition` with the handle `drag` is making, to preview the bend before it is a command.
fn with_handle(composition: &Composition, drag: &PathDrag) -> Composition {
    let mut previewed = composition.clone();
    let Some(layer) = previewed.layers.iter_mut().find(|layer| layer.node == drag.node) else { return previewed };
    let layer_time_ms = drag.time_ms - layer.offset_ms;
    let handle = drag.handle();
    for (axis, property) in [(0, Property::X), (1, Property::Y)] {
        let Some(track) = layer.tracks.iter_mut().find(|track| track.property == property) else { continue };
        let Some(index) = track.key_at(layer_time_ms) else { continue };
        let key: &mut Key = &mut track.keys[index];
        match drag.side {
            PathSide::In => key.path_in = Some(handle[axis]),
            PathSide::Out => key.path_out = Some(handle[axis]),
        }
    }
    previewed
}
