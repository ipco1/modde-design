//! Comment marks on items (DR10.5.1, DR10.5.5, DR10.5.6): an item with unresolved comment threads wears a round pin
//! on its top-right corner with their count, and a thread that points at a place on the item (`Spot`) also has a
//! small pin there. A click on a pin selects the thread (the one on the corner selects the item's first open
//! thread); the thread card sits right next to the item, see `kinds/comment.rs`. "Hide comments"
//! (`view_set comments_hidden`) removes the pins and the thread cards from view without touching the board.
//!
//! The pins come from `comment::inbox::pin_info`, read again only when the board or the person's read marks changed,
//! and only the items near the view are visited, so a board of 1 000 cards with a few comments costs a map lookup
//! per visible card. A pin with a message the person hasn't read is the accent colour, a read one is grey. Zoomed far
//! out (`CLUSTER_BELOW_ZOOM`) the pins group into clusters (I3.6) and a click on a cluster zooms in on it.
//! A thread about a place on an item (DR10.5.1) also gets a small pin with a dot at that place (`comment_marks.rs`).
// ponytail: the pin is built from the lock badge's shape. The kit's CommentPin (default, unread, resolved, open) isn't
// exported as an image, so unread is the accent fill and read a grey one; resolved threads have no pin.

use super::paint::Geo;
use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, Align2, Painter, Pos2, Rect, Sense, Stroke, vec2};
use fc_core::ItemKind;
use crate::widgets::TooltipExt;
use fc_core::kinds::comment::inbox::{PinInfo, pin_info};
use fc_core::kinds::comment::threads_on;
use fc_core::view_state::CommentRead;
use fc_core::{BoardId, Id};
use std::collections::BTreeMap;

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
/// Below this zoom the pins group into clusters (I3.6): a board zoomed out to see everything has items too small to
/// carry a pin each, and pins would pile on top of each other.
const CLUSTER_BELOW_ZOOM: f32 = 0.4;
/// Pins whose centres fall in the same square of this side (screen points) form one cluster. Two pins closer than
/// the pin's diameter would overlap, so the square is a little bigger than that.
const CLUSTER_CELL: f32 = 32.0;
/// A click on a cluster zooms in by this factor around it, so its pins spread out.
pub(super) const CLUSTER_ZOOM_STEP: f32 = 2.5;

/// The pin of each item with an open thread, kept for as long as the board and the read marks stay as they are.
#[derive(Default)]
pub struct PinCounts {
    key: Option<(BoardId, u64, usize, u64)>,
    pins: BTreeMap<Id, PinInfo>,
}

impl PinCounts {
    /// The pins for the board as it is now, read again if it or the person's read marks changed since the last call.
    fn refresh(
        &mut self,
        app_doc: &fc_core::Document,
        board: BoardId,
        revision: u64,
        reads: &[CommentRead],
    ) -> &BTreeMap<Id, PinInfo> {
        let marks_sum: u64 = reads.iter().map(|read| read.last_read.0).sum();
        let key = (board, revision, reads.len(), marks_sum);
        if self.key != Some(key) {
            self.pins = pin_info(app_doc, board, reads);
            self.key = Some(key);
        }
        &self.pins
    }
}

/// One pin as it sits on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ScreenPin {
    pub(super) item: Id,
    pub(super) center: Pos2,
    pub(super) info: PinInfo,
}

/// Pins that sit close together, drawn as one.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Cluster {
    pub(super) center: Pos2,
    pub(super) items: Vec<Id>,
    pub(super) open: usize,
    pub(super) has_unread: bool,
}

/// Groups pins by the [`CLUSTER_CELL`] square their centre falls in; a cluster sits at the mean of its pins. Linear
/// in the number of pins, and the result order follows the first pin of each group.
pub(super) fn cluster(pins: &[ScreenPin]) -> Vec<Cluster> {
    let mut groups: Vec<Cluster> = Vec::new();
    let mut by_cell: std::collections::HashMap<(i32, i32), usize> = std::collections::HashMap::new();
    for pin in pins {
        let cell = ((pin.center.x / CLUSTER_CELL).floor() as i32, (pin.center.y / CLUSTER_CELL).floor() as i32);
        let index = *by_cell.entry(cell).or_insert_with(|| {
            groups.push(Cluster { center: Pos2::ZERO, items: Vec::new(), open: 0, has_unread: false });
            groups.len() - 1
        });
        let group = &mut groups[index];
        // `center` holds the sum until the means are taken below.
        group.center += pin.center.to_vec2();
        group.items.push(pin.item);
        group.open += pin.info.open;
        group.has_unread |= pin.info.has_unread;
    }
    for group in &mut groups {
        group.center = (group.center.to_vec2() / group.items.len() as f32).to_pos2();
    }
    groups
}

