//! Home (pen `08 · Inicio`, H-01..H-06; DR1.4): the screen that takes the whole window while it is open. Its own
//! top bar (search, New project, theme, notifications, the user), a sidebar (Recent, All projects, Shared with me,
//! Templates, Trash, Favourites) and the projects of the open section as a grid of cards, a list or a kanban by
//! status, with a status filter and an order. It also holds the project dialogs (new project, details, rename,
//! move to trash), the project actions the left panel shares, and the empty project's "Start your idea" (D-01).
//!
//! Every change goes through a `Command` (`project_create`, `project_update`, `project_duplicate`, `board_rename`,
//! `board_delete`, `favourite_add`/`favourite_remove`, `template_apply`, `item_create`). "Remove from recents" is
//! view state (`resume.rs`, MCP `recent_remove`). What Home lists is `project_dashboard::project_list`, the list the
//! MCP tool `project_list` returns. Opening Home, the section, filter, order and view are view state (UI-only).
//!
//! Files: `home.rs` (layout), `bar.rs` (top bar), `sidebar.rs`, `views.rs` (grid, list, kanban), `card.rs` (a
//! project card, a template tile and their thumbnails), `menu.rs` (the project menu and the header menus),
//! `dialog.rs` (the dialogs), `start.rs` (the empty states), `listing.rs` (what is listed), `shelf.rs` (the
//! templates on offer). Where the user left each project is `resume.rs`.

mod bar;
mod card;
mod dialog;
mod home;
mod listing;
mod menu;
mod shelf;
mod sidebar;
mod start;
mod views;

use crate::app::FrankApp;
use crate::resume::{self, ResumeState};
use crate::shortcuts::{Binding, Group, Keys, Scope, command_shift};
use crate::theme;
use eframe::egui::{self, Color32, Key, Ui};
use fc_core::command::ProjectCreate;
use fc_core::favourites::{FavouriteAdd, FavouriteCommand, FavouriteRemove, FavouriteTarget};
use fc_core::project_dashboard::ProjectSort;
use fc_core::project_info::{ProjectCommand, ProjectDuplicate, ProjectStatus, ProjectUpdate};
use fc_core::templates::TemplateRef;
use fc_core::{BoardId, Command};

pub(crate) use menu::project_entries;
pub(crate) use start::is_empty_project_root;
use crate::i18n::trf;

/// Ctrl+Shift+H opens or closes Home.
pub const BINDINGS: &[Binding] = &[Binding {
    id: "app.home",
    name: "Show or hide Home",
    group: Group::App,
    keys: Keys::Consume(&[command_shift(Key::H)]),
    scope: Scope::App,
    run: toggle,
}];

/// What Home remembers between frames.
#[derive(Default)]
pub struct DashboardState {
    pub is_open: bool,
    section: HomeSection,
    view: DashboardView,
    /// Statuses the filter keeps. Empty = every project.
    statuses: Vec<ProjectStatus>,
    sort: ProjectSort,
    is_descending: bool,
    /// The list follows a column (`sort`); otherwise the project opened most recently comes first.
    sorts_by_column: bool,
    dialog: Option<dialog::ProjectDialog>,
    rename: Option<dialog::RenameDialog>,
    /// The project waiting for the "move to trash" confirmation.
    confirm_delete: Option<BoardId>,
    listing: listing::ListingCache,
    shelf: shelf::TemplateShelf,
    /// Where the user left each project (`resume.rs`).
    pub resume: ResumeState,
    /// Empty projects whose "Start your idea" popup was closed this session (D-01), so it doesn't come back.
    dismissed_starts: std::collections::HashSet<BoardId>,
}

/// The sections of Home's sidebar that show something in the content area.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum HomeSection {
    /// The projects opened lately, most recent first (H-02).
    // ponytail: the pen's Recent shows projects only, so the row of recent boards and documents that Home had is
    // gone; they are what an empty Ctrl+K search lists. Ask the owner whether Home should show them again.
    #[default]
    Recent,
    /// Every project (H-03).
    AllProjects,
    /// Projects filed in Drafts, separate from their workflow status.
    Drafts,
    /// The template library; picking one starts a new project from it.
    Templates,
}

/// Home's three views of the same projects (DR1.4.1–DR1.4.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DashboardView {
    #[default]
    Grid,
    /// The list (pen H-03), sortable by its column headers.
    Table,
    Kanban,
}

