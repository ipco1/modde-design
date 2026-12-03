use super::{Anchor, Holder, MAX_COORDINATE, MAX_OPS, Result, Run};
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
