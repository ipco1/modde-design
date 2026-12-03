//! My tasks (DR8.4) and the calendar (DR8.5): a screen over the canvas, like the projects dashboard, with every
//! to-do task and kanban ticket assigned to the user in every project (or everyone's), grouped by date or by
//! project, or laid out on a month or a week (`calendar.rs`). A row's checkbox marks the task done, its right-click
//! menu moves its due date, and a click opens its card on the canvas.
//!
//! The list is `fc_core::tasks::task_list`, the read behind the `task_list` MCP tool. It is cached until a command
//! changes the workspace (`FrankApp::doc_revision`), the day changes or a filter changes, so an open screen costs no
//! workspace scan per frame. Every edit is a `Command::Task`, the same as the `task_*` tools.

use crate::app::FrankApp;
use crate::calendar;
use crate::canvas::cards::{due_label, initial, person_fill};
use crate::clock::Today;
use crate::canvas::{overdue_fill, overdue_text};
use crate::icons::{self, Icon};
use crate::shortcuts::{Binding, Group, Keys, Scope, command_shift};
use crate::theme;
use crate::widgets::{self, BadgeKind, IconButtonSize, MenuRowKind, Segment, SegmentContent};
use crate::widgets::TooltipExt;
use eframe::egui::{
    self, Color32, CornerRadius, Id, Key, Order, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2,
};
use fc_core::Command;
use fc_core::color::palette;
use fc_core::kinds::todo::dates;
use fc_core::project_info::Person;
use fc_core::tasks::{DateGroup, ListedTask, TaskCommand, TaskList, TaskListArgs, TaskRef, TaskUpdate};
use fc_core::workspace::BoardId;
use std::collections::HashMap;
use crate::i18n::tr;

/// Ctrl+Shift+T opens or closes My tasks.
pub const BINDINGS: &[Binding] = &[Binding {
    id: "app.my_tasks",
    name: "Show or hide My tasks",
    group: Group::App,
    keys: Keys::Consume(&[command_shift(Key::T)]),
    scope: Scope::App,
    run: toggle,
}];

/// Space between the canvas edge and the screen's content.
const PAGE_MARGIN: f32 = 32.0;
/// The screen's title, one step above the panel type scale (as Home's section titles).
const TITLE_SIZE: f32 = 20.0;
pub(crate) const TEXT_SIZE: f32 = theme::UI_MD;
pub(crate) const SMALL_SIZE: f32 = theme::UI_SM;
/// Height of the title row.
const TITLE_ROW_HEIGHT: f32 = 32.0;
/// Gap between groups of controls in the filter row.
const FILTER_GROUP_GAP: f32 = 16.0;
/// Below the title row and the filter row.
const ROW_GAP: f32 = 16.0;
/// One task row: its title line and the line with its project and board under it.
const TASK_ROW_HEIGHT: f32 = 48.0;
const TASK_ROW_RADIUS: u8 = theme::RADIUS_LG;
const TASK_PAD_X: f32 = 12.0;
const CHECK_SIZE: f32 = 16.0;
const CHECK_GAP: f32 = 12.0;
pub(crate) const CHIP_HEIGHT: f32 = 20.0;
const CHIP_PAD_X: f32 = 8.0;
const CHIP_GAP: f32 = 4.0;
const AVATAR_SIZE: f32 = 20.0;
/// Below a group of rows.
const GROUP_GAP: f32 = 16.0;
const GROUP_HEADER_HEIGHT: f32 = 28.0;
/// Rows wider than this read badly; the list stays this wide on a big window.
const LIST_MAX_WIDTH: f32 = 880.0;
/// Room the chips on the right of a row can take, at most.
const CHIPS_MAX_WIDTH: f32 = 320.0;
/// The quick due dates of a row's menu: a label and days from today.
const QUICK_DATES: [(&str, i64); 3] = [("Today", 0), ("Tomorrow", 1), ("Next week", 7)];
/// The sidebar row, as tall as a board row of the tree, with its icon and label at the tree's insets.
const SIDEBAR_ROW_HEIGHT: f32 = theme::LAYER_ROW_HEIGHT;
const SIDEBAR_ROW_INSET: f32 = 8.0;

