//! What the projects dashboard shows (DR1.4): one summary per project, filtered by status and sorted. The app's
//! grid, table and kanban views and the MCP tool `project_list` read the same list.

use crate::assets::AssetId;
use crate::author::{Author, Stamp};
use crate::ids::PersonId;
use crate::model::ItemKind;
use crate::project_info::ProjectStatus;
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Lists the projects like the projects dashboard: name, description, status, cover, owner, last change and how
/// much they hold. Filter by status (the dashboard's status chips) and sort like the table's column headers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectListArgs {
    /// Only projects with one of these statuses. Empty = every project.
    #[serde(default)]
    pub statuses: Vec<ProjectStatus>,
    /// `true` lists only Drafts; `false` excludes Drafts; omitted lists both.
    #[serde(default)]
    pub is_draft: Option<bool>,
    /// Default: the sidebar's order.
    #[serde(default)]
    pub sort: ProjectSort,
    /// Reverse the order (a second click on a column header).
    #[serde(default)]
    pub is_descending: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProjectSort {
    /// The order of the sidebar's project list.
    #[default]
    Sidebar,
    /// Case-insensitive.
    Name,
    /// Backlog, To-do, In progress, Completed.
    Status,
    Owner,
    /// Oldest change first (descending: most recent first).
    Changed,
}

/// One project as the dashboard shows it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectSummary {
    pub id: BoardId,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    pub status: ProjectStatus,
    #[serde(default)]
    pub is_draft: bool,
    /// Cover image asset. `None` = the dashboard shows a thumbnail of the root board.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<AssetId>,
    /// The person who owns the project.
    // ponytail: always the local person until accounts and members exist (DR10).
    pub owner: PersonId,
    /// Who created the project (the user, or an agent working for them).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<Author>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<Stamp>,
    /// The last change anywhere inside the project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed: Option<Stamp>,
    /// Boards and folders inside the project, the root board not counted.
    pub boards: usize,
    /// Cards on the root board (walls not counted).
    pub cards: usize,
}

/// The projects that pass the filter, in the asked order. Ties keep the sidebar's order.
pub fn project_list(ws: &Workspace, args: &ProjectListArgs) -> Vec<ProjectSummary> {
    let mut list: Vec<ProjectSummary> = ws
        .projects
        .iter()
        .filter(|&&project| args.is_draft.is_none_or(|draft| ws.project_info(project).is_draft == draft))
        .filter_map(|project| summary(ws, *project))
        .filter(|summary| args.statuses.is_empty() || args.statuses.contains(&summary.status))
        .collect();
    let owner_name = |summary: &ProjectSummary| person_name(ws, summary.owner).to_lowercase();
    match args.sort {
        ProjectSort::Sidebar => {}
        ProjectSort::Name => list.sort_by_cached_key(|summary| summary.name.to_lowercase()),
        ProjectSort::Status => list.sort_by_key(|summary| summary.status),
        ProjectSort::Owner => list.sort_by_cached_key(owner_name),
        ProjectSort::Changed => list.sort_by_key(|summary| summary.changed.as_ref().map_or(0, |stamp| stamp.at_ms)),
    }
    if args.is_descending {
        list.reverse();
    }
    list
}

/// The name of a person in the workspace's people list, or "Unknown" for an id that isn't there.
pub fn person_name(ws: &Workspace, person: PersonId) -> &str {
    ws.people.iter().find(|known| known.id == person).map_or("Unknown", |known| known.name.as_str())
}

fn summary(ws: &Workspace, project: BoardId) -> Option<ProjectSummary> {
    let board = ws.board(project)?;
    let info = ws.project_info(project);
    let cards = board.doc.items.iter().filter(|item| !matches!(item.kind, ItemKind::Wall { .. })).count();
    Some(ProjectSummary {
        id: project,
        name: board.name.clone(),
        description: info.description.clone(),
        status: info.status,
        is_draft: info.is_draft,
        cover: info.cover.clone(),
        owner: PersonId::LOCAL,
        created_by: board.created.as_ref().map(|stamp| stamp.by.clone()),
        created: board.created.clone(),
        changed: board.changed.clone(),
        boards: count_boards_below(ws, project),
        cards,
    })
}

