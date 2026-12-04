//! A Notion export on a board (DR14.3.4): the zip Notion writes for "Export ▸ Markdown & CSV" becomes pages, tables,
//! pictures and files, with the boards Notion's page tree calls for.
//!
//! What the export looks like. Notion's help page "Export your content" says a page exports as Markdown, a full-page
//! database as CSV with a Markdown file per row, sub-pages as separate files (in folders unless "Create folders for
//! subpages" is off), callouts as HTML. The file names are not in that page: this reader is written from the exports
//! Notion produces, where a page is `Title <32 hex>.md`, its sub-pages and attachments sit in a folder named like the
//! page (`Title <32 hex>/`), a database is `Name <32 hex>.csv` (and a `…_all.csv` with every column) next to a folder
//! `Name/` of one Markdown file per row, images are linked with a percent-encoded path relative to the page
//! (`![](Title%20<id>/photo.png)`) and pages link to each other the same way (`[Other](Other%20<id>.md)`). A name with
//! no id (a flat export) works too. No real export was available to test against, only fixtures built to that shape.
//!
//! The work is split in two so the slow half stays off the screen thread:
//! - [`read`] opens the zip, builds the tree and copies every attachment into `assets/` (blocking, for a worker);
//! - [`place`] turns the tree into commands through a caller's `apply` (the app's `dispatch`, MCP's `server.apply`),
//!   so a Notion import is made of the commands every other action uses and travels like them.
//!
//! A page with sub-pages, a table or attachments becomes a board of its own (named like the page, holding the page, the
//! tables, the attachments and its sub-pages); a page alone is one page card on the board above it. A database folder
//! with no page of its own is a board too. Page-to-page links lose their link markup and keep their text (the
//! target's new address isn't known until it is placed); a picture the page shows becomes a picture card next to the
//! page instead of an inline image, because a page holds text only.
//!
//! The HTML export is not read (it has no structure beyond the file names), and a zip that holds another zip (Notion
//! splits big exports) must be unpacked first: both are refused with a message saying what to do. Every limit is
//! below ([`MAX_ENTRIES`], [`MAX_PATH_DEPTH`], [`MAX_ATTACHMENT_BYTES`], [`MAX_TOTAL_BYTES`]).
//!
//! Milanote's exports are not here: its help pages describe the formats (Markdown, Word, text, PDF, PNG, a zip of the
//! board's files) but not a structure to read back, and a Milanote Markdown file or Word file is already a page
//! through `document_import`.

use super::document::{self, DocumentError, MAX_PAGE_TEXT_BYTES};
use crate::assets::{self, AssetError, Imported, ImportedAsset, MediaKind};
use crate::command::{self, BoardCreate, Command, ItemCreate, Outcome};
use crate::kinds::Page;
use crate::kinds::table::csv::MAX_CSV_BYTES;
use crate::kinds::table::{Table, TableCommand, TableCsvImport};
use crate::math::{Aabb, V2, v2};
use crate::model::{Id, ItemKind};
use crate::workspace::{BoardId, BoardKind};
use std::collections::{HashMap, HashSet};
use std::io::Read as _;
use std::path::{Path, PathBuf};

/// Entries in one export. A workspace of a few thousand pages with their pictures is the largest this reads.
pub const MAX_ENTRIES: usize = 50_000;
/// Folders deep a path may go. Notion nests a sub-page one folder per level; a path deeper than this is skipped.
pub const MAX_PATH_DEPTH: usize = 32;
/// Largest attachment copied into the project (bytes). Over it, the file is skipped with its name in the report.
// ponytail: 512 MB is my call: an export holds pictures and PDFs; a bigger video is one drop away.
pub const MAX_ATTACHMENT_BYTES: u64 = 512 * 1024 * 1024;
/// Largest sum of the attachments one import copies (bytes), against a zip that claims thousands of big files.
// ponytail: 4 GB is my call, about a full phone's photos.
pub const MAX_TOTAL_BYTES: u64 = 4 * 1024 * 1024 * 1024;
/// Attachments up to this size are copied through memory; bigger ones go through a temporary file.
const IN_MEMORY_BYTES: u64 = 16 * 1024 * 1024;
/// Length of the id Notion adds to every name.
const NOTION_ID_LENGTH: usize = 32;
/// Width of a picture card made from an attachment (world units), like a dropped image's.
const PICTURE_WIDTH: f32 = 280.0;

