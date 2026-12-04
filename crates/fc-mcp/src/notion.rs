//! `notion_import` (DR14.3.4): a Notion export (Markdown & CSV zip) becomes pages, tables, pictures and files, with a
//! board for each page that has sub-pages. The app's canvas menu "Import Notion export…" does the same.
//!
//! The reading and the placing are fc-core's (`items::paste_text::notion`), so the app and an agent get the same
//! boards. Every card is made by the commands the canvas uses (`ItemCreate`, `BoardCreate`, `TableCommand`); they
//! share one agent turn, so one undo takes the import back.

use crate::Server;
use crate::documents::file_source;
use crate::media::MediaFile;
use fc_core::command::{self, Command};
use fc_core::items::paste_text::notion::{self, Placed};
use fc_core::{BoardId, V2, project};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Imports a Notion export onto a board: the `.zip` Notion writes for Export ▸ Markdown & CSV (with or without
/// "include subpages", "create folders for subpages"). Each page is a page card; a page with sub-pages, attachments
/// or a database becomes a board of its own with its page, tables (a database's CSV), pictures and files, and its
/// sub-pages. Links between pages keep their text only; pictures become picture cards. Notion's HTML export, and an
/// export split in several zips, are refused with what to do. Returns the new items on `board`, the new boards,
/// counts, and what was `skipped` (not read) or `failed` (not made), each with its reason.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NotionImport {
    pub board: BoardId,
    /// The zip: `{"path": "/abs/Export.zip"}` or `{"base64": "...", "name": "Export.zip"}`.
    pub file: MediaFile,
    /// Top-left corner of the first card. Default: right of the board's content.
    #[serde(default)]
    pub at: Option<V2>,
}

pub fn import(server: &mut Server, args: NotionImport) -> Result<Value, String> {
    let (doc, _) = server.board_doc(args.board)?;
    let source = file_source(&args.file)?;
    if !source.name.to_lowercase().ends_with(".zip") {
        return Err(format!("{} is not a .zip: export from Notion as Markdown & CSV", source.name));
    }
    let assets_dir = project::assets_dir(server.root());
    let import = notion::read(&source.path, &assets_dir).map_err(|reason| format!("{}: {reason}", source.name))?;
    let origin = args.at.unwrap_or_else(|| command::free_spot(&doc));
    let placed = notion::place(&import, args.board, origin, &mut |command: Command| server.apply(command));
    if placed.items.is_empty() && placed.boards.is_empty() {
        let why = placed.failed.first().or(import.skipped.first()).map_or("it holds no pages", String::as_str);
        return Err(format!("{}: nothing was imported ({why})", source.name));
    }
    Ok(summary(&placed, import.skipped))
}

fn summary(placed: &Placed, skipped: Vec<String>) -> Value {
    json!({
        "items": placed.items,
        "boards": placed.boards,
        "pages": placed.pages,
        "tables": placed.tables,
        "files": placed.files,
        "skipped": skipped,
        "failed": placed.failed,
    })
}