/// What My tasks remembers between frames.
#[derive(Default)]
pub struct MyTasksState {
    pub is_open: bool,
    view: TasksView,
    /// Everyone's tasks instead of the user's.
    is_everyone: bool,
    grouping: Grouping,
    shows_done: bool,
    /// A day of the month or week the calendar shows. `None` = today's.
    calendar_day: Option<String>,
    cache: Option<CachedList>,
}

/// The list as last read, and what it was read for.
struct CachedList {
    revision: u64,
    today: String,
    args: TaskListArgs,
    list: TaskList,
}

/// The screen's views: the list (DR8.4), a month or a week (DR8.5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TasksView {
    #[default]
    List,
    Month,
    Week,
}

/// The view switch, in the title row.
const VIEW_SEGMENTS: [Segment<'static, TasksView>; 3] = [
    Segment::new(TasksView::List, SegmentContent::Text("List")),
    Segment::new(TasksView::Month, SegmentContent::Text("Month")),
    Segment::new(TasksView::Week, SegmentContent::Text("Week")),
];

/// How the list groups its rows (DR8.4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Grouping {
    #[default]
    Date,
    Project,
}

/// Something the user asked for while the screen was drawn. Applied after drawing, when nothing borrows the app.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Action {
    Close,
    /// Open the task's card on its board.
    Open(TaskRef),
    Update(TaskUpdate),
    SetView(TasksView),
    SetEveryone(bool),
    SetGrouping(Grouping),
    SetShowsDone(bool),
    /// Show the month or week of this day in the calendar (`None` = today's).
    ShowDay(Option<String>),
}

/// Draws My tasks when it is open.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    if !app.my_tasks_ui.is_open {
        return;
    }
    // The dashboard opened on top of this screen takes its place.
    if app.dashboard_ui.is_open {
        app.my_tasks_ui.is_open = false;
        return;
    }
    let today = crate::clock::today();
    refresh(app, &today);
    let mut actions = Vec::new();
    overlay(app, ctx, &today, &mut actions);
    for action in actions {
        apply(app, action);
    }
}

pub fn open(app: &mut FrankApp) {
    app.my_tasks_ui.is_open = true;
    app.dashboard_ui.is_open = false;
    app.sel.clear();
    app.canvas.editing = None;
}

pub fn is_open(app: &FrankApp) -> bool {
    app.my_tasks_ui.is_open
}

/// While My tasks is open it takes the canvas's place, like the dashboard: the board isn't drawn under it. Keeps
/// the canvas rect current, since the screen draws in it. Returns true when it is open.
pub fn covers_canvas(app: &mut FrankApp, ui: &Ui) -> bool {
    if !app.my_tasks_ui.is_open {
        return false;
    }
    app.canvas.rect = ui.available_rect_before_wrap();
    true
}

pub fn toggle(app: &mut FrankApp) {
    if app.my_tasks_ui.is_open {
        app.my_tasks_ui.is_open = false;
    } else {
        open(app);
    }
}

