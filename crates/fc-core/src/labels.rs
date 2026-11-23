//! Project labels (DR7.4): coloured tags a project defines once and puts on any item of any of its boards.
//!
//! Labels live in the project (`ProjectInfo::labels`), so one filter covers every board of the project (DR7.4.4).
//! Their ids come from `Workspace::next_id`, unique in the whole workspace. An item lists its labels in
//! `Item::labels`; kanban tickets keep their own (`Ticket::labels`) and count as uses too.
//!
//! With the project's hashtag setting on (DR6.10, `uses_hashtags`), a `#word` in an item's rich text links the item
//! to the label of the same name (case is ignored): the item shows up in that label's filter and usage count
//! without the label being stored on it ([`item_labels`]). Writing a tag doesn't create a label; the label manager
//! lists the project's tags that have none yet ([`unlabelled_hashtags`]) so the user can create them.
//!
//! [`LabelCommand`] is wrapped by `Command::Label` and serialized as `{"type": "label", "op": "create", ...}`. The MCP
//! tool of an op is `label_<op>` (`label_create`, `label_assign`). The reads are [`usage`] and [`items_with`].

use crate::color::ColorRef;
use crate::color::palette::PaletteColor;
use crate::command::{CommandError, Outcome};
use crate::ids::LabelId;
use crate::model::{Document, Id, Item, ItemKind};
use crate::project_info::Label;
use crate::richtext::{Block, BlockKind, RichText, Span, SpanContent};
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Longest label name kept (characters); longer names are cut.
const MAX_NAME_CHARS: usize = 60;
/// Colour of a label created without one.
// ponytail: grey by default (lead's judgment); the spec doesn't say.
const DEFAULT_COLOR: ColorRef = ColorRef::Palette { name: PaletteColor::Grey };

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum LabelCommand {
    Create(LabelCreate),
    Update(LabelUpdate),
    Delete(LabelDelete),
    Assign(LabelAssign),
    Unassign(LabelUnassign),
    PackAdd(LabelPackAdd),
}

impl LabelCommand {
    /// The board the command changes: the project for edits of the list, the items' board for assignments. A
    /// label edit names only the label, which may be used on any board of its project.
    pub fn board(&self) -> Option<BoardId> {
        match self {
            LabelCommand::Create(create) => Some(create.project),
            LabelCommand::Update(_) | LabelCommand::Delete(_) => None,
            LabelCommand::Assign(assign) => Some(assign.board),
            LabelCommand::Unassign(unassign) => Some(unassign.board),
            LabelCommand::PackAdd(pack) => Some(pack.project),
        }
    }

    /// Items whose labels the command changes.
    pub fn edited_items(&self) -> Vec<Id> {
        match self {
            LabelCommand::Assign(assign) => assign.items.clone(),
            LabelCommand::Unassign(unassign) => unassign.items.clone(),
            LabelCommand::Create(_) | LabelCommand::Update(_) | LabelCommand::Delete(_) | LabelCommand::PackAdd(_) => {
                Vec::new()
            }
        }
    }
}

/// Adds a label to the project (typing a new name in the label picker and choosing "Create", DR7.4.1). Returns its
/// id in `labels`. A name the project already has (ignoring case) is refused; assign that label instead.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LabelCreate {
    /// The project, or any board inside it.
    pub project: BoardId,
    /// Not empty, at most 60 characters (longer names are cut).
    pub name: String,
    /// Default: grey (`{"type": "palette", "name": "grey"}`).
    #[serde(default)]
    pub color: Option<ColorRef>,
}

/// Renames or recolours a label (label manager, DR7.4.3). Every item showing it changes too.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LabelUpdate {
    pub label: LabelId,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub color: Option<ColorRef>,
}

/// Deletes a label from its project and takes it off every item and kanban ticket of every board (label manager).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LabelDelete {
    pub label: LabelId,
}

/// Puts labels on items (label picker on a card or a selection, DR7.4.2). An item keeps the labels it had; one it
/// already has isn't added twice. The labels must belong to the board's project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LabelAssign {
    pub board: BoardId,
    pub items: Vec<Id>,
    pub labels: Vec<LabelId>,
}

