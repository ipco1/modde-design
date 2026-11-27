//! Tools for Design's text settings (`Command::TextTypography`: `text_typography`) and auto layout and constraints
//! on frames (`Command::Layout`: `layout_set`, `layout_remove`, `layout_child`, `layout_wrap`). The layout itself is
//! applied by the commands (`fc_core::auto_layout`), so what an agent reads back is what the user sees. Ruler
//! guides of a design space are `Command::RulerGuide` (`ruler_guide_add`, `ruler_guide_move`, `ruler_guide_remove`);
//! The guides are in the board settings of `workspace.json`.

use super::{Desc, Tool, kind_tool, parse, to_json};
use fc_core::auto_layout::{LayoutChild, LayoutCommand, LayoutRemove, LayoutSet, LayoutWrap};
use fc_core::command::Command;
use fc_core::ruler_guides::{RulerGuideAdd, RulerGuideCommand, RulerGuideMove, RulerGuideRemove};
use fc_core::typography::TextTypography;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "text_typography",
            desc: Desc::Schema("Changes how a text label sets its text."),
            schema: || schemars::schema_for!(TextTypography),
            run: |server, args| {
                let cmd = Command::TextTypography(parse::<TextTypography>(args)?);
                server.apply(cmd).and_then(to_json)
            },
        },
        kind_tool!("layout_set", Layout, LayoutCommand::Set, LayoutSet),
        kind_tool!("layout_remove", Layout, LayoutCommand::Remove, LayoutRemove),
        kind_tool!("layout_child", Layout, LayoutCommand::Child, LayoutChild),
        kind_tool!("layout_wrap", Layout, LayoutCommand::Wrap, LayoutWrap),
        kind_tool!("ruler_guide_add", RulerGuide, RulerGuideCommand::Add, RulerGuideAdd),
        kind_tool!("ruler_guide_move", RulerGuide, RulerGuideCommand::Move, RulerGuideMove),
        kind_tool!("ruler_guide_remove", RulerGuide, RulerGuideCommand::Remove, RulerGuideRemove),
    ]
}

/// MCP tool name of a ruler guide command.
pub(super) fn ruler_guide_tool_name(cmd: &RulerGuideCommand) -> &'static str {
    match cmd {
        RulerGuideCommand::Add(_) => "ruler_guide_add",
        RulerGuideCommand::Move(_) => "ruler_guide_move",
        RulerGuideCommand::Remove(_) => "ruler_guide_remove",
    }
}

/// MCP tool name of a layout command.
pub(super) fn layout_tool_name(cmd: &LayoutCommand) -> &'static str {
    match cmd {
        LayoutCommand::Set(_) => "layout_set",
        LayoutCommand::Remove(_) => "layout_remove",
        LayoutCommand::Child(_) => "layout_child",
        LayoutCommand::Wrap(_) => "layout_wrap",
    }
}