/// The left panel's "My tasks" row, with the places at the bottom of the Boards tab: opens or closes the screen,
/// `accent_subtle` while it is open (the tree row's look for the open board).
pub fn sidebar_row(app: &mut FrankApp, ui: &mut Ui) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), SIDEBAR_ROW_HEIGHT), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), "My tasks"));
    let is_open = app.my_tasks_ui.is_open;
    let fill = match (is_open, response.hovered()) {
        (true, _) => theme::accent_subtle(),
        (false, true) => theme::bg_hover(),
        (false, false) => Color32::TRANSPARENT,
    };
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_MD, fill);
    widgets::focus_ring(ui, &response, rect, theme::RADIUS_MD);
    let icon_center = pos2(rect.left() + SIDEBAR_ROW_INSET + theme::ICON_SIZE * 0.5, rect.center().y);
    let icon_rect = Rect::from_center_size(icon_center, vec2(theme::ICON_SIZE, theme::ICON_SIZE));
    icons::paint(painter, icon_rect, Icon::ListChecks, theme::icon_default());
    let label_pos = pos2(icon_rect.right() + SIDEBAR_ROW_INSET, rect.center().y);
    let font = theme::regular(TEXT_SIZE);
    painter.text(label_pos, egui::Align2::LEFT_CENTER, tr("My tasks"), font, theme::text_primary());
    if response.tooltip_with_shortcut("Tasks and tickets assigned to you", "Ctrl+Shift+T").clicked() {
        toggle(app);
    }
}

/// Selects the task's card on its board and brings it to the middle of the view (from My tasks, the calendar or a
/// reminder).
pub fn open_task(app: &mut FrankApp, task: TaskRef) {
    app.my_tasks_ui.is_open = false;
    app.dashboard_ui.is_open = false;
    app.open_board(task.board());
    crate::canvas::center_on_item(app, task.item());
}

pub(crate) fn apply(app: &mut FrankApp, action: Action) {
    match action {
        Action::Close => app.my_tasks_ui.is_open = false,
        Action::Open(task) => open_task(app, task),
        Action::Update(update) => {
            // An error (the task was deleted meanwhile) is already on the status line.
            let _ = app.dispatch(Command::Task(TaskCommand::Update(update)));
        }
        Action::SetView(view) => app.my_tasks_ui.view = view,
        Action::SetEveryone(is_everyone) => app.my_tasks_ui.is_everyone = is_everyone,
        Action::SetGrouping(grouping) => app.my_tasks_ui.grouping = grouping,
        Action::SetShowsDone(shows_done) => app.my_tasks_ui.shows_done = shows_done,
        Action::ShowDay(day) => app.my_tasks_ui.calendar_day = day,
    }
}

/// What the list asks `task_list` for: the filters, and for the calendar the days it shows.
fn list_args(state: &MyTasksState, today: &str) -> TaskListArgs {
    let mut args = TaskListArgs {
        everyone: state.is_everyone,
        include_done: state.shows_done,
        week_start: Some(crate::clock::week_start()),
        ..Default::default()
    };
    let day = state.calendar_day.as_deref().unwrap_or(today);
    let range = match state.view {
        TasksView::List => None,
        TasksView::Month => calendar::month_range(day),
        TasksView::Week => calendar::week_range(day),
    };
    if let Some((from, to)) = range {
        args.from = Some(from);
        args.to = Some(to);
    }
    args
}

/// Reads the list again when the workspace, the day or the filters changed since it was read.
fn refresh(app: &mut FrankApp, today: &str) {
    let args = list_args(&app.my_tasks_ui, today);
    let is_fresh = app.my_tasks_ui.cache.as_ref().is_some_and(|cached| {
        cached.revision == app.doc_revision && cached.today == today && cached.args == args
    });
    if is_fresh {
        return;
    }
    let open = Some((app.current, &app.doc));
    // The args are built above with valid dates, so the read can't refuse them.
    let list = fc_core::tasks::task_list(&app.ws, open, &args, today).unwrap_or_default();
    app.my_tasks_ui.cache = Some(CachedList { revision: app.doc_revision, today: today.to_owned(), args, list });
}

