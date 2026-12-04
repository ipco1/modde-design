//! Comment card (DR5.18): a comment thread that lives as its own card. A header with the message count and the
//! thread's state, the messages oldest first (author from the people list, when, rich text), and a reply row.
//!
//! A resolved thread folds to its header and first message, dimmed, and can still be read in the inspector or by
//! reopening it (DR10.5.3). The card's height follows its messages.
//!
//! Editing is a part edit (`Card::edit_part`): a double-click on one of your own messages edits it, anywhere else
//! it starts a reply. Enter posts the reply (Shift+Enter is a new line), Escape drops it, and clicking away posts
//! it. A message emptied while editing is deleted. The choice made on the first frame is kept in egui's memory,
//! because the part the canvas hands back doesn't say which message the pointer was on.

use super::{Card, CardPaint, CardView, DoubleClick, PartEdit};
use crate::app::FrankApp;
use crate::canvas::create::create_item;
use crate::canvas::menu::AddEntry;
use crate::canvas::paint::{
    Anchor, CARD_RADIUS, Fonts, Geo, Line, card, overdue_fill, overdue_text, success_fill, success_text,
};
use crate::canvas::rich_card::{self, MEASURE_SCALE, RichContext, TextStyle};
use crate::canvas::{Field, Part, ProjectChoices, emit};
use crate::icons::Icon;
use crate::richtext::cache;
use crate::richtext::editor::RichEditor;
use crate::richtext::layout::{LayoutParams, RichLayout};
use crate::richtext::look::{RichLook, Weight};
use crate::theme;
use eframe::egui::{self, Color32, Key, Modifiers, Painter, Rect, Vec2, vec2};
use fc_core::author::unix_ms_now;
use fc_core::color::palette::Theme;
use fc_core::command::ItemStyle;
use fc_core::ids::{CommentId, PersonId};
use fc_core::kinds::comment::inbox;
use crate::media::{MediaCache, MediaFrame};
use fc_core::MediaKind;
use fc_core::kinds::comment::{
    Comment, CommentAdd, CommentAnchor, CommentAttach, CommentDelete, CommentEdit, CommentReact, CommentResolve,
    CommentStart, CommentThread, Spot, TextQuote, author_name,
};
use fc_core::kinds::CommentCommand;
use fc_core::project_info::{Person, ProjectInfo};
use fc_core::remote::DateFormat;
use fc_core::{Author, BoardId, Command, Id, Item, ItemKind, V2, v2};
use std::ops::ControlFlow;
use std::sync::Arc;
use crate::i18n::tr;

/// Context menu entries that add this kind at the clicked point.
pub const ADD: &[AddEntry] = &[AddEntry { label: "New comment", icon: Icon::ChatCenteredText, add: add_comment }];

/// Size of a new comment card (world units); the height then follows the messages.
const COMMENT_SIZE: V2 = V2 { x: 280.0, y: 120.0 };
const PAD: f32 = 12.0;
const HEADER_HEIGHT: f32 = 36.0;
const HEADER_FONT: f32 = 13.0;
const HEADER_ICON: f32 = 16.0;
/// Avatar disc left of each message (world units).
const AVATAR_SIZE: f32 = 20.0;
/// Where a message's name and text start, right of the avatar.
const TEXT_X: f32 = PAD + AVATAR_SIZE + 8.0;
const NAME_FONT: f32 = 12.0;
/// Height of the name and time line of a message.
const NAME_ROW_HEIGHT: f32 = 20.0;
/// Body size of a message's rich text (world units).
const MESSAGE_FONT: f32 = 13.0;
/// Space between two messages (world units).
const MESSAGE_GAP: f32 = 12.0;
const REPLY_ROW_HEIGHT: f32 = 36.0;
/// The reply box sits this far inside its row, and its text this far inside the box (world units).
const REPLY_FIELD_INSET: f32 = 2.0;
const REPLY_TEXT_INSET: f32 = 8.0;
const REPLY_FONT: f32 = 13.0;
/// Thumbnail of an attached image and the gap between thumbnails and around them (world units).
const ATTACHMENT_SIZE: f32 = 56.0;
const ATTACHMENT_GAP: f32 = 4.0;
/// Space between a message's text and its attachment row or reaction row (world units).
const EXTRA_ROW_GAP: f32 = 6.0;
/// Reaction chip height and the space between chips (world units).
const REACTION_HEIGHT: f32 = 20.0;
const REACTION_GAP: f32 = 4.0;
/// The row under the header that shows the words a thread quotes (DR10.5.1): a bar in the accent colour, then the
/// words in one line (world units).
// ponytail: the kit's CommentThread has no quote line; this one is invented from its message rows.
const QUOTE_ROW_HEIGHT: f32 = 28.0;
const QUOTE_BAR_WIDTH: f32 = 2.0;
/// The bar is this much shorter than its row at the top and the bottom.
const QUOTE_BAR_INSET: f32 = 4.0;
/// Space between the bar and the words.
const QUOTE_TEXT_GAP: f32 = 8.0;
const QUOTE_FONT: f32 = 12.0;
/// Most characters of a quote the card shows: a line holds fewer, and a hand-edited file can hold far more.
const QUOTE_PREVIEW_CHARS: usize = 120;
/// Resolved chip in the header (world units).
const CHIP_HEIGHT: f32 = 20.0;
const CHIP_PAD: f32 = 8.0;
const CHIP_FONT: f32 = 11.0;
/// Space between two header chips (world units).
const CHIP_GAP: f32 = 4.0;
/// Opacity of a resolved thread's text.
const RESOLVED_FADE: f32 = 0.6;
/// A comment card is never shorter than this (world units).
const MIN_HEIGHT: f32 = 96.0;
/// Heights snap to this grid, so zoom-dependent text metrics don't make the card jitter.
const HEIGHT_GRID: f32 = 4.0;

