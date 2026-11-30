//! The handles of one selected layer in a design space, after Figma: four corner squares and four edges that
//! resize (eight handles; the edges are grabbed anywhere along them), rotation just outside each corner, the
//! cursor that says which, and the size label under the selection ("325 × 188", kit G-03). No rotate knob and no
//! connect port, which are the mood board's.
//!
//! The drag itself is the canvas's (`canvas/drag.rs`): Shift keeps the ratio, Alt resizes from the centre.

use super::is_design_board;
use crate::app::FrankApp;
use crate::canvas::Camera;
use crate::canvas::handles::{HANDLE_GRAB_SLOP, HANDLE_RADIUS, is_resizable, is_rotatable, paint_corner};
use crate::theme;
use crate::tool::Tool;
use eframe::egui::{CursorIcon, Painter, Pos2, Rect, Vec2, pos2};
use fc_core::{Id, Transform, V2, v2};

/// How far either side of an edge a press grabs it (screen points).
const EDGE_GRAB: f32 = 4.0;
/// How far outside a corner the press rotates instead of resizing (screen points).
const ROTATE_ZONE: f32 = 20.0;
/// The size label under the selection: gap below it, height and text inset (screen points).
const SIZE_LABEL_GAP: f32 = 6.0;
const SIZE_LABEL_HEIGHT: f32 = 18.0;
const SIZE_LABEL_PADDING: f32 = 4.0;

/// What a press near the selected layer grabs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grab {
    /// Resize from a corner or an edge: per axis -1 is the left or top side, 1 the right or bottom, 0 an axis
    /// the drag leaves alone.
    Resize(V2),
    Rotate,
}

/// The handle of the single selected layer under the screen point `screen`, with the Select tool.
pub fn grab_at(app: &FrankApp, screen: Pos2, rect: Rect) -> Option<(Id, Grab)> {
    if !shows_handles(app) {
        return None;
    }
    let id = app.sel.single()?;
    let item = app.doc.item(id)?;
    let transform = app.doc.transform_at(item, app.time);
    let grab = grab(&transform, &app.canvas.cam, rect, screen, is_resizable(item), is_rotatable(item))?;
    Some((id, grab))
}

/// The cursor over a handle, turned with the layer's rotation.
pub fn cursor(app: &FrankApp, id: Id, grab: Grab) -> CursorIcon {
    let Grab::Resize(sign) = grab else { return CursorIcon::Crosshair };
    let rotation = app.doc.item(id).map_or(0.0, |item| item.transform.rotation);
    let direction = sign.rotate(rotation);
    // The direction's angle folded to 0..180°, in four 45° sectors around the four resize cursors.
    let degrees = direction.y.atan2(direction.x).to_degrees().rem_euclid(180.0);
    let sector = ((degrees + 22.5) / 45.0).floor() as i32 % 4;
    match sector {
        0 => CursorIcon::ResizeHorizontal,
        1 => CursorIcon::ResizeNwSe,
        2 => CursorIcon::ResizeVertical,
        _ => CursorIcon::ResizeNeSw,
    }
}

/// Paints the corner squares and the size label of the single selected layer. Returns whether it did (the
/// canvas's own handles are then skipped).
pub fn paint(app: &FrankApp, painter: &Painter, rect: Rect) -> bool {
    if !shows_handles(app) {
        return false;
    }
    let Some(item) = app.sel.single().and_then(|id| app.doc.item(id)) else { return false };
    let transform = app.doc.transform_at(item, app.time);
    let cam = app.canvas.cam;
    let corners = transform.corners().map(|corner| cam.to_screen(rect, corner));
    if is_resizable(item) {
        for corner in corners {
            paint_corner(painter, corner);
        }
    }
    paint_size_label(painter, &corners, transform.size * transform.scale);
    true
}

/// Whether one layer's design handles show: a design space, the Select tool, nothing edited.
fn shows_handles(app: &FrankApp) -> bool {
    is_design_board(app) && app.tool == Tool::Select && app.canvas.editing.is_none() && app.sel.items.len() == 1
}

