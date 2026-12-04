//! The Motion edits of shapes, gradient stops, property links and saved styles (MO17.1, MO17.4, MO19.1, MO15.3,
//! MO15.4): each is the operation of the same name (`shape_key_set`, `stops_key_set`, `link_set`,
//! `saved_style_save`, …), so the properties panel, the quick animation menu and an agent send the same command.

use super::{active, node, run};
use crate::app::FrankApp;
use fc_core::Id;
use fc_core::motion::apply::{
    LinkRemove, LinkSet, SavedStyleApply, SavedStyleDelete, SavedStyleDetach, SavedStyleSave, ShapeKeySet,
    ShapeKeysRemove, ShapePointInput, StopInput, StopsKeySet, StopsKeysRemove,
};
use fc_core::motion::composition::Property;
use fc_core::motion::{MotionOp, looks};
use fc_core::paint::GradientStop;
use fc_core::ItemKind;
use fc_core::model::PathPoint;

fn point_input(point: &PathPoint) -> ShapePointInput {
    ShapePointInput { x: point.p.x, y: point.p.y, handle_x: point.handle.x, handle_y: point.handle.y }
}

/// `shape_key_set` at the playhead for `node`. With `from`, the shape is that node's design shape (Morph to…).
/// Without it, a node whose shape already animates keys the shape it shows now (so a new key doesn't change the
/// motion around it); a node that doesn't keys its design shape.
pub fn set_shape_key(app: &mut FrankApp, node_id: Id, from: Option<Id>) -> bool {
    let time_ms = app.motion_ui.playhead_ms;
    let shown = app.motion_ui.posed.doc.item(node_id).and_then(|item| match &item.kind {
        ItemKind::Path { points, closed } => Some((points.iter().map(point_input).collect::<Vec<_>>(), *closed)),
        _ => None,
    });
    let is_animated = super::super::composition(app)
        .and_then(|composition| composition.layer(node_id))
        .is_some_and(|layer| !layer.shape_keys.is_empty());
    let (points, is_closed) = match (from, shown, is_animated) {
        (None, Some((points, closed)), true) => (Some(points), Some(closed)),
        _ => (None, None),
    };
    let set = ShapeKeySet {
        composition: active(app),
        node: node(node_id),
        time_ms,
        points,
        from: from.map(node),
        is_closed,
        ease_in: None,
        ease_out: None,
    };
    run(app, vec![MotionOp::ShapeKeySet(set)])
}

/// `shape_keys_remove`: the key at the playhead (`time_ms`), or every key (`None`).
pub fn remove_shape_keys(app: &mut FrankApp, node_id: Id, time_ms: Option<f32>) -> bool {
    let remove = ShapeKeysRemove { composition: active(app), node: node(node_id), time_ms };
    run(app, vec![MotionOp::ShapeKeysRemove(remove)])
}

/// `stops_key_set` at the playhead: `stops` (the colours shown, one changed), else the design's.
pub fn set_stops_key(app: &mut FrankApp, node_id: Id, stops: Option<&[GradientStop]>) -> bool {
    let inputs = stops.map(|stops| {
        stops
            .iter()
            .map(|stop| StopInput {
                at: stop.at,
                color: fc_core::design_tree::spec::ColorValue::Text(match &stop.variable {
                    Some(variable) => format!("${variable}"),
                    None => fc_core::design_tree::hex(stop.color),
                }),
            })
            .collect()
    });
    let set = StopsKeySet {
        composition: active(app),
        node: node(node_id),
        time_ms: app.motion_ui.playhead_ms,
        stops: inputs,
        ease_in: None,
        ease_out: None,
    };
    run(app, vec![MotionOp::StopsKeySet(set)])
}

/// `stops_keys_remove`: the key at the playhead, or every key.
pub fn remove_stops_keys(app: &mut FrankApp, node_id: Id, time_ms: Option<f32>) -> bool {
    let remove = StopsKeysRemove { composition: active(app), node: node(node_id), time_ms };
    run(app, vec![MotionOp::StopsKeysRemove(remove)])
}

