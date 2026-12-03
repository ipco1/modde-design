//! Explicit edits inside a smart selection. Ordinary item commands never take this path.

use super::{Flow, infer, move_targets, not_smart, siblings, uniform_gap};
use crate::arrange::{Placed, free_items, index_by_id};
use crate::command::{CommandError, Outcome};
use crate::design_tree::apply::{CopyOp, DeleteOp, UpdateOp, apply};
use crate::design_tree::spec::{Dimension, TextGrowth};
use crate::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps, NodeRef};
use crate::variables::Palette;
use crate::{BoardId, Document, Id, Item, ItemKind};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SmartReflow {
    pub board: BoardId,
    /// The complete, explicitly selected run or grid, including the edited layer.
    pub items: Vec<Id>,
    pub edit: SmartEdit,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SmartEdit {
    Duplicate { item: Id },
    Resize {
        item: Id,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        width: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        height: Option<f32>,
    },
    Delete { item: Id },
}

pub fn can_edit_item(doc: &Document, item: &Item) -> bool {
    // ponytail: Only plain leaf layers support smart edits. Containers, components and animated geometry use their
    // existing tools, so an implicit descendant resize, component rebuild or timeline copy isn't needed here.
    item.component.is_none()
        && matches!(item.kind, ItemKind::Rect { .. } | ItemKind::Ellipse | ItemKind::Text { .. })
        && !doc.timeline.tracks.iter().any(|track| track.item == item.id)
        && !doc.timeline.compositions.iter().any(|composition| composition.layer(item.id).is_some())
}

pub(crate) fn apply_edit(
    doc: &mut Document, args: &SmartReflow, palette: &Palette,
) -> Result<Outcome, CommandError> {
    let (flow, placed) = infer(siblings(doc, &args.items)?).ok_or_else(not_smart)?;
    let gap = uniform_gap(&flow, &placed)
        .ok_or_else(|| CommandError("set a shared gap before editing this smart selection".into()))?;
    let item = match args.edit {
        SmartEdit::Duplicate { item } | SmartEdit::Resize { item, .. } | SmartEdit::Delete { item } => item,
    };
    let slot = placed.iter().position(|layer| layer.id == item)
        .ok_or_else(|| CommandError("the edited layer must be in the smart selection".into()))?;
    let layer = &doc.items[placed[slot].index];
    if !can_edit_item(doc, layer) {
        return Err(CommandError("smart edits need a plain rectangle, ellipse or text layer without animation".into()));
    }
    let node = NodeRef::Id(item);
    let op = match args.edit {
        SmartEdit::Duplicate { .. } => DesignOp::Copy(CopyOp {
            node, parent: None, index: None, key: None, overrides: Default::default(),
            props: NodeProps { name: Some(format!("{} copy", layer.name)), ..Default::default() },
        }),
        SmartEdit::Resize { width, height, .. } => {
            if width.is_none() && height.is_none()
                || [width, height].into_iter().flatten().any(|value| !(1.0..=100_000.0).contains(&value))
            {
                return Err(CommandError("give a width or height between 1 and 100,000 world units".into()));
            }
            DesignOp::Update(UpdateOp { node, props: NodeProps {
                width: width.map(Dimension::Fixed),
                height: height.map(Dimension::Fixed),
                text_growth: (height.is_some() && matches!(layer.kind, ItemKind::Text { .. }))
                    .then_some(TextGrowth::FixedSize),
                ..Default::default()
            } })
        }
        // ponytail: Smart delete follows Design batch delete (undoable), not the separate Draft Trash action.
        SmartEdit::Delete { .. } => DesignOp::Delete(DeleteOp { node }),
    };
    // Keep both the Design edit and the geometry update atomic, including when a new size overflows the run.
    let mut scratch = doc.clone();
    let batch = DesignCommand::Apply(DesignApply { board: args.board, ops: vec![op] });
    let outcome = apply(&mut scratch, &batch, palette)?;
    let mut order: Vec<_> = placed.iter().map(|layer| layer.id).collect();
    match args.edit {
        SmartEdit::Duplicate { .. } => {
            let [copy] = outcome.items.as_slice() else {
                return Err(CommandError("a smart duplicate must create exactly one layer".into()));
            };
            order.insert(slot + 1, *copy);
        }
        SmartEdit::Delete { .. } => { order.remove(slot); }
        SmartEdit::Resize { .. } => {}
    }
    let edited = free_items(&scratch, &index_by_id(&scratch), &order);
    if edited.len() != order.len() {
        return Err(CommandError("a smart edit changed the selection's membership unexpectedly".into()));
    }
    let origin = placed[0].bounds.min;
    let targets = match flow {
        Flow::Run(direction) => {
            // ponytail: Keep the old start/centre/end alignment when a resized item changes its cross-axis size.
            let alignment = [0.0, 0.5, 1.0].into_iter().find(|&factor| {
                let edge = |layer: &Placed| direction.across(layer.bounds.min + layer.size() * factor);
                placed.iter().all(|layer| (edge(layer) - edge(&placed[0])).abs() <= super::ALIGN_TOLERANCE)
            }).unwrap_or(0.0);
            let mut along = direction.along(origin);
            edited.iter().map(|layer| {
                let min_cross = direction.across(layer.bounds.min);
                let cross = if layer.id == item && matches!(args.edit, SmartEdit::Resize { .. }) {
                    direction.across(placed[slot].bounds.min + (placed[slot].size() - layer.size()) * alignment)
                } else {
                    min_cross
                };
                let target = direction.position(along, cross);
                along += direction.along(layer.size()) + gap;
                (*layer, target)
            }).collect()
        }
        Flow::Grid(grid) => grid.targets(&edited, origin, gap),
    };
    move_targets(&mut scratch, targets)?;
    *doc = scratch;
    Ok(outcome)
}
