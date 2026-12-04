//! The open thread's popover (`Collab/CommentPopover`, K4, K5, K7, K8, K10): a dark card 320 wide next to its pin,
//! above every canvas item. The header has the check (resolve, and the pin goes), the menu (copy link, mark as
//! unread, delete thread) and close. Under it the messages, then the reply box. One popover is open at a time; Esc,
//! a press outside it or opening another pin closes it.
//!
//! A draft pin shows the same popover with no messages. Its first send runs `comment_start`; closing it before then
//! leaves nothing on the board.
//!
//! Each button is one command through `app.dispatch`: resolve, delete thread, edit, delete message, react, reply.
//! Copy link and the read marks are view state.

use super::look;
use super::{CommentMode, Open, Target, message, pins, reply};
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::richtext::emoji::PickerState;
use crate::theme;
use crate::widgets::{self, MenuRowKind, TooltipExt};
use eframe::egui::{self, Align, Align2, Layout, Order, Pos2, Rect, Vec2, pos2, vec2};
use fc_core::author::unix_ms_now;
use fc_core::ids::CommentId;
use fc_core::kinds::CommentCommand;
use fc_core::kinds::comment::inbox::{CommentsRead, thread_link};
use fc_core::kinds::comment::{
    Comment, CommentAdd, CommentDelete, CommentDeleteThread, CommentEdit, CommentReact, CommentResolve,
};
use fc_core::{Author, Command, Id, ItemKind};

/// The popover's width, the space between it and its pin, and the header's height.
const WIDTH: f32 = 320.0;
const PIN_GAP: f32 = 8.0;
const HEADER_HEIGHT: f32 = 40.0;
const HEADER_PADDING_LEFT: f32 = 16.0;
const HEADER_PADDING_RIGHT: f32 = 8.0;
/// The messages scroll inside this height.
const BODY_MAX_HEIGHT: f32 = 232.0;
const MENU_WIDTH: f32 = 200.0;
/// The reason shown on the disabled "Delete thread".
const DELETE_REFUSED: &str = "Only the author can delete this thread";

/// What the popover remembers while it is open: what is typed and what is being edited.
#[derive(Default)]
pub(super) struct State {
    /// The reply (or first message) being typed.
    pub reply: String,
    /// The message being edited and its text.
    pub edit: Option<(CommentId, String)>,
    /// The edit box takes the keyboard on the next frame.
    pub wants_edit_focus: bool,
    pub emoji: PickerState,
}

/// What the user did in the popover this frame.
pub(super) enum Action {
    Close,
    Resolve(bool),
    CopyLink,
    MarkUnread,
    DeleteThread,
    DeleteMessage(CommentId),
    SaveEdit(CommentId, String),
    React { comment: CommentId, emoji: String, is_on: bool },
    Send(String),
}

/// The thread as the popover shows it, copied so the board is free while the popover draws.
pub(super) struct ThreadView {
    pub thread: Id,
    pub is_resolved: bool,
    pub messages: Vec<Comment>,
    /// The local person may delete the thread: they wrote its first message, or it has none.
    pub can_delete: bool,
}

/// The popover of the open pin, if any.
pub(super) fn show(app: &mut FrankApp, ctx: &egui::Context, canvas: Rect) {
    let Some(open) = app.canvas.view.comment_mode.open else { return };
    let view = match open.target {
        Target::Thread(thread) => match thread_view(app, thread) {
            Some(view) => Some(view),
            // The thread is gone (deleted, undone): nothing to show.
            None => {
                app.canvas.view.comment_mode.close();
                return;
            }
        },
        Target::Draft(_) => None,
    };
    if let Some(view) = view.as_ref() {
        mark_new_messages_read(app, view);
    }
    let tip = match open.target {
        Target::Thread(thread) => app.doc.item(thread).map(|item| item.transform.pos),
        Target::Draft(placed) => Some(placed.tip),
    };
    let Some(tip) = tip else { return };
    let pin = pins::pin_rect(app.canvas.cam.to_screen(canvas, tip));
    let (at, pivot) = position(pin, ctx.content_rect());
    // Read before the fields draw: a focused text field takes Escape for itself, and an open menu takes it first.
    let is_menu_open = egui::Popup::is_any_open(ctx);
    let has_escaped = ctx.input(|input| input.key_pressed(egui::Key::Escape)) && !is_menu_open;
    let mut state = std::mem::take(&mut app.canvas.view.comment_mode.popover);
    let mut actions: Vec<Action> = Vec::new();
    let area = egui::Area::new(egui::Id::unique("fc-comment-popover"))
        .order(Order::Foreground)
        .pivot(pivot)
        .fixed_pos(at)
        .constrain(true)
        .show(ctx, |ui| {
            frame().show(ui, |ui| {
                widgets::overlay::menu_style().apply(ui.style_mut());
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ui.set_width(WIDTH);
                content(app, ui, &mut state, &open, view.as_ref(), &mut actions);
            });
        });
    let rect = area.response.rect;
    if is_pressed_outside(ctx, rect, &app.canvas.view.comment_mode, is_menu_open) || has_escaped {
        actions.push(Action::Close);
    }
    let mode = &mut app.canvas.view.comment_mode;
    mode.popover = state;
    if let Some(open) = mode.open.as_mut() {
        open.wants_focus = false;
    }
    for action in actions {
        run(app, ctx, action);
    }
}

