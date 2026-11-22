//! Comment card: a comment thread that lives as its own card (DR5.18). The thread type is the one
//! anchored comments will use (DR10.5).
//!
//! A message's author and date always come from the command's stamp, so an agent can't post as
//! the user. Only a message's author can edit or delete it.

use super::{error, kind_command, kind_mut, wrong_kind};
use crate::author::{Author, Stamp};
use crate::command::{CommandError, Outcome};
use crate::ids::{CommentId, PersonId, next_part_id};
use crate::project_info::Person;
use crate::model::{Document, Id, ItemKind};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CommentThread {
    /// Oldest first.
    #[serde(default)]
    pub messages: Vec<Comment>,
    #[serde(default)]
    pub is_resolved: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Comment {
    /// Given by the thread; leave out when creating.
    #[serde(default)]
    pub id: CommentId,
    /// Rich text as Markdown.
    pub text: String,
    /// Who wrote it and when. Set by the app; ignored when creating.
    #[serde(default)]
    pub posted: Stamp,
    /// When it was last edited (ms since the Unix epoch).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited_at_ms: Option<u64>,
}

impl CommentThread {
    /// Numbers the messages and signs them with `stamp`.
    pub(super) fn prepare_new(&mut self, stamp: &Stamp) {
        for (index, message) in self.messages.iter_mut().enumerate() {
            message.id = CommentId(u64::try_from(index).unwrap_or(u64::MAX - 1) + 1);
            message.posted = stamp.clone();
            message.edited_at_ms = None;
        }
    }

    fn index_of(&self, comment: CommentId) -> Result<usize, CommandError> {
        match self.messages.iter().position(|message| message.id == comment) {
            Some(index) => Ok(index),
            None => error(format!("comment {comment} does not exist in this thread")),
        }
    }

    /// The message, if `stamp`'s author wrote it.
    fn own_message(&mut self, comment: CommentId, stamp: &Stamp) -> Result<usize, CommandError> {
        let index = self.index_of(comment)?;
        if self.messages[index].posted.by != stamp.by {
            return error(format!("comment {comment} was written by someone else; only its author can change it"));
        }
        Ok(index)
    }
}

/// The name shown for a message's author: the local person's name from the people list, and
/// "<name> via <client>" for an agent working for them (an agent acts for the person using the app).
pub fn author_name(author: &Author, people: &[Person]) -> String {
    let local = people.iter().find(|person| person.id == PersonId::LOCAL).map_or("Me", |person| person.name.as_str());
    match author {
        Author::User => local.to_owned(),
        Author::Agent { client } => format!("{local} via {client}"),
    }
}

kind_command!(
    /// Edits a comment card's thread.
    CommentCommand {
        Add(CommentAdd),
        Edit(CommentEdit),
        Delete(CommentDelete),
        Resolve(CommentResolve),
    }
);

/// Posts a message in a comment thread (typing a reply). Returns its id in `parts`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CommentAdd {
    pub board: BoardId,
    pub item: Id,
    pub text: String,
}

/// Edits one of your own messages.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CommentEdit {
    pub board: BoardId,
    pub item: Id,
    pub comment: CommentId,
    pub text: String,
}

/// Deletes one of your own messages.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CommentDelete {
    pub board: BoardId,
    pub item: Id,
    pub comment: CommentId,
}

/// Marks a thread resolved or open again.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CommentResolve {
    pub board: BoardId,
    pub item: Id,
    pub is_resolved: bool,
}

