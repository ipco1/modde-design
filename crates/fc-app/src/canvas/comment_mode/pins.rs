//! The pins of pin threads on the canvas (`Collab/CommentPin`, comment behaviour K1, K2, K13): a 32 px balloon at a
//! fixed screen size with the author's avatar, an accent ring and dot while unread, the accent fill while open.
//! Pins that fall in the same 32 px square group into a numbered cluster (the existing `comment_pins::cluster`), and
//! a click on a cluster zooms in on it. A click on a pin opens its popover, hovering it shows the preview, and a drag
//! moves it (`comment_move`).
//!
//! The list of pins is rebuilt only when the board's revision, the read marks or the people change ([`PinList`]).
//! Each frame then visits the pins, not the board's items: one world-to-screen conversion and a rectangle test per
//! pin, so 200 pin threads on a board of 1 000 items cost less than the corner count pins, which look up every
//! visible item.

use super::look::{self, PIN_SIDE, Who};
use super::{CommentMode, Target};
use crate::app::FrankApp;
use crate::canvas::Camera;
use crate::canvas::comment_pins::{CLUSTER_ZOOM_STEP, ScreenPin, cluster};
use crate::theme;
use eframe::egui::{self, Align2, Color32, CornerRadius, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2};
use eframe::egui::{pos2, vec2};
use fc_core::kinds::CommentCommand;
use fc_core::kinds::comment::inbox::{PinInfo, read_up_to, unread_count};
use fc_core::kinds::comment::{Area, CommentMove, PinTarget, Spot, container_at};
use fc_core::math::v2;
use fc_core::project_info::Person;
use fc_core::view_state::CommentRead;
use fc_core::workspace::BoardKind;
use fc_core::{Author, BoardId, Command, Document, Id, ItemKind, V2};
use std::collections::HashMap;

/// The pin's body: a 32 px square rounded everywhere except the bottom-left corner, which is the tip.
const TIP_RADIUS: CornerRadius = CornerRadius { nw: 16, ne: 16, se: 16, sw: 0 };
const DOT_SIDE: f32 = 10.0;
/// Where the unread dot's top-left corner sits from the pin's: `(24, -3)`.
const DOT_OFFSET: Vec2 = vec2(24.0, -3.0);
const DOT_EDGE: f32 = 2.0;
const RING_WIDTH: f32 = 2.0;
/// The cluster circle (`Collab/CommentPin` `cluster`).
const CLUSTER_EDGE: f32 = 2.0;
const AREA_STROKE_HOVER: f32 = 1.0;
const AREA_STROKE_OPEN: f32 = 2.0;
/// Pins this far outside the canvas (screen points) are not visited.
const CULL_MARGIN: f32 = PIN_SIDE;
/// How see-through the pin that follows the pointer is.
const GHOST_OPACITY: f32 = 0.7;

/// One pin thread as the canvas needs it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct PinEntry {
    pub thread: Id,
    /// Where the pin's tip is, in world units.
    pub tip: V2,
    pub anchor: Option<Id>,
    pub area: Option<Area>,
    pub is_unread: bool,
    pub is_resolved: bool,
    pub is_hidden: bool,
    pub who: Who,
    pub message_count: usize,
}

/// What the list was made from.
type ListKey = (BoardId, u64, usize, u64, usize);

/// Every pin thread of the open board, kept while the board, the read marks and the people stay as they are.
#[derive(Default)]
pub(super) struct PinList {
    key: Option<ListKey>,
    entries: Vec<PinEntry>,
    by_thread: HashMap<Id, usize>,
    #[cfg(test)]
    pub rebuilds: usize,
}

