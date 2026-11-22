//! Where everything sits on a table card, in world units from the card's top-left corner: the title, the header
//! row, the row numbers, the cells (merged blocks included), "+ Row" and "+ Column".
//!
//! Rows hidden by a filter take no room. Every row has the same height, so finding the rows on screen and the row
//! under the pointer is arithmetic, not a scan: a table of 10 000 rows paints only the few dozen it shows.

use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};
use fc_core::kinds::Table;
use std::collections::HashMap;
use std::ops::Range;

/// Inset of the content from the card's edges.
pub const PADDING: f32 = 12.0;
pub const TITLE_HEIGHT: f32 = 32.0;
pub const HEADER_HEIGHT: f32 = 32.0;
pub const ROW_HEIGHT: f32 = 32.0;
/// Width of the row numbers on the left (A1 references count rows from 1).
pub const GUTTER_WIDTH: f32 = 36.0;
/// Height of the "+ Row" band under the rows.
pub const FOOTER_HEIGHT: f32 = 28.0;
/// Width of the "+" button right of the header.
pub const ADD_COLUMN_WIDTH: f32 = 32.0;
/// How far from a column's right edge the pointer still grabs it for resizing (each side).
const EDGE_GRAB: f32 = 4.0;

/// The geometry of one table at its column widths, for the rows a filter lets through.
#[derive(Clone, Debug)]
pub struct TableLayout {
    /// The card's size: it follows the columns and the shown rows.
    pub size: Vec2,
    pub title: Rect,
    /// The header row over the columns (row numbers excluded).
    pub header: Rect,
    /// Left edge of each column, then the right edge of the last one (`columns + 1` values).
    pub column_x: Vec<f32>,
    /// Top of the first row.
    pub body_top: f32,
    /// The stored row shown at each position, top to bottom.
    pub rows: Vec<usize>,
    /// The position of each stored row, `None` when a filter hides it.
    positions: Vec<Option<usize>>,
    pub add_row: Rect,
    pub add_column: Rect,
    blocks: Vec<Block>,
    /// Cells of a merged block (stored row, column), the anchor included: index into `blocks`.
    covered: HashMap<(usize, usize), usize>,
}

/// A merged block as it shows: anchored at stored `row` and `column`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    pub row: usize,
    pub column: usize,
    pub rect: Rect,
}

/// What is under a point of the card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableHit {
    Title,
    /// A column's header, by column position.
    Header(usize),
    /// The right edge of a column's header, where a drag resizes it.
    ColumnEdge(usize),
    /// A row's number, by stored row.
    RowNumber(usize),
    /// A cell, by stored row and column position. A merged block answers with its anchor.
    Cell { row: usize, column: usize },
    AddRow,
    AddColumn,
}

impl TableLayout {
    /// The layout of `table` showing the stored rows `shown`, in order.
    pub fn new(table: &Table, shown: Vec<usize>) -> Self {
        let left = PADDING + GUTTER_WIDTH;
        let mut column_x = Vec::with_capacity(table.columns.len() + 1);
        let mut x = left;
        column_x.push(x);
        for column in &table.columns {
            x += column.width;
            column_x.push(x);
        }
        let columns_right = x;
        let title_width = columns_right + ADD_COLUMN_WIDTH - PADDING;
        let title = Rect::from_min_size(pos2(PADDING, PADDING), vec2(title_width, TITLE_HEIGHT));
        let header_top = title.max.y;
        let header = Rect::from_min_max(pos2(left, header_top), pos2(columns_right, header_top + HEADER_HEIGHT));
        let add_column = Rect::from_min_size(pos2(columns_right, header_top), vec2(ADD_COLUMN_WIDTH, HEADER_HEIGHT));
        let body_top = header.max.y;
        let body_bottom = body_top + shown.len() as f32 * ROW_HEIGHT;
        let add_row = Rect::from_min_max(pos2(PADDING, body_bottom), pos2(columns_right, body_bottom + FOOTER_HEIGHT));
        let size = vec2(columns_right + ADD_COLUMN_WIDTH + PADDING, add_row.max.y + PADDING);
        let mut positions = vec![None; table.rows.len()];
        for (position, row) in shown.iter().enumerate() {
            if let Some(slot) = positions.get_mut(*row) {
                *slot = Some(position);
            }
        }
        let mut layout = TableLayout {
            size,
            title,
            header,
            column_x,
            body_top,
            rows: shown,
            positions,
            add_row,
            add_column,
            blocks: Vec::new(),
            covered: HashMap::new(),
        };
        layout.place_merges(table);
        layout
    }

