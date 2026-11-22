//! Hit testing: which item, link or wall slot is under a point.
//!
//! [`hit_at`] and [`link_at`] look only at what is near the point, through the board index (`index.rs`); use them
//! for anything that runs every frame. [`hit`] scans the whole board and needs only a `Document`.

use super::links;
use crate::app::FrankApp;
use crate::theme::to_v2;
use eframe::egui::{Pos2, Rect};
use fc_core::{Aabb, Document, Id, V2, wall};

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

/// [`hit`] on the open board, through its index (a full scan if a command changed the board earlier this frame).
pub fn hit_at(app: &FrankApp, point: V2) -> Option<Id> {
    if !is_index_fresh(app) {
        return hit(&app.doc, point, app.time);
    }
    app.canvas.view.index.hit(&app.doc, point, app.time)
}

fn is_index_fresh(app: &FrankApp) -> bool {
    app.canvas.view.index.is_fresh(&app.doc, app.current, app.doc_revision, app.time)
}

/// The link under the screen point `screen`, if any. Only links whose bounds are near the point are measured.
pub fn link_at(app: &FrankApp, screen: Pos2, rect: Rect) -> Option<Id> {
    let cam = app.canvas.cam;
    let index = &app.canvas.view.index;
    let point = cam.to_world(rect, screen);
    let slop = LINK_HIT_DISTANCE / cam.zoom;
    let near = super::index::expand(Aabb { min: point, max: point }, slop);
    let is_fresh = is_index_fresh(app);
    let items_by_id = links::items_by_id(&app.doc);
    app.doc.links.iter().enumerate().find_map(|(link_index, link)| {
        let is_far = is_fresh && index.link_bounds(link_index).is_some_and(|bounds| !bounds.intersects(&near));
        if is_far {
            return None;
        }
        let (from, to) = links::item_ends(link, &items_by_id)?;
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
