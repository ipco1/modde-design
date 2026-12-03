//! The words of each item that search covers (DR12.1): note and page text, titles, captions, task and ticket
//! text, table cells, comments, link previews, place names, file names, label names and descriptions (DR12.3).
//!
//! [`raw_fields`] lists them as stored, borrowed from the item and the workspace, so the index can hash them and
//! reparse only items that changed. Rich text is turned into plain words later, by the index.

use super::describe::Description;
use crate::ids::{ColorId, FontId, LabelId};
use crate::kinds::table::ColumnKind;
use crate::kinds::{Kanban, Ticket};
use crate::model::{Item, ItemKind};
use crate::workspace::Workspace;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Which part of an item a match is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    /// A board's or project's name, or a named item (an imported file's name).
    Name,
    /// A title: a page's, a to-do list's, a table's, a kanban's, a wall's, a scene's, a link preview's.
    Title,
    /// The main text: a note, a heading, a page, a scene's body, a link preview's description, an address.
    Text,
    /// The text under an item.
    Caption,
    /// What an image shows, written for search (`item_describe`).
    Description,
    /// A tag of the description.
    Tag,
    /// A project label on the item or on one of its tickets.
    Label,
    /// A web address.
    Link,
    /// A to-do task.
    Task,
    /// A table cell.
    Cell,
    /// A table or kanban column name.
    Column,
    /// A kanban ticket's title or description.
    Ticket,
    /// A message of a comment card.
    Comment,
    /// A page's side notes.
    Notes,
}

/// How a raw text is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Format {
    Plain,
    /// Markdown of the rich text dialect (`crate::richtext`).
    Rich,
}

/// One text of an item, as stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct RawField<'a> {
    pub kind: FieldKind,
    pub text: &'a str,
    pub format: Format,
}

/// Names that items point at by id: labels, project colours and fonts, for the whole workspace (ids are
/// workspace-unique). Built once per index refresh.
#[derive(Default)]
pub(crate) struct Names<'a> {
    labels: HashMap<LabelId, &'a str>,
    colors: HashMap<ColorId, &'a str>,
    fonts: HashMap<FontId, &'a str>,
}

impl<'a> Names<'a> {
    pub fn of(ws: &'a Workspace) -> Names<'a> {
        let mut names = Names::default();
        for info in ws.boards.values().filter_map(|board| board.project.as_ref()) {
            names.labels.extend(info.labels.iter().map(|label| (label.id, label.name.as_str())));
            names.colors.extend(info.colors.iter().map(|color| (color.id, color.name.as_str())));
            names.fonts.extend(info.fonts.iter().map(|font| (font.id, font.family.as_str())));
        }
        names
    }

    fn label(&self, label: LabelId) -> Option<&'a str> {
        self.labels.get(&label).copied()
    }
}

/// Every searchable text of `item`, in the order a reader meets them, pushed onto `out`. Empty texts are skipped.
pub(crate) fn raw_fields<'a>(item: &'a Item, names: &Names<'a>, out: &mut Vec<RawField<'a>>) {
    let mut push = |kind: FieldKind, text: &'a str, format: Format| {
        if !text.trim().is_empty() {
            out.push(RawField { kind, text, format });
        }
    };
    if has_own_name(item) {
        push(FieldKind::Name, &item.name, Format::Plain);
    }
    kind_fields(&item.kind, names, &mut push);
    push(FieldKind::Caption, &item.caption, Format::Plain);
    if let Some(Description { text, tags }) = &item.description {
        push(FieldKind::Description, text, Format::Plain);
        for tag in tags {
            push(FieldKind::Tag, tag, Format::Plain);
        }
    }
    for label in item.labels.iter().filter_map(|label| names.label(*label)) {
        push(FieldKind::Label, label, Format::Plain);
    }
}

/// Whether the item's name was given by someone (a file name, a rename), not the default "Note 3". A board card's
/// name is its board's, found as the board.
fn has_own_name(item: &Item) -> bool {
    if matches!(item.kind, ItemKind::BoardRef { .. } | ItemKind::BoardShortcut { .. }) {
        return false;
    }
    let default_prefix = format!("{} ", item.kind.label());
    match item.name.strip_prefix(&default_prefix) {
        Some(number) => !number.bytes().all(|byte| byte.is_ascii_digit()),
        None => true,
    }
}

