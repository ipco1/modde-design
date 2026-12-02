//! The agent's cursor on the board (pen `Cursor/agent`, `GjVci`; Settings › Agent and MCP › Show the agent's
//! cursor): a pointer and a label with the agent's name, at the corner of the items its last change touched
//! (`remote/cursor.rs` keeps where). It glides there in [`GLIDE_SECS`], stays while the agent works, and fades
//! out [`LINGER_SECS`] after its last change. Under reduced motion it jumps and disappears without a fade.
//!
//! Drawn over the cards, under the menus. Costs nothing when no agent worked in the last seconds.

use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, Align2, Color32, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};
use fc_core::color::palette::{PALETTE, PaletteColor};

/// How long the pointer takes to reach the items of a new change.
const GLIDE_SECS: f64 = 0.3;
/// How long the cursor stays after the agent's last change, and how long it then takes to fade.
const LINGER_SECS: f64 = 8.0;
const FADE_SECS: f64 = 1.0;
/// The pointer (pen `Cursor Kiro` › Arrow: 13 × 19, a 1 px white edge), from its tip.
const ARROW: [(f32, f32); 7] =
    [(0.0, 0.0), (0.0, 16.0), (4.5, 12.0), (7.5, 19.0), (10.0, 18.0), (7.0, 11.0), (13.0, 11.0)];
/// The arrow as triangles over [`ARROW`]'s points: it isn't convex, so it is filled in parts.
const ARROW_TRIANGLES: [[usize; 3]; 5] = [[0, 1, 2], [0, 2, 5], [0, 5, 6], [2, 3, 4], [2, 4, 5]];
/// The label (pen `Cursor/agent` › Label): 14 px right of the tip and 18 below, 22 tall, 8 px padding, a 12 px plug
/// icon 4 px before the name.
const LABEL_OFFSET: egui::Vec2 = vec2(14.0, 18.0);
const LABEL_HEIGHT: f32 = 22.0;
const LABEL_PADDING_X: f32 = 8.0;
const LABEL_ICON_SIZE: f32 = 12.0;
const LABEL_GAP: f32 = 4.0;
/// Room around the board's rect where a cursor still draws, so its label doesn't pop at the edge.
const CULL_MARGIN: f32 = 200.0;

/// Draws every agent's cursor on the open board.
pub(super) fn paint(app: &FrankApp, ctx: &egui::Context, painter: &Painter, rect: Rect) {
    let Some(server) = app.remote.as_ref() else { return };
    if !server.access().shows_cursor || server.cursors().is_empty() {
        return;
    }
    let now_secs = ctx.input(|input| input.time);
    let is_motion_reduced = theme::prefers_reduced_motion(ctx);
    let mut next_repaint: Option<f64> = None;
    for cursor in server.cursors().iter().filter(|cursor| cursor.board == app.current) {
        let age = now_secs - cursor.moved_at_secs;
        let Some(opacity) = opacity_at(age, is_motion_reduced) else { continue };
        let progress = if is_motion_reduced { 1.0 } else { ease_out((age / GLIDE_SECS).clamp(0.0, 1.0)) };
        let world = cursor.from + (cursor.to - cursor.from) * progress as f32;
        let tip = app.canvas.cam.to_screen(rect, world);
        if rect.expand(CULL_MARGIN).contains(tip) {
            paint_cursor(painter, tip, &cursor.agent, opacity);
        }
        next_repaint = Some(next_repaint.map_or(age, |earliest: f64| earliest.min(age)));
    }
    // Repaint only while something moves or fades, and once more when the newest cursor starts to fade.
    if let Some(age) = next_repaint {
        let wait = match age {
            age if age < GLIDE_SECS && !is_motion_reduced => 0.0,
            age if age < LINGER_SECS => LINGER_SECS - age,
            _ => 0.0,
        };
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
    }
}

