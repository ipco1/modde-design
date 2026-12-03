//! What Design draws over a design space's canvas, after the cards and the selection (UI only: nothing here
//! changes the board):
//!
//! - the **auto layout** of the selected frame, or of the frame around the selected item (kit G-04): its padding
//!   and the gaps between its children as tinted bands with their values, and how it sizes ("Hug × Fixed");
//! - **measurements** while Alt is held (kit G-12): from the selected item to the item under the pointer, or to the
//!   edges of the frame it is inside, as lines with their distance;
//! - the **pixel grid** at high zoom (A6.1), one line per world unit.
//!
//! Everything is computed from the selection and the item under the pointer: a few items per frame, never the board.

use super::pick::{self, Depth};
use crate::app::FrankApp;
use crate::shortcuts::{Binding, Group, Keys, Scope, command, command_shift};
use crate::theme;
use eframe::egui::{self, Align2, Color32, Key, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, epaint, pos2, vec2};
use fc_core::auto_layout::{AutoLayout, Direction, FrameSizing};
use fc_core::remote::PrefsSet;
use fc_core::{Aabb, Id, Item, ItemKind, V2, v2};

pub const BINDINGS: &[Binding] = &[
    Binding {
        id: "design.pixel_grid",
        name: "Toggle the pixel grid",
        group: Group::Design,
        keys: Keys::Consume(&[command(Key::Quote)]),
        scope: Scope::DesignCanvas,
        run: toggle_pixel_grid,
    },
    Binding {
        id: "design.outlines",
        name: "Toggle outlines",
        group: Group::Design,
        // Figma's key. Ctrl+Y stays Redo on every board.
        keys: Keys::Consume(&[command_shift(Key::O)]),
        scope: Scope::DesignCanvas,
        run: toggle_outlines,
    },
];

pub(crate) fn toggle_pixel_grid(app: &mut FrankApp) {
    let shows_pixel_grid = !crate::prefs::get().shows_pixel_grid;
    crate::settings::apply(app, &PrefsSet { shows_pixel_grid: Some(shows_pixel_grid), ..Default::default() });
}

pub(crate) fn toggle_outlines(app: &mut FrankApp) {
    let shows_design_outlines = !crate::prefs::get().shows_design_outlines;
    crate::settings::apply(app, &PrefsSet { shows_design_outlines: Some(shows_design_outlines), ..Default::default() });
}

/// The zoom from which the pixel grid shows (world units are pixels in Design).
const PIXEL_GRID_ZOOM: f32 = 6.0;
/// Opacity of the pixel grid's lines.
const PIXEL_GRID_ALPHA: f32 = 0.08;
/// Opacity of the padding and gap bands.
// ponytail: the kit draws padding and gap bands and measurements in its red (G-04, G-12); `danger` is that red.
const BAND_ALPHA: f32 = 0.16;
/// Height of a value label (screen points) and its text inset.
const LABEL_HEIGHT: f32 = 16.0;
const LABEL_PADDING_X: f32 = 4.0;
const LABEL_GAP: f32 = 4.0;
/// Width of a measurement line (screen points).
const MEASURE_WIDTH: f32 = 1.0;

/// Paints Design's overlays when the open board is a design space.
pub fn paint(app: &mut FrankApp, ui: &egui::Ui, painter: &Painter, rect: Rect) {
    if !super::is_design_board(app) {
        return;
    }
    paint_pixel_grid(app, painter, rect);
    let painter = painter.with_clip_rect(rect);
    paint_auto_layout(app, &painter, rect);
    if ui.input(|input| input.modifiers.alt) {
        paint_measurements(app, ui, &painter, rect);
    }
}

fn to_screen(app: &FrankApp, rect: Rect, bounds: Aabb) -> Rect {
    let cam = app.canvas.cam;
    Rect::from_min_max(cam.to_screen(rect, bounds.min), cam.to_screen(rect, bounds.max))
}

