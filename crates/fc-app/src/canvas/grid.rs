//! What is behind the items: the board background (DR2.6.1: the theme's grey, a colour or an image) and the dot
//! grid (DR3.5.1, when the board's settings show it).
//!
//! The grid is one mesh of small squares, rebuilt only when the camera, the canvas or the grid changes. Zoomed out,
//! the dots skip cells (every 2nd, 4th, ...) so they never get closer than [`MIN_DOT_SPACING`] on screen.

use super::camera::Camera;
use super::paint::{content_theme, cover_uv, flatten, lerp_color};
use crate::app::FrankApp;
use crate::media::MediaFrame;
use crate::theme;
use eframe::egui::{Color32, Mesh, Painter, Rect, Shape, Vec2, pos2};
use fc_core::MediaKind;
use fc_core::board_settings::{Background, Grid};
use fc_core::color::palette::text_on;
use std::sync::Arc;

/// Closest two dots get on screen (points). Zoomed out, the grid shows every 2nd, 4th, ... cell instead.
const MIN_DOT_SPACING: f32 = 16.0;
/// Side of one dot (points).
const DOT_SIDE: f32 = 2.0;
/// Dots are the background mixed this far toward its text colour: visible, but quieter than any content.
const DOT_STRENGTH: f32 = 0.16;
/// Most dots one frame draws. 16 pt spacing on a 4K canvas is about 32 000; past this the spacing doubles.
const MAX_DOTS: usize = 40_000;

/// The last grid mesh and what it was built for.
#[derive(Default)]
pub struct DotCache {
    key: Option<DotKey>,
    mesh: Arc<Mesh>,
}

#[derive(Clone, Copy, PartialEq)]
struct DotKey {
    rect: Rect,
    offset: Vec2,
    zoom: f32,
    cell: f32,
    color: Color32,
}

/// Paints the board's background and, if the board shows it, the dot grid.
pub fn paint(app: &mut FrankApp, painter: &Painter, rect: Rect) {
    let Some(board) = app.ws.board(app.current) else {
        painter.rect_filled(rect, 0.0, theme::bg_canvas());
        return;
    };
    let settings = board.settings.clone();
    let project_colors = &app.ws.project_info(app.current).colors;
    let base = match &settings.background {
        Background::Default | Background::Image { .. } => theme::bg_canvas(),
        Background::Color { color } => theme::color(color.fill(content_theme(), project_colors), 1.0),
    };
    painter.rect_filled(rect, 0.0, base);
    if let Background::Image { asset } = &settings.background {
        paint_image(app, painter, rect, asset);
    }
    // A presentation and a board export show the board without its grid (DR13.1).
    if settings.grid.is_shown && !crate::present::show_instead_is_running(app) {
        let cam = app.canvas.cam;
        let color = match &settings.background {
            // The pen's `bg/canvas-dot` on the theme's own board.
            Background::Default | Background::Image { .. } => flatten(theme::bg_canvas_dot(), base),
            Background::Color { .. } => dot_color(base),
        };
        let mesh = dots(&mut app.canvas.view.dots, &cam, rect, &settings.grid, color);
        painter.add(Shape::Mesh(mesh));
    }
}

/// A background image covers the canvas and stays put while the board pans (like a desktop wallpaper).
// ponytail: screen-fixed and cover-fitted; a tiled or world-anchored image is a board setting to add if asked.
fn paint_image(app: &mut FrankApp, painter: &Painter, rect: Rect, asset: &str) {
    let display_px = rect.width().max(rect.height()) * painter.ctx().pixels_per_point();
    let frame = app.media.frame_sized(painter.ctx(), asset, MediaKind::Image, false, false, display_px);
    if let MediaFrame::Ready { texture, size } = frame {
        let mut mesh = Mesh::with_texture(texture);
        mesh.add_rect_with_uv(rect, cover_uv(size, rect.size()), Color32::WHITE);
        painter.add(Shape::mesh(mesh));
    }
}

