//! Tools for project fields (description, cover, status), project colours and fonts, duplicating a project
//! (`Command::Project`), and the reads behind the projects dashboard (`project_list`, `view_state_read`).

use super::{Desc, Tool, kind_tool, parse, to_json};
use fc_core::ids::PersonId;
use fc_core::project_dashboard::{self, ProjectListArgs};
use fc_core::project_info::{
    ProjectColorCreate, ProjectColorUpdate, ProjectCommand, ProjectDuplicate, ProjectFontCreate, ProjectUpdate,
};
use fc_core::remote::Request;
use fc_core::view_state::{PersonView, ViewState, ViewStateReadArgs};

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("project_update", Project, ProjectCommand::Update, ProjectUpdate),
        kind_tool!("project_color_create", Project, ProjectCommand::ColorCreate, ProjectColorCreate),
        kind_tool!("project_color_update", Project, ProjectCommand::ColorUpdate, ProjectColorUpdate),
        kind_tool!("project_font_create", Project, ProjectCommand::FontCreate, ProjectFontCreate),
        kind_tool!("project_duplicate", Project, ProjectCommand::Duplicate, ProjectDuplicate),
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
                 last in each project, the camera (centre in world units and zoom) of each board, and the boards and \
                 documents opened lately (the dashboard's Recent row), newest first. To take the user there, call \
                 board_open and then view_set with that camera. The app saves it within a second of a change; a \
                 board deleted since may still be listed.",
            ),
            schema: || schemars::schema_for!(ViewStateReadArgs),
            run: |s, args| {
                parse::<ViewStateReadArgs>(args)?;
                let state = ViewState::load(s.root());
                let local = state.person(PersonId::LOCAL).cloned();
                to_json(local.unwrap_or(PersonView { person: PersonId::LOCAL, ..Default::default() }))
            },
        },
    ]
}

/// MCP tool name of a project command.
pub(super) fn tool_name(cmd: &ProjectCommand) -> &'static str {
    match cmd {
        ProjectCommand::Update(_) => "project_update",
        ProjectCommand::ColorCreate(_) => "project_color_create",
        ProjectCommand::ColorUpdate(_) => "project_color_update",
        ProjectCommand::FontCreate(_) => "project_font_create",
        ProjectCommand::Duplicate(_) => "project_duplicate",
    }
}