/// Double-click part: edit the own message under the pointer, or reply.
const PICK_PART: Part = Part { id: 0, aspect: 0 };
/// Part that always starts a reply (a new comment card).
const REPLY_PART: Part = Part { id: 0, aspect: 1 };

const HOUR_MS: u64 = 60 * MINUTE_MS;
const MINUTE_MS: u64 = 60_000;
const DAY_MS: u64 = 24 * HOUR_MS;
/// Messages older than this show their date instead of "3 d ago".
const RELATIVE_FOR_MS: u64 = 7 * DAY_MS;

pub struct CommentCard;

impl Card for CommentCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Comment(thread) = &view.item.kind else { return None };
        let geo = view.geo;
        let painter = paint.painter;
        card(painter, geo, view.fill());
        if !geo.shows_text(MESSAGE_FONT) {
            return None;
        }
        let ctx = painter.ctx();
        let editing = match view.editing {
            Some(Field::Part(_)) => edit_state(ctx, view.item.id),
            _ => None,
        };
        let context = RichContext::for_board(ctx, paint.ws, paint.board);
        let message_look = message_look(&context, view.item);
        let layout = thread_layout(ctx, thread, geo.size.x, &message_look, editing.map(|state| state.reply_height));
        let look = ThreadLook {
            fonts: paint.fonts,
            people: &paint.ws.people,
            text_color: view.text_color(),
            message: message_look,
            now_ms: unix_ms_now(),
            date_format: paint.date_format,
            is_anchor_deleted: inbox::anchor_is_deleted(paint.doc, thread),
        };
        paint_header(painter, geo, thread, &look);
        paint_quote(painter, geo, thread, &look);
        paint_messages(painter, geo, thread, &layout, &look, editing.map(|state| state.target), paint.media);
        if let Some(reply_top) = layout.reply_top
            && editing.is_none_or(|state| state.target != EditTarget::Reply)
        {
            paint_reply_row(painter, geo, reply_top, paint.fonts);
        }
        let height = snapped_height(layout.height);
        if (height - view.transform.size.y).abs() > 0.5 { Some(v2(view.transform.size.x, height)) } else { None }
    }

    fn outline_radius(&self) -> f32 {
        CARD_RADIUS
    }

    fn double_click(&self, item: &Item, _local: V2, _size: V2) -> DoubleClick {
        match item.kind {
            ItemKind::Comment(_) => DoubleClick::Edit(Field::Part(PICK_PART)),
            _ => DoubleClick::Nothing,
        }
    }

    fn edit_part(&self, ui: &mut egui::Ui, edit: PartEdit<'_>) -> Option<egui::Response> {
        let ItemKind::Comment(thread) = &edit.item.kind else { return None };
        let ctx = ui.ctx().clone();
        let item = edit.item.id;
        let geo = edit_geo(&edit);
        let mut state = match (edit.is_loaded, edit_state(&ctx, item)) {
            (true, Some(state)) => state,
            _ => start_edit(&ctx, thread, &geo, &edit),
        };
        if !edit.is_loaded {
            *edit.buffer = match state.target {
                EditTarget::Message(comment) => message_text(thread, comment).unwrap_or_default().to_owned(),
                EditTarget::Reply => String::new(),
            };
        }
        let editor_id = egui::Id::unique(("fc-comment-editor", item));
        let has_focus = ctx.memory(|memory| memory.has_focus(editor_id));
        let is_enter = has_focus && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
        let is_escape = ui.input(|input| input.key_pressed(Key::Escape));

        let look = edit_look(&ctx, edit.item);
        let layout = thread_layout(&ctx, thread, geo.size.x, &look, Some(state.reply_height));
        let local = editor_area(&layout, state.target, geo.size.x);
        let screen = Rect::from_min_size(edit.card.min + local.min.to_vec2() * edit.scale, local.size() * edit.scale);
        let params = LayoutParams { width: local.width().max(1.0), scale: edit.scale, look };
        let before = edit.buffer.clone();
        // `@` offers the people of the workspace, so a mention is picked, not typed from memory (DR10.5.4).
        let choices = ProjectChoices { ws: edit.ws, doc: edit.doc, board: edit.board };
        let output = ui
            .scope_builder(egui::UiBuilder::new().max_rect(screen), |ui| {
                RichEditor::new(editor_id, edit.buffer, params).hint("Reply…").completions(&choices).show(ui)
            })
            .inner;
        state.reply_height = output.height.max(REPLY_FONT);
        store_edit_state(&ctx, item, state);

        let target = Target { board: edit.board, item };
        if let EditTarget::Message(comment) = state.target
            && *edit.buffer != before
            && !edit.buffer.trim().is_empty()
        {
            edit.commands.push(target.edit(comment, edit.buffer));
        }
        let is_finished = is_enter || output.response.lost_focus();
        if !is_finished {
            return Some(output.response);
        }
        clear_edit_state(&ctx, item);
        if !is_escape {
            finish(state.target, target, edit.buffer, edit.commands);
        }
        if is_enter { None } else { Some(output.response) }
    }

    fn is_size_editable(&self) -> bool {
        false
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
        let ItemKind::Comment(thread) = &item.kind else { return };
        let target = Target { board, item: item.id };
        comment_color_row(ui, item, board, edits);
        about_rows(ui, thread);
        let label = if thread.is_resolved { "Reopen thread" } else { "Resolve thread" };
        if ui.button(label).clicked() {
            edits.push(target.resolve(!thread.is_resolved));
        }
        if ui.button("Copy link").clicked() {
            ui.ctx().copy_text(inbox::thread_link(board, item.id));
        }
        let now_ms = unix_ms_now();
        let date_format = crate::prefs::get().date_format;
        for message in &thread.messages {
            ui.separator();
            let when = when_label(message.posted.at_ms, now_ms, date_format);
            ui.label(egui::RichText::new(format!("{} · {when}", inspector_name(&message.posted.by))).strong());
            ui.label(fc_core::richtext::plain_text(&message.text));
            if !message.attachments.is_empty() {
                let note = format!("{} image(s)", message.attachments.len());
                ui.label(egui::RichText::new(note).color(theme::text_secondary()));
            }
            reaction_buttons(ui, target, message, edits);
            if message.posted.by == Author::User && ui.small_button(tr("Delete")).clicked() {
                edits.push(target.delete(message.id));
            }
        }
        ui.label(egui::RichText::new(tr("Double-click the card to reply.")).color(theme::text_secondary()));
    }
}