fn overlay(app: &FrankApp, ctx: &egui::Context, today: &str, actions: &mut Vec<Action>) {
    let state = &app.my_tasks_ui;
    let Some(cached) = &state.cache else { return };
    let rect = app.canvas.rect;
    let area = egui::Area::new(Id::unique("fc-my-tasks")).order(Order::Middle).fixed_pos(rect.min).constrain(false);
    area.show(ctx, |ui| {
        ui.set_min_size(rect.size());
        ui.set_max_size(rect.size());
        ui.set_clip_rect(rect);
        ui.painter().rect_filled(rect, 0.0, theme::bg_canvas());
        // Takes the clicks and drags that land on the background, so they never reach the canvas underneath.
        ui.interact(rect, Id::unique("fc-my-tasks-background"), Sense::click_and_drag());
        ui.scope_builder(UiBuilder::new().max_rect(rect.shrink(PAGE_MARGIN)), |ui| {
            title_row(ui, state, cached.list.tasks.len(), actions);
            ui.add_space(ROW_GAP);
            filter_row(ui, state, actions);
            ui.add_space(ROW_GAP);
            let day = state.calendar_day.as_deref().unwrap_or(today);
            match state.view {
                TasksView::List => list_view(ui, app, &cached.list, today, actions),
                TasksView::Month => calendar::month(ui, &cached.list, day, today, actions),
                TasksView::Week => calendar::week(ui, &cached.list, day, today, actions),
            }
        });
    });
    if ctx.input(|input| input.key_pressed(Key::Escape)) {
        actions.push(Action::Close);
    }
}

fn title_row(ui: &mut Ui, state: &MyTasksState, count: usize, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.set_height(TITLE_ROW_HEIGHT);
        let back = widgets::icon_button(ui, Icon::ArrowLeft, IconButtonSize::Large, false, "Back to the board (Esc)");
        if back.clicked() {
            actions.push(Action::Close);
        }
        let title = if state.is_everyone { "All tasks" } else { "My tasks" };
        ui.label(RichText::new(title).font(theme::semibold(TITLE_SIZE)).color(theme::text_primary()));
        widgets::badge(ui, BadgeKind::Count, &count.to_string());
        // The switch is the only widget in this right-to-left part, so nothing is added after it.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut view = state.view;
            if widgets::segmented(ui, &mut view, &VIEW_SEGMENTS).changed() {
                actions.push(Action::SetView(view));
            }
        });
    });
}

/// Assigned to me | Everyone, Show done, and in the list By date | By project.
fn filter_row(ui: &mut Ui, state: &MyTasksState, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = FILTER_GROUP_GAP;
        let mut is_everyone = state.is_everyone;
        let whose = [
            Segment::new(false, SegmentContent::Text("Assigned to me")),
            Segment::new(true, SegmentContent::Text("Everyone")),
        ];
        if widgets::segmented(ui, &mut is_everyone, &whose).changed() {
            actions.push(Action::SetEveryone(is_everyone));
        }
        if state.view == TasksView::List {
            let mut grouping = state.grouping;
            let groupings = [
                Segment::new(Grouping::Date, SegmentContent::Text("By date")),
                Segment::new(Grouping::Project, SegmentContent::Text("By project")),
            ];
            if widgets::segmented(ui, &mut grouping, &groupings).changed() {
                actions.push(Action::SetGrouping(grouping));
            }
        }
        let mut shows_done = state.shows_done;
        if widgets::switch(ui, &mut shows_done, "Show done").changed() {
            actions.push(Action::SetShowsDone(shows_done));
        }
    });
}

fn list_view(ui: &mut Ui, app: &FrankApp, list: &TaskList, today: &str, actions: &mut Vec<Action>) {
    let state = &app.my_tasks_ui;
    let today = crate::clock::Today { date: today, format: crate::prefs::get().date_format };
    if list.tasks.is_empty() {
        empty_state(ui, state, actions);
        return;
    }
    let groups = match state.grouping {
        Grouping::Date => by_date(list),
        Grouping::Project => by_project(list, &app.ws.projects),
    };
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let width = ui.available_width().min(LIST_MAX_WIDTH);
        for (label, tasks) in groups {
            group_header(ui, &label, tasks.len(), width);
            for task in tasks {
                task_row(ui, &app.ws.people, task, today, width, actions);
            }
            ui.add_space(GROUP_GAP);
        }
    });
}

