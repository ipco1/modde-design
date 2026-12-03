//! Tools for pages (the spec's Document, DR5.3): the edit, replacing one section, reads of what the page editor shows (outline,
//! analysis, export), and opening the editor in the running app.

use super::{Desc, Tool, kind_tool, parse, to_json};
use crate::Server;
use fc_core::kinds::PageCommand;
use fc_core::kinds::page::analysis::{self, WritingAnalysis};
use fc_core::kinds::page::export::{self, ExportFormat};
use fc_core::kinds::page::{self, OutlineEntry, Page, PageOpen, PageSectionReplace, PageUpdate, PageVideoInsert};
use fc_core::query::BoardView;
use fc_core::remote::{Request, ViewCommand};
use fc_core::{BoardId, Id, ItemKind};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;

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
    /// `markdown` (default), `plain_text`, `word` (a .docx file) or `pdf`. Word and PDF are files: they need `path`.
    #[serde(default)]
    pub format: ExportFormat,
    /// Absolute path of the file to write. Its folder must exist. Optional for Markdown and plain text, whose text
    /// is also returned; required for Word and PDF.
    #[serde(default)]
    pub path: Option<String>,
    /// Replace the file at `path` when it already exists. Default false: an existing file is an error. Files inside
    /// the project folder are never written.
    #[serde(default)]
    pub overwrite: bool,
}

/// One exported page.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct PageExported {
    /// The file name the app suggests when saving.
    pub file_name: String,
    /// The text, for Markdown and plain text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The file written, when `path` was given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_to: Option<String>,
    /// Size of the file (or of the text) in bytes.
    pub bytes: usize,
    /// PDF only: how many different characters the PDF's fonts lack (CJK, Arabic, emoji). They print as empty
    /// boxes; Word keeps them. Left out when none.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub missing_glyphs: usize,
    /// PDF only: which characters (up to a dozen) and what to do about them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Several pages of one board as one zip, each page its own file named after its title (the canvas's "Export
/// pages" on a selection of page cards).
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct PagesExportArgs {
    pub board: BoardId,
    /// The page cards to export, in this order. Empty: every page on the board, in the board's order.
    #[serde(default)]
    pub items: Vec<Id>,
    /// The format of each file in the zip: `markdown` (default), `plain_text`, `word` or `pdf`.
    #[serde(default)]
    pub format: ExportFormat,
    /// Absolute path of the zip to write. Its folder must exist; the file must not exist unless `overwrite` is
    /// true, and it can't be inside the project folder.
    pub path: String,
    /// Replace the file at `path` when it already exists. Default false.
    #[serde(default)]
    pub overwrite: bool,
}

/// The zip a `pages_export` wrote.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct PagesExported {
    pub saved_to: String,
    pub pages: usize,
    pub bytes: usize,
    /// PDF only: how many different characters the PDFs' fonts lack in any page. Left out when none.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub missing_glyphs: usize,
    /// PDF only: which characters (up to a dozen) and what to do about them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

fn is_zero(count: &usize) -> bool {
    *count == 0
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
        kind_tool!("page_video_insert", Page, PageCommand::VideoInsert, PageVideoInsert),
        Tool {
            name: "page_export",
            desc: Desc::Hand(
                "Exports a page like the page editor's Export menu: the title, then the text (side notes stay out). \
                 Markdown and plain text come back as text; Word (.docx) and PDF are files, written to `path`. Give \
                 `path` for any format to also write the file.",
            ),
            schema: || schemars::schema_for!(PageExportArgs),
            run: page_export,
        },
        Tool {
            name: "pages_export",
            desc: Desc::Hand(
                "Exports several pages of a board as one zip (Markdown, plain text, Word or PDF files named after \
                 the pages' titles), like the canvas's Export pages on selected page cards. Leave `items` empty \
                 for every page on the board.",
            ),
            schema: || schemars::schema_for!(PagesExportArgs),
            run: pages_export,
        },        Tool {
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
        PageCommand::VideoInsert(_) => "page_video_insert",
    }
}

