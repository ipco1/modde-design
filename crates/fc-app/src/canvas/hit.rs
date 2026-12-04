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
use std::collections::HashSet;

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

/// [`hit`] for a board whose comment cards are hidden: the topmost item under `point` that isn't a comment card.
/// A comment card never sits in a wall, so the wall's cards need no second look.
fn hit_below_comments(doc: &Document, point: V2, time: f32) -> Option<Id> {
    let hidden = fc_core::kinds::frame::hidden_content(doc);
    let is_candidate = |item: &&fc_core::Item| {
        !item.is_hidden && !hidden.contains(&item.id) && !matches!(item.kind, fc_core::ItemKind::Comment(_))
    };
    doc.items.iter().rev().filter(is_candidate).find(|item| doc.item_contains(item, point, time)).map(|item| item.id)
}

/// [`hit`] on the open board, through its index (a full scan if a command changed the board earlier this frame).
/// A comment card is not under the point while comments are hidden: what is below it is hit instead.
pub fn hit_at(app: &FrankApp, point: V2) -> Option<Id> {
    if let Some(hit) = super::projection::hit(app, point) {
        return hit;
    }
    let id = if !is_index_fresh(app) || app.design_ui.frames.has_hidden_content() {
        hit(&app.doc, point, app.time)
    } else {
        app.canvas.view.index.hit(&app.doc, point, app.time)
    };
    match id {
        Some(id) if is_hidden_comment(app, id) => hit_below_comments(&app.doc, point, app.time),
        other => other,
    }
}

/// Whether id is a comment card that the view hides (DR10.5.6).
fn is_hidden_comment(app: &FrankApp, id: Id) -> bool {
    let is_comment = app.doc.item(id).is_some_and(|item| matches!(item.kind, fc_core::ItemKind::Comment(_)));
    app.canvas.view.are_comments_hidden && is_comment
}

/// `ids` without the comment cards the view hides and without pin threads, for a selection (marquee, lasso,
/// Ctrl+A): what the user can't see, or can only open from its pin, must not be selected, or Delete would remove it
/// unseen.
pub(super) fn without_hidden_comments(app: &FrankApp, ids: Vec<Id>) -> Vec<Id> {
    let are_cards_hidden = app.canvas.view.are_comments_hidden;
    let is_unselectable = |item: &&fc_core::Item| match &item.kind {
        fc_core::ItemKind::Comment(thread) => are_cards_hidden || thread.is_pin(),
        _ => false,
    };
    let comments: HashSet<Id> = app.doc.items.iter().filter(is_unselectable).map(|item| item.id).collect();
    if comments.is_empty() {
        return ids;
    }
    ids.into_iter().filter(|id| !comments.contains(id)).collect()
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
    let mut id = super::projection::hit(app, point).unwrap_or_else(|| hit(&app.doc, point, app.time))?;
    if is_hidden_comment(app, id) {
        id = hit_below_comments(&app.doc, point, app.time)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::kinds::CommentThread;
    use fc_core::{Command, ItemKind, command::ItemCreate, v2};

    /// A note with a free comment card on top of it, at the same place.
    fn note_under_a_comment() -> (FrankApp, Id, Id) {
        let dir = std::env::temp_dir().join(format!("fc-hit-comments-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        let mut create = |kind: ItemKind| {
            let (pos, size) = (Some(v2(0.0, 0.0)), Some(v2(200.0, 100.0)));
            let create = ItemCreate { board: app.current, kind, pos, size, name: None, wall: None, index: None };
            app.dispatch(Command::ItemCreate(create)).unwrap().items[0]
        };
        let note = create(ItemKind::Note { text: "Bat".into() });
        let comment = create(ItemKind::Comment(CommentThread::default()));
        (app, note, comment)
    }

    #[test]
    fn with_comments_hidden_a_hit_goes_to_the_item_under_the_comment() {
        let (mut app, note, comment) = note_under_a_comment();
        assert_eq!(hit_at(&app, v2(0.0, 0.0)), Some(comment));
        app.canvas.view.are_comments_hidden = true;
        assert_eq!(hit_at(&app, v2(0.0, 0.0)), Some(note), "the hidden comment is not in the way");
    }

    #[test]
    fn with_comments_hidden_a_selection_leaves_them_out() {
        let (mut app, note, comment) = note_under_a_comment();
        let both = vec![note, comment];
        assert_eq!(without_hidden_comments(&app, both.clone()), both, "shown comments are selectable");
        app.canvas.view.are_comments_hidden = true;
        assert_eq!(without_hidden_comments(&app, both), vec![note]);
    }
}