//! Overlays painted over the items: the hover outline, selection outlines (`SelectionOverlay` in `04 · Componentes
//! Draft`), handles, drag previews (marquee, connect arrow, wall drop line, smart guides), the pen path in progress,
//! and the empty-board hint.
//!
//! To add an overlay: write a `paint_*` function here and call it from [`draw`] in the order it should stack.

use super::camera::Camera;
use super::cards;
use super::drag::Drag;
use super::handles;
use super::links::{ARROW_SIZE, arrow_head, box_exit};
use super::paint::{Geo, WALL_RADIUS, knob_fill, radius};
use super::snap::{self, Axis};
use crate::app::FrankApp;
use crate::theme;
use crate::tool::Tool;
use eframe::egui::{self, Align2, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, epaint, vec2};
use fc_core::{Document, Id, Item, ItemKind, Transform, V2, v2, wall};
use std::collections::HashSet;

/// A pen point this close to the first one closes the path (screen points).
pub const PEN_CLOSE_DISTANCE: f32 = 10.0;
/// Opacity of the marquee's fill (the selection blue).
const MARQUEE_FILL: f32 = 0.08;
/// Smart guides run this far past the boxes they join (screen points).
const GUIDE_OVERHANG: f32 = 8.0;
/// A selection outline this far off screen is skipped; it covers the outline and the animation diamond (points).
const SELECTION_CULL_MARGIN: f32 = 16.0;
/// Outline of one selected item, and of each item in a multi-selection (screen points).
const SELECTION_WIDTH: f32 = 2.0;
/// The kit's `Canvas/Selection` outline in a design space is a 1 pt line.
const DESIGN_SELECTION_WIDTH: f32 = 1.0;
const MULTI_SELECTION_WIDTH: f32 = 1.0;
/// Hover outline of a card (screen points), and the dash of a board card's hover outline.
const HOVER_WIDTH: f32 = 1.0;
const HOVER_DASH: f32 = 4.0;
const HOVER_DASH_GAP: f32 = 3.0;
/// Slots (G9.1.7): the dashed outline, and the distance between the diagonal stripes of an empty one (screen points).
const SLOT_DASH: f32 = 6.0;
const SLOT_DASH_GAP: f32 = 4.0;
const SLOT_STRIPE_GAP: f32 = 8.0;
/// Opacity of a slot's stripes (the component violet).
const SLOT_STRIPE_OPACITY: f32 = 0.35;

pub fn draw(app: &FrankApp, ui: &egui::Ui, painter: &Painter, rect: Rect) {
    let hover = ui.input(|i| i.pointer.hover_pos());
    paint_hover(app, ui, painter, rect, hover);
    paint_slots(app, painter, rect);
    paint_selection(app, painter, rect);
    if crate::present::is_locked(app) {
        crate::search::paint_marks(app, ui, painter, rect);
        return;
    }
    super::lock_badge::paint(app, ui, painter, rect);
    handles::paint(app, painter, rect);
    if let Some(hover) = hover {
        paint_drag(app, painter, rect, hover);
        super::create::paint_ghost(app, ui, painter, rect, hover);
    }
    super::drag::paint(app, painter, rect);
    paint_guides(app, painter, rect);
    paint_pen(app, painter, rect, hover);
    crate::search::paint_marks(app, ui, painter, rect);
}

/// Slots of components and of their instances (G9.1.7): a dashed violet outline, with diagonal stripes while the slot
/// is empty, as Pencil draws them. Rotated frames get neither.
// ponytail: invented look (the kit has no slot frame): Pencil's stripes in the component violet; the real one comes
// with the Pencil kit.
fn paint_slots(app: &FrankApp, painter: &Painter, rect: Rect) {
    let cam = app.canvas.cam;
    for item in app.doc.items.iter().filter(|item| fc_core::components::is_slot(item)) {
        let transform = app.doc.transform_at(item, app.time);
        if transform.rotation != 0.0 {
            continue;
        }
        let slot = Geo::new(&cam, rect, &transform).full();
        let visible = slot.intersect(rect);
        if !visible.is_positive() {
            continue;
        }
        let violet = theme::selection_component();
        let corners = [slot.left_top(), slot.right_top(), slot.right_bottom(), slot.left_bottom(), slot.left_top()];
        painter.extend(Shape::dashed_line(&corners, Stroke::new(1.0, violet), SLOT_DASH, SLOT_DASH_GAP));
        let is_empty = !app.doc.items.iter().any(|other| other.frame == Some(item.id));
        if !is_empty {
            continue;
        }
        let stripes = painter.with_clip_rect(visible);
        let stroke = Stroke::new(1.0, violet.gamma_multiply(SLOT_STRIPE_OPACITY));
        let first = ((visible.left() - visible.height()) / SLOT_STRIPE_GAP).floor() * SLOT_STRIPE_GAP;
        let mut x = first;
        while x < visible.right() {
            let from = Pos2::new(x, visible.bottom());
            let to = Pos2::new(x + visible.height(), visible.top());
            stripes.line_segment([from, to], stroke);
            x += SLOT_STRIPE_GAP;
        }
    }
}

