//! Tools for placing and sizing items relative to others (`Command::Place`): create the next item, scale items
//! together, match sizes. Plus `items_find`, the query behind "select by kind or label", and `place_find_space`,
//! the free spot an agent asks for before it places something itself.

use super::{Desc, Tool, kind_tool, parse, to_json};
use fc_core::math::V2;
use fc_core::place::{self, PlaceCommand, PlaceMatchSize, PlaceNext, PlaceScale, Side};
use fc_core::select::{self, ItemsFind};
use fc_core::{BoardId, Id};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Finds a free spot for an item of `size` on a board, without overlapping anything: beside `near` on `side`
/// (further along that side when the spot is taken), or right of the board's content without `near`. Changes
/// nothing; pass the answer's `pos` to `item_create`. `items_create` does the same on its own for items without
/// `pos`.
#[derive(Debug, Deserialize, JsonSchema)]
struct FindSpaceArgs {
    board: BoardId,
    /// Width and height of the item to place (world units).
    size: V2,
    /// The item to place it beside.
    #[serde(default)]
    near: Option<Id>,
    /// Which side of `near`. Default: right.
    #[serde(default)]
    side: Side,
}

/// A free spot, as an item centre and its box's top-left corner.
#[derive(Debug, Serialize)]
struct FreeSpot {
    pos: V2,
    top_left: V2,
}

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("place_next", Place, PlaceCommand::Next, PlaceNext),
        kind_tool!("place_scale", Place, PlaceCommand::Scale, PlaceScale),
        kind_tool!("place_match_size", Place, PlaceCommand::MatchSize, PlaceMatchSize),
        Tool {
            name: "place_find_space",
            desc: Desc::Schema("Finds a free spot on a board."),
            schema: || schemars::schema_for!(FindSpaceArgs),
            run: |server, args| {
                let find = parse::<FindSpaceArgs>(args)?;
                let is_positive = |value: f32| value.is_finite() && value > 0.0;
                if !is_positive(find.size.x) || !is_positive(find.size.y) {
                    return Err("size must be positive".into());
                }
                let (doc, _) = server.board_doc(find.board)?;
                let pos = match find.near {
                    Some(near) => {
                        let Some(item) = doc.item(near) else {
                            return Err(format!("item {near} does not exist on board {}", find.board));
                        };
                        place::free_spot_near(&doc, doc.transform_at(item, 0.0).aabb(), find.size, find.side)
                    }
                    None => fc_core::command::free_spot(&doc) + find.size * 0.5,
                };
                to_json(FreeSpot { pos, top_left: pos - find.size * 0.5 })
            },
        },
        Tool {
            name: "items_find",
            desc: Desc::Schema("Lists the items of a board by kind or label."),
            schema: || schemars::schema_for!(ItemsFind),
            run: |server, args| {
                let find = parse::<ItemsFind>(args)?;
                let (doc, _) = server.board_doc(find.board)?;
                to_json(select::find_items(&doc, find.kind.as_deref(), find.label))
            },
        },
    ]
}

/// MCP tool name of a place command.
pub(super) fn tool_name(cmd: &PlaceCommand) -> &'static str {
    match cmd {
        PlaceCommand::Next(_) => "place_next",
        PlaceCommand::Scale(_) => "place_scale",
        PlaceCommand::MatchSize(_) => "place_match_size",
    }
}
