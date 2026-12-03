use super::{Anchor, Holder, LayerSlot, MAX_COORDINATE, MAX_OPS, Result, Run};
use crate::auto_layout::MIN_ITEM_SIZE;
use crate::design_tree::spec::Dimension;
use crate::design_tree::{NodeProps, NodeRef, NodeSpec, NodeType};
use crate::math::{Aabb, v2};
use crate::{Id, ItemKind, V2};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Wraps sibling layers in a free frame without moving them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FrameSelectionOp {
    pub nodes: Vec<NodeRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

/// Refits a free frame to the world bounds of its direct children without moving them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FitFrameOp {
    pub node: NodeRef,
}

/// Removes a free artboard and promotes its direct children without moving them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct UngroupFrameOp {
    pub node: NodeRef,
}

impl Run<'_> {
    pub(super) fn frame_selection(&mut self, selection: &FrameSelectionOp) -> Result<()> {
        if selection.nodes.len() > MAX_OPS {
            return Err(format!("frame selection takes at most {MAX_OPS} layers"));
        }
        let nodes = selection.nodes.iter().map(|node| self.resolve(node)).collect::<Result<Vec<_>>>()?;
        let first = *nodes.first().ok_or("select at least one layer to frame")?;
        let selected: HashSet<_> = nodes.into_iter().collect();
        let holder = self.holder_of(first);
        // ponytail: wrapping targets free-positioned siblings only; rearranging an auto layout would move them.
        self.can_change_free_geometry(holder)?;
        if let Holder::Frame(parent) = holder
            && matches!(self.doc.item(parent).and_then(crate::components::role),
                        Some(crate::components::ComponentRole::Set(_)))
        {
            return Err("a component set can contain only its variants".into());
        }
        let children = self.children(holder);
        let roots: Vec<_> = children.iter().copied().filter(|id| selected.contains(id)).collect();
        if roots.len() != selected.len() {
            return Err("select sibling layers to frame them together".into());
        }
        for &id in &roots {
            self.refuse_inside_instance(id, "frame")?;
            if self.doc.item(id).is_some_and(|item| item.is_locked) {
                return Err(format!("layer {id} is locked"));
            }
        }
        let bounds = self.child_bounds(&roots)?;
        let origin = bounds.min - self.origin(holder);
        let size = frame_size(bounds);
        // Match grouping: the wrapper takes the topmost selected layer's stacking position.
        let index = children.iter().rposition(|id| selected.contains(id));
        let spec = NodeSpec {
            node_type: NodeType::Frame,
            key: selection.key.clone(),
            props: NodeProps {
                x: Some(origin.x),
                y: Some(origin.y),
                width: Some(Dimension::Fixed(size.x)),
                height: Some(Dimension::Fixed(size.y)),
                ..NodeProps::default()
            },
            children: Vec::new(),
            component: Default::default(),
        };
        let frame = self.insert(holder, index, &spec)?;
        for id in roots {
            self.move_node(id, Holder::Frame(frame), Anchor::Index(None))?;
        }
        Ok(())
    }

    pub(super) fn fit_frame(&mut self, fit: &FitFrameOp) -> Result<()> {
        let id = self.resolve(&fit.node)?;
        self.refuse_inside_instance(id, "fit")?;
        self.can_hold(id)?;
        self.can_change_free_geometry(self.holder_of(id))?;
        let item = self.doc.item(id).expect("resolved frame");
        let ItemKind::Frame(data) = &item.kind else { return Err("resize to fit needs a frame".into()) };
        if !data.role.is_artboard() {
            return Err("resize to fit needs an artboard".into());
        }
        if data.layout.is_some() {
            return Err("resize to fit needs a frame without auto layout; use Hug for auto layout".into());
        }
        if item.is_locked {
            return Err("unlock the frame before resizing it to fit".into());
        }
        // ponytail: free frames fit a world-aligned box; rotated or scaled frames are not refitted implicitly.
        if item.transform.rotation != 0.0 || item.transform.scale != 1.0 {
            return Err("resize to fit needs an unrotated, unscaled frame".into());
        }
        let bounds = self.child_bounds(&self.children(Holder::Frame(id)))?;
        let size = frame_size(bounds);
        let center = bounds.min + size * 0.5;
        if [center.x, center.y, size.x, size.y].iter().any(|v| !v.is_finite() || v.abs() > MAX_COORDINATE) {
            return Err("content bounds are outside the supported frame size or position".into());
        }
        let item = self.doc.item_mut(id).expect("resolved frame");
        item.transform.pos = center;
        item.transform.size = size;
        self.fitted_frames.insert(id, (center, size));
        Ok(())
    }

    pub(super) fn ungroup_frame(&mut self, ungroup: &UngroupFrameOp) -> Result<()> {
        let id = self.resolve(&ungroup.node)?;
        self.refuse_inside_instance(id, "ungroup")?;
        let item = self.doc.item(id).expect("resolved frame");
        let ItemKind::Frame(frame) = &item.kind else { return Err("ungroup needs a frame".into()) };
        if !frame.role.is_artboard() || item.component.is_some() {
            return Err("ungroup needs a plain artboard, not a component, section or slice".into());
        }
        if frame.layout.is_some() || frame.variable_mode.is_some() || item.projection.is_some() {
            return Err("remove auto layout, the variable mode and 3D settings before ungrouping".into());
        }
        if self.draft_frames.is_some_and(|frames| frames.contains(&id)) || self.has_frame_reference(id) {
            return Err("cannot ungroup a frame referenced by Draft, a link, a drawing or Motion".into());
        }
        let holder = self.holder_of(id);
        self.can_change_free_geometry(holder)?;
        if let Holder::Frame(parent) = holder
            && matches!(self.doc.item(parent).and_then(crate::components::role),
                        Some(crate::components::ComponentRole::Set(_)))
        {
            return Err("a component set can contain only its variants".into());
        }
        let children = self.children(Holder::Frame(id));
        if children.len() > MAX_OPS {
            return Err(format!("ungroup takes at most {MAX_OPS} child layers"));
        }
        let subtree: HashSet<_> = self.subtree(id).into_iter().collect();
        if let Some(locked) = self.doc.items.iter().find(|item| item.is_locked && subtree.contains(&item.id)) {
            return Err(format!("layer {} is locked", locked.id));
        }
        // ponytail: promotion drops the wrapper's fill, clip and layout guides. World boxes stay unchanged.
        for child in children {
            self.move_node(child, holder, Anchor::Next(LayerSlot::Behind(id)))?;
        }
        self.doc.remove(&[id]);
        Ok(())
    }

    fn has_frame_reference(&self, id: Id) -> bool {
        self.doc.links.iter().any(|link| link.touches(id))
            || self.doc.items.iter().any(|item| matches!(&item.kind, ItemKind::Drawing(drawing)
                if drawing.attached_to == Some(id)))
            || self.doc.timeline.tracks.iter().any(|track| track.item == id)
            || self.doc.timeline.compositions.iter().any(|composition| {
                composition.frame == id || composition.layers.iter().any(|layer| {
                    layer.node == id || layer.parent == Some(id) || layer.matte.is_some_and(|matte| matte.source == id)
                })
            })
    }

    fn child_bounds(&self, children: &[Id]) -> Result<Aabb> {
        children.iter()
            .filter_map(|id| self.doc.item(*id))
            .map(|item| item.transform.aabb())
            .reduce(|all, bounds| Aabb { min: all.min.min(bounds.min), max: all.max.max(bounds.max) })
            .ok_or_else(|| "there is no content to fit".into())
    }

    fn can_change_free_geometry(&self, holder: Holder) -> Result<()> {
        let id = match holder {
            Holder::Board => return Ok(()),
            Holder::Frame(id) | Holder::Group(id) => id,
        };
        self.can_hold(id)?;
        let item = self.doc.item(id).expect("existing holder");
        if item.is_locked {
            return Err(format!("parent layer {id} is locked"));
        }
        if matches!(&item.kind, ItemKind::Frame(data) if data.layout.is_some())
            || matches!(&item.kind, ItemKind::Group(data) if data.is_mask)
        {
            return Err("cannot change the structure of an auto layout or mask with this action".into());
        }
        Ok(())
    }
}

