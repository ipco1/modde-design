//! Tools for arranging items relative to each other and converting them (`Command::Arrange`): align, distribute,
//! auto layouts, swap, make room, wrap in a wall, bulk connect and disconnect, convert.

use super::{Desc, Tool, kind_tool, parse, to_json};
use fc_core::arrange::selection::{self, DesignSelection};
use fc_core::arrange::tidy::reflow::{SmartEdit, SmartReflow};
use fc_core::arrange::tidy::{SmartSelectionRead, smart_selection};
use fc_core::arrange::{
    ArrangeCommand, ItemsAlign, ItemsConnect, ItemsConvert, ItemsDisconnect, ItemsDistribute, ItemsLayout,
    ItemsMakeRoom, ItemsSwap, ItemsTidy, ItemsWrap,
};
use fc_core::Command;
use schemars::JsonSchema;
use serde::Deserialize;

#[derive(Deserialize, JsonSchema)]
struct TidyArgs {
    #[serde(flatten)]
    tidy: ItemsTidy,
    /// Edit one layer inside the explicit smart selection, preserving visual order and track spacing.
    #[serde(default)]
    edit: Option<SmartEdit>,
}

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
            desc: Desc::Schema("Reads the visual order and gap of a free Design row, column or regular grid."),
            schema: || schemars::schema_for!(SmartSelectionRead),
            run: |server, args| {
                let query = parse::<SmartSelectionRead>(args)?;
                let (doc, _) = server.board_doc(query.board)?;
                let smart = smart_selection(&doc, &query.items).map_err(|error| error.0)?;
                let flow = smart.as_ref().map(|selection| selection.flow);
                let smart = smart.map(|selection| serde_json::json!({
                    "order": selection.order, "gap": selection.gap,
                }));
                Ok(serde_json::json!({ "smart": smart, "flow": flow }))
            },
        },
        kind_tool!("arrange_align", Arrange, ArrangeCommand::Align, ItemsAlign),
        kind_tool!("arrange_distribute", Arrange, ArrangeCommand::Distribute, ItemsDistribute),
        kind_tool!("arrange_layout", Arrange, ArrangeCommand::Layout, ItemsLayout),
        Tool {
            name: "arrange_tidy",
            desc: Desc::Schema("Tidies or respaces a free Design selection, reorders a slot, or edits a layer with reflow."),
            schema: || schemars::schema_for!(TidyArgs),
            run: |server, args| {
                let TidyArgs { tidy, edit } = parse(args)?;
                let arrange = match edit {
                    Some(_) if tidy.gap.is_some() || tidy.reorder.is_some() => {
                        return Err("apply smart edit separately from gap and reorder".into());
                    }
                    Some(edit) => ArrangeCommand::SmartReflow(SmartReflow { board: tidy.board, items: tidy.items, edit }),
                    None => ArrangeCommand::Tidy(tidy),
                };
                server.apply(Command::Arrange(arrange)).and_then(to_json)
            },
        },
        kind_tool!("arrange_smart_reflow", Arrange, ArrangeCommand::SmartReflow, SmartReflow),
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
        ArrangeCommand::SmartReflow(_) => "arrange_smart_reflow",
        ArrangeCommand::Swap(_) => "arrange_swap",
        ArrangeCommand::MakeRoom(_) => "arrange_make_room",
        ArrangeCommand::Wrap(_) => "arrange_wrap",
        ArrangeCommand::Connect(_) => "arrange_connect",
        ArrangeCommand::Disconnect(_) => "arrange_disconnect",
        ArrangeCommand::Convert(_) => "arrange_convert",
    }
}
