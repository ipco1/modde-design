//! Rulers and guides of a design space (kit G-12, A6.8–A6.9): a ruler along the canvas's top and left edges in
//! world units, with the selection's span marked on both; ruler guides across the canvas. Drag out of a ruler to
//! add a guide, drag a guide to move it, drag it back onto its ruler to remove it.
//!
//! Guides are board data (`fc_core::ruler_guides`): each gesture ends in one `ruler_guide_*` command on release, and
//! the line follows the pointer meanwhile (UI state in [`RulerState`]). The rulers draw only what is on screen.

use crate::app::FrankApp;
use crate::canvas;
use crate::theme;
use eframe::egui::{self, Align2, CursorIcon, Painter, Pos2, Rect, Sense, Stroke, pos2, vec2};
use fc_core::Command;
use fc_core::ruler_guides::{GuideAxis, RulerGuideAdd, RulerGuideCommand, RulerGuideMove, RulerGuideRemove};
use fc_core::v2;

/// Thickness of a ruler (screen points).
pub const RULER_SIZE: f32 = 20.0;
/// Room either side of a guide where the pointer grabs it (screen points).
const GRAB_MARGIN: f32 = 3.0;
/// The labelled ticks are at least this far apart (screen points).
const MIN_LABEL_SPACING: f32 = 64.0;
/// Small ticks between labels, when they are at least this far apart (screen points).
const MIN_TICK_SPACING: f32 = 6.0;
const MINOR_TICKS: f32 = 5.0;
/// Tick lengths and label size of the kit's `Canvas/Ruler`: 10 pt for a labelled tick, 4 pt between, 9 pt numbers.
const MAJOR_TICK_LENGTH: f32 = 10.0;
const MINOR_TICK_LENGTH: f32 = 4.0;
const LABEL_SIZE: f32 = 9.0;
/// World steps the labelled ticks may take: 1, 2, 5 and their powers of ten.
const STEPS: [f32; 3] = [1.0, 2.0, 5.0];

/// A guide being dragged: a new one out of a ruler, or an existing one.
#[derive(Clone, Copy, Debug, PartialEq)]
struct GuideDrag {
    axis: GuideAxis,
    /// The guide moved; `None` for a new one.
    guide: Option<u64>,
    /// Where it is now (world units).
    at: f32,
}

/// The rulers' UI state (`DesignState::rulers`).
#[derive(Default)]
pub struct RulerState {
    drag: Option<GuideDrag>,
}

/// The canvas without the rulers' strips: where floating chrome (the undo pill) goes in a design space so it
/// doesn't cover a ruler.
pub fn inside_rulers(rect: Rect) -> Rect {
    if !is_shown() {
        return rect;
    }
    Rect::from_min_max(rect.min + vec2(RULER_SIZE, RULER_SIZE), rect.max)
}

/// Whether the rulers are on (`prefs.shows_rulers`, off by default: the user turns them on with View › Rulers or
/// Shift+R, as in Figma).
pub fn is_shown() -> bool {
    crate::prefs::get().shows_rulers
}

/// Paints the rulers and guides of a design space and handles their drags.
pub fn show(app: &mut FrankApp, ui: &mut egui::Ui, rect: Rect) {
    if !super::is_design_board(app) || crate::topbar::is_interface_hidden(app) {
        return;
    }
    let painter = ui.painter().with_clip_rect(rect);
    if !is_shown() {
        // Guides stay on screen and keep working; only the strips (and new guides dragged from them) are off.
        paint_guides(app, &painter, rect);
        drag_guides(app, ui, rect);
        return;
    }
    let top = Rect::from_min_size(rect.min, vec2(rect.width(), RULER_SIZE));
    let left = Rect::from_min_size(rect.min, vec2(RULER_SIZE, rect.height()));
    paint_guides(app, &painter, rect);
    let spans = selection_spans(app);
    paint_ruler(app, &painter, rect, top, GuideAxis::Horizontal, spans.map(|(x, _)| x));
    paint_ruler(app, &painter, rect, left, GuideAxis::Vertical, spans.map(|(_, y)| y));
    painter.rect_filled(Rect::from_min_size(rect.min, vec2(RULER_SIZE, RULER_SIZE)), 0.0, theme::bg_panel());
    drag_from_ruler(app, ui, rect, top, GuideAxis::Horizontal);
    drag_from_ruler(app, ui, rect, left, GuideAxis::Vertical);
    drag_guides(app, ui, rect);
}

