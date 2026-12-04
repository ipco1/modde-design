//! Canvas tools: the one table of every tool with its icon, name, shortcut key and hint.
//!
//! To add a tool: add a variant to [`Tool`] and one [`ToolInfo`] line to [`TOOLS`]. The hint line, the one-key
//! shortcuts and the "More" flyout read this table. A tool with its own toolbar button also gets one line in
//! `toolbar::BAR` (and in `toolbar::BAR_COMPACT` for a narrow canvas), which put the buttons in the order of the
//! interface kit; every tool without a button on the bar shown is a tile in the More flyout. What a click or drag
//! does with the tool lives in `canvas/pointer.rs` and `canvas/drag.rs`, whose `match` on `Tool` won't compile
//! until the new tool is handled. A tool that puts a card down with one click also gets its size in
//! `canvas/create.rs` (`placed_size`), which gives it the ghost preview, the drop from the toolbar and, with
//! [`Tool::creates_on_key`], the key at the pointer.

use crate::app::FrankApp;
use crate::canvas;
use crate::icons::Icon;
use eframe::egui::{self, Key};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    Select,
    Hand,
    /// Design: scales the selected layers uniformly around an anchor.
    Scale,
    Note,
    Wall,
    Board,
    /// Draws a line from one card to another (a link).
    Connect,
    /// A free text label, the kit's heading.
    Text,
    Scene,
    Rect,
    Ellipse,
    Pen,
    /// Draw mode: pencil, highlighter, erasers (`canvas/draw_mode.rs`).
    Draw,
    /// Design: drags out a frame (an artboard, `kinds/frame.rs`).
    Frame,
    /// Design: drags a titled boundary around free-placed layers.
    Section,
    /// Design: drags out a named SVG export region.
    Slice,
    /// Design: drags out a straight line, a two-point pen path.
    Line,
    /// Design: drags out a line with an open arrowhead.
    Arrow,
    /// Design: drags out a polygon (a triangle; more corners in the properties panel).
    Polygon,
    /// Design: drags out a five-pointed star.
    Star,
}

/// One tool as the user sees it.
#[derive(Clone, Copy, Debug)]
pub struct ToolInfo {
    pub tool: Tool,
    pub icon: Icon,
    pub name: &'static str,
    /// Picks the tool when pressed with no modifiers, outside a text field.
    pub key: Key,
    /// What the tool does, under its name in its toolbar tooltip.
    pub hint: &'static str,
}

/// Every tool; the More flyout lists its tools in this order. A slice, so adding a line doesn't touch a count.
pub const TOOLS: &[ToolInfo] = &[
    ToolInfo {
        tool: Tool::Select,
        icon: Icon::Cursor,
        name: "Select",
        key: Key::V,
        hint: "Click to select, Shift or Ctrl adds. Drag to move, Alt+drag duplicates. Alt on empty space lassos.",
    },
    ToolInfo {
        tool: Tool::Hand,
        icon: Icon::Hand,
        name: "Hand",
        key: Key::H,
        hint: "Drag to pan. Scroll pans, Ctrl+scroll zooms.",
    },
    ToolInfo {
        tool: Tool::Scale,
        icon: Icon::ArrowsOut,
        name: "Scale",
        key: Key::K,
        hint: "Drag a corner to scale uniformly, or enter a factor and choose an anchor.",
    },
    ToolInfo {
        tool: Tool::Note,
        icon: Icon::Note,
        name: "Note",
        key: Key::N,
        hint: "Click to drop a note. Or press N where the pointer is, or drag this button onto the board.",
    },
    ToolInfo {
        tool: Tool::Wall,
        icon: Icon::Columns,
        name: "Wall",
        key: Key::W,
        hint: "Click to add a wall, or press W at the pointer. Drop cards on it to stack them.",
    },
    ToolInfo {
        tool: Tool::Board,
        icon: Icon::SquaresFour,
        name: "Board",
        key: Key::B,
        hint: "Click to add a board inside this one, or press B at the pointer.",
    },
    ToolInfo {
        tool: Tool::Connect,
        icon: Icon::LineSegment,
        name: "Line",
        key: Key::C,
        hint: "Drag from one card to another to connect them.",
    },
    ToolInfo {
        tool: Tool::Draw,
        icon: Icon::ScribbleLoop,
        name: "Draw",
        key: Key::D,
        hint: "Draw freehand; Shift draws a straight line. Save or Esc keeps the drawing, Discard drops it.",
    },
    ToolInfo {
        tool: Tool::Text,
        icon: Icon::TextT,
        name: "Heading",
        key: Key::T,
        hint: "Click to add a heading, or press T at the pointer.",
    },
    ToolInfo {
        tool: Tool::Scene,
        icon: Icon::FilmSlate,
        name: "Scene",
        key: Key::S,
        hint: "Click to add a story scene, or press S at the pointer.",
    },
    ToolInfo {
        tool: Tool::Rect,
        icon: Icon::Square,
        name: "Rectangle",
        key: Key::R,
        hint: "Drag to draw a rectangle.",
    },
    ToolInfo {
        tool: Tool::Ellipse,
        icon: Icon::Circle,
        name: "Ellipse",
        key: Key::O,
        hint: "Drag to draw an ellipse.",
    },
    ToolInfo {
        tool: Tool::Pen,
        icon: Icon::PenNib,
        name: "Pen",
        key: Key::P,
        hint: "Click for corners, drag for curves.",
    },
    ToolInfo {
        tool: Tool::Frame,
        icon: Icon::Hash,
        name: "Frame",
        key: Key::F,
        hint: "Drag to draw a frame, or pick a size (Desktop, Tablet, Phone) in the properties panel.",
    },
    ToolInfo {
        tool: Tool::Section,
        icon: Icon::SelectionAll,
        name: "Section",
        key: Key::S,
        hint: "Drag a section around layers to organize them without clipping.",
    },
    // ponytail: Shift+E avoids Draft's S shortcut while keeping the export tool available from the keyboard.
    ToolInfo {
        tool: Tool::Slice,
        icon: Icon::FrameCorners,
        name: "Slice",
        key: Key::E,
        hint: "Drag an export area. Select it to export the artwork inside as SVG.",
    },
    ToolInfo {
        tool: Tool::Line,
        icon: Icon::LineSegment,
        name: "Line",
        key: Key::L,
        hint: "Drag to draw a straight line. Shift keeps it to 45° steps.",
    },
    ToolInfo {
        tool: Tool::Arrow,
        icon: Icon::ArrowUpRight,
        name: "Arrow",
        key: Key::L,
        hint: "Drag from the arrow's tail to its tip. Shift keeps it to 45° steps.",
    },
    // ponytail: Figma gives polygons and stars no key; Y and J are free here. Ask the owner if others suit better.
    ToolInfo {
        tool: Tool::Polygon,
        icon: Icon::Polygon,
        name: "Polygon",
        key: Key::Y,
        hint: "Drag to draw a polygon. Change its corners in the properties panel.",
    },
    ToolInfo {
        tool: Tool::Star,
        icon: Icon::Star,
        name: "Star",
        key: Key::J,
        hint: "Drag to draw a star. Change its points and ratio in the properties panel.",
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
            Tool::Select
            | Tool::Hand
            | Tool::Scale
            | Tool::Connect
            | Tool::Rect
            | Tool::Ellipse
            | Tool::Pen
            | Tool::Draw
            | Tool::Frame
            | Tool::Section
            | Tool::Slice
            | Tool::Line
            | Tool::Arrow
            | Tool::Polygon
            | Tool::Star => false,
        }
    }

    /// Whether the tool belongs to Design mode only (it is on the Design toolbar and not in Draft's).
    pub fn is_design_only(self) -> bool {
        matches!(self, Tool::Scale | Tool::Frame | Tool::Section | Tool::Slice | Tool::Line | Tool::Arrow | Tool::Polygon | Tool::Star)
    }
}

