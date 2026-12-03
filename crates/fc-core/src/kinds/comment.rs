//! Comment card: a comment thread that lives as its own card (DR5.18), free on the board or anchored to an item
//! (DR10.5.1, DR16.5.12).
//!
//! A message's author and date always come from the command's stamp, so an agent can't post as
//! the user. Only a message's author can edit or delete it.
//!
//! A message can carry images ([`Comment::attachments`], asset ids) and emoji reactions ([`Comment::reactions`], one
//! person can react with several emoji). [`inbox`] is the comment list: filters, what is unread for the local person,
//! the link to a thread and the agents that took part.
//!
//! An anchored thread sits next to its item: its top-left corner [`ANCHOR_GAP`] right of the item's top-right
//! corner. `command::apply` calls [`follow_anchors`] after every command on a board, so the thread follows the item
//! when it moves or resizes; detach it ([`CommentAnchor`] with no target) to place it freely. When the item goes
//! to the trash the thread stays where it was, and follows again if the item is restored.

use super::{error, kind_command, kind_mut, wrong_kind};
use crate::author::{Author, Stamp};
use crate::command::{CommandError, Outcome};
use crate::ids::{CommentId, PersonId, next_part_id};
use crate::math::{V2, v2};
use crate::model::{Document, Id, ItemKind};
use crate::model::Reaction;
use crate::project_info::Person;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub mod inbox;
pub use inbox::{ThreadFilter, ThreadQuery, ThreadSummary, list_threads};

/// Images one message can carry. Four fit under a message in a 280-unit card as a row of thumbnails.
pub const MAX_ATTACHMENTS: usize = 4;
/// Different emoji one message can hold, so a message can't grow without end.
pub const MAX_REACTION_EMOJI: usize = 12;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CommentThread {
    /// Oldest first.
    #[serde(default)]
    pub messages: Vec<Comment>,
    #[serde(default)]
    pub is_resolved: bool,
    /// The item this thread is about, on the same board; `None` for a free comment card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<Id>,
}

/// Space between an anchored thread and its item (world units).
pub const ANCHOR_GAP: f32 = 16.0;
/// Size of a new thread (world units); its height then follows the messages.
pub const NEW_THREAD_SIZE: V2 = V2 { x: 280.0, y: 120.0 };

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
    /// Images on the message, as asset ids (`assets/`), at most [`MAX_ATTACHMENTS`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<String>,
    /// Emoji reactions on this message, in the order each emoji was first used. Set with `comment_react`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reactions: Vec<Reaction>,
}

impl CommentThread {
    /// Numbers the messages and signs them with `stamp`.
    pub(super) fn prepare_new(&mut self, stamp: &Stamp) {
        for (index, message) in self.messages.iter_mut().enumerate() {
            message.id = CommentId(u64::try_from(index).unwrap_or(u64::MAX - 1) + 1);
            message.posted = stamp.clone();
            message.edited_at_ms = None;
            message.reactions.clear();
            message.attachments.truncate(MAX_ATTACHMENTS);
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
        Start(CommentStart),
        Anchor(CommentAnchor),
        React(CommentReact),
        Attach(CommentAttach),
    }
);

/// Comments on an item: a new thread anchored to `item`, next to it, with `text` as its first message (select an
/// item, then "Comment" in its menu). An agent's review comment is signed as the agent's. Returns the thread's card
/// in `items` and the message in `parts`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CommentStart {
    pub board: BoardId,
    /// The item commented on. Not a comment card.
    pub item: Id,
    /// The first message, rich text as Markdown; `@name` mentions a person. Empty starts an empty thread.
    #[serde(default)]
    pub text: String,
}

/// Anchors a comment card to an item, so it sits next to it and follows it, or detaches it (`target` left out).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CommentAnchor {
    pub board: BoardId,
    /// The comment card.
    pub item: Id,
    /// The item to anchor to, on the same board; leave out to detach.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<Id>,
}

/// Posts a message in a comment thread (typing a reply). Returns its id in `parts`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CommentAdd {
    pub board: BoardId,
    pub item: Id,
    pub text: String,
    /// Images to show under the message: asset ids of pictures already in the project (an image card's `asset`;
    /// `media_import` adds files). At most four. A message may be only images, with empty `text`.
    #[serde(default)]
    pub attachments: Vec<String>,
}

