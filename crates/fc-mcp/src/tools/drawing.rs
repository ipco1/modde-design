//! Tools for drawings (DR5.17).

use super::{Tool, kind_tool};
use fc_core::kinds::drawing::{DrawingErase, DrawingStrokeAdd, DrawingStrokesErase, DrawingUpdate};
use fc_core::kinds::DrawingCommand;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("drawing_stroke_add", Drawing, DrawingCommand::StrokeAdd, DrawingStrokeAdd),
        kind_tool!("drawing_strokes_erase", Drawing, DrawingCommand::StrokesErase, DrawingStrokesErase),
        kind_tool!("drawing_erase", Drawing, DrawingCommand::Erase, DrawingErase),
        kind_tool!("drawing_update", Drawing, DrawingCommand::Update, DrawingUpdate),
    ]
}

/// MCP tool name of a drawing command.
pub(super) fn tool_name(cmd: &DrawingCommand) -> &'static str {
    match cmd {
        DrawingCommand::StrokeAdd(_) => "drawing_stroke_add",
        DrawingCommand::StrokesErase(_) => "drawing_strokes_erase",
        DrawingCommand::Erase(_) => "drawing_erase",
        DrawingCommand::Update(_) => "drawing_update",
    }
}
