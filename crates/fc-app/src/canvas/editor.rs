//! Inline text editing on a card. A card with rich text (`Card::rich_text`: notes, headings) is edited with the
//! rich-text editor (`richtext::editor::RichEditor`) where its text is, with the text toolbar above the card
//! (`format_bar.rs`) and the `@` `/` `:` popup. Other fields say where they are ([`EditorSpec`], from
//! `Card::editor`) and get a frameless `TextEdit` there.
//!
//! The editor works on `CanvasState::edit_buf`. Changes reach the model as `ItemUpdate` commands: per keystroke
//! for content, and on commit for board names (Escape drops a board rename).
//!
//! A part inside a card (`Field::Part`: a task, a ticket, a cell) is edited by its card instead
//! (`Card::edit_part`), with its own widget and commands; this module gives it the place, the buffer and the
//! focus, and ends editing when the widget loses focus.

use super::cards::PartEdit;
use super::format_bar::{self, BarFrame};
use super::paint::Geo;
use super::rich_card::RichContext;
use super::{Field, Part, cards, emit};
use crate::app::FrankApp;
use crate::canvas::paint::Fonts;
use crate::i18n::{tr, trf};
use crate::richtext::editor::RichEditor;
use crate::richtext::layout::LayoutParams;
use crate::richtext::popup::{CompletionSource, LinkChoice};
use crate::theme::{color, vec};
use eframe::egui::{self, Rect, UiBuilder, Vec2, vec2};
use fc_core::kinds::comment::quotable_text;
use fc_core::richtext::complete::{board_link_source, item_link_source};
use fc_core::{BoardId, BoardKind, Command, Document, Id, ItemKind, Workspace, command};

/// Most items the "Link to an item" list reads from a board.
const MAX_LINKABLE_ITEMS: usize = 500;
/// Longest item label in the "Link to an item" list (characters).
const MAX_ITEM_LABEL_CHARS: usize = 48;

/// The item field the inline editor writes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditTarget {
    #[expect(dead_code, reason = "for cards with a plain text field; notes and headings edit rich text instead")]
    Text,
    Title,
    Body,
    /// A board card's name: the board is renamed when editing ends (not per keystroke).
    BoardName,
}

/// Where and how a card's field is edited inline. `min` and `size` are world units from the card's top-left
/// corner; the editor scales them with the zoom.
#[derive(Clone, Debug)]
pub struct EditorSpec {
    /// The field's current text.
    pub text: String,
    pub target: EditTarget,
    pub min: Vec2,
    pub size: Vec2,
    /// World units.
    pub font_size: f32,
    pub is_multiline: bool,
    /// Uses the medium/semibold face, as titles do.
    pub is_strong: bool,
}

