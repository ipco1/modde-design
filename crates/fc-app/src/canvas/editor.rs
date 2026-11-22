//! Inline text editing on a card. The card says where its field is ([`EditorSpec`], from `Card::editor`); this
//! module puts a frameless `TextEdit` there.
//!
//! The editor works on `CanvasState::edit_buf`. Changes reach the model as `ItemUpdate` commands: per keystroke
//! for content, and on commit for board names (Escape drops a board rename).
//!
//! A part inside a card (`Field::Part`: a task, a ticket, a cell) is edited by its card instead
//! (`Card::edit_part`), with its own widget and commands; this module gives it the place, the buffer and the
//! focus, and ends editing when the widget loses focus.

use super::cards::PartEdit;
use super::{Field, Part, cards, emit};
use crate::app::FrankApp;
use crate::canvas::paint::Fonts;
use crate::theme::{color, vec};
use eframe::egui::{self, Rect, Vec2};
use fc_core::{Command, Id, command};

/// The item field the inline editor writes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditTarget {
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
    let Some(item) = app.doc.item(id) else {
        stop_editing(app);
        return;
    };
    if let Field::Part(part) = field {
        show_part(app, ui, rect, id, part);
        return;
    }
    let transform = app.doc.transform_at(item, app.time);
    let Some(spec) = cards::card(&item.kind).editor(item, field, transform.size) else {
        stop_editing(app);
        return;
    };
    let scale = cam.zoom * transform.scale;
    let top_left = cam.to_screen(rect, transform.pos) - vec(transform.size) * scale * 0.5;
    let area = Rect::from_min_size(top_left + spec.min * scale, spec.size * scale);
    let text_color = color(item.style.text_color, 1.0);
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
        next_part: &mut next_part,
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
