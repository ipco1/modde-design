//! Tools for image stacks (DR5.6): stacking image cards and splitting a stack.

use super::{Tool, command_tool};
use fc_core::kinds::{ImageStackCreate, ImageStackSplit};

pub(super) fn tools() -> Vec<Tool> {
    vec![
        command_tool!("image_stack_create", ImageStackCreate, ImageStackCreate),
        command_tool!("image_stack_split", ImageStackSplit, ImageStackSplit),
    ]
}