fn dot_color(background: Color32) -> Color32 {
    let rgba = fc_core::Rgba([background.r(), background.g(), background.b(), 255]);
    let ink = theme::color(text_on(rgba), 1.0);
    lerp_color(background, ink, DOT_STRENGTH)
}

/// The grid mesh for this camera, from the cache when nothing changed.
fn dots(cache: &mut DotCache, cam: &Camera, rect: Rect, grid: &Grid, color: Color32) -> Arc<Mesh> {
    let key = DotKey { rect, offset: cam.offset, zoom: cam.zoom, cell: grid.size, color };
    if cache.key != Some(key) {
        cache.mesh = Arc::new(build_dots(cam, rect, grid.size, color));
        cache.key = Some(key);
    }
    cache.mesh.clone()
}

fn build_dots(cam: &Camera, rect: Rect, cell: f32, color: Color32) -> Mesh {
    let mut mesh = Mesh::default();
    let Some(spacing) = dot_spacing(cell, cam.zoom, rect.size()) else { return mesh };
    let world_min = cam.to_world(rect, rect.min);
    let world_max = cam.to_world(rect, rect.max);
    let first_x = (world_min.x / spacing).ceil() * spacing;
    let first_y = (world_min.y / spacing).ceil() * spacing;
    let half = Vec2::splat(DOT_SIDE * 0.5);
    let mut y = first_y;
    while y <= world_max.y {
        let mut x = first_x;
        while x <= world_max.x {
            let center = cam.to_screen(rect, fc_core::v2(x, y));
            // Snap to whole points so the dots stay crisp while panning.
            let center = pos2(center.x.round(), center.y.round());
            mesh.add_colored_rect(Rect::from_min_max(center - half, center + half), color);
            x += spacing;
        }
        y += spacing;
    }
    mesh
}

/// World distance between two drawn dots: the cell, doubled until the dots are at least [`MIN_DOT_SPACING`] apart
/// on screen and fewer than [`MAX_DOTS`] fit the canvas. `None` for a degenerate cell or zoom.
fn dot_spacing(cell: f32, zoom: f32, canvas: Vec2) -> Option<f32> {
    if !(cell > 0.0 && zoom > 0.0 && cell.is_finite() && zoom.is_finite()) {
        return None;
    }
    let mut spacing = cell;
    loop {
        let screen_spacing = spacing * zoom;
        let dot_count = (canvas.x / screen_spacing + 1.0) * (canvas.y / screen_spacing + 1.0);
        if screen_spacing >= MIN_DOT_SPACING && dot_count <= MAX_DOTS as f32 {
            return Some(spacing);
        }
        spacing *= 2.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Pos2, vec2};

    #[test]
    fn dots_skip_cells_when_zoomed_out_so_they_stay_apart_on_screen() {
        let canvas = vec2(1600.0, 1000.0);
        assert_eq!(dot_spacing(24.0, 1.0, canvas), Some(24.0));
        assert_eq!(dot_spacing(24.0, 0.5, canvas), Some(48.0), "12 pt apart is too tight: every 2nd cell");
        assert_eq!(dot_spacing(24.0, 0.05, canvas), Some(384.0));
        assert_eq!(dot_spacing(0.0, 1.0, canvas), None);
    }

    #[test]
    fn a_huge_canvas_never_gets_more_than_the_dot_budget() {
        let canvas = vec2(7680.0, 4320.0);
        let spacing = dot_spacing(4.0, 4.0, canvas).unwrap();
        let screen = spacing * 4.0;
        assert!((canvas.x / screen + 1.0) * (canvas.y / screen + 1.0) <= MAX_DOTS as f32);
    }

    #[test]
    fn the_grid_mesh_puts_a_dot_on_every_visible_cell_corner() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(240.0, 120.0));
        let cam = Camera { offset: vec2(0.0, 0.0), zoom: 1.0 };
        let mesh = build_dots(&cam, rect, 24.0, Color32::BLACK);
        // x = 0, 24, ..., 240 (11 columns) and y = 0, 24, ..., 120 (6 rows), 4 vertices each.
        assert_eq!(mesh.vertices.len(), 11 * 6 * 4);
    }
}
