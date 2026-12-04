//! The line and connector bar (pen `Bar/Line`): Colour | Width, Dash | Start, End | Route | Add label. Every pick
//! is one `LinkStyle` or `LinkUpdate`, the commands of the link inspector (`links.rs`) and of the MCP tools
//! `link_style` and `link_update`.

use super::BarTarget;
use super::locked::{self, choice_row, icon_choice, row};
use super::parts::{self, ButtonState};
use crate::app::FrankApp;
use crate::color_picker;
use crate::icons::Icon;
use crate::widgets;
use eframe::egui::{self, Ui};
use fc_core::color::ColorRef;
use fc_core::color::palette::PaletteColor;
use fc_core::command::{self, Command};
use fc_core::link::{Arrowhead, LineStyle, Link, Routing};
use fc_core::{BoardId, Id};

/// Widths the Width list offers (world units, the link's own unit; the command takes 0.5–64).
// ponytail: four steps, my call; the kit's `Pop/Line width` draws lines without numbers.
const WIDTHS: [f32; 4] = [1.0, 2.0, 4.0, 8.0];
const LIST_WIDTH: f32 = 140.0;
/// The label field in the Add label popover.
const LABEL_FIELD_WIDTH: f32 = 200.0;

const DASHES: [(LineStyle, &str); 3] =
    [(LineStyle::Solid, "Solid"), (LineStyle::Dashed, "Dashed"), (LineStyle::Dotted, "Dotted")];
const ENDS: [(Arrowhead, Icon, &str); 4] = [
    (Arrowhead::None, Icon::Minus, "None"),
    (Arrowhead::Arrow, Icon::ArrowRight, "Arrow"),
    (Arrowhead::Dot, Icon::Circle, "Dot"),
    (Arrowhead::Diamond, Icon::Diamond, "Diamond"),
];
const ROUTES: [(Routing, Icon, &str); 3] = [
    (Routing::Straight, Icon::LineSegment, "Straight"),
    (Routing::Curved, Icon::BezierCurve, "Curved"),
    (Routing::Orthogonal, Icon::ArrowElbowDownRight, "Elbow"),
];

pub(super) fn contents(app: &mut FrankApp, ui: &mut Ui, target: &BarTarget) {
    let Some(id) = target.link else { return };
    let Some(link) = app.doc.links.iter().find(|link| link.id == id).cloned() else { return };
    let board = target.board;
    let mut edits: Vec<Command> = Vec::new();
    let style = |change: command::LinkStyle| Command::LinkStyle(command::LinkStyle { board, link: id, ..change });

    color_menu(app, ui, target, &link, &mut edits);
    parts::divider(ui);
    locked::menu(ui, target, "line_width", Icon::LineSegment, "Width", ButtonState::Rest, |ui| {
        locked::rows(ui, LIST_WIDTH, |ui| {
            for width in WIDTHS {
                if choice_row(ui, link.width == width, &format!("{width} px")) {
                    edits.push(style(command::LinkStyle { width: Some(width), ..Default::default() }));
                }
            }
        });
    });
    locked::menu(ui, target, "line_dash", Icon::LineSegments, "Dash", ButtonState::Rest, |ui| {
        locked::rows(ui, LIST_WIDTH, |ui| {
            for (dash, label) in DASHES {
                if choice_row(ui, link.style == dash, label) {
                    edits.push(style(command::LinkStyle { style: Some(dash), ..Default::default() }));
                }
            }
        });
    });
    parts::divider(ui);
    let start_icon = end_icon(link.start_head);
    locked::menu(ui, target, "line_start", start_icon, "Start", ButtonState::Rest, |ui| {
        if let Some(head) = pick_end(ui, link.start_head) {
            edits.push(style(command::LinkStyle { start_head: Some(head), ..Default::default() }));
        }
    });
    locked::menu(ui, target, "line_end", end_icon(link.end_head), "End", ButtonState::Rest, |ui| {
        if let Some(head) = pick_end(ui, link.end_head) {
            edits.push(style(command::LinkStyle { end_head: Some(head), ..Default::default() }));
        }
    });
    parts::divider(ui);
    let route_icon = ROUTES.iter().find(|(routing, ..)| *routing == link.routing).map_or(Icon::LineSegment, |r| r.1);
    locked::menu(ui, target, "line_route", route_icon, "Route", ButtonState::Rest, |ui| {
        ui.horizontal(|ui| {
            for (routing, icon, label) in ROUTES {
                if icon_choice(ui, icon, label, link.routing == routing) && link.routing != routing {
                    edits.push(style(command::LinkStyle { routing: Some(routing), ..Default::default() }));
                }
            }
        });
    });
    parts::divider(ui);
    label_button(ui, target, &link, board, &mut edits);
    for edit in edits {
        crate::canvas::emit(app, edit);
    }
}

