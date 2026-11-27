//! The open board's spatial index (DR3.1): item and link bounds in a uniform grid of world cells, plus the data
//! every frame needs that only changes with the board (draw order, cards per wall, content bounds).
//!
//! It is rebuilt when the board changes ([`BoardIndex::refresh`], keyed on `FrankApp::doc_revision`), never per
//! frame. Hit testing, culling, the minimap, the scrollbars and smart guides read it, so a frame costs what is on
//! screen instead of what is on the board.
//!
//! The grid is a hash of cells, so empty space costs nothing and negative coordinates work like positive ones.
//! An item goes into every cell its bounds touch; one that would touch more than [`MAX_CELLS_PER_ITEM`] cells (a
//! huge wall, an image zoomed far in) goes into a short `large` list that every query checks instead.

use super::items::draw_order;
use fc_core::link::Endpoint;
use fc_core::{Aabb, BoardId, Document, Id, ItemKind, V2, v2};
use std::collections::HashMap;

/// Side of one grid cell (world units). About two cards wide: a query at 100 % zoom touches a few dozen cells.
/// How far a link's drawn path may reach past its ends and waypoints (world units): curve bow plus label.
const LINK_BOUNDS_MARGIN: f32 = 96.0;
const CELL_SIZE: f32 = 512.0;
/// An item spanning more cells than this (a 4096-unit square) is checked by every query instead.
const MAX_CELLS_PER_ITEM: i64 = 64;
/// Extra hit distance around a path's outline (world units), as in `Document::item_contains`.
const PATH_HIT_SLOP: f32 = 6.0;

/// What the index was built from. Any change rebuilds it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct IndexKey {
    board: BoardId,
    revision: u64,
    /// Guards against a `doc` replaced without a revision bump (tests do that).
    item_count: usize,
    link_count: usize,
    next_id: Id,
    /// The animation time the transforms were sampled at.
    time_bits: u32,
}

type Cell = (i32, i32);

#[derive(Default)]
pub struct BoardIndex {
    key: Option<IndexKey>,
    /// Counts rebuilds, so caches built from the index (the minimap's boxes) know when to rebuild too.
    generation: u64,
    /// World bounds of each item, in `doc.items` order, as drawn (rotation included).
    bounds: Vec<Aabb>,
    cells: HashMap<Cell, Vec<u32>>,
    /// Items too big for the grid; every query checks them.
    large: Vec<u32>,
    /// World bounds of each link, in `doc.links` order (`None` when an end isn't an item on this board).
    link_bounds: Vec<Option<Aabb>>,
    /// Bounds of every item, `None` on an empty board.
    content: Option<Aabb>,
    /// Item indices back to front, each wall followed by its cards.
    draw_order: Vec<usize>,
    wall_counts: HashMap<Id, usize>,
}

impl IndexKey {
    fn of(doc: &Document, board: BoardId, revision: u64, time: f32) -> Self {
        IndexKey {
            board,
            revision,
            item_count: doc.items.len(),
            link_count: doc.links.len(),
            next_id: doc.next_id,
            time_bits: time.to_bits(),
        }
    }
}

impl BoardIndex {
    /// Rebuilds the index if the board changed since the last build.
    pub fn refresh(&mut self, doc: &Document, board: BoardId, revision: u64, time: f32) {
        let key = IndexKey::of(doc, board, revision, time);
        if self.key != Some(key) {
            self.rebuild(doc, time);
            self.key = Some(key);
            self.generation += 1;
        }
    }

    /// Whether the index still describes `doc`. A command dispatched earlier in this frame makes it stale until the
    /// next [`Self::refresh`].
    pub fn is_fresh(&self, doc: &Document, board: BoardId, revision: u64, time: f32) -> bool {
        self.key == Some(IndexKey::of(doc, board, revision, time))
    }

    fn rebuild(&mut self, doc: &Document, time: f32) {
        self.bounds.clear();
        self.cells.clear();
        self.large.clear();
        self.content = None;
        for (index, item) in doc.items.iter().enumerate() {
            let bounds = doc.transform_at(item, time).aabb();
            self.content = Some(match self.content {
                None => bounds,
                Some(all) => union(all, bounds),
            });
            self.bounds.push(bounds);
            let slop = match &item.kind {
                ItemKind::Path { .. } => item.style.stroke_width * 0.5 + PATH_HIT_SLOP,
                _ => 0.0,
            };
            self.insert(index as u32, expand(bounds, slop));
        }
        let index_by_id: HashMap<Id, usize> = doc.items.iter().enumerate().map(|(i, item)| (item.id, i)).collect();
        let end_bounds = |end: &Endpoint| match end {
            Endpoint::Item { item, .. } => index_by_id.get(item).map(|i| self.bounds[*i]),
            Endpoint::Point { point } => Some(Aabb { min: *point, max: *point }),
        };
        self.link_bounds = doc
            .links
            .iter()
            .map(|link| {
                let (from, to) = (end_bounds(&link.from)?, end_bounds(&link.to)?);
                let mut bounds = union(from, to);
                for waypoint in &link.waypoints {
                    bounds = union(bounds, Aabb { min: *waypoint, max: *waypoint });
                }
                // Curves through waypoints can bow past their points, and wide lines past their path.
                Some(expand(bounds, LINK_BOUNDS_MARGIN + link.width))
            })
            .collect();
        let (order, wall_counts) = draw_order(doc);
        self.draw_order = order;
        self.wall_counts = wall_counts;
    }