fn kind_fields<'a>(kind: &'a ItemKind, names: &Names<'a>, push: &mut impl FnMut(FieldKind, &'a str, Format)) {
    use FieldKind as F;
    use Format::{Plain, Rich};
    match kind {
        ItemKind::Note { text } | ItemKind::Text { text, .. } => push(F::Text, text, Rich),
        ItemKind::Scene { title, body } => {
            push(F::Title, title, Plain);
            push(F::Text, body, Plain);
        }
        ItemKind::Wall { title } => push(F::Title, title, Plain),
        ItemKind::FreeWall(wall) => push(F::Title, &wall.title, Plain),
        ItemKind::Zone(zone) => push(F::Title, &zone.title, Plain),
        ItemKind::Page(page) => {
            push(F::Title, &page.title, Plain);
            push(F::Text, &page.content, Rich);
            push(F::Notes, &page.side_notes, Rich);
        }
        ItemKind::Bookmark(bookmark) => {
            push(F::Title, &bookmark.title, Plain);
            push(F::Text, &bookmark.description, Plain);
            push(F::Link, &bookmark.url, Plain);
        }
        ItemKind::Map(place) => {
            push(F::Title, &place.name, Plain);
            push(F::Text, &place.address, Plain);
        }
        ItemKind::File(file) => push(F::Name, &file.file_name, Plain),
        ItemKind::ImageStack(stack) => {
            for image in &stack.images {
                push(F::Name, &image.name, Plain);
                push(F::Caption, &image.caption, Plain);
            }
        }
        ItemKind::Swatch(swatch) => {
            if let Some(name) = names.colors.get(&swatch.color) {
                push(F::Name, name, Plain);
            }
        }
        ItemKind::Font(sample) => {
            if let Some(family) = names.fonts.get(&sample.font) {
                push(F::Name, family, Plain);
            }
            push(F::Text, &sample.sample, Plain);
        }
        ItemKind::Todo(list) => {
            push(F::Title, &list.title, Plain);
            for task in &list.tasks {
                push(F::Task, &task.text, Rich);
            }
        }
        ItemKind::Table(table) => {
            push(F::Title, &table.title, Plain);
            for column in &table.columns {
                push(F::Column, &column.name, Plain);
            }
            for row in &table.rows {
                for column in &table.columns {
                    let Some(cell) = row.cells.get(&column.id) else { continue };
                    if let Some(format) = cell_format(column.kind, cell) {
                        push(F::Cell, cell, format);
                    }
                }
            }
        }
        ItemKind::Kanban(kanban) => kanban_fields(kanban, names, push),
        ItemKind::Ticket(ticket) => ticket_fields(ticket, names, push),
        ItemKind::Comment(thread) => {
            for message in &thread.messages {
                push(F::Comment, &message.text, Rich);
            }
        }
        ItemKind::Audio(audio) => push(F::Title, &audio.title, Plain),
        ItemKind::Frame(_) | ItemKind::Polygon(_) | ItemKind::Group(_) | ItemKind::FramePreview(_) => {}
        ItemKind::Icon(icon) => push(F::Title, &icon.name, Plain),
        ItemKind::GuideStep(step) => {
            push(F::Title, &step.guide_name, Plain);
            push(F::Title, &step.front.title, Plain);
            push(F::Text, &step.front.subtitle, Plain);
            push(F::Text, &step.front.content, Rich);
            // The back's sections are rich text written by the guide's author.
            for text in [&step.back.why, &step.back.how, &step.back.questions, &step.back.weak_example,
                &step.back.strong_example, &step.back.exercise]
            {
                push(F::Notes, text, Rich);
            }
        }
        ItemKind::Rect { .. }
        | ItemKind::Ellipse
        | ItemKind::Path { .. }
        | ItemKind::Media { .. }
        | ItemKind::BoardRef { .. }
        | ItemKind::BoardShortcut { .. }
        | ItemKind::Drawing(_) => {}
    }
}

