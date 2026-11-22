//! Tools for project fields (description, cover, status), project colours and fonts, and board
//! settings.

use super::{Tool, command_tool};
use fc_core::board_settings::BoardUpdate;
use fc_core::project_info::{ProjectColorCreate, ProjectColorUpdate, ProjectFontCreate, ProjectUpdate};

pub(super) fn tools() -> Vec<Tool> {
    vec![
        command_tool!("project_update", ProjectUpdate, ProjectUpdate),
        command_tool!("project_color_create", ProjectColorCreate, ProjectColorCreate),
        command_tool!("project_color_update", ProjectColorUpdate, ProjectColorUpdate),
        command_tool!("project_font_create", ProjectFontCreate, ProjectFontCreate),
        command_tool!("board_update", BoardUpdate, BoardUpdate),
    ]
}
