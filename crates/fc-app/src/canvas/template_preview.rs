//! The live template preview on an empty board (DR9.1.2): the template's root content painted through the real
//! cards, faded, with the board's camera. It is UI state (`templates::Preview`); nothing is applied until the user
//! confirms, so the model, undo and autosave never see it.

use super::cards::{self, CardPaint, CardView};
use super::paint::{Fonts, Geo};
use crate::app::FrankApp;
use eframe::egui::{Painter, Rect};
use fc_core::{Aabb, Id};
use std::collections::HashSet;

/// Opacity of the previewed cards, so the preview reads as not there yet.
const PREVIEW_OPACITY: f32 = 0.6;
/// Share of the view the fitted preview covers, and the zoom it never goes past.
const FIT_COVERAGE: f32 = 0.85;
const FIT_MAX_ZOOM: f32 = 1.0;
const FIT_MIN_ZOOM: f32 = 0.05;

/// Whether a preview is on the board on screen (the empty-board hint steps aside).
pub fn is_showing(app: &FrankApp) -> bool {
    app.templates_ui.preview.as_ref().is_some_and(|preview| preview.board == app.current && app.doc.items.is_empty())
}

pub fn paint(app: &mut FrankApp, painter: &Painter, rect: Rect) {
    if !is_showing(app) {
        return;
    }
    fit_once(app, rect);
    let Some(preview) = &app.templates_ui.preview else { return };
    let fonts = Fonts::new(painter);
    let (order, wall_counts) = super::items::draw_order(&preview.doc);
    let mut sized = HashSet::new();
    let fetching = HashSet::new();
    let no_selection: [Id; 0] = [];
    let mut paint = CardPaint {
        painter,
        fonts: &fonts,
        cam: app.canvas.cam,
        rect,
        board: preview.project,
        ws: &preview.ws,
        doc: &preview.doc,
        media: &mut app.media,
        sized_media: &mut sized,
        wall_counts: &wall_counts,
        selection: &no_selection,
        hovered: None,
        is_loading: false,
        fetching: &fetching,
        commands: Vec::new(),
        date_format: crate::prefs::get().date_format,
        helpers: crate::prefs::helpers(),
    };
    for index in order {
        let item = &preview.doc.items[index];
        let mut transform = item.transform;
        transform.opacity *= PREVIEW_OPACITY;
        let geo = Geo::new(&paint.cam, rect, &transform);
        if !geo.full().intersects(rect) {
            continue;
        }
        let view = CardView { item, transform: &transform, geo: &geo, editing: None, has_literal_colors: false };
        // The size a card asks for is the applied card's business; the preview draws it as it is.
        let _ = cards::card(&item.kind).paint(&mut paint, &view);
    }
    if paint.is_loading {
        painter.ctx().request_repaint_after(super::items::LOADING_POLL);
    }
}

/// Fits the camera on the preview the first frame it shows.
fn fit_once(app: &mut FrankApp, rect: Rect) {
    // The canvas fits the (empty) board itself while the window settles at startup.
    if app.canvas.startup_frames > 0 {
        return;
    }
    let Some(preview) = &mut app.templates_ui.preview else { return };
    if !preview.needs_fit {
        return;
    }
    preview.needs_fit = false;
    let mut boxes = preview.doc.items.iter().map(|item| item.transform.aabb());
    let Some(first) = boxes.next() else { return };
    let bounds = boxes.fold(first, |all, next| Aabb { min: all.min.min(next.min), max: all.max.max(next.max) });
    let size = bounds.max - bounds.min;
    let zoom = (rect.width() / size.x.max(1.0)).min(rect.height() / size.y.max(1.0)) * FIT_COVERAGE;
    let cam = &mut app.canvas.cam;
    cam.zoom = zoom.clamp(FIT_MIN_ZOOM, FIT_MAX_ZOOM);
    cam.center_on(rect, (bounds.min + bounds.max) * 0.5);
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::templates::{SystemTemplate, TemplateRef};

    #[test]
    fn a_preview_shows_only_on_its_empty_board() {
        let dir = std::env::temp_dir().join(format!("fc-template-preview-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir.clone()));
        let board = app.ws.add_project("Empty");
        app.open_board(board);
        let template = TemplateRef::System(SystemTemplate::MoodBoard);
        app.templates_ui.preview = crate::templates::Preview::new(&app, board, template, true);
        assert!(is_showing(&app));
        assert!(app.ws.board(board).unwrap().doc.items.is_empty(), "the preview applies nothing");
        let other = app.ws.add_project("Other");
        app.open_board(other);
        assert!(!is_showing(&app));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
