//! Where everything on a to-do card goes, in world units from the card's top-left corner. Pure arithmetic over the
//! list and the measured text heights, so painting, clicks, drops and the editor agree on every row.

use fc_core::kinds::TodoList;
use fc_core::kinds::todo::MAX_INDENT;
use fc_core::{V2, v2};
use std::ops::Range;

// ponytail: the card's sizes are my call on the 4 px grid (v3 has no to-do card); review with the design pass.
/// Space between the card's edge and its content, left and right.
pub const PAD_X: f32 = 12.0;
/// Space between the card's edge and its content, top and bottom.
pub const PAD_Y: f32 = 12.0;
pub const TITLE_HEIGHT: f32 = 24.0;
/// Space between the title row and the first task.
pub const TITLE_GAP: f32 = 4.0;
/// Height of one line of task text (the rich text body line height).
pub const LINE_HEIGHT: f32 = 20.0;
pub const CHECKBOX_SIZE: f32 = 16.0;
/// Space between a checkbox and its task's text.
pub const CHECKBOX_GAP: f32 = 8.0;
/// Width of one subtask level.
pub const INDENT_STEP: f32 = 20.0;
/// Space between two tasks.
pub const ROW_GAP: f32 = 4.0;
/// Height of the chips line under a task's text (due date, progress, assignees).
pub const CHIP_HEIGHT: f32 = 20.0;
/// Space between a task's text and its chips.
pub const CHIP_TOP_GAP: f32 = 4.0;
/// Centre of a task's drag handle, left of its checkbox at indent 0. It moves right with the indent.
pub const GRIP_CENTER_X: f32 = 8.0;
/// Side of the bin in the title row that deletes the done tasks (DR5.13.4).
pub const TRASH_SIZE: f32 = 16.0;
/// Task text is never narrower than this, however deep the indent or narrow the card.
const MIN_TEXT_WIDTH: f32 = 40.0;

/// Top-left corner of the bin, at the right end of the title row of a card `width` wide.
pub fn trash_min(width: f32) -> V2 {
    v2(width - PAD_X - TRASH_SIZE, PAD_Y + (TITLE_HEIGHT - TRASH_SIZE) * 0.5)
}

/// One task's place on the card.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TaskRow {
    pub top: f32,
    /// The whole row: text and chips.
    pub height: f32,
    /// Left of the checkbox.
    pub checkbox_x: f32,
    pub text_x: f32,
    pub text_width: f32,
    pub text_height: f32,
    pub has_chips: bool,
}

impl TaskRow {
    pub fn checkbox_min(&self) -> V2 {
        v2(self.checkbox_x, self.top + (LINE_HEIGHT - CHECKBOX_SIZE) * 0.5)
    }

    pub fn chips_top(&self) -> f32 {
        self.top + self.text_height + CHIP_TOP_GAP
    }

    pub fn grip_center(&self) -> V2 {
        v2(self.checkbox_x - PAD_X + GRIP_CENTER_X, self.top + LINE_HEIGHT * 0.5)
    }

    pub fn bottom(&self) -> f32 {
        self.top + self.height
    }
}

/// Every row of a list on a card of a given width.
#[derive(Clone, Debug, PartialEq)]
pub struct ListLayout {
    pub width: f32,
    /// One per task, in list order.
    pub rows: Vec<TaskRow>,
    /// Top of the first task (or of the "Add a task" line of an empty list).
    pub tasks_top: f32,
    /// The card's height: it grows to fit its tasks.
    pub height: f32,
}

/// What a point on the card is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Title,
    /// The task at this index.
    Task(usize),
    /// Below the last task.
    End,
}

