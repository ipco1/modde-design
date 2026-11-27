//! The calendar views of My tasks (DR8.5): the dated tasks on a month grid or on a week, one pill per task. A pill
//! opens its card on the board; its right-click menu moves its due date. The arrows and "Today" move through
//! months or weeks. Weeks start on Monday, like the date groups of `fc_core::tasks`.

use crate::canvas::{overdue_fill, overdue_text};
use crate::icons::Icon;
use crate::my_tasks::{Action, SMALL_SIZE, TasksView, due_menu};
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, IconButtonSize, TooltipExt};
use eframe::egui::{self, CornerRadius, Id, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use fc_core::kinds::todo::dates;
use fc_core::tasks::{DateGroup, ListedTask, TaskList, weekday};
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

/// The days a month grid shows for the month of `day`: from the Monday on or before the 1st, six weeks.
pub fn month_range(day: &str) -> Option<(String, String)> {
    let first = first_of_month(day)?;
    let start = monday_of(&first)?;
    let end = dates::add_days(&start, WEEKS_SHOWN * DAYS_PER_WEEK - 1)?;
    Some((start, end))
}

/// Monday to Sunday of the week of `day`.
pub fn week_range(day: &str) -> Option<(String, String)> {
    let start = monday_of(day)?;
    let end = dates::add_days(&start, DAYS_PER_WEEK - 1)?;
    Some((start, end))
}

/// The month view: a header with the month's name and its arrows, the weekday names and six weeks of days.
pub(crate) fn month(ui: &mut Ui, list: &TaskList, day: &str, today: &str, actions: &mut Vec<Action>) {
    let Some((start, _)) = month_range(day) else { return };
    let Some(first) = first_of_month(day) else { return };
    header(ui, &month_title(&first), TasksView::Month, day, actions);
    let by_day = tasks_by_day(list);
    let width = ui.available_width();
    let cell_width = (width - CELL_GAP * 6.0) / 7.0;
    weekday_row(ui, cell_width);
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
}

/// The week view: seven columns from Monday, each with every task due that day.
pub(crate) fn week(ui: &mut Ui, list: &TaskList, day: &str, today: &str, actions: &mut Vec<Action>) {
    let Some((start, end)) = week_range(day) else { return };
    header(ui, &week_title(&start, &end), TasksView::Week, day, actions);
    let by_day = tasks_by_day(list);
    let width = ui.available_width();
    let cell_width = (width - CELL_GAP * 6.0) / 7.0;
    weekday_row(ui, cell_width);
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

fn weekday_row(ui: &mut Ui, cell_width: f32) {
    let origin = ui.cursor().min;
    let (_, _) = ui.allocate_exact_size(vec2(ui.available_width(), WEEKDAY_ROW_HEIGHT), Sense::hover());
    let painter = ui.painter();
    for (index, name) in WEEKDAY_NAMES.iter().enumerate() {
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
    let response = ui.interact(pill, Id::unique(("fc-calendar-pill", entry.task)), Sense::click());
    let is_late = task.group == DateGroup::Overdue;
    let (fill, text) = match (is_late, entry.is_done) {
        (true, _) => (overdue_fill(), overdue_text()),
        (false, true) => (theme::bg_hover(), theme::text_secondary()),
        (false, false) => (theme::accent_subtle(), theme::text_primary()),
    };
    let fill = if response.hovered() { theme::bg_pressed() } else { fill };
    let painter = ui.painter();
    painter.rect_filled(pill, CornerRadius::same(PILL_RADIUS), fill);
    let label = match &entry.due_time {
        Some(time) => format!("{time} {}", entry.title),
        None => entry.title.clone(),
    };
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

fn first_of_month(day: &str) -> Option<String> {
    dates::days_from_date(day)?;
    Some(format!("{}-01", &day[..7]))
}

fn monday_of(day: &str) -> Option<String> {
    let offset = weekday(day)?;
    dates::add_days(day, -i64::from(offset))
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

/// "Nov 23 – 29, 2026", or "Nov 30 – Dec 6, 2026" across months.
fn week_title(start: &str, end: &str) -> String {
    let short = |date: &str| {
        let month: usize = date[5..7].parse().unwrap_or(1);
        let name = MONTH_NAMES.get(month.saturating_sub(1)).copied().unwrap_or_default();
        (name[..3].to_owned(), date[8..10].trim_start_matches('0').to_owned())
    };
    let (start_month, start_day) = short(start);
    let (end_month, end_day) = short(end);
    if start_month == end_month {
        format!("{start_month} {start_day} \u{2013} {end_day}, {}", &end[..4])
    } else {
        format!("{start_month} {start_day} \u{2013} {end_month} {end_day}, {}", &end[..4])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_month_grid_starts_on_the_monday_before_the_first_and_shows_six_weeks() {
        // 2026-11-01 is a Sunday.
        assert_eq!(month_range("2026-11-25"), Some(("2026-10-26".into(), "2026-12-06".into())));
        // 2027-02-01 is a Monday.
        assert_eq!(month_range("2027-02-14"), Some(("2027-02-01".into(), "2027-03-14".into())));
        assert_eq!(month_range("soon"), None);
    }

    #[test]
    fn a_week_runs_from_monday_to_sunday() {
        assert_eq!(week_range("2026-11-25"), Some(("2026-11-23".into(), "2026-11-29".into())));
        assert_eq!(week_range("2026-11-29"), Some(("2026-11-23".into(), "2026-11-29".into())));
        assert_eq!(week_range("2026-11-30"), Some(("2026-11-30".into(), "2026-12-06".into())));
    }

    #[test]
    fn months_shift_across_years() {
        assert_eq!(shift_month("2026-12-15", 1).as_deref(), Some("2027-01-01"));
        assert_eq!(shift_month("2026-01-31", -1).as_deref(), Some("2025-12-01"));
        assert_eq!(month_title("2026-11-01"), "November 2026");
        assert_eq!(week_title("2026-11-23", "2026-11-29"), "Nov 23 \u{2013} 29, 2026");
        assert_eq!(week_title("2026-11-30", "2026-12-06"), "Nov 30 \u{2013} Dec 6, 2026");
    }
}