fn frame_size(bounds: Aabb) -> V2 {
    (bounds.max - bounds.min).max(v2(MIN_ITEM_SIZE, MIN_ITEM_SIZE))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design_tree::{DesignApply, DesignCommand};
    use crate::kinds::frame_preview::FramePreview;
    use crate::{Author, BoardId, Command, Stamp, Workspace, command};
    use serde_json::{Value, json};

    fn apply(workspace: &mut Workspace, board: BoardId, ops: Value) -> Result<command::Outcome> {
        let batch = serde_json::from_value::<DesignApply>(json!({ "board": board, "ops": ops })).unwrap();
        command::apply(workspace, &Command::Design(DesignCommand::Apply(batch)), &Stamp::now(Author::User))
            .map_err(|error| error.0)
    }

    #[test]
    fn ungroup_frame_refuses_locks_and_draft_references_then_promotes_in_world_order() {
        let mut ws = Workspace::default();
        let design = ws.add_project("Design");
        let draft = ws.add_project("Draft");
        let created = apply(&mut ws, design, json!([
            { "op": "insert", "node": { "type": "rect", "key": "behind" } },
            { "op": "insert", "node": { "type": "frame", "key": "wrapper", "x": 38, "y": -17,
              "children": [
                { "type": "rect", "key": "a", "x": 1, "y": 2, "width": 10, "height": 20 },
                { "type": "rect", "key": "b", "x": 8, "y": 5, "width": 10, "height": 20 }
              ] } },
            { "op": "insert", "node": { "type": "rect", "key": "front" } }
        ])).unwrap();
        let id = |key| created.names[key];
        let (wrapper, a, b) = (id("wrapper"), id("a"), id("b"));
        let doc = &ws.board(design).unwrap().doc;
        let original = [doc.item(a).unwrap().transform, doc.item(b).unwrap().transform];
        let ungroup = json!([{ "op": "ungroup_frame", "node": wrapper }]);

        ws.board_mut(design).unwrap().doc.item_mut(b).unwrap().is_locked = true;
        assert!(apply(&mut ws, design, ungroup.clone()).unwrap_err().contains("locked"));
        ws.board_mut(design).unwrap().doc.item_mut(b).unwrap().is_locked = false;
        let preview = ws.board_mut(draft).unwrap().doc.add_item(
            ItemKind::FramePreview(FramePreview { board: design, frame: wrapper }), V2::ZERO, v2(100.0, 100.0),
        );
        assert!(apply(&mut ws, design, ungroup.clone()).unwrap_err().contains("referenced by Draft"));
        assert_eq!(ws.board(design).unwrap().doc.item(a).unwrap().frame, Some(wrapper));
        ws.board_mut(draft).unwrap().doc.remove(&[preview]);

        apply(&mut ws, design, ungroup).unwrap();
        let doc = &ws.board(design).unwrap().doc;
        assert_eq!(doc.items.iter().map(|item| item.id).collect::<Vec<_>>(), [id("behind"), a, b, id("front")]);
        assert_eq!([doc.item(a).unwrap().transform, doc.item(b).unwrap().transform], original);
        assert!(doc.item(a).unwrap().frame.is_none() && doc.item(b).unwrap().frame.is_none());
    }
}
