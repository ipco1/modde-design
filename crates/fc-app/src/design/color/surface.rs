//! The picker's drawn controls (kit G-07): the saturation and brightness square, the hue track and the opacity
//! track. Each is one mesh of a few quads, built while the picker is open, and each edits the `Hsv` it is given.

use crate::theme;
use super::hsv::Hsv;
use eframe::egui::{self, Color32, Mesh, Pos2, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};

/// Height of the square and of the tracks (screen points); the kit's G-07 sizes.
pub(super) const SQUARE_HEIGHT: f32 = 160.0;
const TRACK_HEIGHT: f32 = 10.0;
/// Columns in each half-round end of a track, and the least space between two columns (screen points).
const CAP_STEPS: usize = 6;
const MIN_COLUMN_GAP: f32 = 0.01;
/// Diameter of the knob on the square and on the tracks (the kit's 12 px `Knob` and `Picker`).
const KNOB_DIAMETER: f32 = 12.0;
/// The square is a grid of this many cells a side, so the bilinear blend of its corners stays exact enough.
const SQUARE_CELLS: usize = 8;
/// Hue stops of the hue track: the six corners of the colour wheel, and red again.
const HUE_STOPS: usize = 6;
const KNOB_RING_WIDTH: f32 = 2.0;
const KNOB_SHADOW_WIDTH: f32 = 1.0;
/// Corner radius of the square and the tracks.
const SURFACE_RADIUS: u8 = theme::RADIUS_SM;

