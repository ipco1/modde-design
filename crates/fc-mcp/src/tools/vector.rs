//! Tools for Design shapes and paint: groups and masks (`Command::Group`), polygons and stars (`Command::Polygon`,
//! created with `item_create` and kind `{"Polygon": {"corners": 5, "star_ratio": 0.38}}`), design paint
//! (`Command::Paint`: fills, gradients, image fills, stroke style, effects, blend mode) and vector edits
//! (`Command::Vector`: edit a path's points, cut a path at a point, flatten, booleans, outline stroke).

use super::{Tool, kind_tool};
use fc_core::kinds::group::{GroupCreate, GroupUngroup};
use fc_core::kinds::polygon::PolygonUpdate;
use fc_core::kinds::{GroupCommand, PolygonCommand};
use fc_core::paint::{PaintCommand, PaintUpdate};
use fc_core::vector::{VectorBoolean, VectorCommand, VectorCut, VectorEdit, VectorFlatten, VectorOutline};

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("group_create", Group, GroupCommand::Create, GroupCreate),
        kind_tool!("group_ungroup", Group, GroupCommand::Ungroup, GroupUngroup),
        kind_tool!("polygon_update", Polygon, PolygonCommand::Update, PolygonUpdate),
        kind_tool!("paint_update", Paint, PaintCommand::Update, PaintUpdate),
        kind_tool!("vector_edit", Vector, VectorCommand::Edit, VectorEdit),
        kind_tool!("vector_cut", Vector, VectorCommand::Cut, VectorCut),
        kind_tool!("vector_flatten", Vector, VectorCommand::Flatten, VectorFlatten),
        kind_tool!("vector_boolean", Vector, VectorCommand::Boolean, VectorBoolean),
        kind_tool!("vector_outline", Vector, VectorCommand::Outline, VectorOutline),
    ]
}

/// MCP tool name of a group command.
pub(super) fn group_tool_name(cmd: &GroupCommand) -> &'static str {
    match cmd {
        GroupCommand::Create(_) => "group_create",
        GroupCommand::Ungroup(_) => "group_ungroup",
    }
}

/// MCP tool name of a polygon command.
pub(super) fn polygon_tool_name(cmd: &PolygonCommand) -> &'static str {
    match cmd {
        PolygonCommand::Update(_) => "polygon_update",
    }
}

/// MCP tool name of a paint command.
pub(super) fn paint_tool_name(cmd: &PaintCommand) -> &'static str {
    match cmd {
        PaintCommand::Update(_) => "paint_update",
    }
}

/// MCP tool name of a vector command.
pub(super) fn vector_tool_name(cmd: &VectorCommand) -> &'static str {
    match cmd {
        VectorCommand::Edit(_) => "vector_edit",
        VectorCommand::Cut(_) => "vector_cut",
        VectorCommand::Flatten(_) => "vector_flatten",
        VectorCommand::Boolean(_) => "vector_boolean",
        VectorCommand::Outline(_) => "vector_outline",
    }
}