/// The list's tasks in date groups, in [`DateGroup::ALL`] order. The list is sorted by group already.
fn by_date(list: &TaskList) -> Vec<(String, Vec<&ListedTask>)> {
    let mut groups: Vec<(String, Vec<&ListedTask>)> = Vec::new();
    let mut current = None;
    for task in &list.tasks {
        if current != Some(task.group) {
            current = Some(task.group);
            groups.push((task.group.label().to_owned(), Vec::new()));
        }
        if let Some((_, tasks)) = groups.last_mut() {
            tasks.push(task);
        }
    }
    groups
}

/// The list's tasks per project, in the sidebar's order; inside a project they keep the list's date order.
fn by_project<'a>(list: &'a TaskList, projects: &[BoardId]) -> Vec<(String, Vec<&'a ListedTask>)> {
    let mut per_project: HashMap<BoardId, Vec<&ListedTask>> = HashMap::new();
    for task in &list.tasks {
        per_project.entry(task.entry.project).or_default().push(task);
    }
    let mut groups = Vec::new();
    for project in projects {
        if let Some(tasks) = per_project.remove(project) {
            let name = tasks[0].entry.project_name.clone();
            groups.push((name, tasks));
        }
    }
    groups
}

fn group_header(ui: &mut Ui, label: &str, count: usize, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, GROUP_HEADER_HEIGHT), Sense::hover());
    let painter = ui.painter();
    let label_galley = painter.layout_no_wrap(label.to_owned(), theme::semibold(TEXT_SIZE), theme::text_primary());
    let label_pos = pos2(rect.left() + 4.0, rect.center().y - label_galley.size().y * 0.5);
    let count_x = label_pos.x + label_galley.size().x + 8.0;
    painter.galley(label_pos, label_galley, theme::text_primary());
    let count_galley = painter.layout_no_wrap(count.to_string(), theme::regular(SMALL_SIZE), theme::text_secondary());
    let count_pos = pos2(count_x, rect.center().y - count_galley.size().y * 0.5);
    painter.galley(count_pos, count_galley, theme::text_secondary());
}

/// One task: checkbox, title, where it lives, and its state, due date and assignee chips.
fn task_row(ui: &mut Ui, people: &[Person], task: &ListedTask, today: Today<'_>, width: f32, actions: &mut Vec<Action>) {
    let (rect, response) = ui.allocate_exact_size(vec2(width, TASK_ROW_HEIGHT), Sense::click());
    // The list scrolls: rows out of view are laid out but not painted.
    if !ui.is_rect_visible(rect) {
        return;
    }
    let entry = &task.entry;
    let check_rect = Rect::from_center_size(
        pos2(rect.left() + TASK_PAD_X + CHECK_SIZE * 0.5, rect.center().y),
        vec2(CHECK_SIZE, CHECK_SIZE),
    );
    let check = ui.interact(check_rect.expand(4.0), Id::unique(("fc-my-tasks-check", entry.task)), Sense::click());
    let row_fill = if response.hovered() && !check.hovered() { theme::bg_hover() } else { theme::bg_panel() };
    let painter = ui.painter();
    painter.rect_filled(rect.shrink2(vec2(0.0, 2.0)), CornerRadius::same(TASK_ROW_RADIUS), row_fill);
    paint_checkbox(painter, check_rect, entry.is_done, check.hovered());

    let chips_left = paint_chips(ui, people, task, today, rect);
    let text_left = check_rect.right() + CHECK_GAP;
    let text_width = (chips_left - text_left - CHIP_GAP).max(0.0);
    let title_color = if entry.is_done { theme::text_secondary() } else { theme::text_primary() };
    let title = crate::projects::truncated(ui, &entry.title, theme::medium(TEXT_SIZE), title_color, text_width);
    // A task on a project's own board names the project once.
    let place = if entry.board_name == entry.project_name {
        entry.project_name.clone()
    } else {
        format!("{} / {}", entry.project_name, entry.board_name)
    };
    let place = crate::projects::truncated(ui, &place, theme::regular(SMALL_SIZE), theme::text_secondary(), text_width);
    let title_pos = pos2(text_left, rect.top() + 8.0);
    let place_pos = pos2(text_left, rect.top() + 27.0);
    let title_width = title.size().x;
    let painter = ui.painter();
    painter.galley(title_pos, title, title_color);
    painter.galley(place_pos, place, theme::text_secondary());
    if entry.is_done {
        let y = title_pos.y + 8.0;
        let strike = [pos2(text_left, y), pos2(text_left + title_width, y)];
        painter.line_segment(strike, Stroke::new(1.0, theme::text_secondary()));
    }

    if check.clicked() {
        actions.push(Action::Update(TaskUpdate { is_done: Some(!entry.is_done), ..TaskUpdate::new(entry.task) }));
    } else if response.clicked() {
        actions.push(Action::Open(entry.task));
    }
    let response = response.tooltip("Open on its board. Right-click for its due date.");
    response.context_menu(|ui| due_menu(ui, task, today.date, actions));
}