pub(crate) fn apply(doc: &mut Document, cmd: &CommentCommand, stamp: &Stamp) -> Result<Outcome, CommandError> {
    let item = cmd.item();
    let thread = match kind_mut(doc, item)? {
        ItemKind::Comment(thread) => thread,
        other => return Err(wrong_kind(item, "comment card", other)),
    };
    match cmd {
        CommentCommand::Add(add) => {
            if add.text.trim().is_empty() {
                return error("a comment needs text");
            }
            let id = CommentId(next_part_id(thread.messages.iter().map(|m| m.id.0)));
            thread.messages.push(Comment { id, text: add.text.clone(), posted: stamp.clone(), edited_at_ms: None });
            return Ok(Outcome { parts: vec![id.0], ..Default::default() });
        }
        CommentCommand::Edit(edit) => {
            let index = thread.own_message(edit.comment, stamp)?;
            let message = &mut thread.messages[index];
            message.text = edit.text.clone();
            message.edited_at_ms = Some(stamp.at_ms);
        }
        CommentCommand::Delete(delete) => {
            let index = thread.own_message(delete.comment, stamp)?;
            thread.messages.remove(index);
        }
        CommentCommand::Resolve(resolve) => thread.is_resolved = resolve.is_resolved,
    }
    Ok(Outcome::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::Author;
    use crate::math::{V2, v2};

    #[test]
    fn messages_are_signed_by_the_command_and_only_their_author_edits_them() {
        let mut doc = Document::default();
        let item = doc.add_item(ItemKind::Comment(CommentThread::default()), V2::ZERO, v2(240.0, 120.0));
        let user = Stamp::new(Author::User, 10);
        let agent = Stamp::new(Author::Agent { client: "kiro".into() }, 20);
        let add = CommentCommand::Add(CommentAdd { board: 1, item, text: "Darker?".into() });
        let comment = CommentId(apply(&mut doc, &add, &user).unwrap().parts[0]);
        let edit = CommentCommand::Edit(CommentEdit { board: 1, item, comment, text: "Lighter".into() });
        assert!(apply(&mut doc, &edit, &agent).is_err());
        apply(&mut doc, &edit, &Stamp::new(Author::User, 30)).unwrap();
        let ItemKind::Comment(thread) = &doc.item(item).unwrap().kind else { panic!() };
        assert_eq!(thread.messages[0].posted, user);
        assert_eq!((thread.messages[0].text.as_str(), thread.messages[0].edited_at_ms), ("Lighter", Some(30)));
    }

    #[test]
    fn a_thread_is_resolved_and_reopened_and_keeps_its_messages() {
        let mut doc = Document::default();
        let thread = CommentThread {
            messages: vec![Comment { text: "Darker?".into(), ..Default::default() }],
            is_resolved: false,
        };
        let item = doc.add_item(ItemKind::Comment(thread), V2::ZERO, v2(240.0, 120.0));
        let user = Stamp::new(Author::User, 10);
        for is_resolved in [true, false] {
            let resolve = CommentCommand::Resolve(CommentResolve { board: 1, item, is_resolved });
            apply(&mut doc, &resolve, &user).unwrap();
            let ItemKind::Comment(thread) = &doc.item(item).unwrap().kind else { panic!() };
            assert_eq!((thread.is_resolved, thread.messages.len()), (is_resolved, 1));
        }
    }

    #[test]
    fn only_a_message_s_author_deletes_it_and_empty_replies_are_refused() {
        let mut doc = Document::default();
        let item = doc.add_item(ItemKind::Comment(CommentThread::default()), V2::ZERO, v2(240.0, 120.0));
        let user = Stamp::new(Author::User, 10);
        let agent = Stamp::new(Author::Agent { client: "kiro".into() }, 20);
        let empty = CommentCommand::Add(CommentAdd { board: 1, item, text: "  \n".into() });
        assert!(apply(&mut doc, &empty, &user).is_err());
        let add = CommentCommand::Add(CommentAdd { board: 1, item, text: "Darker?".into() });
        let comment = CommentId(apply(&mut doc, &add, &agent).unwrap().parts[0]);
        let delete = CommentCommand::Delete(CommentDelete { board: 1, item, comment });
        assert!(apply(&mut doc, &delete, &user).is_err());
        apply(&mut doc, &delete, &agent).unwrap();
        let ItemKind::Comment(thread) = &doc.item(item).unwrap().kind else { panic!() };
        assert!(thread.messages.is_empty());
    }

    #[test]
    fn authors_are_named_from_the_people_list() {
        let people = vec![Person { id: PersonId::LOCAL, name: "Isaac".into() }];
        assert_eq!(author_name(&Author::User, &people), "Isaac");
        assert_eq!(author_name(&Author::Agent { client: "kiro".into() }, &people), "Isaac via kiro");
        assert_eq!(author_name(&Author::User, &[]), "Me");
    }

    #[test]
    fn a_created_thread_is_signed_by_its_creator() {
        let mut thread = CommentThread {
            messages: vec![Comment { text: "hi".into(), posted: Stamp::new(Author::User, 1), ..Default::default() }],
            is_resolved: false,
        };
        let agent = Stamp::new(Author::Agent { client: "kiro".into() }, 5);
        thread.prepare_new(&agent);
        assert_eq!((thread.messages[0].id, &thread.messages[0].posted), (CommentId(1), &agent));
    }
}
