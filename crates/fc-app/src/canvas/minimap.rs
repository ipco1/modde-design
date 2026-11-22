//! The minimap (DR3.4): the whole board in the canvas's bottom-right corner, above the zoom pill, as item boxes
//! only, with the visible area outlined. Clicking or dragging on it moves the camera there.
//!
//! The boxes come from the board index, so drawing the map costs one rectangle per item and no item content. The
//! map covers the board's content plus the visible area; while a drag on the map runs, that extent stays frozen
//! so the map doesn't shift under the pointer.

use super::camera::visible_world;
use super::index::{expand, union};
use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, Color32, Mesh, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2, pos2, vec2};
use fc_core::{Aabb, Id, V2, v2};
use std::collections::HashSet;
use std::sync::Arc;

/// Size of the map (screen points), on the 4 px grid.
const MAP_SIZE: Vec2 = vec2(192.0, 128.0);
/// Gap from the canvas's right edge, and from the zoom pill below it.
const EDGE: f32 = 12.0;
/// Height of the zoom pill plus the gap above it (`toolbar.rs`: 36 pt buttons, 6 pt padding, 8 pt gap).
const ZOOM_PILL_CLEARANCE: f32 = 36.0 + 2.0 * 6.0 + 8.0;
/// Inner padding between the map's frame and the board drawn in it.
const PADDING: f32 = 8.0;
const CORNER_RADIUS: f32 = 8.0;
/// The map hides on a canvas smaller than this, where it would cover the work.
const MIN_CANVAS: Vec2 = vec2(640.0, 480.0);
/// Item boxes never shrink below this on the map (points), so a lone note stays visible.
const MIN_BOX_SIDE: f32 = 1.5;
/// Share of the extent added around the board, so edge items don't touch the frame.
const EXTENT_MARGIN: f32 = 0.05;
/// Item boxes: a quiet grey (not text, so the contrast rule doesn't apply).
const BOX_COLOR: Color32 = theme::LINE_2;

#[derive(Default)]
pub struct MinimapState {
    /// The world extent frozen at the start of a drag on the map.
    drag_extent: Option<Aabb>,
    /// The item boxes, rebuilt when the board index, the map's place or its extent changes.
    boxes: Arc<Mesh>,
    boxes_key: Option<BoxesKey>,
}

#[derive(Clone, Copy, PartialEq)]
struct BoxesKey {
    index_generation: u64,
    frame: Rect,
    extent_min: V2,
    extent_max: V2,
}

/// Paints the minimap and moves the camera when it is clicked or dragged.
pub fn show(app: &mut FrankApp, ui: &egui::Ui, canvas: Rect) {
    let Some(content) = app.canvas.view.index.content_bounds() else { return };
    let is_room = canvas.width() >= MIN_CANVAS.x && canvas.height() >= MIN_CANVAS.y;
    if !app.canvas.view.prefs.is_minimap_shown || !is_room {
        return;
    }
    let frame = map_rect(canvas);
    let response = ui.interact(frame, ui.scope_id().with("fc-minimap"), Sense::click_and_drag());
    let visible = visible_world(&app.canvas.cam, canvas);
    let extent = match app.canvas.view.minimap.drag_extent {
        Some(frozen) if response.dragged() => frozen,
        _ => map_extent(content, visible),
    };
    let map = MapTransform::new(frame.shrink(PADDING), extent);
    let key = BoxesKey {
        index_generation: app.canvas.view.index.generation(),
        frame,
        extent_min: extent.min,
        extent_max: extent.max,
    };
    if app.canvas.view.minimap.boxes_key != Some(key) {
        app.canvas.view.minimap.boxes = Arc::new(item_boxes(app, &map));
        app.canvas.view.minimap.boxes_key = Some(key);
    }
    paint(app, ui.painter(), frame, &map, visible);
    navigate(app, &response, &map, extent, canvas);
}

/// The map's frame on screen: bottom-right, above the zoom pill.
pub(super) fn map_rect(canvas: Rect) -> Rect {
    let max = pos2(canvas.right() - EDGE, canvas.bottom() - EDGE - ZOOM_PILL_CLEARANCE);
    Rect::from_min_max(max - MAP_SIZE, max)
}

/// The world box the map shows: the content and the visible area, with a small margin.
fn map_extent(content: Aabb, visible: Aabb) -> Aabb {
    let all = union(content, visible);
    let margin = (all.max - all.min).x.max((all.max - all.min).y) * EXTENT_MARGIN;
    expand(all, margin)
}

/// World ⇄ map mapping: the extent fitted and centred in the map's inner rect, keeping its aspect.
struct MapTransform {
    origin: Pos2,
    world_min: V2,
    scale: f32,
}

impl MapTransform {
    fn new(inner: Rect, extent: Aabb) -> Self {
        let size = (extent.max - extent.min).max(v2(1.0, 1.0));
        let scale = (inner.width() / size.x).min(inner.height() / size.y);
        let used = vec2(size.x, size.y) * scale;
        MapTransform { origin: inner.center() - used * 0.5, world_min: extent.min, scale }
    }