impl ListLayout {
    /// Places the list's rows. `text_height(index)` is the measured height of a task's text at width
    /// `text_width(width, indent)`; it is never shorter than one line.
    pub fn new(
        list: &TodoList,
        width: f32,
        has_chips: impl Fn(usize) -> bool,
        text_height: impl Fn(usize) -> f32,
    ) -> Self {
        let tasks_top = PAD_Y + TITLE_HEIGHT + TITLE_GAP;
        let mut top = tasks_top;
        let mut rows = Vec::with_capacity(list.tasks.len());
        for (index, task) in list.tasks.iter().enumerate() {
            let checkbox_x = PAD_X + f32::from(task.indent) * INDENT_STEP;
            let text_height = text_height(index).max(LINE_HEIGHT);
            let has_chips = has_chips(index);
            let chips = if has_chips { CHIP_TOP_GAP + CHIP_HEIGHT } else { 0.0 };
            let row = TaskRow {
                top,
                height: text_height + chips,
                checkbox_x,
                text_x: checkbox_x + CHECKBOX_SIZE + CHECKBOX_GAP,
                text_width: text_width(width, task.indent),
                text_height,
                has_chips,
            };
            top = row.bottom() + ROW_GAP;
            rows.push(row);
        }
        // An empty list keeps one line for its "Add a task" hint.
        let content_bottom = rows.last().map_or(tasks_top + LINE_HEIGHT, TaskRow::bottom);
        ListLayout { width, rows, tasks_top, height: content_bottom + PAD_Y }
    }

    /// What `local` (from the card's top-left corner) is over.
    pub fn spot(&self, local: V2) -> Spot {
        if local.y < self.tasks_top - TITLE_GAP * 0.5 {
            return Spot::Title;
        }
        let row = self.rows.iter().position(|row| local.y < row.bottom() + ROW_GAP * 0.5);
        row.map_or(Spot::End, Spot::Task)
    }

    /// The task row whose height range holds `y`, gaps included.
    pub fn row_at_y(&self, y: f32) -> Option<usize> {
        match self.spot(v2(0.0, y)) {
            Spot::Task(index) => Some(index),
            Spot::Title | Spot::End => None,
        }
    }

    /// Height of the separator gap above row `row_index` (or below the last row), where a drop line goes.
    fn line_y(&self, row_index: usize) -> f32 {
        match (self.rows.get(row_index), self.rows.last()) {
            (Some(row), _) => row.top - ROW_GAP * 0.5,
            (None, Some(last)) => last.bottom() + ROW_GAP * 0.5,
            (None, None) => self.tasks_top,
        }
    }
}

/// Width of the text of a task at `indent` on a card of `width`.
pub fn text_width(width: f32, indent: u8) -> f32 {
    let text_x = PAD_X + f32::from(indent) * INDENT_STEP + CHECKBOX_SIZE + CHECKBOX_GAP;
    (width - text_x - PAD_X).max(MIN_TEXT_WIDTH)
}

/// Where a dragged task would land, and where to draw the line that shows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropSlot {
    /// Position for `todo_task_move` (counted with the moved tasks taken out) or `todo_task_transfer`.
    pub index: usize,
    pub indent: u8,
    /// The drop line, from the card's top-left corner.
    pub line_start: V2,
}