    fn insert(&mut self, index: u32, bounds: Aabb) {
        let (min, max) = cell_range(bounds);
        let cell_count = (i64::from(max.0) - i64::from(min.0) + 1) * (i64::from(max.1) - i64::from(min.1) + 1);
        if cell_count > MAX_CELLS_PER_ITEM {
            self.large.push(index);
            return;
        }
        for x in min.0..=max.0 {
            for y in min.1..=max.1 {
                self.cells.entry((x, y)).or_default().push(index);
            }
        }
    }

    /// Indices (into `doc.items`) of the items whose bounds touch `area`, in ascending order (back to front, walls
    /// before their cards aside).
    pub fn items_in(&self, area: Aabb) -> Vec<usize> {
        let mut found = self.candidates(area);
        found.retain(|index| self.bounds[*index].intersects(&area));
        found
    }

    /// Items whose grid cells touch `area`, sorted and without repeats. A superset of [`Self::items_in`]: a path's
    /// hit slop is in its cells but not in its bounds.
    fn candidates(&self, area: Aabb) -> Vec<usize> {
        let (min, max) = cell_range(area);
        let cell_count = (i64::from(max.0) - i64::from(min.0) + 1) * (i64::from(max.1) - i64::from(min.1) + 1);
        let mut found: Vec<usize> = self.large.iter().map(|index| *index as usize).collect();
        // Zoomed far out, the area covers more cells than the board has: walk the board's cells instead.
        if cell_count > self.cells.len() as i64 {
            let is_inside = |cell: &Cell| (min.0..=max.0).contains(&cell.0) && (min.1..=max.1).contains(&cell.1);
            for (_, indices) in self.cells.iter().filter(|(cell, _)| is_inside(cell)) {
                found.extend(indices.iter().map(|index| *index as usize));
            }
        } else {
            for x in min.0..=max.0 {
                for y in min.1..=max.1 {
                    if let Some(indices) = self.cells.get(&(x, y)) {
                        found.extend(indices.iter().map(|index| *index as usize));
                    }
                }
            }
        }
        found.sort_unstable();
        found.dedup();
        found
    }

    /// Topmost item under the world point `point`, as `Document::hit_test` finds it, but only looking at the items
    /// near the point. Cards in a wall are drawn above their wall, so they win over it.
    pub fn hit(&self, doc: &Document, point: V2, time: f32) -> Option<Id> {
        let near = self.candidates(Aabb { min: point, max: point });
        let contains = |index: &&usize| {
            doc.items.get(**index).is_some_and(|item| !item.is_hidden && doc.item_contains(item, point, time))
        };
        let topmost = &doc.items[*near.iter().rev().find(contains)?];
        if !matches!(topmost.kind, ItemKind::Wall { .. }) {
            return Some(topmost.id);
        }
        let card = near.iter().rev().map(|index| &doc.items[*index]).find(|item| {
            item.parent == Some(topmost.id) && doc.transform_at(item, time).aabb().contains(point)
        });
        Some(card.unwrap_or(topmost).id)
    }

    /// Changes every time the index is rebuilt.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Bounds of the link at `index` in `doc.links` (its ends, waypoints and a margin), `None` if an end is missing.
    pub fn link_bounds(&self, index: usize) -> Option<Aabb> {
        self.link_bounds.get(index).copied().flatten()
    }

    /// Bounds of every item on the board, `None` when it is empty.
    pub fn content_bounds(&self) -> Option<Aabb> {
        self.content
    }

    /// Bounds of every item, in `doc.items` order.
    pub fn item_bounds(&self) -> &[Aabb] {
        &self.bounds
    }

    /// Item indices back to front, each wall immediately followed by its cards.
    pub fn draw_order(&self) -> &[usize] {
        &self.draw_order
    }