fn paint_pixel_grid(app: &FrankApp, painter: &Painter, rect: Rect) {
    let cam = app.canvas.cam;
    if app.canvas.view.hides_pixel_grid || cam.zoom < PIXEL_GRID_ZOOM {
        return;
    }
    let top_left = cam.to_world(rect, rect.min);
    let bottom_right = cam.to_world(rect, rect.max);
    let stroke = Stroke::new(1.0, theme::text_primary().gamma_multiply(PIXEL_GRID_ALPHA));
    let mut x = top_left.x.floor();
    while x <= bottom_right.x {
        let screen_x = cam.to_screen(rect, v2(x, 0.0)).x;
        painter.vline(screen_x, rect.y_range(), stroke);
        x += 1.0;
    }
    let mut y = top_left.y.floor();
    while y <= bottom_right.y {
        let screen_y = cam.to_screen(rect, v2(0.0, y)).y;
        painter.hline(rect.x_range(), screen_y, stroke);
        y += 1.0;
    }
}

pub(crate) fn paint_outline(painter: &Painter, item: &Item, geo: &crate::canvas::paint::Geo) {
    if matches!(item.kind, ItemKind::Group(_)) {
        return;
    }
    let stroke = Stroke::new(1.0, theme::text_secondary());
    if let Some((points, is_closed)) = fc_core::vector::shape_points(item) {
        let screen = Item::path_outline(&points, is_closed)
            .into_iter()
            .map(|point| geo.at(vec2(point.x, point.y) + geo.size * 0.5))
            .collect();
        let outline = if is_closed { Shape::closed_line(screen, stroke) } else { Shape::line(screen, stroke) };
        painter.add(outline);
    } else {
        // ponytail: for text, icons and media draw the layer box, not glyphs or image contents.
        let outline = epaint::RectShape::stroke(geo.full(), 0.0, stroke, StrokeKind::Middle);
        painter.add(outline.with_angle(geo.rotation));
    }
}

/// The frame whose auto layout to show: the selected frame, or the frame the selected item is in.
fn shown_auto_layout(app: &mut FrankApp) -> Option<(Id, AutoLayout)> {
    let selected = app.sel.single()?;
    let layout_of = |id: Id, app: &FrankApp| match &app.doc.item(id)?.kind {
        ItemKind::Frame(frame) => frame.layout.clone().map(|layout| (id, layout)),
        _ => None,
    };
    if let Some(found) = layout_of(selected, app) {
        return Some(found);
    }
    let frames = app.design_ui.frames.refresh(&app.doc, app.current, app.doc_revision);
    let parent = frames.parent(selected)?;
    layout_of(parent, app)
}

fn paint_auto_layout(app: &mut FrankApp, painter: &Painter, rect: Rect) {
    let Some((frame_id, layout)) = shown_auto_layout(app) else { return };
    let Some(frame) = app.doc.item(frame_id) else { return };
    let frame_box = frame.transform.aabb();
    let screen = to_screen(app, rect, frame_box);
    let band = theme::danger().gamma_multiply(BAND_ALPHA);
    let zoom = app.canvas.cam.zoom;
    let padding = layout.padding;
    let bands = [
        Rect::from_min_max(screen.min, pos2(screen.max.x, screen.min.y + padding.top * zoom)),
        Rect::from_min_max(pos2(screen.min.x, screen.max.y - padding.bottom * zoom), screen.max),
        Rect::from_min_max(screen.min, pos2(screen.min.x + padding.left * zoom, screen.max.y)),
        Rect::from_min_max(pos2(screen.max.x - padding.right * zoom, screen.min.y), screen.max),
    ];
    for strip in bands {
        painter.rect_filled(strip, 0.0, band);
    }
    let frames = app.design_ui.frames.refresh(&app.doc, app.current, app.doc_revision);
    let children: Vec<Aabb> = app
        .doc
        .items
        .iter()
        .filter(|item| frames.parent(item.id) == Some(frame_id))
        .map(|item| item.transform.aabb())
        .collect();
    let is_horizontal = layout.direction != Direction::Vertical;
    for pair in children.windows(2) {
        let gap = gap_band(pair[0], pair[1], frame_box, &layout, is_horizontal);
        if let Some(gap) = gap {
            painter.rect_filled(to_screen(app, rect, gap), 0.0, band);
        }
    }
    let padding_text = format!("padding {}", number(padding.top.max(padding.left)));
    value_label(painter, pos2(screen.max.x + LABEL_GAP, screen.min.y), &padding_text, Align2::LEFT_TOP);
    let gap_text = format!("gap {}", number(layout.gap));
    let below_padding = pos2(screen.max.x + LABEL_GAP, screen.min.y + LABEL_HEIGHT + LABEL_GAP);
    value_label(painter, below_padding, &gap_text, Align2::LEFT_TOP);
    let sizing = format!("{} × {}", sizing_name(layout.width), sizing_name(layout.height));
    let below = pos2(screen.center().x, screen.max.y + LABEL_GAP);
    accent_label(painter, below, &sizing);
}