/// Colour: the palette (`color_picker`), and Default colour back to the theme's grey line.
fn color_menu(app: &FrankApp, ui: &mut Ui, target: &BarTarget, link: &Link, edits: &mut Vec<Command>) {
    let name = "line_color";
    let ctx = ui.ctx().clone();
    let shown = crate::canvas::links::base_color(app, link);
    let response = parts::color(ui, Some(shown), "Colour", parts::state_for(&ctx, name, ButtonState::Rest));
    locked::open_on_click(&ctx, name, &response);
    let project = app.ws.project_info(target.board);
    let style = |color: Option<ColorRef>| {
        Command::LinkStyle(command::LinkStyle { board: target.board, link: link.id, color: Some(color), ..Default::default() })
    };
    parts::popover(ui, name, &response, target.is_below, |ui| {
        let mut color = link.color.unwrap_or(ColorRef::Palette { name: PaletteColor::Grey });
        if color_picker::pick(ui, &mut color, project) {
            edits.push(style(Some(color)));
        }
        if link.color.is_some() {
            locked::rows(ui, LIST_WIDTH, |ui| {
                widgets::menu_separator(ui);
                if row(ui, "Default colour", "") {
                    edits.push(style(None));
                }
            });
        }
    });
}

/// The line ends a Start or End popover offers, as icons (pen `Pop/Line ends`). The one picked, if it changed.
fn pick_end(ui: &mut Ui, current: Arrowhead) -> Option<Arrowhead> {
    let mut picked = None;
    ui.horizontal(|ui| {
        for (head, icon, label) in ENDS {
            if icon_choice(ui, icon, label, current == head) && current != head {
                picked = Some(head);
            }
        }
    });
    picked
}

fn end_icon(head: Arrowhead) -> Icon {
    ENDS.iter().find(|(candidate, ..)| *candidate == head).map_or(Icon::Minus, |end| end.1)
}

/// Add label: a text field in a popover; each change is one `LinkUpdate`, as in the inspector.
fn label_button(ui: &mut Ui, target: &BarTarget, link: &Link, board: BoardId, edits: &mut Vec<Command>) {
    let name = "line_label";
    let ctx = ui.ctx().clone();
    let tooltip = if link.label.is_empty() { "Add label" } else { "Edit label" };
    let response = parts::button(ui, Icon::TextAa, tooltip, parts::state_for(&ctx, name, ButtonState::Rest));
    locked::open_on_click(&ctx, name, &response);
    let id: Id = link.id;
    parts::popover(ui, name, &response, target.is_below, |ui| {
        let mut label = link.label.clone();
        let field = egui::TextEdit::singleline(&mut label).hint_text("Label").desired_width(LABEL_FIELD_WIDTH);
        let response = ui.add(field);
        if response.changed() {
            edits.push(Command::LinkUpdate(command::LinkUpdate { board, link: id, label }));
        }
        if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
            parts::close_popover(ui.ctx());
        }
        // The field takes the keys as soon as the popover opens.
        if ui.memory(|memory| memory.focused().is_none()) {
            response.request_focus();
        }
    });
}
