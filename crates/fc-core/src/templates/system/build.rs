//! A small builder for the system templates: walls with stacked cards, loose cards, headings, board cards, and
//! the sample marks (DR9.1.3).

use crate::color::Color16;
use crate::ids::{ColorId, ColumnId, TaskId};
use crate::kinds::{Kanban, KanbanColumn, Swatch, Table, TableColumn, TableRow, Task, TodoList, Ticket, Zone};
use crate::math::{V2, v2};
use crate::model::{Document, Id, ItemKind};
use crate::project_info::ProjectColor;
use crate::templates::{TemplateBoard, TemplateContent};
use crate::wall;
use crate::workspace::{BOARD_CARD_SIZE, BoardId, BoardKind};

/// Gap between walls in a row (world units).
pub const WALL_GAP: f32 = 32.0;
/// Top of the first row of walls, under the heading (world units).
pub const ROW_TOP: f32 = 96.0;
/// Font size of a template's heading (world units).
const HEADING_FONT: f32 = 40.0;
const HEADING_HEIGHT: f32 = 56.0;
/// Average width of a heading character, as a share of the font size (Inter semibold).
const HEADING_CHAR_WIDTH: f32 = 0.65;
/// Height of a stacked note with no text (world units).
const NOTE_MIN_HEIGHT: f32 = 56.0;
/// Height of one text line of a note, and the padding above and below its text (world units).
const NOTE_LINE_HEIGHT: f32 = 20.0;
const NOTE_PADDING: f32 = 24.0;
/// Characters that fit on one line of a note stacked in a wall. Counted low on purpose: a guess that is too tall
/// leaves a gap, one that is too short makes the next row of walls overlap.
const NOTE_LINE_CHARS: usize = 30;

/// Whether a card is sample content (left out when the template is applied without samples) or structure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Structure,
    Sample,
}

/// One board of a system template, being built.
pub struct BoardBuilder {
    id: BoardId,
    name: String,
    doc: Document,
    samples: Vec<Id>,
}

impl BoardBuilder {
    /// A board with the template's own id `id` (1 for the root).
    pub fn new(id: BoardId, name: &str) -> BoardBuilder {
        BoardBuilder { id, name: name.to_owned(), doc: Document::default(), samples: Vec::new() }
    }

    /// The board's title, top-left at `(left, 0)`. A text card hugs its text around its center, so the box is
    /// about the text's width and the title starts at `left`.
    pub fn heading(&mut self, text: &str, left: f32) -> Id {
        let kind = ItemKind::Text { text: text.to_owned(), font_size: HEADING_FONT };
        let width = text.chars().count() as f32 * HEADING_FONT * HEADING_CHAR_WIDTH;
        let center = v2(left + width * 0.5, HEADING_HEIGHT * 0.5);
        self.doc.add_item(kind, center, v2(width, HEADING_HEIGHT))
    }

    /// An empty wall whose top-left corner is `(left, top)`.
    pub fn wall(&mut self, title: &str, left: f32, top: f32) -> Id {
        let size = v2(wall::DEFAULT_WIDTH, wall::EMPTY_HEIGHT);
        let kind = ItemKind::Wall { title: title.to_owned() };
        self.doc.add_item(kind, v2(left + size.x * 0.5, top + size.y * 0.5), size)
    }

    /// The left edge of the `index`-th wall in a row that starts at 0.
    pub fn column(index: usize) -> f32 {
        index as f32 * (wall::DEFAULT_WIDTH + WALL_GAP)
    }

    /// A card stacked at the end of `wall`. Notes get the height their text needs, estimated by [`note_height`]
    /// (the canvas measures them for real when they draw); other kinds take their usual height.
    pub fn stack(&mut self, wall: Id, kind: ItemKind, role: Role) -> Id {
        let width = wall::DEFAULT_WIDTH - wall::PAD * 2.0;
        let height = match &kind {
            ItemKind::Note { text } => note_height(text),
            ItemKind::Swatch(swatch) => crate::kinds::swatch::card_height(swatch.style, swatch.format, width),
            _ => crate::command::default_size(&kind).y,
        };
        let size = v2(width, height);
        let id = self.loose(kind, V2::ZERO, size, role);
        if let Some(item) = self.doc.item_mut(id) {
            item.parent = Some(wall);
        }
        id
    }

