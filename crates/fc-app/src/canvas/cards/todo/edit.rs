//! Editing a to-do list in place (DR5.13.1–DR5.13.3): a task's text with the rich text editor, the title with a
//! one-line field, and the list keys that work on tasks instead of text.
//!
//! Keys while a task is edited:
//! - Enter adds a task under it and moves there; Enter on an empty task deletes it and leaves the list.
//! - Tab and Shift+Tab change the task's level (at most one under the task above).
//! - Backspace on an empty task deletes it and moves to the task above.
//!
//! Enter in the title goes to the first task (adding one to an empty list), and fills in the suggested title when
//! the field is empty.

use super::layout::{PAD_X, PAD_Y, Spot, TITLE_HEIGHT, TaskRow};
use super::measure::{measure, task_look};
use crate::canvas::rich_card::RichContext;
use super::{TITLE_FONT, TITLE_PLACEHOLDER};
use crate::canvas::Part;
use crate::canvas::cards::PartEdit;
use crate::canvas::paint::Fonts;
use crate::richtext::editor::RichEditor;
use crate::richtext::layout::LayoutParams;
use crate::theme::{self, vec};
use eframe::egui::{self, Event, Key, Modifiers, Rect, UiBuilder};
use fc_core::ids::TaskId;
use fc_core::kinds::TodoList;
use fc_core::kinds::todo::{TodoCommand, TodoTaskAdd, TodoTaskDelete, TodoTaskUpdate, TodoUpdate};
use fc_core::{Command, V2, v2};

/// `Part::aspect` of a task's text; `Part::id` is the task's id.
pub const TASK_ASPECT: u64 = 0;
/// `Part::aspect` of the list's title.
pub const TITLE_ASPECT: u64 = 1;
/// `Part::aspect` of a double-click to resolve: `Part::id` holds the clicked point. `Card::double_click` gets no
/// egui context to measure rows with, so the first editing frame finds what was clicked.
pub const AT_POINT_ASPECT: u64 = 2;

pub fn task_part(task: TaskId) -> Part {
    Part { id: task.0, aspect: TASK_ASPECT }
}

pub fn title_part() -> Part {
    Part { id: 0, aspect: TITLE_ASPECT }
}

/// The part for a double-click at `local` (world units from the card's top-left corner).
pub fn at_point_part(local: V2) -> Part {
    let id = (u64::from(local.x.to_bits()) << 32) | u64::from(local.y.to_bits());
    Part { id, aspect: AT_POINT_ASPECT }
}

fn point_of(part: Part) -> V2 {
    let x = f32::from_bits((part.id >> 32) as u32);
    let y = f32::from_bits((part.id & u64::from(u32::MAX)) as u32);
    v2(x, y)
}

/// One frame of editing `edit.part` of `list`. `None` ends editing (or moves it, with `next_part`).
pub fn edit_part(ui: &mut egui::Ui, list: &TodoList, edit: PartEdit<'_>) -> Option<egui::Response> {
    match edit.part.aspect {
        TASK_ASPECT => edit_task(ui, list, edit),
        TITLE_ASPECT => Some(edit_title(ui, list, edit)),
        AT_POINT_ASPECT => {
            resolve_point(ui, list, edit);
            None
        }
        _ => None,
    }
}

/// What a double-click hit: the title, a task, or the space under the last task (which adds a task).
fn resolve_point(ui: &egui::Ui, list: &TodoList, edit: PartEdit<'_>) {
    let context = RichContext::for_board(ui.ctx(), edit.ws, edit.board);
    let layout = measure(ui.ctx(), list, edit.card.width() / edit.scale, &context);
    *edit.next_part = match layout.spot(point_of(edit.part)) {
        Spot::Title => Some(title_part()),
        Spot::Task(index) => Some(task_part(list.tasks[index].id)),
        Spot::End => {
            let add = task_add(&edit);
            edit.commands.push(Command::Todo(TodoCommand::TaskAdd(add)));
            Some(task_part(list.next_task_id()))
        }
    };
}