impl PinList {
    /// The pins as the board is now, built again only if `revision`, the read marks or the people changed.
    pub fn refresh(
        &mut self,
        doc: &Document,
        board: BoardId,
        revision: u64,
        reads: &[CommentRead],
        people: &[Person],
    ) -> &[PinEntry] {
        let marks: u64 = reads.iter().map(|read| read.last_read.0).sum();
        let key = (board, revision, reads.len(), marks, people.len());
        if self.key != Some(key) {
            self.entries = build(doc, board, reads, people);
            self.by_thread = self.entries.iter().enumerate().map(|(index, entry)| (entry.thread, index)).collect();
            self.key = Some(key);
            #[cfg(test)]
            {
                self.rebuilds += 1;
            }
        }
        &self.entries
    }

    pub fn entries(&self) -> &[PinEntry] {
        &self.entries
    }

    pub fn get(&self, thread: Id) -> Option<&PinEntry> {
        self.by_thread.get(&thread).and_then(|index| self.entries.get(*index))
    }
}

/// One entry for each pin thread of `doc`, in board order.
pub(super) fn build(doc: &Document, board: BoardId, reads: &[CommentRead], people: &[Person]) -> Vec<PinEntry> {
    let mut entries = Vec::new();
    for item in &doc.items {
        let ItemKind::Comment(thread) = &item.kind else { continue };
        if !thread.is_pin() {
            continue;
        }
        let author = thread.messages.first().map_or(&Author::User, |message| &message.posted.by);
        let unread = unread_count(thread, read_up_to(reads, board, item.id));
        entries.push(PinEntry {
            thread: item.id,
            tip: item.transform.pos,
            anchor: thread.anchor,
            area: thread.area,
            is_unread: unread > 0,
            is_resolved: thread.is_resolved,
            is_hidden: item.is_hidden,
            who: look::who(people, author),
            message_count: thread.messages.len(),
        });
    }
    entries
}

/// A pin drag in progress: the pin's thread and how far the pointer has moved since the press (screen points).
#[derive(Clone, Copy, Debug)]
pub(super) struct PinDrag {
    pub thread: Id,
    pub delta: Vec2,
}

/// What the pins ask the canvas for this frame.
enum Event {
    Open(Id),
    ZoomAt(Pos2),
    /// A pin was dropped with its tip at this world point.
    Moved {
        thread: Id,
        tip: V2,
    },
}

/// How a pin looks (`Collab/CommentPin` states).
#[derive(Clone, Copy)]
struct PinLook<'a> {
    who: &'a Who,
    is_unread: bool,
    is_open: bool,
    is_hovered: bool,
}

/// The pin's rectangle for a tip at `tip` on screen: the pin stands on it, its bottom-left corner at the tip.
pub(super) fn pin_rect(tip: Pos2) -> Rect {
    Rect::from_min_size(pos2(tip.x, tip.y - PIN_SIDE), Vec2::splat(PIN_SIDE))
}

/// What one frame of pins is drawn on and with.
struct Scene<'a> {
    ui: &'a egui::Ui,
    painter: &'a Painter,
    board: BoardId,
    rect: Rect,
    camera: Camera,
}