/// What the thread is about inside its item, when it isn't the whole item (DR10.5.1): the words it quotes, or the
/// place it points at.
fn about_rows(ui: &mut egui::Ui, thread: &CommentThread) {
    if let Some((_, quote)) = thread.anchored_quote() {
        ui.label(egui::RichText::new("About these words").color(theme::text_secondary()));
        ui.label(quote_preview(&quote.text));
    } else if thread.anchored_spot().is_some() {
        ui.label(egui::RichText::new("About a place on the item").color(theme::text_secondary()));
    }
}

/// The emoji a message's reaction row offers, before the panel's full picker.
// ponytail: the set is mine, the same six as the item reactions (`organise::badges::QUICK_REACTIONS`).
pub(crate) const QUICK_REACTIONS: [&str; 6] = ["👍", "❤", "😂", "😮", "👻", "🎃"];

/// One button per quick emoji under a message: a click puts your reaction on, or takes it off if it is on.
pub(crate) fn reaction_buttons(ui: &mut egui::Ui, target: Target, message: &Comment, edits: &mut Vec<Command>) {
    ui.horizontal_wrapped(|ui| {
        for emoji in QUICK_REACTIONS {
            let is_on = message
                .reactions
                .iter()
                .any(|reaction| reaction.emoji == emoji && reaction.people.contains(&PersonId::LOCAL));
            if ui.selectable_label(is_on, emoji).clicked() {
                edits.push(target.react(message.id, emoji, !is_on));
            }
        }
    });
}

/// The thread's colour (DR10.5.7): the card's fill, from the shared palette, like a note's.
fn comment_color_row(ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
    ui.label(egui::RichText::new(tr("Colour")).color(theme::text_secondary()));
    let mut color = super::note::color_ref_of(item.style.fill);
    // ponytail: project colours aren't offered here, because `Card::inspector` doesn't get the workspace (a note's
    // colour row has the same limit).
    let project = ProjectInfo::default();
    if crate::color_picker::pick(ui, &mut color, &project) {
        let fill = color.fill(Theme::Light, &project.colors);
        let style = ItemStyle { board, item: item.id, fill: Some(fill), ..Default::default() };
        edits.push(Command::ItemStyle(style));
    }
}

/// The selection menu's "Comment" for one selected item, and "Resolve thread" / "Reopen thread" for one selected
/// comment card.
pub fn selection_section(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    let Some(id) = app.sel.single() else { return ControlFlow::Continue(()) };
    let Some(kind) = app.doc.item(id).map(|item| &item.kind) else { return ControlFlow::Continue(()) };
    let ItemKind::Comment(thread) = kind else {
        if crate::canvas::menu::entry(ui, "Comment", "") {
            ui.close();
            comment_start(app, id);
        }
        // Only when the menu was opened on the item: the thread then points at the place that was clicked.
        if let Some(spot) = menu_spot(app, id)
            && crate::canvas::menu::entry(ui, "Comment at this point", "")
        {
            ui.close();
            comment_at(app, id, spot);
        }
        return ControlFlow::Continue(());
    };
    let is_resolved = thread.is_resolved;
    let is_anchored = thread.anchor.is_some();
    let label = if is_resolved { "Reopen thread" } else { "Resolve thread" };
    if ui.button(label).clicked() {
        emit(app, Target { board: app.current, item: id }.resolve(!is_resolved));
        ui.close();
    }
    // An anchored thread follows its item; detached, it stays where it is put.
    if is_anchored && ui.button(tr("Detach from item")).clicked() {
        let detach = CommentAnchor { board: app.current, item: id, ..Default::default() };
        emit(app, Command::Comment(CommentCommand::Anchor(detach)));
        ui.close();
    }
    ControlFlow::Continue(())
}

/// "Comment" on an item (its menu, the inspector's comment button): starts a thread anchored to `item`, next to it,
/// and opens it for the first message. A refusal (the item is a comment, or gone) shows on the status line.
pub fn comment_start(app: &mut FrankApp, item: Id) {
    let board = app.current;
    begin_thread(app, CommentStart { board, item: Some(item), ..Default::default() });
}

/// "Comment at this point" (the item's menu): a thread that points at `spot` on `item`.
fn comment_at(app: &mut FrankApp, item: Id, spot: Spot) {
    let board = app.current;
    begin_thread(app, CommentStart { board, item: Some(item), spot: Some(spot), ..Default::default() });
}

/// The Comment button of the text bar (DR10.5.1): a thread that quotes `quote`, the words selected in `item`'s text.
pub fn comment_on_words(app: &mut FrankApp, item: Id, quote: TextQuote) {
    let board = app.current;
    begin_thread(app, CommentStart { board, item: Some(item), quote: Some(quote), ..Default::default() });
}

/// Starts the thread `start` describes and opens it for the first message. Starting one shows the comments again if
/// they were hidden: a card the user can't see can't be typed in.
fn begin_thread(app: &mut FrankApp, start: CommentStart) {
    if let Ok(outcome) = app.dispatch(Command::Comment(CommentCommand::Start(start)))
        && let Some(&card) = outcome.items.first()
    {
        app.canvas.view.are_comments_hidden = false;
        app.sel.set(card);
        app.canvas.start_editing(card, Field::Part(REPLY_PART));
    }
}