/// The cursor's opacity `age` seconds after its last move, or `None` once it is gone.
fn opacity_at(age: f64, is_motion_reduced: bool) -> Option<f32> {
    if age < LINGER_SECS {
        return Some(1.0);
    }
    if is_motion_reduced || age >= LINGER_SECS + FADE_SECS {
        return None;
    }
    Some((1.0 - (age - LINGER_SECS) / FADE_SECS) as f32)
}

fn ease_out(progress: f64) -> f64 {
    1.0 - (1.0 - progress).powi(3)
}

/// The agents' colour: the palette's purple (pen `card/purple`), dark enough for white text in both themes.
// ponytail: `card/purple` isn't a theme token yet; the palette's dark purple (#6B37B8) is the pen's within a shade.
fn agent_color() -> Color32 {
    let purple = PALETTE.iter().find(|entry| entry.color == PaletteColor::Purple);
    purple.map_or_else(theme::accent, |entry| theme::color(entry.dark, 1.0))
}

fn paint_cursor(painter: &Painter, tip: Pos2, agent: &str, opacity: f32) {
    let fill = agent_color().gamma_multiply(opacity);
    let edge = Color32::WHITE.gamma_multiply(opacity);
    let points: Vec<Pos2> = ARROW.iter().map(|(x, y)| tip + vec2(*x, *y)).collect();
    let mut mesh = egui::Mesh::default();
    for point in &points {
        mesh.colored_vertex(*point, fill);
    }
    for [a, b, c] in ARROW_TRIANGLES {
        // The indices are within `ARROW`'s seven points.
        mesh.add_triangle(a as u32, b as u32, c as u32);
    }
    painter.add(Shape::mesh(mesh));
    painter.add(Shape::closed_line(points, Stroke::new(1.0, edge)));

    let font = theme::semibold(theme::UI_XS);
    let text_on_agent = theme::text_on_accent().gamma_multiply(opacity);
    let galley = painter.layout_no_wrap(agent.to_owned(), font, text_on_agent);
    let width = LABEL_PADDING_X * 2.0 + LABEL_ICON_SIZE + LABEL_GAP + galley.size().x;
    let label = Rect::from_min_size(tip + LABEL_OFFSET, vec2(width, LABEL_HEIGHT));
    painter.rect_filled(label, LABEL_HEIGHT / 2.0, fill);
    let icon_min = pos2(label.left() + LABEL_PADDING_X, label.center().y - LABEL_ICON_SIZE / 2.0);
    let icon = Rect::from_min_size(icon_min, egui::Vec2::splat(LABEL_ICON_SIZE));
    // ponytail: the pen's icon is Phosphor `plug`, which has no `Icon` yet; `plugs-connected` stands in for it.
    icons::paint(painter, icon, Icon::PlugsConnected, text_on_agent);
    let text_pos = pos2(icon.right() + LABEL_GAP, label.center().y);
    painter.text(text_pos, Align2::LEFT_CENTER, agent, theme::semibold(theme::UI_XS), text_on_agent);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cursor_stays_while_the_agent_works_then_fades_and_goes() {
        assert_eq!(opacity_at(0.0, false), Some(1.0));
        assert_eq!(opacity_at(LINGER_SECS - 0.1, false), Some(1.0));
        let fading = opacity_at(LINGER_SECS + FADE_SECS / 2.0, false).unwrap();
        assert!((fading - 0.5).abs() < 1e-3);
        assert_eq!(opacity_at(LINGER_SECS + FADE_SECS, false), None);
    }

    #[test]
    fn under_reduced_motion_a_cursor_disappears_without_fading() {
        assert_eq!(opacity_at(LINGER_SECS - 0.1, true), Some(1.0));
        assert_eq!(opacity_at(LINGER_SECS + 0.1, true), None);
    }

    #[test]
    fn the_arrow_triangles_use_only_its_points() {
        assert!(ARROW_TRIANGLES.iter().flatten().all(|index| *index < ARROW.len()));
    }
}