/// Takes labels off items (the × on a label pill, or unticking it in the picker).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LabelUnassign {
    pub board: BoardId,
    pub items: Vec<Id>,
    pub labels: Vec<LabelId>,
}

/// Adds a ready-made set of labels to the project (label manager "Add pack", DR7.4.5). Labels whose name the
/// project already has are kept as they are. Returns the ids of the pack's labels in `labels`, in pack order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LabelPackAdd {
    /// The project, or any board inside it.
    pub project: BoardId,
    pub pack: LabelPack,
}

/// Ready-made label sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LabelPack {
    /// High (red), Medium (orange), Low (blue).
    Priority,
    /// To do (grey), In progress (blue), Done (green).
    Status,
}

impl LabelPack {
    pub const ALL: [LabelPack; 2] = [LabelPack::Priority, LabelPack::Status];

    /// The name the user reads in the label manager.
    pub fn title(self) -> &'static str {
        match self {
            LabelPack::Priority => "Priority",
            LabelPack::Status => "Status",
        }
    }

    /// The pack's labels with their colours.
    // ponytail: the names come from the spec's example; the colours are mine.
    pub fn labels(self) -> &'static [(&'static str, PaletteColor)] {
        match self {
            LabelPack::Priority => {
                &[("High", PaletteColor::Red), ("Medium", PaletteColor::Orange), ("Low", PaletteColor::Blue)]
            }
            LabelPack::Status => {
                &[("To do", PaletteColor::Grey), ("In progress", PaletteColor::Blue), ("Done", PaletteColor::Green)]
            }
        }
    }
}

// ------------------------------------------------------------------ apply

/// Applies a label command. On error nothing is changed.
pub(crate) fn apply(ws: &mut Workspace, command: &LabelCommand) -> Result<Outcome, CommandError> {
    match command {
        LabelCommand::Create(create) => self::create(ws, create),
        LabelCommand::Update(update) => self::update(ws, update),
        LabelCommand::Delete(delete) => self::delete(ws, delete),
        LabelCommand::Assign(assign) => self::assign(ws, assign),
        LabelCommand::Unassign(unassign) => self::unassign(ws, unassign),
        LabelCommand::PackAdd(pack) => self::pack_add(ws, pack),
    }
}

fn create(ws: &mut Workspace, create: &LabelCreate) -> Result<Outcome, CommandError> {
    let project = existing_project(ws, create.project)?;
    let name = checked_name(&create.name)?;
    if let Some(existing) = find_by_name(&ws.project_info(project).labels, &name) {
        return error(format!("the project already has the label \"{}\" (id {})", existing.name, existing.id));
    }
    let id = LabelId(ws.alloc_id());
    let color = create.color.unwrap_or(DEFAULT_COLOR);
    project_labels_mut(ws, project).push(Label { id, name, color });
    Ok(Outcome { labels: vec![id], ..Default::default() })
}

fn update(ws: &mut Workspace, update: &LabelUpdate) -> Result<Outcome, CommandError> {
    let project = project_of_label(ws, update.label)?;
    let name = update.name.as_deref().map(checked_name).transpose()?;
    if let Some(name) = &name
        && let Some(other) =
            find_by_name(&ws.project_info(project).labels, name).filter(|other| other.id != update.label)
    {
        return error(format!("the project already has the label \"{}\" (id {})", other.name, other.id));
    }
    let labels = project_labels_mut(ws, project);
    let label = labels.iter_mut().find(|label| label.id == update.label).expect("found by project_of_label");
    crate::patch::set(&mut label.name, &name);
    crate::patch::set(&mut label.color, &update.color);
    Ok(Outcome::default())
}

fn delete(ws: &mut Workspace, delete: &LabelDelete) -> Result<Outcome, CommandError> {
    let project = project_of_label(ws, delete.label)?;
    project_labels_mut(ws, project).retain(|label| label.id != delete.label);
    let boards: Vec<BoardId> = ws.boards.keys().copied().filter(|board| ws.project_of(*board) == project).collect();
    for board in boards {
        let Some(found) = ws.board_mut(board) else { continue };
        let doc = &mut found.doc;
        for item in doc.items.iter_mut().chain(doc.tray.items.iter_mut()) {
            remove_label(item, delete.label);
        }
    }
    Ok(Outcome::default())
}

