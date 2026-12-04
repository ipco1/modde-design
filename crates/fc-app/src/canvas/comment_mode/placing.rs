//! Placing a pin (comment behaviour K11, K12): a click puts a point pin, a click and drag draws an area. Inside a
//! frame (`container_at`) the pin is tied to it with fractions of the frame, so it moves with the frame; on empty
//! canvas it sits at world coordinates.
//!
//! Nothing is dispatched while the pin is only being placed: the pin becomes a draft that opens its popover, and
//! `comment_start` runs with the first message (`CommentMode::send`). A draft that is abandoned leaves no thread.

use super::CommentMode;
use crate::app::FrankApp;
use crate::canvas::pointer;
use eframe::egui::{self, CursorIcon, Pos2, Rect};
use fc_core::kinds::comment::{Area, CommentStart, Presentation, Spot, container_at};
use fc_core::math::v2;
use fc_core::workspace::BoardKind;
use fc_core::{BoardId, Document, Id, V2};

/// A drag shorter than this (screen points) is a click, so a hand that slips while clicking doesn't draw an area.
pub(super) const MIN_DRAG_PX: f32 = 6.0;
/// The smallest side of an area on a frame, as a fraction of the frame: below it the area is a point.
const MIN_AREA_FRACTION: f32 = 1.0e-3;

/// Where a new pin goes, as `comment_start` wants it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Placement {
    /// The frame (or wall) the pin is tied to; `None` on empty canvas.
    pub item: Option<Id>,
    /// The point on `item`, for a point pin tied to it.
    pub spot: Option<Spot>,
    /// The world point of a free point pin.
    pub at: Option<V2>,
    /// The rectangle of an area pin: fractions of `item` when there is one, else world units.
    pub area: Option<Area>,
    /// The pin's tip in world units, to draw the draft where it will be.
    pub tip: V2,
}

impl Placement {
    /// `comment_start` for this place with `text` as the first message.
    pub fn start_command(self, board: BoardId, text: String) -> CommentStart {
        let has_area = self.area.is_some();
        CommentStart {
            board,
            item: self.item,
            text,
            presentation: Presentation::Pin,
            spot: self.spot.filter(|_| !has_area),
            at: self.at.filter(|_| !has_area),
            area: self.area,
            ..Default::default()
        }
    }
}

/// Where a pin pressed at `start` and released at `end` (world units) goes. `is_area` is a drag that went past
/// [`MIN_DRAG_PX`]; the topmost frame under `start` takes the pin.
pub(super) fn placement(doc: &Document, kind: BoardKind, start: V2, end: V2, is_area: bool) -> Placement {
    let container = container_at(doc, kind, start).and_then(|id| doc.item(id));
    let Some(container) = container else {
        return free_placement(start, end, is_area);
    };
    let transform = &container.transform;
    if is_area {
        let (first, second) = (fraction_of(transform, start), fraction_of(transform, end));
        let area = Area {
            x: first.x.min(second.x),
            y: first.y.min(second.y),
            width: (first.x - second.x).abs(),
            height: (first.y - second.y).abs(),
        };
        if area.width > MIN_AREA_FRACTION && area.height > MIN_AREA_FRACTION {
            let tip = area.top_left_spot().world(transform);
            return Placement { item: Some(container.id), spot: None, at: None, area: Some(area), tip };
        }
    }
    match Spot::at(transform, start) {
        Some(spot) => Placement { item: Some(container.id), spot: Some(spot), at: None, area: None, tip: start },
        None => free_placement(start, end, false),
    }
}

fn free_placement(start: V2, end: V2, is_area: bool) -> Placement {
    let top_left = v2(start.x.min(end.x), start.y.min(end.y));
    let size = v2((start.x - end.x).abs(), (start.y - end.y).abs());
    if is_area && size.x > 0.0 && size.y > 0.0 {
        let area = Area { x: top_left.x, y: top_left.y, width: size.x, height: size.y };
        return Placement { item: None, spot: None, at: None, area: Some(area), tip: top_left };
    }
    Placement { item: None, spot: None, at: Some(start), area: None, tip: start }
}

/// `point` as fractions of an item's width and height, held inside the item (an area dragged past a frame's edge
/// stops at it).
fn fraction_of(transform: &fc_core::model::Transform, point: V2) -> V2 {
    let local = transform.world_to_local(point);
    let size = v2(transform.size.x.max(1.0e-4), transform.size.y.max(1.0e-4));
    v2((local.x / size.x + 0.5).clamp(0.0, 1.0), (local.y / size.y + 0.5).clamp(0.0, 1.0))
}

/// A press on the canvas that the comment tool is following.
#[derive(Clone, Copy, Debug)]
pub(super) struct Press {
    pub start: Pos2,
    pub current: Pos2,
    /// The press came while a popover or a draft was open: it closes that and places nothing.
    pub is_swallowed: bool,
}

impl Press {
    pub fn is_area(&self) -> bool {
        self.start.distance(self.current) >= MIN_DRAG_PX
    }
}

