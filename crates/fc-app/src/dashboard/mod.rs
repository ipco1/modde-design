//! The projects dashboard (DR1.4): every project as a card with its cover or a thumbnail of its root board, as a
//! sortable table, or as a kanban by status, with a status filter and the boards opened lately. It also holds the
//! project dialogs (new project with description and cover, project details) and the project actions the sidebar
//! shares: open where you left it, change status, duplicate, delete.
//!
//! [`show`] is called once per frame after the canvas and panels, so the dashboard draws over the canvas (never
//! over the sidebar) when it is open. Every change goes through a `Command` (`project_update`, `project_create`,
//! `project_duplicate`, `board_rename`, `board_delete`); what the dashboard lists is `project_dashboard::project_list`,
//! the same list the MCP tool `project_list` returns. Opening the dashboard is view state (UI-only).
//!
//! Files: `views.rs` (grid, table, kanban), `card.rs` (a project card and its thumbnail), `dialog.rs` (new project
//! and details). Where the user left each project is `resume.rs`.

mod card;
mod dialog;
mod views;

use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::projects::View;
use crate::resume::{self, ResumeState};
use crate::shortcuts::{Binding, Keys, Scope, command_shift};
use crate::theme;
use eframe::egui::{
    self, Color32, CornerRadius, Id, Key, Order, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, vec2,
};
use fc_core::author::unix_ms_now;
use fc_core::command::{BoardDelete, ProjectCreate};
use fc_core::project_dashboard::{ProjectListArgs, ProjectSort, ProjectSummary, project_list};
use fc_core::project_info::{ProjectCommand, ProjectDuplicate, ProjectStatus, ProjectUpdate};
use fc_core::view_state::RecentTarget;
use fc_core::{BoardId, Command};

/// Ctrl+Shift+H opens or closes the dashboard ("home").
pub const BINDINGS: &[Binding] =
    &[Binding { keys: Keys::Consume(&[command_shift(Key::H)]), scope: Scope::App, run: toggle }];

/// Space between the canvas edge and the dashboard's content.
const PAGE_MARGIN: f32 = 32.0;
const TITLE_SIZE: f32 = 20.0;
const TEXT_SIZE: f32 = 13.0;
const SMALL_SIZE: f32 = 12.0;
const CHIP_HEIGHT: f32 = 28.0;
const CHIP_RADIUS: u8 = 14;
/// Entries shown in the Recent row.
const RECENT_SHOWN: usize = 8;
const RECENT_MAX_WIDTH: f32 = 220.0;
/// Below the title row, the filter row and the recent row.
const ROW_GAP: f32 = 16.0;

/// What the dashboard remembers between frames.
#[derive(Default)]
pub struct DashboardState {
    pub is_open: bool,
    view: DashboardView,
    /// Statuses the filter chips keep. Empty = every project.
    statuses: Vec<ProjectStatus>,
    sort: ProjectSort,
    is_descending: bool,
    dialog: Option<dialog::ProjectDialog>,
    /// The project waiting for the delete confirmation.
    confirm_delete: Option<BoardId>,
    /// Where the user left each project (`resume.rs`).
    pub resume: ResumeState,
}

/// The dashboard's three views (DR1.4.1–DR1.4.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DashboardView {
    #[default]
    Grid,
    Table,
    Kanban,
}

impl DashboardView {
    const ALL: [DashboardView; 3] = [DashboardView::Grid, DashboardView::Table, DashboardView::Kanban];

    fn label(self) -> &'static str {
        match self {
            DashboardView::Grid => "Grid",
            DashboardView::Table => "Table",
            DashboardView::Kanban => "Kanban",
        }
    }
}

/// Something the user asked for while the dashboard (or the sidebar's project menu) was drawn. Applied after
/// drawing, when nothing borrows the app.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Action {
    OpenProject(BoardId),
    OpenRecent(RecentTarget),
    SetStatus(BoardId, ProjectStatus),
    Details(BoardId),
    Duplicate(BoardId),
    AskDelete(BoardId),
    NewProject,
    Close,
    SetView(DashboardView),
    ToggleStatus(ProjectStatus),
    ClearStatuses,
    SortBy(ProjectSort),
}