/// The orders Home's order menu offers. A click on a list column header can also sort by owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HomeOrder {
    LastOpened,
    LastChange,
    Name,
    Status,
}

impl HomeOrder {
    const ALL: [HomeOrder; 4] = [HomeOrder::LastOpened, HomeOrder::LastChange, HomeOrder::Name, HomeOrder::Status];

    fn label(self) -> &'static str {
        match self {
            HomeOrder::LastOpened => "Last opened",
            HomeOrder::LastChange => "Last change",
            HomeOrder::Name => "Name",
            HomeOrder::Status => "Status",
        }
    }
}

/// Something the user asked for on Home (or in the left panel's project menu). Applied after drawing, when nothing
/// borrows the app.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Action {
    OpenProject(BoardId),
    /// Opens the project, then its design space, as the mode switcher's Design does (`design::open_or_create_design_space`).
    OpenProjectInDesign(BoardId),
    SetStatus(BoardId, ProjectStatus),
    SetDraft(BoardId, bool),
    Details(BoardId),
    Rename(BoardId),
    Duplicate(BoardId),
    ToggleFavourite(BoardId),
    RemoveFromRecents(BoardId),
    AskDelete(BoardId),
    NewProject,
    /// Adds a fresh copy of the sample project and opens it (`sample.rs`).
    OpenSample,
    /// The new project modal with this template chosen.
    NewProjectFrom(TemplateRef),
    Close,
    ShowSection(HomeSection),
    OpenTrash,
    OpenSearch,
    SetView(DashboardView),
    ToggleStatus(ProjectStatus),
    ClearStatuses,
    /// A list column header: by that column, reversed on a second click.
    SortBy(ProjectSort),
    Order(HomeOrder),
}

/// Runs resuming, then the empty project's "Start your idea" and the project dialogs. Called once per frame.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    resume::track(app, ctx);
    if !app.dashboard_ui.is_open {
        start::show_on_canvas(app, ctx);
    }
    dialog::show(app, ctx);
    dialog::show_rename(app, ctx);
    dialog::delete_confirmation(app, ctx);
}

/// Opens Home. The canvas selection is cleared so canvas keys can't act on a board the user can't see.
pub fn open(app: &mut FrankApp) {
    app.dashboard_ui.is_open = true;
    app.sel.clear();
    app.canvas.editing = None;
}

/// Home takes the whole window, so the board screen and its media aren't drawn under it. This only says whether
/// the board screen's canvas is covered too, for the frame loop's older check.
pub fn covers_canvas(app: &mut FrankApp, _ui: &Ui) -> bool {
    app.dashboard_ui.is_open
}

/// Whether Home takes the whole window instead of the board screen (the frame loop then calls [`show_home`]).
pub fn covers_window(app: &FrankApp) -> bool {
    app.dashboard_ui.is_open
}

/// Draws Home over the whole window: its own top bar, sidebar and the projects of the open section.
pub fn show_home(app: &mut FrankApp, ui: &mut Ui) {
    let actions = home::show(app, ui);
    for action in actions {
        apply(app, action);
    }
}

pub fn toggle(app: &mut FrankApp) {
    if app.dashboard_ui.is_open {
        app.dashboard_ui.is_open = false;
    } else {
        open(app);
    }
}

