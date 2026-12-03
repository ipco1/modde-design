//! Hit testing: which item, link or wall slot is under a point.
//!
//! [`hit_at`] and [`link_at`] look only at what is near the point, through the board index (`index.rs`); use them
//! for anything that runs every frame. [`hit`] scans the whole board and needs only a `Document`. Items inside a
//! hidden frame are never hit. [`pick`] is what a click selects: the hit item, a frame's title, or in a design space
//! the layer Figma's rules pick.

use super::links;
use crate::app::FrankApp;
use eframe::egui::{Pos2, Rect};
pub use crate::design::pick::Depth;
use fc_core::{Document, Id, V2, wall};

/// Topmost item under `point` at `time`. Cards in a wall are drawn above their wall, so they win over it.
pub fn hit(doc: &Document, point: V2, time: f32) -> Option<Id> {
    let hidden = fc_core::kinds::frame::hidden_content(doc);
    let id = if hidden.is_empty() {
        doc.hit_test(point, time)?
    } else {
        let is_shown = |item: &&fc_core::Item| !item.is_hidden && !hidden.contains(&item.id);
        doc.items.iter().rev().filter(is_shown).find(|item| doc.item_contains(item, point, time))?.id
    };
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
/// A comment card is not under the point while comments are hidden.
pub fn hit_at(app: &FrankApp, point: V2) -> Option<Id> {
    let id = if !is_index_fresh(app) || app.design_ui.frames.has_hidden_content() {
        hit(&app.doc, point, app.time)
    } else {
        app.canvas.view.index.hit(&app.doc, point, app.time)
    };
    id.filter(|id| !is_hidden_comment(app, *id))
}

/// Whether id is a comment card that the view hides (DR10.5.6).
fn is_hidden_comment(app: &FrankApp, id: Id) -> bool {
    let is_comment = app.doc.item(id).is_some_and(|item| matches!(item.kind, fc_core::ItemKind::Comment(_)));
    app.canvas.view.are_comments_hidden && is_comment
}

pub(super) fn is_index_fresh(app: &FrankApp) -> bool {
    app.canvas.view.index.is_fresh(&app.doc, app.current, app.doc_revision, app.time)
}

/// What a click at `point` (`screen` on screen) selects: a frame whose title is under the pointer, else the hit
/// item, or in a design space the layer Figma's rules pick at `depth` (`design::pick`; `None` there starts a
/// marquee on a frame's empty area).
pub fn pick(app: &mut FrankApp, point: V2, screen: Pos2, rect: Rect, depth: Depth) -> Option<Id> {
    if let Some(frame) = crate::design::frames::title_at(app, screen, rect) {
        return Some(frame);
    }
    let id = hit(&app.doc, point, app.time)?;
    if is_hidden_comment(app, id) {
        return None;
    }
    if !crate::design::is_design_board(app) {
        return Some(id);
    }
    crate::design::pick::click_target(app, id, depth)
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
