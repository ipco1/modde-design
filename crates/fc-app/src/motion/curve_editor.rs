//! A cubic bezier editor (MO11.3): the curve `cubic-bezier(x1, y1, x2, y2)` in a square with its two handles to
//! drag, as CSS devtools and Figma draw it. The custom easing window uses it next to its four number fields.

use crate::theme;
use eframe::egui::{self, Pos2, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2};
use fc_core::motion::easing::{self, Easing, Interpolation};

/// Side of the square (points; the 4 px grid).
const SIDE: f32 = 160.0;
/// Room around the unit square, so a handle dragged past 0 or 1 stays inside the widget.
const MARGIN: f32 = 24.0;
/// Radius of a handle and how much bigger its grab area is (points).
const HANDLE_RADIUS: f32 = 5.0;
const GRAB_RADIUS: f32 = 10.0;
/// Points the curve is drawn with.
const STEPS: usize = 40;
/// The y range the square shows and a handle drags within, in units of the change: a quarter beyond 0 and 1, room
/// for a gentle overshoot. The number fields take a wider range.
pub const Y_VIEW: (f32, f32) = (-0.25, 1.25);

// ponytail: the pen's custom easing window (X-07) shows the curve without handles to drag; this draws the two
// handles as small circles with a line to their key, as CSS devtools do.
/// Draws the editor for `curve` and lets the user drag its handles. Returns whether the curve changed.
pub fn show(ui: &mut Ui, curve: &mut [f32; 4]) -> bool {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(SIDE + MARGIN * 2.0), Sense::hover());
    let plot = rect.shrink(MARGIN);
    let y_span = Y_VIEW.1 - Y_VIEW.0;
    let to_screen = |x: f32, y: f32| {
        pos2(plot.left() + x * plot.width(), plot.bottom() - (y - Y_VIEW.0) / y_span * plot.height())
    };
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_MD, theme::bg_input());
    let border = Stroke::new(1.0, theme::border());
    let unit_square = Rect::from_min_max(to_screen(0.0, 1.0), to_screen(1.0, 0.0));
    painter.rect_stroke(unit_square, 0.0, border, egui::StrokeKind::Inside);
    let (out, into) = Easing::Curve(*curve).sides().unwrap_or((Interpolation::Linear, Interpolation::Linear));
    let points: Vec<Pos2> = (0..=STEPS)
        .map(|step| {
            let fraction = step as f32 / STEPS as f32;
            to_screen(fraction, easing::progress(out, into, fraction))
        })
        .collect();
    let handle_line = Stroke::new(1.0, theme::text_secondary());
    painter.line_segment([to_screen(0.0, 0.0), to_screen(curve[0], curve[1])], handle_line);
    painter.line_segment([to_screen(1.0, 1.0), to_screen(curve[2], curve[3])], handle_line);
    painter.add(egui::Shape::line(points, Stroke::new(2.0, theme::accent())));
    let mut is_changed = false;
    for (index, label) in ["out", "in"].into_iter().enumerate() {
        let (x_slot, y_slot) = (index * 2, index * 2 + 1);
        let center = to_screen(curve[x_slot], curve[y_slot]);
        let grab = Rect::from_center_size(center, vec2(GRAB_RADIUS * 2.0, GRAB_RADIUS * 2.0));
        let response = ui.interact(grab, ui.scope_id().with(("curve-handle", label)), Sense::drag());
        if let Some(pointer) = response.interact_pointer_pos().filter(|_| response.dragged()) {
            let x = ((pointer.x - plot.left()) / plot.width()).clamp(0.0, 1.0);
            let y = (Y_VIEW.0 + (plot.bottom() - pointer.y) / plot.height() * y_span).clamp(Y_VIEW.0, Y_VIEW.1);
            if (curve[x_slot], curve[y_slot]) != (x, y) {
                curve[x_slot] = x;
                curve[y_slot] = y;
                is_changed = true;
            }
        }
        let fill = if response.dragged() || response.hovered() { theme::accent() } else { theme::bg_panel() };
        ui.painter().circle(center, HANDLE_RADIUS, fill, Stroke::new(1.5, theme::accent()));
    }
    is_changed
}