pub fn show(app: &mut FrankApp, ui: &mut egui::Ui, rect: Rect) {
    let Some((id, field)) = app.canvas.editing else {
        app.canvas.edit_loaded = None;
        return;
    };
    let cam = app.canvas.cam;
    if let Field::Part(part) = field {
        show_part(app, ui, rect, id, part);
        return;
    }
    if show_rich(app, ui, rect, id, field) {
        return;
    }
    let Some(item) = app.doc.item(id) else {
        stop_editing(app);
        return;
    };
    let transform = app.doc.transform_at(item, app.time);
    let Some(spec) = cards::card(&item.kind).editor(item, field, transform.size) else {
        stop_editing(app);
        return;
    };
    let scale = cam.zoom * transform.scale;
    let top_left = cam.to_screen(rect, transform.pos) - vec(transform.size) * scale * 0.5;
    let area = Rect::from_min_size(top_left + spec.min * scale, spec.size * scale);
    // The card's text colour as it paints in the active theme, readable on what the editor sits on.
    let background = super::rich_card::background_of(item.style.fill);
    let text_color = color(super::paint::ink(item.style.text_color, background), 1.0);
    let fonts = Fonts::new(ui.painter());
    let current = spec.text;
    let target = spec.target;
    if app.canvas.edit_loaded != Some((id, field)) {
        app.canvas.edit_buf = current.clone();
        app.canvas.edit_loaded = Some((id, field));
        app.canvas.edit_cancel = false;
    }

    let mut buf = std::mem::take(&mut app.canvas.edit_buf);
    let edit = if spec.is_multiline {
        egui::TextEdit::multiline(&mut buf)
    } else {
        egui::TextEdit::singleline(&mut buf)
    };
    let font_size = spec.font_size * scale;
    let font = if spec.is_strong { fonts.strong(font_size) } else { fonts.regular(font_size) };
    let edit = edit
        .id_salt(("inline_edit", id))
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::ZERO)
        .font(font)
        .text_color(text_color)
        .desired_width(area.width());
    let response = ui.put(area, edit);
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.canvas.edit_cancel = true;
    }
    if response.changed() && buf != current {
        send_edit(app, id, target, &buf);
    }
    app.canvas.edit_buf = buf;

    if app.canvas.focus_edit {
        response.request_focus();
        app.canvas.focus_edit = false;
    } else if !response.has_focus() {
        let is_cancelled = app.canvas.edit_cancel;
        let name = std::mem::take(&mut app.canvas.edit_buf);
        stop_editing(app);
        // Board names live in the workspace: rename the board on commit (Enter / click away), not on Escape.
        // The command trims the name and falls back to "Untitled".
        if target == EditTarget::BoardName && !is_cancelled && name.trim() != current {
            let cmd = command::ItemUpdate { board: app.current, item: id, name: Some(name), ..Default::default() };
            emit(app, Command::ItemUpdate(cmd));
        }
    }
}

/// The egui id of the rich-text editor for `item`.
pub fn editor_id(item: Id) -> egui::Id {
    egui::Id::unique(("fc-inline-rich-text", item))
}

/// Puts the caret of `item`'s rich-text editor at char `index`, before editing starts (typing on a selected card).
pub fn place_caret(ctx: &egui::Context, item: Id, index: usize) {
    crate::richtext::editor::place_caret(ctx, editor_id(item), index);
}

/// One frame of the rich-text editor on a card's `Card::rich_text`. Returns false when the field has no rich text.
/// Every change is stored with the card's own update command, per keystroke.
fn show_rich(app: &mut FrankApp, ui: &mut egui::Ui, rect: Rect, id: Id, field: Field) -> bool {
    let ctx = ui.ctx().clone();
    let Some(item) = app.doc.item(id) else { return false };
    let transform = app.doc.transform_at(item, app.time);
    let context = RichContext::for_board(&ctx, &app.ws, app.current);
    let Some(text) = cards::card(&item.kind).rich_text(item, field, transform.size, &context) else { return false };
    let geo = Geo::new(&app.canvas.cam, rect, &transform);
    let params = LayoutParams { width: text.width + text.editor_slack, scale: geo.scale, look: text.look.clone() };
    let text_min = geo.at(text.min);
    let current = text.source.to_owned();
    let update = text.update;
    let hint = text.hint;
    let is_document = text.is_document;
    let is_note = matches!(item.kind, ItemKind::Note { .. });
    if app.canvas.edit_loaded != Some((id, field)) {
        app.canvas.edit_buf = current.clone();
        app.canvas.edit_loaded = Some((id, field));
        app.canvas.edit_cancel = false;
    }
    let mut buf = std::mem::take(&mut app.canvas.edit_buf);
    let editor = editor_id(id);
    let bar_frame = BarFrame {
        editor_id: editor,
        card: geo.full(),
        project: app.ws.project_info(app.current),
        board: app.current,
        // Settings › Canvas › Helpers › Suggest a page for long notes: off, the bar never counts the words.
        note_words: (is_note && crate::prefs::helpers().suggests_page_for_long_notes)
            .then(|| buf.split_whitespace().count()),
        can_comment: field == Field::Main && quotable_text(&item.kind).is_some(),
    };
    // A text layer still being created in Design has no bar: the compact text bar comes once it exists and is
    // selected (Figma), and the full one would only cover the page.
    let is_creating_text = app.design_ui.new_text == Some(id);
    let bar = if is_creating_text { format_bar::hidden(editor) } else { format_bar::show(&ctx, &bar_frame, &mut buf) };
    let choices = ProjectChoices { ws: &app.ws, doc: &app.doc, board: app.current };
    let area = Rect::from_min_size(text_min, vec2(params.width * params.scale, geo.full().height().max(1.0)));
    let output = ui
        .scope_builder(UiBuilder::new().max_rect(area), |ui| {
            RichEditor::new(editor, &mut buf, params)
                .hint(hint)
                .completions(&choices)
                .document(is_document)
                .keeps_focus_over(bar.layer)
                .show(ui)
        })
        .inner;
    if buf != current {
        emit(app, update(app.current, id, buf.clone()));
    }
    app.canvas.edit_buf = buf;
    let is_typing_in_bar = bar.is_typing_in_bar;
    for cmd in bar.commands {
        emit(app, cmd);
    }
    if bar.wants_page {
        // After the text update above, so the page gets the latest text.
        stop_editing(app);
        super::arrange_menu::convert_note_to_page(app, id);
        return true;
    }
    if let Some(quote) = bar.comment_quote {
        // After the text update above, so the words are in the text the thread is checked against.
        stop_editing(app);
        cards::comment_on_words(app, id, quote);
        return true;
    }
    if app.canvas.focus_edit {
        output.response.request_focus();
        app.canvas.focus_edit = false;
    } else if !output.response.has_focus() && !is_typing_in_bar {
        // The link popover's address field has the keyboard while the link is edited: that is still editing.
        stop_editing(app);
    }
    true
}

