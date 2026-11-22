//! Handles of the single selected item: four resize corners, a rotate knob above, and a connect port on the right.
//! Their positions are shared by the overlay that paints them and the drag that grabs them.

use super::camera::Camera;
use super::cards::is_wall_item;
use crate::app::FrankApp;
use crate::theme::ACCENT;
use crate::tool::Tool;
use eframe::egui::{Color32, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2, vec2};
use fc_core::{Item, Transform, V2, v2};

/// Handle radius (screen points).
pub const HANDLE_RADIUS: f32 = 6.0;
/// A press this far outside a handle's radius still grabs it (screen points).
pub const HANDLE_GRAB_SLOP: f32 = 3.0;
/// Distance of the rotate knob above the top edge, and of the connect port right of the right edge (screen points).
const ROTATE_OFFSET: f32 = 26.0;
const PORT_OFFSET: f32 = 18.0;
/// Half-length of the plus drawn in the connect port (screen points).
const PORT_PLUS: f32 = 3.5;

/// Screen positions of an item's handles.
pub struct Handles {
    /// Top-left, top-right, bottom-right, bottom-left.
    pub corners: [Pos2; 4],
    pub rotate: Pos2,
    /// Where the rotate knob's stem meets the item.
    pub rotate_base: Pos2,
    pub port: Pos2,
}

pub fn handles(transform: &Transform, cam: &Camera, rect: Rect) -> Handles {
    let scale = (cam.zoom * transform.scale).max(1e-4);
    let half = transform.size * 0.5;
    let to_screen = |local: V2| cam.to_screen(rect, transform.local_to_world(local));
    Handles {
        corners: transform.corners().map(|corner| cam.to_screen(rect, corner)),
        rotate: to_screen(v2(0.0, -half.y - ROTATE_OFFSET / scale)),
        rotate_base: to_screen(v2(0.0, -half.y)),
        port: to_screen(v2(half.x + PORT_OFFSET / scale, 0.0)),
    }
}

/// Walls and stacked cards stay upright (the wall layout resets rotation).
pub fn is_rotatable(item: &Item) -> bool {
    !is_wall_item(item) && item.parent.is_none()
}

/// Stacked cards take the wall's width, so they have no resize handles.
pub fn is_resizable(item: &Item) -> bool {
    item.parent.is_none()
}

/// Angle of a direction, in radians.
pub fn angle(direction: V2) -> f32 {
    direction.y.atan2(direction.x)
}

/// Paints the handles of the single selected item, while the Select tool is active and nothing is being edited.
pub fn paint(app: &FrankApp, painter: &Painter, rect: Rect) {
    let (Some(id), Tool::Select, None) = (app.sel.single(), app.tool, app.canvas.editing) else { return };
    let Some(item) = app.doc.item(id) else { return };
    let transform = app.doc.transform_at(item, app.time);
    let handles = handles(&transform, &app.canvas.cam, rect);
    if is_rotatable(item) {
        painter.line_segment([handles.rotate_base, handles.rotate], Stroke::new(1.0, ACCENT));
        painter.circle(handles.rotate, HANDLE_RADIUS, Color32::WHITE, Stroke::new(1.5, ACCENT));
    }
    if is_resizable(item) {
        for corner in handles.corners {
            let square = Rect::from_center_size(corner, Vec2::splat(HANDLE_RADIUS * 1.6));
            painter.rect(square, 2.0, Color32::WHITE, Stroke::new(1.5, ACCENT), StrokeKind::Middle);
        }
    }
    // Connect port: blue disc with a white plus.
    let port = handles.port;
    let white = Stroke::new(1.5, Color32::WHITE);
    painter.circle(port, HANDLE_RADIUS + 1.0, ACCENT, white);
    painter.line_segment([port - vec2(PORT_PLUS, 0.0), port + vec2(PORT_PLUS, 0.0)], white);
    painter.line_segment([port - vec2(0.0, PORT_PLUS), port + vec2(0.0, PORT_PLUS)], white);
}