/// Paints the pins of the items near the view and selects a thread when its pin is clicked. Zoomed far out the pins
/// are clusters, and a click on one zooms in on it.
pub fn show(app: &mut FrankApp, ui: &egui::Ui, painter: &Painter, rect: Rect) {
    if app.canvas.view.are_comments_hidden {
        return;
    }
    let Some(near) = super::items_near_view(app) else { return };
    let (board, revision) = (app.current, app.doc_revision);
    app.canvas.view.thread_marks.refresh(&app.doc, board, revision);
    let reads = crate::resume::comment_reads(&app.dashboard_ui.resume);
    let pins = app.canvas.view.pin_counts.refresh(&app.doc, board, revision, reads);
    if pins.is_empty() {
        return;
    }
    let marks = &app.canvas.view.thread_marks;
    let selected_thread = app.sel.single();
    let mut opened: Option<Id> = None;
    let is_clustered = app.canvas.cam.zoom < CLUSTER_BELOW_ZOOM;
    let mut on_screen: Vec<ScreenPin> = Vec::new();
    for &index in &near {
        let Some(item) = app.doc.items.get(index) else { continue };
        let Some(&info) = pins.get(&item.id) else { continue };
        if item.is_hidden || matches!(item.kind, ItemKind::Comment(_)) {
            continue;
        }
        let transform = app.doc.transform_at(item, app.time);
        let geo = Geo::new(&app.canvas.cam, rect, &transform);
        let screen = geo.full();
        if !is_clustered && screen.width().min(screen.height()) < MIN_ITEM_SIDE {
            continue;
        }
        let center = app.canvas.cam.to_screen(rect, transform.corners()[1]);
        on_screen.push(ScreenPin { item: item.id, center, info });
        for mark in marks.spots().get(&item.id).into_iter().flatten() {
            let center = app.canvas.cam.to_screen(rect, mark.spot.world(&transform));
            let is_selected = selected_thread == Some(mark.thread);
            let id = ui.make_persistent_id(("fc-comment-spot", board, mark.thread));
            let response = ui.interact(hit_area(center), id, Sense::click());
            paint_spot_pin(painter, center, response.hovered(), is_selected);
            response.clone().tooltip("Comment on this spot");
            if response.clicked() {
                opened = Some(mark.thread);
            }
        }
    }
    let clicked = if is_clustered {
        show_clusters(ui, painter, board, &on_screen)
    } else {
        show_pins(ui, painter, board, &on_screen)
    };
    match clicked {
        Some(Clicked::Item(item)) => {
            if let Some(thread) = first_open_thread(&app.doc, item) {
                app.sel.set(thread);
            }
        }
        Some(Clicked::Cluster(center)) => app.canvas.cam.zoom_at(rect, center, CLUSTER_ZOOM_STEP),
        None => {}
    }
    if let Some(thread) = opened {
        app.sel.set(thread);
    }
}

/// What a click on a pin or a cluster asks for.
enum Clicked {
    /// Open the first open thread of this item.
    Item(Id),
    /// Zoom in around this screen point.
    Cluster(Pos2),
}

fn show_pins(ui: &egui::Ui, painter: &Painter, board: BoardId, pins: &[ScreenPin]) -> Option<Clicked> {
    let mut clicked = None;
    for pin in pins {
        let id = ui.make_persistent_id(("fc-comment-pin", board, pin.item));
        let response = ui.interact(hit_area(pin.center), id, Sense::click());
        paint_pin(painter, pin.center, pin.info.open, pin.info.has_unread, response.hovered());
        response.clone().on_hover_text(pin_tip(pin.info));
        if response.clicked() {
            clicked = Some(Clicked::Item(pin.item));
        }
    }
    clicked
}

fn show_clusters(ui: &egui::Ui, painter: &Painter, board: BoardId, pins: &[ScreenPin]) -> Option<Clicked> {
    let mut clicked = None;
    for (index, group) in cluster(pins).into_iter().enumerate() {
        if let [only] = group.items.as_slice() {
            let info = PinInfo { open: group.open, has_unread: group.has_unread };
            let id = ui.make_persistent_id(("fc-comment-pin", board, *only));
            let response = ui.interact(hit_area(group.center), id, Sense::click());
            paint_pin(painter, group.center, info.open, info.has_unread, response.hovered());
            response.clone().on_hover_text(pin_tip(info));
            if response.clicked() {
                clicked = Some(Clicked::Item(*only));
            }
            continue;
        }
        let id = ui.make_persistent_id(("fc-comment-cluster", board, index));
        let response = ui.interact(hit_area(group.center), id, Sense::click());
        paint_pin(painter, group.center, group.open, group.has_unread, response.hovered());
        let tip = format!("{} open comments on {} items; click to zoom in", group.open, group.items.len());
        response.clone().on_hover_text(tip);
        if response.clicked() {
            clicked = Some(Clicked::Cluster(group.center));
        }
    }
    clicked
}