/// Smart guides (DR3.5.3) while moving or resizing items: a line along every edge or centre of the dragged item
/// that lines up with an item on screen.
fn paint_guides(app: &FrankApp, painter: &Painter, rect: Rect) {
    let lead = match &app.canvas.drag {
        Drag::Move { origins, .. } => origins.first().map(|(id, _)| *id),
        Drag::Resize { id, .. } => Some(*id),
        _ => None,
    };
    let Some(item) = lead.and_then(|lead| app.doc.item(lead)) else { return };
    let moved = app.doc.transform_at(item, app.time).aabb();
    let cam = app.canvas.cam;
    let overhang = GUIDE_OVERHANG / cam.zoom;
    let stroke = Stroke::new(1.0, theme::accent());
    for guide in snap::guides_around(app, moved) {
        let (start, end) = match guide.axis {
            Axis::X => (v2(guide.at, guide.from - overhang), v2(guide.at, guide.to + overhang)),
            Axis::Y => (v2(guide.from - overhang, guide.at), v2(guide.to + overhang, guide.at)),
        };
        painter.line_segment([cam.to_screen(rect, start), cam.to_screen(rect, end)], stroke);
    }
}

/// Items drawn straight on the board, without a card behind (board cards, headings, transparent notes): their hover
/// outline is dashed (`Card/Board`, `Card/Heading` hover).
fn has_no_surface(item: &Item) -> bool {
    match item.kind {
        ItemKind::BoardRef { .. } | ItemKind::BoardShortcut { .. } | ItemKind::Text { .. } => true,
        ItemKind::Note { .. } => item.style.fill.0[3] == 0,
        _ => false,
    }
}

/// The hover outline (`Card/*` hover): a hairline around the card under the pointer, dashed on items without a
/// card behind them. Only
/// with the Select tool, nothing dragged and the pointer on the canvas itself (not over a panel or the toolbar).
fn paint_hover(app: &FrankApp, ui: &egui::Ui, painter: &Painter, rect: Rect, hover: Option<Pos2>) {
    if crate::design::hover::paint(app, ui, painter, rect, hover) {
        return;
    }
    let Some(pointer) = hover.filter(|pointer| rect.contains(*pointer)) else { return };
    let is_idle = app.tool == Tool::Select && matches!(app.canvas.drag, Drag::None) && app.canvas.editing.is_none();
    if !is_idle || ui.ctx().layer_id_at(pointer) != Some(ui.layer_id()) {
        return;
    }
    let cam = app.canvas.cam;
    let Some(id) = super::hit::hit_at(app, cam.to_world(rect, pointer)) else { return };
    if app.sel.items.contains(&id) {
        return;
    }
    let Some(item) = app.doc.item(id) else { return };
    let transform = app.doc.transform_at(item, app.time);
    let geo = Geo::new(&cam, rect, &transform);
    let corner = cards::card(&item.kind).outline_radius() * geo.scale;
    if has_no_surface(item) && transform.rotation == 0.0 {
        let outline = geo.full();
        let points = [outline.left_top(), outline.right_top(), outline.right_bottom(), outline.left_bottom(), outline.left_top()];
        let stroke = Stroke::new(HOVER_WIDTH, theme::border_strong());
        painter.extend(Shape::dashed_line(&points, stroke, HOVER_DASH, HOVER_DASH_GAP));
        return;
    }
    let stroke = Stroke::new(HOVER_WIDTH, theme::border_strong());
    let outline = epaint::RectShape::stroke(geo.full(), radius(corner), stroke, StrokeKind::Inside);
    painter.add(outline.with_angle(transform.rotation));
}