/// The place of `item` under the point where the context menu was opened, if that point is on the item.
fn menu_spot(app: &FrankApp, item: Id) -> Option<Spot> {
    let item = app.doc.item(item)?;
    let transform = app.doc.transform_at(item, app.time);
    Spot::at(&transform, app.canvas.menu_world)
}

/// "New comment" (the toolbar's comment button, `C` in Design): in a design space, a click on a layer starts a thread
/// anchored to it, which follows the layer; a click on empty canvas, or any click in Draft, adds a free thread at
/// `point`. Either way the first message is ready to type.
fn add_comment(app: &mut FrankApp, point: V2) {
    if crate::design::is_design_board(app)
        && let Some(layer) = layer_under(app, point)
    {
        comment_start(app, layer);
        return;
    }
    let kind = ItemKind::Comment(CommentThread::default());
    let Some(id) = create_item(app, kind, point, COMMENT_SIZE, None) else { return };
    app.canvas.view.are_comments_hidden = false;
    app.sel.set(id);
    app.canvas.start_editing(id, Field::Part(REPLY_PART));
}

/// The topmost layer under `point` that can carry a thread (not another comment card).
fn layer_under(app: &FrankApp, point: V2) -> Option<Id> {
    let hit = crate::canvas::hit::hit_at(app, point)?;
    let is_comment = app.doc.item(hit).is_some_and(|item| matches!(item.kind, ItemKind::Comment(_)));
    if is_comment { None } else { Some(hit) }
}

/// The thread a command goes to.
#[derive(Clone, Copy)]
pub(crate) struct Target {
    pub(crate) board: BoardId,
    pub(crate) item: Id,
}

impl Target {
    fn add(self, text: &str) -> Command {
        let add = CommentAdd { board: self.board, item: self.item, text: text.to_owned(), ..Default::default() };
        Command::Comment(CommentCommand::Add(add))
    }

    fn edit(self, comment: CommentId, text: &str) -> Command {
        let edit = CommentEdit { board: self.board, item: self.item, comment, text: text.to_owned() };
        Command::Comment(CommentCommand::Edit(edit))
    }

    fn delete(self, comment: CommentId) -> Command {
        Command::Comment(CommentCommand::Delete(CommentDelete { board: self.board, item: self.item, comment }))
    }

    pub(crate) fn react(self, comment: CommentId, emoji: &str, is_on: bool) -> Command {
        let emoji = emoji.to_owned();
        let react = CommentReact { board: self.board, item: self.item, comment, emoji, is_on, person: None };
        Command::Comment(CommentCommand::React(react))
    }

    pub(crate) fn attach(self, comment: CommentId, asset: String) -> Command {
        let add = vec![asset];
        let attach = CommentAttach { board: self.board, item: self.item, comment, add, remove: Vec::new() };
        Command::Comment(CommentCommand::Attach(attach))
    }

    pub(crate) fn resolve(self, is_resolved: bool) -> Command {
        let resolve = CommentResolve { board: self.board, item: self.item, is_resolved };
        Command::Comment(CommentCommand::Resolve(resolve))
    }
}

/// What a part edit of a comment card writes to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum EditTarget {
    /// One of the user's own messages.
    Message(CommentId),
    #[default]
    Reply,
}

/// A comment card's edit in progress, kept in egui's memory between frames.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct EditState {
    target: EditTarget,
    /// Height of the reply being typed (world units), so the card makes room for it.
    reply_height: f32,
}

fn edit_state_id(item: Id) -> egui::Id {
    egui::Id::unique(("fc-comment-edit", item))
}

fn edit_state(ctx: &egui::Context, item: Id) -> Option<EditState> {
    ctx.data(|data| data.get_temp(edit_state_id(item)))
}

fn store_edit_state(ctx: &egui::Context, item: Id, state: EditState) {
    ctx.data_mut(|data| data.insert_temp(edit_state_id(item), state));
}

fn clear_edit_state(ctx: &egui::Context, item: Id) {
    ctx.data_mut(|data| data.remove_temp::<EditState>(edit_state_id(item)));
}

/// Picks what the edit writes to on its first frame: the user's own message under the pointer, else a reply.
fn start_edit(ctx: &egui::Context, thread: &CommentThread, geo: &Geo, edit: &PartEdit<'_>) -> EditState {
    let mut target = EditTarget::Reply;
    let pointer = ctx.input(|input| input.pointer.interact_pos());
    if edit.part == PICK_PART
        && let Some(pointer) = pointer
    {
        let local = (pointer - edit.card.min) / edit.scale;
        let layout = thread_layout(ctx, thread, geo.size.x, &edit_look(ctx, edit.item), None);
        let row = layout.rows.iter().find(|row| (row.top..row.bottom).contains(&local.y));
        let own = row.filter(|row| thread.messages.iter().any(|m| m.id == row.comment && m.posted.by == Author::User));
        if let Some(row) = own {
            target = EditTarget::Message(row.comment);
        }
    }
    let state = EditState { target, reply_height: REPLY_FONT };
    store_edit_state(ctx, edit.item.id, state);
    state
}

/// The commands that end an edit: post a reply, or delete a message emptied while editing.
fn finish(edit_target: EditTarget, target: Target, buffer: &str, commands: &mut Vec<Command>) {
    let is_empty = buffer.trim().is_empty();
    match edit_target {
        EditTarget::Reply if !is_empty => commands.push(target.add(buffer)),
        EditTarget::Message(comment) if is_empty => commands.push(target.delete(comment)),
        EditTarget::Reply | EditTarget::Message(_) => {}
    }
}

fn message_text(thread: &CommentThread, comment: CommentId) -> Option<&str> {
    thread.messages.iter().find(|message| message.id == comment).map(|message| message.text.as_str())
}

/// A `Geo` for the card being edited, unrotated (comment editing ignores rotation).
fn edit_geo(edit: &PartEdit<'_>) -> Geo {
    Geo {
        center: edit.card.center(),
        size: edit.card.size() / edit.scale,
        scale: edit.scale,
        rotation: 0.0,
        opacity: 1.0,
        marked_item: None,
    }
}

