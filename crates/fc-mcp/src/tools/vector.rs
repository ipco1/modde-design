//! Tools for Design shapes and paint: groups and masks (`Command::Group`), polygons and stars (`Command::Polygon`,
//! created with `item_create` and kind `{"Polygon": {"corners": 5, "star_ratio": 0.38}}`), design paint
//! (`Command::Paint`: fills, gradients, image fills, stroke style, effects, blend mode) and vector edits
//! (`Command::Vector`: edit a path's points, cut a path at a point, flatten, booleans, outline stroke).

use super::{Desc, Tool, kind_tool, parse, to_json};
use crate::Server;
use fc_core::BoardId;
use fc_core::Id;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use fc_core::kinds::group::{GroupCreate, GroupUngroup};
use fc_core::kinds::polygon::PolygonUpdate;
use fc_core::kinds::{GroupCommand, PolygonCommand};
use fc_core::paint::{PaintCommand, PaintReplaceColor, PaintUpdate};
use fc_core::vector::{VectorBoolean, VectorCommand, VectorCut, VectorEdit, VectorFlatten, VectorOutline};

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("group_create", Group, GroupCommand::Create, GroupCreate),
        kind_tool!("group_ungroup", Group, GroupCommand::Ungroup, GroupUngroup),
        kind_tool!("polygon_update", Polygon, PolygonCommand::Update, PolygonUpdate),
        kind_tool!("paint_update", Paint, PaintCommand::Update, PaintUpdate),
        kind_tool!("paint_replace_color", Paint, PaintCommand::ReplaceColor, PaintReplaceColor),
        Tool {
            name: "selection_colors_read",
            desc: Desc::Schema("Lists the solid colours used inside layers."),
            schema: || schemars::schema_for!(SelectionColorsRead),
            run: selection_colors_read,
        },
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
        PaintCommand::ReplaceColor(_) => "paint_replace_color",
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

/// Reads the colours a selection paints with, as the Design properties panel's "Selection colors" lists them: every
/// distinct solid colour of the layers and everything inside them (fills, strokes, a text's colour), in the order
/// they first appear, with how many places use each. Nothing on the board changes; `paint_replace_color` swaps one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SelectionColorsRead {
    pub board: BoardId,
    /// The layers, such as one frame. Default: every top-level layer of the board.
    #[serde(default)]
    pub items: Option<Vec<Id>>,
}

fn selection_colors_read(server: &mut Server, args: Value) -> Result<Value, String> {
    let read = parse::<SelectionColorsRead>(args)?;
    let (doc, _) = server.board_doc(read.board)?;
    if let Some(missing) = read.items.iter().flatten().find(|id| doc.item(**id).is_none()) {
        return Err(format!("item {missing} does not exist on this board"));
    }
    let roots: Vec<Id> = match read.items {
        Some(items) => items,
        None => doc.items.iter().filter(|item| item.frame.is_none() && item.group.is_none()).map(|item| item.id).collect(),
    };
    let colors: Vec<Value> = fc_core::selection_colors::collect(&doc, &roots)
        .into_iter()
        .map(|entry| {
            let [red, green, blue, alpha] = entry.color.0;
            let hex = format!("#{red:02X}{green:02X}{blue:02X}");
            serde_json::json!({ "color": entry.color, "hex": hex, "opacity": f32::from(alpha) / 255.0, "uses": entry.uses })
        })
        .collect();
    to_json(serde_json::json!({ "colors": colors }))
}
