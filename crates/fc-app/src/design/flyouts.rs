//! The Design toolbar's tool groups (kit G-13): Move, Frame, Shapes, Pen and Text are each one wide button (an
//! icon and a caret). The button shows the group's last picked tool and picks it on click; the caret, or a click
//! on a button already active, opens the group's menu with every tool, its key and a check on the one in use.
//!
//! Keys pick tools without the menu (`tool::TOOLS`: V, H, F, R, L, O, P, T; Ctrl+Shift+K for an image is in
//! `design::BINDINGS`). Nothing here changes the model: a row picks a tool or runs the toolbar action it names.

use crate::app::FrankApp;
use crate::tool::Tool;
use crate::toolbar::ActionInfo;
use crate::widgets::{self, MenuRowKind, TooltipExt};
use eframe::egui::{self, Id, PopupCloseBehavior, Rect, RectAlign, Sense, Ui};

/// Width of the menu (screen points), as the kit's G-13 menus.
const MENU_WIDTH: f32 = 240.0;
/// Room between the toolbar and its menu (screen points).
const MENU_GAP: f32 = 12.0;
/// The caret's side of a group button: a click there opens the menu (screen points from the right edge).
const CARET_ZONE: f32 = 16.0;

/// One row of a group's menu.
#[derive(Clone, Copy)]
pub enum GroupEntry {
    Tool(Tool),
    /// A toolbar action, such as uploading an image, with the key that runs it.
    Action(&'static ActionInfo, &'static str),
}

/// A toolbar group: its name (for the tooltip and the remembered pick) and its rows.
pub struct ToolGroup {
    pub name: &'static str,
    pub entries: &'static [GroupEntry],
}

pub const MOVE: ToolGroup = ToolGroup {
    name: "Move",
    entries: &[GroupEntry::Tool(Tool::Select), GroupEntry::Tool(Tool::Hand), GroupEntry::Tool(Tool::Scale)],
};
pub const FRAME: ToolGroup = ToolGroup {
    name: "Frame",
    entries: &[GroupEntry::Tool(Tool::Frame), GroupEntry::Tool(Tool::Section), GroupEntry::Tool(Tool::Slice)],
};
pub const SHAPES: ToolGroup = ToolGroup {
    name: "Shapes",
    entries: &[
        GroupEntry::Tool(Tool::Rect),
        GroupEntry::Tool(Tool::Line),
        GroupEntry::Tool(Tool::Arrow),
        GroupEntry::Tool(Tool::Ellipse),
        GroupEntry::Tool(Tool::Polygon),
        GroupEntry::Tool(Tool::Star),
        GroupEntry::Action(&crate::toolbar::UPLOAD_IMAGE, "Ctrl+Shift+K"),
        GroupEntry::Action(&crate::toolbar::PICK_ICON, ""),
    ],
};
const PENCIL: ActionInfo = ActionInfo {
    name: "Pencil",
    icon: crate::icons::Icon::ScribbleLoop,
    hint: "Draw freehand on this page.",
    run: pencil,
};
const BRUSH: ActionInfo = ActionInfo {
    name: "Brush",
    icon: crate::icons::Icon::PaintBrush,
    hint: "Draw freehand with a brush: ink or marker.",
    run: brush,
};
pub const PEN: ToolGroup = ToolGroup {
    name: "Pen",
    entries: &[GroupEntry::Tool(Tool::Pen), GroupEntry::Action(&BRUSH, ""), GroupEntry::Action(&PENCIL, "Shift+P")],
};
pub const TEXT: ToolGroup = ToolGroup { name: "Text", entries: &[GroupEntry::Tool(Tool::Text)] };

pub(super) fn pencil(app: &mut FrankApp) {
    if super::is_design_board(app) {
        // Draw mode's session and strokes, with Design's draw bar (`draw_bar.rs`).
        crate::canvas::begin_design_pencil(app);
    }
}

fn brush(app: &mut FrankApp) {
    if super::is_design_board(app) {
        crate::canvas::begin_design_brush(app);
    }
}

