//! The calendar views of My tasks (DR8.5): the dated tasks on a month grid or on a week, one pill per task. A pill
//! opens its card on the board; its right-click menu moves its due date, and so does dragging it to another day
//! (past days refuse it, as the menu does). The arrows and "Today" move through
//! months or weeks. Weeks start on the day the user picked (Settings › Language and region › First day of the week,
//! Monday by default), and the week's title writes dates in the user's date format.

use crate::canvas::{overdue_fill, overdue_text};
use crate::icons::Icon;
use crate::my_tasks::{Action, SMALL_SIZE, TasksView, due_menu};
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, IconButtonSize, TooltipExt};
use eframe::egui::{
    self, CornerRadius, CursorIcon, DragAndDrop, Id, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use crate::clock::DateParts;
use fc_core::kinds::todo::dates;
use fc_core::remote::{DateFormat, WeekStart};
use fc_core::tasks::{DateGroup, ListedTask, TaskList, TaskRef, TaskUpdate, weekday};
use std::collections::HashMap;

/// A month grid always has six weeks, so its height doesn't jump between months.
const WEEKS_SHOWN: i64 = 6;
const DAYS_PER_WEEK: i64 = 7;
const WEEKDAY_NAMES: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MONTH_NAMES: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November",
    "December",
];
const HEADER_HEIGHT: f32 = 32.0;
/// The month or week name in the header.
const HEADER_TITLE_SIZE: f32 = theme::UI_LG;
const WEEKDAY_ROW_HEIGHT: f32 = 24.0;
const CELL_GAP: f32 = 4.0;
const CELL_PAD: f32 = 6.0;
const CELL_RADIUS: u8 = theme::RADIUS_LG;
const DAY_NUMBER_HEIGHT: f32 = 20.0;
const PILL_HEIGHT: f32 = 20.0;
const PILL_GAP: f32 = 2.0;
const PILL_PAD_X: f32 = 6.0;
const PILL_RADIUS: u8 = theme::RADIUS_SM;
const MIN_CELL_HEIGHT: f32 = 72.0;
/// Thickness of the outline of the day a dragged pill would land on.
const DROP_OUTLINE_WIDTH: f32 = 2.0;
/// Where the ghost of a dragged pill sits from the pointer (screen points), so the pointer doesn't cover it.
const GHOST_OFFSET: egui::Vec2 = vec2(12.0, 12.0);

/// A pill being dragged to another day: what the move needs, and its label for the ghost under the pointer.
#[derive(Clone, Debug, PartialEq)]
struct PillDrag {
    task: TaskRef,
    due_date: Option<String>,
    reminder: Option<String>,
    label: String,
}

/// The days a month grid shows for the month of `day`: from the first day of the week on or before the 1st, six
/// weeks.
pub fn month_range(day: &str) -> Option<(String, String)> {
    month_range_from(day, crate::clock::week_start())
}

/// The week of `day`, from the first day of the week to the day before the next one.
pub fn week_range(day: &str) -> Option<(String, String)> {
    week_range_from(day, crate::clock::week_start())
}

/// [`month_range`] for weeks starting on `week_start`.
fn month_range_from(day: &str, week_start: WeekStart) -> Option<(String, String)> {
    let first = first_of_month(day)?;
    let start = week_start_of(&first, week_start)?;
    let end = dates::add_days(&start, WEEKS_SHOWN * DAYS_PER_WEEK - 1)?;
    Some((start, end))
}

/// [`week_range`] for weeks starting on `week_start`.
fn week_range_from(day: &str, week_start: WeekStart) -> Option<(String, String)> {
    let start = week_start_of(day, week_start)?;
    let end = dates::add_days(&start, DAYS_PER_WEEK - 1)?;
    Some((start, end))
}

