//! The gradient bar of a gradient fill (kit G-07, Figma's): the gradient painted in a bar and one handle under it per
//! stop. Press a handle to select its stop and drag it along the bar; press the bar between handles to add a stop
//! there, coloured as the gradient is at that point. The bar edits a copy of the stops and says when they changed;
//! the caller sends them in one `paint_update`.
//!
//! The list stays sorted while a handle is dragged (the stop swaps places with the one it passes, taking its
//! variable along), so the selected index follows the stop and the canvas never reads an unsorted list.

use crate::theme;
use crate::widgets;
use eframe::egui::{self, Color32, Mesh, Rect, Sense, Shape, Stroke, StrokeKind, pos2, vec2};
use fc_core::paint::{GradientStop, MAX_STOPS, MIN_STOPS, gradient_color};

/// Height of the painted bar, then the gap and the handles under it (screen points, on the 4 px grid).
const BAR_HEIGHT: f32 = 16.0;
const HANDLE_GAP: f32 = 4.0;
const HANDLE_SIZE: f32 = 12.0;
/// The bar is painted as this many strips, each with a colour at both ends; the colour changes between them.
const BAR_STRIPS: usize = 48;
/// How near a press must be to a handle to grab it (screen points).
const GRAB_REACH: f32 = 8.0;

/// Draws the bar and edits `stops` and the `selected` stop. Returns whether the stops changed.
pub(crate) fn gradient_bar(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    stops: &mut Vec<GradientStop>,
    selected: &mut usize,
) -> bool {
    let width = ui.available_width();
    let size = vec2(width, BAR_HEIGHT + HANDLE_GAP + HANDLE_SIZE);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let bar = Rect::from_min_size(rect.min, vec2(width, BAR_HEIGHT));
    let dragged_id = ui.make_persistent_id(id);
    let mut dragged: Option<usize> = ui.data(|data| data.get_temp(dragged_id));
    let mut is_changed = false;
    let pointer = ui.input(|input| input.pointer.interact_pos());
    let at_of = |x: f32| ((x - bar.left()) / bar.width().max(1.0)).clamp(0.0, 1.0);
    let is_press = response.hovered() && ui.input(|input| input.pointer.primary_pressed());
    if is_press && let Some(pointer) = pointer {
        let reach = GRAB_REACH / bar.width().max(1.0);
        dragged = nearest_stop(stops, at_of(pointer.x), reach).or_else(|| {
            is_changed = true;
            insert_stop(stops, at_of(pointer.x))
        });
        if let Some(index) = dragged {
            *selected = index;
        }
    }
    if let Some(index) = dragged {
        if !ui.input(|input| input.pointer.primary_down()) {
            dragged = None;
        } else if let Some(pointer) = pointer.filter(|_| !is_press) {
            // A press only grabs; the stop moves once the pointer does, not by the distance to its centre.
            let at = at_of(pointer.x);
            if stops.get(index).is_some_and(|stop| stop.at != at) {
                let moved = move_stop(stops, index, at);
                *selected = moved;
                dragged = Some(moved);
                is_changed = true;
            }
        }
    }
    ui.data_mut(|data| {
        match dragged {
            Some(index) => {
                data.insert_temp(dragged_id, index);
            }
            None => {
                data.remove::<usize>(dragged_id);
            }
        }
    });
    *selected = (*selected).min(stops.len().saturating_sub(1));
    if ui.is_rect_visible(rect) {
        paint_bar(ui, bar, stops);
        paint_handles(ui, bar, stops, *selected);
    }
    is_changed
}

fn paint_bar(ui: &egui::Ui, bar: Rect, stops: &[GradientStop]) {
    let painter = ui.painter();
    if stops.iter().any(|stop| stop.color.0[3] < u8::MAX) {
        widgets::paint_checkerboard(painter, bar);
    }
    let mut mesh = Mesh::default();
    for strip in 0..=BAR_STRIPS {
        let at = strip as f32 / BAR_STRIPS as f32;
        let [red, green, blue, alpha] = gradient_color(stops, at).0;
        let color = Color32::from_rgba_unmultiplied(red, green, blue, alpha);
        let x = bar.left() + at * bar.width();
        mesh.colored_vertex(pos2(x, bar.top()), color);
        mesh.colored_vertex(pos2(x, bar.bottom()), color);
        if strip > 0 {
            let last = mesh.vertices.len() as u32;
            mesh.add_triangle(last - 4, last - 3, last - 2);
            mesh.add_triangle(last - 3, last - 1, last - 2);
        }
    }
    painter.add(mesh);
    painter.rect_stroke(bar, 0.0, Stroke::new(1.0, theme::border_strong()), StrokeKind::Inside);
}

