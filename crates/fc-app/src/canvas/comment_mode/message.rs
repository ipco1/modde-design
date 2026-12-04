//! One message in the popover (`Collab/CommentMessage`, K8, K9): avatar, name, time, "(edited)", the text and the
//! reactions under it. While the pointer is on the message, a react button shows at its top right and, on one's own
//! message, a menu with Edit and Delete. Deleting the first message of a pin deletes the thread (the core does it).

use super::look::{self, AVATAR_SIDE};
use super::popover::{Action, State, ThreadView};
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::richtext::emoji;
use crate::theme;
use crate::widgets::{self, MenuRowKind};
use eframe::egui::{self, Align, Layout, Margin, Rect, Sense, Vec2, pos2, vec2};
use fc_core::Author;
use fc_core::ids::PersonId;
use fc_core::kinds::comment::Comment;

const ROW_PADDING_X: i8 = 16;
const ROW_PADDING_Y: i8 = 8;
const GAP: f32 = 8.0;
/// Width of the popover; a message's content is this less its padding.
const POPOVER_WIDTH: f32 = 320.0;
/// A reaction chip's height and the padding at its sides (kit `Collab/CommentReaction`).
const CHIP_HEIGHT: f32 = 22.0;
const CHIP_PADDING: f32 = 8.0;
/// Fill of a chip the local person reacted with, as a share of the accent.
const MINE_FILL_OPACITY: f32 = 0.2;
const MENU_WIDTH: f32 = 160.0;
/// The emoji picker's menu is as wide as its eight 32 px columns and the menu's padding.
const PICKER_WIDTH: f32 = 8.0 * 32.0 + 16.0;

/// What a message row needs to know about its thread and the moment.
pub(super) struct Context<'a> {
    pub app: &'a FrankApp,
    pub view: &'a ThreadView,
    pub now_ms: u64,
}

/// Draws one message and what it asks for.
pub(super) fn row(
    ui: &mut egui::Ui,
    cx: &Context<'_>,
    state: &mut State,
    message: &Comment,
    actions: &mut Vec<Action>,
) {
    let who = look::who(&cx.app.ws.people, &message.posted.by);
    let is_own = message.posted.by == Author::User;
    let content_width = POPOVER_WIDTH - 2.0 * f32::from(ROW_PADDING_X);
    let margin = Margin::symmetric(ROW_PADDING_X, ROW_PADDING_Y);
    let shown = egui::Frame::new().inner_margin(margin).show(ui, |ui| {
        ui.set_width(content_width);
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        ui.horizontal_top(|ui| {
            let (disc, _) = ui.allocate_exact_size(Vec2::splat(AVATAR_SIDE), Sense::hover());
            look::paint_avatar(ui.painter(), disc.center(), AVATAR_SIDE, &who);
            ui.vertical(|ui| {
                let text_width = content_width - AVATAR_SIDE - GAP;
                ui.set_width(text_width);
                name_line(ui, &who.name, message, cx.now_ms);
                text(ui, state, message, text_width, actions);
                reactions(ui, message, actions);
            });
        });
    });
    let row_rect = shown.response.rect;
    let is_editing = state.edit.as_ref().is_some_and(|(id, _)| *id == message.id);
    let ids = MenuIds::of(cx.view, message);
    let is_menu_open = egui::Popup::is_id_open(ui.ctx(), ids.react) || egui::Popup::is_id_open(ui.ctx(), ids.more);
    if !is_editing && (ui.rect_contains_pointer(row_rect) || is_menu_open) {
        hover_buttons(ui, row_rect, message, is_own, ids, state, actions);
    }
}

/// The ids of a message's two menus, to tell whether one is open (the buttons stay while it is).
#[derive(Clone, Copy)]
struct MenuIds {
    react: egui::Id,
    more: egui::Id,
}

impl MenuIds {
    fn of(view: &ThreadView, message: &Comment) -> MenuIds {
        let key = (view.thread, message.id);
        MenuIds {
            react: egui::Id::unique("fc-comment-react").with(key),
            more: egui::Id::unique("fc-comment-message-menu").with(key),
        }
    }
}

/// The name, the time and "(edited)".
fn name_line(ui: &mut egui::Ui, name: &str, message: &Comment, now_ms: u64) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(egui::RichText::new(name).font(theme::semibold(theme::UI_SM)).color(theme::overlay_text()));
        let when = look::short_ago(message.posted.at_ms, now_ms);
        let small = |text: String| {
            egui::RichText::new(text).font(theme::regular(theme::UI_XS)).color(theme::overlay_text_secondary())
        };
        ui.label(small(when));
        if message.edited_at_ms.is_some() {
            ui.label(small("(edited)".to_owned()));
        }
    });
}

