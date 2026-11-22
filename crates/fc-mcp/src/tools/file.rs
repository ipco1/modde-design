//! Tools for file cards (DR5.7): their command, plus importing and exporting files (`crate::files`).

use super::{Desc, Tool, kind_tool, parse};
use crate::files::{FileExport, FileImport};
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