/// The month view: a header with the month's name and its arrows, the weekday names and six weeks of days.
pub(crate) fn month(ui: &mut Ui, list: &TaskList, day: &str, today: &str, actions: &mut Vec<Action>) {
    let week_start = crate::clock::week_start();
    let Some((start, _)) = month_range_from(day, week_start) else { return };
    let Some(first) = first_of_month(day) else { return };
    header(ui, &month_title(&first), TasksView::Month, day, actions);
    let by_day = tasks_by_day(list);
    let width = ui.available_width();
    let cell_width = (width - CELL_GAP * 6.0) / 7.0;
    weekday_row(ui, cell_width, week_start);
    let height = ui.available_height() - CELL_GAP * 5.0;
    let cell_height = (height / 6.0).max(MIN_CELL_HEIGHT);
    let shown_month = &first[..7];
    // A short window scrolls the weeks rather than squeezing the days.
    egui::ScrollArea::vertical().id_salt("fc-calendar-month").auto_shrink([false, false]).show(ui, |ui| {
        let origin = ui.cursor().min;
        let grid = Rect::from_min_size(origin, vec2(width, cell_height * 6.0 + CELL_GAP * 5.0));
        ui.allocate_rect(grid, Sense::hover());
        for index in 0..WEEKS_SHOWN * DAYS_PER_WEEK {
            let Some(date) = dates::add_days(&start, index) else { continue };
            let column = (index % DAYS_PER_WEEK) as f32;
            let row = (index / DAYS_PER_WEEK) as f32;
            let min = origin + vec2(column * (cell_width + CELL_GAP), row * (cell_height + CELL_GAP));
            let cell = Rect::from_min_size(min, vec2(cell_width, cell_height));
            let tasks = by_day.get(date.as_str()).map(Vec::as_slice).unwrap_or_default();
            let is_other_month = &date[..7] != shown_month;
            day_cell(ui, &date, cell, tasks, today, is_other_month, actions);
        }
    });
    paint_drag_ghost(ui);
}

/// The week view: seven columns from the first day of the week, each with every task due that day.
pub(crate) fn week(ui: &mut Ui, list: &TaskList, day: &str, today: &str, actions: &mut Vec<Action>) {
    let prefs = crate::prefs::get();
    let Some((start, end)) = week_range_from(day, prefs.week_start) else { return };
    header(ui, &week_title(&start, &end, prefs.date_format), TasksView::Week, day, actions);
    let by_day = tasks_by_day(list);
    let width = ui.available_width();
    let cell_width = (width - CELL_GAP * 6.0) / 7.0;
    weekday_row(ui, cell_width, prefs.week_start);
    // A week shows every task of each day: the columns grow to the busiest day and scroll.
    let busiest = by_day.values().map(Vec::len).max().unwrap_or(0) as f32;
    let needed = CELL_PAD * 2.0 + DAY_NUMBER_HEIGHT + 4.0 + busiest * (PILL_HEIGHT + PILL_GAP);
    let height = ui.available_height().max(MIN_CELL_HEIGHT).max(needed);
    egui::ScrollArea::vertical().id_salt("fc-calendar-week").auto_shrink([false, false]).show(ui, |ui| {
        let origin = ui.cursor().min;
        ui.allocate_rect(Rect::from_min_size(origin, vec2(width, height)), Sense::hover());
        for index in 0..DAYS_PER_WEEK {
            let Some(date) = dates::add_days(&start, index) else { continue };
            let min = origin + vec2(index as f32 * (cell_width + CELL_GAP), 0.0);
            let cell = Rect::from_min_size(min, vec2(cell_width, height));
            let tasks = by_day.get(date.as_str()).map(Vec::as_slice).unwrap_or_default();
            day_cell(ui, &date, cell, tasks, today, false, actions);
        }
    });
    paint_drag_ghost(ui);
}

/// The dated tasks of the list per due date, in the list's order (by time within a day).
fn tasks_by_day(list: &TaskList) -> HashMap<&str, Vec<&ListedTask>> {
    let mut by_day: HashMap<&str, Vec<&ListedTask>> = HashMap::new();
    for task in &list.tasks {
        if let Some(due) = task.entry.due_date.as_deref() {
            by_day.entry(due).or_default().push(task);
        }
    }
    by_day
}

