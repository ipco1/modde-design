//! The search index: every board's name and every item's words, as written and folded (`fold.rs`), with what the
//! filters need (kind, labels, assignees, who changed it and when).
//!
//! The index is rebuilt when the workspace changes, never per keystroke: [`SearchIndex::refresh`] walks the
//! workspace, hashes each item's raw texts and reparses only the items whose hash changed (rich text to plain words
//! is the slow part). A query (`rank.rs`) then scans the folded texts, which at the target load is a few megabytes.
//!
//! Memory: each text is kept twice (as written and folded). A heavy project (20 boards × 500 cards × ~300 bytes of
//! text) takes ~6 MB of text plus ~150 bytes per item, ~8 MB in all.

use super::extract::{FieldKind, Format, Names, RawField, raw_fields};
use super::fold::fold;
use crate::author::Stamp;
use crate::ids::{LabelId, PersonId};
use crate::model::{Document, Id, Item, ItemKind};
use crate::query::Crumb;
use crate::richtext;
use crate::workspace::{BoardId, BoardKind, Workspace};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

/// Longest text of one field that search covers (bytes). A longer page is searched in its first 256 KB, so one
/// huge pasted document can't hold megabytes of index twice.
pub const MAX_FIELD_BYTES: usize = 256 * 1024;

/// The words of every board and item of a workspace.
#[derive(Clone, Debug, Default)]
pub struct SearchIndex {
    boards: Vec<BoardEntry>,
}

/// One board: its name and its items.
#[derive(Clone, Debug)]
pub struct BoardEntry {
    pub board: BoardId,
    pub name: String,
    pub(crate) folded_name: String,
    /// "Project", "Board" or "Folder".
    pub kind: &'static str,
    /// The hidden board that holds a project's documents: its items are searched, but the board is not a result,
    /// since it has no canvas to open.
    pub is_documents: bool,
    /// The project it is in (itself for a project).
    pub project: BoardId,
    /// Project → … → this board.
    pub path: Vec<Crumb>,
    pub created: Option<Stamp>,
    pub changed: Option<Stamp>,
    pub items: Vec<ItemEntry>,
}

/// One item's words and filter data.
#[derive(Clone, Debug)]
pub struct ItemEntry {
    pub item: Id,
    /// The kind as the app names it ("Note", "Image", "To-do", ...).
    pub kind: &'static str,
    /// Hash of the raw texts the fields came from; equal hashes reuse the fields.
    source_hash: u64,
    pub fields: Vec<IndexedField>,
    /// Labels on the item and on its tickets.
    pub labels: Vec<LabelId>,
    /// People assigned to its tasks or tickets.
    pub assignees: Vec<PersonId>,
    pub created: Option<Stamp>,
    pub edited: Option<Stamp>,
    /// It has a description for search (`item_describe`).
    pub is_described: bool,
}

/// One searchable text of an item.
#[derive(Clone, Debug)]
pub struct IndexedField {
    pub kind: FieldKind,
    /// Plain words as a reader sees them (rich text without markup).
    pub text: String,
    pub(crate) folded: String,
}

impl SearchIndex {
    /// An index of `ws`. `open` is the board shown in the app with its document, when the workspace holds a stale
    /// copy of it (fc-app keeps the open board's document outside the workspace).
    pub fn build(ws: &Workspace, open: Option<(BoardId, &Document)>) -> SearchIndex {
        let mut index = SearchIndex::default();
        index.refresh(ws, open);
        index
    }

    /// Brings the index up to date with `ws`, reparsing only the items whose texts changed.
    pub fn refresh(&mut self, ws: &Workspace, open: Option<(BoardId, &Document)>) {
        let names = Names::of(ws);
        let mut previous: HashMap<BoardId, BoardEntry> =
            std::mem::take(&mut self.boards).into_iter().map(|entry| (entry.board, entry)).collect();
        for board in ws.boards.values() {
            let doc = match open {
                Some((open_board, open_doc)) if open_board == board.id => open_doc,
                _ => &board.doc,
            };
            let old_items = previous.remove(&board.id).map(|entry| entry.items).unwrap_or_default();
            let items = index_items(doc, &names, old_items);
            let is_project = board.parent.is_none();
            let entry = BoardEntry {
                board: board.id,
                name: board.name.clone(),
                folded_name: fold(&board.name),
                kind: board_kind_label(is_project, board.kind),
                is_documents: board.kind == BoardKind::Pages,
                project: ws.project_of(board.id),
                path: crumbs(ws, board.id),
                created: board.created.clone(),
                changed: board.changed.clone(),
                items,
            };
            self.boards.push(entry);
        }
    }

