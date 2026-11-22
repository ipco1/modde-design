//! Hit testing: which item, link or wall slot is under a point.

use super::links;
use crate::app::FrankApp;
use crate::theme::to_v2;
use eframe::egui::{Pos2, Rect};
use fc_core::{Document, Id, V2, wall};

/// A click this close to a link (screen points) selects it.
const LINK_HIT_DISTANCE: f32 = 6.0;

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

/// The link under the screen point `screen`, if any.
pub fn link_at(app: &FrankApp, screen: Pos2, rect: Rect) -> Option<Id> {
    let cam = app.canvas.cam;
    let items_by_id = links::items_by_id(&app.doc);
    app.doc.links.iter().find_map(|link| {
        let (from, to) = (items_by_id.get(&link.from)?, items_by_id.get(&link.to)?);
        let (start, end) = links::endpoints(&app.doc, from, to, app.time);
        let (start, end) = (cam.to_screen(rect, start), cam.to_screen(rect, end));
        let distance = fc_core::model::dist_to_segment(to_v2(screen), to_v2(start), to_v2(end));
        if distance < LINK_HIT_DISTANCE { Some(link.id) } else { None }
    })
}

/// The wall under `point` and the insertion index there, if any.
pub fn wall_slot_at(app: &FrankApp, point: V2) -> Option<(Id, usize)> {
    let wall_id = wall::wall_at(&app.doc, point, None)?;
    Some((wall_id, wall::insertion_index(&app.doc, wall_id, point)))
}
