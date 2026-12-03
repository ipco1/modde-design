//! Convert items into another kind (DR4.17): note ↔ page, page → notes by headings, notes → page, notes ↔ to-do,
//! table → kanban.
//!
//! The first item (in reading order) is converted in place: it keeps its id, its links, its wall slot, labels and
//! who created it. Items merged into it are deleted, and their links and stuck drawings move to it. Items split out
//! of it are new cards placed after it: in its wall, or in a row to its right.
//!
//! Text moves as Markdown (DR6). A page's title and a to-do's title travel as a `# ` heading on the first note, and
//! a first-line heading becomes the title on the way back, so a round trip keeps both.

use super::{DEFAULT_GAP, check_exist, index_by_id, reading_sequence};
use crate::author::Stamp;
use crate::command::{CommandError, Outcome, default_size};
use crate::ids::ColumnId;
use crate::kinds::table::ColumnKind;
use crate::kinds::todo::MAX_INDENT;
use crate::kinds::{self, Kanban, KanbanColumn, Page, Table, TableColumn, Task, Ticket, TodoList};
use crate::math::v2;
use crate::model::{Document, Id, ItemKind};
use crate::richtext::{self, Block, BlockKind, HeadingLevel, RichText, Span, lines::LineKind};
use crate::wall;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Words past which the app suggests turning a note into a page (DR5.1.3).
// ponytail: 150 words is about a full note card at the default size; the spec gives no number.
pub const PAGE_SUGGESTION_WORDS: usize = 150;

/// Turns items into another kind (context menu Convert). What converts into what:
/// - `page`: one or more notes become one page, joined in reading order. A first-line heading becomes its title.
/// - `note`: one page becomes one note; its title becomes a `# ` heading.
/// - `notes`: one page becomes one note per heading section, or one to-do list becomes one note per task.
/// - `todo`: one or more notes become one to-do list, one task per line; checklist lines keep their state.
/// - `kanban`: one table becomes a kanban whose columns are the values of its status column.
///
/// Returns the resulting items, the converted one first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsConvert {
    pub board: BoardId,
    pub items: Vec<Id>,
    pub to: ConvertTarget,
    /// `kanban` only: the table column whose values become the kanban columns. Default: the first column of type
    /// status, or else the first column named "Status".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_column: Option<ColumnId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConvertTarget {
    Page,
    Note,
    Notes,
    Todo,
    Kanban,
}

/// Whether a note is long enough that the app suggests turning it into a page (DR5.1.3).
pub fn suggests_page(note_text: &str) -> bool {
    richtext::plain_text(note_text).split_whitespace().count() > PAGE_SUGGESTION_WORDS
}

/// What a selection can become: the targets [`ItemsConvert`] accepts for items of these kinds.
pub fn targets_for(kinds: &[&ItemKind]) -> Vec<ConvertTarget> {
    let are_all_notes = !kinds.is_empty() && kinds.iter().all(|kind| matches!(kind, ItemKind::Note { .. }));
    if are_all_notes {
        return vec![ConvertTarget::Page, ConvertTarget::Todo];
    }
    match kinds {
        [ItemKind::Page(_)] => vec![ConvertTarget::Note, ConvertTarget::Notes],
        [ItemKind::Todo(_)] => vec![ConvertTarget::Notes],
        [ItemKind::Table(_)] => vec![ConvertTarget::Kanban],
        _ => Vec::new(),
    }
}