    pub fn boards(&self) -> &[BoardEntry] {
        &self.boards
    }

    pub fn board(&self, board: BoardId) -> Option<&BoardEntry> {
        self.boards.iter().find(|entry| entry.board == board)
    }

    /// Items indexed in every board.
    pub fn item_count(&self) -> usize {
        self.boards.iter().map(|entry| entry.items.len()).sum()
    }

    /// Bytes of text held (as written and folded), for the memory budget.
    pub fn text_bytes(&self) -> usize {
        let fields = self.boards.iter().flat_map(|entry| &entry.items).flat_map(|item| &item.fields);
        fields.map(|field| field.text.len() + field.folded.len()).sum()
    }
}

/// "Project", "Board" or "Folder": what the search results call a board.
pub fn board_kind_label(is_project: bool, kind: BoardKind) -> &'static str {
    match (is_project, kind) {
        (true, _) => "Project",
        (false, BoardKind::Board) => "Board",
        (false, BoardKind::Folder) => "Folder",
        (false, BoardKind::Design) => "Design space",
        (false, BoardKind::Pages) => "Documents",
    }
}

fn crumbs(ws: &Workspace, board: BoardId) -> Vec<Crumb> {
    let named = |id: BoardId| ws.board(id).map(|found| Crumb { id, name: found.name.clone() });
    ws.path(board).into_iter().filter_map(named).collect()
}

/// The entries of `doc`'s items, reusing the fields of `old` items whose texts didn't change.
fn index_items(doc: &Document, names: &Names, old: Vec<ItemEntry>) -> Vec<ItemEntry> {
    let mut old_by_id: HashMap<Id, ItemEntry> = old.into_iter().map(|entry| (entry.item, entry)).collect();
    let mut raw = Vec::new();
    let mut entries = Vec::with_capacity(doc.items.len());
    for item in doc.items.iter().filter(|item| !item.is_hidden) {
        raw.clear();
        raw_fields(item, names, &mut raw);
        let source_hash = hash_fields(item.kind.label(), &raw);
        let fields = match old_by_id.remove(&item.id) {
            Some(old_entry) if old_entry.source_hash == source_hash => old_entry.fields,
            _ => raw.iter().map(indexed_field).collect(),
        };
        entries.push(item_entry(item, source_hash, fields));
    }
    entries
}

fn hash_fields(kind: &str, raw: &[RawField]) -> u64 {
    let mut hasher = DefaultHasher::new();
    kind.hash(&mut hasher);
    raw.hash(&mut hasher);
    hasher.finish()
}

fn indexed_field(raw: &RawField) -> IndexedField {
    let mut text = match raw.format {
        Format::Plain => raw.text.to_owned(),
        Format::Rich => richtext::plain_text(raw.text),
    };
    truncate_at_char(&mut text, MAX_FIELD_BYTES);
    let folded = fold(&text);
    IndexedField { kind: raw.kind, text, folded }
}

fn truncate_at_char(text: &mut String, max_bytes: usize) {
    if text.len() <= max_bytes {
        return;
    }
    let mut end = max_bytes;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
}

fn item_entry(item: &Item, source_hash: u64, fields: Vec<IndexedField>) -> ItemEntry {
    let mut labels = item.labels.clone();
    let mut assignees = Vec::new();
    collect_people_and_labels(&item.kind, &mut labels, &mut assignees);
    ItemEntry {
        item: item.id,
        kind: item.kind.label(),
        source_hash,
        fields,
        labels,
        assignees,
        created: item.created.clone(),
        edited: item.edited.clone(),
        is_described: item.description.is_some(),
    }
}

