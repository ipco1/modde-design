//! Tools for a board as a whole: its settings and moving items to another board (`Command::Board`).

use super::{Tool, kind_tool};
use fc_core::board::{BoardCommand, BoardMoveItems};
use fc_core::board_settings::BoardUpdate;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("board_update", Board, BoardCommand::Update, BoardUpdate),
        kind_tool!("board_move_items", Board, BoardCommand::MoveItems, BoardMoveItems),
    ]
}

/// MCP tool name of a board command.
pub(super) fn tool_name(cmd: &BoardCommand) -> &'static str {
    match cmd {
        BoardCommand::Update(_) => "board_update",
        BoardCommand::MoveItems(_) => "board_move_items",
    }
}
