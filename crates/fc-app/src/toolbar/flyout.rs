//! The toolbar's More button and its flyout (kit D-05): tiles for every tool and item kind that has no button on
//! the bar shown. A tile picks its tool, or arms its card for click to place, as a bar button would.

use super::{
    BAR_PADDING, BarSlot, ISLAND_GAP, PLACING_HINT, SLOT_GAP, arm, disarm, flyout_entries, flyout_tools, is_on_bar,
    is_tool_on_bar, short_label, tooltip,
};
use crate::app::FrankApp;
use crate::canvas::cards::AddEntry;
use crate::icons::{self, Icon};
use crate::theme;
use crate::tool::ToolInfo;
use crate::widgets;
use eframe::egui::{
    self, Align, Color32, Id, Margin, PopupCloseBehavior, Rect, RectAlign, Response, Sense, Ui, Vec2, pos2,
    text::LayoutJob, vec2,
};

/// The More flyout: tiles of 4 per row, each an icon over a label of up to two lines.
const TILE_SIZE: Vec2 = vec2(68.0, 64.0);
const TILE_COLUMNS: usize = 4;
const TILE_ICON_TOP: f32 = 10.0;
const TILE_LABEL_TOP: f32 = 36.0;
const FLYOUT_PADDING: i8 = 8;
/// The flyout's content width: one row of tiles.
const FLYOUT_WIDTH: f32 = TILE_SIZE.x * TILE_COLUMNS as f32 + SLOT_GAP * (TILE_COLUMNS - 1) as f32;

/// "More ▾" (kit `ToolButton`, flyout: yes): an icon and a caret. It shows the active tool's or the armed
/// entry's icon, in the accent, when that tool or entry lives in the flyout.
pub(super) fn more_button(app: &mut FrankApp, ui: &Ui, button: MoreButton, armed: Option<&'static AddEntry>) {
    let MoreButton { rect, id, popup_id, bar } = button;
    let active_tool = app.tool.info();
    let armed_in_flyout = armed.filter(|entry| !is_on_bar(bar, entry));
    let is_tool_in_flyout = armed.is_none() && !is_tool_on_bar(bar, app.tool);
    let is_active = is_tool_in_flyout || armed_in_flyout.is_some();
    let is_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, is_active, "More"));
    let icon = match (armed_in_flyout, is_tool_in_flyout) {
        (Some(entry), _) => entry.icon,
        (None, true) => active_tool.icon,
        (None, false) => Icon::DotsThree,
    };
    widgets::paint_flyout_tool_button(ui, rect, &response, icon, is_active, is_open);

    match (armed_in_flyout, is_tool_in_flyout) {
        (Some(entry), _) => tooltip(&response, popup_id, &short_label(entry.label), None, Some(PLACING_HINT)),
        (None, true) => {
            let title = format!("More · {}", active_tool.name);
            tooltip(&response, popup_id, &title, Some(active_tool.key.name()), Some(active_tool.hint));
        }
        (None, false) => tooltip(&response, popup_id, "More", None, Some("Shapes, the pen, and every other card.")),
    }

    egui::Popup::menu(&response)
        .id(popup_id)
        .align(RectAlign::TOP_END)
        .align_alternatives(&[RectAlign::TOP_START, RectAlign::BOTTOM_END])
        .gap(BAR_PADDING + ISLAND_GAP)
        .close_behavior(PopupCloseBehavior::CloseOnClick)
        .frame(widgets::menu_frame().inner_margin(Margin::same(FLYOUT_PADDING)))
        .width(FLYOUT_WIDTH)
        .show(|ui| flyout(app, ui, armed, bar));
}

/// Where the More button sits and which bar it belongs to.
pub(super) struct MoreButton {
    pub rect: Rect,
    pub id: Id,
    pub popup_id: Id,
    pub bar: &'static [BarSlot],
}

/// The More flyout (kit D-05): the tools and the add entries that have no button on `bar`, as tiles.
fn flyout(app: &mut FrankApp, ui: &mut Ui, armed: Option<&'static AddEntry>, bar: &'static [BarSlot]) {
    // The headers take the width they are given, so the flyout is held to one row of tiles.
    ui.set_width(FLYOUT_WIDTH);
    ui.spacing_mut().item_spacing = vec2(SLOT_GAP, SLOT_GAP);
    widgets::menu_header(ui, "More tools");
    let tools: Vec<&'static ToolInfo> = flyout_tools(bar).collect();
    for row in tools.chunks(TILE_COLUMNS) {
        ui.horizontal(|ui| {
            for info in row {
                let is_active = armed.is_none() && app.tool == info.tool;
                let response = tile(ui, info.icon, info.name, is_active);
                tooltip(&response, Id::NULL, info.name, Some(info.key.name()), Some(info.hint));
                if response.clicked() {
                    disarm(ui.ctx());
                    app.set_tool(info.tool);
                    ui.close();
                }
            }
        });
    }
    let entries: Vec<&'static AddEntry> = flyout_entries(bar).collect();
    if entries.is_empty() {
        return;
    }
    widgets::menu_header(ui, "More items");
    for row in entries.chunks(TILE_COLUMNS) {
        ui.horizontal(|ui| {
            for entry in row {
                let is_armed = armed.is_some_and(|armed| std::ptr::eq(armed, *entry));
                let name = short_label(entry.label);
                let response = tile(ui, entry.icon, &name, is_armed);
                tooltip(&response, Id::NULL, entry.label, None, Some(PLACING_HINT));
                if response.clicked() {
                    arm(app, ui.ctx(), entry);
                    ui.close();
                }
            }
        });
    }
}

/// A flyout tile: an icon over a label of up to two lines, centred. The active one is in the accent.
fn tile(ui: &mut Ui, icon: Icon, label: &str, is_active: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(TILE_SIZE, Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, is_active, label));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let palette = theme::palette();
    let fill = if is_active {
        palette.accent_subtle
    } else if response.hovered() {
        palette.bg_hover
    } else {
        Color32::TRANSPARENT
    };
    // The active tile's label stays primary: `accent/text` on `accent/subtle` over a dark menu is under 4.5:1.
    let icon_color = if is_active { palette.accent } else { palette.icon_default };
    let text_color = palette.text_primary;
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_MD, fill);
    widgets::focus_ring(ui, &response, rect, theme::RADIUS_MD);
    let icon_center = pos2(rect.center().x, rect.top() + TILE_ICON_TOP + theme::ICON_SIZE_LG / 2.0);
    icons::paint(painter, Rect::from_center_size(icon_center, Vec2::splat(theme::ICON_SIZE_LG)), icon, icon_color);
    let mut job = LayoutJob::simple(label.to_owned(), theme::regular(theme::UI_SM), text_color, rect.width() - 8.0);
    job.halign = Align::Center;
    job.wrap.max_rows = 2;
    let galley = painter.layout_job(job);
    painter.galley(pos2(rect.center().x, rect.top() + TILE_LABEL_TOP), galley, text_color);
    response
}