/// The stops of `node`'s first gradient as the posed board shows them (what a stop key keys), else the design's.
pub fn shown_stops(app: &FrankApp, node_id: Id) -> Option<Vec<GradientStop>> {
    let posed = app.motion_ui.posed.doc.item(node_id).and_then(looks::first_gradient);
    posed.or_else(|| app.doc.item(node_id).and_then(looks::first_gradient)).map(<[GradientStop]>::to_vec)
}

/// What the Links section's form builds (`link_set`).
#[derive(Clone, Debug, PartialEq)]
pub struct LinkDraft {
    pub node: Id,
    pub property: Property,
    pub source: Option<Id>,
    pub source_property: Property,
    pub multiplier: f32,
    pub offset: f32,
}

/// `link_set` from the form.
pub fn set_link(app: &mut FrankApp, draft: &LinkDraft) -> bool {
    let Some(source) = draft.source else { return false };
    let set = LinkSet {
        composition: active(app),
        node: node(draft.node),
        property: draft.property,
        source: node(source),
        source_property: draft.source_property,
        multiplier: Some(draft.multiplier),
        offset: Some(draft.offset),
    };
    run(app, vec![MotionOp::LinkSet(set)])
}

/// `link_remove` at the playhead: the property keeps its current value as a key there.
pub fn remove_link(app: &mut FrankApp, node_id: Id, property: Property) -> bool {
    let remove = LinkRemove {
        composition: active(app),
        node: node(node_id),
        property,
        time_ms: Some(app.motion_ui.playhead_ms),
        keep: Some(true),
    };
    run(app, vec![MotionOp::LinkRemove(remove)])
}

/// `saved_style_save` from the selected keys of one node: its selected properties between the first and the last
/// selected key. `replace` updates a style of that name (and the layers linked to it).
pub fn save_style(app: &mut FrankApp, name: &str, replace: bool) -> bool {
    let selected = &app.motion_ui.timeline.selected_keys;
    let Some(first) = selected.first() else {
        app.status = "Select keys in the timeline to save them as a style".into();
        return false;
    };
    let node_id = first.node;
    let own: Vec<_> = selected.iter().filter(|key| key.node == node_id).collect();
    let mut properties: Vec<Property> = own.iter().map(|key| key.property).collect();
    properties.sort();
    properties.dedup();
    let start = own.iter().map(|key| key.time_ms).fold(f32::INFINITY, f32::min);
    let end = own.iter().map(|key| key.time_ms).fold(f32::NEG_INFINITY, f32::max);
    let save = SavedStyleSave {
        composition: active(app),
        node: node(node_id),
        name: name.to_owned(),
        properties: Some(properties),
        start_ms: Some(start - 0.5),
        end_ms: Some(end + 0.5),
        replace: Some(replace),
    };
    run(app, vec![MotionOp::SavedStyleSave(save)])
}

/// `saved_style_apply` on the selected layers at the playhead; `linked` keeps them following the style.
pub fn apply_saved_style(app: &mut FrankApp, name: &str, linked: bool) -> bool {
    let nodes = super::selected_nodes(app);
    if nodes.is_empty() {
        app.status = "Select layers in the viewer or the timeline to animate them".into();
        return false;
    }
    let apply = SavedStyleApply {
        composition: active(app),
        nodes: nodes.into_iter().map(node).collect(),
        name: name.to_owned(),
        start_ms: Some(app.motion_ui.playhead_ms),
        stagger_ms: None,
        linked: Some(linked),
    };
    run(app, vec![MotionOp::SavedStyleApply(apply)])
}

/// `saved_style_delete`.
pub fn delete_saved_style(app: &mut FrankApp, name: &str) -> bool {
    run(app, vec![MotionOp::SavedStyleDelete(SavedStyleDelete { name: name.to_owned() })])
}

/// `saved_style_detach` on one layer, from one style.
pub fn detach_style(app: &mut FrankApp, node_id: Id, name: &str) -> bool {
    let detach = SavedStyleDetach { composition: active(app), nodes: vec![node(node_id)], name: Some(name.to_owned()) };
    run(app, vec![MotionOp::SavedStyleDetach(detach)])
}