fn remove_label(item: &mut Item, label: LabelId) {
    item.labels.retain(|on_item| *on_item != label);
    match &mut item.kind {
        ItemKind::Ticket(ticket) => ticket.labels.retain(|on_ticket| *on_ticket != label),
        ItemKind::Kanban(kanban) => {
            for ticket in &mut kanban.tickets {
                ticket.labels.retain(|on_ticket| *on_ticket != label);
            }
        }
        _ => {}
    }
}

fn assign(ws: &mut Workspace, assign: &LabelAssign) -> Result<Outcome, CommandError> {
    check_labels(ws, assign.board, &assign.labels)?;
    let doc = doc_with_items(ws, assign.board, &assign.items)?;
    let is_target: HashSet<Id> = assign.items.iter().copied().collect();
    for item in doc.items.iter_mut().filter(|item| is_target.contains(&item.id)) {
        for label in &assign.labels {
            if !item.labels.contains(label) {
                item.labels.push(*label);
            }
        }
    }
    Ok(Outcome::default())
}

fn unassign(ws: &mut Workspace, unassign: &LabelUnassign) -> Result<Outcome, CommandError> {
    let doc = doc_with_items(ws, unassign.board, &unassign.items)?;
    let is_target: HashSet<Id> = unassign.items.iter().copied().collect();
    for item in doc.items.iter_mut().filter(|item| is_target.contains(&item.id)) {
        item.labels.retain(|label| !unassign.labels.contains(label));
    }
    Ok(Outcome::default())
}

fn pack_add(ws: &mut Workspace, pack: &LabelPackAdd) -> Result<Outcome, CommandError> {
    let project = existing_project(ws, pack.project)?;
    let mut ids = Vec::new();
    for (name, color) in pack.pack.labels() {
        if let Some(existing) = find_by_name(&ws.project_info(project).labels, name) {
            ids.push(existing.id);
            continue;
        }
        let id = LabelId(ws.alloc_id());
        let label = Label { id, name: (*name).to_owned(), color: ColorRef::Palette { name: *color } };
        project_labels_mut(ws, project).push(label);
        ids.push(id);
    }
    Ok(Outcome { labels: ids, ..Default::default() })
}

// ------------------------------------------------------------------ reads

/// How many items use a label, on the whole project and per board (label manager, `label_usage`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LabelUsage {
    pub label: Label,
    /// Items with the label on every board of the project. A kanban counts once however many of its tickets have it.
    pub count: usize,
    /// Boards with at least one such item, with their count, in board id order.
    pub boards: Vec<BoardCount>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardCount {
    pub board: BoardId,
    pub name: String,
    pub count: usize,
}

/// Items with one label on one board (`label_items`, the label filter's list).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LabelledItems {
    pub board: BoardId,
    pub name: String,
    /// In draw order (back to front).
    pub items: Vec<Id>,
}

/// Every label of `board`'s project with its usage, in the project's order. Items in a board's Unsorted tray count.
/// Reads `ws`; a caller with an open board's newer copy passes it as `open`.
pub fn usage(ws: &Workspace, board: BoardId, open: Option<(BoardId, &Document)>) -> Vec<LabelUsage> {
    let project = ws.project_of(board);
    let info = ws.project_info(project);
    let mut per_label: HashMap<LabelId, BTreeMap<BoardId, usize>> = HashMap::new();
    for (board_id, doc) in project_docs(ws, project, open) {
        for item in doc.items.iter().chain(&doc.tray.items) {
            for label in item_labels(item, &info.labels, info.uses_hashtags) {
                *per_label.entry(label).or_default().entry(board_id).or_default() += 1;
            }
        }
    }
    let board_name = |board: BoardId| ws.board(board).map(|found| found.name.clone()).unwrap_or_default();
    let mut rows = Vec::with_capacity(info.labels.len());
    for label in &info.labels {
        let counts = per_label.remove(&label.id).unwrap_or_default();
        let boards: Vec<BoardCount> =
            counts.into_iter().map(|(board, count)| BoardCount { board, name: board_name(board), count }).collect();
        let count = boards.iter().map(|board| board.count).sum();
        rows.push(LabelUsage { label: label.clone(), count, boards });
    }
    rows
}

