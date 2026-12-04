//! The open board's spatial index (DR3.1): item and link bounds in a uniform grid of world cells, plus the data
//! every frame needs that only changes with the board (draw order, cards per wall, content bounds).
//!
//! It is kept up to date when the board changes ([`BoardIndex::refresh`], keyed on `FrankApp::doc_revision`), never
//! per frame. Hit testing, culling, the minimap, the scrollbars and smart guides read it, so a frame costs what is
//! on screen instead of what is on the board.
//!
//! Every command bumps the revision, and a drag sends one every frame. When the items are all what they were (same
//! ids, walls and hit slop, see [`ItemShape`]) and only some of them are somewhere else, the index follows those
//! items instead of rebuilding every cell; any other change rebuilds it.
//!
//! The grid is a hash of cells, so empty space costs nothing and negative coordinates work like positive ones.
//! An item goes into every cell its bounds touch; one that would touch more than [`MAX_CELLS_PER_ITEM`] cells (a
//! huge wall, an image zoomed far in) goes into a short `large` list that every query checks instead.

use super::items::draw_order;
use fc_core::link::Endpoint;
use fc_core::{Aabb, BoardId, Document, Id, Item, ItemKind, V2, v2};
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

/// What the index keeps of an item besides its bounds: who it is, the wall it is in, and the slop its hit area gets.
/// While every item has the shape it had, a new revision is a change of places only.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ItemShape {
    id: Id,
    parent: Option<Id>,
    is_wall: bool,
    /// The bits of the hit slop (`f32` has no equality that treats a number like itself).
    slop_bits: u32,
}

impl ItemShape {
    fn of(item: &Item) -> Self {
        ItemShape {
            id: item.id,
            parent: item.parent,
            is_wall: matches!(item.kind, ItemKind::Wall { .. }),
            slop_bits: hit_slop(item).to_bits(),
        }
    }
}

#[derive(Default)]
pub struct BoardIndex {
    key: Option<IndexKey>,
    /// Changes every time the bounds, links or draw order the index holds change, so caches built from the index
    /// (the minimap's boxes) know when to rebuild too.
    generation: u64,
    /// How many times every cell was built from scratch, to check that a drag only follows the moved items.
    #[cfg(test)]
    rebuild_count: u64,
    /// The shape of each item, in `doc.items` order.
    shapes: Vec<ItemShape>,
    /// Index into `doc.items` of each item, for the ends of links.
    index_by_id: HashMap<Id, usize>,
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

    /// Whether `other` is the same board at the same time with the same number of items and links, a later revision
    /// of it.
    fn differs_only_in_revision(self, other: IndexKey) -> bool {
        IndexKey { revision: other.revision, ..self } == other
    }
}

impl BoardIndex {
    /// Brings the index up to date if the board changed since the last call.
    pub fn refresh(&mut self, doc: &Document, board: BoardId, revision: u64, time: f32) {
        let key = IndexKey::of(doc, board, revision, time);
        let is_followed = match self.key {
            Some(built) if built == key => return,
            Some(built) => built.differs_only_in_revision(key) && self.follow_changes(doc, time),
            None => false,
        };
        if !is_followed {
            self.rebuild(doc, time);
        }
        self.key = Some(key);
    }

    /// Whether the index still describes `doc`. A command dispatched earlier in this frame makes it stale until the
    /// next [`Self::refresh`].
    pub fn is_fresh(&self, doc: &Document, board: BoardId, revision: u64, time: f32) -> bool {
        self.key == Some(IndexKey::of(doc, board, revision, time))
    }