fn paint_checkbox(painter: &egui::Painter, rect: Rect, is_done: bool, is_hovered: bool) {
    let radius = CornerRadius::same(4);
    if is_done {
        painter.rect_filled(rect, radius, theme::accent());
        icons::paint(painter, rect.shrink(2.0), Icon::Check, theme::palette().text_on_accent);
        return;
    }
    let stroke = if is_hovered { theme::text_secondary() } else { theme::border_control() };
    painter.rect(rect, radius, theme::bg_panel(), Stroke::new(1.5, stroke), StrokeKind::Inside);
}

/// Paints the chips right-aligned in the row: assignees, then the due date, then the state. Returns where the
/// leftmost chip starts, so the text stops before it.
fn paint_chips(ui: &Ui, people: &[Person], task: &ListedTask, today: Today<'_>, rect: Rect) -> f32 {
    let entry = &task.entry;
    let painter = ui.painter();
    let center_y = rect.center().y;
    let mut right = rect.right() - TASK_PAD_X;
    let limit = rect.right() - TASK_PAD_X - CHIPS_MAX_WIDTH;
    for person in entry.assignees.iter().rev() {
        let center = pos2(right - AVATAR_SIZE * 0.5, center_y);
        let fill = person_fill(people, *person);
        painter.circle_filled(center, AVATAR_SIZE * 0.5, theme::color(fill, 1.0));
        let ink = theme::color(palette::text_on(fill), 1.0);
        let letter = painter.layout_no_wrap(initial(people, *person), theme::semibold(SMALL_SIZE), ink);
        painter.galley(center - letter.size() * 0.5, letter, ink);
        right -= AVATAR_SIZE + 2.0;
        if right < limit {
            break;
        }
    }
    if !entry.assignees.is_empty() {
        right -= CHIP_GAP;
    }
    if let Some(due) = &entry.due_date {
        let is_late = task.group == DateGroup::Overdue;
        let (fill, text) = if is_late {
            (overdue_fill(), overdue_text())
        } else {
            (theme::bg_hover(), theme::text_secondary())
        };
        let label = due_label(due, entry.due_time.as_deref(), today);
        right = chip_right_aligned(ui, &label, right, center_y, fill, text) - CHIP_GAP;
    }
    if let Some(state) = &entry.state {
        right = chip_right_aligned(ui, state, right, center_y, theme::bg_hover(), theme::text_secondary()) - CHIP_GAP;
    }
    right
}

