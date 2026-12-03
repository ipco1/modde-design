//! Comment marks on items (DR10.5.1, DR10.5.5, DR10.5.6): an item with unresolved comment threads wears a round pin
//! on its top-right corner with their count, and a thread that points at a place on the item (`Spot`) also has a
//! small pin there. A click on a pin selects the thread (the one on the corner selects the item's first open
//! thread); the thread card sits right next to the item, see `kinds/comment.rs`. "Hide comments"
//! (`view_set comments_hidden`) removes the pins and the thread cards from view without touching the board.
//!
//! The threads come from `comment_marks.rs`, read again only when the board changed, and only the items near the
//! view are visited, so a board of 1 000 cards with a few comments costs a map lookup per visible card.
// ponytail: the pins are built from the lock badge's shape and the accent colour. The kit's CommentPin (default,
// unread, resolved, open) isn't exported as an image, so there is no unread state (it needs per-person read marks),
// and it has no variant for a place on an item: the small pin with a dot, its halo and its tooltip are invented.

use super::paint::Geo;
use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, Align2, Painter, Pos2, Rect, Sense, Stroke, vec2};
use fc_core::ItemKind;
use fc_core::kinds::comment::{open_counts, threads_on};
use fc_core::{BoardId, Id};
use std::collections::BTreeMap;
use crate::widgets::TooltipExt;

/// Diameter of the count pin (screen points, on the 4 px grid).
const PIN_SIZE: f32 = 20.0;
/// Size of the area that takes the click, a little bigger than the pin.
const PIN_HIT_SIZE: f32 = 24.0;
/// Diameter of the pin on a place of an item: smaller than the count pin, so it hides little of a picture.
const SPOT_SIZE: f32 = 16.0;
/// Diameter of the dot inside a place's pin.
const SPOT_DOT_SIZE: f32 = 4.0;
/// How far the ring around the selected thread's pin goes beyond the pin.
const SELECTED_RING_GAP: f32 = 4.0;
/// Opacity of that ring.
const SELECTED_RING_OPACITY: f32 = 0.3;
/// Items smaller than this on screen get no pin (it would cover them).
const MIN_ITEM_SIDE: f32 = 32.0;
/// Counts above this show as "9+".
const MAX_COUNT_SHOWN: usize = 9;

/// Paints the pins of the items near the view and selects a thread when its pin is clicked.
pub fn show(app: &mut FrankApp, ui: &egui::Ui, painter: &Painter, rect: Rect) {
    if app.canvas.view.are_comments_hidden {
        return;
    }
    let Some(near) = super::items_near_view(app) else { return };
    let (board, revision) = (app.current, app.doc_revision);
    app.canvas.view.thread_marks.refresh(&app.doc, board, revision);
    let marks = &app.canvas.view.thread_marks;
    if marks.counts().is_empty() {
        return;
    }
    let selected_thread = app.sel.single();
    let mut opened: Option<Id> = None;
    for &index in &near {
        let Some(item) = app.doc.items.get(index) else { continue };
        let Some(&count) = marks.counts().get(&item.id) else { continue };
        if item.is_hidden || matches!(item.kind, ItemKind::Comment(_)) {
            continue;
        }
        let transform = app.doc.transform_at(item, app.time);
        let geo = Geo::new(&app.canvas.cam, rect, &transform);
        let screen = geo.full();
        if screen.width().min(screen.height()) < MIN_ITEM_SIDE {
            continue;
        }
        let corner = app.canvas.cam.to_screen(rect, transform.corners()[1]);
        let id = ui.make_persistent_id(("fc-comment-pin", board, item.id));
        let response = ui.interact(pin_hit_area(corner), id, Sense::click());
        paint_pin(painter, corner, count, response.hovered());
        let tip = crate::i18n::tr_count(count, "{} open comment", "{} open comments");
        response.clone().tooltip(&tip);
        if response.clicked() {
            opened = first_open_thread(&app.doc, item.id);
        }
        for mark in marks.spots().get(&item.id).into_iter().flatten() {
            let center = app.canvas.cam.to_screen(rect, mark.spot.world(&transform));
            let is_selected = selected_thread == Some(mark.thread);
            let id = ui.make_persistent_id(("fc-comment-spot", board, mark.thread));
            let response = ui.interact(pin_hit_area(center), id, Sense::click());
            paint_spot_pin(painter, center, response.hovered(), is_selected);
            response.clone().on_hover_text("Comment on this spot");
            if response.clicked() {
                opened = Some(mark.thread);
            }
        }
    }
    if let Some(thread) = opened {
        app.sel.set(thread);
    }
}

/// The screen box that takes a pin's click.
fn pin_hit_area(center: Pos2) -> Rect {
    Rect::from_center_size(center, vec2(PIN_HIT_SIZE, PIN_HIT_SIZE))
}

fn paint_pin(painter: &Painter, center: Pos2, count: usize, is_hovered: bool) {
    let fill = if is_hovered { theme::palette().accent_hover } else { theme::accent() };
    painter.circle(center, PIN_SIZE / 2.0, fill, Stroke::new(1.0, theme::bg_panel()));
    let label = if count > MAX_COUNT_SHOWN { format!("{MAX_COUNT_SHOWN}+") } else { count.to_string() };
    painter.text(center, Align2::CENTER_CENTER, label, theme::semibold(theme::UI_XS), theme::text_on_accent());
}

/// A pin on a place of an item: a dot in the accent colour with a light ring, and a halo while its thread is
/// selected.
fn paint_spot_pin(painter: &Painter, center: Pos2, is_hovered: bool, is_selected: bool) {
    if is_selected {
        let halo = theme::accent().gamma_multiply(SELECTED_RING_OPACITY);
        painter.circle_filled(center, SPOT_SIZE / 2.0 + SELECTED_RING_GAP, halo);
    }
    let fill = if is_hovered { theme::palette().accent_hover } else { theme::accent() };
    painter.circle(center, SPOT_SIZE / 2.0, fill, Stroke::new(1.5, theme::bg_panel()));
    painter.circle_filled(center, SPOT_DOT_SIZE / 2.0, theme::text_on_accent());
}

/// The first thread of `item` that isn't resolved, in board order.
fn first_open_thread(doc: &fc_core::Document, item: Id) -> Option<Id> {
    threads_on(doc, item).find(|(_, thread)| !thread.is_resolved).map(|(card, _)| card)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::kinds::comment::CommentThread;
    use fc_core::{Document, V2, v2};

    fn thread_on(doc: &mut Document, item: Id, is_resolved: bool) -> Id {
        let thread = CommentThread { anchor: Some(item), is_resolved, ..Default::default() };
        doc.add_item(ItemKind::Comment(thread), V2::ZERO, v2(280.0, 120.0))
    }

    #[test]
    fn a_click_on_a_pin_opens_the_first_unresolved_thread() {
        let mut doc = Document::default();
        let note = doc.add_item(ItemKind::Note { text: "Bat".into() }, V2::ZERO, v2(100.0, 100.0));
        thread_on(&mut doc, note, true);
        let open = thread_on(&mut doc, note, false);
        assert_eq!(first_open_thread(&doc, note), Some(open));
    }

    #[test]
    fn a_pin_hit_area_is_centred_on_the_pin() {
        let area = pin_hit_area(Pos2::new(100.0, 50.0));
        assert_eq!(area.center(), Pos2::new(100.0, 50.0));
        assert_eq!(area.size(), vec2(PIN_HIT_SIZE, PIN_HIT_SIZE));
    }
}
