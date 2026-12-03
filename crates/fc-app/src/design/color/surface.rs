//! The picker's drawn controls (kit G-07): the saturation and brightness square, the hue track and the opacity
//! track. Each is one mesh of a few quads, built while the picker is open, and each edits the `Hsv` it is given.

use crate::theme;
use super::hsv::Hsv;
use eframe::egui::{self, Color32, Mesh, Pos2, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};

/// Height of the square and of the tracks (screen points); the kit's G-07 sizes.
pub(super) const SQUARE_HEIGHT: f32 = 160.0;
const TRACK_HEIGHT: f32 = 10.0;
/// Diameter of the knob on the square and on the tracks.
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

/// The hue track. Returns whether the user changed `hsv.hue`.
pub(super) fn hue(ui: &mut Ui, hsv: &mut Hsv) -> bool {
    let (rect, response) = track(ui);
    note_rect(ui, "hue", rect);
    let mut is_changed = false;
    if let Some(fraction) = dragged_fraction(&response, rect) {
        hsv.hue = fraction;
        is_changed = true;
    }
    if ui.is_rect_visible(rect) {
        let mut mesh = Mesh::default();
        for step in 0..=HUE_STOPS {
            let fraction = step as f32 / HUE_STOPS as f32;
            let color = Hsv { hue: fraction, saturation: 1.0, value: 1.0, alpha: 1.0 }.opaque();
            let x = rect.left() + fraction * rect.width();
            push_column(&mut mesh, x, rect, color, color);
        }
        paint_mesh(ui, rect, mesh);
        let knob_color = Hsv { hue: hsv.hue, saturation: 1.0, value: 1.0, alpha: 1.0 }.opaque();
        paint_knob(ui, pos2(rect.left() + hsv.hue * rect.width(), rect.center().y), knob_color);
    }
    is_changed
}

/// The opacity track, from clear to the colour. Returns whether the user changed `hsv.alpha`.
pub(super) fn opacity(ui: &mut Ui, hsv: &mut Hsv) -> bool {
    let (rect, response) = track(ui);
    let mut is_changed = false;
    if let Some(fraction) = dragged_fraction(&response, rect) {
        hsv.alpha = fraction;
        is_changed = true;
    }
    if ui.is_rect_visible(rect) {
        crate::widgets::paint_checkerboard(ui.painter(), rect);
        let solid = hsv.opaque();
        let [red, green, blue, _] = solid.to_array();
        let clear = Color32::from_rgba_unmultiplied(red, green, blue, 0);
        let mut mesh = Mesh::default();
        push_column(&mut mesh, rect.left(), rect, clear, clear);
        push_column(&mut mesh, rect.right(), rect, solid, solid);
        paint_mesh(ui, rect, mesh);
        paint_knob(ui, pos2(rect.left() + hsv.alpha * rect.width(), rect.center().y), hsv.color32());
    }
    is_changed
}

/// Remembers where a control was drawn, so a test can press on it. Nothing outside tests.
#[cfg(test)]
fn note_rect(ui: &Ui, name: &'static str, rect: Rect) {
    ui.data_mut(|data| data.insert_temp(egui::Id::unique(("fc-picker-test-rect", name)), rect));
}

#[cfg(not(test))]
fn note_rect(_ui: &Ui, _name: &'static str, _rect: Rect) {}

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

/// Where along `rect` (0–1) the pointer holds the track, while it is down on it.
fn dragged_fraction(response: &egui::Response, rect: Rect) -> Option<f32> {
    if !response.is_pointer_button_down_on() {
        return None;
    }
    let pointer = response.interact_pointer_pos()?;
    Some(((pointer.x - rect.left()) / rect.width()).clamp(0.0, 1.0))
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

/// Two vertices at `x`, top and bottom, joined to the previous column when there is one.
fn push_column(mesh: &mut Mesh, x: f32, rect: Rect, top: Color32, bottom: Color32) {
    let first = mesh.vertices.len() as u32;
    mesh.colored_vertex(pos2(x, rect.top()), top);
    mesh.colored_vertex(pos2(x, rect.bottom()), bottom);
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