fn page_export(server: &mut Server, args: Value) -> Result<Value, String> {
    let args = parse::<PageExportArgs>(args)?;
    let path = args.path.as_deref().map(|path| output_file(path, "path", server.root(), args.overwrite)).transpose()?;
    if path.is_none() && !args.format.is_text() {
        return Err(format!("a {} export is a file: give `path`", args.format.extension()));
    }
    let view = board_view(server, args.board)?;
    let page = page_in(&view, args.board, args.item)?;
    let file = export::export_file(&page, args.format, &view.project.colors);
    let bytes = file.bytes;
    let saved_to = path.map(|path| write_file(&path, &bytes)).transpose()?;
    let text = if args.format.is_text() { Some(export::export(&page, args.format)) } else { None };
    to_json(PageExported {
        file_name: export::file_name(&page, args.format),
        text,
        saved_to,
        bytes: bytes.len(),
        missing_glyphs: file.missing_characters.len(),
        note: export::missing_characters_note(&file.missing_characters),
    })
}

fn pages_export(server: &mut Server, args: Value) -> Result<Value, String> {
    let args = parse::<PagesExportArgs>(args)?;
    let path = output_file(&args.path, "path", server.root(), args.overwrite)?;
    let view = board_view(server, args.board)?;
    let pages = if args.items.is_empty() {
        view.items
            .iter()
            .filter_map(|item| if let ItemKind::Page(page) = &item.kind { Some(page.clone()) } else { None })
            .collect()
    } else {
        args.items.iter().map(|item| page_in(&view, args.board, *item)).collect::<Result<Vec<Page>, String>>()?
    };
    if pages.is_empty() {
        return Err(format!("board {} has no pages", args.board));
    }
    let refs: Vec<&Page> = pages.iter().collect();
    let zipped = export::export_zip(&refs, args.format, &view.project.colors).map_err(|error| error.to_string())?;
    let saved_to = write_file(&path, &zipped.bytes)?;
    to_json(PagesExported {
        saved_to,
        pages: pages.len(),
        bytes: zipped.bytes.len(),
        missing_glyphs: zipped.missing_characters.len(),
        note: export::missing_characters_note(&zipped.missing_characters),
    })
}

/// The board as the running app shows it, or as saved: its items and the project's colours.
pub(super) fn board_view(server: &mut Server, board: BoardId) -> Result<BoardView, String> {
    let view = server.query(&Request::Read { board }, |ws| {
        let view = fc_core::query::board_read(ws, board).ok_or_else(|| format!("board {board} does not exist"))?;
        to_json(view)
    })?;
    serde_json::from_value(view).map_err(|error| format!("unexpected board view: {error}"))
}

fn page_in(view: &BoardView, board: BoardId, item: Id) -> Result<Page, String> {
    match view.items.iter().find(|found| found.id == item).map(|found| &found.kind) {
        Some(ItemKind::Page(page)) => Ok(page.clone()),
        Some(other) => Err(format!("item {item} is a {}, not a page", other.label())),
        None => Err(format!("item {item} does not exist on board {board}")),
    }
}

/// Where an agent may write an export: an absolute path (`~` expanded) in a folder that exists, outside the
/// project folder (which holds `workspace.json` and the assets), and not over an existing file unless `overwrite`.
pub(super) fn output_file(
    path: &str,
    argument: &str,
    project_root: &std::path::Path,
    overwrite: bool,
) -> Result<PathBuf, String> {
    let path = crate::media::expand_tilde(path);
    if !path.is_absolute() {
        return Err(format!("{argument} must be an absolute path"));
    }
    let (Some(folder), Some(file_name)) = (path.parent(), path.file_name()) else {
        return Err(format!("{argument} must name a file: {}", path.display()));
    };
    // Resolve `..` and links first, so a path can't reach the project folder by another way in.
    let folder = folder.canonicalize().map_err(|_| format!("the folder of {} does not exist", path.display()))?;
    let root = project_root.canonicalize().unwrap_or_else(|_| project_root.to_path_buf());
    let target = folder.join(file_name);
    let resolved = target.canonicalize().unwrap_or_else(|_| target.clone());
    if resolved.starts_with(&root) {
        return Err(format!("{argument} is inside the project folder; choose a folder outside it"));
    }
    if target.is_dir() {
        return Err(format!("{} is a folder, not a file", path.display()));
    }
    if target.exists() && !overwrite {
        return Err(format!("{} already exists: pass `overwrite: true` to replace it", path.display()));
    }
    Ok(path)
}

/// Writes `bytes` to `path` and returns the path as text.
fn write_file(path: &std::path::Path, bytes: &[u8]) -> Result<String, String> {
    std::fs::write(path, bytes).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(path.display().to_string())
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