    fn to_map(&self, world: V2) -> Pos2 {
        self.origin + vec2(world.x - self.world_min.x, world.y - self.world_min.y) * self.scale
    }

    fn to_world(&self, map: Pos2) -> V2 {
        let local = (map - self.origin) / self.scale;
        self.world_min + v2(local.x, local.y)
    }

    fn box_rect(&self, bounds: Aabb) -> Rect {
        let rect = Rect::from_min_max(self.to_map(bounds.min), self.to_map(bounds.max));
        let grow = (Vec2::splat(MIN_BOX_SIDE) - rect.size()).max(Vec2::ZERO) * 0.5;
        rect.expand2(grow)
    }
}

fn paint(app: &FrankApp, painter: &egui::Painter, frame: Rect, map: &MapTransform, visible: Aabb) {
    let painter = painter.with_clip_rect(frame);
    painter.rect(frame, CORNER_RADIUS, theme::ISLAND, Stroke::new(1.0, theme::LINE), StrokeKind::Inside);
    painter.add(Shape::Mesh(app.canvas.view.minimap.boxes.clone()));
    paint_selection(app, &painter, map);
    let view = Rect::from_min_max(map.to_map(visible.min), map.to_map(visible.max)).intersect(frame);
    painter.rect(view, 2.0, theme::ACCENT.gamma_multiply(0.08), Stroke::new(1.5, theme::ACCENT), StrokeKind::Inside);
}

/// One grey box per item, back to front.
fn item_boxes(app: &FrankApp, map: &MapTransform) -> Mesh {
    let index = &app.canvas.view.index;
    let bounds = index.item_bounds();
    let mut boxes = Mesh::default();
    for item_index in index.draw_order() {
        if let Some(item_bounds) = bounds.get(*item_index) {
            boxes.add_colored_rect(map.box_rect(*item_bounds), BOX_COLOR);
        }
    }
    boxes
}

/// Selected items in the accent colour. One pass over the board, only when something is selected.
fn paint_selection(app: &FrankApp, painter: &egui::Painter, map: &MapTransform) {
    if app.sel.items.is_empty() {
        return;
    }
    let selected: HashSet<Id> = app.sel.items.iter().copied().collect();
    let bounds = app.canvas.view.index.item_bounds();
    let mut boxes = Mesh::default();
    for (item, item_bounds) in app.doc.items.iter().zip(bounds) {
        if selected.contains(&item.id) {
            boxes.add_colored_rect(map.box_rect(*item_bounds), theme::ACCENT);
        }
    }
    painter.add(Shape::mesh(boxes));
}

/// A press or drag on the map centres the camera on the world point under the pointer.
fn navigate(app: &mut FrankApp, response: &egui::Response, map: &MapTransform, extent: Aabb, canvas: Rect) {
    if response.drag_started() {
        app.canvas.view.minimap.drag_extent = Some(extent);
    }
    if response.drag_stopped() {
        app.canvas.view.minimap.drag_extent = None;
    }
    if response.hovered() {
        response.ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let is_pressing = response.is_pointer_button_down_on() || response.clicked();
    if let (true, Some(pointer)) = (is_pressing, response.interact_pointer_pos()) {
        app.canvas.cam.center_on(canvas, map.to_world(pointer));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_keeps_the_board_aspect_and_round_trips_points() {
        let inner = Rect::from_min_size(Pos2::ZERO, vec2(176.0, 112.0));
        let extent = Aabb { min: v2(-1000.0, -500.0), max: v2(1000.0, 500.0) };
        let map = MapTransform::new(inner, extent);
        // 2000 × 1000 world fits 176 wide: 0.088 points per unit, 88 tall, centred vertically.
        assert!((map.scale - 0.088).abs() < 1e-6);
        assert_eq!(map.to_map(v2(-1000.0, -500.0)), pos2(0.0, 12.0));
        let world = map.to_world(map.to_map(v2(250.0, -125.0)));
        assert!((world - v2(250.0, -125.0)).length() < 1e-3, "{world:?}");
    }

    #[test]
    fn tiny_items_stay_visible_on_the_map() {
        let map = MapTransform::new(Rect::from_min_size(Pos2::ZERO, vec2(100.0, 100.0)), Aabb {
            min: v2(0.0, 0.0),
            max: v2(100_000.0, 100_000.0),
        });
        let note = map.box_rect(Aabb { min: v2(10.0, 10.0), max: v2(30.0, 20.0) });
        assert!(note.width() >= MIN_BOX_SIDE && note.height() >= MIN_BOX_SIDE);
    }

    #[test]
    fn the_extent_holds_the_content_and_the_view() {
        let content = Aabb { min: v2(0.0, 0.0), max: v2(100.0, 100.0) };
        let visible = Aabb { min: v2(500.0, 500.0), max: v2(600.0, 600.0) };
        let extent = map_extent(content, visible);
        assert!(extent.min.x < 0.0 && extent.max.x > 600.0 && extent.max.y > 600.0);
    }
}