/// The popover's frame: the dark surface of the menus with the kit's two-layer shadow.
fn frame() -> egui::Frame {
    let shadow = egui::Shadow { offset: [0, 5], blur: 17, spread: 0, color: theme::overlay_shadow() };
    egui::Frame::new()
        .fill(theme::overlay_bg())
        .stroke(egui::Stroke::new(1.0, theme::overlay_border()))
        .corner_radius(theme::RADIUS_XL)
        .shadow(shadow)
        .inner_margin(egui::Margin::ZERO)
}

/// Where the popover hangs: right of its pin and level with its top, or left of the pin when the screen has no room
/// on the right. The area keeps the rest on screen.
fn position(pin: Rect, screen: Rect) -> (Pos2, Align2) {
    if pin.right() + PIN_GAP + WIDTH <= screen.right() {
        (pos2(pin.right() + PIN_GAP, pin.top()), Align2::LEFT_TOP)
    } else {
        (pos2(pin.left() - PIN_GAP, pin.top()), Align2::RIGHT_TOP)
    }
}

/// A press outside the popover that no menu, pin or drag owns: it closes the popover.
fn is_pressed_outside(ctx: &egui::Context, popover: Rect, mode: &CommentMode, is_menu_open: bool) -> bool {
    let origin = ctx.input(|input| if input.pointer.any_pressed() { input.pointer.press_origin() } else { None });
    let Some(origin) = origin else { return false };
    !popover.contains(origin) && !is_menu_open && !mode.is_over_pin(origin)
}

pub(super) fn thread_view(app: &FrankApp, thread: Id) -> Option<ThreadView> {
    let ItemKind::Comment(found) = &app.doc.item(thread)?.kind else { return None };
    let can_delete = found.messages.first().is_none_or(|first| first.posted.by == Author::User);
    Some(ThreadView { thread, is_resolved: found.is_resolved, messages: found.messages.clone(), can_delete })
}

/// Opening a thread reads it, and so does a message that arrives while it is open.
fn mark_new_messages_read(app: &mut FrankApp, view: &ThreadView) {
    let Some(open) = app.canvas.view.comment_mode.open.as_mut() else { return };
    if view.messages.len() <= open.seen_messages {
        return;
    }
    open.seen_messages = view.messages.len();
    let read = CommentsRead { board: app.current, threads: vec![view.thread], unread: false };
    if let Err(error) = crate::resume::mark_comments_read(app, &read) {
        app.status = error;
    }
}

fn content(
    app: &FrankApp,
    ui: &mut egui::Ui,
    state: &mut State,
    open: &Open,
    view: Option<&ThreadView>,
    actions: &mut Vec<Action>,
) {
    header(ui, view, actions);
    if let Some(view) = view {
        let cx = message::Context { app, view, now_ms: unix_ms_now() };
        egui::ScrollArea::vertical().max_height(BODY_MAX_HEIGHT).auto_shrink([false, true]).show(ui, |ui| {
            for comment in &view.messages {
                message::row(ui, &cx, state, comment, actions);
            }
        });
    }
    reply::footer(ui, app, state, open.wants_focus, view.is_some(), actions);
}

/// The title with the resolve check, the thread's menu and close.
fn header(ui: &mut egui::Ui, view: Option<&ThreadView>, actions: &mut Vec<Action>) {
    let is_resolved = view.is_some_and(|view| view.is_resolved);
    let title = if is_resolved { "Resolved" } else { "Comment" };
    ui.allocate_ui_with_layout(vec2(WIDTH, HEADER_HEIGHT), Layout::left_to_right(Align::Center), |ui| {
        ui.add_space(HEADER_PADDING_LEFT);
        ui.label(egui::RichText::new(title).font(theme::semibold(theme::UI_MD)).color(theme::overlay_text()));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(HEADER_PADDING_RIGHT);
            ui.spacing_mut().item_spacing.x = 2.0;
            if look::icon_button(ui, Icon::X, "Close").clicked() {
                actions.push(Action::Close);
            }
            let Some(view) = view else { return };
            let more = look::icon_button(ui, Icon::DotsThree, "More");
            thread_menu(&more, view, actions);
            let (icon, tooltip) =
                if is_resolved { (Icon::ArrowCounterClockwise, "Reopen") } else { (Icon::Check, "Resolve") };
            if look::icon_button(ui, icon, tooltip).clicked() {
                actions.push(Action::Resolve(!is_resolved));
            }
        });
    });
}