pub(super) fn apply(doc: &mut Document, convert: &ItemsConvert, stamp: &Stamp) -> Result<Outcome, CommandError> {
    let index = index_by_id(doc);
    check_exist(&index, &convert.items)?;
    let sequence = reading_sequence(doc, &index, &convert.items);
    let Some(&first) = sequence.first() else { return Err(CommandError("convert needs at least one item".into())) };
    let kinds: Vec<&ItemKind> = sequence.iter().map(|id| &doc.items[index[id]].kind).collect();
    if !targets_for(&kinds).contains(&convert.to) {
        let found: Vec<&str> = kinds.iter().map(|kind| kind.label()).collect();
        let message = format!("can't convert {} into {:?}; see the tool description", found.join(", "), convert.to);
        return Err(CommandError(message));
    }
    let items = match convert.to {
        ConvertTarget::Page => notes_to_page(doc, &sequence),
        ConvertTarget::Note => page_to_note(doc, first),
        ConvertTarget::Notes => split_into_notes(doc, first, stamp)?,
        ConvertTarget::Todo => notes_to_todo(doc, &sequence, stamp)?,
        ConvertTarget::Kanban => table_to_kanban(doc, first, convert.status_column, stamp)?,
    };
    wall::layout(doc);
    Ok(Outcome { items, ..Default::default() })
}

// ------------------------------------------------------------------ notes and pages

fn notes_to_page(doc: &mut Document, sequence: &[Id]) -> Vec<Id> {
    let texts: Vec<String> = sequence.iter().map(|id| note_text(doc, *id)).collect();
    let (title, content) = split_title(&texts.join("\n\n"));
    let page = Page { title, content, ..Default::default() };
    replace_kind(doc, sequence[0], ItemKind::Page(page));
    merge_into(doc, sequence[0], &sequence[1..]);
    vec![sequence[0]]
}

fn page_to_note(doc: &mut Document, page: Id) -> Vec<Id> {
    let Some(ItemKind::Page(page_data)) = item_kind(doc, page) else { return Vec::new() };
    let text = with_title(&page_data.title, &page_data.content);
    replace_kind(doc, page, ItemKind::Note { text });
    vec![page]
}

fn split_into_notes(doc: &mut Document, source: Id, stamp: &Stamp) -> Result<Vec<Id>, CommandError> {
    let texts = match item_kind(doc, source) {
        Some(ItemKind::Page(page)) => page_sections(&page),
        Some(ItemKind::Todo(list)) => task_notes(&list),
        _ => Vec::new(),
    };
    let Some((first_text, rest)) = texts.split_first() else {
        return Err(CommandError(format!("item {source} has no text to split into notes")));
    };
    replace_kind(doc, source, ItemKind::Note { text: first_text.clone() });
    let new_kinds = rest.iter().map(|text| ItemKind::Note { text: text.clone() }).collect();
    let mut items = vec![source];
    items.extend(place_after(doc, source, new_kinds, stamp));
    Ok(items)
}

/// One note text per heading section of a page. Text before the first heading is a section too, headed by the
/// page's title when it has one. Blank sections are dropped.
fn page_sections(page: &Page) -> Vec<String> {
    let content = &page.content;
    let mut starts: Vec<usize> = vec![0];
    for line in richtext::lines::lines(content) {
        if matches!(line.kind, LineKind::Heading(_)) && line.range.start > 0 {
            starts.push(line.range.start);
        }
    }
    starts.push(content.len());
    let mut sections: Vec<String> =
        starts.windows(2).map(|bounds| content[bounds[0]..bounds[1]].trim_end_matches('\n').to_owned()).collect();
    if !page.title.trim().is_empty() {
        sections[0] = with_title(&page.title, &sections[0]);
    }
    sections.retain(|section| !section.trim().is_empty());
    sections
}

/// The text of a note.
fn note_text(doc: &Document, id: Id) -> String {
    match doc.item(id).map(|item| &item.kind) {
        Some(ItemKind::Note { text }) => text.clone(),
        _ => String::new(),
    }
}

/// A Markdown `# ` heading line for `title`, with its text escaped, followed by `body` on the next line.
fn with_title(title: &str, body: &str) -> String {
    if title.trim().is_empty() {
        return body.to_owned();
    }
    let heading = BlockKind::Heading { level: HeadingLevel::One, content: vec![Span::plain(title)] };
    let heading = RichText { blocks: vec![Block::new(heading)] }.to_markdown();
    if body.trim().is_empty() {
        return heading;
    }
    format!("{heading}\n{body}")
}