/// "November 2026", the arrows and "Today".
fn header(ui: &mut Ui, title: &str, view: TasksView, day: &str, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.set_height(HEADER_HEIGHT);
        ui.label(RichText::new(title).font(theme::semibold(HEADER_TITLE_SIZE)).color(theme::text_primary()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let step = |forward: bool| match view {
                TasksView::Month => shift_month(day, if forward { 1 } else { -1 }),
                TasksView::Week | TasksView::List => dates::add_days(day, if forward { 7 } else { -7 }),
            };
            let unit = if view == TasksView::Month { "month" } else { "week" };
            let next_tip = format!("Next {unit}");
            let next = widgets::icon_button(ui, Icon::CaretRight, IconButtonSize::Small, false, &next_tip);
            if next.clicked() {
                actions.push(Action::ShowDay(step(true)));
            }
            let previous_tip = format!("Previous {unit}");
            let previous = widgets::icon_button(ui, Icon::CaretLeft, IconButtonSize::Small, false, &previous_tip);
            if previous.clicked() {
                actions.push(Action::ShowDay(step(false)));
            }
            if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Today").clicked() {
                actions.push(Action::ShowDay(None));
            }
        });
    });
    ui.add_space(8.0);
}

fn weekday_row(ui: &mut Ui, cell_width: f32, week_start: WeekStart) {
    let origin = ui.cursor().min;
    let (_, _) = ui.allocate_exact_size(vec2(ui.available_width(), WEEKDAY_ROW_HEIGHT), Sense::hover());
    let painter = ui.painter();
    for (index, name) in weekday_names(week_start).iter().enumerate() {
        let x = origin.x + index as f32 * (cell_width + CELL_GAP) + CELL_PAD;
        let galley = painter.layout_no_wrap((*name).to_owned(), theme::medium(SMALL_SIZE), theme::text_secondary());
        painter.galley(pos2(x, origin.y + 4.0), galley, theme::text_secondary());
    }
}

/// One day: its number (today's in a blue circle) and a pill per task, with "+N more" when they don't fit. A click
/// on "+N more" or on the number of a month cell shows that day's week.
fn day_cell(
    ui: &mut Ui,
    date: &str,
    cell: Rect,
    tasks: &[&ListedTask],
    today: &str,
    is_other_month: bool,
    actions: &mut Vec<Action>,
) {
    if !ui.is_rect_visible(cell) {
        return;
    }
    let painter = ui.painter();
    let fill = if is_other_month { theme::bg_wall() } else { theme::bg_panel() };
    painter.rect(cell, CornerRadius::same(CELL_RADIUS), fill, Stroke::new(1.0, theme::border()), StrokeKind::Inside);
    let number = date[8..10].trim_start_matches('0').to_owned();
    let number_center = pos2(cell.left() + CELL_PAD + DAY_NUMBER_HEIGHT * 0.5, cell.top() + CELL_PAD + 10.0);
    let is_today = date == today;
    let number_color = match (is_today, is_other_month) {
        (true, _) => theme::palette().text_on_accent,
        (false, true) => theme::text_secondary(),
        (false, false) => theme::text_primary(),
    };
    if is_today {
        painter.circle_filled(number_center, DAY_NUMBER_HEIGHT * 0.5, theme::accent());
    }
    let galley = painter.layout_no_wrap(number, theme::medium(SMALL_SIZE), number_color);
    painter.galley(number_center - galley.size() * 0.5, galley, number_color);
    let number_rect = Rect::from_center_size(number_center, vec2(DAY_NUMBER_HEIGHT, DAY_NUMBER_HEIGHT));
    let number_response = ui.interact(number_rect, Id::unique(("fc-calendar-day", date)), Sense::click());
    if number_response.tooltip("Show this week").clicked() {
        actions.push(Action::SetView(TasksView::Week));
        actions.push(Action::ShowDay(Some(date.to_owned())));
    }

    let pills_top = cell.top() + CELL_PAD + DAY_NUMBER_HEIGHT + 4.0;
    let room = cell.bottom() - CELL_PAD - pills_top;
    let fits = ((room + PILL_GAP) / (PILL_HEIGHT + PILL_GAP)).floor().max(0.0) as usize;
    let shown = if tasks.len() > fits { fits.saturating_sub(1) } else { tasks.len() };
    let pill_size = vec2(cell.width() - CELL_PAD * 2.0, PILL_HEIGHT);
    for (index, task) in tasks.iter().take(shown).enumerate() {
        let top = pills_top + index as f32 * (PILL_HEIGHT + PILL_GAP);
        let pill = Rect::from_min_size(pos2(cell.left() + CELL_PAD, top), pill_size);
        task_pill(ui, task, pill, today, actions);
    }
    show_drop_target(ui, date, cell, today, actions);
    let hidden = tasks.len() - shown;
    if hidden > 0 {
        let top = pills_top + shown as f32 * (PILL_HEIGHT + PILL_GAP);
        let more = Rect::from_min_size(pos2(cell.left() + CELL_PAD, top), pill_size);
        let response = ui.interact(more, Id::unique(("fc-calendar-more", date)), Sense::click());
        let color = if response.hovered() { theme::text_primary() } else { theme::text_secondary() };
        let galley = ui.painter().layout_no_wrap(format!("+{hidden} more"), theme::medium(SMALL_SIZE), color);
        ui.painter().galley(pos2(more.left() + PILL_PAD_X, more.center().y - galley.size().y * 0.5), galley, color);
        if response.clicked() {
            actions.push(Action::SetView(TasksView::Week));
            actions.push(Action::ShowDay(Some(date.to_owned())));
        }
    }
}