/// Puts an emoji reaction on a message, or takes it off (the smiley under a message). Each person's reactions are
/// kept apart, so the same call twice changes nothing the second time.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CommentReact {
    pub board: BoardId,
    /// The comment card.
    pub item: Id,
    pub comment: CommentId,
    /// One emoji, such as "👍".
    pub emoji: String,
    /// `true` puts the reaction on, `false` takes this person's off.
    #[serde(default = "default_is_on")]
    pub is_on: bool,
    /// Who reacts. Default: the local user (`PersonId` 0, "Me"), for an agent too, as with `reaction_set`.
    #[serde(default)]
    pub person: Option<PersonId>,
}

fn default_is_on() -> bool {
    true
}

/// Adds images to one of your own messages, or takes some off (the attach button under a message). Asset ids as in
/// `comment_add`; the message keeps at most four.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CommentAttach {
    pub board: BoardId,
    /// The comment card.
    pub item: Id,
    pub comment: CommentId,
    /// Asset ids to add after the ones the message has.
    #[serde(default)]
    pub add: Vec<String>,
    /// Asset ids to take off.
    #[serde(default)]
    pub remove: Vec<String>,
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
    match cmd {
        CommentCommand::Start(start) => return start_thread(doc, start, stamp),
        CommentCommand::Anchor(anchor) => return set_anchor(doc, anchor),
        _ => {}
    }
    let item = cmd.item();
    let thread = match kind_mut(doc, item)? {
        ItemKind::Comment(thread) => thread,
        other => return Err(wrong_kind(item, "comment card", other)),
    };
    match cmd {
        CommentCommand::Add(add) => {
            if add.text.trim().is_empty() && add.attachments.is_empty() {
                return error("a comment needs text or an image");
            }
            check_attachments(&add.attachments)?;
            let id = CommentId(next_part_id(thread.messages.iter().map(|m| m.id.0)));
            let message = Comment {
                id,
                text: add.text.clone(),
                posted: stamp.clone(),
                attachments: dedup(&add.attachments),
                ..Default::default()
            };
            thread.messages.push(message);
            return Ok(Outcome { parts: vec![id.0], ..Default::default() });
        }
        CommentCommand::React(react) => {
            let index = thread.index_of(react.comment)?;
            react_on(&mut thread.messages[index], react)?;
        }
        CommentCommand::Attach(attach) => {
            let index = thread.own_message(attach.comment, stamp)?;
            attach_to(&mut thread.messages[index], attach)?;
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
        CommentCommand::Start(_) | CommentCommand::Anchor(_) => {}
    }
    Ok(Outcome::default())
}

/// Checks that every attachment names a file in the assets folder and that there are few enough.
fn check_attachments(assets: &[String]) -> Result<(), CommandError> {
    if dedup(assets).len() > MAX_ATTACHMENTS {
        return error(format!("a message holds at most {MAX_ATTACHMENTS} images"));
    }
    assets.iter().try_for_each(|asset| super::image::check_asset_id(asset))
}

/// `assets` without repeats, in order.
fn dedup(assets: &[String]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::with_capacity(assets.len());
    for asset in assets {
        if !kept.contains(asset) {
            kept.push(asset.clone());
        }
    }
    kept
}

fn attach_to(message: &mut Comment, attach: &CommentAttach) -> Result<(), CommandError> {
    attach.add.iter().chain(&attach.remove).try_for_each(|asset| super::image::check_asset_id(asset))?;
    let mut attachments = message.attachments.clone();
    attachments.retain(|asset| !attach.remove.contains(asset));
    attachments.extend(attach.add.iter().cloned());
    let attachments = dedup(&attachments);
    check_attachments(&attachments)?;
    if attachments.is_empty() && message.text.trim().is_empty() {
        return error("that would leave the message empty; delete it instead");
    }
    message.attachments = attachments;
    Ok(())
}