/// A first-line heading as a plain title, and the rest of the text. The title is empty (and the rest is the whole
/// text) when the text starts with anything but a heading. Also gives a document import its page's title.
pub(crate) fn split_title(text: &str) -> (String, String) {
    let Some(first) = richtext::lines::lines(text).into_iter().next() else { return (String::new(), text.into()) };
    if !matches!(first.kind, LineKind::Heading(_)) {
        return (String::new(), text.to_owned());
    }
    let (Some(heading), Some(after)) = (text.get(first.content.clone()), text.get(first.range.end..)) else {
        return (String::new(), text.to_owned());
    };
    (richtext::plain_text(heading), after.trim_start_matches('\n').to_owned())
}

// ------------------------------------------------------------------ notes and to-do lists

fn notes_to_todo(doc: &mut Document, sequence: &[Id], stamp: &Stamp) -> Result<Vec<Id>, CommandError> {
    let mut list = TodoList::default();
    for id in sequence {
        add_tasks(&mut list, &note_text(doc, *id));
    }
    if list.tasks.is_empty() && list.title.is_empty() {
        return Err(CommandError("the notes have no text to turn into tasks".into()));
    }
    let mut kind = ItemKind::Todo(list);
    kinds::prepare_new(&mut kind, stamp)?;
    replace_kind(doc, sequence[0], kind);
    merge_into(doc, sequence[0], &sequence[1..]);
    Ok(vec![sequence[0]])
}

/// One task per non-blank text line of `text`. Checklist lines keep their state, list lines their indent, and a
/// heading before the first task becomes the list's title.
fn add_tasks(list: &mut TodoList, text: &str) {
    for line in richtext::lines::lines(text) {
        let content = &text[line.content.clone()];
        if !line.is_text() || content.trim().is_empty() {
            continue;
        }
        let is_done = match line.kind {
            LineKind::Heading(_) if list.title.is_empty() && list.tasks.is_empty() => {
                list.title = richtext::plain_text(content);
                continue;
            }
            LineKind::Check { is_checked, .. } => is_checked,
            _ => false,
        };
        let indent = line.indent.min(MAX_INDENT);
        let task = Task { text: content.to_owned(), is_done, indent, ..Default::default() };
        list.tasks.push(task);
    }
}

/// One note per task, as a checklist line so its state survives; the list's title heads the first note.
fn task_notes(list: &TodoList) -> Vec<String> {
    let mut notes: Vec<String> = list
        .tasks
        .iter()
        .map(|task| {
            let indent = " ".repeat(richtext::lines::INDENT_SPACES * usize::from(task.indent));
            let mark = if task.is_done { 'x' } else { ' ' };
            format!("{indent}- [{mark}] {}", task.text)
        })
        .collect();
    match notes.first_mut() {
        Some(first) => *first = with_title(&list.title, first),
        None if !list.title.trim().is_empty() => notes.push(with_title(&list.title, "")),
        None => {}
    }
    notes
}

// ------------------------------------------------------------------ tables and kanbans

/// Shown as the kanban column of rows whose status cell is empty.
const NO_STATUS: &str = "No status";