/// Draws and handles the pins, the open thread's pin and area, the draft pin and the pin being dragged.
pub(super) fn show(app: &mut FrankApp, ui: &egui::Ui, painter: &Painter, rect: Rect) {
    if app.canvas.view.are_comments_hidden {
        let mode = &mut app.canvas.view.comment_mode;
        mode.pin_rects.clear();
        mode.hover = Default::default();
        return;
    }
    let board = app.current;
    let time = ui.input(|input| input.time);
    let reads = crate::resume::comment_reads(&app.dashboard_ui.resume);
    let scene = Scene { ui, painter, board, rect, camera: app.canvas.cam };
    let open_thread = app.canvas.view.comment_mode.opened_thread();
    let draft = app.canvas.view.comment_mode.open_target();
    let CommentMode { pins, pin_drag, hover, pin_rects, .. } = &mut app.canvas.view.comment_mode;
    pins.refresh(&app.doc, board, app.doc_revision, reads, &app.ws.people);
    let mut visible: Vec<ScreenPin> = Vec::new();
    for entry in pins.entries() {
        if entry.is_hidden || (entry.is_resolved && open_thread != Some(entry.thread)) {
            continue;
        }
        let body = pin_rect(scene.camera.to_screen(rect, entry.tip));
        if !body.expand(CULL_MARGIN).intersects(rect) {
            continue;
        }
        let info = PinInfo { open: 1, has_unread: entry.is_unread };
        visible.push(ScreenPin { item: entry.thread, center: body.center(), info });
    }
    let mut events: Vec<Event> = Vec::new();
    let mut rects: Vec<Rect> = Vec::new();
    let mut hovered: Option<Id> = None;
    let dragged = *pin_drag;
    let (open_pins, rest): (Vec<ScreenPin>, Vec<ScreenPin>) =
        visible.into_iter().partition(|pin| open_thread == Some(pin.item));
    // A pin being dragged is never clustered: its click and drag belong to its own widget.
    let (dragging, others): (Vec<ScreenPin>, Vec<ScreenPin>) =
        rest.into_iter().partition(|pin| dragged.is_some_and(|drag| drag.thread == pin.item));
    for pin in &dragging {
        let Some(entry) = pins.get(pin.item) else { continue };
        rects.push(single_pin(&scene, entry, pin_drag, &mut events).rect);
    }
    for group in cluster(&others) {
        if let [only] = group.items.as_slice() {
            let Some(entry) = pins.get(*only) else { continue };
            let response = single_pin(&scene, entry, pin_drag, &mut events);
            rects.push(response.rect);
            if response.hovered() && pin_drag.is_none() {
                hovered = Some(entry.thread);
            }
            continue;
        }
        let id = ui.make_persistent_id(("fc-comment-cluster", board, group.items[0]));
        let body = Rect::from_center_size(group.center, Vec2::splat(PIN_SIDE));
        let response = ui.interact(body, id, Sense::click());
        paint_cluster(painter, group.center, group.items.len());
        rects.push(body);
        let tip = format!("{} comments here. Click to zoom in", group.items.len());
        crate::widgets::TooltipExt::tooltip(response.clone(), &tip);
        if response.clicked() {
            events.push(Event::ZoomAt(group.center));
        }
    }
    for pin in &open_pins {
        let Some(entry) = pins.get(pin.item) else { continue };
        paint_area(painter, &app.doc, &scene.camera, rect, entry.anchor, entry.area, true);
        let body = pin_rect(scene.camera.to_screen(rect, entry.tip));
        paint_pin(painter, body, &PinLook { who: &entry.who, is_unread: false, is_open: true, is_hovered: false });
        rects.push(body);
    }
    if let Some(Target::Draft(placed)) = draft {
        paint_area(painter, &app.doc, &scene.camera, rect, placed.item, placed.area, true);
        let body = pin_rect(scene.camera.to_screen(rect, placed.tip));
        let who = look::who(&app.ws.people, &Author::User);
        paint_pin(painter, body, &PinLook { who: &who, is_unread: false, is_open: true, is_hovered: false });
        rects.push(body);
    }
    if let Some(entry) = hovered.and_then(|thread| pins.get(thread)) {
        paint_area(painter, &app.doc, &scene.camera, rect, entry.anchor, entry.area, false);
    }
    hover.observe(hovered, time);
    *pin_rects = rects;
    for event in events {
        run(app, rect, event);
    }
}

