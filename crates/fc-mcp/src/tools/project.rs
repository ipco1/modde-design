//! Tools for project fields (description, cover, status), project colours and fonts (`Command::Project`).

use super::{Tool, kind_tool};
use fc_core::project_info::{ProjectColorCreate, ProjectColorUpdate, ProjectCommand, ProjectFontCreate, ProjectUpdate};

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("project_update", Project, ProjectCommand::Update, ProjectUpdate),
        kind_tool!("project_color_create", Project, ProjectCommand::ColorCreate, ProjectColorCreate),
        kind_tool!("project_color_update", Project, ProjectCommand::ColorUpdate, ProjectColorUpdate),
        kind_tool!("project_font_create", Project, ProjectCommand::FontCreate, ProjectFontCreate),
    ]
}

/// MCP tool name of a project command.
pub(super) fn tool_name(cmd: &ProjectCommand) -> &'static str {
    match cmd {
        ProjectCommand::Update(_) => "project_update",
        ProjectCommand::ColorCreate(_) => "project_color_create",
        ProjectCommand::ColorUpdate(_) => "project_color_update",
        ProjectCommand::FontCreate(_) => "project_font_create",
    }
}