fn kanban_fields<'a>(kanban: &'a Kanban, names: &Names<'a>, push: &mut impl FnMut(FieldKind, &'a str, Format)) {
    push(FieldKind::Title, &kanban.title, Format::Plain);
    for column in &kanban.columns {
        push(FieldKind::Column, &column.name, Format::Plain);
    }
    for ticket in &kanban.tickets {
        ticket_fields(ticket, names, push);
    }
}

fn ticket_fields<'a>(ticket: &'a Ticket, names: &Names<'a>, push: &mut impl FnMut(FieldKind, &'a str, Format)) {
    push(FieldKind::Ticket, &ticket.title, Format::Plain);
    push(FieldKind::Ticket, &ticket.description, Format::Rich);
    for label in ticket.labels.iter().filter_map(|label| names.label(*label)) {
        push(FieldKind::Label, label, Format::Plain);
    }
}

/// How a table cell is searched: text cells as rich text, choices, links and numbers as written. Formulas, check
/// boxes, ratings, people and page cells hold no words a reader sees.
fn cell_format(column: ColumnKind, cell: &str) -> Option<Format> {
    if cell.starts_with('=') {
        return None;
    }
    match column {
        ColumnKind::Text => Some(Format::Rich),
        ColumnKind::Number
        | ColumnKind::Currency
        | ColumnKind::Percent
        | ColumnKind::DateTime
        | ColumnKind::Duration
        | ColumnKind::Status
        | ColumnKind::Tags
        | ColumnKind::Url
        | ColumnKind::Email
        | ColumnKind::Phone => Some(Format::Plain),
        ColumnKind::Checkbox | ColumnKind::Rating | ColumnKind::Person | ColumnKind::Document => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinds::{Comment, CommentThread, Task, TodoList};
    use crate::math::v2;
    use crate::model::Document;

    fn fields_of(item: &Item) -> Vec<(FieldKind, String)> {
        let names = Names::default();
        let mut out = Vec::new();
        raw_fields(item, &names, &mut out);
        out.into_iter().map(|field| (field.kind, field.text.to_owned())).collect()
    }

    #[test]
    fn a_default_name_is_not_searched_but_a_file_name_is() {
        let mut doc = Document::default();
        let note = doc.add_item(ItemKind::Note { text: "Moon".into() }, v2(0.0, 0.0), v2(10.0, 10.0));
        assert_eq!(fields_of(doc.item(note).unwrap()), vec![(FieldKind::Text, "Moon".to_owned())]);
        doc.item_mut(note).unwrap().name = "crypt.png".into();
        assert_eq!(fields_of(doc.item(note).unwrap())[0], (FieldKind::Name, "crypt.png".to_owned()));
    }

    #[test]
    fn tasks_comments_captions_and_descriptions_are_searched() {
        let mut doc = Document::default();
        let mut list = TodoList { title: "Shots".into(), ..Default::default() };
        list.tasks.push(Task { text: "Fog machine".into(), ..Default::default() });
        let todo = doc.add_item(ItemKind::Todo(list), v2(0.0, 0.0), v2(10.0, 10.0));
        let item = doc.item_mut(todo).unwrap();
        item.caption = "Day two".into();
        item.description = Some(Description { text: "A list".into(), tags: vec!["set".into()] });
        let kinds: Vec<FieldKind> = fields_of(doc.item(todo).unwrap()).into_iter().map(|(kind, _)| kind).collect();
        assert_eq!(
            kinds,
            vec![FieldKind::Title, FieldKind::Task, FieldKind::Caption, FieldKind::Description, FieldKind::Tag]
        );
        let message = Comment { text: "Too dark?".into(), ..Default::default() };
        let thread = CommentThread { messages: vec![message], is_resolved: false, anchor: None };
        let comment = doc.add_item(ItemKind::Comment(thread), v2(0.0, 0.0), v2(10.0, 10.0));
        assert_eq!(fields_of(doc.item(comment).unwrap()), vec![(FieldKind::Comment, "Too dark?".to_owned())]);
    }
}