/// The choices the `@`, `/` and link lists offer: the workspace's people and boards, the open board's items.
pub struct ProjectChoices<'a> {
    pub ws: &'a Workspace,
    /// The board whose items are offered (its newest document).
    pub doc: &'a Document,
    pub board: BoardId,
}

impl CompletionSource for ProjectChoices<'_> {
    fn people(&self) -> Vec<String> {
        self.ws.people.iter().map(|person| person.name.clone()).collect()
    }

    fn agents(&self) -> Vec<String> {
        fc_core::kinds::comment::inbox::agents_in_comments(self.ws, Some(self.doc))
    }

    fn boards(&self) -> Vec<LinkChoice> {
        self.ws
            .boards
            .values()
            .map(|board| LinkChoice {
                label: board.name.clone(),
                detail: tr(if board.kind == BoardKind::Folder { "Folder" } else { "Board" }).to_owned(),
                source: board_link_source(&board.name, board.id),
            })
            .collect()
    }

    fn items(&self) -> Vec<LinkChoice> {
        self.doc
            .items
            .iter()
            .take(MAX_LINKABLE_ITEMS)
            .map(|item| {
                let label = item_label(item);
                LinkChoice {
                    source: item_link_source(&label, self.board, item.id),
                    label,
                    detail: tr(item.kind.label()).to_owned(),
                }
            })
            .collect()
    }

    fn videos(&self) -> Vec<LinkChoice> {
        video_choices(self.doc, self.board)
    }

    fn images(&self) -> Vec<LinkChoice> {
        image_choices(self.doc)
    }

    fn words<'a>(&self, text: &'a str) -> &'a str {
        tr(text)
    }
}

/// The video cards of the page's board, for the `/Video` list (DR5.3.3). Only this board's: a card on another
/// board is reached by dragging the video onto this one first.
// ponytail: videos of other boards need their own documents read; the project gallery (DR5.5) would list them all.
fn video_choices(doc: &Document, board: BoardId) -> Vec<LinkChoice> {
    let videos = doc.items.iter().filter(|item| {
        matches!(item.kind, ItemKind::Media { media: fc_core::MediaKind::Video, .. }) && !item.is_hidden
    });
    videos
        .take(MAX_LINKABLE_ITEMS)
        .map(|item| {
            let caption = if item.caption.trim().is_empty() { item.name.trim() } else { item.caption.trim() };
            let source = fc_core::richtext::VideoSource::Item { board, item: item.id };
            let label = if caption.is_empty() { trf("Video {}", &[&item.id]) } else { caption.to_owned() };
            LinkChoice {
                source: fc_core::richtext::lines::video_markdown(caption, &source),
                label,
                detail: tr("Video").to_owned(),
            }
        })
        .collect()
}