impl ToolGroup {
    fn tools(&self) -> impl Iterator<Item = Tool> + '_ {
        self.entries.iter().filter_map(|entry| match entry {
            GroupEntry::Tool(tool) => Some(*tool),
            GroupEntry::Action(..) => None,
        })
    }

    /// Whether `tool` is one of the group's.
    pub fn holds(&self, tool: Tool) -> bool {
        self.tools().any(|held| held == tool)
    }
}

fn remembered_id(group: &ToolGroup) -> Id {
    Id::unique("fc-design-group").with(group.name)
}

/// The tool the group's button shows: the active one when it is in the group, else the last one picked from it.
fn shown_tool(app: &FrankApp, ctx: &egui::Context, group: &ToolGroup) -> Tool {
    if group.holds(app.tool) {
        return app.tool;
    }
    let remembered: Option<Tool> = ctx.data(|data| data.get_temp(remembered_id(group)));
    remembered.filter(|tool| group.holds(*tool)).or_else(|| group.tools().next()).unwrap_or(Tool::Select)
}

fn pick(app: &mut FrankApp, ctx: &egui::Context, group: &ToolGroup, tool: Tool) {
    ctx.data_mut(|data| data.insert_temp(remembered_id(group), tool));
    app.set_tool(tool);
}

/// One group's button in `rect` and its menu.
pub fn group_button(app: &mut FrankApp, ui: &Ui, rect: Rect, id: Id, group: &'static ToolGroup) {
    let ctx = ui.ctx().clone();
    let shown = shown_tool(app, &ctx, group);
    let info = shown.info();
    let is_active = app.tool == shown;
    let popup_id = id.with("menu");
    let is_open = egui::Popup::is_id_open(&ctx, popup_id);
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, is_active, group.name));
    widgets::paint_flyout_tool_button(ui, rect, &response, info.icon, is_active, is_open);
    let tooltip = format!("{} ({})", info.name, info.key_label());
    let response = response.tooltip(&tooltip);
    let opens_flyout = response.interact_pointer_pos().is_none_or(|pos| pos.x > rect.right() - CARET_ZONE);
    let wants_menu = response.clicked() && (opens_flyout || is_active);
    if response.clicked() && !wants_menu {
        crate::toolbar::cancel_placing(&ctx);
        pick(app, &ctx, group, shown);
    }
    let toggle = if wants_menu { Some(egui::SetOpenCommand::Toggle) } else { None };
    egui::Popup::from_response(&response)
        .id(popup_id)
        .open_memory(toggle)
        .kind(egui::PopupKind::Menu)
        .layout(egui::Layout::top_down_justified(egui::Align::Min))
        .align(RectAlign::TOP_START)
        .gap(MENU_GAP)
        .close_behavior(PopupCloseBehavior::CloseOnClick)
        .style(widgets::overlay::menu_style())
        .frame(widgets::overlay::menu_frame())
        .width(MENU_WIDTH)
        .show(|ui| menu(app, ui, group));
}

fn menu(app: &mut FrankApp, ui: &mut Ui, group: &ToolGroup) {
    ui.set_min_width(MENU_WIDTH - 16.0);
    for entry in group.entries {
        match entry {
            GroupEntry::Tool(tool) => {
                let info = tool.info();
                let kind = if app.tool == *tool { MenuRowKind::Checked } else { MenuRowKind::Default };
                if widgets::menu_row(ui, kind, Some(info.icon), info.name, &info.key_label()).clicked() {
                    crate::toolbar::cancel_placing(ui.ctx());
                    pick(app, &ui.ctx().clone(), group, *tool);
                }
            }
            GroupEntry::Action(action, keys) => {
                if widgets::menu_row(ui, MenuRowKind::Default, Some(action.icon), action.name, keys).clicked() {
                    (action.run)(app);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_design_tool_is_in_exactly_one_group() {
        let groups = [&MOVE, &FRAME, &SHAPES, &PEN, &TEXT];
        let design_tools =
            [Tool::Select, Tool::Hand, Tool::Scale, Tool::Frame, Tool::Section, Tool::Slice, Tool::Rect, Tool::Ellipse, Tool::Line, Tool::Arrow, Tool::Pen, Tool::Text];
        for tool in design_tools {
            let count = groups.iter().filter(|group| group.holds(tool)).count();
            assert_eq!(count, 1, "{tool:?}");
        }
    }
}