fn table_to_kanban(
    doc: &mut Document,
    table_id: Id,
    status_column: Option<ColumnId>,
    stamp: &Stamp,
) -> Result<Vec<Id>, CommandError> {
    let Some(ItemKind::Table(table)) = item_kind(doc, table_id) else { return Ok(Vec::new()) };
    let status = find_status_column(&table, status_column)?;
    let title_column = table.columns.iter().find(|column| column.id != status.id && column.kind == ColumnKind::Text);
    let title_column = title_column.or_else(|| table.columns.iter().find(|column| column.id != status.id));
    let mut kanban = Kanban { title: table.title.clone(), columns: Vec::new(), tickets: Vec::new() };
    let mut column_of_value: HashMap<String, usize> = HashMap::new();
    for option in &status.options {
        add_column(&mut kanban, &mut column_of_value, &option.name, option.color);
    }
    for row in &table.rows {
        let value = row.cells.get(&status.id).map(|text| text.trim()).unwrap_or_default();
        let value = if value.is_empty() { NO_STATUS } else { value };
        let column = add_column(&mut kanban, &mut column_of_value, value, None);
        let title_cell = title_column.and_then(|column| row.cells.get(&column.id)).map(|text| text.trim());
        let title = title_cell.filter(|text| !text.is_empty()).unwrap_or("Untitled").replace('\n', " ");
        let title_id = title_column.map(|column| column.id);
        let others = table.columns.iter().filter(|column| column.id != status.id && Some(column.id) != title_id);
        let details: Vec<String> = others
            .filter_map(|column| {
                let text = row.cells.get(&column.id)?.trim();
                if text.is_empty() { None } else { Some(format!("{}: {text}", column.name)) }
            })
            .collect();
        let description = if details.is_empty() { String::new() } else { richtext::escape_plain(&details.join("\n")) };
        // Columns come without ids, so a ticket names its column by position (see `Kanban::prepare_new`).
        let column = ColumnId(u64::try_from(column).unwrap_or(0));
        kanban.tickets.push(Ticket { column, title, description, ..Default::default() });
    }
    let mut kind = ItemKind::Kanban(kanban);
    kinds::prepare_new(&mut kind, stamp)?;
    replace_kind(doc, table_id, kind);
    Ok(vec![table_id])
}

fn find_status_column(table: &Table, requested: Option<ColumnId>) -> Result<TableColumn, CommandError> {
    let found = match requested {
        Some(id) => table.columns.iter().find(|column| column.id == id),
        None => table
            .columns
            .iter()
            .find(|column| column.kind == ColumnKind::Status)
            .or_else(|| table.columns.iter().find(|column| column.name.trim().eq_ignore_ascii_case("status"))),
    };
    match (found, requested) {
        (Some(column), _) => Ok(column.clone()),
        (None, Some(id)) => Err(CommandError(format!("column {id} does not exist in this table"))),
        (None, None) => Err(CommandError("the table has no status column; pass status_column".into())),
    }
}

/// The position of the kanban column named `name`, added at the end if it is new.
fn add_column(
    kanban: &mut Kanban,
    column_of_value: &mut HashMap<String, usize>,
    name: &str,
    color: Option<crate::color::ColorRef>,
) -> usize {
    if let Some(position) = column_of_value.get(name) {
        return *position;
    }
    let position = kanban.columns.len();
    kanban.columns.push(KanbanColumn { id: ColumnId(0), name: name.to_owned(), color });
    column_of_value.insert(name.to_owned(), position);
    position
}

// ------------------------------------------------------------------ shared steps

fn item_kind(doc: &Document, id: Id) -> Option<ItemKind> {
    doc.item(id).map(|item| item.kind.clone())
}

/// Gives the item a new kind and that kind's default size, keeping its centre. An automatic name ("Note 3")
/// follows the new kind ("Page 2").
fn replace_kind(doc: &mut Document, id: Id, kind: ItemKind) {
    let label = kind.label();
    let count = doc.items.iter().filter(|item| item.kind.label() == label).count();
    let size = default_size(&kind);
    let Some(item) = doc.item_mut(id) else { return };
    if item.name.starts_with(&format!("{} ", item.kind.label())) {
        item.name = format!("{label} {}", count + 1);
    }
    item.kind = kind;
    item.style = item.kind.default_style();
    item.transform.size = size;
}

