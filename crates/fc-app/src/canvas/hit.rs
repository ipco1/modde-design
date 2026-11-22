//! Hit testing: which item, link or wall slot is under a point.

use super::links;
use crate::app::FrankApp;
use eframe::egui::{Pos2, Rect};
use fc_core::{Document, Id, V2, wall};

/// Topmost item under `point` at `time`. Cards in a wall are drawn above their wall, so they win over it.
pub fn hit(doc: &Document, point: V2, time: f32) -> Option<Id> {
    let id = doc.hit_test(point, time)?;
    if wall::is_wall(doc, id)
        && let Some(card) = doc
            .items
            .iter()
            .rev()
            .find(|item| item.parent == Some(id) && doc.transform_at(item, time).aabb().contains(point))
    {
        return Some(card.id);
    }
    Some(id)
}

/// The link under the screen point `screen`, if any (its geometry is `links.rs`'s).
pub fn link_at(app: &FrankApp, screen: Pos2, rect: Rect) -> Option<Id> {
    links::link_at(app, screen, rect)
}

/// The wall under `point` and the insertion index there, if any.
pub fn wall_slot_at(app: &FrankApp, point: V2) -> Option<(Id, usize)> {
    let wall_id = wall::wall_at(&app.doc, point, None)?;
    Some((wall_id, wall::insertion_index(&app.doc, wall_id, point)))
}
