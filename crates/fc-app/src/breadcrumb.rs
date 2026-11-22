//! Floating breadcrumb over the top-left of the canvas: [sidebar] ← back · Project / Board / Board.
//! Milanote puts the path top-left (milanote.md "Breadcrumbs"); Storyflow shows a small board icon
//! per crumb (storyflow-so.md §5.2, frames/crop-topbar-left.png).
//!
//! OWNER: agent `projects-nav`.

use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::projects::{BoardDrag, can_nest, icon_button, kind_icon, nest_board, semibold, tone, truncated};
use crate::shortcuts::{Binding, Keys, Scope};
use eframe::egui::{
    self, Color32, FontId, Id, Key, KeyboardShortcut, Modifiers, Popup, Rect, Sense, Stroke, StrokeKind, pos2, vec2,
};
use fc_core::BoardId;
use std::ops::Range;

/// Alt+↑ opens the parent board.
pub const BINDINGS: &[Binding] = &[Binding {
    keys: Keys::Consume(&[KeyboardShortcut::new(Modifiers::ALT, Key::ArrowUp)]),
    scope: Scope::Canvas,
    run: FrankApp::go_up,
}];

const H: f32 = 28.0;
const CRUMB_ICON: f32 = 14.0;
/// Padding left of the icon, icon→text gap, padding right of the text.
const PAD_L: f32 = 6.0;
const PAD_MID: f32 = 6.0;
const PAD_R: f32 = 8.0;
const SEP_W: f32 = 12.0;
const ELLIPSIS_W: f32 = 28.0;
const TEXT_SIZE: f32 = 13.0;

/// What the crumb row shows after fitting.
#[derive(Clone, Debug, PartialEq)]
pub enum Slot {
    Crumb(usize),
    /// Hidden middle crumbs (indices into the path).
    Ellipsis(Range<usize>),
}

/// Keeps the first and last crumbs and hides middle ones (from the left) behind "…" until the
/// row fits in `max`. If even `first … last` is too wide, returns that and the caller truncates.
pub fn fit_crumbs(widths: &[f32], max: f32) -> Vec<Slot> {
    let n = widths.len();
    let total = |slots: &[Slot]| -> f32 {
        let w: f32 = slots
            .iter()
            .map(|s| match s {
                Slot::Crumb(i) => widths[*i],
                Slot::Ellipsis(_) => ELLIPSIS_W,
            })
            .sum();
        w + SEP_W * slots.len().saturating_sub(1) as f32
    };
    let all: Vec<Slot> = (0..n).map(Slot::Crumb).collect();
    if n <= 2 || total(&all) <= max {
        return all;
    }
    let mut slots = Vec::new();
    for end in 2..n {
        slots = std::iter::once(Slot::Crumb(0))
            .chain(std::iter::once(Slot::Ellipsis(1..end)))
            .chain((end..n).map(Slot::Crumb))
            .collect();
        if total(&slots) <= max {
            break;
        }
    }
    slots
}

enum Action {
    Open(BoardId),
    Up,
    ShowProjects,
    Nest(BoardId, BoardId),
}

pub fn show(app: &mut FrankApp, ui: &mut egui::Ui, canvas: egui::Rect) {
    let path = app.ws.path(app.current);
    let crumbs: Vec<(BoardId, String, Icon)> = path
        .iter()
        .filter_map(|&id| app.ws.board(id).map(|b| (id, b.name.clone(), kind_icon(&app.ws, id))))
        .collect();
    if crumbs.is_empty() {
        return;
    }
    let last = crumbs.len() - 1;
    let ctx = ui.ctx().clone();
    let font_for = |i: usize| if i == last { semibold(&ctx, TEXT_SIZE) } else { FontId::proportional(TEXT_SIZE) };
    let widths: Vec<f32> = crumbs
        .iter()
        .enumerate()
        .map(|(i, (_, name, _))| {
            let w = ui.painter().layout_no_wrap(name.clone(), font_for(i), tone::TEXT).size().x;
            PAD_L + CRUMB_ICON + PAD_MID + w + PAD_R
        })
        .collect();
    let max_w = canvas.width() * 0.6;
    let slots = fit_crumbs(&widths, max_w);

    let show_sidebar_btn = !app.show_projects;
    let can_up = crumbs.len() > 1;
    let mut actions = Vec::new();
    let ws = &app.ws;

    egui::Area::new(Id::unique("fc-breadcrumb"))
        .order(egui::Order::Foreground)
        .fixed_pos(canvas.min + vec2(12.0, 12.0))
        .constrain_to(canvas)
        .show(&ctx, |ui| {
            egui::Frame::new()
                .fill(Color32::WHITE)
                .corner_radius(18)
                .stroke(Stroke::new(1.0, tone::LINE))
                .shadow(egui::Shadow { offset: [0, 2], blur: 8, spread: 0, color: Color32::from_black_alpha(14) })
                .inner_margin(egui::Margin::same(4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        if show_sidebar_btn && icon_button(ui, Icon::SidebarSimple, "Show projects", true).clicked() {
                            actions.push(Action::ShowProjects);
                        }
                        if icon_button(ui, Icon::ArrowLeft, "Up to parent board (Alt+↑)", can_up).clicked() {
                            actions.push(Action::Up);
                        }
                        ui.add_space(4.0);
                        // The row may still be too wide after hiding crumbs; the last crumb then truncates.
                        let fixed: f32 = slots
                            .iter()
                            .map(|s| match s {
                                Slot::Crumb(i) if *i != last => widths[*i],
                                Slot::Crumb(_) => 0.0,
                                Slot::Ellipsis(_) => ELLIPSIS_W,
                            })
                            .sum::<f32>()
                            + SEP_W * slots.len().saturating_sub(1) as f32;
                        for (k, slot) in slots.iter().enumerate() {
                            if k > 0 {
                                separator(ui);
                            }
                            match slot {
                                Slot::Crumb(i) => {
                                    let (id, name, icon) = &crumbs[*i];
                                    let is_last = *i == last;
                                    let width = if is_last { widths[*i].min((max_w - fixed).max(64.0)) } else { widths[*i] };
                                    let resp = crumb(ui, *id, name, *icon, font_for(*i), is_last, width);
                                    if !is_last && resp.clicked() {
                                        actions.push(Action::Open(*id));
                                    }
                                    // Milanote: drop a board on a crumb to move it there.
                                    if let Some(d) = resp.dnd_release_payload::<BoardDrag>()
                                        && can_nest(ws, d.0, *id)
                                    {
                                        actions.push(Action::Nest(d.0, *id));
                                    }
                                }
                                Slot::Ellipsis(range) => {
                                    let (rect, resp) = ui.allocate_exact_size(vec2(ELLIPSIS_W, H), Sense::click());
                                    if resp.hovered() {
                                        ui.painter().rect_filled(rect, 6.0, tone::HOVER);
                                    }
                                    ui.painter().text(
                                        rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        "…",
                                        FontId::proportional(TEXT_SIZE),
                                        tone::TEXT_MUTED,
                                    );
                                    Popup::menu(&resp).show(|ui| {
                                        for (id, name, _) in &crumbs[range.clone()] {
                                            if ui.button(name).clicked() {
                                                actions.push(Action::Open(*id));
                                            }
                                        }
                                    });
                                }
                            }
                        }
                    });
                });
        });

    for a in actions {
        match a {
            Action::Open(id) => app.open_board(id),
            Action::Up => app.go_up(),
            Action::ShowProjects => app.show_projects = true,
            Action::Nest(id, into) => nest_board(app, id, into),
        }
    }
}