/// The saturation (left to right) and brightness (bottom to top) square for the current hue. Returns whether the
/// user changed `hsv`.
pub(super) fn saturation_value(ui: &mut Ui, hsv: &mut Hsv) -> bool {
    let size = vec2(ui.available_width(), SQUARE_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    note_rect(ui, "square", rect);
    let mut is_changed = false;
    if response.is_pointer_button_down_on()
        && let Some(pointer) = response.interact_pointer_pos()
    {
        hsv.saturation = ((pointer.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        hsv.value = (1.0 - (pointer.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
        is_changed = true;
    }
    if ui.is_rect_visible(rect) {
        paint_square(ui, rect, hsv.hue);
        let knob_center = pos2(rect.left() + hsv.saturation * rect.width(), rect.top() + (1.0 - hsv.value) * rect.height());
        paint_knob(ui, knob_center, hsv.opaque());
    }
    is_changed
}

/// The hue track (kit `Hue`, a capsule). Returns whether the user changed `hsv.hue`.
pub(super) fn hue(ui: &mut Ui, hsv: &mut Hsv) -> bool {
    let (rect, response) = track(ui);
    note_rect(ui, "hue", rect);
    let mut is_changed = false;
    if let Some(fraction) = dragged_fraction(&response, rect) {
        hsv.hue = fraction;
        is_changed = true;
    }
    if ui.is_rect_visible(rect) {
        let corners: Vec<f32> = (0..=HUE_STOPS).map(|step| step as f32 / HUE_STOPS as f32).collect();
        let hue_at = |fraction: f32| Hsv { hue: fraction, saturation: 1.0, value: 1.0, alpha: 1.0 }.opaque();
        ui.painter().add(Shape::mesh(capsule_mesh(rect, &corners, hue_at)));
        paint_track_knob(ui, rect, hsv.hue);
    }
    is_changed
}

/// The opacity track, from clear to the colour (kit `Opacity`: a capsule with a hairline). Returns whether the user
/// changed `hsv.alpha`.
pub(super) fn opacity(ui: &mut Ui, hsv: &mut Hsv) -> bool {
    let (rect, response) = track(ui);
    note_rect(ui, "opacity", rect);
    let mut is_changed = false;
    if let Some(fraction) = dragged_fraction(&response, rect) {
        hsv.alpha = fraction;
        is_changed = true;
    }
    if ui.is_rect_visible(rect) {
        let solid = hsv.opaque();
        let [red, green, blue, _] = solid.to_array();
        let alpha_at = |fraction: f32| Color32::from_rgba_unmultiplied(red, green, blue, (fraction * 255.0).round() as u8);
        ui.painter().add(Shape::mesh(capsule_mesh(rect, &[], alpha_at)));
        let outline = Stroke::new(1.0, theme::border());
        ui.painter().rect_stroke(rect, rect.height() / 2.0, outline, egui::StrokeKind::Inside);
        paint_track_knob(ui, rect, hsv.alpha);
    }
    is_changed
}

/// Remembers where a control was drawn, so a test can press on it. Nothing outside tests.
#[cfg(test)]
pub(super) fn note_rect(ui: &Ui, name: &'static str, rect: Rect) {
    ui.data_mut(|data| data.insert_temp(egui::Id::unique(("fc-picker-test-rect", name)), rect));
}

#[cfg(not(test))]
pub(super) fn note_rect(_ui: &Ui, _name: &'static str, _rect: Rect) {}

/// Where the control `name` ("square", "hue") was drawn last.
#[cfg(test)]
pub(super) fn drawn_rect(ctx: &egui::Context, name: &'static str) -> Rect {
    let id = egui::Id::unique(("fc-picker-test-rect", name));
    ctx.data(|data| data.get_temp::<Rect>(id)).expect("the control was drawn")
}

fn track(ui: &mut Ui) -> (Rect, egui::Response) {
    let size = vec2(ui.available_width(), TRACK_HEIGHT);
    ui.allocate_exact_size(size, Sense::click_and_drag())
}

/// Where along the track (0–1) the pointer holds it, while it is down on it. The knob's centre runs from one knob
/// radius inside the left end to one inside the right end, so the knob never leaves the capsule.
fn dragged_fraction(response: &egui::Response, rect: Rect) -> Option<f32> {
    if !response.is_pointer_button_down_on() {
        return None;
    }
    let pointer = response.interact_pointer_pos()?;
    let travel = knob_travel(rect);
    Some(((pointer.x - travel.start) / (travel.end - travel.start)).clamp(0.0, 1.0))
}

/// The x range the centre of a track's knob moves along.
fn knob_travel(rect: Rect) -> std::ops::Range<f32> {
    let inset = KNOB_DIAMETER / 2.0;
    (rect.left() + inset)..(rect.right() - inset)
}

/// A track's knob (kit `Knob`): white with a 1 px `border/strong` edge and a hairline of shadow, at `fraction`.
fn paint_track_knob(ui: &Ui, rect: Rect, fraction: f32) {
    let travel = knob_travel(rect);
    let center = pos2(travel.start + fraction * (travel.end - travel.start), rect.center().y);
    let radius = KNOB_DIAMETER / 2.0;
    let painter = ui.painter();
    let shadow = Stroke::new(KNOB_SHADOW_WIDTH, Color32::from_black_alpha(40));
    painter.circle_stroke(center, radius + KNOB_SHADOW_WIDTH / 2.0, shadow);
    painter.circle_filled(center, radius, Color32::WHITE);
    painter.circle_stroke(center, radius, Stroke::new(1.0, theme::border_strong()));
}

/// A capsule's mesh as the hue track builds it, for the tests.
#[cfg(test)]
pub(super) fn capsule_mesh_for_test(rect: Rect) -> Mesh {
    capsule_mesh(rect, &[], |_| Color32::WHITE)
}

/// A horizontal capsule (a bar with half-round ends, kit radius 999) as one mesh. `color_at` gives the colour at a
/// fraction (0–1) of its length; `breaks` are the fractions where that colour bends, so the straight blend between
/// two columns stays exact. The ends are built from [`CAP_STEPS`] columns each, following the half circle.
fn capsule_mesh(rect: Rect, breaks: &[f32], color_at: impl Fn(f32) -> Color32) -> Mesh {
    let width = rect.width();
    let radius = rect.height() / 2.0;
    let mut offsets: Vec<f32> = Vec::with_capacity(2 * (CAP_STEPS + 1) + breaks.len());
    for step in 0..=CAP_STEPS {
        offsets.push(radius * step as f32 / CAP_STEPS as f32);
        offsets.push(width - radius + radius * step as f32 / CAP_STEPS as f32);
    }
    offsets.extend(breaks.iter().map(|fraction| fraction * width));
    offsets.sort_by(f32::total_cmp);
    offsets.dedup_by(|a, b| (*a - *b).abs() < MIN_COLUMN_GAP);
    let mut mesh = Mesh::default();
    for offset in offsets {
        let reach = if offset < radius {
            radius - offset
        } else if offset > width - radius {
            offset - (width - radius)
        } else {
            0.0
        };
        let half_height = (radius * radius - reach * reach).max(0.0).sqrt();
        let color = color_at((offset / width).clamp(0.0, 1.0));
        let x = rect.left() + offset;
        push_column(&mut mesh, x, rect.center().y - half_height, rect.center().y + half_height, color);
    }
    mesh
}

fn paint_square(ui: &Ui, rect: Rect, hue: f32) {
    let mut mesh = Mesh::default();
    let columns = SQUARE_CELLS + 1;
    for row in 0..columns {
        let value = 1.0 - row as f32 / SQUARE_CELLS as f32;
        for column in 0..columns {
            let saturation = column as f32 / SQUARE_CELLS as f32;
            let at = pos2(rect.left() + saturation * rect.width(), rect.top() + (1.0 - value) * rect.height());
            mesh.colored_vertex(at, Hsv { hue, saturation, value, alpha: 1.0 }.opaque());
        }
    }
    for row in 0..SQUARE_CELLS {
        for column in 0..SQUARE_CELLS {
            let top_left = (row * columns + column) as u32;
            let below = top_left + columns as u32;
            mesh.add_triangle(top_left, top_left + 1, below);
            mesh.add_triangle(top_left + 1, below + 1, below);
        }
    }
    paint_mesh(ui, rect, mesh);
}

/// Two vertices at `x`, from `top` to `bottom`, joined to the previous column when there is one.
fn push_column(mesh: &mut Mesh, x: f32, top: f32, bottom: f32, color: Color32) {
    let first = mesh.vertices.len() as u32;
    mesh.colored_vertex(pos2(x, top), color);
    mesh.colored_vertex(pos2(x, bottom), color);
    if first >= 2 {
        mesh.add_triangle(first - 2, first - 1, first);
        mesh.add_triangle(first - 1, first + 1, first);
    }
}

// ponytail: the mesh is square and only the outline over it is rounded, so its corners poke out by under a pixel;
// round them with a clipped mesh if the kit's radius ever needs to show on the square.
fn paint_mesh(ui: &Ui, rect: Rect, mesh: Mesh) {
    ui.painter().add(Shape::mesh(mesh));
    let outline = Stroke::new(1.0, theme::border());
    ui.painter().rect_stroke(rect, SURFACE_RADIUS, outline, egui::StrokeKind::Inside);
}

/// A round knob with a white ring and a hairline of shadow, filled with the colour it picks.
fn paint_knob(ui: &Ui, center: Pos2, fill: Color32) {
    let radius = KNOB_DIAMETER / 2.0;
    let painter = ui.painter();
    painter.circle_filled(center, radius, fill);
    painter.circle_stroke(center, radius, Stroke::new(KNOB_RING_WIDTH, Color32::WHITE));
    let shadow = Stroke::new(KNOB_SHADOW_WIDTH, Color32::from_black_alpha(80));
    painter.circle_stroke(center, radius + KNOB_RING_WIDTH / 2.0 + KNOB_SHADOW_WIDTH / 2.0, shadow);
}
