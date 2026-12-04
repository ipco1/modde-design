//! `layers_duplicate`: Ctrl+D and "paste layers at the playhead" (MO8.11).

use super::{LayersDuplicate, Result, Run, check_time};
use crate::Id;
use crate::command::ItemsDuplicate;
use crate::items::Clip;
use crate::motion::composition::TimeLayer;
use std::collections::HashMap;

impl Run<'_> {
    pub(super) fn layers_duplicate(&mut self, duplicate: &LayersDuplicate) -> Result<()> {
        let (index, nodes) = self.nodes(&duplicate.composition, &duplicate.nodes)?;
        let at_ms = duplicate.at_ms.map(|time_ms| check_time(time_ms, "at_ms")).transpose()?;
        let frame = self.compositions[index].frame;
        if nodes.contains(&frame) {
            return Err("the frame is the composition itself; duplicate the layers inside it".into());
        }
        for node in nodes {
            let copy = self.duplicate_node(index, node, at_ms, None)?;
            self.queued.push(copy);
        }
        Ok(())
    }

    /// Duplicates `node` in Design (with what is inside it) and gives the copies layers like the originals', the
    /// copy of `node` starting at `at_ms` when given. The copies sit `offset` from the originals (default: Design's
    /// Ctrl+D step). Returns the copy of `node`.
    pub(super) fn duplicate_node(
        &mut self,
        index: usize,
        node: Id,
        at_ms: Option<f32>,
        offset: Option<crate::math::V2>,
    ) -> Result<Id> {
        // The copy is the node and everything inside it, in clip order, so the new ids line up with these.
        let source_ids: Vec<Id> = Clip::copy(&self.doc, &[node]).items.iter().map(|item| item.id).collect();
        let request = ItemsDuplicate { board: self.board, items: vec![node], offset };
        let made = crate::items::duplicate(self.doc.to_mut(), &request).map_err(|error| error.0)?;
        let copies: HashMap<Id, Id> = source_ids.into_iter().zip(made.items).collect();
        let Some(&copy) = copies.get(&node) else { return Err(format!("node {node} can't be duplicated")) };
        self.copy_layers(index, node, &copies, at_ms);
        Ok(copy)
    }

    /// Gives each copy in `copies` (source id → copy id) a layer like its source's. With `at_ms` the animation of
    /// `node`'s copy starts there, and what is inside it moves by the same amount.
    fn copy_layers(&mut self, index: usize, node: Id, copies: &HashMap<Id, Id>, at_ms: Option<f32>) {
        let composition = &mut self.compositions[index];
        let delta_ms = match (at_ms, composition.layer(node)) {
            (Some(at_ms), Some(layer)) => at_ms - layer.start_ms(),
            _ => 0.0,
        };
        let remap = |id: Id| copies.get(&id).copied().unwrap_or(id);
        let mut sources: Vec<(&Id, &Id)> = copies.iter().collect();
        // Sorted, so the layers come out in the same order on every run.
        sources.sort();
        let layers: Vec<TimeLayer> = sources
            .into_iter()
            .filter_map(|(source, copy)| {
                let mut layer = composition.layer(*source)?.clone();
                layer.node = *copy;
                layer.parent = layer.parent.map(remap);
                if let Some(matte) = &mut layer.matte {
                    matte.source = remap(matte.source);
                }
                layer.shift(delta_ms);
                Some(layer)
            })
            .collect();
        composition.layers.extend(layers);
    }
}
