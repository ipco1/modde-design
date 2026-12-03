//! The anchor point tool (Y, MO2.1.4, After Effects' Pan Behind): drag moves the point a layer scales and turns
//! around, and the layer doesn't move on screen. A double-click puts the anchor back on the centre. The anchor
//! snaps to the layer's corners, edge middles and centre; Alt turns that off.
//!
//! The drag ends in `layer_anchor_set` at the playhead: where the layer is scaled or turned, the offset that holds
//! it in place is written as `x` and `y` keys by the operation itself. Every selected layer's anchor shows as a
//! small cross, and the tool makes it bigger.

use super::{MotionTool, edit};
use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, Rect, Stroke, vec2};
use fc_core::design_tree::NodeRef;
use fc_core::motion::MotionOp;
use fc_core::motion::apply::LayerAnchorSet;
use fc_core::{Id, V2, v2};

// ponytail: the kit has no anchor handle. A ring with a cross in the accent (white halo), bigger with the tool, is
// the nearest to Design's pivot marker; the snap reach and the sizes below are mine. Ask the owner for a design.

/// How near (points) the anchor snaps to a box point.
const SNAP_REACH: f32 = 8.0;
/// Half the arms of an anchor's cross, and the ring's radius, with the tool and without it (points).
const CROSS_ARM: f32 = 6.0;
const TOOL_CROSS_ARM: f32 = 10.0;
const RING_RADIUS: f32 = 4.0;
const TOOL_RING_RADIUS: f32 = 6.0;
/// With more layers than this selected the anchors aren't drawn: a crowd of crosses says nothing and costs a frame.
const MAX_MARKERS: usize = 24;
/// A drag shorter than this (points) moves nothing.
const DRAG_THRESHOLD: f32 = 3.0;

/// An anchor drag in progress.
#[derive(Clone, Debug)]
pub struct AnchorDrag {
    pub node: Id,
    /// Where the anchor shows when the drag starts, and where the pointer is (world).
    start_anchor: V2,
    start_pointer: V2,
    /// Where the anchor would land now (world).
    pub target: V2,
    /// The box points the anchor snaps to (world).
    snap_points: Vec<V2>,
}

/// Where `node`'s anchor shows now (world): the posed anchor, else the centre.
pub fn anchor_of(app: &FrankApp, node: Id) -> Option<V2> {
    let item = app.motion_ui.posed.doc.item(node)?;
    Some(app.motion_ui.posed.anchor_of(node).unwrap_or(item.transform.pos))
}

/// Starts a drag of the selected layer's anchor from `press` (world).
pub fn begin(app: &mut FrankApp, press: V2) -> Option<AnchorDrag> {
    let node = *edit::selected_nodes(app).first()?;
    let transform = app.motion_ui.posed.doc.item(node)?.transform;
    let start_anchor = anchor_of(app, node)?;
    let snap_points = [-1.0_f32, 0.0, 1.0]
        .into_iter()
        .flat_map(|x| [-1.0_f32, 0.0, 1.0].into_iter().map(move |y| (x, y)))
        .map(|(x, y)| transform.local_to_world(v2(x * transform.size.x * 0.5, y * transform.size.y * 0.5)))
        .collect();
    Some(AnchorDrag { node, start_anchor, start_pointer: press, target: start_anchor, snap_points })
}

