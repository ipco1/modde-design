//! Tools for free walls (DR7.1, `Command::FreeWall`) and zone frames (DR7.6, `Command::Zone`). A zone is created
//! with `item_create` and kind `{"Zone": {}}`; both are renamed with `item_update` `title`. The next free wall in a
//! sequence is `place_next` on a free wall.

use super::kind_tool;
use fc_core::kinds::free_wall::{FreeWallCollapse, FreeWallCreate, FreeWallThemeApply, FreeWallUpdate};
use fc_core::kinds::zone::ZoneMove;
use fc_core::kinds::{FreeWallCommand, ZoneCommand};

pub(super) fn tools() -> Vec<super::Tool> {
    vec![
        kind_tool!("free_wall_create", FreeWall, FreeWallCommand::Create, FreeWallCreate),
        kind_tool!("free_wall_collapse", FreeWall, FreeWallCommand::Collapse, FreeWallCollapse),
        kind_tool!("free_wall_update", FreeWall, FreeWallCommand::Update, FreeWallUpdate),
        kind_tool!("free_wall_theme", FreeWall, FreeWallCommand::Theme, FreeWallThemeApply),
        kind_tool!("zone_move", Zone, ZoneCommand::Move, ZoneMove),
    ]
}

/// MCP tool name of a free wall command.
pub(super) fn free_wall_tool_name(cmd: &FreeWallCommand) -> &'static str {
    match cmd {
        FreeWallCommand::Create(_) => "free_wall_create",
        FreeWallCommand::Collapse(_) => "free_wall_collapse",
        FreeWallCommand::Update(_) => "free_wall_update",
        FreeWallCommand::Theme(_) => "free_wall_theme",
    }
}

/// MCP tool name of a zone command.
pub(super) fn zone_tool_name(cmd: &ZoneCommand) -> &'static str {
    match cmd {
        ZoneCommand::Move(_) => "zone_move",
    }
}
