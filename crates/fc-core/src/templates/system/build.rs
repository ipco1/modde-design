//! A small builder for the system templates: walls with stacked cards, loose cards, headings, board cards, and
//! the sample marks (DR9.1.3).

use crate::color::Color16;
use crate::ids::{ColorId, TaskId};
use crate::kinds::{Swatch, Task, TodoList};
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
/// Height of a card stacked in a wall when its content doesn't decide it; notes grow to fit their text.
pub const CARD_HEIGHT: f32 = 80.0;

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

    /// A card stacked at the end of `wall`. Notes start [`CARD_HEIGHT`] high and grow to their text; other kinds
    /// take their usual height, so the stack is laid out right before the cards first draw.
    pub fn stack(&mut self, wall: Id, kind: ItemKind, role: Role) -> Id {
        let width = wall::DEFAULT_WIDTH - wall::PAD * 2.0;
        let height = match &kind {
            ItemKind::Note { .. } => CARD_HEIGHT,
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

    /// Links two cards with an arrow.
    pub fn link(&mut self, from: Id, to: Id) {
        self.doc.add_link(from, to);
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
