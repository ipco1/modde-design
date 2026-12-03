//! Keyboard navigation for the Design toolbar and canvas.

use super::{camera, select};
use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, Align2, Context, Key, Painter, Rect, Stroke, StrokeKind, vec2};
use fc_core::{Aabb, BoardId, V2};

const INSTRUCTIONS: &str = "Arrows: resize · Shift+arrows: move · Enter: select · Esc: cancel";

#[derive(Clone, Copy)]
pub(super) struct Marquee {
    board: BoardId,
    origin: V2,
    corner: V2,
}

pub(super) fn focus_toolbar(app: &mut FrankApp) {
    if crate::design::is_design_board(app) && !crate::topbar::is_interface_hidden(app) {
        app.canvas.focus_toolbar = true;
    }
}

pub(super) fn begin_marquee(app: &mut FrankApp) {
    if !crate::design::is_design_board(app) || !matches!(app.canvas.drag(), super::Drag::None) {
        return;
    }
    let view = app.canvas.rect;
    if !view.is_positive() {
        return;
    }
    let cam = app.canvas.cam;
    // ponytail: start at the canvas centre, then edit the opposite corner in 8 screen-point steps.
    let half = vec2(32.0, 24.0).min(view.size() * 0.25);
    app.canvas.keyboard_marquee = Some(Marquee {
        board: app.current,
        origin: cam.to_world(view, view.center() - half),
        corner: cam.to_world(view, view.center() + half),
    });
}

/// Selection uses the same layer-depth and additive rules as the pointer marquee.
pub(crate) fn handle_marquee(app: &mut FrankApp, ctx: &Context, is_canvas_covered: bool) -> bool {
    let Some(mut marquee) = app.canvas.keyboard_marquee else {
        return false;
    };
    if is_canvas_covered || marquee.board != app.current || !crate::design::is_design_board(app) {
        app.canvas.keyboard_marquee = None;
        return false;
    }
    let (cancel, commit, shift, delta) = ctx.input(|input| {
        let count = |key| input.num_presses(key) as f32;
        (
            input.key_pressed(Key::Escape)
                || input.key_pressed(Key::Tab)
                || input.pointer.any_pressed(),
            input.key_pressed(Key::Enter),
            input.modifiers.shift,
            vec2(
                count(Key::ArrowRight) - count(Key::ArrowLeft),
                count(Key::ArrowDown) - count(Key::ArrowUp),
            ),
        )
    });
    if cancel {
        app.canvas.keyboard_marquee = None;
        return true;
    }
    let delta = fc_core::v2(delta.x, delta.y) * (8.0 / app.canvas.cam.zoom);
    let view = camera::visible_world(&app.canvas.cam, app.canvas.rect);
    if shift {
        let bounds = Aabb::from_points(marquee.origin, marquee.corner);
        let offset = delta.max(view.min - bounds.min).min(view.max - bounds.max);
        marquee.origin = marquee.origin + offset;
        marquee.corner = marquee.corner + offset;
    } else {
        marquee.corner = (marquee.corner + delta).max(view.min).min(view.max);
    }
    if commit {
        let hits = app
            .doc
            .items_in(Aabb::from_points(marquee.origin, marquee.corner), app.time);
        select::select_area(app, hits, marquee.origin, shift);
        app.canvas.keyboard_marquee = None;
    } else {
        app.canvas.keyboard_marquee = Some(marquee);
    }
    true
}

pub(super) fn paint(app: &FrankApp, painter: &Painter, view: Rect, response: &egui::Response) {
    if !crate::design::is_design_board(app) {
        return;
    }
    let Some(marquee) = app
        .canvas
        .keyboard_marquee
        .filter(|marquee| marquee.board == app.current)
    else {
        return;
    };
    let cam = app.canvas.cam;
    let rect = Rect::from_two_pos(
        cam.to_screen(view, marquee.origin),
        cam.to_screen(view, marquee.corner),
    );
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, theme::selection_box()),
        StrokeKind::Inside,
    );
    let anchor = view.center_top() + vec2(0.0, 16.0);
    let galley = painter.layout_no_wrap(
        INSTRUCTIONS.to_owned(),
        theme::medium(theme::UI_XS),
        theme::text_primary(),
    );
    let label = Align2::CENTER_TOP.anchor_size(anchor, galley.size() + vec2(16.0, 8.0));
    painter.rect_filled(label, theme::RADIUS_SM, theme::bg_panel());
    painter.galley(label.min + vec2(8.0, 4.0), galley, theme::text_primary());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, INSTRUCTIONS));
}
