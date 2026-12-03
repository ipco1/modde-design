//! `composition_update`'s `width` and `height`: a composition's pixel size is its Design frame's, so changing it
//! from Motion resizes the frame (MO1.4). Design's own resize does the work, so what is inside the frame follows
//! its constraints or auto layout and a frame that hugged stops hugging on the axis that changed.

use super::{Result, Run};
use crate::design_tree::spec::{Dimension, NodeProps, NodeRef};
use crate::design_tree::apply::UpdateOp;
use crate::design_tree::{DesignApply, DesignCommand, DesignOp};

/// Smallest and largest side of a frame the composition accepts (pixels).
const MIN_SIDE: f32 = 1.0;
const MAX_SIDE: f32 = 16_384.0;

impl Run<'_> {
    /// Gives the frame of composition `index` the sides given (the other side stays). The frame's top-left
    /// corner stays where it is.
    pub(super) fn resize_frame(&mut self, index: usize, width: Option<f32>, height: Option<f32>) -> Result<()> {
        let frame = self.compositions[index].frame;
        let fixed = |side: Option<f32>, name: &str| -> Result<Option<Dimension>> {
            let Some(side) = side else { return Ok(None) };
            if !side.is_finite() || !(MIN_SIDE..=MAX_SIDE).contains(&side) {
                return Err(format!("{name} goes from {MIN_SIDE} to {MAX_SIDE} pixels, not {side}"));
            }
            Ok(Some(Dimension::Fixed(side)))
        };
        let props = NodeProps { width: fixed(width, "width")?, height: fixed(height, "height")?, ..NodeProps::default() };
        let update = UpdateOp { node: NodeRef::Id(frame), props };
        let command = DesignCommand::Apply(DesignApply { board: self.board, ops: vec![DesignOp::Update(update)] });
        crate::design_tree::apply::apply(self.doc.to_mut(), &command, self.palette).map_err(|error| error.0)?;
        Ok(())
    }
}
