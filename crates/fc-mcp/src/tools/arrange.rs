//! Tools for arranging items relative to each other and converting them (`Command::Arrange`): align, distribute,
//! auto layouts, swap, make room, wrap in a wall, bulk connect and disconnect, convert.

use super::{Tool, kind_tool};
use fc_core::arrange::{
    ArrangeCommand, ItemsAlign, ItemsConnect, ItemsConvert, ItemsDisconnect, ItemsDistribute, ItemsLayout,
    ItemsMakeRoom, ItemsSwap, ItemsWrap,
};

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("arrange_align", Arrange, ArrangeCommand::Align, ItemsAlign),
        kind_tool!("arrange_distribute", Arrange, ArrangeCommand::Distribute, ItemsDistribute),
        kind_tool!("arrange_layout", Arrange, ArrangeCommand::Layout, ItemsLayout),
        kind_tool!("arrange_swap", Arrange, ArrangeCommand::Swap, ItemsSwap),
        kind_tool!("arrange_make_room", Arrange, ArrangeCommand::MakeRoom, ItemsMakeRoom),
        kind_tool!("arrange_wrap", Arrange, ArrangeCommand::Wrap, ItemsWrap),
        kind_tool!("arrange_connect", Arrange, ArrangeCommand::Connect, ItemsConnect),
        kind_tool!("arrange_disconnect", Arrange, ArrangeCommand::Disconnect, ItemsDisconnect),
        kind_tool!("arrange_convert", Arrange, ArrangeCommand::Convert, ItemsConvert),
    ]
}

/// MCP tool name of an arrange command.
pub(super) fn tool_name(cmd: &ArrangeCommand) -> &'static str {
    match cmd {
        ArrangeCommand::Align(_) => "arrange_align",
        ArrangeCommand::Distribute(_) => "arrange_distribute",
        ArrangeCommand::Layout(_) => "arrange_layout",
        ArrangeCommand::Swap(_) => "arrange_swap",
        ArrangeCommand::MakeRoom(_) => "arrange_make_room",
        ArrangeCommand::Wrap(_) => "arrange_wrap",
        ArrangeCommand::Connect(_) => "arrange_connect",
        ArrangeCommand::Disconnect(_) => "arrange_disconnect",
        ArrangeCommand::Convert(_) => "arrange_convert",
    }
}