/// The slot under `local` on a list laid out as `layout`. `moving` is the range of the dragged task and its
/// subtasks when they come from this same list; dropping inside that range leaves them where they are. The level
/// follows the pointer's x (drag right to make a subtask), at most one under the task above.
pub fn drop_slot(list: &TodoList, layout: &ListLayout, local: V2, moving: Option<Range<usize>>) -> DropSlot {
    let above_middle = |row: &TaskRow| local.y < row.top + row.height * 0.5;
    let mut row_index = layout.rows.iter().position(above_middle).unwrap_or(layout.rows.len());
    let mut index = row_index;
    if let Some(range) = &moving {
        if range.contains(&row_index) || row_index == range.end {
            row_index = range.start;
        }
        index = if row_index > range.start { row_index - range.len() } else { row_index };
    }
    let is_moved = |task_index: &usize| moving.as_ref().is_some_and(|range| range.contains(task_index));
    let above = (0..row_index).rev().find(|task_index| !is_moved(task_index));
    let deepest = above.map_or(0, |task_index| (list.tasks[task_index].indent + 1).min(MAX_INDENT));
    let levels = ((local.x - GRIP_CENTER_X) / INDENT_STEP).round().clamp(0.0, f32::from(deepest));
    let indent = u8::try_from(levels as i64).unwrap_or(0);
    let line_start = v2(PAD_X + f32::from(indent) * INDENT_STEP, layout.line_y(row_index));
    DropSlot { index, indent, line_start }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::kinds::Task;

    fn list(indents: &[u8]) -> TodoList {
        let tasks = indents.iter().map(|indent| Task { indent: *indent, ..Default::default() }).collect();
        TodoList { title: String::new(), tasks }
    }

    fn one_line(list: &TodoList) -> ListLayout {
        ListLayout::new(list, 260.0, |_| false, |_| LINE_HEIGHT)
    }

    #[test]
    fn rows_stack_under_the_title_and_the_card_grows_to_fit_them() {
        let tasks = list(&[0, 1, 0]);
        let text_height = |index: usize| if index == 2 { 40.0 } else { 10.0 };
        let layout = ListLayout::new(&tasks, 260.0, |index| index == 1, text_height);
        let tops: Vec<f32> = layout.rows.iter().map(|row| row.top).collect();
        assert_eq!(tops, [40.0, 64.0, 112.0]);
        assert_eq!(layout.rows[1].height, LINE_HEIGHT + CHIP_TOP_GAP + CHIP_HEIGHT, "short text keeps one line");
        assert_eq!(layout.rows[1].checkbox_x, PAD_X + INDENT_STEP);
        assert_eq!(layout.height, 112.0 + 40.0 + PAD_Y);
        assert_eq!(one_line(&list(&[])).height, 40.0 + LINE_HEIGHT + PAD_Y, "an empty list keeps its hint line");
    }

    #[test]
    fn a_point_is_over_the_title_a_task_or_the_end() {
        let layout = one_line(&list(&[0, 0]));
        assert_eq!(layout.spot(v2(50.0, 20.0)), Spot::Title);
        assert_eq!(layout.spot(v2(50.0, 45.0)), Spot::Task(0));
        assert_eq!(layout.spot(v2(50.0, 63.0)), Spot::Task(1), "the gap belongs to the nearest row");
        assert_eq!(layout.spot(v2(50.0, 90.0)), Spot::End);
    }

    #[test]
    fn deep_indents_keep_a_minimum_text_width() {
        assert_eq!(text_width(260.0, 0), 260.0 - (PAD_X + CHECKBOX_SIZE + CHECKBOX_GAP) - PAD_X);
        assert_eq!(text_width(120.0, 4), MIN_TEXT_WIDTH);
    }

    #[test]
    fn dropping_inside_its_own_subtree_leaves_a_task_where_it_is() {
        let tasks = list(&[0, 1, 0]);
        let layout = one_line(&tasks);
        let on_its_subtask = drop_slot(&tasks, &layout, v2(GRIP_CENTER_X, 66.0), Some(0..2));
        assert_eq!((on_its_subtask.index, on_its_subtask.indent), (0, 0));
        let at_the_end = drop_slot(&tasks, &layout, v2(GRIP_CENTER_X, 200.0), Some(0..2));
        assert_eq!(at_the_end.index, 1, "after the last task, counted without the two moved ones");
        assert_eq!(at_the_end.line_start.y, layout.rows[2].bottom() + ROW_GAP * 0.5);
    }

    #[test]
    fn dragging_right_nests_at_most_one_level_under_the_task_above() {
        let tasks = list(&[0, 0]);
        let layout = one_line(&tasks);
        let far_right = drop_slot(&tasks, &layout, v2(GRIP_CENTER_X + INDENT_STEP * 3.0, 200.0), None);
        assert_eq!((far_right.index, far_right.indent), (2, 1));
        assert_eq!(far_right.line_start.x, PAD_X + INDENT_STEP);
        let at_the_top = drop_slot(&tasks, &layout, v2(GRIP_CENTER_X + INDENT_STEP * 3.0, 0.0), None);
        assert_eq!((at_the_top.index, at_the_top.indent), (0, 0), "nothing above to nest under");
    }
}