    /// Merged blocks whose anchor row shows. A block covers the shown rows of its stored range.
    fn place_merges(&mut self, table: &Table) {
        for row in 0..table.rows.len() {
            if self.positions[row].is_none() {
                continue;
            }
            for column in 0..table.columns.len() {
                let Some((rows, columns)) = table.merge_span(row, column) else { continue };
                if rows == 1 && columns == 1 {
                    continue;
                }
                let shown_rows: Vec<usize> = (row..row + rows).filter_map(|stored| self.positions[stored]).collect();
                let (Some(first), Some(last)) = (shown_rows.first(), shown_rows.last()) else { continue };
                let top = self.row_top(*first);
                let bottom = self.row_top(*last) + ROW_HEIGHT;
                let left = self.column_x[column];
                let right = self.column_x[column + columns];
                let rect = Rect::from_min_max(pos2(left, top), pos2(right, bottom));
                let index = self.blocks.len();
                self.blocks.push(Block { row, column, rect });
                for covered_row in row..row + rows {
                    for covered_column in column..column + columns {
                        self.covered.insert((covered_row, covered_column), index);
                    }
                }
            }
        }
    }

    fn row_top(&self, position: usize) -> f32 {
        self.body_top + position as f32 * ROW_HEIGHT
    }

    /// The position of a stored row, `None` when hidden.
    pub fn position(&self, row: usize) -> Option<usize> {
        self.positions.get(row).copied().flatten()
    }

    /// The row number box of a shown position.
    pub fn row_number(&self, position: usize) -> Rect {
        let top = self.row_top(position);
        Rect::from_min_size(pos2(PADDING, top), vec2(GUTTER_WIDTH, ROW_HEIGHT))
    }

    /// The whole row (cells only) at a shown position.
    #[cfg(test)]
    pub fn row_rect(&self, position: usize) -> Rect {
        let top = self.row_top(position);
        Rect::from_min_max(pos2(self.header.min.x, top), pos2(self.header.max.x, top + ROW_HEIGHT))
    }

    /// The column's header box.
    pub fn header_cell(&self, column: usize) -> Rect {
        let (left, right) = (self.column_x[column], self.column_x[column + 1]);
        Rect::from_min_max(pos2(left, self.header.min.y), pos2(right, self.header.max.y))
    }

    /// The box a cell shows in: its own, or its merged block's. `None` when the row is hidden.
    pub fn cell_rect(&self, row: usize, column: usize) -> Option<Rect> {
        if let Some(block) = self.covered.get(&(row, column)) {
            return Some(self.blocks[*block].rect);
        }
        let top = self.row_top(self.position(row)?);
        let left = *self.column_x.get(column)?;
        let right = *self.column_x.get(column + 1)?;
        Some(Rect::from_min_max(pos2(left, top), pos2(right, top + ROW_HEIGHT)))
    }

    /// The anchor of the merged block a cell is part of (the cell itself when it isn't merged).
    pub fn anchor(&self, row: usize, column: usize) -> (usize, usize) {
        match self.covered.get(&(row, column)) {
            Some(block) => (self.blocks[*block].row, self.blocks[*block].column),
            None => (row, column),
        }
    }

    /// Whether a cell is hidden under another cell's merged block.
    pub fn is_covered(&self, row: usize, column: usize) -> bool {
        self.anchor(row, column) != (row, column)
    }

    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// Shown positions whose rows cross the local band `top..bottom`.
    pub fn positions_between(&self, top: f32, bottom: f32) -> Range<usize> {
        let first = ((top - self.body_top) / ROW_HEIGHT).floor().max(0.0) as usize;
        let end = ((bottom - self.body_top) / ROW_HEIGHT).ceil().max(0.0) as usize;
        first.min(self.rows.len())..end.min(self.rows.len())
    }

    /// The column position at local `x`, `None` outside the columns.
    pub fn column_at(&self, x: f32) -> Option<usize> {
        if x < self.column_x[0] || x >= *self.column_x.last()? {
            return None;
        }
        Some(self.column_x.partition_point(|edge| *edge <= x) - 1)
    }

    /// The shown position at local `y`, `None` outside the rows.
    pub fn position_at(&self, y: f32) -> Option<usize> {
        if y < self.body_top {
            return None;
        }
        let position = ((y - self.body_top) / ROW_HEIGHT) as usize;
        (position < self.rows.len()).then_some(position)
    }

    pub fn hit(&self, local: Pos2) -> Option<TableHit> {
        if self.title.contains(local) {
            return Some(TableHit::Title);
        }
        if self.add_column.contains(local) {
            return Some(TableHit::AddColumn);
        }
        if self.add_row.contains(local) {
            return Some(TableHit::AddRow);
        }
        if self.header.expand2(vec2(EDGE_GRAB, 0.0)).contains(local) {
            return Some(self.header_hit(local.x));
        }
        let position = self.position_at(local.y)?;
        let row = self.rows[position];
        if local.x >= PADDING && local.x < self.header.min.x {
            return Some(TableHit::RowNumber(row));
        }
        let column = self.column_at(local.x)?;
        let (row, column) = self.anchor(row, column);
        Some(TableHit::Cell { row, column })
    }

    /// A header edge when the pointer is near a column's right edge, else the column under it.
    fn header_hit(&self, x: f32) -> TableHit {
        for (column, edge) in self.column_x.iter().enumerate().skip(1) {
            if (x - edge).abs() <= EDGE_GRAB {
                return TableHit::ColumnEdge(column - 1);
            }
        }
        let last = self.column_x.len().saturating_sub(2);
        TableHit::Header(self.column_at(x).unwrap_or(last))
    }

