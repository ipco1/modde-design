//! Tools for arranging items relative to each other and converting them (`Command::Arrange`): align, distribute,
//! auto layouts, swap, make room, wrap in a wall, bulk connect and disconnect, convert.

use super::{Desc, Tool, kind_tool, parse};
use fc_core::arrange::selection::{self, DesignSelection};
use fc_core::arrange::tidy::{SmartSelectionRead, smart_selection};
use fc_core::arrange::{
    ArrangeCommand, ItemsAlign, ItemsConnect, ItemsConvert, ItemsDisconnect, ItemsDistribute, ItemsLayout,
    ItemsMakeRoom, ItemsSwap, ItemsTidy, ItemsWrap,
};

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "design_selection_find",
            desc: Desc::Schema("Finds the layers selected by Design's Select submenu."),
            schema: || schemars::schema_for!(DesignSelection),
            run: |server, args| {
                let query = parse::<DesignSelection>(args)?;
                let (doc, _) = server.board_doc(query.board)?;
                let items = selection::find(&doc, &query.items, query.rule).map_err(|error| error.0)?;
                Ok(serde_json::json!({ "items": items }))
            },
        },
        Tool {
            name: "arrange_smart_read",
            desc: Desc::Schema("Reads the visual order and gap of an aligned Design selection."),
            schema: || schemars::schema_for!(SmartSelectionRead),
            run: |server, args| {
                let query = parse::<SmartSelectionRead>(args)?;
                let (doc, _) = server.board_doc(query.board)?;
                let smart = smart_selection(&doc, &query.items).map_err(|error| error.0)?;
                Ok(serde_json::json!({ "smart": smart }))
            },
        },
        kind_tool!("arrange_align", Arrange, ArrangeCommand::Align, ItemsAlign),
        kind_tool!("arrange_distribute", Arrange, ArrangeCommand::Distribute, ItemsDistribute),
        kind_tool!("arrange_layout", Arrange, ArrangeCommand::Layout, ItemsLayout),
        kind_tool!("arrange_tidy", Arrange, ArrangeCommand::Tidy, ItemsTidy),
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
        ArrangeCommand::Tidy(_) => "arrange_tidy",
        ArrangeCommand::Swap(_) => "arrange_swap",
        ArrangeCommand::MakeRoom(_) => "arrange_make_room",
        ArrangeCommand::Wrap(_) => "arrange_wrap",
        ArrangeCommand::Connect(_) => "arrange_connect",
        ArrangeCommand::Disconnect(_) => "arrange_disconnect",
        ArrangeCommand::Convert(_) => "arrange_convert",
    }
}