/// Deletes `merged`; their links and stuck drawings move to `keeper`. Links that would then join the keeper to
/// itself, or repeat another link, are dropped.
fn merge_into(doc: &mut Document, keeper: Id, merged: &[Id]) {
    let merged: HashSet<Id> = merged.iter().copied().collect();
    doc.items.retain(|item| !merged.contains(&item.id));
    doc.timeline.tracks.retain(|track| !merged.contains(&track.item));
    for item in &mut doc.items {
        if let ItemKind::Drawing(drawing) = &mut item.kind
            && drawing.attached_to.is_some_and(|target| merged.contains(&target))
        {
            drawing.attached_to = Some(keeper);
        }
    }
    let mut pairs: HashSet<(Id, Id)> = HashSet::new();
    doc.links.retain_mut(|link| {
        for end in [&mut link.from, &mut link.to] {
            if let crate::link::Endpoint::Item { item, .. } = end
                && merged.contains(item)
            {
                *item = keeper;
            }
        }
        match (link.from.item_id(), link.to.item_id()) {
            (Some(from), Some(to)) => from != to && pairs.insert((from, to)),
            _ => true,
        }
    });
}

/// Adds the kinds as new cards after `first`: in its wall, or in a row to its right. Stamps them as created.
fn place_after(doc: &mut Document, first: Id, kinds: Vec<ItemKind>, stamp: &Stamp) -> Vec<Id> {
    let Some(anchor) = doc.item(first).cloned() else { return Vec::new() };
    let first_bounds = anchor.transform.aabb();
    let mut cursor = first_bounds.max.x + DEFAULT_GAP;
    let wall_slot = anchor.parent.map(|wall_id| {
        let slot = wall::children(doc, wall_id).iter().position(|id| *id == first).unwrap_or(0);
        (wall_id, slot)
    });
    let mut created = Vec::with_capacity(kinds.len());
    for (offset, kind) in kinds.into_iter().enumerate() {
        let size = default_size(&kind);
        let center = v2(cursor, first_bounds.min.y) + size * 0.5;
        cursor += size.x + DEFAULT_GAP;
        let id = doc.add_item(kind, center, size);
        if let Some(item) = doc.item_mut(id) {
            item.created = Some(stamp.clone());
            item.edited = Some(stamp.clone());
        }
        if let Some((wall_id, slot)) = wall_slot {
            wall::insert(doc, wall_id, id, slot + 1 + offset);
        }
        created.push(id);
    }
    created
}

#[cfg(test)]
mod tests {
    use super::super::ArrangeCommand;
    use super::super::test_support::{arrange, board, create, item, wall};
    use super::*;
    use crate::command::{Command, LinkCreate, apply as apply_command};
    use crate::math::V2;
    use crate::kinds::table::{ChoiceOption, TableRow};
    use crate::workspace::Workspace;
    use std::collections::BTreeMap;

    fn convert(board: BoardId, items: Vec<Id>, to: ConvertTarget) -> ArrangeCommand {
        ArrangeCommand::Convert(ItemsConvert { board, items, to, status_column: None })
    }

    fn text_note(ws: &mut Workspace, board: BoardId, pos: V2, text: &str) -> Id {
        create(ws, board, ItemKind::Note { text: text.into() }, pos, v2(220.0, 120.0), None)
    }

    fn page_of(ws: &Workspace, board: BoardId, id: Id) -> Page {
        match item(ws, board, id).kind {
            ItemKind::Page(page) => page,
            other => panic!("not a page: {other:?}"),
        }
    }

    fn text_of(ws: &Workspace, board: BoardId, id: Id) -> String {
        match item(ws, board, id).kind {
            ItemKind::Note { text } => text,
            other => panic!("not a note: {other:?}"),
        }
    }