/// Outlines of the selected items on screen, and a small amber diamond on animated ones. One pass over the items
/// with a set of the selection, so selecting everything on a big board stays linear. One item gets the 2 pt
/// selection outline; in a multi-selection each item gets a hairline and the box around them is `handles.rs`.
fn paint_selection(app: &FrankApp, painter: &Painter, rect: Rect) {
    if app.sel.items.is_empty() {
        return;
    }
    let cam = app.canvas.cam;
    let selected: HashSet<Id> = app.sel.items.iter().copied().collect();
    let single_width = if crate::design::is_design_board(app) { DESIGN_SELECTION_WIDTH } else { SELECTION_WIDTH };
    let width = if selected.len() > 1 { MULTI_SELECTION_WIDTH } else { single_width };
    let stroke = Stroke::new(width, theme::selection_box());
    for item in app.doc.items.iter().filter(|item| selected.contains(&item.id)) {
        let id = &item.id;
        let transform = app.doc.transform_at(item, app.time);
        let corner = cards::card(&item.kind).outline_radius();
        let geo = Geo::new(&cam, rect, &transform);
        if !geo.full().expand(SELECTION_CULL_MARGIN).intersects(rect) {
            continue;
        }
        let stroke = Stroke::new(stroke.width, crate::design::components::selection_color(item));
        let outline = epaint::RectShape::stroke(geo.full(), radius(corner * geo.scale), stroke, StrokeKind::Outside);
        painter.add(outline.with_angle(transform.rotation));
        if app.doc.timeline.is_animated(*id) {
            let center = cam.to_screen(rect, transform.corners()[1]) + vec2(8.0, -8.0);
            let half = 4.0;
            let points = vec![
                center - vec2(0.0, half),
                center + vec2(half, 0.0),
                center + vec2(0.0, half),
                center - vec2(half, 0.0),
            ];
            painter.add(Shape::convex_polygon(points, theme::warning(), Stroke::NONE));
        }
    }
}

/// Feedback for the drag in progress, with the pointer at `hover`.
fn paint_drag(app: &FrankApp, painter: &Painter, rect: Rect, hover: Pos2) {
    let cam = app.canvas.cam;
    match &app.canvas.drag {
        Drag::DesignBox { start, end, .. } => {
            let text_box = Rect::from_two_pos(cam.to_screen(rect, *start), cam.to_screen(rect, *end));
            painter.rect_stroke(text_box, 0.0, Stroke::new(1.0, theme::selection_box()), StrokeKind::Inside);
        }
        Drag::Marquee { start, .. } => {
            let marquee = Rect::from_two_pos(cam.to_screen(rect, *start), hover);
            let fill = theme::selection_box().gamma_multiply(MARQUEE_FILL);
            painter.rect(marquee, 0.0, fill, Stroke::new(1.0, theme::selection_box()), StrokeKind::Inside);
        }
        Drag::Connect { from } => {
            let Some(item) = app.doc.item(*from) else { return };
            let transform = app.doc.transform_at(item, app.time);
            let start = cam.to_screen(rect, box_exit(&transform, cam.to_world(rect, hover)));
            painter.extend(Shape::dashed_line(&[start, hover], Stroke::new(1.5, theme::accent()), 8.0, 5.0));
            arrow_head(painter, hover, hover - start, ARROW_SIZE, theme::accent());
        }
        Drag::Move { flow_drop: Some(slot), origins, start, .. } => {
            let delta = app.canvas.cam.to_world(rect, hover) - *start;
            crate::design::flow::paint_drop(app, painter, rect, slot, origins, delta);
        }
        Drag::Move { drop: Some((wall_id, index)), .. } => paint_wall_drop(app, painter, rect, *wall_id, *index),
        Drag::None
        | Drag::Pan
        | Drag::Move { drop: None, .. }
        | Drag::Lasso { .. }
        | Drag::Resize { .. }
        | Drag::Scale { .. }
        | Drag::Rotate { .. }
        | Drag::GroupResize { .. }
        | Drag::GroupRotate { .. }
        | Drag::Radius { .. }
        | Drag::Create { .. }
        | Drag::PenHandle => {}
        Drag::Line { start, end, is_arrow } => {
            let cam = app.canvas.cam;
            let stroke = Stroke::new(LINE_PREVIEW_WIDTH, theme::accent());
            if *is_arrow {
                if let Some(points) = fc_core::design_tree::arrow::points(*start, *end) {
                    painter.add(egui::Shape::line(points.map(|point| cam.to_screen(rect, point)).to_vec(), stroke));
                }
            } else {
                let ends = [cam.to_screen(rect, *start), cam.to_screen(rect, *end)];
                painter.line_segment(ends, stroke);
            }
        }
    }
}

/// The line the Line tool shows while it is dragged (screen points).
const LINE_PREVIEW_WIDTH: f32 = 1.5;