    /// The column slot (0 = first) a column dragged to local `x` lands in, counted after taking it out.
    pub fn column_slot(&self, x: f32, dragged: usize) -> usize {
        let centers = self.column_x.windows(2).map(|edges| (edges[0] + edges[1]) * 0.5);
        centers.enumerate().filter(|(column, center)| *column != dragged && *center < x).count()
    }

    /// The row slot (0 = first stored row) a row dragged to local `y` lands in, counted after taking it out. Rows
    /// hidden by a filter keep their place, so the slot is a stored position.
    pub fn row_slot(&self, y: f32, dragged: usize) -> usize {
        let position = ((y - self.body_top) / ROW_HEIGHT + 0.5).floor().max(0.0) as usize;
        let target = match self.rows.get(position) {
            Some(row) => *row,
            None => self.rows.last().map_or(0, |last| last + 1),
        };
        if target > dragged { target - 1 } else { target }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::ids::{ColumnId, RowId};
    use fc_core::kinds::{CellMerge, TableColumn, TableRow};

    fn table(rows: usize) -> Table {
        let column = |id: u64, name: &str| TableColumn { id: ColumnId(id), width: 100.0, ..TableColumn::named(name) };
        Table {
            columns: vec![column(1, "Shot"), column(2, "Length")],
            rows: (1..=rows as u64).map(|id| TableRow { id: RowId(id), ..Default::default() }).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn the_card_grows_with_its_columns_and_shown_rows() {
        let layout = TableLayout::new(&table(3), vec![0, 1, 2]);
        let width = PADDING * 2.0 + GUTTER_WIDTH + 200.0 + ADD_COLUMN_WIDTH;
        let height = PADDING * 2.0 + TITLE_HEIGHT + HEADER_HEIGHT + 3.0 * ROW_HEIGHT + FOOTER_HEIGHT;
        assert_eq!(layout.size, vec2(width, height));
        let filtered = TableLayout::new(&table(3), vec![2]);
        assert_eq!(filtered.size.y, height - 2.0 * ROW_HEIGHT);
    }

    #[test]
    fn a_point_finds_its_cell_header_edge_and_row_number() {
        let layout = TableLayout::new(&table(3), vec![0, 2]);
        let second_row_y = layout.body_top + ROW_HEIGHT * 1.5;
        let in_second_column = layout.column_x[1] + 10.0;
        assert_eq!(layout.hit(pos2(in_second_column, second_row_y)), Some(TableHit::Cell { row: 2, column: 1 }));
        assert_eq!(layout.hit(pos2(PADDING + 4.0, second_row_y)), Some(TableHit::RowNumber(2)));
        let header_y = layout.header.center().y;
        assert_eq!(layout.hit(pos2(layout.column_x[1] + 1.0, header_y)), Some(TableHit::ColumnEdge(0)));
        assert_eq!(layout.hit(pos2(in_second_column + 20.0, header_y)), Some(TableHit::Header(1)));
        assert_eq!(layout.hit(layout.add_row.center()), Some(TableHit::AddRow));
        assert_eq!(layout.hit(layout.add_column.center()), Some(TableHit::AddColumn));
    }

    #[test]
    fn a_merged_block_covers_its_cells_and_answers_with_its_anchor() {
        let mut merged = table(3);
        merged.merges.push(CellMerge { row: RowId(1), column: ColumnId(1), rows: 2, columns: 2 });
        let layout = TableLayout::new(&merged, vec![0, 1, 2]);
        let block = layout.cell_rect(0, 0).unwrap();
        assert_eq!(block.height(), ROW_HEIGHT * 2.0);
        assert_eq!(block.width(), 200.0);
        assert_eq!(layout.cell_rect(1, 1), Some(block));
        assert!(layout.is_covered(1, 1));
        let inside = pos2(layout.column_x[1] + 10.0, layout.body_top + ROW_HEIGHT * 1.5);
        assert_eq!(layout.hit(inside), Some(TableHit::Cell { row: 0, column: 0 }));
    }

    #[test]
    fn only_the_rows_in_a_band_are_listed() {
        let layout = TableLayout::new(&table(10_000), (0..10_000).collect());
        let top = layout.body_top + ROW_HEIGHT * 500.0;
        assert_eq!(layout.positions_between(top, top + ROW_HEIGHT * 20.0), 500..520);
        assert_eq!(layout.positions_between(-100.0, 0.0), 0..0);
    }

    #[test]
    fn drag_slots_count_after_taking_the_dragged_one_out() {
        let layout = TableLayout::new(&table(4), vec![0, 1, 2, 3]);
        assert_eq!(layout.column_slot(layout.column_x[2] + 10.0, 0), 1);
        assert_eq!(layout.column_slot(layout.column_x[0], 1), 0);
        let below_third = layout.body_top + ROW_HEIGHT * 3.0;
        assert_eq!(layout.row_slot(below_third, 0), 2);
        assert_eq!(layout.row_slot(layout.body_top, 3), 0);
    }
}