    #[test]
    fn a_note_becomes_a_page_in_place_and_back_keeping_its_title_and_text() {
        let (mut ws, board) = board();
        let note = text_note(&mut ws, board, v2(0.0, 0.0), "# Plot\nOnce upon a **time**");
        let created = item(&ws, board, note).created;
        let outcome = arrange(&mut ws, convert(board, vec![note], ConvertTarget::Page)).unwrap();
        assert_eq!(outcome.items, vec![note]);
        let page = page_of(&ws, board, note);
        assert_eq!((page.title.as_str(), page.content.as_str()), ("Plot", "Once upon a **time**"));
        assert_eq!(item(&ws, board, note).created, created, "keeps who created it");
        assert_eq!(item(&ws, board, note).transform.pos, v2(0.0, 0.0), "keeps its centre");
        arrange(&mut ws, convert(board, vec![note], ConvertTarget::Note)).unwrap();
        assert_eq!(text_of(&ws, board, note), "# Plot\nOnce upon a **time**");
    }

    #[test]
    fn several_notes_merge_into_one_page_in_reading_order_and_their_links_move_to_it() {
        let (mut ws, board) = board();
        let second = text_note(&mut ws, board, v2(400.0, 0.0), "Second");
        let first = text_note(&mut ws, board, v2(0.0, 0.0), "First");
        let other = text_note(&mut ws, board, v2(0.0, 600.0), "Elsewhere");
        let link = LinkCreate { board, from: second, to: other, label: None };
        apply_command(&mut ws, &Command::LinkCreate(link), &super::super::test_support::user()).unwrap();
        arrange(&mut ws, convert(board, vec![second, first], ConvertTarget::Page)).unwrap();
        assert_eq!(page_of(&ws, board, first).content, "First\n\nSecond");
        let doc = &ws.board(board).unwrap().doc;
        assert!(doc.item(second).is_none());
        assert_eq!(doc.links.len(), 1);
        assert_eq!((doc.links[0].from.item_id(), doc.links[0].to.item_id()), (Some(first), Some(other)));
    }

    #[test]
    fn a_page_splits_into_one_note_per_heading_after_it_in_a_row() {
        let (mut ws, board) = board();
        let content = "Intro\n## Hall\nStairs\n## Cellar\nJars".into();
        let page = Page { title: "Manor".into(), content, ..Default::default() };
        let id = create(&mut ws, board, ItemKind::Page(page), v2(0.0, 0.0), v2(240.0, 160.0), None);
        let outcome = arrange(&mut ws, convert(board, vec![id], ConvertTarget::Notes)).unwrap();
        let texts: Vec<String> = outcome.items.iter().map(|note| text_of(&ws, board, *note)).collect();
        assert_eq!(texts, ["# Manor\nIntro", "## Hall\nStairs", "## Cellar\nJars"]);
        assert_eq!(outcome.items[0], id);
        let left = |note: Id| item(&ws, board, note).transform.aabb().min;
        assert!(left(outcome.items[1]).x > item(&ws, board, id).transform.aabb().max.x);
        assert_eq!(left(outcome.items[1]).y, left(id).y);
        assert!(item(&ws, board, outcome.items[1]).created.is_some());
    }

    #[test]
    fn notes_become_a_to_do_list_and_its_tasks_become_notes_again() {
        let (mut ws, board) = board();
        let first = text_note(&mut ws, board, v2(0.0, 0.0), "# Before Sunday\n- [x] Write act I\n  - Bind scenes");
        let second = text_note(&mut ws, board, v2(400.0, 0.0), "Ghost float timing");
        arrange(&mut ws, convert(board, vec![first, second], ConvertTarget::Todo)).unwrap();
        let ItemKind::Todo(list) = item(&ws, board, first).kind else { panic!("not a to-do") };
        assert_eq!(list.title, "Before Sunday");
        let tasks: Vec<(&str, bool, u8)> = list.tasks.iter().map(|t| (t.text.as_str(), t.is_done, t.indent)).collect();
        assert_eq!(tasks, [("Write act I", true, 0), ("Bind scenes", false, 1), ("Ghost float timing", false, 0)]);
        assert!(list.tasks.iter().all(|task| task.id.0 != 0), "tasks get ids");
        let outcome = arrange(&mut ws, convert(board, vec![first], ConvertTarget::Notes)).unwrap();
        let texts: Vec<String> = outcome.items.iter().map(|note| text_of(&ws, board, *note)).collect();
        assert_eq!(texts, ["# Before Sunday\n- [x] Write act I", "  - [ ] Bind scenes", "- [ ] Ghost float timing"]);
    }

