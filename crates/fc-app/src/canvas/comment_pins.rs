//! Comment marks on items (DR10.5.1, DR10.5.5, DR10.5.6): an item with unresolved comment threads wears a round pin
//! on its top-right corner with their count; a click on the pin selects the item's first open thread (the thread
//! card sits right next to the item, see `kinds/comment.rs`). "Hide comments" (`view_set comments_hidden`) removes
//! the pins and the thread cards from view without touching the board.
//!
//! The counts come from `comment::open_counts`, read again only when the board changed (`doc_revision`), and only
//! the items near the view are visited, so a board of 1 000 cards with a few comments costs a map lookup per
//! visible card.
// ponytail: the pin is built from the lock badge's shape and the accent colour. The kit's CommentPin (default,
// unread, resolved, open) isn't exported as an image, so there is no unread state (it needs per-person read marks).

use super::paint::Geo;
use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, Align2, Painter, Rect, Sense, Stroke, vec2};
use fc_core::ItemKind;
use fc_core::kinds::comment::{open_counts, threads_on};
use fc_core::{BoardId, Id};
use std::collections::BTreeMap;
use crate::widgets::TooltipExt;

/// Diameter of the pin (screen points, on the 4 px grid).
const PIN_SIZE: f32 = 20.0;
/// Size of the area that takes the click, a little bigger than the pin.
const PIN_HIT_SIZE: f32 = 24.0;
/// Items smaller than this on screen get no pin (it would cover them).
const MIN_ITEM_SIDE: f32 = 32.0;
/// Counts above this show as "9+".
const MAX_COUNT_SHOWN: usize = 9;

/// The open-thread count of each item on the board, kept for as long as the board stays as it is.
#[derive(Default)]
pub struct PinCounts {
    key: Option<(BoardId, u64)>,
    counts: BTreeMap<Id, usize>,
}

impl PinCounts {
    /// The counts for the board as it is now, read again if it changed since the last call.
    fn refresh(&mut self, app_doc: &fc_core::Document, board: BoardId, revision: u64) -> &BTreeMap<Id, usize> {
        if self.key != Some((board, revision)) {
            self.counts = open_counts(app_doc);
            self.key = Some((board, revision));
        }
        &self.counts
    }
}

/// Paints the pins of the items near the view and selects a thread when its pin is clicked.
pub fn show(app: &mut FrankApp, ui: &egui::Ui, painter: &Painter, rect: Rect) {
    if app.canvas.view.are_comments_hidden {
        return;
    }
    let Some(near) = super::items_near_view(app) else { return };
    let (board, revision) = (app.current, app.doc_revision);
    let counts = app.canvas.view.pin_counts.refresh(&app.doc, board, revision);
    if counts.is_empty() {
        return;
    }
    let mut opened: Option<Id> = None;
    for &index in &near {
        let Some(item) = app.doc.items.get(index) else { continue };
        let Some(&count) = counts.get(&item.id) else { continue };
        if item.is_hidden || matches!(item.kind, ItemKind::Comment(_)) {
            continue;
        }
        let transform = app.doc.transform_at(item, app.time);
        let geo = Geo::new(&app.canvas.cam, rect, &transform);
        let screen = geo.full();
        if screen.width().min(screen.height()) < MIN_ITEM_SIDE {
            continue;
        }
        let center = app.canvas.cam.to_screen(rect, transform.corners()[1]);
        let id = ui.make_persistent_id(("fc-comment-pin", board, item.id));
        let hit_area = Rect::from_center_size(center, vec2(PIN_HIT_SIZE, PIN_HIT_SIZE));
        let response = ui.interact(hit_area, id, Sense::click());
        paint_pin(painter, center, count, response.hovered());
        let tip = if count == 1 { "1 open comment".to_owned() } else { format!("{count} open comments") };
        response.clone().tooltip(&tip);
        if response.clicked() {
            opened = first_open_thread(&app.doc, item.id);
        }
    }
    if let Some(thread) = opened {
        app.sel.set(thread);
    }
}

fn paint_pin(painter: &Painter, center: egui::Pos2, count: usize, is_hovered: bool) {
    let fill = if is_hovered { theme::palette().accent_hover } else { theme::accent() };
    painter.circle(center, PIN_SIZE / 2.0, fill, Stroke::new(1.0, theme::bg_panel()));
    let label = if count > MAX_COUNT_SHOWN { format!("{MAX_COUNT_SHOWN}+") } else { count.to_string() };
    painter.text(center, Align2::CENTER_CENTER, label, theme::semibold(theme::UI_XS), theme::text_on_accent());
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
    fn counts_are_read_again_only_when_the_board_changes() {
        let mut doc = Document::default();
        let note = doc.add_item(ItemKind::Note { text: "Bat".into() }, V2::ZERO, v2(100.0, 100.0));
        let mut pins = PinCounts::default();
        assert!(pins.refresh(&doc, 1, 1).is_empty());
        thread_on(&mut doc, note, false);
        assert!(pins.refresh(&doc, 1, 1).is_empty(), "same revision: the cached counts stand");
        assert_eq!(pins.refresh(&doc, 1, 2).get(&note), Some(&1));
    }
}