    /// Number of cards stacked in each wall.
    pub fn wall_counts(&self) -> &HashMap<Id, usize> {
        &self.wall_counts
    }
}

/// The smallest box holding `a` and `b`.
pub fn union(a: Aabb, b: Aabb) -> Aabb {
    Aabb { min: a.min.min(b.min), max: a.max.max(b.max) }
}

/// `bounds` grown by `margin` on every side.
pub fn expand(bounds: Aabb, margin: f32) -> Aabb {
    Aabb { min: bounds.min - v2(margin, margin), max: bounds.max + v2(margin, margin) }
}

/// First and last grid cell `bounds` touches.
fn cell_range(bounds: Aabb) -> (Cell, Cell) {
    (cell_of(bounds.min), cell_of(bounds.max))
}

fn cell_of(point: V2) -> Cell {
    // `as` saturates, so far-away or non-finite points land in an edge cell instead of wrapping around.
    ((point.x / CELL_SIZE).floor() as i32, (point.y / CELL_SIZE).floor() as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::{Command, Workspace, command};

    /// A board with `count` cards scattered over positive and negative coordinates, plus one huge rectangle.
    fn board(count: usize) -> (Workspace, BoardId) {
        let mut ws = Workspace::default();
        let board = ws.add_project("Index");
        let create = |kind: ItemKind, pos: V2, size: V2| {
            Command::ItemCreate(command::ItemCreate {
                board,
                kind,
                pos: Some(pos),
                size: Some(size),
                name: None,
                wall: None,
                index: None,
            })
        };
        for i in 0..count {
            // A cheap scatter: deterministic, overlapping, on both sides of the origin.
            let x = ((i * 7919) % 6000) as f32 - 3000.0;
            let y = ((i * 104_729) % 4000) as f32 - 2000.0;
            let kind = if i % 3 == 0 { ItemKind::Ellipse } else { ItemKind::Note { text: String::new() } };
            fc_core::command::apply(&mut ws, &create(kind, v2(x, y), v2(220.0, 140.0)), &Default::default()).unwrap();
        }
        let huge = create(ItemKind::Rect { radius: 0.0 }, v2(500.0, 0.0), v2(9000.0, 9000.0));
        fc_core::command::apply(&mut ws, &huge, &Default::default()).unwrap();
        (ws, board)
    }

    #[test]
    fn indexed_hit_finds_the_same_item_as_a_full_scan() {
        let (ws, board) = board(400);
        let doc = &ws.board(board).unwrap().doc;
        let mut index = BoardIndex::default();
        index.refresh(doc, board, 1, 0.0);
        for i in 0..2000 {
            let point = v2(((i * 37) % 8000) as f32 - 4000.0, ((i * 53) % 6000) as f32 - 3000.0);
            assert_eq!(index.hit(doc, point, 0.0), super::super::hit::hit(doc, point, 0.0), "at {point:?}");
        }
    }

    #[test]
    fn items_in_returns_exactly_the_items_whose_bounds_touch_the_area() {
        let (ws, board) = board(400);
        let doc = &ws.board(board).unwrap().doc;
        let mut index = BoardIndex::default();
        index.refresh(doc, board, 1, 0.0);
        for area in [
            Aabb { min: v2(-500.0, -500.0), max: v2(300.0, 200.0) },
            Aabb { min: v2(-1e6, -1e6), max: v2(1e6, 1e6) },
            Aabb { min: v2(20_000.0, 0.0), max: v2(20_100.0, 100.0) },
        ] {
            let expected: Vec<usize> = (0..doc.items.len())
                .filter(|i| doc.transform_at(&doc.items[*i], 0.0).aabb().intersects(&area))
                .collect();
            assert_eq!(index.items_in(area), expected, "area {area:?}");
        }
    }

    #[test]
    fn the_index_rebuilds_only_when_its_key_changes() {
        let (mut ws, board) = board(10);
        let mut index = BoardIndex::default();
        index.refresh(&ws.board(board).unwrap().doc, board, 1, 0.0);
        let content = index.content_bounds().unwrap();
        let far = Command::ItemCreate(command::ItemCreate {
            board,
            kind: ItemKind::Ellipse,
            pos: Some(v2(50_000.0, 0.0)),
            size: Some(v2(10.0, 10.0)),
            name: None,
            wall: None,
            index: None,
        });
        fc_core::command::apply(&mut ws, &far, &Default::default()).unwrap();
        let doc = &ws.board(board).unwrap().doc;
        // Same revision but a different item count still rebuilds (a replaced doc).
        index.refresh(doc, board, 1, 0.0);
        assert!(index.content_bounds().unwrap().max.x > content.max.x);
        assert_eq!(index.draw_order().len(), doc.items.len());
    }
}