/// The items with `label` on every board of `board`'s project, grouped by board (boards without any are left out).
/// Items in a tray aren't listed: they have no place to show.
pub fn items_with(
    ws: &Workspace,
    board: BoardId,
    label: LabelId,
    open: Option<(BoardId, &Document)>,
) -> Vec<LabelledItems> {
    let project = ws.project_of(board);
    let info = ws.project_info(project);
    let mut groups = Vec::new();
    for (board_id, doc) in project_docs(ws, project, open) {
        let items = matching(doc, label, &info.labels, info.uses_hashtags);
        if items.is_empty() {
            continue;
        }
        let name = ws.board(board_id).map(|found| found.name.clone()).unwrap_or_default();
        groups.push(LabelledItems { board: board_id, name, items });
    }
    groups
}

/// The items of `doc` with `label` (stored, on a ticket, or through a hashtag), in draw order.
pub fn matching(doc: &Document, label: LabelId, labels: &[Label], uses_hashtags: bool) -> Vec<Id> {
    let has_label = |item: &&Item| item_labels(item, labels, uses_hashtags).contains(&label);
    doc.items.iter().filter(has_label).map(|item| item.id).collect()
}

/// The labels an item shows and is found by: its own, those of its kanban tickets, and (with hashtags on) the
/// project labels named by a `#tag` in its text. Each label once, in that order. `labels` are the project's.
pub fn item_labels(item: &Item, labels: &[Label], uses_hashtags: bool) -> Vec<LabelId> {
    let mut found: Vec<LabelId> = item.labels.clone();
    let mut add = |label: LabelId| {
        if !found.contains(&label) {
            found.push(label);
        }
    };
    match &item.kind {
        ItemKind::Ticket(ticket) => ticket.labels.iter().copied().for_each(&mut add),
        ItemKind::Kanban(kanban) => {
            kanban.tickets.iter().flat_map(|ticket| ticket.labels.iter().copied()).for_each(&mut add);
        }
        _ => {}
    }
    if uses_hashtags {
        for tag in item_hashtags(item) {
            if let Some(label) = find_by_name(labels, &tag) {
                add(label.id);
            }
        }
    }
    found
}

/// The `#tags` written in the project's items (with hashtags on) that no label is named after yet, sorted, each
/// once (case ignored, first spelling kept). The label manager offers to create them.
pub fn unlabelled_hashtags(ws: &Workspace, board: BoardId, open: Option<(BoardId, &Document)>) -> Vec<String> {
    let project = ws.project_of(board);
    let info = ws.project_info(project);
    if !info.uses_hashtags {
        return Vec::new();
    }
    let mut tags: BTreeMap<String, String> = BTreeMap::new();
    for (_, doc) in project_docs(ws, project, open) {
        for item in doc.items.iter().chain(&doc.tray.items) {
            for tag in item_hashtags(item) {
                if find_by_name(&info.labels, &tag).is_none() {
                    tags.entry(tag.to_lowercase()).or_insert(tag);
                }
            }
        }
    }
    tags.into_values().collect()
}

/// The hashtag names in an item's rich text: note and text label text, page content, ticket descriptions and
/// to-do tasks.
pub fn item_hashtags(item: &Item) -> Vec<String> {
    let mut tags = Vec::new();
    let mut read = |source: &str| {
        // Most texts have no `#` at all; skip parsing them.
        if source.contains('#') {
            collect_hashtags(&RichText::parse(source).blocks, &mut tags);
        }
    };
    match &item.kind {
        ItemKind::Note { text } | ItemKind::Text { text, .. } => read(text),
        ItemKind::Page(page) => read(&page.content),
        ItemKind::Ticket(ticket) => read(&ticket.description),
        ItemKind::Todo(list) => list.tasks.iter().for_each(|task| read(&task.text)),
        ItemKind::Kanban(kanban) => kanban.tickets.iter().for_each(|ticket| read(&ticket.description)),
        _ => {}
    }
    tags
}

