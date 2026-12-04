//! `layers_split`: cut a layer in two at a time (MO8.4.6, Ctrl+Shift+D at the playhead).

use super::{LayersSplit, Result, Run, check_time};
use crate::math::V2;
use crate::motion::composition::SAME_INSTANT_MS;

impl Run<'_> {
    pub(super) fn layers_split(&mut self, split: &LayersSplit) -> Result<()> {
        let (index, nodes) = self.nodes(&split.composition, &split.nodes)?;
        let at_ms = check_time(split.at_ms, "at_ms")?;
        let composition = &self.compositions[index];
        if nodes.contains(&composition.frame) {
            return Err("the frame is the composition itself; split the layers inside it".into());
        }
        // Every bar is checked before anything is cut, so one node outside its bar splits none.
        for node in &nodes {
            let layer = composition.layer(*node);
            let in_ms = layer.and_then(|layer| layer.in_ms).unwrap_or(0.0);
            let out_ms = layer.and_then(|layer| layer.out_ms).unwrap_or(composition.duration_ms);
            if at_ms < in_ms + SAME_INSTANT_MS || at_ms > out_ms - SAME_INSTANT_MS {
                return Err(format!(
                    "node {node} shows from {in_ms} to {out_ms} ms; split inside that, not at {at_ms} ms"
                ));
            }
        }
        for node in nodes {
            // The copy sits exactly on the original: the two halves of one layer.
            let copy = self.duplicate_node(index, node, None, Some(V2::ZERO))?;
            self.compositions[index].layer_mut(node).out_ms = Some(at_ms);
            self.compositions[index].layer_mut(copy).in_ms = Some(at_ms);
            self.queued.push(copy);
        }
        Ok(())
    }
}