    /// Builds every cell, bound and the draw order from `doc`.
    fn rebuild(&mut self, doc: &Document, time: f32) {
        self.shapes = doc.items.iter().map(ItemShape::of).collect();
        self.index_by_id = doc.items.iter().enumerate().map(|(index, item)| (item.id, index)).collect();
        self.bounds.clear();
        self.cells.clear();
        self.large.clear();
        for (index, item) in doc.items.iter().enumerate() {
            let bounds = doc.transform_at(item, time).aabb();
            self.bounds.push(bounds);
            self.insert(index as u32, expand(bounds, hit_slop(item)));
        }
        self.content = content_of(&self.bounds);
        self.link_bounds = link_bounds_of(doc, &self.index_by_id, &self.bounds);
        let (order, wall_counts) = draw_order(doc);
        self.draw_order = order;
        self.wall_counts = wall_counts;
        self.generation += 1;
        #[cfg(test)]
        {
            self.rebuild_count += 1;
        }
    }

    /// Follows a change that left every item what it was: the items now somewhere else (moved, resized, turned, a
    /// wall's cards re-stacked) leave their cells for the ones they touch now, and the links are measured again.
    /// Returns false, with the index untouched, when an item is not what it was (added, removed, reordered, in
    /// another wall, a path with another stroke): that needs [`Self::rebuild`].
    fn follow_changes(&mut self, doc: &Document, time: f32) -> bool {
        let is_same_shape = |(item, shape): (&Item, &ItemShape)| ItemShape::of(item) == *shape;
        if doc.items.len() != self.shapes.len() || !doc.items.iter().zip(&self.shapes).all(is_same_shape) {
            return false;
        }
        let mut has_changed = false;
        for (index, item) in doc.items.iter().enumerate() {
            let bounds = doc.transform_at(item, time).aabb();
            let before = self.bounds[index];
            if bounds == before {
                continue;
            }
            let slop = hit_slop(item);
            self.remove(index as u32, expand(before, slop));
            self.insert(index as u32, expand(bounds, slop));
            self.bounds[index] = bounds;
            has_changed = true;
        }
        // A link may have changed with no item moving (its waypoints, its width), so it is always measured again.
        let link_bounds = link_bounds_of(doc, &self.index_by_id, &self.bounds);
        if link_bounds != self.link_bounds {
            self.link_bounds = link_bounds;
            has_changed = true;
        }
        if has_changed {
            self.content = content_of(&self.bounds);
            self.generation += 1;
        }
        true
    }

    /// Takes item `index` out of the cells (or the large list) that `bounds`, its hit area, put it in.
    fn remove(&mut self, index: u32, bounds: Aabb) {
        let (min, max) = cell_range(bounds);
        if is_large(min, max) {
            self.large.retain(|other| *other != index);
            return;
        }
        for x in min.0..=max.0 {
            for y in min.1..=max.1 {
                let Some(indices) = self.cells.get_mut(&(x, y)) else { continue };
                indices.retain(|other| *other != index);
                // An empty cell is no cell, as after a rebuild.
                if indices.is_empty() {
                    self.cells.remove(&(x, y));
                }
            }
        }
    }

