//! A task's details (DR5.13.5, DR8.1–DR8.3, DR8.6): due date and time, reminder, assignees and the kanban the task is
//! shared with, in a popup under the task.
//!
//! A hovered task shows a "…" button in the card's right padding (the drag handle sits in the left one). Its click
//! opens the popup; a click outside it or Escape closes it. One popup is open at a time, kept in egui's memory
//! with the text typed into its date and time fields. Every change is a `TodoTaskUpdate`.

use super::chips::due_label;
use super::layout::{GRIP_CENTER_X, LINE_HEIGHT, ListLayout, PAD_X, TaskRow};
use crate::widgets::TooltipExt;
use crate::canvas::cards::CardPaint;
use crate::canvas::paint::Geo;
use crate::icons::Icon;
use crate::theme;
use eframe::egui::{self, Align2, CursorIcon, Order, Rect, RichText, Sense, Vec2, vec2};
use fc_core::ids::{PersonId, TaskId};
use fc_core::kinds::todo::dates::{self, ReminderPreset};
use fc_core::kinds::todo::{TodoCommand, TodoTaskUpdate};
use fc_core::kinds::{Task, TodoList};
use fc_core::project_info::Person;
use fc_core::tasks::{TaskRef, TodoTaskAt};
use fc_core::{BoardId, Command, Id};
use crate::i18n::tr;

/// Centre of the details button, from the card's right edge (world units): mirrors the drag handle on the left.
const BUTTON_FROM_RIGHT: f32 = GRIP_CENTER_X;
/// The button's icon (world units).
const BUTTON_ICON: f32 = 12.0;
/// Width of the popup's content (screen points).
// ponytail: popup sizes and copy are my call (no design for task details yet); review with the design pass.
const POPUP_WIDTH: f32 = 232.0;
/// Space between the task row and the popup (screen points).
const POPUP_GAP: f32 = 4.0;
/// Width of the date and time fields (screen points).
const DATE_FIELD_WIDTH: f32 = 112.0;
const TIME_FIELD_WIDTH: f32 = 64.0;
/// The quick due dates, as days after today.
const QUICK_DATES: [(&str, i64); 3] = [("Today", 0), ("Tomorrow", 1), ("Next week", 7)];

/// The popup that is open: which task, and the text in its fields.
#[derive(Clone, Debug, PartialEq)]
struct OpenDetails {
    item: Id,
    task: TaskId,
    due_text: String,
    time_text: String,
    error: Option<&'static str>,
    /// The frame it opened in: the click that opened it doesn't also close it.
    opened_frame: u64,
    /// The last frame it was shown. A popup whose card left the screen is closed.
    shown_frame: u64,
}

/// Is the details popup open on `item`? Its card then keeps its controls while the pointer is away.
pub fn is_open_on(ctx: &egui::Context, item: Id) -> bool {
    load(ctx).is_some_and(|open| open.item == item)
}

/// Is a details popup open on any card? Escape then closes the popup and leaves the board's selection alone, so
/// the canvas keys wait (`shortcuts::is_canvas_covered`).
pub fn is_open(ctx: &egui::Context) -> bool {
    load(ctx).is_some()
}

/// The "…" button of a hovered task row. A click opens the task's details, or closes them when they are open.
pub fn button(ui: &egui::Ui, paint: &CardPaint<'_>, geo: &Geo, item: Id, task: &Task, row: &TaskRow) {
    let center = vec2(geo.size.x - BUTTON_FROM_RIGHT, row.top + LINE_HEIGHT * 0.5);
    let rect = Rect::from_center_size(geo.at(center), Vec2::splat(LINE_HEIGHT * geo.scale));
    let id = egui::Id::unique(("fc-todo-details-button", item, task.id.0));
    let response = ui
        .interact(rect.intersect(paint.rect), id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .tooltip("Due date, reminder and assignees");
    let color = if response.hovered() { theme::text_primary() } else { theme::text_secondary() };
    geo.icon(paint.painter, Icon::DotsThree, center, BUTTON_ICON, color);
    if !response.clicked() {
        return;
    }
    let ctx = ui.ctx();
    if load(ctx).is_some_and(|open| open.item == item && open.task == task.id) {
        store(ctx, None);
        return;
    }
    let frame = ctx.cumulative_frame_nr();
    let open = OpenDetails {
        item,
        task: task.id,
        due_text: task.due_date.clone().unwrap_or_default(),
        time_text: task.due_time.clone().unwrap_or_default(),
        error: None,
        opened_frame: frame,
        shown_frame: frame,
    };
    store(ctx, Some(open));
}

/// What the popup reads besides the task.
pub struct DetailsFrame<'a> {
    pub board: BoardId,
    pub item: Id,
    pub list: &'a TodoList,
    pub layout: &'a ListLayout,
    pub geo: &'a Geo,
    pub people: &'a [Person],
    /// Today and the date format, read once per frame.
    pub today: crate::clock::Today<'a>,
}

