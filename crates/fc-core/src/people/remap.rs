//! Bringing the people of a project archive into a workspace (`project_import`).
//!
//! An archive carries the people list of the workspace it was exported from, and its boards name those people by
//! id (the id belongs to that list, so it means nothing here). [`PersonResolver`] finds each person the boards
//! name in the importing workspace, or adds them, and [`remap_document`] rewrites every place a board stores a
//! person to the id the resolver gave. The places are the ones `remove.rs` lists, plus the authors in stamps:
//!
//! | Where | What is stored |
//! |:--|:--|
//! | to-do task, kanban ticket, ticket card | `assignees` |
//! | table person column | a cell with comma-separated ids |
//! | an item's, a comment's reactions | `Reaction::people` |
//! | an item's `created` and `edited`, a message's `posted` | `Author::Member` and `Author::MemberAgent` |
//!
//! A mention in text is the name as typed and has no id to rewrite. A person the archive names by an id its own
//! people list doesn't have can't be told apart from anyone, so an assignee, a reaction or a table person is
//! dropped, and an author becomes the local `User` (or `Agent`, keeping the client name).

use crate::author::{Author, Stamp};
use crate::ids::PersonId;
use crate::kinds::table::{ColumnKind, cell};
use crate::model::{Document, Item, ItemKind, Reaction};
use crate::project_info::Person;
use crate::workspace::Workspace;
use std::collections::HashMap;

/// Finds or adds, in a workspace, the people an archive's boards name. Each archive person is resolved once, the
/// first time a board names them, so a person nobody names does not come in.
pub(crate) struct PersonResolver<'a> {
    /// The workspace the project comes into; people the resolver adds go to its list.
    ws: &'a mut Workspace,
    /// The people list stored in the archive.
    archive_people: &'a [Person],
    /// The answer for every archive id seen so far (`None`: the archive doesn't know the id).
    resolved: HashMap<PersonId, Option<PersonId>>,
    /// The people added to `ws`, in the order they were added.
    added: Vec<PersonId>,
}

impl<'a> PersonResolver<'a> {
    pub(crate) fn new(ws: &'a mut Workspace, archive_people: &'a [Person]) -> Self {
        PersonResolver { ws, archive_people, resolved: HashMap::new(), added: Vec::new() }
    }

    /// The people added to the workspace so far.
    pub(crate) fn into_added(self) -> Vec<PersonId> {
        self.added
    }

    /// The workspace's id for the archive's `person`, or `None` when the archive has no such person.
    ///
    /// The local person is the local person, whatever the archive called them. Anyone else is the workspace person
    /// with the same id and name; else the one with the same name (a project imported twice, or a backup restored
    /// into a workspace where the person was added again, gets the same person, not a copy); else a new person.
    pub(crate) fn resolve(&mut self, person: PersonId) -> Option<PersonId> {
        if let Some(known) = self.resolved.get(&person) {
            return *known;
        }
        let found = self.find_or_add(person);
        self.resolved.insert(person, found);
        found
    }

    fn find_or_add(&mut self, person: PersonId) -> Option<PersonId> {
        if person == PersonId::LOCAL {
            return Some(PersonId::LOCAL);
        }
        let name = self.archive_people.iter().find(|candidate| candidate.id == person)?.name.clone();
        let same_id_and_name = self.ws.people.iter().find(|known| known.id == person && known.name == name);
        let same_name = || self.ws.people.iter().find(|known| names_match(&known.name, &name));
        if let Some(known) = same_id_and_name.or_else(same_name) {
            return Some(known.id);
        }
        let id = PersonId(self.ws.alloc_id());
        self.ws.people.push(Person { id, name });
        self.added.push(id);
        Some(id)
    }
}

/// Whether two names are the same person's: the same words, ignoring case and the space around them.
fn names_match(known: &str, name: &str) -> bool {
    known.trim().to_lowercase() == name.trim().to_lowercase()
}

/// Rewrites every person a board names, on the canvas and in the Unsorted tray, to the workspace's id for them.
pub(crate) fn remap_document(doc: &mut Document, people: &mut PersonResolver) {
    for item in doc.items.iter_mut().chain(doc.tray.items.iter_mut()) {
        remap_item(item, people);
    }
}