/// One pin that is minimized: draws it and turns its click and drag into events.
fn single_pin(
    scene: &Scene<'_>,
    entry: &PinEntry,
    pin_drag: &mut Option<PinDrag>,
    events: &mut Vec<Event>,
) -> egui::Response {
    let Scene { ui, painter, board, rect, camera } = scene;
    let body = pin_rect(camera.to_screen(*rect, entry.tip));
    let id = ui.make_persistent_id(("fc-comment-thread-pin", *board, entry.thread));
    let response = ui.interact(body, id, Sense::click_and_drag());
    let is_hovered = response.hovered() || response.dragged();
    // The pin follows the pointer while it is dragged; the widget stays where the press began.
    let offset = pin_drag.filter(|drag| drag.thread == entry.thread).map_or(Vec2::ZERO, |drag| drag.delta);
    let look = PinLook { who: &entry.who, is_unread: entry.is_unread, is_open: false, is_hovered };
    paint_pin(painter, body.translate(offset), &look);
    if response.drag_started() {
        *pin_drag = Some(PinDrag { thread: entry.thread, delta: Vec2::ZERO });
    }
    if response.dragged()
        && let Some(drag) = pin_drag.as_mut()
    {
        drag.delta += response.drag_delta();
    }
    if response.drag_stopped()
        && let Some(drag) = pin_drag.take()
    {
        let moved = drag.delta / camera.zoom;
        events.push(Event::Moved { thread: entry.thread, tip: v2(entry.tip.x + moved.x, entry.tip.y + moved.y) });
    }
    if response.clicked() {
        events.push(Event::Open(entry.thread));
    }
    response
}

/// While comment mode is on: the pin that follows the pointer (the pointer is a pin, K15) and, during a drag, the
/// outline of the area being drawn.
// ponytail: egui can't set a pin-shaped OS cursor, so the real cursor is hidden over the canvas
// (`placing::handle`) and a ghost pin is painted at the pointer instead.
pub(super) fn paint_gesture(app: &FrankApp, ui: &egui::Ui, painter: &Painter, rect: Rect) {
    let mode = &app.canvas.view.comment_mode;
    let Some(position) = ui.input(|input| input.pointer.latest_pos()) else { return };
    let press = mode.press().filter(|press| !press.is_swallowed);
    if let Some(press) = press.filter(|press| press.is_area()) {
        let outline = Rect::from_two_pos(press.start, press.current).intersect(rect);
        painter.rect(
            outline,
            theme::RADIUS_XS,
            theme::accent_subtle(),
            Stroke::new(AREA_STROKE_OPEN, theme::accent()),
            StrokeKind::Inside,
        );
        return;
    }
    if !crate::canvas::pointer::is_over_canvas(ui.ctx(), rect, position)
        || mode.is_over_pin(position)
        || mode.open_target().is_some()
    {
        return;
    }
    let who = look::who(&app.ws.people, &Author::User);
    let mut ghost = painter.clone();
    ghost.multiply_opacity(GHOST_OPACITY);
    paint_pin(&ghost, pin_rect(position), &PinLook { who: &who, is_unread: false, is_open: false, is_hovered: false });
}

/// Does what the pins asked for. Each model change is one command.
fn run(app: &mut FrankApp, rect: Rect, event: Event) {
    match event {
        Event::Open(thread) => app.canvas.view.comment_mode.open_thread(thread),
        Event::ZoomAt(center) => app.canvas.cam.zoom_at(rect, center, CLUSTER_ZOOM_STEP),
        Event::Moved { thread, tip } => {
            let Some(kind) = app.ws.board(app.current).map(|board| board.kind) else { return };
            let to = move_target(&app.doc, kind, tip);
            let command = CommentMove { board: app.current, item: thread, to };
            // A refusal (an area that doesn't fit the new frame) goes to the status line.
            let _ = app.dispatch(Command::Comment(CommentCommand::Move(command)));
        }
    }
}

/// Where a pin dropped with its tip at `tip` (world units) goes: tied to the frame under it, at the same fraction,
/// or free on empty canvas (K13).
pub(super) fn move_target(doc: &Document, kind: BoardKind, tip: V2) -> PinTarget {
    let frame = container_at(doc, kind, tip).and_then(|id| doc.item(id));
    match frame.and_then(|frame| Spot::at(&frame.transform, tip).map(|spot| (frame.id, spot))) {
        Some((item, spot)) => PinTarget::Anchored { item, spot },
        None => PinTarget::Free { at: tip },
    }
}