/// World position along a ruler for a screen point: y for the top ruler's guides, x for the left's.
fn world_at(app: &FrankApp, rect: Rect, axis: GuideAxis, pointer: Pos2) -> f32 {
    let world = app.canvas.cam.to_world(rect, pointer);
    match axis {
        GuideAxis::Horizontal => world.y.round(),
        GuideAxis::Vertical => world.x.round(),
    }
}

fn screen_line(app: &FrankApp, rect: Rect, axis: GuideAxis, at: f32) -> f32 {
    let cam = app.canvas.cam;
    match axis {
        GuideAxis::Horizontal => cam.to_screen(rect, v2(0.0, at)).y,
        GuideAxis::Vertical => cam.to_screen(rect, v2(at, 0.0)).x,
    }
}

fn paint_line(painter: &Painter, rect: Rect, axis: GuideAxis, screen: f32, stroke: Stroke) {
    match axis {
        GuideAxis::Horizontal => painter.hline(rect.x_range(), screen, stroke),
        GuideAxis::Vertical => painter.vline(screen, rect.y_range(), stroke),
    };
}

fn paint_guides(app: &FrankApp, painter: &Painter, rect: Rect) {
    let stroke = Stroke::new(1.0, theme::accent());
    let dragged = app.design_ui.rulers.drag;
    let guides = app.ws.board(app.current).map(|board| board.settings.guides.clone()).unwrap_or_default();
    for guide in guides.iter().filter(|guide| dragged.is_none_or(|drag| drag.guide != Some(guide.id))) {
        paint_line(painter, rect, guide.axis, screen_line(app, rect, guide.axis, guide.at), stroke);
    }
    if let Some(drag) = dragged {
        let screen = screen_line(app, rect, drag.axis, drag.at);
        paint_line(painter, rect, drag.axis, screen, stroke);
        let label = format!("{}", drag.at);
        let pos = match drag.axis {
            GuideAxis::Horizontal => pos2(rect.left() + RULER_SIZE + 4.0, screen - 2.0),
            GuideAxis::Vertical => pos2(screen + 4.0, rect.top() + RULER_SIZE + 2.0),
        };
        let anchor = if drag.axis == GuideAxis::Horizontal { Align2::LEFT_BOTTOM } else { Align2::LEFT_TOP };
        painter.text(pos, anchor, label, theme::medium(theme::UI_XS), theme::accent());
    }
}

/// The world step between labelled ticks at `zoom`.
fn label_step(zoom: f32) -> f32 {
    let mut power = 1.0;
    loop {
        for step in STEPS {
            if step * power * zoom >= MIN_LABEL_SPACING {
                return step * power;
            }
        }
        power *= 10.0;
        if power > 1.0e7 {
            return power;
        }
    }
}

