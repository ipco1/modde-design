//! Walls: titled columns that stack cards (Milanote column / Storyflow wall).
//!
//! A card belongs to a wall when `item.parent == Some(wall_id)`. The wall's
//! own `transform` is the source of truth for its position and width; its
//! height and its children's positions are derived by [`layout`].
//! Order of children = their order in `doc.items`.
//!
//! OWNER: agent `core-wall`. Signatures are the contract; bodies are stubs.

use crate::math::V2;
use crate::model::{Document, Id};

/// Wall inner padding (left/right/bottom) and gap between cards, in world units.
pub const PAD: f32 = 10.0;
pub const GAP: f32 = 8.0;
/// Height of the wall's title row (accent bar + title + count).
pub const HEADER: f32 = 40.0;
pub const DEFAULT_WIDTH: f32 = 288.0;
/// Minimum wall height when empty (room for a "Drop cards here" hint).
pub const EMPTY_HEIGHT: f32 = 120.0;

/// Children of `wall` in stacking order.
pub fn children(_doc: &Document, _wall: Id) -> Vec<Id> {
    todo!("core-wall")
}

/// Recomputes every wall in `doc`: children get the wall's inner width
/// (keeping their aspect ratio for media, keeping height for others) and are
/// stacked top to bottom; the wall's height grows to fit. Rotation of children
/// is reset to 0. Call after any edit that can change wall contents.
pub fn layout(_doc: &mut Document) {
    todo!("core-wall")
}

/// Index where a card dropped at world point `p` would be inserted in `wall`
/// (0 = top). Used for the drop indicator.
pub fn insertion_index(_doc: &Document, _wall: Id, _p: V2) -> usize {
    todo!("core-wall")
}

/// Puts `item` into `wall` at `index` (moves it in `doc.items` so order matches),
/// then runs [`layout`]. No-op if `item` is itself a wall.
pub fn insert(_doc: &mut Document, _wall: Id, _item: Id, _index: usize) {
    todo!("core-wall")
}

/// Takes `item` out of its wall, leaving it where it currently is on the canvas.
pub fn detach(_doc: &mut Document, _item: Id) {
    todo!("core-wall")
}

/// Topmost wall whose box contains `p` (ignoring `except`), for drop targeting.
pub fn wall_at(_doc: &Document, _p: V2, _except: Option<Id>) -> Option<Id> {
    todo!("core-wall")
}