/// Shows the popup when it is open on this card, right-aligned under the task. Pushes a command per change.
pub fn show(ctx: &egui::Context, paint: &mut CardPaint<'_>, frame: &DetailsFrame<'_>) {
    let Some(mut open) = load(ctx).filter(|open| open.item == frame.item) else { return };
    let Some(index) = frame.list.position(open.task) else {
        store(ctx, None);
        return;
    };
    let task = &frame.list.tasks[index];
    let row = &frame.layout.rows[index];
    let anchor = frame.geo.at(vec2(frame.geo.size.x - PAD_X, row.bottom())) + vec2(0.0, POPUP_GAP);
    let mut update = None;
    let mut person_commands = Vec::new();
    let mut added_person = None;
    let mut sharing = None;
    let boards = crate::task_fields::Boards { ws: paint.ws, open_board: paint.board, open_doc: paint.doc };
    let task_at = TodoTaskAt { board: frame.board, item: frame.item, task: task.id };
    let area = egui::Area::new(egui::Id::unique(("fc-todo-details", frame.item)))
        .order(Order::Foreground)
        .pivot(Align2::RIGHT_TOP)
        .fixed_pos(anchor)
        .constrain_to(paint.rect)
        .show(ctx, |ui| {
            theme::island_frame().show(ui, |ui| {
                ui.set_width(POPUP_WIDTH);
                update = contents(ui, &mut open, task, frame, &mut person_commands);
                // Adds the person and assigns them in one step (DR8.3).
                added_person = crate::task_fields::assign_new_field(ui, TaskRef::Todo(task_at));
                ui.add_space(8.0);
                sharing = crate::task_fields::sharing_rows(ui, boards, task_at, task);
            })
        });
    paint.commands.extend(person_commands);
    paint.commands.extend(added_person);
    paint.commands.extend(sharing);
    if let Some(update) = update {
        let update = TodoTaskUpdate { board: frame.board, item: frame.item, task: task.id, ..update };
        paint.commands.push(Command::Todo(TodoCommand::TaskUpdate(update)));
    }
    let now = ctx.cumulative_frame_nr();
    let is_closing_click = area.response.clicked_elsewhere() && open.opened_frame != now;
    let is_escape = ctx.input(|input| input.key_pressed(egui::Key::Escape));
    if is_closing_click || is_escape {
        store(ctx, None);
        return;
    }
    open.shown_frame = now;
    store(ctx, Some(open));
}

/// The popup's widgets. Returns the change the user made this frame, with only the changed fields set. A person
/// removed from the people list goes to `person_commands`.
fn contents(
    ui: &mut egui::Ui,
    open: &mut OpenDetails,
    task: &Task,
    frame: &DetailsFrame<'_>,
    person_commands: &mut Vec<Command>,
) -> Option<TodoTaskUpdate> {
    let mut change = due_date_rows(ui, open, task, frame.today);
    if let Some(due_date) = &task.due_date {
        ui.add_space(8.0);
        change = change.or_else(|| time_row(ui, open, task));
        ui.add_space(8.0);
        change = change.or_else(|| reminder_rows(ui, task, due_date));
    }
    ui.add_space(8.0);
    change.or_else(|| assignee_rows(ui, task, frame.people, person_commands))
}

fn due_date_rows(
    ui: &mut egui::Ui,
    open: &mut OpenDetails,
    task: &Task,
    today: crate::clock::Today<'_>,
) -> Option<TodoTaskUpdate> {
    ui.label(RichText::new(tr("Due date")).strong().color(theme::text_primary()));
    let mut change = None;
    ui.horizontal_wrapped(|ui| {
        for (label, days) in QUICK_DATES {
            if ui.button(label).clicked() {
                change = dates::add_days(today.date, days).map(|date| set_due(open, task, Some(date)));
            }
        }
        if task.due_date.is_some() && ui.button(tr("No date")).clicked() {
            change = Some(set_due(open, task, None));
        }
    });
    let field_id = egui::Id::unique(("fc-todo-due-text", open.item, open.task.0));
    if !ui.memory(|memory| memory.has_focus(field_id)) {
        open.due_text = task.due_date.clone().unwrap_or_default();
    }
    let field = ui.horizontal(|ui| {
        let field = egui::TextEdit::singleline(&mut open.due_text).id(field_id).hint_text("YYYY-MM-DD");
        let response = ui.add_sized(vec2(DATE_FIELD_WIDTH, ui.spacing().interact_size.y), field);
        if let Some(due_date) = &task.due_date {
            ui.label(RichText::new(due_label(due_date, None, today)).color(theme::text_secondary()));
        }
        response
    });
    if field.inner.lost_focus() && open.due_text.trim() != task.due_date.as_deref().unwrap_or("") {
        match parse_due(&open.due_text, today.date) {
            Ok(due_date) => change = Some(set_due(open, task, due_date)),
            Err(message) => open.error = Some(message),
        }
    }
    if let Some(message) = open.error {
        // BLOOD on white is 4.8:1.
        ui.label(RichText::new(message).color(theme::danger()));
    }
    change
}