/// One ruler: its band, the selection's span, ticks and labels. `axis` is the guides it makes (the top ruler
/// measures x and makes horizontal guides).
fn paint_ruler(
    app: &FrankApp,
    painter: &Painter,
    rect: Rect,
    band: Rect,
    axis: GuideAxis,
    span: Option<(f32, f32)>,
) {
    painter.rect_filled(band, 0.0, theme::bg_panel());
    let edge = Stroke::new(1.0, theme::border());
    let cam = app.canvas.cam;
    let measures_x = axis == GuideAxis::Horizontal;
    match axis {
        GuideAxis::Horizontal => painter.hline(band.x_range(), band.bottom() - 0.5, edge),
        GuideAxis::Vertical => painter.vline(band.right() - 0.5, band.y_range(), edge),
    };
    if let Some(span) = span {
        let (from, to) = if measures_x {
            (cam.to_screen(rect, v2(span.0, 0.0)).x, cam.to_screen(rect, v2(span.1, 0.0)).x)
        } else {
            (cam.to_screen(rect, v2(0.0, span.0)).y, cam.to_screen(rect, v2(0.0, span.1)).y)
        };
        let marked = if measures_x {
            Rect::from_x_y_ranges(from..=to, band.y_range())
        } else {
            Rect::from_x_y_ranges(band.x_range(), from..=to)
        };
        painter.rect_filled(marked.intersect(band), 0.0, theme::accent_subtle());
    }
    let step = label_step(cam.zoom);
    let visible = (cam.to_world(rect, band.min), cam.to_world(rect, band.max));
    let (start, end) = if measures_x { (visible.0.x, visible.1.x) } else { (visible.0.y, visible.1.y) };
    let minor = step / MINOR_TICKS;
    let has_minor = minor * cam.zoom >= MIN_TICK_SPACING;
    let tick_step = if has_minor { minor } else { step };
    let mut value = (start / tick_step).floor() * tick_step;
    let (tick, font) = tick_style();
    while value <= end {
        let is_major = (value / step).round() * step == value || !has_minor;
        let length = if is_major { MAJOR_TICK_LENGTH } else { MINOR_TICK_LENGTH };
        if measures_x {
            let x = cam.to_screen(rect, v2(value, 0.0)).x;
            painter.vline(x, (band.bottom() - length)..=band.bottom(), tick);
            if is_major {
                let label = pos2(x + 2.0, band.top());
                painter.text(label, Align2::LEFT_TOP, format!("{value}"), font.clone(), theme::text_secondary());
            }
        } else {
            let y = cam.to_screen(rect, v2(0.0, value)).y;
            painter.hline((band.right() - length)..=band.right(), y, tick);
            if is_major {
                let label = pos2(band.left() + 2.0, y + 2.0);
                painter.text(label, Align2::LEFT_TOP, format!("{value}"), font.clone(), theme::text_secondary());
            }
        }
        value += tick_step;
    }
}

/// The ticks' stroke (`border/strong`) and the numbers' font in a ruler.
fn tick_style() -> (Stroke, egui::FontId) {
    (Stroke::new(1.0, theme::border_strong()), theme::regular(LABEL_SIZE))
}

/// The selection's span on x and on y: one pass over the board, only while something is selected.
fn selection_spans(app: &FrankApp) -> Option<((f32, f32), (f32, f32))> {
    if app.sel.items.is_empty() {
        return None;
    }
    let selected: std::collections::HashSet<fc_core::Id> = app.sel.items.iter().copied().collect();
    let bounds = app
        .doc
        .items
        .iter()
        .filter(|item| selected.contains(&item.id))
        .map(|item| item.transform.aabb())
        .reduce(|all, next| fc_core::Aabb { min: all.min.min(next.min), max: all.max.max(next.max) })?;
    Some(((bounds.min.x, bounds.max.x), (bounds.min.y, bounds.max.y)))
}

/// A drag out of a ruler makes a new guide where it is released on the canvas.
fn drag_from_ruler(app: &mut FrankApp, ui: &mut egui::Ui, rect: Rect, band: Rect, axis: GuideAxis) {
    let id = egui::Id::unique("fc-ruler").with(axis == GuideAxis::Horizontal);
    let response = ui.interact(band, id, Sense::drag());
    let cursor = if axis == GuideAxis::Horizontal { CursorIcon::ResizeRow } else { CursorIcon::ResizeColumn };
    if response.hovered() {
        ui.ctx().set_cursor_icon(cursor);
    }
    let Some(pointer) = response.interact_pointer_pos() else {
        finish_drag(app, &response, rect);
        return;
    };
    if response.drag_started() || response.dragged() {
        let at = world_at(app, rect, axis, pointer);
        app.design_ui.rulers.drag = Some(GuideDrag { axis, guide: None, at });
    }
    finish_drag(app, &response, rect);
}