/// Paints one pin (`Collab/CommentPin`): a 1 px edge by default, an accent ring and dot when unread, an accent body
/// when open, a stronger edge and a shadow on hover.
fn paint_pin(painter: &Painter, body: Rect, pin: &PinLook<'_>) {
    if pin.is_hovered {
        painter.add(theme::shadow_lg().as_shape(body, TIP_RADIUS));
    }
    let fill = if pin.is_open { theme::accent() } else { theme::bg_panel() };
    let stroke = match (pin.is_open, pin.is_unread, pin.is_hovered) {
        (true, _, _) => Stroke::NONE,
        (false, true, _) => Stroke::new(RING_WIDTH, theme::accent()),
        (false, false, true) => Stroke::new(RING_WIDTH, theme::border_strong()),
        (false, false, false) => Stroke::new(1.0, theme::border()),
    };
    painter.rect(body, TIP_RADIUS, fill, stroke, StrokeKind::Inside);
    look::paint_avatar(painter, body.center(), look::AVATAR_SIDE, pin.who);
    if pin.is_unread && !pin.is_open {
        let dot = Rect::from_min_size(body.min + DOT_OFFSET, Vec2::splat(DOT_SIDE));
        painter.circle_filled(dot.center(), DOT_SIDE / 2.0 + DOT_EDGE, theme::bg_panel());
        painter.circle_filled(dot.center(), DOT_SIDE / 2.0, theme::accent());
    }
}

/// A cluster of `count` pins: a dark circle with the count (`Collab/CommentPin` `cluster`).
fn paint_cluster(painter: &Painter, center: Pos2, count: usize) {
    painter.circle(center, PIN_SIDE / 2.0, theme::overlay_bg(), Stroke::new(CLUSTER_EDGE, theme::bg_panel()));
    painter.text(center, Align2::CENTER_CENTER, count.to_string(), theme::semibold(12.0), theme::overlay_text());
}

