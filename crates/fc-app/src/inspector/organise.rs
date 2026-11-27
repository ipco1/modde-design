//! The item panel's Labels and Reactions sections (`RightPanel/Draft/note`, D-03): the item's label pills with a
//! "+" that opens a picker (find, tick, create), and its reaction chips with a smiley that opens the reaction
//! picker.
//!
//! Labels are `Command::Label` (MCP `label_assign`, `label_unassign`, `label_create`) and reactions are
//! `Command::Reaction` (MCP `reaction_set`), the same commands as the context menu's Labels ▸ and React ▸ and the
//! chips on the card. What is typed in the pickers lives in `app.organise_ui` (view state).

use super::{hint, popover, section_with_action};
use crate::app::FrankApp;
use crate::canvas;
use crate::icons::{self, Icon};
use crate::organise::badges::{label_colors, set_reaction};
use crate::organise::labels::create_and_assign;
use crate::richtext::emoji;
use crate::theme;
use eframe::egui::{self, Align2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2, pos2, vec2};
use fc_core::command::Command;
use fc_core::ids::{LabelId, PersonId};
use fc_core::labels::{self, LabelAssign, LabelCommand, LabelUnassign};
use fc_core::project_info::Label;
use fc_core::reactions;
use fc_core::{BoardId, Item};

/// Height of a label pill or reaction chip (`Label`, `Reaction` in the kit), on the 4 px grid.
const CHIP_HEIGHT: f32 = 20.0;
/// Text inset inside a chip.
const CHIP_PADDING: f32 = 8.0;
/// Gap between chips.
const CHIP_GAP: f32 = 4.0;
/// Height of one row in the label picker.
const PICKER_ROW_HEIGHT: f32 = 28.0;
/// Diameter of a label's colour dot in the picker.
const DOT_SIDE: f32 = 12.0;
/// Size of an emoji in the quick reactions row.
const QUICK_EMOJI_SIZE: f32 = 18.0;
/// The reactions offered before the full picker, the same idea as the context menu's React ▸.
// ponytail: the set is mine (common reactions plus two for the Halloween content).
const QUICK_REACTIONS: [&str; 6] = ["👍", "❤", "😂", "😮", "👻", "🎃"];

/// Labels: the item's pills, and the "+" picker.
pub(super) fn labels_section(app: &mut FrankApp, ui: &mut egui::Ui, item: &Item) {
    let board = app.current;
    let project_labels = app.ws.project_info(board).labels.clone();
    section_with_action(ui, "Labels", (Icon::Plus, "Add a label"), |ui, add| {
        let on_item: Vec<&Label> = item
            .labels
            .iter()
            .filter_map(|id| project_labels.iter().find(|label| label.id == *id))
            .collect();
        if on_item.is_empty() {
            hint(ui, "No labels yet");
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(CHIP_GAP, CHIP_GAP);
                for label in on_item {
                    let (fill, text) = label_colors(label.color, app.ws.project_info(board));
                    chip(ui, &label.name, fill, text, None).on_hover_text("Add or remove labels with +");
                }
            });
        }
        popover(add, |ui| label_picker(app, ui, item, &project_labels));
    });
}

/// Find, tick and create labels for this item; "Manage labels…" opens the manager window.
fn label_picker(app: &mut FrankApp, ui: &mut egui::Ui, item: &Item, project_labels: &[Label]) {
    let board = app.current;
    let field = egui::TextEdit::singleline(&mut app.organise_ui.label_query).hint_text("Find or create a label");
    let field = ui.add(field.desired_width(f32::INFINITY));
    if !field.has_focus() && app.organise_ui.label_query.is_empty() {
        field.request_focus();
    }
    let query = app.organise_ui.label_query.trim().to_owned();
    let lowered = query.to_lowercase();
    let mut commands = Vec::new();
    for label in project_labels.iter().filter(|label| label.name.to_lowercase().contains(&lowered)) {
        let is_on = item.labels.contains(&label.id);
        if picker_row(app, ui, label, is_on).clicked() {
            commands.push(toggle_label(board, item, label.id, is_on));
        }
    }
    let is_new = !query.is_empty() && labels::find_by_name(project_labels, &query).is_none();
    let pressed_enter = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
    if is_new && (ui.button(format!("Create \"{query}\"")).clicked() || pressed_enter) {
        create_and_assign(app, &query, &[item.id]);
        app.organise_ui.label_query.clear();
    }
    if project_labels.is_empty() && query.is_empty() {
        hint(ui, "Type a name to create the first label");
    }
    crate::widgets::separator(ui);
    if canvas::menu::entry(ui, "Manage labels…", "") {
        app.organise_ui.is_manager_open = true;
        ui.close();
    }
    for command in commands {
        canvas::emit(app, command);
    }
}

