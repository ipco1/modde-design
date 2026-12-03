//! Drag a row of a list to another place: the Slides panel and the sidebar's Favourites section.
//!
//! The list draws its rows one under the other, all [`row_height`](drive) tall with no gap, and starts a drag when a
//! row's `drag_started()` fires (`*dragging = Some(row)`). Each frame after the rows, [`drive`] paints the line where
//! the dragged row will land and, when the pointer is let go over the list, says which row it goes in front of. Letting
//! go anywhere else, or pressing Escape, cancels. The caller turns a [`RowMove`] into its own `Command`: the model
//! says "in front of that row", never a position, so it lands right even if the list changed meanwhile.

use crate::theme;
use eframe::egui::{self, Pos2, Rect, Stroke, Ui, pos2};

/// Thickness of the line that shows where a dragged row will land (screen points).
const DROP_LINE_WIDTH: f32 = 2.0;

/// Where a finished drag puts the dragged row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowMove<T> {
    pub row: T,
    /// The row it goes in front of; `None` puts it last.
    pub before: Option<T>,
}

/// Follows a drag of a row of `order` (the rows' keys, top to bottom) for this frame. `list_top` is the top of the
/// first row on screen and `row_height` the height of every row. Paints the drop line while the pointer is over the
/// list. Ends the drag (`*dragging = None`) when the pointer is let go or Escape is pressed, and returns the move
/// when the row would end up somewhere else.
pub fn drive<T: Copy + PartialEq>(
    ui: &Ui,
    dragging: &mut Option<T>,
    list_top: Option<f32>,
    row_height: f32,
    order: &[T],
) -> Option<RowMove<T>> {
    let (Some(list_top), Some(dragged)) = (list_top, *dragging) else { return None };
    let (is_released, is_down) = ui.input(|input| (input.pointer.any_released(), input.pointer.any_down()));
    // A button let go where the window never heard of it (the pointer left) ends the drag too: otherwise the next
    // unrelated release over the list would move the row.
    if ui.input(|input| input.key_pressed(egui::Key::Escape)) || !(is_released || is_down) {
        *dragging = None;
        return None;
    }
    // Only a pointer over the list lands the row; letting go anywhere else cancels the drag.
    let pointer = ui.input(|input| input.pointer.interact_pos());
    let slot = landing_slot(pointer, ui.clip_rect(), list_top, row_height, order.len());
    if let Some(slot) = slot {
        paint_drop_line(ui, list_top, row_height, slot);
    }
    if !is_released {
        return None;
    }
    *dragging = None;
    let before = slot.and_then(|slot| move_target(order, dragged, slot))?;
    Some(RowMove { row: dragged, before })
}

/// The gap a pointer lands a dragged row in, or `None` when it is outside the `list` rect (letting go there cancels).
pub fn landing_slot(pointer: Option<Pos2>, list: Rect, list_top: f32, row_height: f32, count: usize) -> Option<usize> {
    let pointer = pointer.filter(|pointer| list.contains(*pointer))?;
    Some(drop_slot(pointer.y, list_top, row_height, count))
}

/// The gap a pointer at height `pointer_y` is closest to: 0 above the first row, `count` under the last.
pub fn drop_slot(pointer_y: f32, list_top: f32, row_height: f32, count: usize) -> usize {
    let rows_down = (pointer_y - list_top) / row_height;
    let slot = (rows_down + 0.5).floor().max(0.0) as usize;
    slot.min(count)
}

/// What to send for dropping `dragged` into gap `slot` of `order`: `None` when it would stay where it is, else
/// `Some(before)` with the row it goes in front of (`None` inside: the end).
pub fn move_target<T: Copy + PartialEq>(order: &[T], dragged: T, slot: usize) -> Option<Option<T>> {
    let current = order.iter().position(|row| *row == dragged)?;
    if slot == current || slot == current + 1 {
        return None;
    }
    Some(order.get(slot).copied())
}