/// A key that acts on the list rather than on the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ListKey {
    Enter,
    Indent,
    Outdent,
    BackspaceOnEmpty,
}

/// What a list key does to the task at `index`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyPlan {
    /// Add a task at `index` with this level and edit it.
    Add { index: usize, indent: u8 },
    /// Delete the (empty) task and stop editing.
    Leave,
    SetIndent(u8),
    /// Delete the (empty) task and edit this one, if any.
    DeleteAndEdit(Option<TaskId>),
    Nothing,
}

fn plan_key(list: &TodoList, index: usize, key: ListKey, is_empty: bool) -> KeyPlan {
    let task = &list.tasks[index];
    match key {
        ListKey::Enter if is_empty => KeyPlan::Leave,
        ListKey::Enter => {
            // Under a task with subtasks, the new task becomes its first subtask, as in an outline.
            let next_indent = list.tasks.get(index + 1).map_or(0, |next| next.indent);
            let indent = if next_indent > task.indent { task.indent + 1 } else { task.indent };
            KeyPlan::Add { index: index + 1, indent }
        }
        ListKey::Indent => {
            let deepest = list.deepest_indent_at(index);
            if task.indent < deepest { KeyPlan::SetIndent(task.indent + 1) } else { KeyPlan::Nothing }
        }
        ListKey::Outdent => match task.indent.checked_sub(1) {
            Some(indent) => KeyPlan::SetIndent(indent),
            None => KeyPlan::Nothing,
        },
        ListKey::BackspaceOnEmpty => {
            let above = index.checked_sub(1).map(|above| list.tasks[above].id);
            KeyPlan::DeleteAndEdit(above)
        }
    }
}

fn edit_task(ui: &mut egui::Ui, list: &TodoList, mut edit: PartEdit<'_>) -> Option<egui::Response> {
    let task_id = TaskId(edit.part.id);
    let index = list.position(task_id)?;
    let task = &list.tasks[index];
    if !edit.is_loaded {
        edit.buffer.clone_from(&task.text);
    }
    let editor_id = egui::Id::unique(("fc-todo-task-editor", edit.item.id, task_id.0));
    if ui.memory(|memory| memory.has_focus(editor_id))
        && let Some(key) = take_list_key(ui, edit.buffer.is_empty())
    {
        let plan = plan_key(list, index, key, edit.buffer.is_empty());
        if apply_key(list, index, plan, &mut edit) {
            return None;
        }
    }
    let context = RichContext::for_board(ui.ctx(), edit.ws, edit.board);
    let layout = measure(ui.ctx(), list, edit.card.width() / edit.scale, &context);
    let row = layout.rows[index];
    let params = LayoutParams { width: row.text_width, scale: edit.scale, look: task_look(task.is_done, &context) };
    let area = text_area(&edit, &row);
    let editor = RichEditor::new(editor_id, &mut *edit.buffer, params).hint("Task");
    let output = ui.scope_builder(UiBuilder::new().max_rect(area), |ui| editor.show(ui)).inner;
    if *edit.buffer != task.text {
        let update = TodoTaskUpdate { text: Some(edit.buffer.clone()), ..task_update(&edit, task_id) };
        edit.commands.push(Command::Todo(TodoCommand::TaskUpdate(update)));
    }
    Some(output.response)
}