/// The update that sets (or, with `None`, clears) the due date. Clearing it also clears the time and the reminder;
/// a preset reminder moves with the date.
fn set_due(open: &mut OpenDetails, task: &Task, due_date: Option<String>) -> TodoTaskUpdate {
    open.error = None;
    open.due_text = due_date.clone().unwrap_or_default();
    let Some(new_date) = due_date else {
        return TodoTaskUpdate {
            due_date: Some(None),
            due_time: Some(None),
            reminder: Some(None),
            ..Default::default()
        };
    };
    let preset = task.due_date.as_deref().zip(task.reminder.as_deref()).and_then(|(old, reminder)| {
        dates::reminder_preset(old, reminder)
    });
    let reminder = preset.map(|preset| dates::reminder_at(&new_date, preset));
    TodoTaskUpdate { due_date: Some(Some(new_date)), reminder, ..Default::default() }
}

/// The due date typed in the field: empty clears it; it must be a date, today or later (DR8.1: no past dates).
pub fn parse_due(text: &str, today: &str) -> Result<Option<String>, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let (Some(due), Some(now)) = (dates::days_from_date(text), dates::days_from_date(today)) else {
        return Err("Write the date as YYYY-MM-DD");
    };
    if due < now {
        return Err("Pick today or a later day");
    }
    Ok(Some(text.to_owned()))
}

/// The time typed in the field: empty clears it, else `HH:MM`.
pub fn parse_time(text: &str) -> Result<Option<String>, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    if dates::is_time_of_day(text) { Ok(Some(text.to_owned())) } else { Err("Write the time as HH:MM") }
}

fn time_row(ui: &mut egui::Ui, open: &mut OpenDetails, task: &Task) -> Option<TodoTaskUpdate> {
    let field_id = egui::Id::unique(("fc-todo-time-text", open.item, open.task.0));
    if !ui.memory(|memory| memory.has_focus(field_id)) {
        open.time_text = task.due_time.clone().unwrap_or_default();
    }
    let field = ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Time")).strong().color(theme::text_primary()));
        let field = egui::TextEdit::singleline(&mut open.time_text).id(field_id).hint_text("HH:MM");
        ui.add_sized(vec2(TIME_FIELD_WIDTH, ui.spacing().interact_size.y), field)
    });
    if !field.inner.lost_focus() || open.time_text.trim() == task.due_time.as_deref().unwrap_or("") {
        return None;
    }
    match parse_time(&open.time_text) {
        Ok(due_time) => {
            open.error = None;
            Some(TodoTaskUpdate { due_time: Some(due_time), ..Default::default() })
        }
        Err(message) => {
            open.error = Some(message);
            None
        }
    }
}

/// None, 9:00 on the due day or 9:00 the day before (DR8.2).
// ponytail: the reminder is stored but nothing notifies yet; notifications are DR10.7.
fn reminder_rows(ui: &mut egui::Ui, task: &Task, due_date: &str) -> Option<TodoTaskUpdate> {
    ui.label(RichText::new(tr("Reminder")).strong().color(theme::text_primary()));
    let current = task.reminder.as_deref().map(|reminder| dates::reminder_preset(due_date, reminder));
    let choices = [
        ("None", None),
        ("9:00 on the day", Some(ReminderPreset::OnTheDay)),
        ("9:00 the day before", Some(ReminderPreset::DayBefore)),
    ];
    let mut change = None;
    for (label, preset) in choices {
        let is_current = match current {
            None => preset.is_none(),
            Some(stored) => stored.is_some() && stored == preset,
        };
        if ui.radio(is_current, label).clicked() && !is_current {
            let reminder = preset.and_then(|preset| dates::reminder_at(due_date, preset));
            change = Some(TodoTaskUpdate { reminder: Some(reminder), ..Default::default() });
        }
    }
    let field = ui.scope_id().with(("fc-todo-custom-reminder", task.id.0));
    if let Some(reminder) = crate::task_fields::custom_reminder(ui, field, task.reminder.as_deref()) {
        change = Some(TodoTaskUpdate { reminder: Some(reminder), ..Default::default() });
    }
    change
}