    /// A note stacked in `wall`. `text` is Markdown.
    pub fn note(&mut self, wall: Id, text: &str, role: Role) -> Id {
        self.stack(wall, ItemKind::Note { text: text.to_owned() }, role)
    }

    /// A card on its own at `center`.
    pub fn loose(&mut self, kind: ItemKind, center: V2, size: V2, role: Role) -> Id {
        let id = self.doc.add_item(kind, center, size);
        if role == Role::Sample {
            self.samples.push(id);
        }
        id
    }

    /// The card of sub-board `board` (built separately with the same id), top-left at `(left, top)`.
    pub fn board_card(&mut self, board: BoardId, name: &str, left: f32, top: f32) -> Id {
        let center = v2(left, top) + BOARD_CARD_SIZE * 0.5;
        let id = self.loose(ItemKind::BoardRef { board }, center, BOARD_CARD_SIZE, Role::Structure);
        if let Some(item) = self.doc.item_mut(id) {
            item.name = name.to_owned();
        }
        id
    }

    /// Lays out `sections` as walls in rows of `per_row`, each row under the tallest wall of the one above. After
    /// each wall is made, `extra(board, index, wall)` can stack more cards in it (a to-do list, swatches).
    pub fn sections(
        &mut self,
        per_row: usize,
        sections: &[Section],
        extra: &mut dyn FnMut(&mut BoardBuilder, usize, Id),
    ) -> Vec<Id> {
        let mut walls = Vec::with_capacity(sections.len());
        let mut top = ROW_TOP;
        for (row_index, row) in sections.chunks(per_row).enumerate() {
            let mut row_walls = Vec::with_capacity(row.len());
            for (column, section) in row.iter().enumerate() {
                let left = BoardBuilder::column(column);
                let wall = self.section(section.title, left, top, section.help, section.example);
                extra(self, row_index * per_row + column, wall);
                row_walls.push(wall);
            }
            self.settle();
            top = self.bottom_of(&row_walls);
            walls.extend(row_walls);
        }
        walls
    }

    /// A kanban with these columns and `(title, column position)` tickets, top-left at `(left, top)`.
    pub fn kanban(&mut self, title: &str, columns: &[&str], tickets: &[(&str, u64)], left: f32, top: f32, role: Role) {
        let column = |name: &&str| KanbanColumn { id: Default::default(), name: (*name).into(), color: None };
        let ticket = |(text, position): &(&str, u64)| Ticket {
            title: (*text).into(),
            column: ColumnId(*position),
            ..Default::default()
        };
        let kanban = Kanban {
            title: title.into(),
            columns: columns.iter().map(column).collect(),
            tickets: tickets.iter().map(ticket).collect(),
        };
        let size = crate::command::default_size(&ItemKind::Kanban(Kanban::default()));
        self.loose(ItemKind::Kanban(kanban), v2(left, top) + size * 0.5, size, role);
    }

    /// Links two cards with an arrow.
    pub fn link(&mut self, from: Id, to: Id) {
        self.doc.add_link(from, to);
    }

    /// A wall titled `title` with a help note that says what goes in it (structure) and, when given, an example
    /// that the template's "without samples" option drops.
    pub fn section(&mut self, title: &str, left: f32, top: f32, help: &str, example: Option<&str>) -> Id {
        let wall = self.wall(title, left, top);
        self.note(wall, help, Role::Structure);
        if let Some(example) = example {
            self.note(wall, example, Role::Sample);
        }
        wall
    }

    /// A zone frame (a slide) with its slide order `order`, top-left at `(left, top)`.
    pub fn zone(&mut self, title: &str, order: f64, top_left: V2, size: V2) -> Id {
        let zone = Zone { title: title.to_owned(), order };
        self.loose(ItemKind::Zone(zone), top_left + size * 0.5, size, Role::Structure)
    }