/// Existing guides: hover shows the resize cursor, a drag moves the guide.
fn drag_guides(app: &mut FrankApp, ui: &mut egui::Ui, rect: Rect) {
    let guides = app.ws.board(app.current).map(|board| board.settings.guides.clone()).unwrap_or_default();
    let inside = Rect::from_min_max(rect.min + vec2(RULER_SIZE, RULER_SIZE), rect.max);
    for guide in guides {
        let screen = screen_line(app, rect, guide.axis, guide.at);
        let grab = (screen - GRAB_MARGIN)..=(screen + GRAB_MARGIN);
        let strip = match guide.axis {
            GuideAxis::Horizontal => Rect::from_x_y_ranges(inside.x_range(), grab),
            GuideAxis::Vertical => Rect::from_x_y_ranges(grab, inside.y_range()),
        };
        if !strip.intersects(inside) {
            continue;
        }
        let guide_id = egui::Id::unique("fc-guide").with(guide.id);
        let response = ui.interact(strip.intersect(inside), guide_id, Sense::drag());
        let cursor = if guide.axis == GuideAxis::Horizontal { CursorIcon::ResizeRow } else { CursorIcon::ResizeColumn };
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(cursor);
        }
        if let Some(pointer) = response.interact_pointer_pos().filter(|_| response.dragged()) {
            let at = world_at(app, rect, guide.axis, pointer);
            app.design_ui.rulers.drag = Some(GuideDrag { axis: guide.axis, guide: Some(guide.id), at });
        }
        finish_drag(app, &response, rect);
    }
}

/// On release: a guide over its ruler is removed (or not made); anywhere else it is added or moved there.
fn finish_drag(app: &mut FrankApp, response: &egui::Response, rect: Rect) {
    if !response.drag_stopped() {
        return;
    }
    let Some(drag) = app.design_ui.rulers.drag.take() else { return };
    let pointer = response.interact_pointer_pos().or(response.hover_pos());
    let is_over_ruler = pointer.is_some_and(|pointer| match drag.axis {
        GuideAxis::Horizontal => pointer.y < rect.top() + RULER_SIZE,
        GuideAxis::Vertical => pointer.x < rect.left() + RULER_SIZE,
    });
    let board = app.current;
    let cmd = match (drag.guide, is_over_ruler) {
        (None, true) => return,
        (None, false) => RulerGuideCommand::Add(RulerGuideAdd { board, axis: drag.axis, at: drag.at, id: None }),
        (Some(guide), true) => RulerGuideCommand::Remove(RulerGuideRemove { board, guide }),
        (Some(guide), false) => RulerGuideCommand::Move(RulerGuideMove { board, guide, at: drag.at }),
    };
    canvas::emit(app, Command::RulerGuide(cmd));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labelled_ticks_stay_at_least_the_label_spacing_apart_on_round_steps() {
        assert_eq!(label_step(1.0), 100.0);
        assert_eq!(label_step(8.0), 10.0);
        assert_eq!(label_step(0.05), 2_000.0);
        for zoom in [0.05, 0.3, 1.0, 2.5, 8.0] {
            assert!(label_step(zoom) * zoom >= MIN_LABEL_SPACING);
        }
    }

    #[test]
    fn ticks_and_numbers_follow_the_kit_in_both_themes() {
        let ctx = egui::Context::default();
        for mode in [theme::ThemeMode::Light, theme::ThemeMode::Dark] {
            theme::set_mode(&ctx, mode);
            let (stroke, font) = tick_style();
            assert_eq!(stroke.color, theme::border_strong());
            assert_eq!(font.size, 9.0);
        }
        assert_eq!((MAJOR_TICK_LENGTH, MINOR_TICK_LENGTH), (10.0, 4.0));
    }

    #[test]
    fn rulers_start_hidden_and_a_file_without_the_field_keeps_them_hidden() {
        assert!(!crate::prefs::Prefs::default().shows_rulers, "the user turns the rulers on");
        let old_file: crate::prefs::Prefs = serde_json::from_str("{}").expect("an empty preferences file loads");
        assert!(!old_file.shows_rulers);
    }
}
