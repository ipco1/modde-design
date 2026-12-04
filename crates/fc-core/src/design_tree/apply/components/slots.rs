//! Slots (G9.1, G9.5, G9.6, G3.4): a frame of a main component marked as a slot, and what an instance puts in its copy
//! of it. The model and the rule for a sync are in `crate::components` (module doc, "Slots"); `sync.rs` keeps the
//! content when it rebuilds the instance.
//!
//! - `slot: true` on a frame inside a main marks it (Pencil's "Make slot", Figma's "Convert to slot"); `slot: false`
//!   unmarks it. A slot is empty in the main.
//! - In an instance, the slot's copy is a part like any other, with one difference: its content is the instance's
//!   own. Anything `insert`, `move`, `copy`, `delete`, `replace` or a paste puts inside it (or inside a frame in it)
//!   stays through every sync, and `children` replaces all of it in one call. The part's `slot` group is set while
//!   it has content; `instance_reset` with `groups: ["slot"]` empties it.
//! - `preferred` (on a slot of a main) lists the components a slot picker shows first.
//! - The slot part's own layout (place, size, auto layout, grid cell, constraints) follows the main; its fill,
//!   stroke, opacity and radius can change per instance (they are kept as overrides, like any part's).

use super::super::{Holder, Result, Run};
use crate::components::{self, Tree};
use crate::design_tree::spec::{NodeProps, NodeRef, NodeSpec};
use crate::model::{Id, ItemKind};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Marks a frame of a main component as a slot, or fills an instance's slot (Design: "Make slot" on a frame inside a
/// main component; in an instance, drop layers on the slot or Clear slot). Give one of the two:
/// - `slot`: `true` marks the frame (it must be empty, inside a main component), `false` unmarks it.
/// - `children`: the nodes that replace everything in the slot of an instance (`node` is the slot's copy inside the
///   instance; `design_read` gives it with `slot: true`). `[]` empties it. To add or take out one node, use `insert`
///   with the slot as `parent`, `delete` or `move`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SlotOp {
    /// The frame to mark, or the slot to fill.
    pub node: NodeRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub children: Option<Vec<NodeSpec>>,
    /// On a slot of a main: the components its picker shows first, in this order (`[]` clears them).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preferred: Option<Vec<NodeRef>>,
}