/// What a Notion export holds, ready to place on a board.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NotionImport {
    /// The export's top level: its pages and folders go straight on the board the import targets.
    pub root: NotionNode,
    /// Everything that was left out, each with its reason. Written for the user and the agent.
    pub skipped: Vec<String>,
}

/// A page, a folder, or a page with its folder: what Notion keeps under one name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NotionNode {
    /// The name without Notion's id: the board's name when this node becomes one.
    pub title: String,
    pub page: Option<Page>,
    /// The database exports (CSV) that belong to this node.
    pub tables: Vec<NotionTable>,
    /// The attachments, already copied into `assets/`.
    pub files: Vec<Imported>,
    pub children: Vec<NotionNode>,
}

/// A database export: its name and the CSV text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NotionTable {
    pub title: String,
    pub csv: String,
}

impl NotionNode {
    /// Cards this node holds without counting its children.
    fn own_cards(&self) -> usize {
        usize::from(self.page.is_some()) + self.tables.len() + self.files.len()
    }

    fn is_empty(&self) -> bool {
        self.own_cards() == 0 && self.children.is_empty()
    }
}

// ---------------------------------------------------------------------------------------------
// Reading the zip

/// A file of the zip: its place in the zip and its folders and name.
struct Listed {
    index: usize,
    path: Vec<String>,
    size: u64,
}

/// Opens the Notion export at `path`, builds its tree and copies its attachments into `assets_dir`. Blocking.
pub fn read(path: &Path, assets_dir: &Path) -> Result<NotionImport, String> {
    let file = std::fs::File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut zip = zip::ZipArchive::new(std::io::BufReader::new(file))
        .map_err(|error| format!("not a zip file ({error}). Export from Notion as Markdown & CSV and pick the .zip"))?;
    if zip.len() > MAX_ENTRIES {
        return Err(format!("the export has more than {MAX_ENTRIES} files"));
    }
    let mut skipped = Vec::new();
    let listed = list(&mut zip, &mut skipped)?;
    let tree = Tree::build(&listed);
    let all_files: HashSet<Vec<String>> = listed.iter().map(|file| file.path.clone()).collect();
    let mut reader = Reader { zip, listed: &listed, all_files, assets_dir, remaining_bytes: MAX_TOTAL_BYTES, skipped };
    let root = reader.node(&tree, 0);
    Ok(NotionImport { root, skipped: reader.skipped })
}

/// The files of the zip (folders and the junk a Mac adds are left out), and why a zip can't be read at all.
fn list(zip: &mut zip::ZipArchive<std::io::BufReader<std::fs::File>>, skipped: &mut Vec<String>) -> Result<Vec<Listed>, String> {
    let mut listed = Vec::new();
    let mut zips = 0usize;
    let mut html = 0usize;
    for index in 0..zip.len() {
        let entry = zip.by_index_raw(index).map_err(|error| error.to_string())?;
        if entry.is_dir() {
            continue;
        }
        // A name that isn't valid text can't be matched to a link in a page, so it can't be read either.
        let Ok(name) = entry.name().map(|name| name.into_owned()) else { continue };
        let Some(path) = clean_path(&name) else { continue };
        let Some(file_name) = path.last() else { continue };
        if file_name == ".DS_Store" || path[0] == "__MACOSX" {
            continue;
        }
        match extension(file_name).as_str() {
            "zip" => zips += 1,
            "html" | "htm" => html += 1,
            _ => {}
        }
        listed.push(Listed { index, path, size: entry.size() });
    }
    if listed.is_empty() {
        return Err("the zip is empty".into());
    }
    if zips == listed.len() {
        return Err("this zip only holds other zips (Notion splits a big export in parts): unpack it and pick the \
                    zip inside, one part at a time"
            .into());
    }
    let has_markdown = listed.iter().any(|file| matches!(extension_of(file).as_str(), "md" | "csv"));
    if !has_markdown {
        let reason = if html > 0 {
            "it is Notion's HTML export, which is not read: export again as Markdown & CSV"
        } else {
            "it has no Markdown or CSV files: is it a Notion export (Markdown & CSV)?"
        };
        return Err(reason.into());
    }
    if html > 0 {
        skipped.push(format!("{html} HTML files (export as Markdown & CSV to import those)"));
    }
    Ok(listed)
}

