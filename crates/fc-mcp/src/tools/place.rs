//! Tools for placing and sizing items relative to others (`Command::Place`): create the next item, scale items
//! together, match sizes. Plus `items_find`, the query behind "select by kind or label".

use super::{Desc, Tool, kind_tool, parse, to_json};
use fc_core::place::{PlaceCommand, PlaceMatchSize, PlaceNext, PlaceScale};
use fc_core::select::{self, ItemsFind};

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("place_next", Place, PlaceCommand::Next, PlaceNext),
        kind_tool!("place_scale", Place, PlaceCommand::Scale, PlaceScale),
        kind_tool!("place_match_size", Place, PlaceCommand::MatchSize, PlaceMatchSize),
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