/// Where each message and the reply row sit, from the card's top (world units).
struct ThreadLayout {
    rows: Vec<MessageRow>,
    /// Top of the reply row; `None` for a resolved thread.
    reply_top: Option<f32>,
    /// The card's height for this content.
    height: f32,
}

struct MessageRow {
    comment: CommentId,
    top: f32,
    text_top: f32,
    /// The message measured at `MEASURE_SCALE`, for its height (painting lays it out again at the zoom).
    measured: Arc<RichLayout>,
    /// Top of the row of attached images, if the message has any.
    attachments_top: Option<f32>,
    /// Top of the row of reaction chips, if the message has any.
    reactions_top: Option<f32>,
    /// Bottom of the whole message: its text, images and reactions.
    bottom: f32,
}

impl MessageRow {
    /// Bottom of the message's text, which is what an edit covers.
    fn text_bottom(&self) -> f32 {
        self.text_top + self.measured.height().max(MESSAGE_FONT)
    }
}

/// The look of a thread's messages, from the card's style: the same rules as a note's text (readable on the
/// card's fill, project colours).
fn message_look(context: &RichContext, item: &Item) -> RichLook {
    let style = TextStyle {
        font_size: MESSAGE_FONT,
        weight: Weight::Regular,
        text_color: item.style.text_color,
        background: rich_card::background_of(item.style.fill),
    };
    rich_card::look(context, &style)
}

/// The message look while editing. A part edit doesn't get the workspace, so project colours fall back to the
/// palette; the layout (and so the card's height) is the same.
fn edit_look(ctx: &egui::Context, item: &Item) -> RichLook {
    message_look(&RichContext::new(ctx, &ProjectInfo::default()), item)
}

/// Width of a message's text in a card `card_width` wide (world units).
fn message_width(card_width: f32) -> f32 {
    (card_width - TEXT_X - PAD).max(1.0)
}

/// Lays out the thread for a card `card_width` wide, measured at `MEASURE_SCALE` so the card's height doesn't
/// change while zooming. A resolved thread keeps only its first message and no reply row. `reply_height` is the
/// height of a reply being typed, if any.
fn thread_layout(
    ctx: &egui::Context,
    thread: &CommentThread,
    card_width: f32,
    look: &RichLook,
    reply_height: Option<f32>,
) -> ThreadLayout {
    let params = LayoutParams { width: message_width(card_width), scale: MEASURE_SCALE, look: look.clone() };
    let shown = if thread.is_resolved { 1 } else { thread.messages.len() };
    let mut rows = Vec::with_capacity(shown);
    let mut y = HEADER_HEIGHT + quote_row_height(thread);
    for message in thread.messages.iter().take(shown) {
        let measured = cache::shared_layout(ctx, &message.text, &params);
        let top = y;
        let text_top = top + NAME_ROW_HEIGHT;
        let mut bottom = text_top + measured.height().max(MESSAGE_FONT);
        let mut attachments_top = None;
        if !message.attachments.is_empty() {
            attachments_top = Some(bottom + EXTRA_ROW_GAP);
            bottom += EXTRA_ROW_GAP + ATTACHMENT_SIZE;
        }
        let mut reactions_top = None;
        if !message.reactions.is_empty() {
            reactions_top = Some(bottom + EXTRA_ROW_GAP);
            bottom += EXTRA_ROW_GAP + REACTION_HEIGHT;
        }
        y = bottom + MESSAGE_GAP;
        let comment = message.id;
        rows.push(MessageRow { comment, top, text_top, measured, attachments_top, reactions_top, bottom });
    }
    if thread.is_resolved {
        return ThreadLayout { rows, reply_top: None, height: y.max(MIN_HEIGHT) };
    }
    let reply_extra = reply_height.map_or(0.0, |height| (height - REPLY_FONT).max(0.0));
    let reply_top = if rows.is_empty() { y } else { y - MESSAGE_GAP * 0.5 };
    let height = (reply_top + REPLY_ROW_HEIGHT + reply_extra).max(MIN_HEIGHT);
    ThreadLayout { rows, reply_top: Some(reply_top), height }
}

/// The editor's box for `target`, in world units from the card's top-left corner.
fn editor_area(layout: &ThreadLayout, target: EditTarget, card_width: f32) -> Rect {
    let text_width = card_width - TEXT_X - PAD;
    let message_row = match target {
        EditTarget::Message(comment) => layout.rows.iter().find(|row| row.comment == comment),
        EditTarget::Reply => None,
    };
    if let Some(row) = message_row {
        let height = row.text_bottom() - row.text_top;
        return Rect::from_min_size(egui::pos2(TEXT_X, row.text_top), vec2(text_width, height));
    }
    let top = layout.reply_top.unwrap_or(HEADER_HEIGHT) + (REPLY_ROW_HEIGHT - REPLY_FONT) * 0.5;
    let inset = PAD + REPLY_TEXT_INSET;
    Rect::from_min_size(egui::pos2(inset, top), vec2(card_width - inset * 2.0, REPLY_FONT))
}

fn snapped_height(height: f32) -> f32 {
    ((height / HEIGHT_GRID).ceil() * HEIGHT_GRID).max(MIN_HEIGHT)
}

/// What every part of the thread is painted with.
struct ThreadLook<'a> {
    fonts: &'a Fonts,
    people: &'a [Person],
    text_color: Color32,
    /// The messages' rich text look.
    message: RichLook,
    now_ms: u64,
    /// How older messages write their date (Settings › Language and region › Date format).
    date_format: DateFormat,
    /// The item the thread was about is gone from the board.
    is_anchor_deleted: bool,
}

