//! Tools for step-by-step guides (`Command::Guide`, DR9.4): create your own guide, add a step, edit a step's
//! front and back, flip every step, plus `guide_read`, the context an agent needs to help with the user's
//! current step (DR9.4.7).

use super::template::ask;
use super::{Desc, Tool, kind_tool, parse};
use fc_core::kinds::guide::{GuideCommand, GuideCreate, GuideFlipAll, GuideStepAdd, GuideStepUpdate};
use fc_core::templates::query::{GuideReadArgs, TemplateQuery};

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("guide_create", Guide, GuideCommand::Create, GuideCreate),
        kind_tool!("guide_step_add", Guide, GuideCommand::StepAdd, GuideStepAdd),
        kind_tool!("guide_step_update", Guide, GuideCommand::StepUpdate, GuideStepUpdate),
        kind_tool!("guide_flip_all", Guide, GuideCommand::FlipAll, GuideFlipAll),
        Tool {
            name: "guide_read",
            desc: Desc::Schema("Reads the step-by-step guides on a board."),
            schema: || schemars::schema_for!(GuideReadArgs),
            run: |s, args| ask(s, TemplateQuery::Guide(parse::<GuideReadArgs>(args)?)),
        },
    ]
}

/// MCP tool name of a guide command.
pub(super) fn tool_name(cmd: &GuideCommand) -> &'static str {
    match cmd {
        GuideCommand::Create(_) => "guide_create",
        GuideCommand::StepAdd(_) => "guide_step_add",
        GuideCommand::StepUpdate(_) => "guide_step_update",
        GuideCommand::FlipAll(_) => "guide_flip_all",
    }
}