/// The message's text, or its edit box: Enter saves, Shift+Enter is a new line, Esc leaves the text as it was.
fn text(ui: &mut egui::Ui, state: &mut State, message: &Comment, width: f32, actions: &mut Vec<Action>) {
    let plain = fc_core::richtext::plain_text(&message.text);
    let Some((_, draft)) = state.edit.as_mut().filter(|(id, _)| *id == message.id) else {
        let job = super::mention::mention_job(&plain, width, theme::regular(theme::UI_MD), theme::overlay_text());
        ui.label(job);
        return;
    };
    let id = egui::Id::unique("fc-comment-edit").with(message.id);
    let is_saving = ui.memory(|memory| memory.has_focus(id))
        && ui.input(|input| input.key_pressed(egui::Key::Enter) && !input.modifiers.shift);
    if is_saving {
        ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
    }
    let is_cancelling = ui.input(|input| input.key_pressed(egui::Key::Escape));
    let edit = egui::TextEdit::multiline(draft)
        .id(id)
        .desired_width(width)
        .desired_rows(1)
        .font(theme::regular(theme::UI_MD))
        .text_color(theme::overlay_text())
        .show(ui);
    if state.wants_edit_focus {
        edit.response.request_focus();
        state.wants_edit_focus = false;
    }
    let Some((_, draft)) = state.edit.as_ref() else { return };
    if is_saving && !draft.trim().is_empty() {
        actions.push(Action::SaveEdit(message.id, draft.trim().to_owned()));
    } else if is_cancelling {
        state.edit = None;
    }
}

/// The reaction chips under a message: a click puts the local person's reaction on, or takes it off.
fn reactions(ui: &mut egui::Ui, message: &Comment, actions: &mut Vec<Action>) {
    if message.reactions.is_empty() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for reaction in &message.reactions {
            let is_mine = reaction.people.contains(&PersonId::LOCAL);
            let label = format!("{} {}", reaction.emoji, reaction.people.len());
            if chip(ui, &label, is_mine).clicked() {
                actions.push(Action::React { comment: message.id, emoji: reaction.emoji.clone(), is_on: !is_mine });
            }
        }
    });
}

/// One reaction (`Collab/CommentReaction`): default, or `mine` with an accent edge.
fn chip(ui: &mut egui::Ui, label: &str, is_mine: bool) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(label.to_owned(), theme::regular(theme::UI_XS), theme::overlay_text());
    let (rect, response) =
        ui.allocate_exact_size(vec2(galley.size().x + 2.0 * CHIP_PADDING, CHIP_HEIGHT), Sense::click());
    let fill = match (is_mine, response.hovered()) {
        (true, _) => theme::accent().gamma_multiply(MINE_FILL_OPACITY),
        (false, true) => theme::overlay_pressed(),
        (false, false) => theme::overlay_field(),
    };
    let edge = if is_mine { egui::Stroke::new(1.0, theme::accent()) } else { egui::Stroke::NONE };
    ui.painter().rect(rect, CHIP_HEIGHT / 2.0, fill, edge, egui::StrokeKind::Inside);
    let origin = pos2(rect.left() + CHIP_PADDING, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(origin, galley, theme::overlay_text());
    response
}

/// The react button, and on one's own message the menu with Edit and Delete, at the message's top right.
fn hover_buttons(
    ui: &mut egui::Ui,
    row: Rect,
    message: &Comment,
    is_own: bool,
    ids: MenuIds,
    state: &mut State,
    actions: &mut Vec<Action>,
) {
    let count = if is_own { 2.0 } else { 1.0 };
    let side = look::icon_button_side();
    let width = side * count + 2.0 * (count - 1.0);
    let top_right = pos2(row.right() - f32::from(ROW_PADDING_X), row.top() + f32::from(ROW_PADDING_Y));
    let area = Rect::from_min_size(pos2(top_right.x - width, top_right.y), vec2(width, side));
    let builder = egui::UiBuilder::new().max_rect(area).layout(Layout::right_to_left(Align::Center));
    let mut buttons = ui.new_child(builder);
    buttons.spacing_mut().item_spacing.x = 2.0;
    if is_own {
        let more = look::icon_button(&mut buttons, Icon::DotsThree, "More");
        message_menu(&more, ids.more, message, state, actions);
    }
    let react = look::icon_button(&mut buttons, Icon::Smiley, "Add reaction");
    react_menu(&react, ids.react, message, state, actions);
}

/// The message's menu (`Collab/CommentMessageMenu`): Edit and Delete.
fn message_menu(more: &egui::Response, id: egui::Id, message: &Comment, state: &mut State, actions: &mut Vec<Action>) {
    egui::Popup::menu(more)
        .id(id)
        .frame(widgets::overlay::menu_frame())
        .style(widgets::overlay::menu_style())
        .width(MENU_WIDTH)
        .show(|ui| {
            if widgets::menu_row(ui, MenuRowKind::Default, None, "Edit", "").clicked() {
                state.edit = Some((message.id, fc_core::richtext::plain_text(&message.text)));
                state.wants_edit_focus = true;
            }
            if widgets::menu_row(ui, MenuRowKind::Danger, None, "Delete", "").clicked() {
                actions.push(Action::DeleteMessage(message.id));
            }
        });
}

/// The emoji picker a react button opens; the chosen emoji reacts on the message.
fn react_menu(react: &egui::Response, id: egui::Id, message: &Comment, state: &mut State, actions: &mut Vec<Action>) {
    egui::Popup::menu(react)
        .id(id)
        .frame(widgets::overlay::menu_frame())
        .style(widgets::overlay::menu_style())
        .width(PICKER_WIDTH)
        .show(|ui| {
            if let Some(picked) = emoji::picker(ui, &mut state.emoji, "") {
                actions.push(Action::React { comment: message.id, emoji: picked.to_owned(), is_on: true });
                ui.close();
            }
        });
}