/// Pushes what a list key does. Returns whether editing ends this frame (without moving to another part).
fn apply_key(list: &TodoList, index: usize, plan: KeyPlan, edit: &mut PartEdit<'_>) -> bool {
    let task_id = list.tasks[index].id;
    let delete = || {
        let delete = TodoTaskDelete { board: edit.board, item: edit.item.id, tasks: vec![task_id] };
        Command::Todo(TodoCommand::TaskDelete(delete))
    };
    match plan {
        KeyPlan::Add { index, indent } => {
            let add = TodoTaskAdd { index: Some(index), indent, ..task_add(edit) };
            edit.commands.push(Command::Todo(TodoCommand::TaskAdd(add)));
            *edit.next_part = Some(task_part(list.next_task_id()));
            true
        }
        KeyPlan::Leave => {
            edit.commands.push(delete());
            true
        }
        KeyPlan::SetIndent(indent) => {
            let update = TodoTaskUpdate { indent: Some(indent), ..task_update(edit, task_id) };
            edit.commands.push(Command::Todo(TodoCommand::TaskUpdate(update)));
            false
        }
        KeyPlan::DeleteAndEdit(above) => {
            edit.commands.push(delete());
            *edit.next_part = above.map(task_part);
            true
        }
        KeyPlan::Nothing => false,
    }
}

fn task_add(edit: &PartEdit<'_>) -> TodoTaskAdd {
    TodoTaskAdd { board: edit.board, item: edit.item.id, ..Default::default() }
}

fn task_update(edit: &PartEdit<'_>, task: TaskId) -> TodoTaskUpdate {
    TodoTaskUpdate { board: edit.board, item: edit.item.id, task, ..Default::default() }
}

/// The task's text box on screen.
fn text_area(edit: &PartEdit<'_>, row: &TaskRow) -> Rect {
    let min = edit.card.min + vec(v2(row.text_x, row.top)) * edit.scale;
    Rect::from_min_size(min, vec(v2(row.text_width, row.height)) * edit.scale)
}

/// Takes the first list key out of this frame's input, so the text editor doesn't also act on it. Modifiers must
/// match exactly: Shift+Enter stays a line break inside the task.
fn take_list_key(ui: &mut egui::Ui, is_empty: bool) -> Option<ListKey> {
    ui.input_mut(|input| {
        let position = input.events.iter().position(|event| list_key(event, is_empty).is_some())?;
        list_key(&input.events.remove(position), is_empty)
    })
}

fn list_key(event: &Event, is_empty: bool) -> Option<ListKey> {
    let Event::Key { key, pressed: true, modifiers, .. } = event else { return None };
    match (*key, *modifiers) {
        (Key::Enter, Modifiers::NONE) => Some(ListKey::Enter),
        (Key::Tab, Modifiers::NONE) => Some(ListKey::Indent),
        (Key::Tab, Modifiers::SHIFT) => Some(ListKey::Outdent),
        (Key::Backspace, Modifiers::NONE) if is_empty => Some(ListKey::BackspaceOnEmpty),
        _ => None,
    }
}

fn edit_title(ui: &mut egui::Ui, list: &TodoList, mut edit: PartEdit<'_>) -> egui::Response {
    if !edit.is_loaded {
        edit.buffer.clone_from(&list.title);
    }
    let suggestion = if crate::prefs::helpers().suggests_todo_title { list.suggested_title() } else { None };
    let hint = suggestion.as_deref().unwrap_or(TITLE_PLACEHOLDER);
    let font_size = TITLE_FONT * edit.scale;
    let title_width = edit.card.width() / edit.scale - PAD_X * 2.0;
    let min = edit.card.min + vec(v2(PAD_X, PAD_Y)) * edit.scale;
    let area = Rect::from_min_size(min, vec(v2(title_width, TITLE_HEIGHT)) * edit.scale);
    let is_enter = ui.input(|input| input.key_pressed(Key::Enter));
    let field = egui::TextEdit::singleline(&mut *edit.buffer)
        .id_salt(("fc-todo-title", edit.item.id))
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::ZERO)
        .font(Fonts::new(ui.painter()).strong(font_size))
        .text_color(theme::text_primary())
        .hint_text(hint)
        .desired_width(area.width())
        .align(egui::Align2::LEFT_CENTER);
    let response = ui.put(area, field);
    if response.changed() && *edit.buffer != list.title {
        let title = edit.buffer.clone();
        set_title(&mut edit, title);
    }
    if is_enter && response.lost_focus() {
        if let Some(suggestion) = suggestion.filter(|_| edit.buffer.trim().is_empty()) {
            set_title(&mut edit, suggestion);
        }
        *edit.next_part = Some(first_task(list, &mut edit));
    }
    response
}