/// A zip entry's name as folders and file name; `None` for a name that leaves the export (`..`, absolute).
fn clean_path(name: &str) -> Option<Vec<String>> {
    let mut path = Vec::new();
    for part in name.replace('\\', "/").split('/') {
        match part {
            "" | "." => {}
            ".." => return None,
            part => path.push(part.to_owned()),
        }
    }
    (!path.is_empty() && path.len() <= MAX_PATH_DEPTH).then_some(path)
}

fn extension(file_name: &str) -> String {
    Path::new(file_name).extension().map(|extension| extension.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn extension_of(file: &Listed) -> String {
    file.path.last().map(|name| extension(name)).unwrap_or_default()
}

/// The file name without its extension.
fn stem(file_name: &str) -> &str {
    Path::new(file_name).file_stem().and_then(|stem| stem.to_str()).unwrap_or(file_name)
}

/// `Title <32 hex>` as `Title`; a name without Notion's id as it is.
fn without_id(name: &str) -> &str {
    let name = name.trim();
    let bytes = name.as_bytes();
    let cut = bytes.len().saturating_sub(NOTION_ID_LENGTH + 1);
    let has_id = bytes.len() > NOTION_ID_LENGTH
        && bytes[cut] == b' '
        && bytes[cut + 1..].iter().all(|byte| byte.is_ascii_hexdigit());
    if has_id { name[..cut].trim_end() } else { name }
}

/// The pages, folders and files of an export as a tree, by folder.
struct Tree {
    nodes: Vec<RawNode>,
}

#[derive(Default)]
struct RawNode {
    title: String,
    /// The Markdown file of the page, as an index into the listed files.
    page: Option<usize>,
    tables: Vec<usize>,
    files: Vec<usize>,
    children: Vec<usize>,
}

impl Tree {
    /// Files each page into its folder: `A <id>.md` and the folder `A <id>/` are one node, the folder of a database
    /// (no page of its own) is a node too, and attachments belong to the node of their folder.
    fn build(listed: &[Listed]) -> Tree {
        let mut tree = Tree { nodes: vec![RawNode::default()] };
        let mut by_key: HashMap<Vec<String>, usize> = HashMap::from([(Vec::new(), 0)]);
        let all: HashSet<&[String]> = listed.iter().map(|file| file.path.as_slice()).collect();
        let mut csvs = Vec::new();
        for (at, file) in listed.iter().enumerate() {
            let (folder, name) = file.path.split_at(file.path.len() - 1);
            let name = &name[0];
            match extension(name).as_str() {
                "md" => {
                    let node = tree.node_for(&mut by_key, &[folder, &[stem(name).to_owned()]].concat());
                    tree.nodes[node].page = Some(at);
                }
                "csv" => {
                    // `Name <id>_all.csv` repeats `Name <id>.csv` with every column: the first one is enough.
                    let twin = name.strip_suffix("_all.csv").map(|base| [folder, &[format!("{base}.csv")]].concat());
                    if twin.is_some_and(|twin| all.contains(twin.as_slice())) {
                        continue;
                    }
                    csvs.push(at);
                }
                "html" | "htm" => {}
                _ => {
                    let node = tree.node_for(&mut by_key, folder);
                    tree.nodes[node].files.push(at);
                }
            }
        }
        // A database's CSV goes with the folder of its rows (named like it, with or without Notion's id), else
        // with the folder it lies in.
        for at in csvs {
            let (folder, name) = listed[at].path.split_at(listed[at].path.len() - 1);
            let base = stem(&name[0]).trim_end_matches("_all");
            let own = [folder, &[base.to_owned()]].concat();
            let plain = [folder, &[without_id(base).to_owned()]].concat();
            let node = match by_key.get(&own).or_else(|| by_key.get(&plain)) {
                Some(&node) => node,
                None => tree.node_for(&mut by_key, folder),
            };
            tree.nodes[node].tables.push(at);
        }
        for node in 0..tree.nodes.len() {
            let mut children = std::mem::take(&mut tree.nodes[node].children);
            children.sort_by_key(|&child| tree.nodes[child].title.to_lowercase());
            tree.nodes[node].children = children;
        }
        tree
    }

    /// The node at `key` (folders from the top, the last one the node's own name), made with its parents when it
    /// is new.
    fn node_for(&mut self, by_key: &mut HashMap<Vec<String>, usize>, key: &[String]) -> usize {
        if let Some(&node) = by_key.get(key) {
            return node;
        }
        let Some((name, parent_key)) = key.split_last() else { return 0 };
        let parent = self.node_for(by_key, parent_key);
        let node = self.nodes.len();
        self.nodes.push(RawNode { title: without_id(name).to_owned(), ..RawNode::default() });
        self.nodes[parent].children.push(node);
        by_key.insert(key.to_vec(), node);
        node
    }
}

/// Reads the files of an export, with what is left of the budgets.
struct Reader<'a> {
    zip: zip::ZipArchive<std::io::BufReader<std::fs::File>>,
    listed: &'a [Listed],
    all_files: HashSet<Vec<String>>,
    assets_dir: &'a Path,
    remaining_bytes: u64,
    skipped: Vec<String>,
}

impl Reader<'_> {
    /// The node `at` of `tree` with everything under it.
    fn node(&mut self, tree: &Tree, at: usize) -> NotionNode {
        let raw = &tree.nodes[at];
        let mut node = NotionNode { title: raw.title.clone(), ..NotionNode::default() };
        if let Some(page) = raw.page {
            node.page = self.page(&raw.title, page);
        }
        for &table in &raw.tables {
            node.tables.extend(self.table(table));
        }
        for &file in &raw.files {
            node.files.extend(self.attachment(file));
        }
        for &child in &tree.nodes[at].children {
            let built = self.node(tree, child);
            if !built.is_empty() {
                node.children.push(built);
            }
        }
        node
    }

    fn page(&mut self, title: &str, at: usize) -> Option<Page> {
        let file = &self.listed[at];
        let name = file.path.join("/");
        if file.size > MAX_PAGE_TEXT_BYTES as u64 {
            self.skipped.push(format!("{name}: it is too large for a page"));
            return None;
        }
        let bytes = self.bytes(file.index, MAX_PAGE_TEXT_BYTES as u64)?;
        let text = String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
        let folder = &file.path[..file.path.len() - 1];
        let cleaned = clean_links(&text, folder, &self.all_files);
        match document::page_from_markdown(&format!("{title}.md"), cleaned.as_bytes()) {
            Ok(page) => Some(page),
            // A page with a title and nothing else is a real Notion page: keep it, empty.
            Err(DocumentError::Empty) => Some(Page { title: title.to_owned(), ..Page::default() }),
            Err(error) => {
                self.skipped.push(format!("{name}: {error}"));
                None
            }
        }
    }

    fn table(&mut self, at: usize) -> Option<NotionTable> {
        let file = &self.listed[at];
        let name = file.path.join("/");
        if file.size > MAX_CSV_BYTES as u64 {
            self.skipped.push(format!("{name}: the table is over {} MB", MAX_CSV_BYTES / (1024 * 1024)));
            return None;
        }
        let bytes = self.bytes(file.index, MAX_CSV_BYTES as u64)?;
        let csv = String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}').to_owned();
        let title = without_id(stem(file.path.last()?)).to_owned();
        Some(NotionTable { title, csv })
    }

    /// An attachment copied into `assets/`, as the card it becomes.
    fn attachment(&mut self, at: usize) -> Option<Imported> {
        let file = &self.listed[at];
        let name = file.path.last()?.clone();
        let display = file.path.join("/");
        if file.size > MAX_ATTACHMENT_BYTES {
            self.skipped.push(format!("{display}: it is over {} MB", MAX_ATTACHMENT_BYTES / (1024 * 1024)));
            return None;
        }
        if file.size > self.remaining_bytes {
            self.skipped.push(format!("{display}: the import already copied {} GB", MAX_TOTAL_BYTES >> 30));
            return None;
        }
        self.remaining_bytes -= file.size;
        let imported = if file.size <= IN_MEMORY_BYTES {
            let bytes = self.bytes(file.index, MAX_ATTACHMENT_BYTES)?;
            assets::import_any_bytes(self.assets_dir, &bytes, &name)
        } else {
            self.import_large(file.index, &name)
        };
        match imported {
            Ok(imported) => Some(imported),
            Err(error) => {
                self.skipped.push(format!("{display}: {}", asset_reason(&error)));
                None
            }
        }
    }

    /// A big attachment copied out of the zip into a temporary folder (under its own name, which the card shows),
    /// then into `assets/`.
    fn import_large(&mut self, index: usize, name: &str) -> Result<Imported, AssetError> {
        let folder = TempFolder::new()?;
        let target = folder.0.join(name);
        let mut entry = self.zip.by_index(index).map_err(|error| AssetError::Io(std::io::Error::other(error)))?;
        let mut out = std::fs::File::create(&target)?;
        std::io::copy(&mut (&mut entry).take(MAX_ATTACHMENT_BYTES + 1), &mut out)?;
        drop(out);
        assets::import_any_file(self.assets_dir, &target)
    }

    /// The bytes of entry `index`, at most `max`. A zip's stated size can lie, so the read is capped too.
    fn bytes(&mut self, index: usize, max: u64) -> Option<Vec<u8>> {
        let mut entry = self.zip.by_index(index).ok()?;
        let mut bytes = Vec::new();
        (&mut entry).take(max + 1).read_to_end(&mut bytes).ok()?;
        if bytes.len() as u64 > max {
            return None;
        }
        Some(bytes)
    }
}