/// The pointer on the canvas while comment mode is on: follows a press, draws the area while it is dragged and
/// places the pin on release. Called by the canvas instead of the select tool's handler.
pub fn handle(app: &mut FrankApp, ui: &egui::Ui, rect: Rect) {
    let ctx = ui.ctx();
    let (pressed, down, released, position) = ctx.input(|input| {
        let pointer = &input.pointer;
        (pointer.primary_pressed(), pointer.primary_down(), pointer.primary_released(), pointer.latest_pos())
    });
    let Some(position) = position else { return };
    let is_over_canvas = pointer::is_over_canvas(ctx, rect, position);
    if is_over_canvas && !app.canvas.view.comment_mode.is_over_pin(position) {
        ctx.set_cursor_icon(CursorIcon::None);
    }
    if pressed && is_over_canvas && !app.canvas.view.comment_mode.is_over_pin(position) {
        let is_swallowed = app.canvas.view.comment_mode.open.is_some();
        app.canvas.view.comment_mode.gesture = Some(Press { start: position, current: position, is_swallowed });
    }
    let Some(mut press) = app.canvas.view.comment_mode.gesture else { return };
    if down {
        press.current = position;
        app.canvas.view.comment_mode.gesture = Some(press);
        ctx.request_repaint();
    }
    if !released {
        return;
    }
    app.canvas.view.comment_mode.gesture = None;
    if press.is_swallowed {
        // The press closed what was open (a popover, a draft); a pin is only placed by the next click.
        app.canvas.view.comment_mode.close();
        return;
    }
    place(app, rect, press, position);
}

/// Starts a draft pin where `press` ended: the popover opens with the reply box focused.
fn place(app: &mut FrankApp, rect: Rect, press: Press, release: Pos2) {
    let Some(kind) = app.ws.board(app.current).map(|board| board.kind) else { return };
    let start = app.canvas.cam.to_world(rect, press.start);
    let end = app.canvas.cam.to_world(rect, release);
    let placed = placement(&app.doc, kind, start, end, press.is_area());
    app.canvas.view.comment_mode.open_draft(placed);
}

impl CommentMode {
    /// Whether `point` (screen) is on a pin or cluster as of the last frame: a press there is the pin's.
    pub(super) fn is_over_pin(&self, point: Pos2) -> bool {
        self.pin_rects.iter().any(|pin| pin.contains(point))
    }

    /// The press being followed, if any.
    pub(super) fn press(&self) -> Option<Press> {
        self.gesture
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::ItemKind;
    use fc_core::kinds::Frame;

    fn board_with_frame() -> (Document, Id) {
        let mut doc = Document::default();
        let frame = doc.add_item(ItemKind::Frame(Frame::default()), v2(500.0, 300.0), v2(400.0, 200.0));
        (doc, frame)
    }

    #[test]
    fn a_click_in_a_frame_ties_the_pin_to_it_at_the_same_fraction() {
        let (doc, frame) = board_with_frame();
        let placed = placement(&doc, BoardKind::Design, v2(500.0, 300.0), v2(500.0, 300.0), false);
        assert_eq!(placed.item, Some(frame));
        let spot = placed.spot.expect("a point pin on a frame has a spot");
        assert!((spot.x - 0.5).abs() < 1.0e-4 && (spot.y - 0.5).abs() < 1.0e-4, "{spot:?}");
        assert_eq!((placed.at, placed.area), (None, None));
    }

    #[test]
    fn a_click_on_empty_canvas_is_a_free_pin_at_that_point() {
        let (doc, _) = board_with_frame();
        let placed = placement(&doc, BoardKind::Design, v2(5_000.0, 5_000.0), v2(5_000.0, 5_000.0), false);
        assert_eq!((placed.item, placed.spot, placed.at), (None, None, Some(v2(5_000.0, 5_000.0))));
    }

    #[test]
    fn a_drag_on_empty_canvas_is_a_free_area_with_the_pin_on_its_top_left_corner() {
        let doc = Document::default();
        let placed = placement(&doc, BoardKind::Design, v2(100.0, 80.0), v2(40.0, 20.0), true);
        let area = placed.area.expect("an area");
        assert_eq!((area.x, area.y, area.width, area.height), (40.0, 20.0, 60.0, 60.0));
        assert_eq!(placed.tip, v2(40.0, 20.0));
        assert_eq!(placed.at, None);
    }

    #[test]
    fn a_drag_in_a_frame_is_an_area_of_fractions_held_inside_the_frame() {
        let (doc, frame) = board_with_frame();
        // The frame spans x 300..700, y 200..400; the drag ends far outside it.
        let placed = placement(&doc, BoardKind::Design, v2(400.0, 250.0), v2(9_000.0, 9_000.0), true);
        assert_eq!(placed.item, Some(frame));
        let area = placed.area.expect("an area");
        assert!((area.x - 0.25).abs() < 1.0e-4 && (area.y - 0.25).abs() < 1.0e-4, "{area:?}");
        assert!((area.x + area.width - 1.0).abs() < 1.0e-4, "the area stops at the frame's edge");
        assert_eq!(placed.spot, None);
    }

    #[test]
    fn the_start_command_has_a_spot_or_an_at_or_an_area_never_two() {
        let (doc, _) = board_with_frame();
        let area =
            placement(&doc, BoardKind::Design, v2(400.0, 250.0), v2(600.0, 350.0), true).start_command(1, "x".into());
        assert!(area.area.is_some() && area.spot.is_none() && area.at.is_none());
        let point =
            placement(&doc, BoardKind::Design, v2(400.0, 250.0), v2(400.0, 250.0), false).start_command(1, "x".into());
        assert!(point.spot.is_some() && point.at.is_none() && point.area.is_none());
        let free =
            placement(&doc, BoardKind::Design, v2(9_000.0, 0.0), v2(9_000.0, 0.0), false).start_command(1, "x".into());
        assert!(free.at.is_some() && free.item.is_none());
        assert_eq!(free.presentation, Presentation::Pin);
    }

    #[test]
    fn a_zero_size_drag_is_a_point() {
        let doc = Document::default();
        let placed = placement(&doc, BoardKind::Design, v2(10.0, 10.0), v2(10.0, 50.0), true);
        assert_eq!(placed.at, Some(v2(10.0, 10.0)));
    }
}