/// Follows the pointer (world); `zoom` turns the snap reach into world units.
pub fn update(drag: &mut AnchorDrag, pointer: V2, zoom: f32, modifiers: egui::Modifiers) {
    let target = drag.start_anchor + (pointer - drag.start_pointer);
    let reach = SNAP_REACH / zoom;
    let snapped = drag
        .snap_points
        .iter()
        .map(|point| (*point, (*point - target).length()))
        .filter(|(_, distance)| *distance <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    drag.target = match snapped {
        Some((point, _)) if !modifiers.alt => point,
        _ => target,
    };
}

/// Ends the drag: the anchor goes where the drag put it.
pub fn finish(app: &mut FrankApp, drag: AnchorDrag) {
    let zoom = app.motion_ui.viewer.cam.zoom;
    if (drag.target - drag.start_anchor).length() * zoom < DRAG_THRESHOLD {
        return;
    }
    set_anchor(app, drag.node, drag.target, true);
}

/// `layer_anchor_set` on the active composition: the anchor of `node` to the world point `point` as it looks at the
/// playhead, holding the layer in place or not.
pub fn set_anchor(app: &mut FrankApp, node: Id, point: V2, keeps_in_place: bool) -> bool {
    let (Some(composition), Some(frame)) = (super::composition(app), super::active_frame(app)) else { return false };
    let Some(origin) = app.doc.item(frame).map(|frame| frame.transform.aabb().min) else { return false };
    let at_ms = edit::snap(composition, app.motion_ui.playhead_ms);
    let set = LayerAnchorSet {
        composition: edit::active(app),
        nodes: vec![NodeRef::Id(node)],
        x: Some(point.x - origin.x),
        y: Some(point.y - origin.y),
        is_centered: false,
        at_ms: Some(at_ms),
        keeps_in_place: Some(keeps_in_place),
    };
    edit::run(app, vec![MotionOp::LayerAnchorSet(set)])
}

/// Puts the anchor of `nodes` back on their centres (double-click with the tool, the panel's reset).
pub fn reset(app: &mut FrankApp, nodes: &[Id]) -> bool {
    let (Some(composition), true) = (super::composition(app), !nodes.is_empty()) else { return false };
    let at_ms = edit::snap(composition, app.motion_ui.playhead_ms);
    let set = LayerAnchorSet {
        composition: edit::active(app),
        nodes: nodes.iter().map(|node| NodeRef::Id(*node)).collect(),
        x: None,
        y: None,
        is_centered: true,
        at_ms: Some(at_ms),
        keeps_in_place: Some(true),
    };
    edit::run(app, vec![MotionOp::LayerAnchorSet(set)])
}

/// Draws the anchors of the selected layers (and the one being dragged where it would land).
pub fn paint(app: &FrankApp, painter: &egui::Painter, rect: Rect) {
    let tool = app.motion_ui.tool;
    let is_tool = tool == MotionTool::Anchor;
    let shows_anchors = is_tool || matches!(tool, MotionTool::Select | MotionTool::Rotate);
    if !shows_anchors || app.motion_ui.viewer.create_tool != super::viewer::CreateTool::None {
        return;
    }
    let cam = app.motion_ui.viewer.cam;
    let dragged = match &app.motion_ui.viewer.drag {
        Some(super::viewer::ViewerDrag::Anchor(drag)) => Some(drag),
        _ => None,
    };
    let selected = edit::selected_nodes(app);
    if selected.len() > MAX_MARKERS {
        return;
    }
    for node in selected {
        let world = match dragged.filter(|drag| drag.node == node) {
            Some(drag) => Some(drag.target),
            None => anchor_of(app, node),
        };
        if let Some(world) = world {
            paint_anchor(painter, cam.to_screen(rect, world), is_tool);
        }
    }
}

fn paint_anchor(painter: &egui::Painter, at: egui::Pos2, is_tool: bool) {
    let (arm, radius) = if is_tool { (TOOL_CROSS_ARM, TOOL_RING_RADIUS) } else { (CROSS_ARM, RING_RADIUS) };
    // A white halo under the accent keeps the cross readable on any layer colour.
    for (color, width) in [(egui::Color32::WHITE, 3.0), (theme::accent(), 1.5)] {
        let stroke = Stroke::new(width, color);
        painter.circle_stroke(at, radius, stroke);
        painter.line_segment([at - vec2(arm, 0.0), at + vec2(arm, 0.0)], stroke);
        painter.line_segment([at - vec2(0.0, arm), at + vec2(0.0, arm)], stroke);
    }
}