/// Applies what the user asked for on Home, in the left panel's project menu or the top bar's New project.
pub(crate) fn apply(app: &mut FrankApp, action: Action) {
    match action {
        Action::OpenProject(project) => {
            app.dashboard_ui.is_open = false;
            resume::open_project(app, project);
        }
        Action::OpenProjectInDesign(project) => {
            app.dashboard_ui.is_open = false;
            resume::open_project(app, project);
            crate::design::open_or_create_design_space(app);
        }
        Action::SetStatus(project, status) => set_status(app, project, status),
        Action::SetDraft(project, is_draft) => {
            let update = ProjectUpdate { project, is_draft: Some(is_draft), ..Default::default() };
            if app.dispatch(Command::Project(ProjectCommand::Update(update))).is_ok() {
                app.status = if is_draft { "Moved to Drafts" } else { "Moved to projects" }.to_owned();
            }
        }
        Action::Details(project) => dialog::open_details(app, project),
        Action::Rename(project) => dialog::open_rename(app, project),
        Action::Duplicate(project) => duplicate(app, project),
        Action::ToggleFavourite(project) => toggle_favourite(app, project),
        Action::RemoveFromRecents(project) => {
            // A project deleted meanwhile has nothing to remove; the menu that asked is gone with it.
            if let Err(message) = resume::forget_recent_project(app, project) {
                app.status = message;
            }
        }
        Action::AskDelete(project) => app.dashboard_ui.confirm_delete = Some(project),
        Action::NewProject => new_empty_project(app),
        Action::OpenSample => crate::sample::open_sample(app),
        Action::NewProjectFrom(template) => dialog::open_new(app, Some(template)),
        Action::Close => app.dashboard_ui.is_open = false,
        Action::ShowSection(section) => app.dashboard_ui.section = section,
        Action::OpenTrash => crate::trash::toggle(app),
        Action::OpenSearch => crate::search::open_panel(app),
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
            state.is_descending = state.sorts_by_column && state.sort == sort && !state.is_descending;
            state.sort = sort;
            state.sorts_by_column = true;
        }
        Action::Order(order) => set_order(&mut app.dashboard_ui, order),
    }
}

fn set_order(state: &mut DashboardState, order: HomeOrder) {
    let (sort, is_descending) = match order {
        HomeOrder::LastOpened => {
            state.sorts_by_column = false;
            return;
        }
        HomeOrder::LastChange => (ProjectSort::Changed, true),
        HomeOrder::Name => (ProjectSort::Name, false),
        HomeOrder::Status => (ProjectSort::Status, false),
    };
    state.sort = sort;
    state.is_descending = is_descending;
    state.sorts_by_column = true;
}

/// The order menu's current choice; `None` when a column header picked an order the menu doesn't list.
fn current_order(state: &DashboardState) -> Option<HomeOrder> {
    if !state.sorts_by_column {
        return Some(HomeOrder::LastOpened);
    }
    match (state.sort, state.is_descending) {
        (ProjectSort::Changed, true) => Some(HomeOrder::LastChange),
        (ProjectSort::Name, false) => Some(HomeOrder::Name),
        (ProjectSort::Status, false) => Some(HomeOrder::Status),
        _ => None,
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
        app.status = trf("Duplicated as \"{}\"", &[&copy.name]);
    }
}

fn toggle_favourite(app: &mut FrankApp, project: BoardId) {
    let target = FavouriteTarget::Board { board: project };
    let command = if listing::is_favourite(app, project) {
        FavouriteCommand::Remove(FavouriteRemove { target })
    } else {
        FavouriteCommand::Add(FavouriteAdd { target })
    };
    // An error (the project was deleted meanwhile) is already on the status line.
    let _ = app.dispatch(Command::Favourite(command));
}

/// Creates a project from the new project modal: one gesture, so one undo step. A chosen template fills the new
/// root board (DR1.1.1), with its sample content.
/// New project (Home's card and button, the top bar's menu): an empty "Untitled project", opened at once. Details
/// and templates are optional afterwards (project menu, Templates), not a step before the board.
fn new_empty_project(app: &mut FrankApp) {
    let create = ProjectCreate { name: "Untitled project".to_owned() };
    let Ok(outcome) = app.dispatch(Command::ProjectCreate(create)) else { return };
    let Some(&project) = outcome.boards.first() else { return };
    app.dashboard_ui.is_open = false;
    app.open_board(project);
    // An empty board has nothing to inspect; the start panel takes the right side instead (D-01).
    app.show_inspector = false;
}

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

/// The colour of a status's dot, as the pen's (H-02): grey backlog, blue to do, orange in progress, green done.
/// Colour means state here, so the state tokens are not a second accent.
pub(crate) fn status_color(status: ProjectStatus) -> Color32 {
    match status {
        ProjectStatus::Backlog => theme::text_secondary(),
        ProjectStatus::Todo => theme::accent(),
        ProjectStatus::InProgress => theme::warning(),
        ProjectStatus::Completed => theme::success(),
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
    let days = days_since_epoch + 719_468;
    let era = days / 146_097;
    let day_of_era = days % 146_097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    let month_name = crate::i18n::names::month_short(u8::try_from(month).unwrap_or(0));
    format!("{month_name} {day}, {year}")
}

#[cfg(test)]
mod tests;