/// The picture cards (images and GIFs) of the page's board, for the `/Image` list (DR6.6). The block names the
/// card's file, not the card, so it keeps showing if the card is deleted.
// ponytail: only this board's pictures, like the video list; the project gallery (DR5.5) would list them all.
fn image_choices(doc: &Document) -> Vec<LinkChoice> {
    let pictures = doc.items.iter().filter_map(|item| match &item.kind {
        ItemKind::Media { asset, media: fc_core::MediaKind::Image | fc_core::MediaKind::Gif } if !item.is_hidden => {
            Some((item, asset))
        }
        _ => None,
    });
    pictures
        .take(MAX_LINKABLE_ITEMS)
        .map(|(item, asset)| {
            let caption = if item.caption.trim().is_empty() { item.name.trim() } else { item.caption.trim() };
            let source = fc_core::richtext::VideoSource::Asset { asset: asset.clone() };
            let label = if caption.is_empty() { trf("Image {}", &[&item.id]) } else { caption.to_owned() };
            LinkChoice {
                source: fc_core::richtext::lines::video_markdown(caption, &source),
                label,
                detail: tr("Image").to_owned(),
            }
        })
        .collect()
}

/// What an item is called in the link list: its name, else the first line of its text, else its kind.
fn item_label(item: &fc_core::Item) -> String {
    if !item.name.trim().is_empty() {
        return item.name.clone();
    }
    let text = match &item.kind {
        ItemKind::Note { text } | ItemKind::Text { text, .. } => fc_core::richtext::plain_text(text),
        _ => String::new(),
    };
    let first_line = text.lines().find(|line| !line.trim().is_empty()).unwrap_or("").trim();
    if first_line.is_empty() {
        return item.kind.label().to_owned();
    }
    first_line.chars().take(MAX_ITEM_LABEL_CHARS).collect()
}

/// One frame of a card editing its own part. The card's commands are dispatched after it returns.
fn show_part(app: &mut FrankApp, ui: &mut egui::Ui, rect: Rect, id: Id, part: Part) {
    let Some(item) = app.doc.item(id) else {
        stop_editing(app);
        return;
    };
    let cam = app.canvas.cam;
    let transform = app.doc.transform_at(item, app.time);
    let scale = cam.zoom * transform.scale;
    let card = Rect::from_center_size(cam.to_screen(rect, transform.pos), vec(transform.size) * scale);
    let field = Field::Part(part);
    let mut commands = Vec::new();
    let mut next_part = None;
    let edit = PartEdit {
        item,
        board: app.current,
        part,
        card,
        scale,
        buffer: &mut app.canvas.edit_buf,
        is_loaded: app.canvas.edit_loaded == Some((id, field)),
        commands: &mut commands,
        ws: &app.ws,
        next_part: &mut next_part,
        doc: &app.doc,
    };
    let response = cards::card(&item.kind).edit_part(ui, edit);
    app.canvas.edit_loaded = Some((id, field));
    for cmd in commands {
        emit(app, cmd);
    }
    if let Some(next) = next_part {
        app.canvas.start_editing(id, Field::Part(next));
        return;
    }
    let Some(response) = response else {
        stop_editing(app);
        return;
    };
    if app.canvas.focus_edit {
        response.request_focus();
        app.canvas.focus_edit = false;
    } else if !response.has_focus() {
        stop_editing(app);
    }
}

/// Writes one keystroke's text to the model. Board names wait for the commit instead.
fn send_edit(app: &mut FrankApp, id: Id, target: EditTarget, text: &str) {
    let mut cmd = command::ItemUpdate { board: app.current, item: id, ..Default::default() };
    match target {
        EditTarget::Text => cmd.text = Some(text.to_owned()),
        EditTarget::Title => cmd.title = Some(text.to_owned()),
        EditTarget::Body => cmd.body = Some(text.to_owned()),
        EditTarget::BoardName => return,
    }
    emit(app, Command::ItemUpdate(cmd));
}

pub fn stop_editing(app: &mut FrankApp) {
    app.canvas.editing = None;
    app.canvas.edit_loaded = None;
    app.canvas.edit_cancel = false;
}