/// The band between two neighbours along the flow, across the frame's inner box. `None` when they overlap or
/// sit on different wrapped rows.
fn gap_band(first: Aabb, second: Aabb, frame: Aabb, layout: &AutoLayout, is_horizontal: bool) -> Option<Aabb> {
    let inner_min = v2(frame.min.x + layout.padding.left, frame.min.y + layout.padding.top);
    let inner_max = v2(frame.max.x - layout.padding.right, frame.max.y - layout.padding.bottom);
    if is_horizontal {
        if second.min.x <= first.max.x {
            return None;
        }
        let top = first.min.y.min(second.min.y).max(inner_min.y);
        let bottom = first.max.y.max(second.max.y).min(inner_max.y);
        return Some(Aabb { min: v2(first.max.x, top), max: v2(second.min.x, bottom) });
    }
    if second.min.y <= first.max.y {
        return None;
    }
    Some(Aabb { min: v2(inner_min.x, first.max.y), max: v2(inner_max.x, second.min.y) })
}

fn sizing_name(sizing: FrameSizing) -> &'static str {
    match sizing {
        FrameSizing::Fixed => "Fixed",
        FrameSizing::Hug => "Hug",
    }
}

/// A world length as the panel writes it: whole numbers without decimals.
fn number(value: f32) -> String {
    if value.fract() == 0.0 { format!("{value:.0}") } else { format!("{value:.1}") }
}

/// A small filled label in the measurement red, anchored at `pos`.
fn value_label(painter: &Painter, pos: Pos2, text: &str, anchor: Align2) {
    filled_label(painter, pos, text, anchor, theme::danger());
}

/// The size label under a selection, in the accent (kit `325 × 188`).
fn accent_label(painter: &Painter, top_center: Pos2, text: &str) {
    filled_label(painter, top_center, text, Align2::CENTER_TOP, theme::accent());
}

fn filled_label(painter: &Painter, pos: Pos2, text: &str, anchor: Align2, fill: Color32) {
    let font = theme::medium(theme::UI_XS);
    let galley = painter.layout_no_wrap(text.to_owned(), font, theme::text_on_accent());
    let size = vec2(galley.size().x + LABEL_PADDING_X * 2.0, LABEL_HEIGHT);
    let label = anchor.anchor_size(pos, size);
    painter.rect_filled(label, 3.0, fill);
    let text_pos = pos2(label.min.x + LABEL_PADDING_X, label.center().y - galley.size().y * 0.5);
    painter.galley(text_pos, galley, theme::text_on_accent());
}

