//! What Home lists: the projects of the open section (Recent: the ones opened lately; All projects: every one),
//! through the status filter, in the chosen order. The list is `project_dashboard::project_list` (the MCP tool
//! `project_list` returns the same), cached until the model, the recents or the filter change, so an idle Home
//! costs no work over the workspace. The recently opened projects are cached the same way ([`refresh`]).

use super::{DashboardState, HomeSection};
use crate::app::FrankApp;
use crate::resume;
use fc_core::BoardId;
use fc_core::favourites::FavouriteTarget;
use fc_core::project_dashboard::{ProjectListArgs, ProjectSort, ProjectSummary, project_list};
use fc_core::project_info::ProjectStatus;

/// The cached list and what it was built from.
#[derive(Default)]
pub(super) struct ListingCache {
    key: Option<ListingKey>,
    projects: Vec<ProjectSummary>,
    /// [`recent_projects`] and what it was built from (the model's revision and the recents).
    recent_key: Option<(u64, (Option<u64>, usize))>,
    recent: Vec<(BoardId, u64)>,
    /// Recent (excluding drafts), projects, drafts.
    counts: (usize, usize, usize),
}

/// Everything the list depends on.
#[derive(Clone, PartialEq)]
struct ListingKey {
    revision: u64,
    section: HomeSection,
    statuses: Vec<ProjectStatus>,
    sort: ProjectSort,
    is_descending: bool,
    sorts_by_column: bool,
    /// The newest recent entry and how many there are: a project opened or removed from recents changes them.
    recent: (Option<u64>, usize),
}

/// Brings the cached recent projects up to date. Home calls it once per frame before drawing; [`recent`] reads them.
pub(super) fn refresh(app: &mut FrankApp) {
    let key = (app.doc_revision, recents_key(app));
    if app.dashboard_ui.listing.recent_key == Some(key) {
        return;
    }
    let recent = recent_projects(app);
    let drafts = app.ws.projects.iter().filter(|&&project| app.ws.project_info(project).is_draft).count();
    let recent_count = recent.iter().filter(|(project, _)| !app.ws.project_info(*project).is_draft).count();
    let cache = &mut app.dashboard_ui.listing;
    cache.recent = recent;
    cache.recent_key = Some(key);
    cache.counts = (recent_count, app.ws.projects.len() - drafts, drafts);
}

/// The projects the user opened lately, newest first, as of the last [`refresh`].
pub(super) fn recent(app: &FrankApp) -> &[(BoardId, u64)] {
    &app.dashboard_ui.listing.recent
}

pub(super) fn section_counts(app: &FrankApp) -> (usize, usize, usize) {
    app.dashboard_ui.listing.counts
}

/// The newest recent entry and how many there are: a project opened or removed from recents changes them.
fn recents_key(app: &FrankApp) -> (Option<u64>, usize) {
    let recent = resume::recent(app);
    (recent.first().map(|entry| entry.at_ms), recent.len())
}

/// The projects Home shows in its open section, up to date, taken out of the cache so the caller can draw them
/// while it borrows the app. Hand them back with [`put_back`] after drawing.
pub(super) fn take(app: &mut FrankApp) -> Vec<ProjectSummary> {
    let key = key_of(app);
    if app.dashboard_ui.listing.key.as_ref() != Some(&key) {
        let projects = build(app);
        let cache = &mut app.dashboard_ui.listing;
        cache.projects = projects;
        cache.key = Some(key);
    }
    std::mem::take(&mut app.dashboard_ui.listing.projects)
}

/// Returns the list [`take`] lent, so the next frame reuses it.
pub(super) fn put_back(app: &mut FrankApp, projects: Vec<ProjectSummary>) {
    app.dashboard_ui.listing.projects = projects;
}

fn key_of(app: &FrankApp) -> ListingKey {
    let state = &app.dashboard_ui;
    ListingKey {
        revision: app.doc_revision,
        section: state.section,
        statuses: state.statuses.clone(),
        sort: state.sort,
        is_descending: state.is_descending,
        sorts_by_column: state.sorts_by_column,
        recent: recents_key(app),
    }
}

fn build(app: &FrankApp) -> Vec<ProjectSummary> {
    let state: &DashboardState = &app.dashboard_ui;
    let args = ProjectListArgs {
        statuses: state.statuses.clone(),
        is_draft: Some(state.section == HomeSection::Drafts),
        sort: state.sort,
        is_descending: state.is_descending,
    };
    let mut list = project_list(&app.ws, &args);
    let opened = recent_projects(app);
    if state.section == HomeSection::Recent {
        list.retain(|summary| opened.iter().any(|(project, _)| *project == summary.id));
    }
    if !state.sorts_by_column {
        // Most recently opened first; projects never opened keep the sidebar's order after them.
        let rank = |project: BoardId| opened.iter().position(|(opened, _)| *opened == project).unwrap_or(usize::MAX);
        list.sort_by_key(|summary| rank(summary.id));
    }
    // ponytail: the pen's list (H-03) has no Boards column, so Home doesn't count boards and cards any more. Count
    // them here again (`View::descendants`, `View::count`) if the owner wants the column back.
    list
}

/// The projects the user opened lately, newest first, each once, with when it was last opened (ms since the Unix
/// epoch). Read from the recent boards and documents (at most `view_state::MAX_RECENT`).
pub(super) fn recent_projects(app: &FrankApp) -> Vec<(BoardId, u64)> {
    let mut projects: Vec<(BoardId, u64)> = Vec::new();
    for entry in resume::recent(app) {
        let board = entry.target.board();
        if app.ws.board(board).is_none() {
            continue;
        }
        let project = app.ws.project_of(board);
        if !projects.iter().any(|(known, _)| *known == project) {
            projects.push((project, entry.at_ms));
        }
    }
    projects
}

/// Whether `project` is on the favourites list (the star in its menu, Home's Favourites).
pub(super) fn is_favourite(app: &FrankApp, project: BoardId) -> bool {
    app.ws.favourites.contains(&FavouriteTarget::Board { board: project })
}

/// The favourite projects, oldest favourite first (the sidebar's Favourites). Favourite boards inside projects are
/// listed by the left panel of the board screen, not here.
pub(super) fn favourite_projects(app: &FrankApp) -> Vec<BoardId> {
    app.ws
        .favourites
        .iter()
        .filter_map(|target| match target {
            FavouriteTarget::Board { board } if app.ws.projects.contains(board) => Some(*board),
            FavouriteTarget::Board { .. } | FavouriteTarget::Item { .. } => None,
        })
        .collect()
}