/// Runs resuming, then draws the dashboard and the project dialogs when they are open.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    resume::track(app, ctx);
    let mut actions = Vec::new();
    if app.dashboard_ui.is_open {
        overlay(app, ctx, &mut actions);
    }
    dialog::show(app, ctx);
    delete_confirmation(app, ctx);
    for action in actions {
        apply(app, action);
    }
}

/// Opens the dashboard. The canvas selection is cleared so canvas keys can't act on a board the user can't see.
pub fn open(app: &mut FrankApp) {
    app.dashboard_ui.is_open = true;
    app.sel.clear();
    app.canvas.editing = None;
}

/// While the dashboard is open it takes the canvas's place: the board, its islands (breadcrumb, toolbar, zoom) and
/// its media aren't drawn or interactive under it, so an open dashboard costs no board work. Keeps the canvas rect
/// current, since the dashboard draws in it. Returns true when the dashboard is open.
pub fn covers_canvas(app: &mut FrankApp, ui: &Ui) -> bool {
    if !app.dashboard_ui.is_open {
        return false;
    }
    app.canvas.rect = ui.available_rect_before_wrap();
    true
}

/// Whether Home (pen `08 · Inicio`) takes the whole window instead of the Draft shell.
// ponytail: false until the Home screen is built; then the dashboard stops covering only the canvas.
pub fn covers_window(_app: &FrankApp) -> bool {
    false
}

/// Draws Home over the whole window: its own top bar, sidebar and the project grid or list.
pub fn show_home(app: &mut FrankApp, ui: &mut Ui) {
    let _ = (app, ui);
}

pub fn toggle(app: &mut FrankApp) {
    if app.dashboard_ui.is_open {
        app.dashboard_ui.is_open = false;
    } else {
        open(app);
    }
}

pub(crate) fn apply(app: &mut FrankApp, action: Action) {
    match action {
        Action::OpenProject(project) => {
            app.dashboard_ui.is_open = false;
            resume::open_project(app, project);
        }
        Action::OpenRecent(target) => {
            app.dashboard_ui.is_open = false;
            // ponytail: a recent document opens its board; opening it in the page editor waits for DR5.3.
            app.open_board(target.board());
        }
        Action::SetStatus(project, status) => set_status(app, project, status),
        Action::Details(project) => dialog::open_details(app, project),
        Action::Duplicate(project) => duplicate(app, project),
        Action::AskDelete(project) => app.dashboard_ui.confirm_delete = Some(project),
        Action::NewProject => dialog::open_new(app),
        Action::Close => app.dashboard_ui.is_open = false,
        Action::SetView(view) => app.dashboard_ui.view = view,
        Action::ToggleStatus(status) => {
            let statuses = &mut app.dashboard_ui.statuses;
            match statuses.iter().position(|kept| *kept == status) {
                Some(index) => {
                    statuses.remove(index);
                }
                None => statuses.push(status),
            }
        }
        Action::ClearStatuses => app.dashboard_ui.statuses.clear(),
        Action::SortBy(sort) => {
            let state = &mut app.dashboard_ui;
            state.is_descending = state.sort == sort && !state.is_descending;
            state.sort = sort;
        }
    }
}

fn set_status(app: &mut FrankApp, project: BoardId, status: ProjectStatus) {
    if app.ws.project_info(project).status == status {
        return;
    }
    let update = ProjectUpdate { project, status: Some(status), ..Default::default() };
    // An error (the project was deleted meanwhile) is already on the status line.
    let _ = app.dispatch(Command::Project(ProjectCommand::Update(update)));
}

fn duplicate(app: &mut FrankApp, project: BoardId) {
    let duplicate = ProjectDuplicate { project, name: None };
    if let Ok(outcome) = app.dispatch(Command::Project(ProjectCommand::Duplicate(duplicate)))
        && let Some(copy) = outcome.boards.first().and_then(|copy| app.ws.board(*copy))
    {
        app.status = format!("Duplicated as \"{}\"", copy.name);
    }
}

