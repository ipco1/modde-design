//! The camera (world ⇄ screen), navigation (scroll pans, pinch or Ctrl+scroll zooms, middle-drag pans) and fitting
//! the board in view.

use super::drag::Drag;
use crate::app::FrankApp;
use crate::theme::{to_v2, vec};
use eframe::egui::{self, PointerButton, Pos2, Rect, Vec2, vec2};
use fc_core::{Aabb, V2, v2};

/// Zoom limits of the canvas camera.
const MIN_ZOOM: f32 = 0.05;
const MAX_ZOOM: f32 = 8.0;
/// Zoom limits when fitting the board, before the margin is applied.
const FIT_MIN_ZOOM: f32 = 0.1;
const FIT_MAX_ZOOM: f32 = 2.0;
/// Share of the canvas the fitted board covers, leaving a margin around it.
const FIT_COVERAGE: f32 = 0.88;

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    /// Screen offset of the world origin, relative to the canvas rect's min corner.
    pub offset: Vec2,
    pub zoom: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Camera { offset: vec2(600.0, 400.0), zoom: 1.0 }
    }
}

impl Camera {
    pub fn to_screen(self, rect: Rect, world: V2) -> Pos2 {
        rect.min + self.offset + vec(world) * self.zoom
    }

    pub fn to_world(self, rect: Rect, screen: Pos2) -> V2 {
        to_v2(((screen - rect.min - self.offset) / self.zoom).to_pos2())
    }

    /// Zooms by `factor`, keeping the world point under `screen` in place.
    pub fn zoom_at(&mut self, rect: Rect, screen: Pos2, factor: f32) {
        let world = self.to_world(rect, screen);
        self.zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        self.offset = screen - rect.min - vec(world) * self.zoom;
    }

    pub fn center_on(&mut self, rect: Rect, world: V2) {
        self.offset = rect.size() * 0.5 - vec(world) * self.zoom;
    }
}

pub fn navigate(app: &mut FrankApp, ui: &egui::Ui, response: &egui::Response, rect: Rect) {
    let cam = &mut app.canvas.cam;
    if response.hovered() {
        let (scroll, zoom, hover) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.pointer.hover_pos()));
        if zoom != 1.0 {
            if let Some(pos) = hover {
                cam.zoom_at(rect, pos, zoom);
            }
        } else if scroll != Vec2::ZERO {
            cam.offset += scroll;
        }
    }
    let is_panning = response.dragged_by(PointerButton::Middle) || matches!(app.canvas.drag, Drag::Pan);
    if is_panning {
        cam.offset += response.drag_delta();
    }
}

/// Zooms and centres the camera on every item of the board, or on the origin at 100 % when it is empty.
pub fn fit(app: &mut FrankApp, rect: Rect) {
    let mut bounds: Option<Aabb> = None;
    for item in &app.doc.items {
        let item_bounds = app.doc.transform_at(item, app.time).aabb();
        bounds = Some(match bounds {
            None => item_bounds,
            Some(all) => Aabb { min: all.min.min(item_bounds.min), max: all.max.max(item_bounds.max) },
        });
    }
    let cam = &mut app.canvas.cam;
    match bounds {
        Some(bounds) => {
            let size = (bounds.max - bounds.min).max(v2(1.0, 1.0));
            let zoom = (rect.width() / size.x).min(rect.height() / size.y);
            cam.zoom = zoom.clamp(FIT_MIN_ZOOM, FIT_MAX_ZOOM) * FIT_COVERAGE;
            cam.center_on(rect, (bounds.min + bounds.max) * 0.5);
        }
        None => {
            cam.zoom = 1.0;
            cam.center_on(rect, V2::ZERO);
        }
    }
}
