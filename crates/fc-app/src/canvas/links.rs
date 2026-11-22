//! Links (arrows between items): geometry and drawing.

use super::paint::{INK_2, LINK};
use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, vec2};
use fc_core::{Document, Id, Item, Link, Transform, V2};
use std::collections::HashMap;

/// Arrow head length (screen points).
pub const ARROW_SIZE: f32 = 10.0;
/// Label font size at 100 % zoom; it grows with the zoom up to `LABEL_MAX_ZOOM`.
const LABEL_FONT: f32 = 12.0;
const LABEL_MAX_ZOOM: f32 = 1.5;
/// Labels smaller than this on screen are not drawn.
const LABEL_MIN_FONT: f32 = 6.0;

/// The board's items by id, built once per frame so the link loop doesn't scan the items for every link.
pub fn items_by_id(doc: &Document) -> HashMap<Id, &Item> {
    doc.items.iter().map(|item| (item.id, item)).collect()
}

/// The two items a link joins, when both of its ends are items on this board.
// ponytail: lines with a free end (DR5.16) are neither drawn nor hit yet; the connector work draws points,
// anchors and styles.
pub fn item_ends<'a>(link: &Link, items_by_id: &HashMap<Id, &'a Item>) -> Option<(&'a Item, &'a Item)> {
    let from = items_by_id.get(&link.from.item_id()?)?;
    let to = items_by_id.get(&link.to.item_id()?)?;
    Some((from, to))
}

/// Point where the segment from the item's center towards `toward` leaves its box.
pub fn box_exit(transform: &Transform, toward: V2) -> V2 {
    let local = transform.world_to_local(toward);
    let half = transform.size * 0.5;
    let k = (half.x / local.x.abs().max(1e-6)).min(half.y / local.y.abs().max(1e-6)).min(1.0);
    transform.local_to_world(local * k)
}

/// World start and end of the arrow from `from` to `to`, on the edges of their boxes.
pub fn endpoints(doc: &Document, from: &Item, to: &Item, time: f32) -> (V2, V2) {
    let from = doc.transform_at(from, time);
    let to = doc.transform_at(to, time);
    (box_exit(&from, to.pos), box_exit(&to, from.pos))
}

pub fn arrow_head(painter: &Painter, tip: Pos2, direction: Vec2, size: f32, color: Color32) {
    let along = direction.normalized();
    let across = vec2(-along.y, along.x);
    let base = tip - along * size;
    let points = vec![tip, base + across * size * 0.5, base - across * size * 0.5];
    painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
}

pub fn draw(app: &FrankApp, painter: &Painter, rect: Rect) {
    let cam = app.canvas.cam;
    let story_current = app.story.as_ref().map(|story| story.current);
    let items_by_id = items_by_id(&app.doc);
    for link in &app.doc.links {
        let Some((from, to)) = item_ends(link, &items_by_id) else { continue };
        let (start, end) = endpoints(&app.doc, from, to, app.time);
        let (start, end) = (cam.to_screen(rect, start), cam.to_screen(rect, end));
        let is_selected = app.sel.link == Some(link.id);
        let color = if is_selected {
            theme::ACCENT
        } else if story_current.is_some() && story_current == link.from.item_id() {
            theme::PUMPKIN
        } else {
            LINK
        };
        let width = if is_selected { 2.0 } else { 1.5 };
        painter.line_segment([start, end], Stroke::new(width, color));
        arrow_head(painter, end, end - start, ARROW_SIZE, color);
        let font = LABEL_FONT * cam.zoom.min(LABEL_MAX_ZOOM);
        if !link.label.is_empty() && font >= LABEL_MIN_FONT {
            let mid = start + (end - start) * 0.5;
            let galley = painter.layout_no_wrap(link.label.clone(), FontId::proportional(font), INK_2);
            let pill = Rect::from_center_size(mid, galley.size() + vec2(font, font * 0.5));
            painter.rect_filled(pill, pill.height() * 0.5, Color32::WHITE);
            let border = if is_selected { theme::ACCENT } else { theme::LINE };
            painter.rect_stroke(pill, pill.height() * 0.5, Stroke::new(1.0, border), StrokeKind::Inside);
            painter.galley(pill.center() - galley.size() * 0.5, galley, INK_2);
        }
    }
}