/// A text chip whose right edge is `right`. Returns its left edge.
pub(crate) fn chip_right_aligned(ui: &Ui, label: &str, right: f32, center_y: f32, fill: Color32, text: Color32) -> f32 {
    let painter = ui.painter();
    let galley = painter.layout_no_wrap(label.to_owned(), theme::medium(SMALL_SIZE), text);
    let width = galley.size().x + CHIP_PAD_X * 2.0;
    let top_left = pos2(right - width, center_y - CHIP_HEIGHT * 0.5);
    let chip = Rect::from_min_max(top_left, pos2(right, center_y + CHIP_HEIGHT * 0.5));
    painter.rect_filled(chip, theme::RADIUS_SM, fill);
    painter.galley(pos2(chip.left() + CHIP_PAD_X, center_y - galley.size().y * 0.5), galley, text);
    chip.left()
}

/// The right-click menu of a task: open it, mark it done, move its due date (no past dates, DR8.1).
pub(crate) fn due_menu(ui: &mut Ui, task: &ListedTask, today: &str, actions: &mut Vec<Action>) {
    let entry = &task.entry;
    if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::ArrowSquareOut), "Open on its board", "").clicked() {
        actions.push(Action::Open(entry.task));
        ui.close();
    }
    let done_label = if entry.is_done { "Mark not done" } else { "Mark done" };
    if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::Check), done_label, "").clicked() {
        actions.push(Action::Update(TaskUpdate { is_done: Some(!entry.is_done), ..TaskUpdate::new(entry.task) }));
        ui.close();
    }
    widgets::menu_separator(ui);
    widgets::menu_header(ui, "Due date");
    for (label, days) in QUICK_DATES {
        if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::Calendar), label, "").clicked() {
            let new_date = dates::add_days(today, days);
            actions.push(Action::Update(due_change(task, new_date)));
            ui.close();
        }
    }
    let no_date = |ui: &mut Ui| widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::X), "No due date", "");
    if entry.due_date.is_some() && no_date(ui).clicked() {
        actions.push(Action::Update(due_change(task, None)));
        ui.close();
    }
}

fn due_change(task: &ListedTask, new_date: Option<String>) -> TaskUpdate {
    let entry = &task.entry;
    TaskUpdate::due_change(entry.task, entry.due_date.as_deref(), entry.reminder.as_deref(), new_date)
}

/// Space above the empty state, so it sits in the upper part of the screen.
const EMPTY_TOP_GAP: f32 = 64.0;