fn react_on(message: &mut Comment, react: &CommentReact) -> Result<(), CommandError> {
    let person = react.person.unwrap_or(PersonId::LOCAL);
    let emoji = crate::reactions::checked_emoji(&react.emoji)?;
    let known = message.reactions.iter().position(|reaction| reaction.emoji == emoji);
    match (known, react.is_on) {
        (Some(index), true) => {
            let people = &mut message.reactions[index].people;
            if !people.contains(&person) {
                people.push(person);
            }
        }
        (Some(index), false) => {
            message.reactions[index].people.retain(|someone| *someone != person);
            if message.reactions[index].people.is_empty() {
                message.reactions.remove(index);
            }
        }
        (None, true) => {
            if message.reactions.len() >= MAX_REACTION_EMOJI {
                return error(format!("a message holds at most {MAX_REACTION_EMOJI} different emoji"));
            }
            message.reactions.push(Reaction { emoji, people: vec![person] });
        }
        (None, false) => {}
    }
    Ok(())
}

/// Checks that `target` can carry a thread: it exists and isn't a comment card.
fn check_anchor_target(doc: &Document, target: Id) -> Result<(), CommandError> {
    match doc.item(target).map(|item| &item.kind) {
        None => error(format!("item {target} does not exist on this board")),
        Some(ItemKind::Comment(_)) => error("a comment can't be anchored to another comment; reply in its thread"),
        Some(_) => Ok(()),
    }
}

fn start_thread(doc: &mut Document, start: &CommentStart, stamp: &Stamp) -> Result<Outcome, CommandError> {
    check_anchor_target(doc, start.item)?;
    let mut thread = CommentThread { anchor: Some(start.item), ..Default::default() };
    let mut parts = Vec::new();
    if !start.text.trim().is_empty() {
        let id = CommentId(1);
        thread.messages.push(Comment { id, text: start.text.clone(), posted: stamp.clone(), ..Default::default() });
        parts.push(id.0);
    }
    let card = doc.add_item(ItemKind::Comment(thread), V2::ZERO, NEW_THREAD_SIZE);
    follow_anchors(doc);
    Ok(Outcome { items: vec![card], parts, ..Default::default() })
}

fn set_anchor(doc: &mut Document, anchor: &CommentAnchor) -> Result<Outcome, CommandError> {
    if let Some(target) = anchor.target {
        if target == anchor.item {
            return error("a comment can't be anchored to itself");
        }
        check_anchor_target(doc, target)?;
    }
    match kind_mut(doc, anchor.item)? {
        ItemKind::Comment(thread) => thread.anchor = anchor.target,
        other => return Err(wrong_kind(anchor.item, "comment card", other)),
    }
    follow_anchors(doc);
    Ok(Outcome::default())
}

/// Where an anchored thread of `size` sits next to an item with these bounds: right of it, tops aligned.
fn anchored_center(target_min: V2, target_max: V2, size: V2) -> V2 {
    v2(target_max.x + ANCHOR_GAP + size.x * 0.5, target_min.y + size.y * 0.5)
}

/// Moves every anchored thread next to its item. Threads whose item is gone stay where they are. An anchor on a
/// thread (or on itself), which only a hand-edited file holds, is ignored: two threads would chase each other.
pub(crate) fn follow_anchors(doc: &mut Document) {
    let anchored: Vec<(Id, Id)> = doc
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Comment(CommentThread { anchor: Some(target), .. }) => Some((item.id, *target)),
            _ => None,
        })
        .collect();
    for (card, target) in anchored {
        let is_comment = |item: &crate::model::Item| matches!(item.kind, ItemKind::Comment(_));
        let Some(bounds) = doc.item(target).filter(|item| !is_comment(item)).map(|item| item.transform.aabb()) else {
            continue;
        };
        let Some(item) = doc.item_mut(card) else { continue };
        let size = item.transform.size * item.transform.scale;
        let center = anchored_center(bounds.min, bounds.max, size);
        if item.transform.pos != center {
            item.transform.pos = center;
        }
    }
}

/// The anchored threads of `target`, in board order.
pub fn threads_on(doc: &Document, target: Id) -> impl Iterator<Item = (Id, &CommentThread)> {
    doc.items.iter().filter_map(move |item| match &item.kind {
        ItemKind::Comment(thread) if thread.anchor == Some(target) => Some((item.id, thread)),
        _ => None,
    })
}