/// What a press at `screen` grabs on a layer placed by `transform`. Measured in the layer's own axes, in screen
/// points, so a rotated layer's edges are found along its sides. On a small layer the grab reaches less far inside
/// it, so a press in its middle still moves it.
fn grab(
    transform: &Transform,
    cam: &Camera,
    rect: Rect,
    screen: Pos2,
    can_resize: bool,
    can_rotate: bool,
) -> Option<Grab> {
    let scale = cam.zoom * transform.scale;
    let local = transform.world_to_local(cam.to_world(rect, screen)) * scale;
    let half = transform.size * 0.5 * scale;
    // How far outside each pair of edges the press is (negative inside).
    let outside_x = local.x.abs() - half.x;
    let outside_y = local.y.abs() - half.y;
    let inner_x = EDGE_GRAB.min(half.x * 0.25);
    let inner_y = EDGE_GRAB.min(half.y * 0.25);
    let corner_reach = HANDLE_RADIUS + HANDLE_GRAB_SLOP;
    let sign = v2(local.x.signum(), local.y.signum());
    let is_near_x = |reach: f32| (-inner_x..=reach).contains(&outside_x);
    let is_near_y = |reach: f32| (-inner_y..=reach).contains(&outside_y);
    if can_resize {
        if is_near_x(corner_reach) && is_near_y(corner_reach) {
            return Some(Grab::Resize(sign));
        }
        if is_near_x(EDGE_GRAB) && outside_y < -inner_y {
            return Some(Grab::Resize(v2(sign.x, 0.0)));
        }
        if is_near_y(EDGE_GRAB) && outside_x < -inner_x {
            return Some(Grab::Resize(v2(0.0, sign.y)));
        }
    }
    let is_past_corner = outside_x > -inner_x && outside_y > -inner_y && (outside_x > 0.0 || outside_y > 0.0);
    let corner_distance = v2(outside_x.max(0.0), outside_y.max(0.0)).length();
    if can_rotate && is_past_corner && corner_distance <= ROTATE_ZONE {
        return Some(Grab::Rotate);
    }
    None
}

/// "W × H" on an accent tag centred under the layer's box on screen.
fn paint_size_label(painter: &Painter, corners: &[Pos2; 4], size: V2) {
    let left = corners.iter().map(|corner| corner.x).fold(f32::INFINITY, f32::min);
    let right = corners.iter().map(|corner| corner.x).fold(f32::NEG_INFINITY, f32::max);
    let bottom = corners.iter().map(|corner| corner.y).fold(f32::NEG_INFINITY, f32::max);
    // ponytail: one short string per frame while one layer is selected, as the count tag does; cache it if that
    // ever shows in a profile.
    let text = format!("{} × {}", number(size.x), number(size.y));
    let galley = painter.layout_no_wrap(text, theme::semibold(theme::UI_XS), theme::text_on_accent());
    let label_size = Vec2::new(galley.size().x + SIZE_LABEL_PADDING * 2.0, SIZE_LABEL_HEIGHT);
    let center = pos2((left + right) * 0.5, bottom + SIZE_LABEL_GAP + SIZE_LABEL_HEIGHT * 0.5);
    let label = Rect::from_center_size(center, label_size);
    // The accent, not the selection blue: white text on #0D99FF is under 4.5:1.
    painter.rect_filled(label, theme::RADIUS_SM, theme::accent());
    painter.galley(label.center() - galley.size() * 0.5, galley, theme::text_on_accent());
}

/// A size as Figma shows it: whole numbers without decimals, others with one.
pub(crate) fn number(value: f32) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    if rounded.fract() == 0.0 { format!("{rounded:.0}") } else { format!("{rounded:.1}") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

    fn layer() -> Transform {
        Transform { pos: v2(0.0, 0.0), size: v2(200.0, 100.0), rotation: 0.0, scale: 1.0, opacity: 1.0 }
    }

    fn grab_at_world(world: V2) -> Option<Grab> {
        let cam = Camera { offset: vec2(400.0, 300.0), zoom: 1.0 };
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
        let screen = cam.to_screen(rect, world);
        grab(&layer(), &cam, rect, screen, true, true)
    }

    #[test]
    fn corners_and_edges_resize_and_just_outside_a_corner_rotates() {
        assert_eq!(grab_at_world(v2(100.0, 50.0)), Some(Grab::Resize(v2(1.0, 1.0))));
        assert_eq!(grab_at_world(v2(-101.0, 0.0)), Some(Grab::Resize(v2(-1.0, 0.0))));
        assert_eq!(grab_at_world(v2(20.0, -52.0)), Some(Grab::Resize(v2(0.0, -1.0))));
        assert_eq!(grab_at_world(v2(112.0, 62.0)), Some(Grab::Rotate));
        assert_eq!(grab_at_world(v2(0.0, 0.0)), None, "the middle moves the layer");
        assert_eq!(grab_at_world(v2(160.0, 0.0)), None, "far from the edge");
    }

    #[test]
    fn sizes_show_whole_numbers_without_decimals() {
        assert_eq!(number(325.0), "325");
        assert_eq!(number(187.96), "188");
        assert_eq!(number(12.25), "12.3");
    }
}

/// The handle of the multi-selection's box (`bounds`) under `screen` in a design space: its corners and edges
/// resize it freely, just outside a corner rotates it, as for one layer.
pub fn group_grab_at(app: &FrankApp, bounds: fc_core::Aabb, screen: Pos2, rect: Rect) -> Option<Grab> {
    if !is_design_board(app) || app.tool != Tool::Select || app.canvas.editing.is_some() {
        return None;
    }
    let size = bounds.max - bounds.min;
    let transform = Transform::new((bounds.min + bounds.max) * 0.5, size);
    grab(&transform, &app.canvas.cam, rect, screen, true, true)
}