fn paint_handles(ui: &egui::Ui, bar: Rect, stops: &[GradientStop], selected: usize) {
    let painter = ui.painter();
    let top = bar.bottom() + HANDLE_GAP;
    // The selected handle is painted last so it sits over its neighbours.
    let order = (0..stops.len()).filter(|index| *index != selected).chain((selected < stops.len()).then_some(selected));
    for index in order {
        let stop = &stops[index];
        let center_x = bar.left() + stop.at * bar.width();
        let min = pos2(center_x - HANDLE_SIZE / 2.0, top);
        let rect = Rect::from_min_size(min, vec2(HANDLE_SIZE, HANDLE_SIZE));
        let [red, green, blue, alpha] = stop.color.0;
        let color = Color32::from_rgba_unmultiplied(red, green, blue, alpha);
        widgets::paint_color_chip(painter, rect, color, theme::bg_panel());
        let outline = if index == selected {
            Stroke::new(2.0, theme::accent())
        } else {
            Stroke::new(1.0, theme::border_strong())
        };
        painter.add(Shape::rect_stroke(rect, theme::RADIUS_SM, outline, StrokeKind::Outside));
    }
}

/// The stop within `reach` (0 to 1 along the bar) of `at`, the nearest one.
pub(super) fn nearest_stop(stops: &[GradientStop], at: f32, reach: f32) -> Option<usize> {
    stops
        .iter()
        .enumerate()
        .map(|(index, stop)| (index, (stop.at - at).abs()))
        .filter(|(_, distance)| *distance <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(index, _)| index)
}

/// Adds a stop at `at`, in order, coloured as the gradient is there. The index it got, or `None` at the stop limit.
pub(super) fn insert_stop(stops: &mut Vec<GradientStop>, at: f32) -> Option<usize> {
    if stops.len() >= MAX_STOPS {
        return None;
    }
    let color = gradient_color(stops, at);
    let index = stops.iter().position(|stop| stop.at > at).unwrap_or(stops.len());
    stops.insert(index, GradientStop::new(at, color));
    Some(index)
}

/// Moves stop `index` to `at`, swapping it past the stops it crosses. The index it ends at.
pub(super) fn move_stop(stops: &mut [GradientStop], index: usize, at: f32) -> usize {
    stops[index].at = at;
    let mut index = index;
    while index > 0 && stops[index - 1].at > at {
        stops.swap(index - 1, index);
        index -= 1;
    }
    while index + 1 < stops.len() && stops[index + 1].at < at {
        stops.swap(index, index + 1);
        index += 1;
    }
    index
}

