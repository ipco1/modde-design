//! The worked-out view of each table on screen: formula values, the rows filters let through, the layout and what
//! every cell shows. Working it out runs every formula, so it happens once per change of the table, not per frame;
//! per frame the card hashes the table's content to find its view.
//!
//! The views live in egui's memory (cards get the `Context`, not the app), with a budget in cells and an eviction
//! rule, like the rich text layout cache.

use super::display::{self, CellShow, ShowContext};
use super::layout::TableLayout;
use eframe::egui::{self, mutex::Mutex};
use fc_core::kinds::Table;
use fc_core::kinds::table::cell::Region;
use fc_core::project_info::Person;
use fc_core::{BoardId, Document, Id};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

/// Cells kept worked out over all tables. A cell's view costs about 120 B (its `CellShow` and the text in it), so
/// 200 000 cells are about 24 MB: forty tables of 500 rows by 10 columns, far past a heavy mood board.
pub const MAX_CACHED_CELLS: usize = 200_000;
/// A view not drawn for this many frames is dropped (about 10 s at 60 fps).
pub const EVICT_AFTER_FRAMES: u64 = 600;

/// One table as the card paints it.
pub struct TableView {
    pub layout: TableLayout,
    /// `[stored row][column]`.
    pub cells: Vec<Vec<CellShow>>,
}

impl TableView {
    /// Works the view out (runs every formula).
    pub fn build(table: &Table, context: &ShowContext<'_>) -> Self {
        let values = table.evaluate();
        let shown =
            if table.filters.is_empty() { (0..table.rows.len()).collect() } else { table.visible_rows(&values) };
        let layout = TableLayout::new(table, shown);
        let cells = (0..table.rows.len())
            .map(|row| {
                let columns = 0..table.columns.len();
                columns.map(|column| display::show(table, &values, row, column, context)).collect()
            })
            .collect();
        TableView { layout, cells }
    }

    pub fn cell(&self, row: usize, column: usize) -> &CellShow {
        self.cells.get(row).and_then(|row| row.get(column)).unwrap_or(&CellShow::Empty)
    }

    fn cell_count(&self) -> usize {
        self.cells.iter().map(Vec::len).sum()
    }
}

struct Entry {
    key: u64,
    view: Arc<TableView>,
    last_used_frame: u64,
}

#[derive(Default)]
pub struct TableCache {
    entries: HashMap<(BoardId, Id), Entry>,
    cached_cells: usize,
}

/// What a table's view is worked out from, besides the table.
pub struct ViewInputs<'a> {
    pub board: BoardId,
    pub item: Id,
    pub region: Region,
    pub people: &'a [Person],
    pub doc: &'a Document,
}

impl TableCache {
    /// The view of `table`, worked out again only when the table, the region, the people or the board's page items
    /// changed.
    pub fn get(&mut self, frame: u64, table: &Table, inputs: &ViewInputs<'_>) -> Arc<TableView> {
        let key = content_key(table, inputs);
        let slot = (inputs.board, inputs.item);
        if let Some(entry) = self.entries.get_mut(&slot)
            && entry.key == key
        {
            entry.last_used_frame = frame;
            return entry.view.clone();
        }
        let pages = page_ids(inputs.doc, table);
        let page_exists = |page: Id| pages.contains(&page);
        let context = ShowContext { region: inputs.region, people: inputs.people, page_exists: &page_exists };
        let view = Arc::new(TableView::build(table, &context));
        let cells = view.cell_count();
        if let Some(old) = self.entries.insert(slot, Entry { key, view: view.clone(), last_used_frame: frame }) {
            self.cached_cells -= old.view.cell_count();
        }
        self.cached_cells += cells;
        self.evict(frame);
        view
    }

    /// Drops views not drawn for a while, then the least recently drawn ones while over budget. Views drawn this
    /// frame stay, so a frame with more cells on screen than the budget doesn't work them out again every frame.
    fn evict(&mut self, frame: u64) {
        let stale: Vec<(BoardId, Id)> = self
            .entries
            .iter()
            .filter(|(_, entry)| frame.saturating_sub(entry.last_used_frame) >= EVICT_AFTER_FRAMES)
            .map(|(slot, _)| *slot)
            .collect();
        for slot in stale {
            self.remove(slot);
        }
        while self.cached_cells > MAX_CACHED_CELLS {
            let oldest = self.entries.iter().min_by_key(|(_, entry)| entry.last_used_frame);
            let Some((slot, entry)) = oldest else { return };
            if entry.last_used_frame == frame {
                return;
            }
            let slot = *slot;
            self.remove(slot);
        }
    }

    fn remove(&mut self, slot: (BoardId, Id)) {
        if let Some(entry) = self.entries.remove(&slot) {
            self.cached_cells -= entry.view.cell_count();
        }
    }

    #[cfg(test)]
    fn cached_cells(&self) -> usize {
        self.cached_cells
    }
}