fn remap_item(item: &mut Item, people: &mut PersonResolver) {
    remap_stamp(item.created.as_mut(), people);
    remap_stamp(item.edited.as_mut(), people);
    remap_reactions(&mut item.reactions, people);
    match &mut item.kind {
        ItemKind::Todo(list) => list.tasks.iter_mut().for_each(|task| remap_list(&mut task.assignees, people)),
        ItemKind::Kanban(kanban) => {
            kanban.tickets.iter_mut().for_each(|ticket| remap_list(&mut ticket.assignees, people));
        }
        ItemKind::Ticket(ticket) => remap_list(&mut ticket.assignees, people),
        ItemKind::Table(table) => remap_table(table, people),
        ItemKind::Comment(thread) => {
            for message in &mut thread.messages {
                remap_stamp(Some(&mut message.posted), people);
                remap_reactions(&mut message.reactions, people);
            }
        }
        // No person is named by id in these.
        ItemKind::Note { .. }
        | ItemKind::Scene { .. }
        | ItemKind::Text { .. }
        | ItemKind::Rect { .. }
        | ItemKind::Ellipse
        | ItemKind::Path { .. }
        | ItemKind::Media { .. }
        | ItemKind::Wall { .. }
        | ItemKind::BoardRef { .. }
        | ItemKind::BoardShortcut { .. }
        | ItemKind::Page(_)
        | ItemKind::Bookmark(_)
        | ItemKind::Map(_)
        | ItemKind::File(_)
        | ItemKind::ImageStack(_)
        | ItemKind::Swatch(_)
        | ItemKind::Font(_)
        | ItemKind::Drawing(_)
        | ItemKind::Audio(_)
        | ItemKind::GuideStep(_)
        | ItemKind::Frame(_)
        | ItemKind::FreeWall(_)
        | ItemKind::Zone(_)
        | ItemKind::Polygon(_)
        | ItemKind::Group(_)
        | ItemKind::Icon(_)
        | ItemKind::FramePreview(_) => {}
    }
}

/// Maps the ids, drops the ones the archive doesn't know, and keeps each person once, in the original order.
fn remap_list(list: &mut Vec<PersonId>, people: &mut PersonResolver) {
    let mut mapped: Vec<PersonId> = Vec::with_capacity(list.len());
    for old in list.iter() {
        let Some(new) = people.resolve(*old) else { continue };
        if !mapped.contains(&new) {
            mapped.push(new);
        }
    }
    *list = mapped;
}

/// A reaction nobody is left on is dropped.
fn remap_reactions(reactions: &mut Vec<Reaction>, people: &mut PersonResolver) {
    reactions.iter_mut().for_each(|reaction| remap_list(&mut reaction.people, people));
    reactions.retain(|reaction| !reaction.people.is_empty());
}

/// An author that is a member of a room is rewritten to the workspace's person; one the archive doesn't know is the
/// local user (or the local user's agent, with its client name), as if the change had been made here.
fn remap_stamp(stamp: Option<&mut Stamp>, people: &mut PersonResolver) {
    let Some(stamp) = stamp else { return };
    stamp.by = match std::mem::take(&mut stamp.by) {
        Author::Member { person } => match people.resolve(person) {
            Some(new) => Author::Member { person: new },
            None => Author::User,
        },
        Author::MemberAgent { client, person } => match people.resolve(person) {
            Some(new) => Author::MemberAgent { client, person: new },
            None => Author::Agent { client },
        },
        local @ (Author::User | Author::Agent { .. }) => local,
    };
}

/// Rewrites the ids in the cells of every person column. A cell that isn't a list of ids is left as typed.
fn remap_table(table: &mut crate::kinds::Table, people: &mut PersonResolver) {
    let person_columns: Vec<_> =
        table.columns.iter().filter(|column| column.kind == ColumnKind::Person).map(|column| column.id).collect();
    for row in &mut table.rows {
        for column in &person_columns {
            let Some(stored) = row.cells.get_mut(column) else { continue };
            let Some(mut ids) = cell::people(stored) else { continue };
            remap_list(&mut ids, people);
            let words: Vec<String> = ids.iter().map(|id| id.0.to_string()).collect();
            *stored = words.join(",");
        }
    }
}

#[cfg(test)]
mod tests;