/// A checkbox per person in the workspace's people list (DR8.3). The "Add a person" field under it adds names, and a
/// right-click on a name offers to remove the person from the list (`person_commands`).
fn assignee_rows(
    ui: &mut egui::Ui,
    task: &Task,
    people: &[Person],
    person_commands: &mut Vec<Command>,
) -> Option<TodoTaskUpdate> {
    ui.label(RichText::new(tr("Assigned to")).strong().color(theme::text_primary()));
    let mut change = None;
    for person in people {
        let mut is_assigned = task.assignees.contains(&person.id);
        let row = ui.checkbox(&mut is_assigned, person.name.as_str());
        if row.changed() {
            let assignees = toggled(&task.assignees, person.id, is_assigned);
            change = Some(TodoTaskUpdate { assignees: Some(assignees), ..Default::default() });
        }
        person_commands.extend(crate::task_fields::person_menu(&row, person));
    }
    change
}

/// `assignees` with `person` added or removed, keeping the order.
fn toggled(assignees: &[PersonId], person: PersonId, is_assigned: bool) -> Vec<PersonId> {
    let mut changed: Vec<PersonId> = assignees.iter().copied().filter(|other| *other != person).collect();
    if is_assigned {
        changed.push(person);
    }
    changed
}

fn load(ctx: &egui::Context) -> Option<OpenDetails> {
    let open: Option<OpenDetails> = ctx.data(|data| data.get_temp(state_id()));
    // A popup not shown last frame belongs to a card that left the screen (or was deleted).
    let now = ctx.cumulative_frame_nr();
    open.filter(|open| open.shown_frame + 1 >= now)
}

fn store(ctx: &egui::Context, open: Option<OpenDetails>) {
    match open {
        Some(open) => ctx.data_mut(|data| {
            data.insert_temp(state_id(), open);
        }),
        None => ctx.data_mut(|data| data.remove::<OpenDetails>(state_id())),
    }
}

fn state_id() -> egui::Id {
    egui::Id::unique("fc-todo-details-open")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_due_date_is_today_or_later_and_empty_clears_it() {
        let today = "2026-11-22";
        assert_eq!(parse_due(" 2026-11-22 ", today), Ok(Some("2026-11-22".into())));
        assert_eq!(parse_due("2027-01-05", today), Ok(Some("2027-01-05".into())));
        assert_eq!(parse_due("", today), Ok(None));
        assert!(parse_due("2026-11-21", today).is_err(), "no past dates");
        assert!(parse_due("next friday", today).is_err());
    }

    #[test]
    fn a_due_time_is_hours_and_minutes() {
        assert_eq!(parse_time("18:30"), Ok(Some("18:30".into())));
        assert_eq!(parse_time(" "), Ok(None));
        assert!(parse_time("25:00").is_err());
        assert!(parse_time("6pm").is_err());
    }

    #[test]
    fn moving_the_due_date_moves_a_preset_reminder_and_clearing_it_clears_time_and_reminder() {
        let mut open = OpenDetails {
            item: 1,
            task: TaskId(1),
            due_text: String::new(),
            time_text: String::new(),
            error: Some("old"),
            opened_frame: 0,
            shown_frame: 0,
        };
        let task = Task {
            due_date: Some("2026-11-30".into()),
            due_time: Some("18:00".into()),
            reminder: Some("2026-11-29T09:00".into()),
            ..Default::default()
        };
        let moved = set_due(&mut open, &task, Some("2026-12-10".into()));
        assert_eq!(moved.due_date, Some(Some("2026-12-10".into())));
        assert_eq!(moved.reminder, Some(Some("2026-12-09T09:00".into())), "still the day before");
        assert_eq!(open.error, None);
        let cleared = set_due(&mut open, &task, None);
        assert_eq!((cleared.due_date, cleared.due_time, cleared.reminder), (Some(None), Some(None), Some(None)));
    }

    #[test]
    fn toggling_an_assignee_adds_or_removes_only_that_person() {
        let people = [PersonId(1), PersonId(2)];
        assert_eq!(toggled(&people, PersonId(3), true), [PersonId(1), PersonId(2), PersonId(3)]);
        assert_eq!(toggled(&people, PersonId(1), false), [PersonId(2)]);
        assert_eq!(toggled(&people, PersonId(2), true), [PersonId(1), PersonId(2)], "no duplicates");
    }
}