/// A task on a day: its time and title. Overdue in red, done struck through and grey.
fn task_pill(ui: &mut Ui, task: &ListedTask, pill: Rect, today: &str, actions: &mut Vec<Action>) {
    let entry = &task.entry;
    let response = ui.interact(pill, Id::unique(("fc-calendar-pill", entry.task)), Sense::click_and_drag());
    let label = pill_label(entry);
    // Built only when a drag starts: a month can hold hundreds of pills, painted every frame.
    if response.drag_started() {
        let drag = PillDrag {
            task: entry.task,
            due_date: entry.due_date.clone(),
            reminder: entry.reminder.clone(),
            label: label.clone(),
        };
        response.dnd_set_drag_payload(drag);
    }
    let is_late = task.group == DateGroup::Overdue;
    let (fill, text) = match (is_late, entry.is_done) {
        (true, _) => (overdue_fill(), overdue_text()),
        (false, true) => (theme::bg_hover(), theme::text_secondary()),
        (false, false) => (theme::accent_subtle(), theme::text_primary()),
    };
    let fill = if response.hovered() { theme::bg_pressed() } else { fill };
    let painter = ui.painter();
    painter.rect_filled(pill, CornerRadius::same(PILL_RADIUS), fill);
    let max_width = pill.width() - PILL_PAD_X * 2.0;
    let galley = crate::projects::truncated(ui, &label, theme::regular(SMALL_SIZE), text, max_width);
    let text_pos = pos2(pill.left() + PILL_PAD_X, pill.center().y - galley.size().y * 0.5);
    let text_width = galley.size().x;
    ui.painter().galley(text_pos, galley, text);
    if entry.is_done {
        let y = pill.center().y;
        let strike = [pos2(text_pos.x, y), pos2(text_pos.x + text_width, y)];
        ui.painter().line_segment(strike, Stroke::new(1.0, theme::text_secondary()));
    }
    let tip = format!("{} \u{b7} {} / {}", entry.title, entry.project_name, entry.board_name);
    let response = response.tooltip(&tip);
    if response.clicked() {
        actions.push(Action::Open(entry.task));
    }
    response.context_menu(|ui| due_menu(ui, task, today, actions));
}