/// Icon, "Comment" or the message count, and the Resolved chip.
fn paint_header(painter: &Painter, geo: &Geo, thread: &CommentThread, look: &ThreadLook<'_>) {
    let mid = HEADER_HEIGHT * 0.5;
    geo.icon(painter, Icon::ChatCircle, vec2(PAD + HEADER_ICON * 0.5, mid), HEADER_ICON, theme::text_secondary());
    let count = thread.messages.len();
    let title = match count {
        0 => "Comment".to_owned(),
        1 => "1 message".to_owned(),
        _ => format!("{count} messages"),
    };
    let x = PAD + HEADER_ICON + 8.0;
    let line = Line { text: &title, font: look.fonts.strong(HEADER_FONT), color: look.text_color };
    geo.line_mid(painter, line, vec2(x, mid), geo.size.x * 0.5, Anchor::Start);
    paint_header_chips(painter, geo, thread, look, mid);
    // The hairline under the header (`CommentThread`), across the whole card.
    let hairline = vec2(geo.size.x, 1.0 / geo.scale);
    geo.fill(
        painter,
        vec2(0.0, HEADER_HEIGHT - hairline.y),
        hairline,
        egui::CornerRadius::ZERO,
        theme::border_subtle(),
    );
}

/// Height of the row under the header that shows the words the thread quotes; none for a thread that doesn't.
fn quote_row_height(thread: &CommentThread) -> f32 {
    if thread.anchored_quote().is_some() { QUOTE_ROW_HEIGHT } else { 0.0 }
}

/// The first characters of a quote without their Markdown marks, for one line of the card or a row of the inspector.
fn quote_preview(words: &str) -> String {
    let start: String = words.chars().take(QUOTE_PREVIEW_CHARS).collect();
    fc_core::richtext::plain_text(&start)
}

/// The words the thread quotes (DR10.5.1), without their markup, in one line under the header.
fn paint_quote(painter: &Painter, geo: &Geo, thread: &CommentThread, look: &ThreadLook<'_>) {
    let Some((_, quote)) = thread.anchored_quote() else { return };
    let bar_min = vec2(PAD, HEADER_HEIGHT + QUOTE_BAR_INSET);
    let bar_size = vec2(QUOTE_BAR_WIDTH, QUOTE_ROW_HEIGHT - QUOTE_BAR_INSET * 2.0);
    geo.fill(painter, bar_min, bar_size, egui::CornerRadius::ZERO, theme::accent());
    let words = quote_preview(&quote.text);
    let line = Line { text: &words, font: look.fonts.regular(QUOTE_FONT), color: theme::text_secondary() };
    let text_x = PAD + QUOTE_BAR_WIDTH + QUOTE_TEXT_GAP;
    let mid = HEADER_HEIGHT + QUOTE_ROW_HEIGHT * 0.5;
    geo.line_mid(painter, line, vec2(text_x, mid), geo.size.x - text_x - PAD, Anchor::Start);
}

/// A header chip: an icon and a word on a pill.
struct HeaderChip<'a> {
    text: &'a str,
    icon: Icon,
    fill: Color32,
    ink: Color32,
}

/// Paints `chip` in the header with its right edge at `right` (world units from the card's left). Returns its left
/// edge, so the next chip sits beside it.
fn paint_header_chip(painter: &Painter, geo: &Geo, fonts: &Fonts, mid: f32, right: f32, chip: &HeaderChip<'_>) -> f32 {
    let galley = geo.galley(painter, chip.text, fonts.strong(CHIP_FONT), chip.ink, geo.size.x);
    let width = galley.size().x / geo.scale + CHIP_PAD * 2.0 + CHIP_FONT + 4.0;
    let min = vec2(right - width, mid - CHIP_HEIGHT * 0.5);
    let corners = crate::canvas::paint::radius(CHIP_HEIGHT * 0.5 * geo.scale);
    geo.fill(painter, min, vec2(width, CHIP_HEIGHT), corners, chip.fill);
    geo.icon(painter, chip.icon, vec2(min.x + CHIP_PAD + CHIP_FONT * 0.5, mid), CHIP_FONT + 2.0, chip.ink);
    let line = Line { text: chip.text, font: fonts.strong(CHIP_FONT), color: chip.ink };
    geo.line_mid(painter, line, vec2(min.x + CHIP_PAD + CHIP_FONT + 4.0, mid), width, Anchor::Start);
    min.x - CHIP_GAP
}

/// "Resolved" in green and, when the layer the thread was about is gone, "Layer deleted", at the right of the header
/// (state colours, as v3's state pills).
fn paint_header_chips(painter: &Painter, geo: &Geo, thread: &CommentThread, look: &ThreadLook<'_>, mid: f32) {
    let mut right = geo.size.x - PAD;
    if thread.is_resolved {
        let resolved =
            HeaderChip { text: "Resolved", icon: Icon::CheckCircle, fill: success_fill(), ink: success_text() };
        right = paint_header_chip(painter, geo, look.fonts, mid, right, &resolved);
    }
    if look.is_anchor_deleted {
        let deleted =
            HeaderChip { text: "Layer deleted", icon: Icon::Warning, fill: overdue_fill(), ink: overdue_text() };
        paint_header_chip(painter, geo, look.fonts, mid, right, &deleted);
    }
}