    /// Lays the walls out now, so [`BoardBuilder::bottom_of`] knows how tall they grew.
    pub fn settle(&mut self) {
        wall::layout(&mut self.doc);
    }

    /// The lowest edge of `items` after [`BoardBuilder::settle`], where the next row of walls can start.
    pub fn bottom_of(&self, items: &[Id]) -> f32 {
        let bottom = |id: &Id| self.doc.item(*id).map(|item| item.transform.aabb().max.y);
        items.iter().filter_map(bottom).fold(ROW_TOP, f32::max) + WALL_GAP
    }

    pub fn finish(mut self) -> TemplateBoard {
        wall::layout(&mut self.doc);
        TemplateBoard {
            id: self.id,
            name: self.name,
            kind: BoardKind::Board,
            settings: Default::default(),
            doc: self.doc,
            sample_items: self.samples,
        }
    }
}

/// The height of a note stacked in a wall for its text: the lines it wraps to, counting a line break as a new line.
fn note_height(text: &str) -> f32 {
    let lines: usize = text.lines().map(|line| line.chars().count().div_ceil(NOTE_LINE_CHARS).max(1)).sum();
    (lines as f32 * NOTE_LINE_HEIGHT + NOTE_PADDING).max(NOTE_MIN_HEIGHT)
}

/// A table with these column names and rows of cells. Columns and rows get their ids when the template is applied.
pub fn table(title: &str, columns: &[&str], rows: &[&[&str]]) -> ItemKind {
    let columns = columns.iter().map(|name| TableColumn::named(name)).collect();
    let rows = rows
        .iter()
        .map(|row| {
            // Without column ids a new table's cells are keyed by the column's position.
            let cells = row.iter().enumerate().map(|(position, text)| (ColumnId(position as u64), (*text).to_owned()));
            TableRow { cells: cells.collect(), ..Default::default() }
        })
        .collect();
    ItemKind::Table(Table { title: title.to_owned(), columns, rows, ..Default::default() })
}

/// One wall of a template: its title, what goes in it, and an example the "without samples" option drops.
#[derive(Clone, Copy)]
pub struct Section {
    pub title: &'static str,
    pub help: &'static str,
    pub example: Option<&'static str>,
}

/// A section with an example.
pub const fn section(title: &'static str, help: &'static str, example: &'static str) -> Section {
    Section { title, help, example: Some(example) }
}

/// A section with no example.
pub const fn bare(title: &'static str, help: &'static str) -> Section {
    Section { title, help, example: None }
}

/// No extra cards in any wall.
pub fn no_extras(_: &mut BoardBuilder, _: usize, _: Id) {}

/// A to-do list with these tasks, none done.
pub fn todo(title: &str, tasks: &[&str]) -> ItemKind {
    let tasks = tasks
        .iter()
        .enumerate()
        .map(|(index, text)| Task { id: TaskId(index as u64 + 1), text: (*text).to_owned(), ..Default::default() })
        .collect();
    ItemKind::Todo(TodoList { title: title.to_owned(), tasks })
}

/// A swatch of the template's colour `color`.
pub fn swatch(color: ColorId) -> ItemKind {
    ItemKind::Swatch(Swatch { color, format: Default::default(), style: Default::default() })
}

/// Project colours for a template, numbered from 1 in the template's own ids. `hex` must be valid.
pub fn colors(named: &[(&str, &str)]) -> Vec<ProjectColor> {
    let mut colors = Vec::with_capacity(named.len());
    for (index, (name, hex)) in named.iter().enumerate() {
        let value = Color16::from_hex(hex).expect("system template colours are valid hex");
        let id = ColorId(index as u64 + 1);
        colors.push(ProjectColor { id, name: (*name).to_owned(), value, is_in_palette: true });
    }
    colors
}

/// A template of one board.
pub fn single(board: BoardBuilder) -> TemplateContent {
    TemplateContent { boards: vec![board.finish()], ..Default::default() }
}