/// While a pill is dragged over this day: an outline when it can land here, the "not allowed" cursor on a past day,
/// and on release the pill's due date moves here.
fn show_drop_target(ui: &mut Ui, date: &str, cell: Rect, today: &str, actions: &mut Vec<Action>) {
    let Some(drag) = DragAndDrop::payload::<PillDrag>(ui.ctx()) else { return };
    if !ui.rect_contains_pointer(cell) {
        return;
    }
    let Some(action) = drop_action(&drag, date, today) else {
        if date < today {
            ui.ctx().set_cursor_icon(CursorIcon::NotAllowed);
        }
        return;
    };
    let outline = Stroke::new(DROP_OUTLINE_WIDTH, theme::accent());
    ui.painter().rect_stroke(cell, CornerRadius::same(CELL_RADIUS), outline, StrokeKind::Inside);
    if ui.input(|input| input.pointer.any_released()) {
        actions.push(action);
    }
}

/// What dropping `drag` on `date` does: move its due date there. Nothing on its own day and on a past day (due dates
/// can't be set in the past from the app, DR8.1).
fn drop_action(drag: &PillDrag, date: &str, today: &str) -> Option<Action> {
    if date < today || drag.due_date.as_deref() == Some(date) {
        return None;
    }
    let reminder = drag.reminder.as_deref();
    let update = TaskUpdate::due_change(drag.task, drag.due_date.as_deref(), reminder, Some(date.to_owned()));
    Some(Action::Update(update))
}

/// The dragged pill's label next to the pointer, above everything.
fn paint_drag_ghost(ui: &Ui) {
    let Some(drag) = DragAndDrop::payload::<PillDrag>(ui.ctx()) else { return };
    let Some(pointer) = ui.input(|input| input.pointer.interact_pos()) else { return };
    let layer = egui::LayerId::new(egui::Order::Tooltip, Id::unique("fc-calendar-drag-ghost"));
    let painter = ui.ctx().layer_painter(layer);
    let galley = painter.layout_no_wrap(drag.label.clone(), theme::regular(SMALL_SIZE), theme::text_primary());
    let size = galley.size() + vec2(PILL_PAD_X * 2.0, 0.0);
    let pill = Rect::from_min_size(pointer + GHOST_OFFSET, vec2(size.x, PILL_HEIGHT));
    painter.rect_filled(pill, CornerRadius::same(PILL_RADIUS), theme::accent_subtle());
    painter.galley(pill.left_center() + vec2(PILL_PAD_X, -galley.size().y * 0.5), galley, theme::text_primary());
}

/// A task's pill label: its time and title.
fn pill_label(entry: &fc_core::tasks::TaskEntry) -> String {
    match &entry.due_time {
        Some(time) => format!("{time} {}", entry.title),
        None => entry.title.clone(),
    }
}

fn first_of_month(day: &str) -> Option<String> {
    dates::days_from_date(day)?;
    Some(format!("{}-01", &day[..7]))
}

/// The first day of the week (`week_start`) on or before `day`.
fn week_start_of(day: &str, week_start: WeekStart) -> Option<String> {
    let from_monday = i64::from(weekday(day)?);
    let back = (from_monday - i64::from(week_start.days_from_monday())).rem_euclid(DAYS_PER_WEEK);
    dates::add_days(day, -back)
}

/// The weekday names in the order of a week starting on `week_start`.
fn weekday_names(week_start: WeekStart) -> [&'static str; 7] {
    let mut names = WEEKDAY_NAMES;
    names.rotate_left(usize::from(week_start.days_from_monday()));
    names
}

/// The first of the month `delta` months after the month of `day`.
fn shift_month(day: &str, delta: i64) -> Option<String> {
    dates::days_from_date(day)?;
    let year: i64 = day[..4].parse().ok()?;
    let month: i64 = day[5..7].parse().ok()?;
    let months = year * 12 + (month - 1) + delta;
    let (year, month) = (months.div_euclid(12), months.rem_euclid(12) + 1);
    Some(format!("{year:04}-{month:02}-01"))
}

/// "November 2026".
fn month_title(first: &str) -> String {
    let month: usize = first[5..7].parse().unwrap_or(1);
    let name = MONTH_NAMES.get(month.saturating_sub(1)).copied().unwrap_or_default();
    format!("{name} {}", &first[..4])
}

