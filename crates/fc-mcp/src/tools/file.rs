//! Tools for file cards (DR5.7): their command, plus importing and exporting files (`crate::files`).

use super::{Desc, Tool, kind_tool, parse};
use crate::documents::DocumentImport;
use crate::file_text::FileReadText;
use crate::files::{FileExport, FileImport};
use crate::notion::NotionImport;
use fc_core::kinds::file::FileUpdate;
use fc_core::kinds::FileCommand;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("file_update", File, FileCommand::Update, FileUpdate),
        Tool {
            name: "file_import",
            desc: Desc::Schema("Imports any files onto a board, like dropping them."),
            schema: || schemars::schema_for!(FileImport),
            run: |server, args| crate::files::import(server, parse::<FileImport>(args)?),
        },
        Tool {
            name: "document_import",
            desc: Desc::Schema("Imports a PDF, Word or Markdown document as a page, cards or page images."),
            schema: || schemars::schema_for!(DocumentImport),
            run: |server, args| crate::documents::import(server, parse::<DocumentImport>(args)?),
        },
        Tool {
            name: "notion_import",
            desc: Desc::Schema("Imports a Notion export (Markdown & CSV zip) as pages, tables, pictures and boards."),
            schema: || schemars::schema_for!(NotionImport),
            run: |server, args| crate::notion::import(server, parse::<NotionImport>(args)?),
        },
        Tool {
            name: "file_read_text",
            desc: Desc::Schema("Reads the text of a PDF, Word, Excel, CSV, HTML or text file, or a web page."),
            schema: || schemars::schema_for!(FileReadText),
            run: |server, args| crate::file_text::read(server, parse::<FileReadText>(args)?),
        },
        Tool {
            name: "file_export",
            desc: Desc::Schema("Saves a copy of a card's file."),
            schema: || schemars::schema_for!(FileExport),
            run: |server, args| crate::files::export(server, parse::<FileExport>(args)?),
        },
    ]
}

/// MCP tool name of a file command.
pub(super) fn tool_name(cmd: &FileCommand) -> &'static str {
    match cmd {
        FileCommand::Update(_) => "file_update",
    }
}