/// Alt held: distances from the selected item to the hovered one, or to the edges of the frame that holds it.
fn paint_measurements(app: &mut FrankApp, ui: &egui::Ui, painter: &Painter, rect: Rect) {
    let Some(selected) = app.sel.single() else { return };
    let Some(item) = app.doc.item(selected) else { return };
    let from = item.transform.aabb();
    let Some(pointer) = ui.input(|input| input.pointer.hover_pos()).filter(|pointer| rect.contains(*pointer)) else {
        return;
    };
    let point = app.canvas.cam.to_world(rect, pointer);
    // The layer the hover outline shows (what a click would pick), as Figma measures to it.
    let depth = if ui.input(|input| input.modifiers.command) { Depth::Deepest } else { Depth::Context };
    let hit = crate::canvas::hit::hit_at(app, point);
    let picked = hit.and_then(|hit| pick::target(&app.design_ui.tree, &app.doc, hit, &app.sel.items, depth));
    let hovered = picked.filter(|id| *id != selected);
    let frames = app.design_ui.frames.refresh(&app.doc, app.current, app.doc_revision);
    let target = hovered.or_else(|| frames.parent(selected));
    let Some(target) = target.and_then(|id| app.doc.item(id)) else { return };
    let to = target.transform.aabb();
    let is_inside =
        to.min.x <= from.min.x && to.min.y <= from.min.y && to.max.x >= from.max.x && to.max.y >= from.max.y;
    let segments = if is_inside { inner_distances(from, to) } else { outer_distances(from, to) };
    let stroke = Stroke::new(MEASURE_WIDTH, theme::danger());
    painter.rect_stroke(to_screen(app, rect, to), 0.0, stroke, egui::StrokeKind::Middle);
    for (start, end) in segments {
        let length = (end - start).length();
        if length < 0.5 {
            continue;
        }
        let cam = app.canvas.cam;
        let (screen_start, screen_end) = (cam.to_screen(rect, start), cam.to_screen(rect, end));
        painter.line_segment([screen_start, screen_end], stroke);
        let middle = screen_start + (screen_end - screen_start) * 0.5;
        value_label(painter, middle, &number(length.round()), Align2::CENTER_CENTER);
    }
}

/// From each edge of `from` to the same edge of `to` around it.
fn inner_distances(from: Aabb, to: Aabb) -> Vec<(V2, V2)> {
    let middle = (from.min + from.max) * 0.5;
    vec![
        (v2(from.min.x, middle.y), v2(to.min.x, middle.y)),
        (v2(from.max.x, middle.y), v2(to.max.x, middle.y)),
        (v2(middle.x, from.min.y), v2(middle.x, to.min.y)),
        (v2(middle.x, from.max.y), v2(middle.x, to.max.y)),
    ]
}

/// The horizontal and vertical gaps between two boxes side by side.
fn outer_distances(from: Aabb, to: Aabb) -> Vec<(V2, V2)> {
    let mut segments = Vec::new();
    let middle = (from.min + from.max) * 0.5;
    if to.min.x > from.max.x {
        segments.push((v2(from.max.x, middle.y), v2(to.min.x, middle.y)));
    } else if to.max.x < from.min.x {
        segments.push((v2(from.min.x, middle.y), v2(to.max.x, middle.y)));
    }
    if to.min.y > from.max.y {
        segments.push((v2(middle.x, from.max.y), v2(middle.x, to.min.y)));
    } else if to.max.y < from.min.y {
        segments.push((v2(middle.x, from.min.y), v2(middle.x, to.max.y)));
    }
    segments
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(min: (f32, f32), max: (f32, f32)) -> Aabb {
        Aabb { min: v2(min.0, min.1), max: v2(max.0, max.1) }
    }

    #[test]
    fn a_box_inside_another_measures_to_each_of_its_edges() {
        let distances = inner_distances(bounds((10.0, 10.0), (20.0, 20.0)), bounds((0.0, 0.0), (100.0, 50.0)));
        let lengths: Vec<f32> = distances.iter().map(|(start, end)| (*end - *start).length()).collect();
        assert_eq!(lengths, vec![10.0, 80.0, 10.0, 30.0]);
    }

    #[test]
    fn boxes_side_by_side_measure_the_gap_between_them() {
        let distances = outer_distances(bounds((0.0, 0.0), (10.0, 10.0)), bounds((30.0, 0.0), (40.0, 10.0)));
        assert_eq!(distances, vec![(v2(10.0, 5.0), v2(30.0, 5.0))]);
    }
}