/// Short slanted hairline between crumbs (drawn, not a text glyph).
fn separator(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(SEP_W, H), Sense::hover());
    let c = rect.center();
    // ponytail: #D4D4D8 for a decorative divider (not text).
    ui.painter().line_segment(
        [pos2(c.x + 2.5, c.y - 6.0), pos2(c.x - 2.5, c.y + 6.0)],
        Stroke::new(1.0, Color32::from_rgb(0xD4, 0xD4, 0xD8)),
    );
}

fn crumb(
    ui: &mut egui::Ui,
    id: BoardId,
    name: &str,
    icon: Icon,
    font: FontId,
    current: bool,
    width: f32,
) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(vec2(width, H), Sense::hover());
    let sense = if current { Sense::hover() } else { Sense::click() };
    let resp = ui.interact(rect, Id::unique(("fc-crumb", id)), sense);
    let dropping = resp.dnd_hover_payload::<BoardDrag>().is_some();
    if dropping {
        ui.painter().rect_filled(rect, 6.0, tone::ACCENT_SOFT);
        ui.painter().rect_stroke(rect, 6.0, Stroke::new(1.0, tone::ACCENT), StrokeKind::Inside);
    } else if !current && resp.hovered() {
        ui.painter().rect_filled(rect, 6.0, tone::HOVER);
    }
    let color = if current { tone::TEXT } else { tone::TEXT_MUTED };
    let icon_rect = Rect::from_min_size(pos2(rect.left() + PAD_L, rect.center().y - CRUMB_ICON * 0.5), vec2(CRUMB_ICON, CRUMB_ICON));
    icons::paint(ui.painter(), icon_rect, icon, tone::TEXT_MUTED);
    let text_x = icon_rect.right() + PAD_MID;
    let galley = truncated(ui, name, font, color, rect.right() - PAD_R - text_x);
    let truncated_name = galley.elided;
    ui.painter().galley(pos2(text_x, rect.center().y - galley.size().y * 0.5), galley, color);
    if truncated_name { resp.on_hover_text(name) } else { resp }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits_everything_when_there_is_room() {
        assert_eq!(fit_crumbs(&[80.0, 80.0, 80.0], 1000.0), vec![Slot::Crumb(0), Slot::Crumb(1), Slot::Crumb(2)]);
        assert_eq!(fit_crumbs(&[800.0, 800.0], 100.0), vec![Slot::Crumb(0), Slot::Crumb(1)]);
    }

    #[test]
    fn hides_middle_crumbs_from_the_left() {
        let w = [100.0, 100.0, 100.0, 100.0, 100.0];
        // all five: 500 + 4 sep = 548. Hiding 1..2: 100 + 28 + 300 + 4 sep = 476.
        assert_eq!(
            fit_crumbs(&w, 480.0),
            vec![Slot::Crumb(0), Slot::Ellipsis(1..2), Slot::Crumb(2), Slot::Crumb(3), Slot::Crumb(4)]
        );
        // Nothing fits: first … last.
        assert_eq!(fit_crumbs(&w, 10.0), vec![Slot::Crumb(0), Slot::Ellipsis(1..4), Slot::Crumb(4)]);
    }
}