/// Labels and assignees of the tasks and tickets inside an item.
fn collect_people_and_labels(kind: &ItemKind, labels: &mut Vec<LabelId>, assignees: &mut Vec<PersonId>) {
    match kind {
        ItemKind::Todo(list) => {
            for task in &list.tasks {
                add_missing(assignees, &task.assignees);
            }
        }
        ItemKind::Kanban(kanban) => {
            for ticket in &kanban.tickets {
                add_missing(assignees, &ticket.assignees);
                add_missing(labels, &ticket.labels);
            }
        }
        ItemKind::Ticket(ticket) => {
            add_missing(assignees, &ticket.assignees);
            add_missing(labels, &ticket.labels);
        }
        ItemKind::Note { .. }
        | ItemKind::Scene { .. }
        | ItemKind::Text { .. }
        | ItemKind::Rect { .. }
        | ItemKind::Ellipse
        | ItemKind::Path { .. }
        | ItemKind::Media { .. }
        | ItemKind::Wall { .. }
        | ItemKind::BoardRef { .. }
        | ItemKind::BoardShortcut { .. }
        | ItemKind::FramePreview(_)
        | ItemKind::GuideStep(_)
        | ItemKind::Frame(_)
        | ItemKind::FreeWall(_)
        | ItemKind::Zone(_)
        | ItemKind::Polygon(_)
        | ItemKind::Icon(_)
        | ItemKind::Group(_)
        | ItemKind::Page(_)
        | ItemKind::Bookmark(_)
        | ItemKind::Map(_)
        | ItemKind::File(_)
        | ItemKind::ImageStack(_)
        | ItemKind::Swatch(_)
        | ItemKind::Font(_)
        | ItemKind::Table(_)
        | ItemKind::Drawing(_)
        | ItemKind::Comment(_)
        | ItemKind::Audio(_) => {}
    }
}

/// Appends the values of `more` that `list` doesn't have yet.
fn add_missing<T: Copy + PartialEq>(list: &mut Vec<T>, more: &[T]) {
    for value in more {
        if !list.contains(value) {
            list.push(*value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v2;

    fn workspace_with_note(text: &str) -> (Workspace, BoardId, Id) {
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        let doc = &mut ws.board_mut(project).unwrap().doc;
        let note = doc.add_item(ItemKind::Note { text: text.into() }, v2(0.0, 0.0), v2(100.0, 100.0));
        (ws, project, note)
    }

    #[test]
    fn rich_text_is_indexed_as_plain_words() {
        let (ws, project, _) = workspace_with_note("**Bold** and [a link](https://x.y)");
        let index = SearchIndex::build(&ws, None);
        let board = index.board(project).unwrap();
        assert_eq!(board.items[0].fields[0].text, "Bold and a link");
        assert_eq!(board.kind, "Project");
    }

    #[test]
    fn a_refresh_reuses_unchanged_items_and_reads_changed_ones() {
        let (mut ws, project, note) = workspace_with_note("Old text");
        let mut index = SearchIndex::build(&ws, None);
        let doc = &mut ws.board_mut(project).unwrap().doc;
        if let ItemKind::Note { text } = &mut doc.item_mut(note).unwrap().kind {
            *text = "New text".into();
        }
        index.refresh(&ws, None);
        assert_eq!(index.board(project).unwrap().items[0].fields[0].text, "New text");
    }

    #[test]
    fn the_open_board_is_read_from_the_document_the_app_holds() {
        let (ws, project, _) = workspace_with_note("In the workspace");
        let mut open = Document::default();
        open.add_item(ItemKind::Note { text: "On screen".into() }, v2(0.0, 0.0), v2(100.0, 100.0));
        let index = SearchIndex::build(&ws, Some((project, &open)));
        assert_eq!(index.board(project).unwrap().items[0].fields[0].text, "On screen");
    }

    #[test]
    fn a_huge_field_is_cut_at_the_budget() {
        let (ws, _, _) = workspace_with_note(&"é".repeat(MAX_FIELD_BYTES));
        let index = SearchIndex::build(&ws, None);
        assert!(index.text_bytes() <= 2 * MAX_FIELD_BYTES);
        assert_eq!(index.item_count(), 1);
    }
}
