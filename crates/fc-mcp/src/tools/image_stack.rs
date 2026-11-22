//! Tools for image stacks (DR5.6): stacking image cards, splitting a stack, and editing one stack (reorder its
//! images, take one out).

use super::{Tool, command_tool, kind_tool};
use fc_core::kinds::image_stack::{ImageStackPull, ImageStackReorder};
use fc_core::kinds::{ImageStackCommand, ImageStackCreate, ImageStackSplit};

pub(super) fn tools() -> Vec<Tool> {
    vec![
        command_tool!("image_stack_create", ImageStackCreate, ImageStackCreate),
        command_tool!("image_stack_split", ImageStackSplit, ImageStackSplit),
        kind_tool!("image_stack_reorder", ImageStack, ImageStackCommand::Reorder, ImageStackReorder),
        kind_tool!("image_stack_pull", ImageStack, ImageStackCommand::Pull, ImageStackPull),
    ]
}

/// MCP tool name of an image stack edit.
pub(super) fn tool_name(cmd: &ImageStackCommand) -> &'static str {
    match cmd {
        ImageStackCommand::Reorder(_) => "image_stack_reorder",
        ImageStackCommand::Pull(_) => "image_stack_pull",
    }
}