/// Drop target while moving cards over a wall: outline the wall and show where the cards will land. An empty
/// wall's dashed slot fills with the accent tint and says "Drop here" (`Container/Column` drop-target).
fn paint_wall_drop(app: &FrankApp, painter: &Painter, rect: Rect, wall_id: Id, index: usize) {
    let cam = app.canvas.cam;
    let Some(wall_item) = app.doc.item(wall_id) else { return };
    let geo = Geo::new(&cam, rect, &wall_item.transform);
    let outline = Stroke::new(1.5, theme::accent());
    painter.rect_stroke(geo.full(), radius(WALL_RADIUS * geo.scale), outline, StrokeKind::Inside);
    if wall::children(&app.doc, wall_id).is_empty() {
        cards::paint_wall_drop_slot(painter, &geo, "Drop here");
        return;
    }
    if let Some((start, end)) = insertion_line(&app.doc, wall_id, index) {
        let (start, end) = (cam.to_screen(rect, start), cam.to_screen(rect, end));
        let line = Stroke::new(2.0, theme::accent());
        painter.line_segment([start, end], line);
        painter.circle(start, 3.5, knob_fill(), line);
        painter.circle(end, 3.5, knob_fill(), line);
    }
}

/// World start and end of the drop line for inserting at `index` in `wall_id`.
fn insertion_line(doc: &Document, wall_id: Id, index: usize) -> Option<(V2, V2)> {
    let wall_box = doc.item(wall_id)?.transform;
    let top = wall_box.pos.y - wall_box.size.y * 0.5;
    let left = wall_box.pos.x - wall_box.size.x * 0.5 + wall::PAD;
    let right = wall_box.pos.x + wall_box.size.x * 0.5 - wall::PAD;
    let children: Vec<Transform> =
        wall::children(doc, wall_id).iter().filter_map(|id| doc.item(*id)).map(|item| item.transform).collect();
    let y = match children.as_slice() {
        [] => top + wall::HEADER,
        [first, ..] if index == 0 => first.pos.y - first.size.y * 0.5 - wall::GAP * 0.5,
        stacked => {
            let previous = stacked[(index - 1).min(stacked.len() - 1)];
            previous.pos.y + previous.size.y * 0.5 + wall::GAP * 0.5
        }
    };
    Some((v2(left, y), v2(right, y)))
}

/// The pen path in progress: its outline, a dashed line to the pointer, bezier handles and point markers.
fn paint_pen(app: &FrankApp, painter: &Painter, rect: Rect, hover: Option<Pos2>) {
    let pen = &app.canvas.pen;
    if pen.is_empty() {
        return;
    }
    let cam = app.canvas.cam;
    let outline: Vec<Pos2> =
        Item::path_outline(pen, false).into_iter().map(|point| cam.to_screen(rect, point)).collect();
    painter.add(Shape::line(outline, Stroke::new(2.0, theme::accent())));
    if let (Some(last), Some(hover), Drag::None) = (pen.last(), hover, &app.canvas.drag) {
        let line = [cam.to_screen(rect, last.p), hover];
        painter.extend(Shape::dashed_line(&line, Stroke::new(1.0, theme::accent()), 6.0, 4.0));
    }
    for (index, point) in pen.iter().enumerate() {
        let screen = cam.to_screen(rect, point.p);
        if point.handle != V2::ZERO {
            paint_pen_handle(painter, &cam, rect, point.p, point.handle);
        }
        let is_near_pointer = hover.is_some_and(|hover| hover.distance(screen) < PEN_CLOSE_DISTANCE);
        let is_closing = index == 0 && pen.len() >= 2 && is_near_pointer;
        let half = if is_closing { 7.0 } else { 4.0 };
        let marker = Rect::from_center_size(screen, Vec2::splat(half * 2.0));
        painter.rect(marker, 1.0, knob_fill(), Stroke::new(1.5, theme::accent()), StrokeKind::Middle);
    }
}

/// A pen point's bezier handle: a line through the point with a dot at each end.
fn paint_pen_handle(painter: &Painter, cam: &Camera, rect: Rect, point: V2, handle: V2) {
    let (forward, back) = (cam.to_screen(rect, point + handle), cam.to_screen(rect, point - handle));
    painter.line_segment([forward, back], Stroke::new(1.0, theme::accent()));
    painter.circle_filled(forward, 3.0, theme::accent());
    painter.circle_filled(back, 3.0, theme::accent());
}

pub fn empty_hint(app: &FrankApp, painter: &Painter, rect: Rect) {
    // A design space draws its own empty state (G-01, `design::empty`).
    let is_empty = app.doc.items.is_empty() && !crate::design::is_design_board(app);
    // D-01 draws its own "Start your idea" panel on an empty project root.
    if is_empty && !super::template_preview::is_showing(app) && !crate::dashboard::is_empty_project_root(app) {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "Drop images, GIFs or videos here, or double-click for a note",
            theme::regular(theme::UI_LG),
            theme::text_secondary(),
        );
    }
}