impl Run<'_> {
    pub(in super::super) fn slot_op(&mut self, op: &SlotOp) -> Result<()> {
        let id = self.resolve(&op.node)?;
        if let Some(preferred) = &op.preferred {
            if op.slot.is_some() || op.children.is_some() {
                return Err("give `preferred` alone".into());
            }
            return self.slot_preferred(id, preferred);
        }
        match (op.slot, &op.children) {
            (Some(is_slot), None) => self.mark_slot(id, is_slot),
            (None, Some(children)) => self.fill_slot(id, children),
            _ => Err("give `slot` (true or false) to mark a frame of a main component, or `children` to replace what \
                      an instance's slot holds; not both"
                .into()),
        }
    }

    /// Stores the components a slot's picker shows first, on the main that holds the slot.
    fn slot_preferred(&mut self, id: Id, preferred: &[NodeRef]) -> Result<()> {
        let tree = Tree::of(self.doc);
        if !self.doc.item(id).is_some_and(components::is_slot) {
            return Err(format!("node {id} is not a slot of a main component"));
        }
        let Some(main) = self.ancestor_main(&tree, id) else {
            return Err(format!("node {id} is not inside a main component"));
        };
        let mains = preferred.iter().map(|node| self.main_of(&tree, node)).collect::<Result<Vec<Id>>>()?;
        if let Some(components::ComponentRole::Main(data)) = self.doc.item_mut(main).and_then(|item| item.component.as_mut()) {
            if mains.is_empty() {
                data.slot_preferred.remove(&id);
            } else {
                data.slot_preferred.insert(id, mains);
            }
        }
        Ok(())
    }

    /// Marks or unmarks a frame inside a main. The frame is empty when marked (a slot's content is each instance's).
    fn mark_slot(&mut self, id: Id, is_slot: bool) -> Result<()> {
        let item = self.doc.item(id).expect("resolved");
        let ItemKind::Frame(frame) = &item.kind else {
            return Err(format!("node {id} is not a frame; only a frame can be a slot"));
        };
        if components::is_slot_part(item) {
            return Err(format!("node {id} is an instance's copy of a slot; mark or unmark the slot in the main component"));
        }
        if !is_slot && !frame.slot {
            return Ok(());
        }
        if is_slot {
            let tree = Tree::of(self.doc);
            if !frame.role.is_artboard() {
                return Err("a section or slice can't be a slot".into());
            }
            if item.component.is_some() {
                return Err(format!(
                    "node {id} is a component, an instance or part of one; a slot is a plain frame inside a main component"
                ));
            }
            let Some(main) = self.ancestor_main(&tree, id) else {
                return Err(format!(
                    "node {id} is not inside a main component; a slot is a frame inside one (`component_create` makes one)"
                ));
            };
            if let Some(link) = self.doc.item(main).and_then(components::linked) {
                return Err(format!("node {id} is in a copy of a component of page {}: change it there", link.page));
            }
            if !tree.children_of(id).is_empty() {
                return Err(format!("frame {id} has content; a slot is empty in the component (move or delete it first)"));
            }
        }
        let item = self.doc.item_mut(id).expect("resolved");
        if let ItemKind::Frame(frame) = &mut item.kind {
            frame.slot = is_slot;
        }
        Ok(())
    }

    /// Replaces everything inside an instance's slot with `children`.
    fn fill_slot(&mut self, id: Id, children: &[NodeSpec]) -> Result<()> {
        let item = self.doc.item(id).expect("resolved");
        if !components::is_slot_part(item) {
            return Err(if components::is_slot(item) {
                format!(
                    "node {id} is a slot of a main component, which stays empty; fill the instance's copy of it (find it \
                     with `design_read` on the instance: `slot: true`)"
                )
            } else {
                format!("node {id} is not a slot of an instance (`design_read` marks slots with `slot: true`)")
            });
        }
        let tree = Tree::of(self.doc);
        for child in tree.children_of(id).to_vec() {
            self.delete(child);
        }
        for spec in children {
            self.insert(Holder::Frame(id), None, spec)?;
        }
        if let Some(item) = self.doc.item_mut(id) {
            let overridden = crate::components::watch::overridden_mut(item);
            if children.is_empty() {
                overridden.remove(&crate::components::Group::Slot);
            } else {
                overridden.insert(crate::components::Group::Slot);
            }
        }
        Ok(())
    }

    /// Whether `id` is an instance's copy of a slot or inside one, where the instance's own content lives.
    pub(in super::super) fn is_in_slot_content(&self, id: Id) -> bool {
        let mut current = Some(id);
        for _ in 0..crate::kinds::frame::MAX_DEPTH {
            let Some(item) = current.and_then(|id| self.doc.item(id)) else { return false };
            if components::is_slot_part(item) {
                return true;
            }
            current = item.group.or(item.frame);
        }
        false
    }

    /// G9.6: the layout of an instance's slot copy follows the main, so `props` may not set it.
    pub(in super::super) fn check_slot_props(&self, id: Id, props: &NodeProps) -> Result<()> {
        if !self.doc.item(id).is_some_and(components::is_slot_part) {
            return Ok(());
        }
        refuse_layout(id, props)
    }
}

/// The layout properties of a node (its place, size, auto layout, grid cell and constraints), by name.
fn layout_props(props: &NodeProps) -> Vec<&'static str> {
    [
        ("x", props.x.is_some()),
        ("y", props.y.is_some()),
        ("width", props.width.is_some()),
        ("height", props.height.is_some()),
        ("min_width", props.min_width.is_some()),
        ("max_width", props.max_width.is_some()),
        ("absolute", props.absolute.is_some()),
        ("layout", props.layout.is_some()),
        ("gap", props.gap.is_some()),
        ("padding", props.padding.is_some()),
        ("align", props.align.is_some()),
        ("justify", props.justify.is_some()),
        ("columns", props.columns.is_some()),
        ("rows", props.rows.is_some()),
        ("row_gap", props.row_gap.is_some()),
        ("grid_column", props.grid_column.is_some()),
        ("grid_row", props.grid_row.is_some()),
        ("is_grid_cell_auto", props.is_grid_cell_auto.is_some()),
        ("column_span", props.column_span.is_some()),
        ("row_span", props.row_span.is_some()),
        ("cell_align_x", props.cell_align_x.is_some()),
        ("cell_align_y", props.cell_align_y.is_some()),
        ("constraints", props.constraints.is_some()),
    ]
    .into_iter()
    .filter(|(_, is_set)| *is_set)
    .map(|(name, _)| name)
    .collect()
}

fn refuse_layout(slot: Id, props: &NodeProps) -> Result<()> {
    let locked = layout_props(props);
    if locked.is_empty() {
        return Ok(());
    }
    Err(format!(
        "node {slot} is a slot: its {} follow the main component, so change them there; in an instance only its \
         content (and its fill, stroke, opacity and radius) change",
        locked.join(", ")
    ))
}
