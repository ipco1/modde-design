//! The reply box at the foot of the popover (`Collab/CommentReply`, K10): a field with "Reply", an emoji button, an
//! `@` button that starts a mention, and the send arrow. Enter sends, Shift+Enter is a new line. `@` lists people and
//! agents (`mention.rs`); the mention is written as text, and the core notifies the person it names.

use super::look;
use super::mention;
use super::popover::{Action, State};
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::richtext::emoji;
use crate::theme;
use crate::widgets::{self, TooltipExt};
use eframe::egui::{self, Align, Layout, Margin, Rect, Sense, Vec2, vec2};

const WIDTH: f32 = 320.0;
const FOOTER_PADDING: i8 = 12;
const BOX_PADDING_X: i8 = 12;
const BOX_PADDING_Y: i8 = 8;
const BOX_GAP: f32 = 8.0;
/// The send button's diameter and its arrow.
const SEND_SIDE: f32 = 24.0;
const SEND_ARROW: f32 = 16.0;
const PICKER_WIDTH: f32 = 8.0 * 32.0 + 16.0;

fn field_id() -> egui::Id {
    egui::Id::unique("fc-comment-reply")
}

/// The reply box. `wants_focus` puts the keyboard in it (a new pin); `is_reply` says there are messages above.
pub(super) fn footer(
    ui: &mut egui::Ui,
    app: &FrankApp,
    state: &mut State,
    wants_focus: bool,
    is_reply: bool,
    actions: &mut Vec<Action>,
) {
    let margin = Margin::same(FOOTER_PADDING);
    egui::Frame::new().inner_margin(margin).show(ui, |ui| {
        let box_margin = Margin::symmetric(BOX_PADDING_X, BOX_PADDING_Y);
        let field =
            egui::Frame::new().fill(theme::overlay_field()).corner_radius(theme::RADIUS_LG).inner_margin(box_margin);
        field.show(ui, |ui| {
            ui.set_width(WIDTH - 2.0 * f32::from(FOOTER_PADDING) - 2.0 * f32::from(BOX_PADDING_X));
            ui.spacing_mut().item_spacing = vec2(BOX_GAP, BOX_GAP);
            let is_sending = take_enter(ui);
            text_field(ui, app, state, wants_focus, is_reply);
            tools(ui, state, is_sending, actions);
        });
    });
}

/// Enter sends: taken before the field sees it, which would add a line. Shift+Enter is left for the field.
fn take_enter(ui: &mut egui::Ui) -> bool {
    let is_enter = ui.memory(|memory| memory.has_focus(field_id()))
        && ui.input(|input| input.key_pressed(egui::Key::Enter) && !input.modifiers.shift && !input.modifiers.command);
    if is_enter {
        ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
    }
    is_enter
}

fn text_field(ui: &mut egui::Ui, app: &FrankApp, state: &mut State, wants_focus: bool, is_reply: bool) {
    let hint = if is_reply { "Reply" } else { "Add a comment" };
    let hint = egui::RichText::new(hint).font(theme::regular(theme::UI_MD)).color(theme::overlay_text_secondary());
    let output = egui::TextEdit::multiline(&mut state.reply)
        .id(field_id())
        .frame(egui::Frame::NONE)
        .hint_text(hint)
        .desired_width(f32::INFINITY)
        .desired_rows(1)
        .font(theme::regular(theme::UI_MD))
        .text_color(theme::overlay_text())
        .show(ui);
    if wants_focus {
        output.response.request_focus();
    }
    if let Some(caret) = output.cursor_range.map(|range| range.primary.index) {
        mention::mention_list(app, ui, &mut state.reply, field_id(), caret.into());
    }
}

/// The emoji button, the `@` button and the send arrow.
fn tools(ui: &mut egui::Ui, state: &mut State, is_sending: bool, actions: &mut Vec<Action>) {
    let has_text = !state.reply.trim().is_empty();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let smiley = look::icon_button(ui, Icon::Smiley, "Emoji");
        emoji_menu(&smiley, state);
        if look::icon_button(ui, Icon::At, "Mention someone").clicked() {
            state.reply.push('@');
            mention::set_caret(ui.ctx(), field_id(), state.reply.chars().count());
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let send = send_button(ui, has_text);
            if (send.clicked() || is_sending) && has_text {
                actions.push(Action::Send(state.reply.trim().to_owned()));
            }
        });
    });
}

/// The send arrow (`Collab/CommentReply`): a 24 px accent circle with a white arrow once there is text, a bare grey
/// arrow before.
fn send_button(ui: &mut egui::Ui, has_text: bool) -> egui::Response {
    let sense = if has_text { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(SEND_SIDE), sense);
    let response = response.tooltip("Send");
    let painter = ui.painter();
    let arrow = Rect::from_center_size(rect.center(), Vec2::splat(SEND_ARROW));
    if has_text {
        let fill = if response.hovered() { theme::palette().accent_fill_hover } else { theme::accent_fill() };
        painter.circle_filled(rect.center(), SEND_SIDE / 2.0, fill);
        icons::paint(painter, arrow, Icon::ArrowUp, theme::text_on_accent());
    } else {
        icons::paint(painter, arrow, Icon::ArrowUp, theme::overlay_text_disabled());
    }
    widgets::focus_ring(ui, &response, rect, (SEND_SIDE / 2.0) as u8);
    response
}

/// The emoji picker the smiley opens; the chosen emoji goes at the end of the text.
fn emoji_menu(smiley: &egui::Response, state: &mut State) {
    egui::Popup::menu(smiley)
        .id(egui::Id::unique("fc-comment-reply-emoji"))
        .frame(widgets::overlay::menu_frame())
        .style(widgets::overlay::menu_style())
        .width(PICKER_WIDTH)
        .show(|ui| {
            if let Some(picked) = emoji::picker(ui, &mut state.emoji, "") {
                state.reply.push_str(picked);
                mention::set_caret(ui.ctx(), field_id(), state.reply.chars().count());
                ui.close();
            }
        });
}