/// How many unresolved threads are anchored to each item that exists on the board (DR10.5.5). Items without any
/// are left out. Threads whose item is gone (in the trash) count for nothing until it comes back.
pub fn open_counts(doc: &Document) -> BTreeMap<Id, usize> {
    let mut counts: BTreeMap<Id, usize> = BTreeMap::new();
    for item in &doc.items {
        let ItemKind::Comment(thread) = &item.kind else { continue };
        if let Some(target) = thread.anchor.filter(|_| !thread.is_resolved) {
            *counts.entry(target).or_default() += 1;
        }
    }
    counts.retain(|target, _| doc.item(*target).is_some());
    counts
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
        let add = CommentCommand::Add(CommentAdd { board: 1, item, text: "Darker?".into(), ..Default::default() });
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
            anchor: None,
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
        let empty = CommentCommand::Add(CommentAdd { board: 1, item, text: "  \n".into(), ..Default::default() });
        assert!(apply(&mut doc, &empty, &user).is_err());
        let add = CommentCommand::Add(CommentAdd { board: 1, item, text: "Darker?".into(), ..Default::default() });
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
    fn a_thread_started_on_an_item_is_anchored_signed_and_follows_the_item() {
        let mut doc = Document::default();
        let image = doc.add_item(ItemKind::Note { text: "Bat".into() }, v2(100.0, 100.0), v2(200.0, 100.0));
        let agent = Stamp::new(Author::Agent { client: "kiro".into() }, 5);
        let start = CommentCommand::Start(CommentStart { board: 1, item: image, text: "Too dark?".into() });
        let outcome = apply(&mut doc, &start, &agent).unwrap();
        let card = outcome.items[0];
        let item = doc.item(card).unwrap();
        let ItemKind::Comment(thread) = &item.kind else { panic!() };
        assert_eq!(thread.anchor, Some(image));
        assert_eq!(thread.messages[0].posted, agent, "marked as the agent's");
        let left_top = item.transform.pos - item.transform.size * 0.5;
        assert_eq!(left_top, v2(200.0 + ANCHOR_GAP, 50.0), "next to the item's top-right corner");
        assert_eq!(threads_on(&doc, image).count(), 1);

        doc.item_mut(image).unwrap().transform.pos = v2(500.0, 100.0);
        follow_anchors(&mut doc);
        assert_eq!(doc.item(card).unwrap().transform.pos.x, 600.0 + ANCHOR_GAP + NEW_THREAD_SIZE.x * 0.5);

        let detach = CommentCommand::Anchor(CommentAnchor { board: 1, item: card, target: None });
        apply(&mut doc, &detach, &agent).unwrap();
        doc.item_mut(image).unwrap().transform.pos = v2(0.0, 0.0);
        follow_anchors(&mut doc);
        assert_eq!(doc.item(card).unwrap().transform.pos.x, 600.0 + ANCHOR_GAP + NEW_THREAD_SIZE.x * 0.5);
    }

    #[test]
    fn an_anchor_on_a_thread_or_on_itself_from_a_hand_edited_file_does_not_move_anything() {
        let mut doc = Document::default();
        let first = doc.add_item(ItemKind::Comment(CommentThread::default()), v2(0.0, 0.0), NEW_THREAD_SIZE);
        let second = doc.add_item(ItemKind::Comment(CommentThread::default()), v2(500.0, 0.0), NEW_THREAD_SIZE);
        let chase = |anchor: Id| CommentThread { anchor: Some(anchor), ..Default::default() };
        doc.item_mut(first).unwrap().kind = ItemKind::Comment(chase(second));
        doc.item_mut(second).unwrap().kind = ItemKind::Comment(chase(first));
        let before = (doc.item(first).unwrap().transform.pos, doc.item(second).unwrap().transform.pos);
        follow_anchors(&mut doc);
        follow_anchors(&mut doc);
        assert_eq!((doc.item(first).unwrap().transform.pos, doc.item(second).unwrap().transform.pos), before);
        doc.item_mut(first).unwrap().kind = ItemKind::Comment(chase(first));
        follow_anchors(&mut doc);
        assert_eq!(doc.item(first).unwrap().transform.pos, before.0, "a thread anchored to itself stays");
    }

    #[test]
    fn threads_anchor_only_to_other_items_that_are_not_comments() {
        let mut doc = Document::default();
        let note = doc.add_item(ItemKind::Note { text: "Bat".into() }, V2::ZERO, v2(100.0, 100.0));
        let user = Stamp::new(Author::User, 1);
        let start = CommentCommand::Start(CommentStart { board: 1, item: note, text: String::new() });
        let card = apply(&mut doc, &start, &user).unwrap().items[0];
        let ItemKind::Comment(thread) = &doc.item(card).unwrap().kind else { panic!() };
        assert!(thread.messages.is_empty(), "an empty start is an empty thread");
        let on_comment = CommentCommand::Start(CommentStart { board: 1, item: card, text: "x".into() });
        assert!(apply(&mut doc, &on_comment, &user).is_err());
        let on_itself = CommentCommand::Anchor(CommentAnchor { board: 1, item: card, target: Some(card) });
        assert!(apply(&mut doc, &on_itself, &user).is_err());
        let on_missing = CommentCommand::Anchor(CommentAnchor { board: 1, item: card, target: Some(999) });
        assert!(apply(&mut doc, &on_missing, &user).is_err());
        let not_a_comment = CommentCommand::Anchor(CommentAnchor { board: 1, item: note, target: Some(card) });
        assert!(apply(&mut doc, &not_a_comment, &user).is_err());
    }

    #[test]
    fn open_counts_skip_resolved_threads_and_items_in_the_trash() {
        let mut doc = Document::default();
        let note = doc.add_item(ItemKind::Note { text: "Bat".into() }, V2::ZERO, v2(100.0, 100.0));
        let other = doc.add_item(ItemKind::Note { text: "Cat".into() }, v2(500.0, 0.0), v2(100.0, 100.0));
        let user = Stamp::new(Author::User, 1);
        let start = |item: Id| CommentCommand::Start(CommentStart { board: 1, item, text: "Hm".into() });
        let first = apply(&mut doc, &start(note), &user).unwrap().items[0];
        apply(&mut doc, &start(note), &user).unwrap();
        apply(&mut doc, &start(other), &user).unwrap();
        assert_eq!(open_counts(&doc), BTreeMap::from([(note, 2), (other, 1)]));
        let resolve = CommentCommand::Resolve(CommentResolve { board: 1, item: first, is_resolved: true });
        apply(&mut doc, &resolve, &user).unwrap();
        assert_eq!(open_counts(&doc).get(&note), Some(&1), "a resolved thread no longer counts");
        doc.remove(&[other]);
        assert_eq!(open_counts(&doc).get(&other), None, "an item that is gone has no count");
    }

    #[test]
    fn listing_threads_filters_by_item_and_state_and_names_who_started_and_who_is_mentioned() {
        let mut doc = Document::default();
        let note = doc.add_item(ItemKind::Note { text: "Bat".into() }, V2::ZERO, v2(100.0, 100.0));
        let agent = Stamp::new(Author::Agent { client: "kiro".into() }, 7);
        let text = "**Too dark** for the cover, @Me?".to_owned();
        let start = CommentCommand::Start(CommentStart { board: 1, item: note, text });
        let thread = apply(&mut doc, &start, &agent).unwrap().items[0];
        let free = ItemKind::Comment(CommentThread::default());
        doc.add_item(free, v2(900.0, 0.0), NEW_THREAD_SIZE);
        let all = list_threads(&doc, 1, &ThreadQuery::default(), &[]);
        assert_eq!(all.len(), 2);
        let query = ThreadQuery { anchor: Some(note), filter: ThreadFilter::Open };
        let on_note = list_threads(&doc, 1, &query, &[]);
        assert_eq!(on_note.len(), 1);
        assert_eq!(on_note[0].thread, thread);
        assert_eq!(on_note[0].started.as_ref(), Some(&agent), "marked as the agent's");
        assert_eq!(on_note[0].first_message, "Too dark for the cover, @Me?");
        assert_eq!(on_note[0].mentions, vec!["Me".to_owned()]);
    }

    #[test]
    fn a_created_thread_is_signed_by_its_creator() {
        let mut thread = CommentThread {
            messages: vec![Comment { text: "hi".into(), posted: Stamp::new(Author::User, 1), ..Default::default() }],
            is_resolved: false,
            anchor: None,
        };
        let agent = Stamp::new(Author::Agent { client: "kiro".into() }, 5);
        thread.prepare_new(&agent);
        assert_eq!((thread.messages[0].id, &thread.messages[0].posted), (CommentId(1), &agent));
    }
}
