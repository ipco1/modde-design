//! Tools for several items at once (`Command::Items`): creating many in one call, locking, copy and paste, pasting text and styles, synced
//! copies. `items_copy` is the read half of copy and paste: it returns the clip that `items_paste` takes.

use super::{Desc, Tool, kind_tool, parse, to_json};
use fc_core::items::clip::design::DesignPaste;
use fc_core::items::clip::design::properties::{PasteProperties, PropertyClip};
use fc_core::items::{
    Clip, ItemsCommand, ItemsCreate, ItemsLock, ItemsPaste, ItemsPasteStyle, ItemsPasteText, ItemsSyncedCopy, ItemsUnsync,
};
use fc_core::{BoardId, Id};
use schemars::JsonSchema;
use serde::Deserialize;

/// Arguments of `items_copy`.
#[derive(Deserialize, JsonSchema)]
struct CopyArgs {
    board: BoardId,
    items: Vec<Id>,
}

#[derive(Deserialize, JsonSchema)]
struct CopyProperties {
    board: BoardId,
    item: Id,
}

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("items_create", Items, ItemsCommand::Create, ItemsCreate),
        kind_tool!("items_lock", Items, ItemsCommand::Lock, ItemsLock),
        Tool {
            name: "items_copy",
            desc: Desc::Hand(
                "Copies items like Ctrl+C: returns a clip with the items, the cards of copied walls, the drawings \
                 stuck to them and the links between them. Pass it to `items_paste` to paste them on any board; for \
                 a cut, call `items_delete` after copying. Board cards are left out. Changes nothing.",
            ),
            schema: || schemars::schema_for!(CopyArgs),
            run: |server, args| {
                let args = parse::<CopyArgs>(args)?;
                let (doc, _) = server.board_doc(args.board)?;
                if let Some(missing) = args.items.iter().find(|id| doc.item(**id).is_none()) {
                    return Err(format!("item {missing} does not exist on board {}", args.board));
                }
                to_json(Clip::copy(&doc, &args.items))
            },
        },
        kind_tool!("items_paste", Items, ItemsCommand::Paste, ItemsPaste),
        kind_tool!("items_paste_text", Items, ItemsCommand::PasteText, ItemsPasteText),
        kind_tool!("items_paste_style", Items, ItemsCommand::PasteStyle, ItemsPasteStyle),
        kind_tool!("items_design_paste", Items, ItemsCommand::DesignPaste, DesignPaste),
        kind_tool!("items_paste_properties", Items, ItemsCommand::PasteProperties, PasteProperties),
        Tool {
            name: "items_copy_properties",
            desc: Desc::Hand("Copy a Design layer's properties as a payload for items_paste_properties. No OS clipboard access."),
            schema: || schemars::schema_for!(CopyProperties),
            run: |server, args| {
                let args = parse::<CopyProperties>(args)?;
                let (doc, _) = server.board_doc(args.board)?;
                to_json(PropertyClip::copy(&doc, args.item).map_err(|error| error.to_string())?)
            },
        },
        kind_tool!("items_synced_copy", Items, ItemsCommand::SyncedCopy, ItemsSyncedCopy),
        kind_tool!("items_unsync", Items, ItemsCommand::Unsync, ItemsUnsync),
    ]
}

/// MCP tool name of an items command.
pub(super) fn tool_name(cmd: &ItemsCommand) -> &'static str {
    match cmd {
        ItemsCommand::Create(_) => "items_create",
        ItemsCommand::Lock(_) => "items_lock",
        ItemsCommand::Paste(_) => "items_paste",
        ItemsCommand::PasteText(_) => "items_paste_text",
        ItemsCommand::PasteStyle(_) => "items_paste_style",
        ItemsCommand::DesignPaste(_) => "items_design_paste",
        ItemsCommand::PasteProperties(_) => "items_paste_properties",
        ItemsCommand::SyncedCopy(_) => "items_synced_copy",
        ItemsCommand::Unsync(_) => "items_unsync",
    }
}