/// Creates a project from the new project dialog: one gesture, so one undo step. A chosen template fills the new
/// root board (DR1.1.1), with its sample content.
fn create_project(app: &mut FrankApp, fields: dialog::Fields) -> Option<BoardId> {
    let create = ProjectCreate { name: fields.name };
    let project = *app.dispatch(Command::ProjectCreate(create)).ok()?.boards.first()?;
    if let Some(template) = fields.template {
        crate::templates::apply(app, template, project, true);
    }
    let update = ProjectUpdate {
        project,
        description: Some(fields.description).filter(|text| !text.trim().is_empty()),
        cover: fields.cover.map(Some),
        status: Some(fields.status).filter(|status| *status != ProjectStatus::default()),
        ..ProjectUpdate::default()
    };
    let has_fields = update.description.is_some() || update.cover.is_some() || update.status.is_some();
    if has_fields {
        // The project was just created, so this can't fail.
        let _ = app.dispatch(Command::Project(ProjectCommand::Update(update)));
    }
    Some(project)
}

/// Every project as the dashboard shows it: the filter and the order from the state, and board and card counts
/// read through [`View`] (the current board's canvas lives outside the workspace).
fn summaries(app: &FrankApp) -> Vec<ProjectSummary> {
    let state = &app.dashboard_ui;
    let args = ProjectListArgs {
        statuses: state.statuses.clone(),
        sort: state.sort,
        is_descending: state.is_descending,
    };
    let view = View::of(app);
    let mut list = project_list(&app.ws, &args);
    for summary in &mut list {
        summary.boards = view.descendants(summary.id);
        summary.cards = view.count(summary.id);
    }
    list
}

fn overlay(app: &mut FrankApp, ctx: &egui::Context, actions: &mut Vec<Action>) {
    let rect = app.canvas.rect;
    let projects = summaries(app);
    let now_ms = unix_ms_now();
    let area = egui::Area::new(Id::unique("fc-dashboard")).order(Order::Middle).fixed_pos(rect.min).constrain(false);
    area.show(ctx, |ui| {
        ui.set_min_size(rect.size());
        ui.set_max_size(rect.size());
        ui.set_clip_rect(rect);
        ui.painter().rect_filled(rect, 0.0, theme::bg_canvas());
        // Takes the clicks and drags that land on the background, so they never reach the canvas underneath.
        ui.interact(rect, Id::unique("fc-dashboard-background"), Sense::click_and_drag());
        let content = rect.shrink(PAGE_MARGIN);
        ui.scope_builder(UiBuilder::new().max_rect(content), |ui| {
            title_row(ui, projects.len(), app.dashboard_ui.view, actions);
            ui.add_space(ROW_GAP);
            filter_row(ui, app, actions);
            recent_row(ui, app, actions);
            ui.add_space(ROW_GAP);
            views::show(ui, app, &projects, now_ms, actions);
        });
    });
    let is_dialog_open = app.dashboard_ui.dialog.is_some() || app.dashboard_ui.confirm_delete.is_some();
    if !is_dialog_open && ctx.input(|input| input.key_pressed(Key::Escape)) {
        actions.push(Action::Close);
    }
}

fn title_row(ui: &mut Ui, count: usize, current: DashboardView, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.set_height(36.0);
        if icons::icon_button(ui, Icon::ArrowLeft, 16.0, false).on_hover_text("Back to the board (Esc)").clicked() {
            actions.push(Action::Close);
        }
        ui.add_space(4.0);
        ui.label(RichText::new("Projects").font(theme::semibold(TITLE_SIZE)).color(theme::text_primary()));
        ui.label(RichText::new(count.to_string()).font(theme::regular(TEXT_SIZE)).color(theme::text_secondary()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if primary_button(ui, "New project").clicked() {
                actions.push(Action::NewProject);
            }
            ui.add_space(12.0);
            segmented(ui, current, actions);
        });
    });
}

/// The blue button for the main action of a screen.
pub(crate) fn primary_button(ui: &mut Ui, text: &str) -> egui::Response {
    let label = RichText::new(text).font(theme::medium(TEXT_SIZE)).color(Color32::WHITE);
    let button = egui::Button::new(label).fill(theme::accent()).corner_radius(8).min_size(vec2(0.0, 32.0));
    ui.add(button)
}

/// Grid | Table | Kanban. Drawn right to left, so the entries are added in reverse.
fn segmented(ui: &mut Ui, current: DashboardView, actions: &mut Vec<Action>) {
    egui::Frame::new().fill(theme::bg_section()).corner_radius(8).inner_margin(2).show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for view in DashboardView::ALL.iter().rev() {
            let is_current = *view == current;
            let color = if is_current { theme::text_primary() } else { theme::text_secondary() };
            let label = RichText::new(view.label()).font(theme::medium(TEXT_SIZE)).color(color);
            let fill = if is_current { theme::bg_panel() } else { Color32::TRANSPARENT };
            let button = egui::Button::new(label).fill(fill).corner_radius(6).min_size(vec2(64.0, 28.0));
            if ui.add(button).clicked() {
                actions.push(Action::SetView(*view));
            }
        }
    });
}

