//! The minimap (DR3.4, kit `CanvasZoom`): the whole board as item boxes only, with the visible area outlined, in a
//! card above the zoom pill in the canvas's bottom-right corner (`toolbar::layout` places both). Clicking or
//! dragging on it moves the camera there. It steps aside in draw mode (kit D-08), with the zoom pill.
//!
//! The boxes come from the board index, so drawing the map costs one rectangle per item and no item content. The
//! map covers the board's content plus the visible area; while a drag on the map runs, that extent stays frozen
//! so the map doesn't shift under the pointer.

use super::camera::visible_world;
use super::index::{expand, union};
use crate::app::FrankApp;
use crate::theme::{self, ThemeMode};
use crate::tool::Tool;
use eframe::egui::{self, Color32, Mesh, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2, vec2};
use fc_core::{Aabb, Id, Item, Rgba, V2, WALL_DEFAULT_FILL, v2};
use std::collections::HashSet;
use std::sync::Arc;

/// Inner padding between the map's frame and the board drawn in it.
const PADDING: f32 = 8.0;
/// Strength of the accent tint inside the visible-area outline.
const VIEW_FILL_ALPHA: f32 = 0.08;
/// The card's corners, as the floating islands' (`radius/xl`).
const CORNER_RADIUS: u8 = theme::RADIUS_XL;
/// The map hides on a canvas smaller than this, where it would cover the work.
const MIN_CANVAS: Vec2 = vec2(640.0, 480.0);
/// Item boxes never shrink below this on the map (points), so a lone note stays visible.
const MIN_BOX_SIDE: f32 = 1.5;
/// Share of the extent added around the board, so edge items don't touch the frame.
const EXTENT_MARGIN: f32 = 0.05;
/// A card's box on the map: its own colour when the user gave it one (a butter note, a green wall), as the pen's
/// minimap; a quiet grey for white cards, pictures and the default wall (not text, so the contrast rule doesn't
/// apply). The grey is a step darker than the map in light and only a step lighter in dark, so it doesn't outshine
/// the coloured cards there.
fn box_color(item: &Item) -> Color32 {
    let fill = item.style.fill;
    let is_plain = fill.0[3] == 0 || fill == PLAIN_CARD_FILL || fill == WALL_DEFAULT_FILL;
    if !is_plain {
        return theme::color(theme::content_surface(fill), 1.0);
    }
    match theme::mode() {
        ThemeMode::Light => theme::border_strong(),
        ThemeMode::Dark => theme::border(),
    }
}

/// The fill of a card nobody coloured (`ItemKind::default_style`): white.
const PLAIN_CARD_FILL: Rgba = Rgba::rgb(255, 255, 255);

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
    /// The boxes take the theme's colours.
    mode: ThemeMode,
    frame: Rect,
    extent_min: V2,
    extent_max: V2,
}

/// Paints the minimap and moves the camera when it is clicked or dragged.
pub fn show(app: &mut FrankApp, ui: &egui::Ui, canvas: Rect) {
    let Some(content) = app.canvas.view.index.content_bounds() else { return };
    let is_room = canvas.width() >= MIN_CANVAS.x && canvas.height() >= MIN_CANVAS.y;
    // A design space has rulers and the layers panel instead, as Figma.
    let is_design = crate::design::is_design_board(app);
    if !app.canvas.view.prefs.is_minimap_shown || !is_room || app.tool == Tool::Draw || is_design {
        return;
    }
    let is_compact = theme::is_compact(ui.ctx());
    // In a compact window the properties sheet covers the map's corner (E-05); the map waits until it closes.
    if is_compact && app.show_inspector {
        return;
    }
    let frame = map_rect(canvas, is_compact);
    let response = ui.interact(frame, ui.scope_id().with("fc-minimap"), Sense::click_and_drag());
    let visible = visible_world(&app.canvas.cam, canvas);
    let extent = match app.canvas.view.minimap.drag_extent {
        Some(frozen) if response.dragged() => frozen,
        _ => map_extent(content, visible),
    };
    let map = MapTransform::new(frame.shrink(PADDING), extent);
    let key = BoxesKey {
        index_generation: app.canvas.view.index.generation(),
        mode: theme::mode(),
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

/// The map's frame on screen: above the zoom pill, right-aligned with it (it moves up with the pill on a narrow
/// canvas). `is_compact_window` as `theme::is_compact` says (E-05).
pub(super) fn map_rect(canvas: Rect, is_compact_window: bool) -> Rect {
    // The Design bar is narrower than Draft's, so Draft's layout keeps the map clear of both.
    crate::toolbar::layout(canvas, is_compact_window, false).minimap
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
    painter.add(theme::shadow_md().as_shape(frame, CORNER_RADIUS));
    let painter = painter.with_clip_rect(frame);
    painter.rect(frame, CORNER_RADIUS, theme::bg_panel(), Stroke::new(1.0, theme::border()), StrokeKind::Inside);
    painter.add(Shape::Mesh(app.canvas.view.minimap.boxes.clone()));
    paint_selection(app, &painter, map);
    let view = Rect::from_min_max(map.to_map(visible.min), map.to_map(visible.max)).intersect(frame);
    let view_fill = theme::accent().gamma_multiply(VIEW_FILL_ALPHA);
    painter.rect(view, theme::RADIUS_XS, view_fill, Stroke::new(1.5, theme::accent()), StrokeKind::Inside);
}

/// One grey box per item, back to front.
fn item_boxes(app: &FrankApp, map: &MapTransform) -> Mesh {
    let index = &app.canvas.view.index;
    let bounds = index.item_bounds();
    let mut boxes = Mesh::default();
    for item_index in index.draw_order() {
        if let (Some(item_bounds), Some(item)) = (bounds.get(*item_index), app.doc.items.get(*item_index)) {
            boxes.add_colored_rect(map.box_rect(*item_bounds), box_color(item));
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
            boxes.add_colored_rect(map.box_rect(*item_bounds), theme::accent());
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
        assert_eq!(map.to_map(v2(-1000.0, -500.0)), egui::pos2(0.0, 12.0));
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