/// The week from `start` to `end` in `format`: "23 – 29 Nov 2026", "Nov 23 – 29, 2026" (across months "30 Nov –
/// 6 Dec 2026", "Nov 30 – Dec 6, 2026"); numeric formats write both dates whole ("23/11/2026 – 29/11/2026").
fn week_title(start: &str, end: &str, format: DateFormat) -> String {
    const DASH: &str = " \u{2013} ";
    let (Some(first), Some(last)) = (DateParts::of(start), DateParts::of(end)) else {
        return format!("{start}{DASH}{end}");
    };
    let is_same_month = (first.year, first.month) == (last.year, last.month);
    let is_same_year = first.year == last.year;
    match format {
        DateFormat::DayMonthYear if is_same_month => {
            format!("{}{DASH}{} {} {}", first.day, last.day, last.month_name(), last.year)
        }
        DateFormat::DayMonthYear if is_same_year => {
            format!("{} {}{DASH}{} {} {}", first.day, first.month_name(), last.day, last.month_name(), last.year)
        }
        DateFormat::MonthDayYear if is_same_month => {
            format!("{} {}{DASH}{}, {}", first.month_name(), first.day, last.day, last.year)
        }
        DateFormat::MonthDayYear if is_same_year => {
            format!("{} {}{DASH}{} {}, {}", first.month_name(), first.day, last.month_name(), last.day, last.year)
        }
        DateFormat::DayMonthYear
        | DateFormat::MonthDayYear
        | DateFormat::DayMonthYearNumeric
        | DateFormat::MonthDayYearNumeric
        | DateFormat::Iso => {
            let first = crate::clock::date_label(start, format);
            let last = crate::clock::date_label(end, format);
            format!("{first}{DASH}{last}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::FrankApp;
    use eframe::egui::{Modifiers, PointerButton, Pos2};
    use fc_core::tasks::TodoTaskAt;
    use fc_core::{Command, ItemKind, command, v2};

    /// A day far enough ahead that it is never in the past, a Tuesday (the week view starts on Monday).
    const FAR_TUESDAY: &str = "2099-03-10";

    /// An app with a to-do list of one task assigned to the user and due on `FAR_TUESDAY`.
    fn app_with_a_dated_task(name: &str) -> (FrankApp, fc_core::Id) {
        let dir = std::env::temp_dir().join(format!("fc-calendar-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir));
        let project = Command::ProjectCreate(command::ProjectCreate { name: "Manor".into() });
        let board = app.dispatch(project).unwrap().boards[0];
        app.open_board(board);
        let tasks = serde_json::json!([{ "text": "Rent a hearse", "assignees": [0], "due_date": FAR_TUESDAY }]);
        let kind: ItemKind = serde_json::from_value(serde_json::json!({ "Todo": { "tasks": tasks } })).unwrap();
        let create = command::ItemCreate {
            board,
            kind,
            pos: Some(v2(0.0, 0.0)),
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        let list = app.dispatch(Command::ItemCreate(create)).unwrap().items[0];
        (app, list)
    }

    fn frame(ctx: &egui::Context, app: &mut FrankApp, events: Vec<egui::Event>) {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0));
        app.canvas.rect = screen;
        let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| crate::my_tasks::show(app, ui.ctx()));
        output.textures_delta.clear();
    }

    fn due_date_of(app: &FrankApp, list: fc_core::Id) -> Option<String> {
        match &app.doc.item(list)?.kind {
            ItemKind::Todo(todo) => todo.tasks[0].due_date.clone(),
            other => panic!("not a to-do list: {other:?}"),
        }
    }

    #[test]
    fn dragging_a_pill_with_the_pointer_to_a_later_day_moves_the_tasks_due_date() {
        let (mut app, list) = app_with_a_dated_task("drag");
        let ctx = egui::Context::default();
        crate::my_tasks::open(&mut app);
        crate::my_tasks::apply(&mut app, Action::SetView(TasksView::Week));
        crate::my_tasks::apply(&mut app, Action::ShowDay(Some(FAR_TUESDAY.to_owned())));
        for _ in 0..3 {
            frame(&ctx, &mut app, vec![]);
        }
        let task = TaskRef::Todo(TodoTaskAt { board: app.current, item: list, task: fc_core::ids::TaskId(1) });
        let pill = ctx.read_response(Id::unique(("fc-calendar-pill", task))).expect("the pill is drawn").rect;
        // Columns are one pill, two paddings and a gap apart: Thursday is two columns right of Tuesday.
        let column_step = pill.width() + CELL_PAD * 2.0 + CELL_GAP;
        let (button, modifiers) = (PointerButton::Primary, Modifiers::NONE);
        let drag = |app: &mut FrankApp, from: Pos2, to: Pos2| {
            frame(&ctx, app, vec![egui::Event::PointerMoved(from)]);
            frame(&ctx, app, vec![egui::Event::PointerButton { pos: from, button, pressed: true, modifiers }]);
            for step in 1..=6 {
                let pos = from + (to - from) * (step as f32 / 6.0);
                frame(&ctx, app, vec![egui::Event::PointerMoved(pos)]);
            }
            frame(&ctx, app, vec![egui::Event::PointerButton { pos: to, button, pressed: false, modifiers }]);
            frame(&ctx, app, vec![]);
        };

        let thursday = pill.center() + vec2(column_step * 2.0, 40.0);
        drag(&mut app, pill.center(), thursday);

        assert_eq!(due_date_of(&app, list).as_deref(), Some("2099-03-12"));
    }

    #[test]
    fn a_pill_let_go_on_its_own_day_keeps_its_due_date() {
        let (mut app, list) = app_with_a_dated_task("same-day");
        let ctx = egui::Context::default();
        crate::my_tasks::open(&mut app);
        crate::my_tasks::apply(&mut app, Action::SetView(TasksView::Week));
        crate::my_tasks::apply(&mut app, Action::ShowDay(Some(FAR_TUESDAY.to_owned())));
        for _ in 0..3 {
            frame(&ctx, &mut app, vec![]);
        }
        let task = TaskRef::Todo(TodoTaskAt { board: app.current, item: list, task: fc_core::ids::TaskId(1) });
        let pill = ctx.read_response(Id::unique(("fc-calendar-pill", task))).expect("the pill is drawn").rect;
        let (from, to) = (pill.center(), pill.center() + vec2(0.0, 40.0));
        let (button, modifiers) = (PointerButton::Primary, Modifiers::NONE);
        frame(&ctx, &mut app, vec![egui::Event::PointerMoved(from)]);
        frame(&ctx, &mut app, vec![egui::Event::PointerButton { pos: from, button, pressed: true, modifiers }]);
        frame(&ctx, &mut app, vec![egui::Event::PointerMoved(to)]);
        frame(&ctx, &mut app, vec![egui::Event::PointerButton { pos: to, button, pressed: false, modifiers }]);
        frame(&ctx, &mut app, vec![]);
        assert_eq!(due_date_of(&app, list).as_deref(), Some(FAR_TUESDAY));
    }

    #[test]
    fn a_month_grid_starts_on_the_monday_before_the_first_and_shows_six_weeks() {
        // 2026-11-01 is a Sunday.
        let monday = WeekStart::Monday;
        assert_eq!(month_range_from("2026-11-25", monday), Some(("2026-10-26".into(), "2026-12-06".into())));
        // 2027-02-01 is a Monday.
        assert_eq!(month_range_from("2027-02-14", monday), Some(("2027-02-01".into(), "2027-03-14".into())));
        assert_eq!(month_range_from("soon", monday), None);
    }

    #[test]
    fn a_week_runs_from_monday_to_sunday() {
        let monday = WeekStart::Monday;
        assert_eq!(week_range_from("2026-11-25", monday), Some(("2026-11-23".into(), "2026-11-29".into())));
        assert_eq!(week_range_from("2026-11-29", monday), Some(("2026-11-23".into(), "2026-11-29".into())));
        assert_eq!(week_range_from("2026-11-30", monday), Some(("2026-11-30".into(), "2026-12-06".into())));
    }

    #[test]
    fn a_week_can_start_on_sunday_or_saturday() {
        // 2026-11-25 is a Wednesday; 2026-11-22 a Sunday.
        let sunday = week_range_from("2026-11-25", WeekStart::Sunday);
        assert_eq!(sunday, Some(("2026-11-22".into(), "2026-11-28".into())));
        let from_sunday = week_range_from("2026-11-22", WeekStart::Sunday).unwrap();
        assert_eq!(from_sunday.0, "2026-11-22", "a Sunday starts its own week");
        let saturday = week_range_from("2026-11-25", WeekStart::Saturday);
        assert_eq!(saturday, Some(("2026-11-21".into(), "2026-11-27".into())));
        // 2026-11-01 is a Sunday, so a Sunday-first November grid starts on the 1st.
        assert_eq!(month_range_from("2026-11-25", WeekStart::Sunday).unwrap().0, "2026-11-01");
        assert_eq!(weekday_names(WeekStart::Sunday)[0], "Sun");
        assert_eq!(weekday_names(WeekStart::Saturday)[..2], ["Sat", "Sun"]);
    }

    #[test]
    fn months_shift_across_years() {
        assert_eq!(shift_month("2026-12-15", 1).as_deref(), Some("2027-01-01"));
        assert_eq!(shift_month("2026-01-31", -1).as_deref(), Some("2025-12-01"));
        assert_eq!(month_title("2026-11-01"), "November 2026");
        let american = DateFormat::MonthDayYear;
        assert_eq!(week_title("2026-11-23", "2026-11-29", american), "Nov 23 \u{2013} 29, 2026");
        assert_eq!(week_title("2026-11-30", "2026-12-06", american), "Nov 30 \u{2013} Dec 6, 2026");
    }

    #[test]
    fn the_week_title_follows_the_date_format() {
        let day_first = DateFormat::DayMonthYear;
        assert_eq!(week_title("2026-11-23", "2026-11-29", day_first), "23 \u{2013} 29 Nov 2026");
        assert_eq!(week_title("2026-11-30", "2026-12-06", day_first), "30 Nov \u{2013} 6 Dec 2026");
        assert_eq!(week_title("2026-12-28", "2027-01-03", day_first), "28 Dec 2026 \u{2013} 3 Jan 2027");
        let iso = DateFormat::Iso;
        assert_eq!(week_title("2026-11-23", "2026-11-29", iso), "2026-11-23 \u{2013} 2026-11-29");
        let numeric = DateFormat::DayMonthYearNumeric;
        assert_eq!(week_title("2026-11-23", "2026-11-29", numeric), "23/11/2026 \u{2013} 29/11/2026");
    }

    fn drag_of(due_date: Option<&str>) -> PillDrag {
        let task = TaskRef::Todo(fc_core::tasks::TodoTaskAt { board: 1, item: 2, task: fc_core::ids::TaskId(1) });
        PillDrag { task, due_date: due_date.map(str::to_owned), reminder: None, label: "Rent a hearse".into() }
    }

    #[test]
    fn dropping_a_pill_on_a_later_day_moves_its_due_date_there() {
        let drag = drag_of(Some("2026-11-25"));
        let Some(Action::Update(update)) = drop_action(&drag, "2026-11-27", "2026-11-24") else {
            panic!("a later day takes the pill");
        };
        assert_eq!(update.due_date, Some(Some("2026-11-27".to_owned())));
        assert_eq!(update.task, drag.task);
        let today = drop_action(&drag_of(Some("2026-11-25")), "2026-11-24", "2026-11-24");
        assert!(today.is_some(), "today is not the past");
    }

    #[test]
    fn dropping_a_pill_on_its_own_day_or_on_a_past_day_does_nothing() {
        let drag = drag_of(Some("2026-11-25"));
        assert_eq!(drop_action(&drag, "2026-11-25", "2026-11-24"), None, "its own day");
        assert_eq!(drop_action(&drag, "2026-11-23", "2026-11-24"), None, "a past day is refused, as the menu does");
    }
}