/// The page items the table's rows point at that exist on the board.
fn page_ids(doc: &Document, table: &Table) -> HashSet<Id> {
    let wanted: HashSet<Id> = table.rows.iter().filter_map(|row| row.page).collect();
    if wanted.is_empty() {
        return wanted;
    }
    doc.items.iter().map(|item| item.id).filter(|id| wanted.contains(id)).collect()
}

/// A hash of everything a view depends on. Linear in the table's text, which is far cheaper than its formulas.
/// The board's item count stands for its page items: deleting a row's page changes it.
fn content_key(table: &Table, inputs: &ViewInputs<'_>) -> u64 {
    let mut hasher = DefaultHasher::new();
    inputs.region.hash(&mut hasher);
    table.region.hash(&mut hasher);
    for person in inputs.people {
        person.id.hash(&mut hasher);
        person.name.hash(&mut hasher);
    }
    for column in &table.columns {
        column.id.hash(&mut hasher);
        column.kind.hash(&mut hasher);
        column.width.to_bits().hash(&mut hasher);
        column.currency.hash(&mut hasher);
        for option in &column.options {
            option.name.hash(&mut hasher);
            option.color.hash(&mut hasher);
        }
    }
    for row in &table.rows {
        row.id.hash(&mut hasher);
        row.page.hash(&mut hasher);
        for (column, text) in &row.cells {
            column.hash(&mut hasher);
            text.hash(&mut hasher);
        }
    }
    for merge in &table.merges {
        (merge.row, merge.column, merge.rows, merge.columns).hash(&mut hasher);
    }
    format!("{:?}", table.filters).hash(&mut hasher);
    if table.rows.iter().any(|row| row.page.is_some()) {
        inputs.doc.items.len().hash(&mut hasher);
    }
    hasher.finish()
}

/// The view of `table` from the app's one table cache (see [`TableCache::get`]).
pub fn shared_view(ctx: &egui::Context, table: &Table, inputs: &ViewInputs<'_>) -> Arc<TableView> {
    let key = egui::Id::unique("fc-table-view-cache");
    let cache = ctx.data_mut(|data| data.get_temp_mut_or_default::<SharedCache>(key).0.clone());
    let mut cache = cache.lock();
    cache.get(ctx.cumulative_pass_nr(), table, inputs)
}

#[derive(Clone, Default)]
struct SharedCache(Arc<Mutex<TableCache>>);

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::ids::{ColumnId, RowId};
    use fc_core::kinds::{TableColumn, TableRow};
    use std::collections::BTreeMap;

    fn sums(rows: u64) -> Table {
        let column = TableColumn { id: ColumnId(1), ..TableColumn::named("A") };
        let row = |id: u64| {
            let cells = BTreeMap::from([(ColumnId(1), id.to_string())]);
            TableRow { id: RowId(id), cells, ..Default::default() }
        };
        Table { columns: vec![column], rows: (1..=rows).map(row).collect(), ..Default::default() }
    }

    fn inputs(doc: &Document, item: Id) -> ViewInputs<'_> {
        ViewInputs { board: 1, item, region: Region::EnUs, people: &[], doc }
    }

    #[test]
    fn a_view_is_reused_until_the_table_changes() {
        let doc = Document::default();
        let mut cache = TableCache::default();
        let mut table = sums(3);
        let first = cache.get(0, &table, &inputs(&doc, 7));
        assert!(Arc::ptr_eq(&first, &cache.get(1, &table, &inputs(&doc, 7))));
        table.rows[0].cells.insert(ColumnId(1), "=A2+A3".into());
        let changed = cache.get(2, &table, &inputs(&doc, 7));
        assert!(!Arc::ptr_eq(&first, &changed));
        assert_eq!(changed.cell(0, 0), &CellShow::Number("5".into()));
        assert_eq!(cache.cached_cells(), 3);
    }

    #[test]
    fn the_cache_keeps_its_cell_budget_by_dropping_the_least_recently_drawn_view() {
        let doc = Document::default();
        let mut cache = TableCache::default();
        let big = sums((MAX_CACHED_CELLS / 2 + 1) as u64);
        cache.get(0, &big, &inputs(&doc, 1));
        cache.get(1, &big, &inputs(&doc, 2));
        assert_eq!(cache.entries.len(), 1, "the view drawn first is dropped");
        assert!(cache.entries.contains_key(&(1, 2)));
        assert!(cache.cached_cells() <= MAX_CACHED_CELLS);
    }

    #[test]
    fn a_view_not_drawn_for_a_while_is_dropped() {
        let doc = Document::default();
        let mut cache = TableCache::default();
        cache.get(0, &sums(2), &inputs(&doc, 1));
        cache.get(EVICT_AFTER_FRAMES, &sums(2), &inputs(&doc, 2));
        assert_eq!(cache.entries.len(), 1);
        assert_eq!(cache.cached_cells(), 2);
    }
}