fn count_boards_below(ws: &Workspace, project: BoardId) -> usize {
    let mut seen = HashSet::from([project]);
    let mut stack = vec![project];
    while let Some(board) = stack.pop() {
        for child in ws.children(board) {
            if seen.insert(child) {
                stack.push(child);
            }
        }
    }
    seen.len() - 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::V2;
    use crate::workspace::BoardKind;

    /// "Manor" (in progress, changed at 3), "attic" (backlog, changed at 1), "Lighthouse" (to-do, never changed).
    fn three_projects() -> (Workspace, [BoardId; 3]) {
        let mut ws = Workspace::default();
        let manor = ws.add_project("Manor");
        let attic = ws.add_project("attic");
        let lighthouse = ws.add_project("Lighthouse");
        ws.add_child(manor, "Cellar", BoardKind::Board, V2::ZERO).unwrap();
        ws.project_info_mut(manor).unwrap().status = ProjectStatus::InProgress;
        ws.project_info_mut(attic).unwrap().status = ProjectStatus::Backlog;
        ws.board_mut(manor).unwrap().changed = Some(Stamp::new(Author::User, 3));
        ws.board_mut(attic).unwrap().changed = Some(Stamp::new(Author::User, 1));
        (ws, [manor, attic, lighthouse])
    }

    fn ids(list: &[ProjectSummary]) -> Vec<BoardId> {
        list.iter().map(|summary| summary.id).collect()
    }

    #[test]
    fn the_default_list_is_every_project_in_sidebar_order_with_its_counts() {
        let (ws, [manor, attic, lighthouse]) = three_projects();
        let list = project_list(&ws, &ProjectListArgs::default());
        assert_eq!(ids(&list), vec![manor, attic, lighthouse]);
        assert_eq!((list[0].boards, list[0].cards), (1, 1), "Manor holds Cellar and its card");
        assert_eq!(list[0].owner, PersonId::LOCAL);
    }

    #[test]
    fn a_status_filter_keeps_only_those_statuses() {
        let (ws, [manor, attic, _]) = three_projects();
        let args = ProjectListArgs {
            statuses: vec![ProjectStatus::Backlog, ProjectStatus::InProgress],
            ..Default::default()
        };
        assert_eq!(ids(&project_list(&ws, &args)), vec![manor, attic]);
    }

    #[test]
    fn moving_a_project_out_of_drafts_keeps_its_id_contents_and_status() {
        use crate::command::{Command, apply};
        use crate::project_info::{ProjectCommand, ProjectUpdate};

        let (mut ws, [manor, attic, lighthouse]) = three_projects();
        let stamp = Stamp::new(Author::User, 4);
        let set_draft = |is_draft| Command::Project(ProjectCommand::Update(ProjectUpdate {
            project: manor,
            is_draft: Some(is_draft),
            ..Default::default()
        }));
        apply(&mut ws, &set_draft(true), &stamp).unwrap();
        let drafts = ProjectListArgs { is_draft: Some(true), ..Default::default() };
        let projects = ProjectListArgs { is_draft: Some(false), ..Default::default() };
        let mut ws = Workspace::from_json(&ws.to_json()).unwrap();
        let list = project_list(&ws, &drafts);
        assert_eq!(ids(&list), vec![manor]);
        assert_eq!(list[0].boards, 1);
        assert_eq!(list[0].status, ProjectStatus::InProgress);
        assert_eq!(ids(&project_list(&ws, &projects)), vec![attic, lighthouse]);
        apply(&mut ws, &set_draft(false), &stamp).unwrap();
        assert!(project_list(&ws, &drafts).is_empty());
        assert_eq!(ids(&project_list(&ws, &projects)), vec![manor, attic, lighthouse]);
    }

    #[test]
    fn sorting_by_name_ignores_case_and_descending_reverses() {
        let (ws, [manor, attic, lighthouse]) = three_projects();
        let by_name = ProjectListArgs { sort: ProjectSort::Name, ..Default::default() };
        assert_eq!(ids(&project_list(&ws, &by_name)), vec![attic, lighthouse, manor]);
        let by_status = ProjectListArgs { sort: ProjectSort::Status, ..Default::default() };
        assert_eq!(ids(&project_list(&ws, &by_status)), vec![attic, lighthouse, manor]);
        let recent_first = ProjectListArgs { sort: ProjectSort::Changed, is_descending: true, ..Default::default() };
        assert_eq!(ids(&project_list(&ws, &recent_first)), vec![manor, attic, lighthouse]);
    }
}