/// A line between two rows (or above the first, under the last) where the dragged row will land.
fn paint_drop_line(ui: &Ui, list_top: f32, row_height: f32, slot: usize) {
    let y = list_top + slot as f32 * row_height;
    let clip = ui.clip_rect();
    let line = [pos2(clip.left(), y), pos2(clip.right(), y)];
    ui.painter().line_segment(line, Stroke::new(DROP_LINE_WIDTH, theme::accent()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

    const ROW: f32 = 32.0;

    #[test]
    fn the_pointer_picks_the_nearest_gap_between_rows() {
        let top = 100.0;
        assert_eq!(drop_slot(top - 50.0, top, ROW, 4), 0, "above the list");
        assert_eq!(drop_slot(top + ROW * 0.4, top, ROW, 4), 0);
        assert_eq!(drop_slot(top + ROW * 0.6, top, ROW, 4), 1);
        assert_eq!(drop_slot(top + ROW * 3.6, top, ROW, 4), 4, "under the last row");
        assert_eq!(drop_slot(top + ROW * 99.0, top, ROW, 4), 4);
    }

    #[test]
    fn a_drop_outside_the_list_has_no_slot_so_the_row_stays_where_it_was() {
        let list = Rect::from_min_size(pos2(16.0, 100.0), vec2(248.0, ROW * 4.0));
        let inside = pos2(40.0, 100.0 + ROW * 2.6);
        assert_eq!(landing_slot(Some(inside), list, 100.0, ROW, 4), Some(3));
        for outside in [pos2(600.0, 150.0), pos2(40.0, 20.0), pos2(40.0, 400.0)] {
            assert_eq!(landing_slot(Some(outside), list, 100.0, ROW, 4), None, "{outside:?}");
        }
        assert_eq!(landing_slot(None, list, 100.0, ROW, 4), None, "the pointer left the window");
    }

    #[test]
    fn dropping_a_row_where_it_is_sends_nothing_and_elsewhere_names_what_follows_it() {
        let order = [10, 11, 12, 13];
        assert_eq!(move_target(&order, 11, 1), None);
        assert_eq!(move_target(&order, 11, 2), None);
        assert_eq!(move_target(&order, 11, 0), Some(Some(10)));
        assert_eq!(move_target(&order, 11, 3), Some(Some(13)));
        assert_eq!(move_target(&order, 11, 4), Some(None), "the end");
        assert_eq!(move_target(&order, 99, 0), None, "a row that isn't in the list");
    }

    /// What the pointer's button does in a test frame.
    #[derive(Clone, Copy)]
    enum Hold {
        /// Never pressed: a drag whose button went up unheard.
        NoButton,
        /// Pressed and still down.
        ButtonDown,
        /// Pressed and let go in this frame.
        Released,
    }

    /// One frame with the pointer at `pointer` and `hold` of its button (and Escape, when asked), with `dragging`
    /// set before it. The list's rows are shown through a clip rect, as a scroll area's viewport does.
    fn frame_with(pointer: Pos2, hold: Hold, escape: bool, dragging: &mut Option<u32>) -> Option<RowMove<u32>> {
        let ctx = egui::Context::default();
        let mut events = vec![egui::Event::PointerMoved(pointer)];
        let (button, modifiers) = (egui::PointerButton::Primary, egui::Modifiers::NONE);
        if matches!(hold, Hold::ButtonDown | Hold::Released) {
            events.push(egui::Event::PointerButton { pos: pointer, button, pressed: true, modifiers });
        }
        if matches!(hold, Hold::Released) {
            events.push(egui::Event::PointerButton { pos: pointer, button, pressed: false, modifiers });
        }
        if escape {
            let key = egui::Key::Escape;
            events.push(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
        }
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 400.0));
        let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
        let list = Rect::from_min_size(pos2(16.0, 100.0), vec2(248.0, ROW * 4.0));
        let mut result = None;
        let mut output = ctx.run_ui(input, |ui| {
            ui.scope(|ui| {
                ui.set_clip_rect(list);
                result = drive(ui, dragging, Some(list.top()), ROW, &[1, 2, 3, 4]);
            });
        });
        output.textures_delta.clear();
        result
    }

    #[test]
    fn letting_go_over_the_list_moves_the_row_in_front_of_the_one_under_the_gap() {
        let mut dragging = Some(4);
        let moved = frame_with(pos2(40.0, 100.0 + ROW * 0.9), Hold::Released, false, &mut dragging);
        assert_eq!(moved, Some(RowMove { row: 4, before: Some(2) }));
        assert_eq!(dragging, None, "the drag is over");
    }

    #[test]
    fn dragging_without_letting_go_sends_nothing_and_keeps_the_drag() {
        let mut dragging = Some(4);
        assert_eq!(frame_with(pos2(40.0, 120.0), Hold::ButtonDown, false, &mut dragging), None);
        assert_eq!(dragging, Some(4));
    }

    #[test]
    fn a_drag_whose_button_went_up_unheard_ends_instead_of_waiting_for_the_next_release() {
        let mut dragging = Some(4);
        assert_eq!(frame_with(pos2(40.0, 120.0), Hold::NoButton, false, &mut dragging), None);
        assert_eq!(dragging, None);
    }

    #[test]
    fn escape_cancels_the_drag_and_so_does_letting_go_outside_the_list() {
        let mut dragging = Some(4);
        assert_eq!(frame_with(pos2(40.0, 120.0), Hold::Released, true, &mut dragging), None, "Escape");
        assert_eq!(dragging, None);
        let mut dragging = Some(4);
        assert_eq!(frame_with(pos2(390.0, 390.0), Hold::Released, false, &mut dragging), None, "outside the list");
        assert_eq!(dragging, None);
    }
}