fn paint_messages(
    painter: &Painter,
    geo: &Geo,
    thread: &CommentThread,
    layout: &ThreadLayout,
    look: &ThreadLook<'_>,
    editing: Option<EditTarget>,
    media: &mut MediaCache,
) {
    let fade = if thread.is_resolved { RESOLVED_FADE } else { 1.0 };
    let params = LayoutParams { width: message_width(geo.size.x), scale: geo.scale, look: look.message.clone() };
    for (message, row) in thread.messages.iter().zip(&layout.rows) {
        let name = author_name(&message.posted.by, look.people);
        paint_avatar(painter, geo, look.fonts, &name, row.top);
        let when = when_label(message.posted.at_ms, look.now_ms, look.date_format);
        let edited = if message.edited_at_ms.is_some() { " · edited" } else { "" };
        let header = format!("{name} · {when}{edited}");
        let line = Line { text: &header, font: look.fonts.strong(NAME_FONT), color: theme::text_secondary() };
        let name_mid = row.top + NAME_ROW_HEIGHT * 0.5;
        geo.line_mid(painter, line, vec2(TEXT_X, name_mid), geo.size.x - TEXT_X - PAD, Anchor::Start);
        // Rich text is laid out unrotated; a rotated thread shows its messages' names only.
        let is_edited_here = editing == Some(EditTarget::Message(message.id));
        if geo.rotation == 0.0 && !is_edited_here {
            let text = cache::shared_display_now(painter.ctx(), &message.text, &params);
            let placed = text.place(painter.ctx(), geo.at(vec2(TEXT_X, row.text_top)), geo.rotation);
            crate::search::paint_card_words(painter, geo, &placed.galley, placed.origin);
            text.paint(painter, &placed, geo.opacity * fade);
            if let Some(top) = row.attachments_top {
                paint_attachments(painter, geo, &message.attachments, top, media);
            }
            if let Some(top) = row.reactions_top {
                paint_reactions(painter, geo, message, top, look.fonts);
            }
        }
    }
}

/// The message's images as a row of square thumbnails under its text, cropped to fill. A picture that is still
/// loading is a flat block.
fn paint_attachments(painter: &Painter, geo: &Geo, assets: &[String], top: f32, media: &mut MediaCache) {
    let ctx = painter.ctx();
    for (index, asset) in assets.iter().enumerate() {
        let left = TEXT_X + index as f32 * (ATTACHMENT_SIZE + ATTACHMENT_GAP);
        let area = geo.sub(vec2(left, top), Vec2::splat(ATTACHMENT_SIZE));
        let display_px = area.size().max_elem() * ctx.pixels_per_point();
        let corners = crate::canvas::paint::radius(f32::from(theme::RADIUS_MD) * geo.scale);
        match media.still_sized(ctx, asset, MediaKind::Image, display_px) {
            MediaFrame::Ready { texture, size } => {
                let uv = crate::canvas::paint::cover_uv(size, area.size());
                painter.add(egui::epaint::RectShape::filled(area, corners, Color32::WHITE).with_texture(texture, uv));
            }
            MediaFrame::Loading | MediaFrame::Failed(_) => {
                painter.rect_filled(area, corners, crate::canvas::paint::skeleton());
            }
        }
    }
}

/// One chip per emoji with its count, under the message's text and images.
fn paint_reactions(painter: &Painter, geo: &Geo, message: &Comment, top: f32, fonts: &Fonts) {
    let mut left = TEXT_X;
    for reaction in &message.reactions {
        let is_mine = reaction.people.contains(&PersonId::LOCAL);
        let label = format!("{} {}", reaction.emoji, reaction.people.len());
        let (fill, ink) = if is_mine {
            (theme::accent_subtle(), theme::accent_text())
        } else {
            (theme::bg_hover(), theme::text_primary())
        };
        let galley = geo.galley(painter, &label, fonts.regular(CHIP_FONT), ink, geo.size.x);
        let width = galley.size().x / geo.scale + CHIP_PAD * 2.0;
        let corners = crate::canvas::paint::radius(REACTION_HEIGHT * 0.5 * geo.scale);
        geo.fill(painter, vec2(left, top), vec2(width, REACTION_HEIGHT), corners, fill);
        let line = Line { text: &label, font: fonts.regular(CHIP_FONT), color: ink };
        geo.line_mid(painter, line, vec2(left + CHIP_PAD, top + REACTION_HEIGHT * 0.5), width, Anchor::Start);
        left += width + REACTION_GAP;
    }
}

/// A grey disc with the author's initial.
// ponytail: one neutral colour for everyone; give people their own colour when the people list has one (DR10).
fn paint_avatar(painter: &Painter, geo: &Geo, fonts: &Fonts, name: &str, top: f32) {
    let center = vec2(PAD + AVATAR_SIZE * 0.5, top + NAME_ROW_HEIGHT * 0.5);
    let corner = crate::canvas::paint::radius(AVATAR_SIZE * 0.5 * geo.scale);
    geo.fill(painter, center - Vec2::splat(AVATAR_SIZE * 0.5), Vec2::splat(AVATAR_SIZE), corner, theme::bg_pressed());
    let initial: String = name.chars().next().map(|first| first.to_uppercase().collect()).unwrap_or_default();
    let galley = geo.galley(painter, &initial, fonts.strong(NAME_FONT - 1.0), theme::text_secondary(), AVATAR_SIZE);
    let width = galley.size().x / geo.scale;
    let line = Line { text: &initial, font: fonts.strong(NAME_FONT - 1.0), color: theme::text_secondary() };
    geo.line_mid(painter, line, vec2(center.x - width * 0.5, center.y), AVATAR_SIZE, Anchor::Start);
}

/// "Reply…" in a field-coloured box (`CommentThread` reply), where a double-click starts typing.
fn paint_reply_row(painter: &Painter, geo: &Geo, top: f32, fonts: &Fonts) {
    let field_min = vec2(PAD, top + REPLY_FIELD_INSET);
    let field = vec2(geo.size.x - PAD * 2.0, REPLY_ROW_HEIGHT - REPLY_FIELD_INSET * 2.0);
    let corners = crate::canvas::paint::radius(f32::from(theme::RADIUS_MD) * geo.scale);
    geo.fill(painter, field_min, field, corners, theme::bg_input());
    let line = Line { text: "Reply…", font: fonts.regular(REPLY_FONT), color: theme::text_secondary() };
    let text_x = PAD + REPLY_TEXT_INSET;
    geo.line_mid(
        painter,
        line,
        vec2(text_x, top + REPLY_ROW_HEIGHT * 0.5),
        field.x - REPLY_TEXT_INSET * 2.0,
        Anchor::Start,
    );
}