fn hit_area(center: Pos2) -> Rect {
    Rect::from_center_size(center, vec2(PIN_HIT_SIZE, PIN_HIT_SIZE))
}

fn pin_tip(info: PinInfo) -> String {
    let count = if info.open == 1 { "1 open comment".to_owned() } else { format!("{} open comments", info.open) };
    if info.has_unread { format!("{count}, unread") } else { count }
}

/// A pin with unread messages is the accent colour; one you have read is grey, with the same count.
fn paint_pin(painter: &Painter, center: Pos2, count: usize, has_unread: bool, is_hovered: bool) {
    let accent = if is_hovered { theme::palette().accent_fill_hover } else { theme::accent_fill() };
    let (fill, ink) = if has_unread {
        (accent, theme::text_on_accent())
    } else if is_hovered {
        (theme::bg_hover(), theme::text_primary())
    } else {
        (theme::bg_pressed(), theme::text_primary())
    };
    painter.circle(center, PIN_SIZE / 2.0, fill, Stroke::new(1.0, theme::bg_panel()));
    let label = if count > MAX_COUNT_SHOWN { format!("{MAX_COUNT_SHOWN}+") } else { count.to_string() };
    painter.text(center, Align2::CENTER_CENTER, label, theme::semibold(theme::UI_XS), ink);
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
    use fc_core::ids::CommentId;
    use fc_core::kinds::comment::{Comment, CommentThread};
    use fc_core::{Author, Document, Stamp, V2, v2};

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
        assert!(pins.refresh(&doc, 1, 1, &[]).is_empty());
        thread_on(&mut doc, note, false);
        assert!(pins.refresh(&doc, 1, 1, &[]).is_empty(), "same revision: the cached counts stand");
        assert_eq!(pins.refresh(&doc, 1, 2, &[]).get(&note).map(|pin| pin.open), Some(1));
    }

    #[test]
    fn reading_a_thread_turns_its_pin_from_unread_to_read_without_a_board_change() {
        let mut doc = Document::default();
        let note = doc.add_item(ItemKind::Note { text: "Bat".into() }, V2::ZERO, v2(100.0, 100.0));
        let thread = thread_on(&mut doc, note, false);
        let Some(ItemKind::Comment(card)) = doc.item_mut(thread).map(|item| &mut item.kind) else { panic!() };
        let by_agent = Stamp::new(Author::Agent { client: "kiro".into() }, 1);
        card.messages.push(Comment { id: CommentId(1), text: "Hm".into(), posted: by_agent, ..Default::default() });
        let mut pins = PinCounts::default();
        assert!(pins.refresh(&doc, 1, 1, &[]).get(&note).is_some_and(|pin| pin.has_unread));
        let read = [CommentRead { board: 1, thread, last_read: CommentId(1) }];
        assert!(pins.refresh(&doc, 1, 1, &read).get(&note).is_some_and(|pin| !pin.has_unread));
    }

    fn pin_at(item: Id, x: f32, y: f32, open: usize) -> ScreenPin {
        ScreenPin { item, center: egui::pos2(x, y), info: PinInfo { open, has_unread: open == 2 } }
    }

    #[test]
    fn pins_in_the_same_square_form_one_cluster_at_their_mean_with_their_counts_added() {
        let pins = [pin_at(1, 10.0, 10.0, 1), pin_at(2, 20.0, 14.0, 2), pin_at(3, 400.0, 10.0, 1)];
        let clusters = cluster(&pins);
        assert_eq!(clusters.len(), 2);
        assert_eq!(clusters[0].items, vec![1, 2]);
        assert_eq!((clusters[0].open, clusters[0].has_unread), (3, true));
        assert_eq!(clusters[0].center, egui::pos2(15.0, 12.0));
        assert_eq!(clusters[1].items, vec![3]);
        assert!(cluster(&[]).is_empty());
    }

    #[test]
    fn a_thousand_pins_cluster_in_one_pass() {
        let at = |index: u64| pin_at(index, (index % 40) as f32 * 8.0, (index / 40) as f32 * 8.0, 1);
        let pins: Vec<ScreenPin> = (0..1_000u64).map(at).collect();
        let clusters = cluster(&pins);
        assert!(clusters.len() < pins.len() / 4, "{} clusters", clusters.len());
        assert_eq!(clusters.iter().map(|group| group.items.len()).sum::<usize>(), 1_000);
    }

    #[test]
    fn a_hit_area_is_centred_on_the_pin() {
        let area = hit_area(Pos2::new(100.0, 50.0));
        assert_eq!(area.center(), Pos2::new(100.0, 50.0));
        assert_eq!(area.size(), vec2(PIN_HIT_SIZE, PIN_HIT_SIZE));
    }
}
