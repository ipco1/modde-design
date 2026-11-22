//! Tools for map cards (DR5.10).

use super::{Desc, Tool, kind_tool, parse};
use crate::web::{self, PreviewFetch};
use fc_core::kinds::MapCommand;
use fc_core::kinds::map::MapUpdate;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("map_update", Map, MapCommand::Update, MapUpdate),
        Tool {
            name: "map_preview_fetch",
            desc: Desc::Hand(
                "Fetches a map card's place again, like \"Refresh map\" in the inspector: follows a short maps link \
                 to read the place's name and coordinates, and stores a picture of the map around it \
                 (OpenStreetMap). Fields already set stay as they are; the picture is made again.",
            ),
            schema: || schemars::schema_for!(PreviewFetch),
            run: |server, args| web::map_preview_fetch(server, parse::<PreviewFetch>(args)?),
        },
    ]
}

/// MCP tool name of a map command.
pub(super) fn tool_name(cmd: &MapCommand) -> &'static str {
    match cmd {
        MapCommand::Update(_) => "map_update",
    }
}