    fn insert(&mut self, index: u32, bounds: Aabb) {
        let (min, max) = cell_range(bounds);
        if is_large(min, max) {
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

/// Whether the cells from `min` to `max` are too many for an item to be listed in each: it goes in `large`.
fn is_large(min: Cell, max: Cell) -> bool {
    let cell_count = (i64::from(max.0) - i64::from(min.0) + 1) * (i64::from(max.1) - i64::from(min.1) + 1);
    cell_count > MAX_CELLS_PER_ITEM
}

/// How far past its bounds an item can be hit (world units): a thin path is hit near its stroke.
fn hit_slop(item: &Item) -> f32 {
    match &item.kind {
        ItemKind::Path { .. } => fc_core::paint::widest_stroke(item).max(item.style.stroke_width) * 0.5 + PATH_HIT_SLOP,
        _ => 0.0,
    }
}

/// The box around every item's bounds, `None` on an empty board.
fn content_of(bounds: &[Aabb]) -> Option<Aabb> {
    bounds.iter().copied().reduce(union)
}

/// The bounds of each link in `doc.links` order, `None` when an end isn't an item of this board.
fn link_bounds_of(doc: &Document, index_by_id: &HashMap<Id, usize>, bounds: &[Aabb]) -> Vec<Option<Aabb>> {
    let end_bounds = |end: &Endpoint| match end {
        Endpoint::Item { item, .. } => index_by_id.get(item).map(|index| bounds[*index]),
        Endpoint::Point { point } => Some(Aabb { min: *point, max: *point }),
    };
    doc.links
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
        .collect()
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

    /// Everything an index answers with, in a form two of them can be compared by: cells and the large list sorted.
    fn contents(index: &BoardIndex) -> impl PartialEq + std::fmt::Debug {
        let cells: std::collections::BTreeMap<Cell, Vec<u32>> = index
            .cells
            .iter()
            .map(|(cell, indices)| {
                let mut sorted = indices.clone();
                sorted.sort_unstable();
                (*cell, sorted)
            })
            .collect();
        let mut large = index.large.clone();
        large.sort_unstable();
        let wall_counts: std::collections::BTreeMap<Id, usize> =
            index.wall_counts.iter().map(|(wall, count)| (*wall, *count)).collect();
        (
            index.bounds.clone(),
            cells,
            large,
            index.link_bounds.clone(),
            index.content,
            index.draw_order.clone(),
            wall_counts,
        )
    }

    /// A board of 60 cards, a wall holding three more, and links between cards with one bent line.
    fn busy_board() -> (Workspace, BoardId, Id, Vec<Id>) {
        let (mut ws, board) = board(60);
        let apply = |ws: &mut Workspace, cmd: Command| fc_core::command::apply(ws, &cmd, &Default::default()).unwrap();
        let create = |kind: ItemKind, wall: Option<Id>| {
            Command::ItemCreate(command::ItemCreate {
                board,
                kind,
                pos: Some(v2(100.0, 100.0)),
                size: Some(v2(200.0, 100.0)),
                name: None,
                wall,
                index: None,
            })
        };
        let wall = apply(&mut ws, create(ItemKind::Wall { title: "Fog".into() }, None)).items[0];
        for _ in 0..3 {
            apply(&mut ws, create(ItemKind::Note { text: "card".into() }, Some(wall)));
        }
        let doc = &ws.board(board).unwrap().doc;
        let ids: Vec<Id> = doc.items.iter().map(|item| item.id).collect();
        for pair in [(0, 5), (7, 20), (30, 3)] {
            let link = command::LinkCreate { board, from: ids[pair.0], to: ids[pair.1], label: None };
            apply(&mut ws, Command::LinkCreate(link));
        }
        let link = ws.board(board).unwrap().doc.links[0].id;
        let bend = command::LinkStyle { board, link, waypoints: Some(vec![v2(900.0, -700.0)]), ..Default::default() };
        apply(&mut ws, Command::LinkStyle(bend));
        (ws, board, wall, ids)
    }

    #[test]
    fn following_a_drag_gives_the_index_a_rebuild_would_and_rebuilds_nothing() {
        let (mut ws, board, wall, ids) = busy_board();
        let mut index = BoardIndex::default();
        let mut revision = 1;
        index.refresh(&ws.board(board).unwrap().doc, board, revision, 0.0);
        assert_eq!(index.rebuild_count, 1);
        for step in 0..40_u32 {
            let offset = step as f32 * 37.0;
            let first = ids[(step as usize * 7) % ids.len()];
            let moves = vec![
                command::ItemPos { item: first, pos: v2(offset - 1500.0, 300.0 - offset) },
                command::ItemPos { item: wall, pos: v2(-offset * 3.0, offset * 2.0) },
            ];
            let drag = command::ItemsMove { board, moves, time: 0.0, record: false };
            fc_core::command::apply(&mut ws, &Command::ItemsMove(drag), &Default::default()).unwrap();
            if step % 5 == 0 {
                // A resize large enough to leave the grid cells and one that turns an item.
                let size = if step % 10 == 0 { v2(5000.0, 4000.0) } else { v2(90.0, 60.0) };
                let resize = command::ItemTransform { board, item: ids[1], size: Some(size), ..Default::default() };
                let turn = command::ItemTransform { board, item: ids[2], rotation: Some(step as f32), ..Default::default() };
                for cmd in [resize, turn] {
                    fc_core::command::apply(&mut ws, &Command::ItemTransform(cmd), &Default::default()).unwrap();
                }
            }
            revision += 1;
            let doc = &ws.board(board).unwrap().doc;
            index.refresh(doc, board, revision, 0.0);
            let mut rebuilt = BoardIndex::default();
            rebuilt.refresh(doc, board, revision, 0.0);
            assert_eq!(contents(&index), contents(&rebuilt), "after step {step}");
        }
        assert_eq!(index.rebuild_count, 1, "a drag only follows the items that moved");
    }

    #[test]
    fn a_change_of_what_an_item_is_rebuilds_the_index() {
        let (mut ws, board, wall, ids) = busy_board();
        let mut index = BoardIndex::default();
        index.refresh(&ws.board(board).unwrap().doc, board, 1, 0.0);
        let apply = |ws: &mut Workspace, cmd: Command| fc_core::command::apply(ws, &cmd, &Default::default()).unwrap();
        let to_front = command::ItemsReorder { board, items: vec![ids[0]], to: command::Order::Front };
        apply(&mut ws, Command::ItemsReorder(to_front));
        index.refresh(&ws.board(board).unwrap().doc, board, 2, 0.0);
        assert_eq!(index.rebuild_count, 2, "a card that changed its place in the draw order");
        let into_wall = command::WallInsert { board, wall, items: vec![ids[4]], index: None };
        apply(&mut ws, Command::WallInsert(into_wall));
        index.refresh(&ws.board(board).unwrap().doc, board, 3, 0.0);
        assert_eq!(index.rebuild_count, 3, "a card that joined a wall");
        let create = command::ItemCreate {
            board,
            kind: ItemKind::Ellipse,
            pos: Some(v2(0.0, 0.0)),
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        apply(&mut ws, Command::ItemCreate(create));
        index.refresh(&ws.board(board).unwrap().doc, board, 4, 0.0);
        assert_eq!(index.rebuild_count, 4, "a new card");
        let mut rebuilt = BoardIndex::default();
        rebuilt.refresh(&ws.board(board).unwrap().doc, board, 4, 0.0);
        assert_eq!(contents(&index), contents(&rebuilt));
    }

    #[test]
    fn a_revision_that_moves_nothing_keeps_the_generation_the_minimap_caches_on() {
        let (ws, board, _, _) = busy_board();
        let doc = &ws.board(board).unwrap().doc;
        let mut index = BoardIndex::default();
        index.refresh(doc, board, 1, 0.0);
        let generation = index.generation();
        index.refresh(doc, board, 2, 0.0);
        index.refresh(doc, board, 3, 0.0);
        assert_eq!(index.generation(), generation, "an edit of a card's words changes no bounds");
        assert_eq!(index.rebuild_count, 1);
        assert!(index.is_fresh(doc, board, 3, 0.0));
    }

    #[test]
    fn a_link_that_changes_while_no_item_moves_is_measured_again() {
        let (mut ws, board, _, _) = busy_board();
        let mut index = BoardIndex::default();
        index.refresh(&ws.board(board).unwrap().doc, board, 1, 0.0);
        let link = ws.board(board).unwrap().doc.links[0].id;
        let before = index.link_bounds(0).unwrap();
        let bend = command::LinkStyle { board, link, waypoints: Some(vec![v2(5000.0, 5000.0)]), ..Default::default() };
        fc_core::command::apply(&mut ws, &Command::LinkStyle(bend), &Default::default()).unwrap();
        let doc = &ws.board(board).unwrap().doc;
        index.refresh(doc, board, 2, 0.0);
        assert!(index.link_bounds(0).unwrap().max.x > before.max.x);
        assert_eq!(index.rebuild_count, 1, "no item changed, so no rebuild");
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