/// "You via kiro" style names, for the inspector (no people list there).
fn inspector_name(author: &Author) -> String {
    match author {
        Author::User => "You".to_owned(),
        Author::Agent { client } => format!("You via {client}"),
        // ponytail: no people list here; a live room's names come with the collaboration UI (collab-server.md).
        Author::Member { person } => format!("Person {person}"),
        Author::MemberAgent { client, person } => format!("Person {person} via {client}"),
    }
}

/// "just now", "5 min ago", "3 h ago", "2 d ago", then the day (UTC) in the user's date `format`, without its
/// year when it is this year's.
fn when_label(at_ms: u64, now_ms: u64, format: DateFormat) -> String {
    let age = now_ms.saturating_sub(at_ms);
    match age {
        age if age < MINUTE_MS => "just now".to_owned(),
        age if age < HOUR_MS => format!("{} min ago", age / MINUTE_MS),
        age if age < DAY_MS => format!("{} h ago", age / HOUR_MS),
        age if age < RELATIVE_FOR_MS => format!("{} d ago", age / DAY_MS),
        _ => crate::clock::short_date_label(&utc_date(at_ms), &utc_date(now_ms), format),
    }
}

/// `YYYY-MM-DD` (UTC) of a time in ms since the Unix epoch (Howard Hinnant's days-to-civil algorithm).
fn utc_date(at_ms: u64) -> String {
    let days = i64::try_from(at_ms / DAY_MS).unwrap_or(0) + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_messages_say_how_long_ago_and_older_ones_their_date() {
        let now = 1_795_000_000_000;
        assert_eq!(when_label(now - 5_000, now, DateFormat::Iso), "just now");
        assert_eq!(when_label(now - 5 * MINUTE_MS, now, DateFormat::Iso), "5 min ago");
        assert_eq!(when_label(now - 3 * HOUR_MS, now, DateFormat::Iso), "3 h ago");
        assert_eq!(when_label(now - 2 * DAY_MS, now, DateFormat::Iso), "2 d ago");
        assert_eq!(when_label(now + 1_000, now, DateFormat::Iso), "just now", "a clock a little ahead is not the future");
    }

    #[test]
    fn older_messages_write_their_day_in_the_date_format_without_this_years_year() {
        // 2026-11-22 and, 40 days later, 2027-01-01 (UTC).
        let posted = 1_795_305_600_000;
        let same_year_now = posted + 30 * DAY_MS;
        let next_year_now = posted + 40 * DAY_MS;
        assert_eq!(when_label(posted, same_year_now, DateFormat::DayMonthYear), "22 Nov");
        assert_eq!(when_label(posted, next_year_now, DateFormat::DayMonthYear), "22 Nov 2026");
        assert_eq!(when_label(posted, next_year_now, DateFormat::MonthDayYearNumeric), "11/22/2026");
    }

    #[test]
    fn dates_are_civil_utc_days() {
        assert_eq!(utc_date(0), "1970-01-01");
        assert_eq!(utc_date(951_782_400_000), "2000-02-29");
        assert_eq!(utc_date(1_795_305_600_000), "2026-11-22");
    }

    #[test]
    fn ending_an_edit_posts_a_reply_or_deletes_an_emptied_message() {
        let target = Target { board: 1, item: 2 };
        let mut commands = Vec::new();
        finish(EditTarget::Reply, target, "  ", &mut commands);
        assert!(commands.is_empty(), "an empty reply posts nothing");
        finish(EditTarget::Reply, target, "Darker", &mut commands);
        finish(EditTarget::Message(CommentId(3)), target, "", &mut commands);
        finish(EditTarget::Message(CommentId(4)), target, "kept", &mut commands);
        assert!(matches!(&commands[0], Command::Comment(CommentCommand::Add(add)) if add.text == "Darker"));
        assert!(matches!(&commands[1], Command::Comment(CommentCommand::Delete(delete)) if delete.comment.0 == 3));
        assert_eq!(commands.len(), 2);
    }

    #[test]
    fn the_item_menu_offers_a_place_only_where_it_was_opened_on_the_item() {
        let dir = std::env::temp_dir().join(format!("fc-comment-menu-spot-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        let create = fc_core::command::ProjectCreate { name: "Test".into() };
        let board = app.dispatch(Command::ProjectCreate(create)).unwrap().boards[0];
        app.open_board(board);
        let (pos, size) = (Some(v2(0.0, 0.0)), Some(v2(200.0, 100.0)));
        let kind = ItemKind::Rect { radius: 0.0 };
        let item = fc_core::command::ItemCreate { board, kind, pos, size, name: None, wall: None, index: None };
        let rect = app.dispatch(Command::ItemCreate(item)).unwrap().items[0];
        app.canvas.menu_world = v2(-100.0, 0.0);
        assert_eq!(menu_spot(&app, rect), Some(Spot { x: 0.0, y: 0.5 }), "the middle of the left edge");
        app.canvas.menu_world = v2(300.0, 0.0);
        assert_eq!(menu_spot(&app, rect), None, "a menu opened beside the item points at no place of it");
        assert_eq!(menu_spot(&app, 9_999), None, "an item that is gone has none");
    }

    #[test]
    fn a_quote_is_shown_without_its_marks_and_never_longer_than_a_line_can_use() {
        assert_eq!(quote_preview("**too dark** for the *cover*"), "too dark for the cover");
        let hostile = "word ".repeat(1_000_000);
        let shown = quote_preview(&hostile).chars().count();
        assert!(shown <= QUOTE_PREVIEW_CHARS, "a hand-edited file can't make a huge label: {shown} characters");
    }

    #[test]
    fn card_heights_snap_to_the_grid_and_never_go_below_the_minimum() {
        assert_eq!(snapped_height(10.0), MIN_HEIGHT);
        assert_eq!(snapped_height(101.2), 104.0);
    }
}