/// "All" and one chip per status (DR1.4.5). Several statuses can be kept at once.
fn filter_row(ui: &mut Ui, app: &FrankApp, actions: &mut Vec<Action>) {
    let statuses = &app.dashboard_ui.statuses;
    let counts: Vec<usize> = ProjectStatus::ALL
        .iter()
        .map(|status| app.ws.projects.iter().filter(|p| app.ws.project_info(**p).status == *status).count())
        .collect();
    ui.horizontal(|ui| {
        if chip(ui, "All", None, statuses.is_empty()).clicked() {
            actions.push(Action::ClearStatuses);
        }
        for (status, count) in ProjectStatus::ALL.iter().zip(counts) {
            let label = format!("{}  {count}", status.label());
            if chip(ui, &label, Some(status_color(*status)), statuses.contains(status)).clicked() {
                actions.push(Action::ToggleStatus(*status));
            }
        }
    });
}

/// A rounded toggle chip, with an optional status dot (also My tasks' filters).
pub(crate) fn chip(ui: &mut Ui, text: &str, dot: Option<Color32>, is_on: bool) -> egui::Response {
    let font = theme::medium(SMALL_SIZE);
    let text_color = if is_on { theme::accent() } else { theme::text_secondary() };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, text_color);
    let dot_space = if dot.is_some() { 14.0 } else { 0.0 };
    let size = vec2(galley.size().x + dot_space + 24.0, CHIP_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = match (is_on, response.hovered()) {
        (true, _) => theme::accent_subtle(),
        (false, true) => theme::bg_hover(),
        (false, false) => theme::bg_panel(),
    };
    let stroke = if is_on { theme::accent() } else { theme::border() };
    let painter = ui.painter();
    painter.rect(rect, CornerRadius::same(CHIP_RADIUS), fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
    let mut x = rect.left() + 12.0;
    if let Some(color) = dot {
        painter.circle_filled(egui::pos2(x + 4.0, rect.center().y), 4.0, color);
        x += dot_space;
    }
    painter.galley(egui::pos2(x, rect.center().y - galley.size().y * 0.5), galley, text_color);
    response
}

/// Boards and documents opened lately (DR1.4.4), with the project each is in.
fn recent_row(ui: &mut Ui, app: &FrankApp, actions: &mut Vec<Action>) {
    let recent = resume::recent(app);
    if recent.is_empty() {
        return;
    }
    ui.add_space(ROW_GAP);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Recent").font(theme::medium(SMALL_SIZE)).color(theme::text_secondary()));
        ui.add_space(4.0);
        for entry in recent.iter().filter(|entry| app.ws.board(entry.target.board()).is_some()).take(RECENT_SHOWN) {
            if recent_chip(ui, app, entry.target).clicked() {
                actions.push(Action::OpenRecent(entry.target));
            }
        }
    });
}