fn toggle_label(board: BoardId, item: &Item, label: LabelId, is_on: bool) -> Command {
    let items = vec![item.id];
    let labels = vec![label];
    if is_on {
        return Command::Label(LabelCommand::Unassign(LabelUnassign { board, items, labels }));
    }
    Command::Label(LabelCommand::Assign(LabelAssign { board, items, labels }))
}

/// One label in the picker: colour dot, name, and a check when the item has it.
fn picker_row(app: &FrankApp, ui: &mut egui::Ui, label: &Label, is_on: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), PICKER_ROW_HEIGHT), Sense::click());
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, theme::RADIUS_SM, theme::bg_hover());
    }
    let (fill, _) = label_colors(label.color, app.ws.project_info(app.current));
    let dot = pos2(rect.left() + 8.0 + DOT_SIDE / 2.0, rect.center().y);
    painter.circle(dot, DOT_SIDE / 2.0, fill, Stroke::new(1.0, theme::border_strong()));
    let text_pos = pos2(dot.x + DOT_SIDE, rect.center().y);
    let font = theme::regular(theme::UI_MD);
    painter.text(text_pos, Align2::LEFT_CENTER, &label.name, font, theme::text_primary());
    if is_on {
        let mark = Rect::from_center_size(pos2(rect.right() - 16.0, rect.center().y), Vec2::splat(theme::ICON_SIZE));
        icons::paint(painter, mark, Icon::Check, theme::accent());
    }
    response
}

/// Reactions: a chip per emoji with its count (a click adds or takes off yours), and the smiley picker.
pub(super) fn reactions_section(app: &mut FrankApp, ui: &mut egui::Ui, item: &Item) {
    let mine = reactions::reaction_of(item, PersonId::LOCAL).map(str::to_owned);
    let mut picked: Option<String> = None;
    section_with_action(ui, "Reactions", (Icon::Smiley, "React"), |ui, react| {
        if item.reactions.is_empty() {
            hint(ui, "No reactions yet");
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(CHIP_GAP, CHIP_GAP);
                for reaction in &item.reactions {
                    let is_mine = mine.as_deref() == Some(reaction.emoji.as_str());
                    let text = format!("{} {}", reaction.emoji, reaction.people.len());
                    let response = reaction_chip(ui, &text, is_mine);
                    let tip = if is_mine { "Take your reaction off" } else { "React with this" };
                    if response.on_hover_text(tip).clicked() {
                        picked = Some(reaction.emoji.clone());
                    }
                }
            });
        }
        if let Some(emoji) = popover(react, |ui| reaction_picker(app, ui, mine.as_deref())).flatten() {
            picked = Some(emoji);
        }
    });
    let Some(emoji) = picked else { return };
    app.organise_ui.emoji_query.clear();
    let is_mine = mine.as_deref() == Some(emoji.as_str());
    set_reaction(app, item.id, if is_mine { None } else { Some(emoji) });
}

/// The quick reactions, then the full emoji picker. Returns the emoji clicked.
fn reaction_picker(app: &mut FrankApp, ui: &mut egui::Ui, mine: Option<&str>) -> Option<String> {
    let mut picked = None;
    ui.horizontal(|ui| {
        for emoji in QUICK_REACTIONS {
            let is_mine = mine == Some(emoji);
            if ui.selectable_label(is_mine, RichText::new(emoji).size(QUICK_EMOJI_SIZE)).clicked() {
                picked = Some(emoji.to_owned());
            }
        }
    });
    let search = egui::TextEdit::singleline(&mut app.organise_ui.emoji_query).hint_text("Search emoji");
    ui.add(search.desired_width(f32::INFINITY));
    let query = app.organise_ui.emoji_query.clone();
    if let Some(emoji) = emoji::picker(ui, &mut app.organise_ui.emoji_picker, &query) {
        picked = Some(emoji.to_owned());
    }
    if picked.is_some() {
        ui.close();
    }
    picked
}

/// A pill with `text` on `fill`, with an outline when `outline` is given. Returns its response.
fn chip(
    ui: &mut egui::Ui,
    text: &str,
    fill: egui::Color32,
    text_color: egui::Color32,
    outline: Option<egui::Color32>,
) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), theme::medium(theme::UI_XS), text_color);
    let size = vec2(galley.size().x + CHIP_PADDING * 2.0, CHIP_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, CHIP_HEIGHT / 2.0, fill);
    if let Some(outline) = outline {
        painter.rect_stroke(rect, CHIP_HEIGHT / 2.0, Stroke::new(1.0, outline), StrokeKind::Inside);
    }
    painter.galley(rect.center() - galley.size() / 2.0, galley, text_color);
    response
}

/// A reaction chip: accent-tinted with an accent outline when it is yours, grey otherwise.
fn reaction_chip(ui: &mut egui::Ui, text: &str, is_mine: bool) -> egui::Response {
    let response = if is_mine {
        chip(ui, text, theme::accent_subtle(), theme::accent_text(), Some(theme::accent()))
    } else {
        chip(ui, text, theme::bg_pressed(), theme::text_primary(), None)
    };
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
