//! Tools for pages (the spec's Document, DR5.3): the edit, replacing one section, reads of what the page editor shows (outline,
//! analysis, export), and opening the editor in the running app.

use super::{Desc, Tool, kind_tool, parse, to_json};
use crate::Server;
use fc_core::kinds::PageCommand;
use fc_core::kinds::page::analysis::{self, WritingAnalysis};
use fc_core::kinds::page::export::{self, ExportFormat};
use fc_core::kinds::page::{self, OutlineEntry, Page, PageOpen, PageSectionReplace, PageUpdate};
use fc_core::remote::{Request, ViewCommand};
use fc_core::{BoardId, Id, ItemKind};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Which page to read.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct PageReadArgs {
    pub board: BoardId,
    pub item: Id,
}

/// What the page editor's side panels show for one page.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct PageReport {
    pub title: String,
    /// Words a reader sees, as on the card.
    pub word_count: usize,
    /// The page's address: an internal link that opens it from any rich text.
    pub link: String,
    /// Headings, top to bottom (the Outline tab).
    pub outline: Vec<OutlineEntry>,
    /// Words, sentences, readability and hard sentences (the Analysis tab).
    pub analysis: WritingAnalysis,
    /// The Notes tab, as Markdown. Not part of the text.
    pub side_notes: String,
}

/// Which page to export, and how.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct PageExportArgs {
    pub board: BoardId,
    pub item: Id,
    /// `markdown` (default) or `plain_text`.
    #[serde(default)]
    pub format: ExportFormat,
}

/// One exported page.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct PageExported {
    /// The file name the app suggests when saving.
    pub file_name: String,
    pub text: String,
}

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("page_update", Page, PageCommand::Update, PageUpdate),
        kind_tool!("page_section_replace", Page, PageCommand::SectionReplace, PageSectionReplace),
        Tool {
            name: "page_read",
            desc: Desc::Hand(
                "Reads what the page editor shows next to a page's text: its outline from the headings, the writing \
                 analysis (words, sentences, readability, hard sentences with their line), the side notes and the \
                 page's link. The text itself is the page's `content` in board_read.",
            ),
            schema: || schemars::schema_for!(PageReadArgs),
            run: |server, args| {
                let args = parse::<PageReadArgs>(args)?;
                let page = read_page(server, args.board, args.item)?;
                to_json(report(&page, args.board, args.item))
            },
        },
        Tool {
            name: "page_export",
            desc: Desc::Hand(
                "Exports a page as Markdown or plain text, like the page editor's Export menu: the title, then the \
                 text (side notes stay out). Returns the text and a suggested file name; write the file yourself if \
                 needed.",
            ),
            schema: || schemars::schema_for!(PageExportArgs),
            run: |server, args| {
                let args = parse::<PageExportArgs>(args)?;
                let page = read_page(server, args.board, args.item)?;
                let exported = PageExported {
                    file_name: export::file_name(&page, args.format),
                    text: export::export(&page, args.format),
                };
                to_json(exported)
            },
        },
        Tool {
            name: "page_open",
            desc: Desc::Hand(
                "Live mode only: opens a page in the app's large editor, docked beside the board or full screen, like \
                 double-clicking its card. Leave out `item` to close the editor.",
            ),
            schema: || schemars::schema_for!(PageOpen),
            run: |server, args| {
                let view = ViewCommand::PageOpen(parse::<PageOpen>(args)?);
                server.live_only(&Request::View { view })
            },
        },
    ]
}

/// MCP tool name of a page command.
pub(super) fn tool_name(cmd: &PageCommand) -> &'static str {
    match cmd {
        PageCommand::Update(_) => "page_update",
        PageCommand::SectionReplace(_) => "page_section_replace",
    }
}

/// The page `item` on `board`, from the running app when there is one.
fn read_page(server: &mut Server, board: BoardId, item: Id) -> Result<Page, String> {
    let (doc, _is_live) = server.board_doc(board)?;
    match doc.item(item).map(|found| &found.kind) {
        Some(ItemKind::Page(page)) => Ok(page.clone()),
        Some(other) => Err(format!("item {item} is a {}, not a page", other.label())),
        None => Err(format!("item {item} does not exist on board {board}")),
    }
}

fn report(page: &Page, board: BoardId, item: Id) -> PageReport {
    PageReport {
        title: page.title.clone(),
        word_count: page.word_count(),
        link: page::page_link(board, item),
        outline: page::outline(&page.content),
        analysis: analysis::analyze(&page.content),
        side_notes: page.side_notes.clone(),
    }
}
