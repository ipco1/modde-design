//! Canvas tools: the one table of every tool with its icon, name, shortcut key, hint and toolbar place.
//!
//! To add a tool: add a variant to [`Tool`] and one [`ToolInfo`] line to [`TOOLS`]. The toolbar, the "More" menu,
//! the hint line and the one-key shortcuts all read this table. What a click or drag does with the tool lives in
//! `canvas/pointer.rs` and `canvas/drag.rs`, whose `match` on `Tool` won't compile until the new tool is handled.

use crate::icons::Icon;
use eframe::egui::Key;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    Select,
    Hand,
    Note,
    Wall,
    Board,
    Connect,
    Text,
    Scene,
    Rect,
    Ellipse,
    Pen,
    /// Draw mode: pencil, highlighter, erasers (`canvas/draw_mode.rs`).
    Draw,
}

/// Where a tool's button sits. The bar shows its groups in [`ToolGroup::BAR`] order, with a divider between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolGroup {
    /// Select and pan.
    Navigate,
    /// Cards of the mood board (the toolbar's Upload button joins this group).
    Cards,
    /// Arrows and labels.
    Annotate,
    /// Behind the "More" button at the end of the bar, for tools used less often.
    More,
}

impl ToolGroup {
    /// The groups shown as buttons on the bar, left to right. `More` is the menu after them.
    pub const BAR: [ToolGroup; 3] = [ToolGroup::Navigate, ToolGroup::Cards, ToolGroup::Annotate];
}

/// One tool as the user sees it.
#[derive(Clone, Copy, Debug)]
pub struct ToolInfo {
    pub tool: Tool,
    pub icon: Icon,
    pub name: &'static str,
    /// Picks the tool when pressed with no modifiers, outside a text field.
    pub key: Key,
    /// One line under the toolbar while the tool is active, and in its tooltip.
    pub hint: &'static str,
    pub group: ToolGroup,
}

/// Every tool, in toolbar order within each group. A slice, so adding a line doesn't touch a count.
pub const TOOLS: &[ToolInfo] = &[
    ToolInfo {
        tool: Tool::Select,
        icon: Icon::Cursor,
        name: "Select",
        key: Key::V,
        hint: "Click to select, drag to move. Double-click a board to open it.",
        group: ToolGroup::Navigate,
    },
    ToolInfo {
        tool: Tool::Hand,
        icon: Icon::Hand,
        name: "Hand",
        key: Key::H,
        hint: "Drag to pan. Scroll pans, Ctrl+scroll zooms.",
        group: ToolGroup::Navigate,
    },
    ToolInfo {
        tool: Tool::Note,
        icon: Icon::Note,
        name: "Note",
        key: Key::N,
        hint: "Click to drop a note.",
        group: ToolGroup::Cards,
    },
    ToolInfo {
        tool: Tool::Wall,
        icon: Icon::Columns,
        name: "Wall",
        key: Key::W,
        hint: "Click to add a wall. Drop cards on it to stack them.",
        group: ToolGroup::Cards,
    },
    ToolInfo {
        tool: Tool::Board,
        icon: Icon::SquaresFour,
        name: "Board",
        key: Key::B,
        hint: "Click to add a board inside this one.",
        group: ToolGroup::Cards,
    },
    ToolInfo {
        tool: Tool::Connect,
        icon: Icon::FlowArrow,
        name: "Connect",
        key: Key::C,
        hint: "Drag from one card to another.",
        group: ToolGroup::Annotate,
    },
    ToolInfo {
        tool: Tool::Draw,
        icon: Icon::PencilSimple,
        name: "Draw",
        key: Key::D,
        hint: "Draw freehand; Shift draws a straight line. Esc or Done ends the session.",
        group: ToolGroup::Annotate,
    },
    ToolInfo {
        tool: Tool::Text,
        icon: Icon::TextT,
        name: "Text",
        key: Key::T,
        hint: "Click to add a text label.",
        group: ToolGroup::Annotate,
    },
    ToolInfo {
        tool: Tool::Scene,
        icon: Icon::FilmSlate,
        name: "Scene",
        key: Key::S,
        hint: "Click to add a story scene.",
        group: ToolGroup::More,
    },
    ToolInfo {
        tool: Tool::Rect,
        icon: Icon::Square,
        name: "Rectangle",
        key: Key::R,
        hint: "Drag to draw a rectangle.",
        group: ToolGroup::More,
    },
    ToolInfo {
        tool: Tool::Ellipse,
        icon: Icon::Circle,
        name: "Ellipse",
        key: Key::O,
        hint: "Drag to draw an ellipse.",
        group: ToolGroup::More,
    },
    ToolInfo {
        tool: Tool::Pen,
        icon: Icon::PenNib,
        name: "Pen",
        key: Key::P,
        hint: "Click for corners, drag for curves.",
        group: ToolGroup::More,
    },
];

impl Tool {
    /// The tool's line in [`TOOLS`].
    pub fn info(self) -> &'static ToolInfo {
        TOOLS.iter().find(|info| info.tool == self).expect("every Tool variant has a line in TOOLS")
    }
}

/// The tools of one group, in table order.
pub fn in_group(group: ToolGroup) -> impl Iterator<Item = &'static ToolInfo> {
    TOOLS.iter().filter(move |info| info.group == group)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_tool_has_one_line_and_its_own_key() {
        let tools: HashSet<Tool> = TOOLS.iter().map(|info| info.tool).collect();
        let keys: HashSet<_> = TOOLS.iter().map(|info| info.key).collect();
        assert_eq!(tools.len(), TOOLS.len(), "a tool is listed twice");
        assert_eq!(keys.len(), TOOLS.len(), "two tools share a key");
        for info in TOOLS {
            assert_eq!(info.tool.info().name, info.name);
        }
    }
}