fn asset_reason(error: &AssetError) -> String {
    match error {
        AssetError::Unsupported(_) => "it is not a file".to_owned(),
        AssetError::Io(_) | AssetError::TooLarge { .. } => error.to_string(),
    }
}

/// A folder in the temp directory, removed when dropped.
struct TempFolder(PathBuf);

impl TempFolder {
    fn new() -> std::io::Result<TempFolder> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let number = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let name = format!("fc-notion-{}-{}-{number}", std::process::id(), crate::author::unix_ms_now());
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&folder)?;
        Ok(TempFolder(folder))
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        // Leftovers in the temp folder are clutter only; the import doesn't depend on them.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// ---------------------------------------------------------------------------------------------
// Links inside a page

/// What a link in a page becomes.
enum LinkFate {
    Keep,
    /// The link's text only.
    LabelOnly,
    /// Nothing: the link is a picture that became a card.
    Remove,
}

/// `text` with the links to other files of the export taken out (see the module docs). `folder` is the folder of the
/// page, which the links are relative to; `files` are the paths in the zip. Code blocks are left alone.
fn clean_links(text: &str, folder: &[String], files: &HashSet<Vec<String>>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut is_in_fence = false;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            is_in_fence = !is_in_fence;
        }
        if is_in_fence || !line.contains("](") {
            out.push_str(line);
            continue;
        }
        out.push_str(&rewrite_line(line, |is_image, target| {
            let Some(found) = resolve(folder, target) else { return LinkFate::Keep };
            if !files.contains(&found) {
                return LinkFate::Keep;
            }
            if is_image { LinkFate::Remove } else { LinkFate::LabelOnly }
        }));
    }
    out
}