fn collect_hashtags(blocks: &[Block], tags: &mut Vec<String>) {
    let from_spans = |spans: &[Span], tags: &mut Vec<String>| {
        for span in spans {
            if let SpanContent::Hashtag(name) = &span.content {
                tags.push(name.clone());
            }
        }
    };
    for block in blocks {
        if let Some(content) = block.content() {
            from_spans(content, tags);
        }
        match &block.kind {
            BlockKind::Toggle { summary, children, .. } => {
                from_spans(summary, tags);
                collect_hashtags(children, tags);
            }
            BlockKind::Table(table) => {
                for cell in table.header.iter().chain(table.rows.iter().flatten()) {
                    from_spans(cell, tags);
                }
            }
            _ => {}
        }
    }
}

/// The project's label with this name, ignoring case and surrounding spaces.
pub fn find_by_name<'a>(labels: &'a [Label], name: &str) -> Option<&'a Label> {
    let name = name.trim().to_lowercase();
    labels.iter().find(|label| label.name.to_lowercase() == name)
}

// ------------------------------------------------------------------ helpers

/// The documents of every board of `project`, in board id order; `open` replaces its board's stored copy.
fn project_docs<'a>(
    ws: &'a Workspace,
    project: BoardId,
    open: Option<(BoardId, &'a Document)>,
) -> Vec<(BoardId, &'a Document)> {
    let mut docs = Vec::new();
    for (board_id, board) in &ws.boards {
        if ws.project_of(*board_id) != project {
            continue;
        }
        let doc = match open {
            Some((open_board, open_doc)) if open_board == *board_id => open_doc,
            _ => &board.doc,
        };
        docs.push((*board_id, doc));
    }
    docs
}

fn existing_project(ws: &Workspace, board: BoardId) -> Result<BoardId, CommandError> {
    match ws.board(board) {
        Some(_) => Ok(ws.project_of(board)),
        None => error(format!("board {board} does not exist")),
    }
}

/// The project that owns `label`.
fn project_of_label(ws: &Workspace, label: LabelId) -> Result<BoardId, CommandError> {
    let owns_label = |project: &BoardId| ws.project_info(*project).labels.iter().any(|known| known.id == label);
    let owner = ws.projects.iter().copied().find(owns_label);
    owner.ok_or_else(|| CommandError(format!("label {label} does not exist")))
}

fn project_labels_mut(ws: &mut Workspace, project: BoardId) -> &mut Vec<Label> {
    &mut ws.project_info_mut(project).expect("project checked by the caller").labels
}

fn check_labels(ws: &Workspace, board: BoardId, labels: &[LabelId]) -> Result<(), CommandError> {
    if labels.is_empty() {
        return error("no labels given");
    }
    let known = &ws.project_info(board).labels;
    match labels.iter().find(|label| !known.iter().any(|k| k.id == **label)) {
        Some(label) => error(format!("label {label} does not exist in this project; create it with label_create")),
        None => Ok(()),
    }
}

/// The board's document, once every item in `items` is on it.
fn doc_with_items<'a>(ws: &'a mut Workspace, board: BoardId, items: &[Id]) -> Result<&'a mut Document, CommandError> {
    let Some(found) = ws.board_mut(board) else { return error(format!("board {board} does not exist")) };
    let doc = &mut found.doc;
    if items.is_empty() {
        return error("no items given");
    }
    let on_board: HashSet<Id> = doc.items.iter().map(|item| item.id).collect();
    if let Some(missing) = items.iter().find(|id| !on_board.contains(id)) {
        return error(format!("item {missing} does not exist on board {board}"));
    }
    Ok(doc)
}

fn checked_name(name: &str) -> Result<String, CommandError> {
    let name: String = name.trim().chars().take(MAX_NAME_CHARS).collect();
    if name.is_empty() {
        return error("a label needs a name");
    }
    Ok(name)
}

fn error<T>(message: impl Into<String>) -> Result<T, CommandError> {
    Err(CommandError(message.into()))
}

#[cfg(test)]
mod tests;