    #[test]
    fn notes_split_from_a_card_in_a_wall_stay_in_that_wall_after_it() {
        let (mut ws, board) = board();
        let fog = wall(&mut ws, board, v2(0.0, 0.0));
        let list = TodoList { title: String::new(), tasks: vec![task("a"), task("b")] };
        let id = create(&mut ws, board, ItemKind::Todo(list), V2::ZERO, v2(200.0, 100.0), Some(fog));
        let outcome = arrange(&mut ws, convert(board, vec![id], ConvertTarget::Notes)).unwrap();
        assert_eq!(wall::children(&ws.board(board).unwrap().doc, fog), outcome.items);
    }

    fn task(text: &str) -> Task {
        Task { text: text.into(), ..Default::default() }
    }

    #[test]
    fn a_table_becomes_a_kanban_with_a_column_per_status() {
        let (mut ws, board) = board();
        let option = |name: &str| ChoiceOption { name: name.into(), color: None };
        let column = |name: &str, kind: ColumnKind, options: Vec<ChoiceOption>| TableColumn {
            id: ColumnId(0),
            kind,
            options,
            ..TableColumn::named(name)
        };
        let row = |cells: [&str; 3]| {
            let by_position = cells.iter().enumerate().map(|(k, text)| (ColumnId(k as u64), (*text).to_owned()));
            TableRow { cells: by_position.collect::<BTreeMap<_, _>>(), ..Default::default() }
        };
        let table = Table {
            title: "Scenes".into(),
            columns: vec![
                column("Name", ColumnKind::Text, Vec::new()),
                column("State", ColumnKind::Status, vec![option("To do"), option("Done")]),
                column("Owner", ColumnKind::Text, Vec::new()),
            ],
            rows: vec![row(["Gate", "Done", "Maya"]), row(["Hall", "", ""]), row(["Lab", "Blocked", ""])],
            ..Default::default()
        };
        let id = create(&mut ws, board, ItemKind::Table(table), V2::ZERO, v2(480.0, 240.0), None);
        arrange(&mut ws, convert(board, vec![id], ConvertTarget::Kanban)).unwrap();
        let ItemKind::Kanban(kanban) = item(&ws, board, id).kind else { panic!("not a kanban") };
        let columns: Vec<&str> = kanban.columns.iter().map(|column| column.name.as_str()).collect();
        assert_eq!(columns, ["To do", "Done", "No status", "Blocked"]);
        let column_name = |ticket: &Ticket| {
            kanban.columns.iter().find(|column| column.id == ticket.column).unwrap().name.clone()
        };
        let tickets: Vec<(String, String)> =
            kanban.tickets.iter().map(|ticket| (ticket.title.clone(), column_name(ticket))).collect();
        assert_eq!(tickets[0], ("Gate".into(), "Done".into()));
        assert_eq!(kanban.tickets[0].description, "Owner: Maya");
        assert_eq!(tickets[1], ("Hall".into(), "No status".into()));
    }

    #[test]
    fn a_conversion_the_kinds_dont_allow_is_refused() {
        let (mut ws, board) = board();
        let note = text_note(&mut ws, board, v2(0.0, 0.0), "text");
        assert!(arrange(&mut ws, convert(board, vec![note], ConvertTarget::Kanban)).is_err());
        assert!(arrange(&mut ws, convert(board, vec![], ConvertTarget::Page)).is_err());
    }

    #[test]
    fn a_long_note_suggests_a_page() {
        assert!(!suggests_page("a few words"));
        assert!(suggests_page(&"word ".repeat(PAGE_SUGGESTION_WORDS + 1)));
    }
}