fn set_title(edit: &mut PartEdit<'_>, title: String) {
    let update = TodoUpdate { board: edit.board, item: edit.item.id, title };
    edit.commands.push(Command::Todo(TodoCommand::Update(update)));
}

/// The first task, added when the list is empty.
fn first_task(list: &TodoList, edit: &mut PartEdit<'_>) -> Part {
    if let Some(first) = list.tasks.first() {
        return task_part(first.id);
    }
    let add = task_add(edit);
    edit.commands.push(Command::Todo(TodoCommand::TaskAdd(add)));
    task_part(list.next_task_id())
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::kinds::Task;

    fn list(indents: &[u8]) -> TodoList {
        let task = |(index, indent): (usize, &u8)| {
            Task { id: TaskId(index as u64 + 1), indent: *indent, ..Default::default() }
        };
        TodoList { title: String::new(), tasks: indents.iter().enumerate().map(task).collect() }
    }

    #[test]
    fn enter_adds_a_sibling_or_a_first_subtask_and_leaves_on_an_empty_task() {
        let tasks = list(&[0, 1, 0]);
        assert_eq!(plan_key(&tasks, 2, ListKey::Enter, false), KeyPlan::Add { index: 3, indent: 0 });
        assert_eq!(plan_key(&tasks, 0, ListKey::Enter, false), KeyPlan::Add { index: 1, indent: 1 });
        assert_eq!(plan_key(&tasks, 1, ListKey::Enter, true), KeyPlan::Leave);
    }

    #[test]
    fn tab_nests_one_level_under_the_task_above_and_shift_tab_comes_back() {
        let tasks = list(&[0, 0, 1]);
        assert_eq!(plan_key(&tasks, 0, ListKey::Indent, false), KeyPlan::Nothing, "nothing above");
        assert_eq!(plan_key(&tasks, 1, ListKey::Indent, false), KeyPlan::SetIndent(1));
        assert_eq!(plan_key(&tasks, 2, ListKey::Indent, false), KeyPlan::Nothing, "already one under");
        assert_eq!(plan_key(&tasks, 2, ListKey::Outdent, false), KeyPlan::SetIndent(0));
        assert_eq!(plan_key(&tasks, 0, ListKey::Outdent, false), KeyPlan::Nothing);
    }

    #[test]
    fn backspace_on_an_empty_task_goes_to_the_task_above() {
        let tasks = list(&[0, 0]);
        assert_eq!(plan_key(&tasks, 1, ListKey::BackspaceOnEmpty, true), KeyPlan::DeleteAndEdit(Some(TaskId(1))));
        assert_eq!(plan_key(&tasks, 0, ListKey::BackspaceOnEmpty, true), KeyPlan::DeleteAndEdit(None));
    }

    #[test]
    fn only_plain_enter_and_tab_are_list_keys() {
        let key = |key, modifiers| Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        assert_eq!(list_key(&key(Key::Enter, Modifiers::NONE), false), Some(ListKey::Enter));
        assert_eq!(list_key(&key(Key::Enter, Modifiers::SHIFT), false), None, "Shift+Enter is a line break");
        assert_eq!(list_key(&key(Key::Tab, Modifiers::SHIFT), false), Some(ListKey::Outdent));
        assert_eq!(list_key(&key(Key::Backspace, Modifiers::NONE), false), None, "Backspace edits non-empty text");
        assert_eq!(list_key(&key(Key::Backspace, Modifiers::NONE), true), Some(ListKey::BackspaceOnEmpty));
    }

    #[test]
    fn a_double_click_point_survives_the_trip_through_a_part() {
        let local = v2(37.5, -12.25);
        assert_eq!(point_of(at_point_part(local)), local);
    }
}