/// Removes stop `index` unless that would leave fewer than a gradient needs. Whether it did.
pub(super) fn remove_stop(stops: &mut Vec<GradientStop>, index: usize) -> bool {
    if stops.len() <= MIN_STOPS || index >= stops.len() {
        return false;
    }
    stops.remove(index);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::Rgba;

    fn black_to_white() -> Vec<GradientStop> {
        vec![GradientStop::new(0.0, Rgba::rgb(0, 0, 0)), GradientStop::new(1.0, Rgba::rgb(255, 255, 255))]
    }

    #[test]
    fn a_new_stop_goes_in_order_with_the_colour_the_gradient_has_there() {
        let mut stops = black_to_white();
        assert_eq!(insert_stop(&mut stops, 0.5), Some(1));
        assert_eq!(stops[1].color, Rgba([128, 128, 128, 255]));
        assert_eq!(insert_stop(&mut stops, 0.25), Some(1));
        assert_eq!(stops.iter().map(|stop| stop.at).collect::<Vec<_>>(), [0.0, 0.25, 0.5, 1.0]);
    }

    #[test]
    fn the_stop_limit_and_the_minimum_hold() {
        let mut stops = black_to_white();
        for step in 1..MAX_STOPS {
            insert_stop(&mut stops, step as f32 / MAX_STOPS as f32);
        }
        assert_eq!(stops.len(), MAX_STOPS);
        assert_eq!(insert_stop(&mut stops, 0.99), None);
        let mut two = black_to_white();
        assert!(!remove_stop(&mut two, 0));
        assert!(remove_stop(&mut stops, 3));
        assert_eq!(stops.len(), MAX_STOPS - 1);
    }

    #[test]
    fn a_dragged_stop_passes_its_neighbours_and_keeps_its_variable() {
        let mut stops = black_to_white();
        insert_stop(&mut stops, 0.5);
        stops[2].variable = Some("brand".into());
        assert_eq!(move_stop(&mut stops, 2, 0.25), 1, "the last stop passes the middle one");
        assert_eq!(stops[1].variable.as_deref(), Some("brand"), "and takes its variable along");
        assert!(stops.windows(2).all(|pair| pair[0].at <= pair[1].at));
        assert_eq!(move_stop(&mut stops, 1, 0.75), 2, "and back again");
        assert_eq!(stops[2].variable.as_deref(), Some("brand"));
    }

    /// Runs the bar in a 200 px wide box at (10, 10) for one frame with `events`; the bar spans x 10 to 210.
    fn bar_frame(
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        stops: &mut Vec<GradientStop>,
        selected: &mut usize,
    ) -> bool {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 200.0));
        let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
        let mut is_changed = false;
        let mut output = ctx.run_ui(input, |ui| {
            let area = Rect::from_min_size(pos2(10.0, 10.0), vec2(200.0, 40.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
                is_changed = gradient_bar(ui, "test-bar", stops, selected);
            });
        });
        output.textures_delta.clear();
        is_changed
    }

    fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
        let modifiers = egui::Modifiers::NONE;
        egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers }
    }

    #[test]
    fn pressing_the_bar_adds_a_stop_dragging_moves_it_and_a_press_on_a_handle_only_selects() {
        let ctx = egui::Context::default();
        let mut stops = black_to_white();
        stops[1].variable = Some("brand".into());
        let mut selected = 0;
        let middle = pos2(110.0, 18.0);
        bar_frame(&ctx, vec![egui::Event::PointerMoved(middle)], &mut stops, &mut selected);
        let added = bar_frame(&ctx, vec![button(middle, true)], &mut stops, &mut selected);
        assert!(added);
        assert_eq!((stops.len(), selected), (3, 1));
        assert!((stops[1].at - 0.5).abs() < 0.01, "{}", stops[1].at);
        let to_three_quarters = pos2(160.0, 18.0);
        let moved = bar_frame(&ctx, vec![egui::Event::PointerMoved(to_three_quarters)], &mut stops, &mut selected);
        assert!(moved);
        assert!((stops[1].at - 0.75).abs() < 0.01, "{}", stops[1].at);
        bar_frame(&ctx, vec![button(to_three_quarters, false)], &mut stops, &mut selected);
        // Past the last stop: the dragged one swaps places with it and keeps being the selected one.
        let last_handle = pos2(210.0, 36.0);
        bar_frame(&ctx, vec![egui::Event::PointerMoved(last_handle)], &mut stops, &mut selected);
        bar_frame(&ctx, vec![button(last_handle, true)], &mut stops, &mut selected);
        assert_eq!(selected, 2, "the press grabbed the last stop");
        assert_eq!(stops.len(), 3, "and added none");
        assert_eq!(stops[2].variable.as_deref(), Some("brand"));
        bar_frame(&ctx, vec![button(last_handle, false)], &mut stops, &mut selected);
    }

    #[test]
    fn a_press_grabs_the_nearest_stop_within_reach_only() {
        let stops = black_to_white();
        assert_eq!(nearest_stop(&stops, 0.03, 0.05), Some(0));
        assert_eq!(nearest_stop(&stops, 0.97, 0.05), Some(1));
        assert_eq!(nearest_stop(&stops, 0.5, 0.05), None);
    }
}