/// The outline of a pin's area while the pin is hovered or open (`Collab/CommentArea`): the accent tint with a thin
/// edge, a thicker one when open. A turned frame turns the outline with it.
// ponytail: the kit's area has 2 px rounded corners; a turned frame's outline is a polygon with square corners.
pub(super) fn paint_area(
    painter: &Painter,
    doc: &Document,
    camera: &Camera,
    rect: Rect,
    anchor: Option<Id>,
    area: Option<Area>,
    is_open: bool,
) {
    let Some(area) = area else { return };
    let transform = anchor.and_then(|id| doc.item(id)).map(|item| &item.transform);
    if anchor.is_some() && transform.is_none() {
        return;
    }
    let corners = area.corners(transform).map(|corner| camera.to_screen(rect, corner));
    let width = if is_open { AREA_STROKE_OPEN } else { AREA_STROKE_HOVER };
    let fill: Color32 = theme::accent_subtle();
    painter.add(Shape::convex_polygon(corners.to_vec(), fill, Stroke::new(width, theme::accent())));
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::ids::CommentId;
    use fc_core::kinds::Frame;
    use fc_core::kinds::comment::{Comment, CommentThread, Presentation};
    use fc_core::{Stamp, v2};

    fn pin_thread(doc: &mut Document, at: V2, author: Author, resolved: bool) -> Id {
        let message =
            Comment { id: CommentId(1), text: "Hm".into(), posted: Stamp::new(author, 5), ..Default::default() };
        let thread = CommentThread {
            messages: vec![message],
            is_resolved: resolved,
            presentation: Presentation::Pin,
            ..Default::default()
        };
        doc.add_item(ItemKind::Comment(thread), at, v2(1.0, 1.0))
    }

    #[test]
    fn the_list_has_every_pin_thread_and_no_card_thread() {
        let mut doc = Document::default();
        let pin = pin_thread(&mut doc, v2(10.0, 20.0), Author::User, false);
        doc.add_item(ItemKind::Comment(CommentThread::default()), V2::ZERO, v2(280.0, 120.0));
        let entries = build(&doc, 1, &[], &[]);
        assert_eq!(entries.len(), 1);
        assert_eq!((entries[0].thread, entries[0].tip), (pin, v2(10.0, 20.0)));
    }

    #[test]
    fn a_pin_is_unread_only_for_a_message_by_someone_else_after_the_read_mark() {
        let mut doc = Document::default();
        let own = pin_thread(&mut doc, V2::ZERO, Author::User, false);
        let agent = Author::Agent { client: "kiro".into() };
        let other = pin_thread(&mut doc, V2::ZERO, agent, false);
        let entries = build(&doc, 1, &[], &[]);
        let unread = |thread: Id| entries.iter().find(|entry| entry.thread == thread).map(|entry| entry.is_unread);
        assert_eq!((unread(own), unread(other)), (Some(false), Some(true)));
        let read = [CommentRead { board: 1, thread: other, last_read: CommentId(1) }];
        let entries = build(&doc, 1, &read, &[]);
        assert_eq!(entries.iter().find(|entry| entry.thread == other).map(|entry| entry.is_unread), Some(false));
    }

    #[test]
    fn the_list_is_rebuilt_only_when_the_revision_the_marks_or_the_people_change() {
        let mut doc = Document::default();
        pin_thread(&mut doc, V2::ZERO, Author::User, false);
        let mut list = PinList::default();
        list.refresh(&doc, 1, 1, &[], &[]);
        list.refresh(&doc, 1, 1, &[], &[]);
        assert_eq!(list.rebuilds, 1, "same revision: the list stands");
        list.refresh(&doc, 1, 2, &[], &[]);
        assert_eq!(list.rebuilds, 2);
        let read = [CommentRead { board: 1, thread: 1, last_read: CommentId(1) }];
        list.refresh(&doc, 1, 2, &read, &[]);
        assert_eq!(list.rebuilds, 3, "a read mark changes the rings");
    }

    #[test]
    fn two_hundred_pins_on_a_board_of_a_thousand_items_build_in_one_pass_and_cluster_in_one() {
        let mut doc = Document::default();
        for index in 0..1_000 {
            doc.add_item(ItemKind::Note { text: "n".into() }, v2(index as f32 * 10.0, 0.0), v2(8.0, 8.0));
        }
        for index in 0..200 {
            pin_thread(&mut doc, v2(index as f32 * 40.0, 100.0), Author::User, false);
        }
        let entries = build(&doc, 1, &[], &[]);
        assert_eq!(entries.len(), 200);
        let on_screen: Vec<ScreenPin> = entries
            .iter()
            .map(|entry| ScreenPin {
                item: entry.thread,
                center: pos2(entry.tip.x / 10.0, entry.tip.y / 10.0),
                info: PinInfo { open: 1, has_unread: false },
            })
            .collect();
        let groups = cluster(&on_screen);
        assert_eq!(groups.iter().map(|group| group.items.len()).sum::<usize>(), 200);
        assert!(groups.len() < 200, "pins that overlap on screen group");
    }

    #[test]
    fn a_dropped_pin_ties_to_the_frame_under_it_and_frees_itself_outside() {
        let mut doc = Document::default();
        let frame = doc.add_item(ItemKind::Frame(Frame::default()), v2(200.0, 100.0), v2(200.0, 100.0));
        let PinTarget::Anchored { item, spot } = move_target(&doc, BoardKind::Design, v2(200.0, 100.0)) else {
            panic!("inside the frame the pin is tied to it")
        };
        assert_eq!(item, frame);
        assert!((spot.x - 0.5).abs() < 1.0e-4 && (spot.y - 0.5).abs() < 1.0e-4);
        assert_eq!(move_target(&doc, BoardKind::Design, v2(900.0, 900.0)), PinTarget::Free { at: v2(900.0, 900.0) });
    }

    #[test]
    fn a_pin_stands_on_its_tip() {
        let body = pin_rect(pos2(100.0, 100.0));
        assert_eq!(body.left_bottom(), pos2(100.0, 100.0), "the bottom-left corner is the anchor point");
        assert_eq!(body.size(), Vec2::splat(PIN_SIDE));
    }
}