fn recent_chip(ui: &mut Ui, app: &FrankApp, target: RecentTarget) -> egui::Response {
    let board = target.board();
    let project = app.ws.project_of(board);
    let board_name = app.ws.board(board).map_or("", |b| b.name.as_str());
    let (icon, name) = match target {
        RecentTarget::Board { .. } => {
            let kind = app.ws.board(board).map_or(fc_core::BoardKind::Board, |found| found.kind);
            (crate::boards::icon::kind_icon(kind), board_name.to_owned())
        }
        RecentTarget::Document { item, .. } => {
            let doc = View::of(app).doc_of(board);
            let name = doc.and_then(|doc| doc.item(item)).map_or("Document".to_owned(), |item| item.name.clone());
            (Icon::Note, name)
        }
    };
    let project_name = match app.ws.board(project) {
        Some(project_board) if project != board => project_board.name.clone(),
        _ => String::new(),
    };
    let text = if project_name.is_empty() { name } else { format!("{name} · {project_name}") };
    let galley = crate::projects::truncated(ui, &text, theme::regular(SMALL_SIZE), theme::text_primary(), RECENT_MAX_WIDTH);
    let size = vec2(12.0 + 16.0 + 8.0 + galley.size().x + 12.0, CHIP_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = if response.hovered() { theme::bg_hover() } else { theme::bg_panel() };
    ui.painter().rect(rect, CornerRadius::same(CHIP_RADIUS), fill, Stroke::new(1.0, theme::border()), StrokeKind::Inside);
    let icon_rect = Rect::from_center_size(egui::pos2(rect.left() + 20.0, rect.center().y), vec2(16.0, 16.0));
    icons::paint(ui.painter(), icon_rect, icon, theme::text_secondary());
    let text_pos = egui::pos2(icon_rect.right() + 8.0, rect.center().y - galley.size().y * 0.5);
    ui.painter().galley(text_pos, galley, theme::text_primary());
    response
}

/// The colour of a status's dot. Colour means state here: grey for not started, blue for moving, green for done.
// ponytail: the status colours are mine (grey, grey, accent blue, green); the v3 frame has no status.
pub(crate) fn status_color(status: ProjectStatus) -> Color32 {
    match status {
        ProjectStatus::Backlog => theme::text_secondary(),
        ProjectStatus::Todo => theme::text_secondary(),
        ProjectStatus::InProgress => theme::accent(),
        ProjectStatus::Completed => theme::success(),
    }
}

/// The project menu of a dashboard card or row and of a sidebar project row: open, details, status, duplicate,
/// delete. Returns true when an entry was picked.
pub(crate) fn project_menu(ui: &mut Ui, project: BoardId, status: ProjectStatus, actions: &mut Vec<Action>) -> bool {
    let picked_before = actions.len();
    ui.set_min_width(200.0);
    if ui.button("Open").clicked() {
        actions.push(Action::OpenProject(project));
    }
    project_entries(ui, project, status, actions);
    ui.separator();
    if ui.button(RichText::new("Delete…").color(theme::danger())).clicked() {
        actions.push(Action::AskDelete(project));
    }
    let is_picked = actions.len() > picked_before;
    if is_picked {
        ui.close();
    }
    is_picked
}

/// Details, status and duplicate: the entries every project menu has (the sidebar adds them to its own).
pub(crate) fn project_entries(ui: &mut Ui, project: BoardId, status: ProjectStatus, actions: &mut Vec<Action>) {
    if ui.button("Project details…").clicked() {
        actions.push(Action::Details(project));
    }
    ui.menu_button("Status", |ui| {
        for choice in ProjectStatus::ALL {
            if ui.radio(choice == status, choice.label()).clicked() {
                actions.push(Action::SetStatus(project, choice));
            }
        }
    });
    if ui.button("Duplicate project").clicked() {
        actions.push(Action::Duplicate(project));
    }
}

/// "Delete "Manor" and its 3 boards?" (DR1.6). Undo brings it back.
fn delete_confirmation(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(project) = app.dashboard_ui.confirm_delete else { return };
    let Some(board) = app.ws.board(project) else {
        app.dashboard_ui.confirm_delete = None;
        return;
    };
    let question = match View::of(app).descendants(project) {
        0 => format!("Delete \"{}\"?", board.name),
        1 => format!("Delete \"{}\" and its board?", board.name),
        count => format!("Delete \"{}\" and its {count} boards?", board.name),
    };
    let mut is_confirmed = false;
    let mut is_cancelled = false;
    let modal = egui::Modal::new(Id::unique("fc-dashboard-delete")).show(ctx, |ui| {
        ui.set_width(320.0);
        ui.label(RichText::new(question).font(theme::semibold(TEXT_SIZE + 1.0)).color(theme::text_primary()));
        ui.add_space(4.0);
        // ponytail: deleting is permanent until the trash exists (DR11.4); undo (Ctrl+Z) brings it back meanwhile.
        let note = "Everything inside it is deleted too. Undo (Ctrl+Z) brings it back.";
        ui.label(RichText::new(note).font(theme::regular(SMALL_SIZE)).color(theme::text_secondary()));
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            let delete = RichText::new("Delete").font(theme::medium(TEXT_SIZE)).color(Color32::WHITE);
            is_confirmed = ui.add(egui::Button::new(delete).fill(theme::danger()).corner_radius(8)).clicked();
            is_cancelled = ui.button("Cancel").clicked();
        });
    });
    if is_confirmed {
        app.dashboard_ui.confirm_delete = None;
        // An error is already on the status line.
        let _ = app.dispatch(Command::BoardDelete(BoardDelete { board: project }));
    } else if is_cancelled || modal.should_close() {
        app.dashboard_ui.confirm_delete = None;
    }
}

