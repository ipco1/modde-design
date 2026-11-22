//! Canvas tools: the one table of every tool with its icon, name, shortcut key, hint and toolbar place.
//!
//! To add a tool: add a variant to [`Tool`] and one [`ToolInfo`] line to [`TOOLS`]. The toolbar, the "More" menu,
//! the hint line and the one-key shortcuts all read this table. What a click or drag does with the tool lives in
//! `canvas/pointer.rs` and `canvas/drag.rs`, whose `match` on `Tool` won't compile until the new tool is handled.
//! A tool that puts a card down with one click also gets its size in `canvas/create.rs` (`placed_size`), which
//! gives it the ghost preview, the drop from the toolbar and, with [`Tool::creates_on_key`], the key at the pointer.

use crate::app::FrankApp;
use crate::canvas;
use crate::icons::Icon;
use eframe::egui::{self, Key};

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
        hint: "Click to select, Shift or Ctrl adds. Drag to move, Alt+drag duplicates. Alt on empty space lassos.",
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
        hint: "Click to drop a note. Or press N where the pointer is, or drag this button onto the board.",
        group: ToolGroup::Cards,
    },
    ToolInfo {
        tool: Tool::Wall,
        icon: Icon::Columns,
        name: "Wall",
        key: Key::W,
        hint: "Click to add a wall, or press W at the pointer. Drop cards on it to stack them.",
        group: ToolGroup::Cards,
    },
    ToolInfo {
        tool: Tool::Board,
        icon: Icon::SquaresFour,
        name: "Board",
        key: Key::B,
        hint: "Click to add a board inside this one, or press B at the pointer.",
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
        hint: "Click to add a text label, or press T at the pointer.",
        group: ToolGroup::Annotate,
    },
    ToolInfo {
        tool: Tool::Scene,
        icon: Icon::FilmSlate,
        name: "Scene",
        key: Key::S,
        hint: "Click to add a story scene, or press S at the pointer.",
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

    /// Whether the tool's key puts its card down at the pointer instead of picking the tool (DR4.1.3): the cards
    /// placed with one click. Shapes and the pen are drawn with a drag, so their keys pick the tool.
    pub fn creates_on_key(self) -> bool {
        match self {
            Tool::Note | Tool::Wall | Tool::Board | Tool::Text | Tool::Scene => true,
            Tool::Select | Tool::Hand | Tool::Connect | Tool::Rect | Tool::Ellipse | Tool::Pen | Tool::Draw => false,
        }
    }
}

/// The drag-and-drop payload of a tool button dragged from the toolbar onto the canvas (DR4.1.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DraggedTool(pub Tool);

/// A tool's key was pressed: a card tool puts its card down at the pointer when the pointer is over the canvas
/// (N adds a note where the pointer is, and opens it for typing). Otherwise the key picks the tool.
pub fn press_key(app: &mut FrankApp, ctx: &egui::Context, tool: Tool) {
    if tool.creates_on_key()
        && let Some(point) = canvas::pointer_world(app, ctx)
    {
        app.set_tool(Tool::Select);
        canvas::place_with_tool(app, tool, point);
        return;
    }
    app.set_tool(tool);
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