impl ToolInfo {
    pub fn shortcut(self) -> egui::KeyboardShortcut {
        let modifiers = if matches!(self.tool, Tool::Arrow | Tool::Section | Tool::Slice) { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE };
        egui::KeyboardShortcut::new(modifiers, self.key)
    }

    pub fn key_label(self) -> String {
        self.shortcut().format(&egui::ModifierNames::NAMES, false)
    }
}

/// The drag-and-drop payload of a tool button dragged from the toolbar onto the canvas (DR4.1.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DraggedTool(pub Tool);

/// A tool's key was pressed: a card tool puts its card down at the pointer when the pointer is over the canvas
/// (N adds a note where the pointer is, and opens it for typing). Otherwise the key picks the tool. Either way it
/// cancels a card armed from the toolbar for click to place, even H, whose tool the armed card borrows.
pub fn press_key(app: &mut FrankApp, ctx: &egui::Context, tool: Tool) {
    // While a path's points are edited, V and P pick the vector bar's Move and Pen instead.
    if crate::design::vector_edit::pick_tool_with_key(app, tool) {
        return;
    }
    // ponytail: C is Draft's Line tool and Figma's comment key. A design space has no Line on C, so there the same key
    // (one catalog entry, `tool.connect`, so Settings keeps a single owner for C) arms the comment tool: the next
    // click on a layer starts a thread on it. Give it its own catalog entry once the catalog tells Draft and Design
    // apart.
    if tool == Tool::Connect && crate::design::is_design_board(app) {
        app.canvas.view.wants_comment_tool = true;
        return;
    }
    if !crate::design::offers_tool(app, tool) {
        return;
    }
    crate::toolbar::cancel_placing(ctx);
    if tool.creates_on_key()
        && let Some(point) = canvas::pointer_world(app, ctx)
    {
        app.set_tool(Tool::Select);
        canvas::place_with_tool(app, tool, point);
        return;
    }
    app.set_tool(tool);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_tool_has_one_line_and_its_own_key() {
        let tools: HashSet<Tool> = TOOLS.iter().map(|info| info.tool).collect();
        let keys: HashSet<_> = TOOLS.iter().map(|info| (info.key, info.shortcut().modifiers.shift)).collect();
        assert_eq!(tools.len(), TOOLS.len(), "a tool is listed twice");
        assert_eq!(keys.len(), TOOLS.len(), "two tools share a key");
        for info in TOOLS {
            assert_eq!(info.tool.info().name, info.name);
        }
    }
}