/// The thread's menu (`Collab/CommentThreadMenu`): Copy link, Mark as unread, Delete thread (disabled, with the
/// reason, for someone else's thread).
fn thread_menu(more: &egui::Response, view: &ThreadView, actions: &mut Vec<Action>) {
    let id = egui::Id::unique("fc-comment-thread-menu").with(view.thread);
    egui::Popup::menu(more)
        .id(id)
        .frame(widgets::overlay::menu_frame())
        .style(widgets::overlay::menu_style())
        .width(MENU_WIDTH)
        .show(|ui| {
            if widgets::menu_row(ui, MenuRowKind::Default, None, "Copy link", "").clicked() {
                actions.push(Action::CopyLink);
            }
            if widgets::menu_row(ui, MenuRowKind::Default, None, "Mark as unread", "").clicked() {
                actions.push(Action::MarkUnread);
            }
            let delete = ui.add_enabled_ui(view.can_delete, |ui| {
                widgets::menu_row(ui, MenuRowKind::Danger, None, "Delete thread", "")
            });
            if delete.inner.clone().tooltip_when_disabled(DELETE_REFUSED).clicked() && view.can_delete {
                actions.push(Action::DeleteThread);
            }
        });
}

/// Does what the popover asked for. Each change to a thread is one command.
pub(super) fn run(app: &mut FrankApp, ctx: &egui::Context, action: Action) {
    let board = app.current;
    let Some(target) = app.canvas.view.comment_mode.open_target() else { return };
    let command = match (action, target) {
        (Action::Close, _) => {
            app.canvas.view.comment_mode.close();
            return;
        }
        (Action::Send(text), Target::Draft(placed)) => {
            send_first_message(app, placed.start_command(board, text));
            return;
        }
        (Action::Send(text), Target::Thread(item)) => {
            app.canvas.view.comment_mode.popover.reply.clear();
            CommentCommand::Add(CommentAdd { board, item, text, attachments: Vec::new() })
        }
        // Nothing to resolve, delete, edit or react to before the thread exists.
        (_, Target::Draft(_)) => return,
        (Action::Resolve(is_resolved), Target::Thread(item)) => {
            if is_resolved {
                // The pin leaves the canvas with it: the popover closes (it lives in the panel's Resolved list).
                app.canvas.view.comment_mode.close();
            }
            CommentCommand::Resolve(CommentResolve { board, item, is_resolved })
        }
        (Action::CopyLink, Target::Thread(item)) => {
            ctx.copy_text(thread_link(board, item));
            return;
        }
        (Action::MarkUnread, Target::Thread(item)) => {
            mark_unread(app, item);
            return;
        }
        (Action::DeleteThread, Target::Thread(item)) => {
            CommentCommand::DeleteThread(CommentDeleteThread { board, item })
        }
        (Action::DeleteMessage(comment), Target::Thread(item)) => {
            CommentCommand::Delete(CommentDelete { board, item, comment })
        }
        (Action::SaveEdit(comment, text), Target::Thread(item)) => {
            app.canvas.view.comment_mode.popover.edit = None;
            CommentCommand::Edit(CommentEdit { board, item, comment, text })
        }
        (Action::React { comment, emoji, is_on }, Target::Thread(item)) => {
            CommentCommand::React(CommentReact { board, item, comment, emoji, is_on, person: None })
        }
    };
    // A refusal (someone else's message) goes to the status line.
    let _ = app.dispatch(Command::Comment(command));
}

/// The first send of a draft pin: the thread is made now, with its message, and the popover goes on showing it.
fn send_first_message(app: &mut FrankApp, start: fc_core::kinds::comment::CommentStart) {
    match app.dispatch(Command::Comment(CommentCommand::Start(start))) {
        Ok(outcome) => {
            let mode = &mut app.canvas.view.comment_mode;
            mode.popover.reply.clear();
            if let (Some(open), Some(&thread)) = (mode.open.as_mut(), outcome.items.first()) {
                open.target = Target::Thread(thread);
                // The message is the person's own, so there is nothing unread to mark.
                open.seen_messages = 1;
            }
        }
        Err(error) => app.status = error.to_string(),
    }
}

/// "Mark as unread": the pin's ring comes back, so the popover closes to show it.
fn mark_unread(app: &mut FrankApp, thread: Id) {
    let read = CommentsRead { board: app.current, threads: vec![thread], unread: true };
    if let Err(error) = crate::resume::mark_comments_read(app, &read) {
        app.status = error;
    }
    app.canvas.view.comment_mode.close();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_popover_hangs_right_of_the_pin_and_flips_left_near_the_screen_edge() {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1_000.0, 700.0));
        let (at, pivot) = position(pins::pin_rect(pos2(100.0, 200.0)), screen);
        assert_eq!((at, pivot), (pos2(100.0 + 32.0 + PIN_GAP, 168.0), Align2::LEFT_TOP));
        let (_, flipped) = position(pins::pin_rect(pos2(900.0, 200.0)), screen);
        assert_eq!(flipped, Align2::RIGHT_TOP);
    }
}