fn empty_state(ui: &mut Ui, state: &MyTasksState, actions: &mut Vec<Action>) {
    ui.add_space(EMPTY_TOP_GAP);
    if state.is_everyone {
        let text = "Add a to-do list or a kanban to a board.";
        widgets::empty_state(ui, Icon::ListChecks, "No open tasks", text, "");
        return;
    }
    let text = "Assign yourself in a task's \u{2026} menu or in a ticket's details.";
    let action = widgets::empty_state(ui, Icon::ListChecks, "Nothing assigned to you", text, "Show everyone's tasks");
    if action.is_some_and(|button| button.clicked()) {
        actions.push(Action::SetEveryone(true));
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::command::ItemCreate;
    use fc_core::ids::PersonId;
    use fc_core::tasks::TodoTaskAt;
    use fc_core::{ItemKind, v2};

    /// An app on a new project holding one to-do list with the given tasks (JSON).
    fn app_with_tasks(name: &str, tasks: serde_json::Value) -> (FrankApp, BoardId, fc_core::Id, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("fc-my-tasks-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir.clone()));
        let create = Command::ProjectCreate(fc_core::command::ProjectCreate { name: "Manor".into() });
        let board = app.dispatch(create).unwrap().boards[0];
        let kind: ItemKind = serde_json::from_value(serde_json::json!({ "Todo": { "tasks": tasks } })).unwrap();
        let pos = Some(v2(0.0, 0.0));
        let create = ItemCreate { board, kind, pos, size: None, name: None, wall: None, index: None };
        let list = app.dispatch(Command::ItemCreate(create)).unwrap().items[0];
        (app, board, list, dir)
    }

    fn frame(ctx: &egui::Context, app: &mut FrankApp) {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0));
        app.canvas.rect = screen;
        let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| show(app, ui.ctx()));
        output.textures_delta.clear(); // no renderer in tests
    }

    fn listed(app: &FrankApp) -> Vec<String> {
        let cached = app.my_tasks_ui.cache.as_ref().expect("read on the last frame");
        cached.list.tasks.iter().map(|task| task.entry.title.clone()).collect()
    }

    #[test]
    fn my_tasks_lists_the_users_tasks_and_ticking_one_takes_it_off_the_list() {
        let tasks = serde_json::json!([{ "text": "Rent a hearse", "assignees": [0] }, { "text": "Not mine" }]);
        let (mut app, board, list, dir) = app_with_tasks("list", tasks);
        let ctx = egui::Context::default();
        open(&mut app);
        frame(&ctx, &mut app);
        assert!(listed(&app).contains(&"Rent a hearse".to_owned()));
        assert!(!listed(&app).contains(&"Not mine".to_owned()));

        let task = TaskRef::Todo(TodoTaskAt { board, item: list, task: fc_core::ids::TaskId(1) });
        apply(&mut app, Action::Update(TaskUpdate { is_done: Some(true), ..TaskUpdate::new(task) }));
        frame(&ctx, &mut app);
        assert!(!listed(&app).contains(&"Rent a hearse".to_owned()), "the list is read again after the command");
        apply(&mut app, Action::SetEveryone(true));
        apply(&mut app, Action::SetShowsDone(true));
        frame(&ctx, &mut app);
        assert!(listed(&app).contains(&"Not mine".to_owned()));
        assert!(listed(&app).contains(&"Rent a hearse".to_owned()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn opening_a_task_shows_its_board_with_its_card_selected() {
        let (mut app, board, list, dir) = app_with_tasks("open", serde_json::json!([{ "text": "Fog" }]));
        let other = app.ws.projects[0];
        app.open_board(other);
        open(&mut app);
        let task = TaskRef::Todo(TodoTaskAt { board, item: list, task: fc_core::ids::TaskId(1) });
        apply(&mut app, Action::Open(task));
        assert!(!app.my_tasks_ui.is_open);
        assert_eq!(app.current, board);
        assert_eq!(app.sel.items, [list]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_calendar_reads_the_days_of_its_month_or_week() {
        let today = crate::clock::today();
        let tasks = serde_json::json!([{ "text": "Séance", "assignees": [0], "due_date": today, "due_time": "21:00" }]);
        let (mut app, _, _, dir) = app_with_tasks("calendar", tasks);
        let ctx = egui::Context::default();
        open(&mut app);
        apply(&mut app, Action::SetView(TasksView::Month));
        frame(&ctx, &mut app);
        let args = &app.my_tasks_ui.cache.as_ref().unwrap().args;
        assert_eq!(args.from.clone().zip(args.to.clone()), calendar::month_range(&today));
        assert!(listed(&app).contains(&"Séance".to_owned()));
        apply(&mut app, Action::SetView(TasksView::Week));
        frame(&ctx, &mut app);
        let args = &app.my_tasks_ui.cache.as_ref().unwrap().args;
        assert_eq!(args.from.clone().zip(args.to.clone()), calendar::week_range(&today));
        assert!(listed(&app).contains(&"Séance".to_owned()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn opening_my_tasks_closes_the_dashboard_and_the_dashboard_on_top_closes_my_tasks() {
        let (mut app, _, _, dir) = app_with_tasks("dashboard", serde_json::json!([]));
        crate::dashboard::open(&mut app);
        toggle(&mut app);
        assert!(app.my_tasks_ui.is_open && !app.dashboard_ui.is_open);
        crate::dashboard::open(&mut app);
        frame(&egui::Context::default(), &mut app);
        assert!(!app.my_tasks_ui.is_open);
        assert_eq!(PersonId::LOCAL, app.ws.people[0].id);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
