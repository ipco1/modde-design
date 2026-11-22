//! Tools for rich text by structure (DR6): tick a checklist box, open or close a toggle, and read a text's lines.
//! Writing new text is `item_update` (`text`) for notes and headings, `page_update` (`content`) for pages.

use super::{Desc, Tool, kind_tool, parse, to_json};
use fc_core::richtext::command::{self, RichTextCheckToggle, RichTextFoldToggle};
use fc_core::richtext::RichTextCommand;
use fc_core::{BoardId, Id};
use schemars::JsonSchema;
use serde::Deserialize;

/// Which item's rich text to read.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
pub struct RichTextReadArgs {
    pub board: BoardId,
    pub item: Id,
}

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("rich_text_check_toggle", RichText, RichTextCommand::CheckToggle, RichTextCheckToggle),
        kind_tool!("rich_text_fold_toggle", RichText, RichTextCommand::FoldToggle, RichTextFoldToggle),
        Tool {
            name: "rich_text_read",
            desc: Desc::Hand(
                "Reads the rich text of a note, heading or page: its Markdown source, the text without markup, the \
                 word count, the parsed tree, and every source line with its kind (heading, check, toggle, ...) and \
                 whether a check is ticked or a toggle open, like reading the card.",
            ),
            schema: || schemars::schema_for!(RichTextReadArgs),
            run: |server, args| {
                let args = parse::<RichTextReadArgs>(args)?;
                // Live mode reads the app's board, so the text is what the user sees right now.
                let (doc, _) = server.board_doc(args.board)?;
                let item = doc.item(args.item).ok_or_else(|| format!("item {} does not exist", args.item))?;
                let read = command::read(&item.kind).ok_or_else(|| format!("item {} has no rich text", args.item))?;
                to_json(read)
            },
        },
    ]
}

/// MCP tool name of a rich text command.
pub(super) fn tool_name(cmd: &RichTextCommand) -> &'static str {
    match cmd {
        RichTextCommand::CheckToggle(_) => "rich_text_check_toggle",
        RichTextCommand::FoldToggle(_) => "rich_text_fold_toggle",
    }
}
