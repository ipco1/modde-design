//! Tools for project fields (description, cover, status), project colours and fonts, duplicating a project
//! (`Command::Project`), and the reads behind the projects dashboard (`project_list`, `view_state_read`).

use super::{Desc, Tool, kind_tool, parse, to_json};
use fc_core::ids::PersonId;
use fc_core::project_dashboard::{self, ProjectListArgs};
use fc_core::project_pages::ProjectPageCreate;
use fc_core::project_info::{
    ProjectColorCreate, ProjectColorUpdate, ProjectCommand, ProjectDuplicate, ProjectFontCreate, ProjectUpdate,
};
use fc_core::remote::{Request, ViewCommand};
use fc_core::view_state::{PersonView, RecentRemove, RecentRemoved, ViewState, ViewStateReadArgs};
use fc_core::workspace::Workspace;
use serde_json::Value;
use std::path::Path;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("project_update", Project, ProjectCommand::Update, ProjectUpdate),
        kind_tool!("project_color_create", Project, ProjectCommand::ColorCreate, ProjectColorCreate),
        kind_tool!("project_color_update", Project, ProjectCommand::ColorUpdate, ProjectColorUpdate),
        kind_tool!("project_font_create", Project, ProjectCommand::FontCreate, ProjectFontCreate),
        kind_tool!("project_duplicate", Project, ProjectCommand::Duplicate, ProjectDuplicate),
        kind_tool!("project_page_create", Project, ProjectCommand::PageCreate, ProjectPageCreate),
        Tool {
            name: "project_list",
            desc: Desc::Schema("Lists the projects like the projects dashboard."),
            schema: || schemars::schema_for!(ProjectListArgs),
            run: |s, args| {
                let args = parse::<ProjectListArgs>(args)?;
                let request = Request::ProjectList { args: args.clone() };
                s.query(&request, |ws| to_json(project_dashboard::project_list(ws, &args)))
            },
        },
        Tool {
            name: "view_state_read",
            desc: Desc::Hand(
                "Reads where the user left each project, like reopening it: the project open last, the board open \
                 last in each project, the camera (centre in world units and zoom) of each board, the boards and \
                 documents opened lately (the dashboard's Recent row), newest first, and `locked_boards`, the boards \
                 the user locked for editing (Lock editing; the app locks them again when it starts, and an agent \
                 can still edit them). To take the user there, call board_open and then view_set with that camera. \
                 The app saves it within a second of a change and when it closes; a board deleted since may still be \
                 listed.",
            ),
            schema: || schemars::schema_for!(ViewStateReadArgs),
            run: |s, args| {
                parse::<ViewStateReadArgs>(args)?;
                let state = ViewState::load(s.root());
                let local = state.person(PersonId::LOCAL).cloned();
                to_json(local.unwrap_or(PersonView { person: PersonId::LOCAL, ..Default::default() }))
            },
        },
        Tool {
            name: "recent_remove",
            desc: Desc::Schema("Takes a project off the user's recent list, like Remove from recents on Home."),
            schema: || schemars::schema_for!(RecentRemove),
            run: |s, args| {
                let remove = parse::<RecentRemove>(args)?;
                let root = s.root().to_owned();
                let request = Request::View { view: ViewCommand::RecentRemove(remove.clone()) };
                s.query(&request, |ws| remove_recent_offline(&root, ws, &remove))
            },
        },
    ]
}

/// `recent_remove` without a running app: edits `<root>/view-state.json`, which the app reads when it opens.
fn remove_recent_offline(root: &Path, ws: &Workspace, remove: &RecentRemove) -> Result<Value, String> {
    if !ws.projects.contains(&remove.project) {
        return Err(format!("project {} does not exist", remove.project));
    }
    #[cfg(windows)]
    let _writer = fc_core::project::WriterLease::acquire(root)?;
    let mut state = ViewState::load(root);
    let removed = state.person_mut(PersonId::LOCAL).forget_recent_project(ws, remove.project);
    if removed > 0 {
        fc_core::view_state::write(root, &state.to_json()).map_err(|error| format!("could not save: {error}"))?;
    }
    to_json(RecentRemoved { removed })
}

/// MCP tool name of a project command.
pub(super) fn tool_name(cmd: &ProjectCommand) -> &'static str {
    match cmd {
        ProjectCommand::Update(_) => "project_update",
        ProjectCommand::ColorCreate(_) => "project_color_create",
        ProjectCommand::ColorUpdate(_) => "project_color_update",
        ProjectCommand::FontCreate(_) => "project_font_create",
        ProjectCommand::FontEmbed(_) => "project_font_embed",
        ProjectCommand::Duplicate(_) => "project_duplicate",
        ProjectCommand::Import(_) => "project_import",
        ProjectCommand::PageCreate(_) => "project_page_create",
    }
}