/// "Just now", "5 min ago", "3 h ago", "2 d ago", then the date ("Nov 3, 2026", in UTC).
pub(crate) fn changed_label(at_ms: u64, now_ms: u64) -> String {
    const MINUTE_MS: u64 = 60_000;
    const HOUR_MS: u64 = 60 * MINUTE_MS;
    const DAY_MS: u64 = 24 * HOUR_MS;
    const WEEK_MS: u64 = 7 * DAY_MS;
    let age_ms = now_ms.saturating_sub(at_ms);
    match age_ms {
        0..MINUTE_MS => "Just now".to_owned(),
        MINUTE_MS..HOUR_MS => format!("{} min ago", age_ms / MINUTE_MS),
        HOUR_MS..DAY_MS => format!("{} h ago", age_ms / HOUR_MS),
        DAY_MS..WEEK_MS => format!("{} d ago", age_ms / DAY_MS),
        _ => calendar_date(at_ms / DAY_MS),
    }
}

/// "Nov 3, 2026" for a day counted from 1970-01-01 (proleptic Gregorian, Howard Hinnant's `civil_from_days`).
fn calendar_date(days_since_epoch: u64) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let days = days_since_epoch + 719_468;
    let era = days / 146_097;
    let day_of_era = days % 146_097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    let month_name = MONTHS[usize::try_from(month - 1).unwrap_or(0)];
    format!("{month_name} {day}, {year}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_read_as_minutes_hours_days_then_the_date() {
        let now = 1_795_000_000_000;
        assert_eq!(changed_label(now - 5_000, now), "Just now");
        assert_eq!(changed_label(now - 5 * 60_000, now), "5 min ago");
        assert_eq!(changed_label(now - 3 * 3_600_000, now), "3 h ago");
        assert_eq!(changed_label(now - 2 * 86_400_000, now), "2 d ago");
        assert_eq!(changed_label(now + 1_000, now), "Just now", "a clock that went back isn't negative");
        assert_eq!(calendar_date(0), "Jan 1, 1970");
        // 2026-11-22 is day 20 779 since the epoch.
        assert_eq!(calendar_date(20_779), "Nov 22, 2026");
        assert_eq!(calendar_date(11_016), "Feb 29, 2000");
    }

    #[test]
    fn sorting_twice_by_the_same_column_reverses_it() {
        let dir = std::env::temp_dir().join(format!("fc-dashboard-sort-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir.clone()));
        apply(&mut app, Action::SortBy(ProjectSort::Name));
        assert!(!app.dashboard_ui.is_descending);
        apply(&mut app, Action::SortBy(ProjectSort::Name));
        assert!(app.dashboard_ui.is_descending);
        apply(&mut app, Action::SortBy(ProjectSort::Changed));
        assert!(!app.dashboard_ui.is_descending && app.dashboard_ui.sort == ProjectSort::Changed);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_status_menu_and_the_kanban_drop_change_the_status_through_a_command() {
        let dir = std::env::temp_dir().join(format!("fc-dashboard-status-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir.clone()));
        let project = app.ws.projects[0];
        apply(&mut app, Action::SetStatus(project, ProjectStatus::Completed));
        assert_eq!(app.ws.project_info(project).status, ProjectStatus::Completed);
        app.undo();
        assert_ne!(app.ws.project_info(project).status, ProjectStatus::Completed, "it is an undo step");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_new_project_from_the_dialog_gets_its_description_and_status_in_one_undo_step() {
        let dir = std::env::temp_dir().join(format!("fc-dashboard-create-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir.clone()));
        app.commit_history();
        let before = app.ws.projects.len();
        let fields = dialog::Fields {
            name: "Crypt".into(),
            description: "Act III".into(),
            status: ProjectStatus::Backlog,
            cover: None,
            template: None,
        };
        let project = create_project(&mut app, fields).unwrap();
        assert_eq!(app.ws.project_info(project).description, "Act III");
        assert_eq!(app.ws.project_info(project).status, ProjectStatus::Backlog);
        app.commit_history();
        app.undo();
        assert_eq!(app.ws.projects.len(), before);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