/// The path in the zip a relative link points at, or `None` for a web address or a path out of the export.
fn resolve(folder: &[String], target: &str) -> Option<Vec<String>> {
    let target = target.trim();
    let is_outside = target.contains("://") || target.starts_with(['#', '/']) || target.starts_with("mailto:");
    if target.is_empty() || is_outside {
        return None;
    }
    let mut path = folder.to_vec();
    for part in percent_decode(target).split('/') {
        match part {
            "" | "." => {}
            ".." => {
                path.pop()?;
            }
            part => path.push(part.to_owned()),
        }
    }
    Some(path)
}

/// `%20` and its kind as the characters they stand for. A malformed escape stays as written.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = |byte: u8| (byte as char).to_digit(16);
        let escaped = (bytes[at] == b'%' && at + 2 < bytes.len())
            .then(|| hex(bytes[at + 1]).zip(hex(bytes[at + 2])))
            .flatten();
        match escaped {
            Some((high, low)) => {
                out.push((high * 16 + low) as u8);
                at += 3;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// One line with each `[label](target)` and `![alt](target)` replaced as `decide` says.
fn rewrite_line(line: &str, mut decide: impl FnMut(bool, &str) -> LinkFate) -> String {
    let mut out = String::with_capacity(line.len());
    let mut done = 0;
    while let Some(found) = line[done..].find("](") {
        let label_end = done + found;
        let target_start = label_end + 2;
        let (Some(label_start), Some(target_len)) =
            (label_start(&line[done..label_end]).map(|at| done + at), closing_parenthesis(&line[target_start..]))
        else {
            out.push_str(&line[done..target_start]);
            done = target_start;
            continue;
        };
        let target_end = target_start + target_len;
        let is_image = label_start > done && line.as_bytes()[label_start - 1] == b'!';
        let link_start = if is_image { label_start - 1 } else { label_start };
        out.push_str(&line[done..link_start]);
        let target = line[target_start..target_end].split_whitespace().next().unwrap_or("");
        match decide(is_image, target) {
            LinkFate::Keep => out.push_str(&line[link_start..=target_end]),
            LinkFate::LabelOnly => out.push_str(&line[label_start + 1..label_end]),
            LinkFate::Remove => {}
        }
        done = target_end + 1;
    }
    out.push_str(&line[done..]);
    out
}

/// Where the `[` that opens the label ending at the end of `before` is, if there is one.
fn label_start(before: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (at, byte) in before.bytes().enumerate().rev() {
        match byte {
            b']' => depth += 1,
            b'[' if depth == 0 => return Some(at),
            b'[' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Where the `)` that closes a link's address is, counting the parentheses inside it.
fn closing_parenthesis(after: &str) -> Option<usize> {
    let mut depth = 1usize;
    for (at, byte) in after.bytes().enumerate() {
        match byte {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(at);
                }
            }
            _ => {}
        }
    }
    None
}

// ---------------------------------------------------------------------------------------------
// Placing the tree

/// What [`place`] made.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Placed {
    /// The items on the target board, in the order they were made (a board card counts as one).
    pub items: Vec<Id>,
    /// Every board made for a page with sub-pages or a folder, top ones first.
    pub boards: Vec<BoardId>,
    pub pages: usize,
    pub tables: usize,
    pub files: usize,
    /// Cards that could not be made, each with the reason.
    pub failed: Vec<String>,
}

/// One card or board a node adds to its board.
enum Card<'a> {
    Page(&'a Page),
    Table(&'a NotionTable),
    File(&'a Imported),
    Board(&'a NotionNode),
}

impl Card<'_> {
    fn size(&self) -> V2 {
        match self {
            Card::Page(page) => command::default_size(&ItemKind::Page((*page).clone())),
            Card::Table(_) => command::default_size(&ItemKind::Table(Table::default())),
            Card::File(imported) => file_size(imported),
            Card::Board(_) => command::default_size(&ItemKind::BoardRef { board: 0 }),
        }
    }
}

fn file_size(imported: &Imported) -> V2 {
    match imported {
        Imported::Media(asset) => media_size(asset),
        Imported::File(_) => crate::kinds::file::imported_card_size(&crate::kinds::file::imported_card(imported).0),
    }
}

fn media_size(asset: &ImportedAsset) -> V2 {
    match asset.size {
        Some((width, height)) if width > 0 && height > 0 => v2(PICTURE_WIDTH, PICTURE_WIDTH * height as f32 / width as f32),
        _ if asset.kind == MediaKind::Video => v2(PICTURE_WIDTH, PICTURE_WIDTH * 9.0 / 16.0),
        _ => v2(PICTURE_WIDTH, PICTURE_WIDTH * 3.0 / 4.0),
    }
}

/// Puts the export on `board` through `apply`, right of `origin` (the free spot of the board for the top level;
/// boards made on the way start at the origin of their own canvas). One failed card is reported in
/// [`Placed::failed`] and the rest go on.
pub fn place(
    import: &NotionImport,
    board: BoardId,
    origin: V2,
    apply: &mut dyn FnMut(Command) -> Result<Outcome, String>,
) -> Placed {
    let mut placed = Placed::default();
    place_node(&import.root, board, origin, apply, &mut placed, true);
    placed
}

fn place_node(
    node: &NotionNode,
    board: BoardId,
    origin: V2,
    apply: &mut dyn FnMut(Command) -> Result<Outcome, String>,
    placed: &mut Placed,
    is_top: bool,
) {
    let mut cards: Vec<Card> = Vec::new();
    cards.extend(node.page.iter().map(Card::Page));
    cards.extend(node.tables.iter().map(Card::Table));
    cards.extend(node.files.iter().map(Card::File));
    for child in &node.children {
        cards.push(single_card(child).unwrap_or(Card::Board(child)));
    }
    let sizes: Vec<V2> = cards.iter().map(Card::size).collect();
    let start = Aabb::from_points(origin - v2(document::BESIDE_GAP, 0.0), origin);
    let centers = document::beside(start, &sizes);
    for (card, center) in cards.iter().zip(centers) {
        let made = match card {
            Card::Page(page) => place_page(page, board, center, apply, placed),
            Card::Table(table) => place_table(table, board, center, apply, placed),
            Card::File(imported) => place_file(imported, board, center, apply, placed),
            Card::Board(child) => place_board(child, board, center, apply, placed),
        };
        if is_top {
            placed.items.extend(made);
        }
    }
}

/// The one card a node is when it holds nothing else: a page alone is a page card, not a board with one page.
fn single_card(node: &NotionNode) -> Option<Card<'_>> {
    if !node.children.is_empty() || node.own_cards() != 1 {
        return None;
    }
    if let Some(page) = &node.page {
        return Some(Card::Page(page));
    }
    if let Some(table) = node.tables.first() {
        return Some(Card::Table(table));
    }
    node.files.first().map(Card::File)
}

fn create(board: BoardId, kind: ItemKind, center: V2, name: Option<String>, size: Option<V2>) -> Command {
    Command::ItemCreate(ItemCreate { board, kind, pos: Some(center), size, name, wall: None, index: None })
}

fn place_page(
    page: &Page,
    board: BoardId,
    center: V2,
    apply: &mut dyn FnMut(Command) -> Result<Outcome, String>,
    placed: &mut Placed,
) -> Vec<Id> {
    let name = Some(page.title.clone()).filter(|title| !title.is_empty());
    let items = created(apply(create(board, ItemKind::Page(page.clone()), center, name, None)), &page.title, placed);
    placed.pages += items.len();
    items
}

fn place_table(
    table: &NotionTable,
    board: BoardId,
    center: V2,
    apply: &mut dyn FnMut(Command) -> Result<Outcome, String>,
    placed: &mut Placed,
) -> Vec<Id> {
    let kind = ItemKind::Table(Table { title: table.title.clone(), ..Table::default() });
    let items = created(apply(create(board, kind, center, Some(table.title.clone()), None)), &table.title, placed);
    let Some(&item) = items.first() else { return items };
    let import = TableCsvImport { board, item, csv: table.csv.clone(), ..TableCsvImport::default() };
    // A table the CSV doesn't fit (too many columns) stays on the board, empty, with its name.
    if let Err(reason) = apply(Command::Table(TableCommand::CsvImport(import))) {
        placed.failed.push(format!("{}: the table's rows were not imported ({reason})", table.title));
    }
    placed.tables += 1;
    items
}

fn place_file(
    imported: &Imported,
    board: BoardId,
    center: V2,
    apply: &mut dyn FnMut(Command) -> Result<Outcome, String>,
    placed: &mut Placed,
) -> Vec<Id> {
    let (kind, name) = crate::kinds::file::imported_card(imported);
    let items = created(apply(create(board, kind, center, Some(name.clone()), Some(file_size(imported)))), &name, placed);
    placed.files += items.len();
    items
}

fn place_board(
    node: &NotionNode,
    board: BoardId,
    center: V2,
    apply: &mut dyn FnMut(Command) -> Result<Outcome, String>,
    placed: &mut Placed,
) -> Vec<Id> {
    let make = BoardCreate {
        parent: board,
        name: node.title.clone(),
        kind: BoardKind::Board,
        at: Some(center),
        wall: None,
        index: None,
    };
    let outcome = match apply(Command::BoardCreate(make)) {
        Ok(outcome) => outcome,
        Err(reason) => {
            placed.failed.push(format!("{}: {reason}", node.title));
            return Vec::new();
        }
    };
    let Some(&new_board) = outcome.boards.first() else { return Vec::new() };
    placed.boards.push(new_board);
    place_node(node, new_board, V2::ZERO, apply, placed, false);
    outcome.items
}

/// The ids a create made; a refusal goes to [`Placed::failed`].
fn created(result: Result<Outcome, String>, name: &str, placed: &mut Placed) -> Vec<Id> {
    match result {
        Ok(outcome) => outcome.items,
        Err(reason) => {
            placed.failed.push(format!("{name}: {reason}"));
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests;
