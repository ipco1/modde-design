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
//! corner. Several threads of one item stack down that side, oldest first, [`STACK_GAP`] apart, so each one can be
//! read. `command::apply` calls [`follow_anchors`] after every command on a board, so the threads follow the item
//! when it moves or resizes; detach one ([`CommentAnchor`] with no target) to place it freely. When the item goes
//! to the trash its threads stay where they were, and follow again if the item is restored.
//!
//! An anchored thread is about the whole item, about some of the words of a note or a text card
//! ([`TextQuote`], found again by its words, so editing the text needs no bookkeeping) or about a place on the
//! item ([`Spot`], a fraction of its size, so it follows the item). It is never about both.
//!
//! A thread made with the comment tool is a **pin thread** ([`Presentation::Pin`], module [`pin`]): drawn as a pin and
//! a popover, never as a card, at a free world point or at a spot of an item, optionally about a rectangle
//! ([`Area`]). Its place is its transform, and `follow_anchors` keeps it on its spot without stacking it beside the
//! item. [`CommentMove`] drags it, [`CommentDeleteThread`] deletes it, and deleting its first message does too.

pub mod pin;
mod quote;
mod spot;
mod time;

use super::{error, kind_mut, wrong_kind};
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
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub use pin::{Area, CommentMove, PIN_SIZE, PinTarget, Presentation, WORLD_LIMIT, container_at};
pub use quote::{MAX_QUOTE_CHARS, QuoteMark, TextQuote, open_quote_marks, quotable_text, quote_range};
pub use spot::{Spot, SpotMark, open_spots};
pub use time::{TimeAnchor, TimedThread, timed_threads};

pub mod inbox;
pub use inbox::{ThreadFilter, ThreadQuery, ThreadSort, ThreadSummary, list_threads};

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
    /// The words of the anchored item's text this thread is about (a note or a text card). `None`: the whole item or
    /// a place on it. Means nothing without `anchor`, and is never set together with `spot`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<TextQuote>,
    /// The place on the anchored item this thread points at. `None`: the whole item or some of its words. Means
    /// nothing without `anchor`, and is never set together with `quote`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spot: Option<Spot>,
    /// The moment of the anchored Design frame's composition this thread is about (MO24). `None`: not about a
    /// moment. Means nothing without `anchor`, and is never set together with `quote`; a `spot` is then the point
    /// of the frame in the viewer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<TimeAnchor>,
    /// How the thread is drawn: a card (default; every file from before pins) or a pin with a popover. A pin's
    /// transform is its place (see [`pin`]).
    #[serde(default, skip_serializing_if = "Presentation::is_card")]
    pub presentation: Presentation,
    /// The rectangle a pin thread is about: fractions of the anchored item when it has an `anchor`, world units
    /// when it hasn't. `None`: a point. Only a pin thread has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<Area>,
}

/// Space between an anchored thread and its item (world units).
pub const ANCHOR_GAP: f32 = 16.0;
/// Space between two threads stacked beside the same item (world units).
pub const STACK_GAP: f32 = 8.0;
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
    /// Numbers the messages and signs them with `stamp`, and checks the shape of what the thread is about. A thread
    /// made with `item_create` arrives here; `comment_start` is the way to make one that is checked against its item.
    pub(super) fn prepare_new(&mut self, stamp: &Stamp) -> Result<(), CommandError> {
        for (index, message) in self.messages.iter_mut().enumerate() {
            message.id = CommentId(u64::try_from(index).unwrap_or(u64::MAX - 1) + 1);
            message.posted = stamp.clone();
            message.edited_at_ms = None;
            message.reactions.clear();
            message.attachments.truncate(MAX_ATTACHMENTS);
        }
        self.check_focus_shape()
    }

    /// The item and the words this thread quotes, if it is anchored and quotes some.
    pub fn anchored_quote(&self) -> Option<(Id, &TextQuote)> {
        Some((self.anchor?, self.quote.as_ref()?))
    }

    /// The item and the place this thread points at, if it is anchored and points at one. A thread that also has a
    /// quote (a hand-edited file) is about the words.
    pub fn anchored_spot(&self) -> Option<(Id, Spot)> {
        if self.quote.is_some() {
            return None;
        }
        Some((self.anchor?, self.spot?))
    }

    /// Makes the thread what it should be after it is copied along with `new_ids` (an item's id and the id of its
    /// copy): it follows the copy of its item. Without its item it is a free comment, and the words or the place it
    /// was about go, since they were about that item.
    pub(crate) fn follow_copy(&mut self, new_ids: &HashMap<Id, Id>) {
        let old_anchor = self.anchor;
        self.anchor = self.anchor.and_then(|target| new_ids.get(&target).copied());
        if self.anchor.is_none() {
            self.quote = None;
            self.spot = None;
            // Fractions of an item that isn't there mean nothing; the pin stays a point where it is.
            self.area = None;
        }
        // The copy of a frame has copies of its compositions with their own ids (a default one is known by the
        // frame's id, so it follows the frame); a composition that isn't one of the copied ids is not the copy's.
        self.time = match (self.anchor, old_anchor, self.time) {
            (Some(_), Some(old), Some(time)) => {
                let composition = new_ids.get(&time.composition_id(old)).copied();
                composition.map(|composition| TimeAnchor { composition: Some(composition), ..time })
            }
            _ => None,
        };
    }

    /// Refuses a quote or a spot that can't be right whatever the item is: both at once, one with no item, blank or
    /// overlong words, a spot off the item.
    fn check_focus_shape(&self) -> Result<(), CommandError> {
        if self.quote.is_some() && self.spot.is_some() {
            return error("a thread is about some words or about a place, not both");
        }
        if self.anchor.is_none() && (self.quote.is_some() || self.spot.is_some() || self.time.is_some()) {
            return error("a quote, a spot or a time is about an item: set `anchor` to the item");
        }
        if self.quote.is_some() && self.time.is_some() {
            return error("a thread is about some words or about a moment, not both");
        }
        if let Some(time) = &self.time {
            time.check_shape()?;
        }
        if let Some(quote) = &self.quote {
            quote::check_words(&quote.text)?;
        }
        if let Some(spot) = self.spot {
            spot.check()?;
        }
        self.check_pin_shape()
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
    let person_name = |person: PersonId| {
        let found = people.iter().find(|candidate| candidate.id == person);
        found.map_or_else(|| format!("Person {person}"), |found| found.name.clone())
    };
    match author {
        Author::User => local.to_owned(),
        Author::Agent { client } => format!("{local} via {client}"),
        Author::Member { person } => person_name(*person),
        Author::MemberAgent { client, person } => format!("{} via {client}", person_name(*person)),
    }
}

/// Edits a comment card's thread.
///
/// Written by hand instead of with `kind_command!`: a pin thread can start on empty canvas, where there is no item
/// to name, so [`CommentCommand::item`] may answer `None`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum CommentCommand {
    Add(CommentAdd),
    Edit(CommentEdit),
    Delete(CommentDelete),
    Resolve(CommentResolve),
    Start(CommentStart),
    Anchor(CommentAnchor),
    React(CommentReact),
    Attach(CommentAttach),
    Move(CommentMove),
    DeleteThread(CommentDeleteThread),
}

impl CommentCommand {
    /// The board the edited item is on.
    pub fn board(&self) -> BoardId {
        match self {
            CommentCommand::Add(args) => args.board,
            CommentCommand::Edit(args) => args.board,
            CommentCommand::Delete(args) => args.board,
            CommentCommand::Resolve(args) => args.board,
            CommentCommand::Start(args) => args.board,
            CommentCommand::Anchor(args) => args.board,
            CommentCommand::React(args) => args.board,
            CommentCommand::Attach(args) => args.board,
            CommentCommand::Move(args) => args.board,
            CommentCommand::DeleteThread(args) => args.board,
        }
    }

    /// The edited item: the thread, or for `Start` the item it is about (`None` for a pin on empty canvas).
    pub fn item(&self) -> Option<Id> {
        match self {
            CommentCommand::Add(args) => Some(args.item),
            CommentCommand::Edit(args) => Some(args.item),
            CommentCommand::Delete(args) => Some(args.item),
            CommentCommand::Resolve(args) => Some(args.item),
            CommentCommand::Start(args) => args.item,
            CommentCommand::Anchor(args) => Some(args.item),
            CommentCommand::React(args) => Some(args.item),
            CommentCommand::Attach(args) => Some(args.item),
            CommentCommand::Move(args) => Some(args.item),
            CommentCommand::DeleteThread(args) => Some(args.item),
        }
    }
}

/// Comments on an item: a new thread anchored to `item`, next to it, with `text` as its first message (select an
/// item, then "Comment" in its menu). An agent's review comment is signed as the agent's. Returns the thread's card
/// in `items` and the message in `parts`.
///
/// The thread is about the whole item unless it carries a `quote` (some of a note's or a text card's words, as when
/// the user selects words while editing and clicks Comment) or a `spot` (a place on the item, as "Comment at this
/// point" in its menu). Both are checked first: a quote that isn't in the item's text, or a spot off the item, is
/// refused and nothing is created.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CommentStart {
    pub board: BoardId,
    /// The item commented on. Not a comment card. Leave out only for a free pin (`presentation` `pin` with `at` or
    /// `area`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<Id>,
    /// The first message, rich text as Markdown; `@name` mentions a person. Empty starts an empty thread.
    #[serde(default)]
    pub text: String,
    /// Some of the item's words the thread is about; the canvas marks them. Only a note or a text card has words to
    /// quote. Leave out for the whole item. Not together with `spot`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<TextQuote>,
    /// A place on the item the thread points at; the canvas draws a pin there. Leave out for the whole item. Not
    /// together with `quote`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spot: Option<Spot>,
    /// A moment of the item's composition the thread is about (right-click the time ruler, "Comment here"; the item
    /// is a Design frame that is a composition). Shown as a mark on the Motion ruler and a pin in the viewer while
    /// the playhead is on it; with `spot` the pin is at that point of the frame. Leave out for a plain comment. Not
    /// together with `quote`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<TimeAnchor>,
    /// `card` (default) or `pin`, what the comment tool makes: a pin and a popover, with no card beside the item. A
    /// pin on an item needs `spot` or `area`; a free pin needs `at` or `area`. A pin can't quote words.
    #[serde(default)]
    pub presentation: Presentation,
    /// World point of a free pin (no `item`). Not together with `area`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<V2>,
    /// A rectangle for a pin: world units without `item`, fractions of the item with it; the pin sits on its
    /// top-left corner. Instead of `at` or `spot`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<Area>,
}

/// Anchors a comment card to an item, so it sits next to it and follows it, or detaches it (`target` left out).
/// `quote` and `spot` say which part of the item the thread is about, as in `comment_start`; they replace what the
/// thread was about before, so leaving both out makes it about the whole item. A pin thread needs a `spot` with a
/// `target` and loses its area; move a pin with `comment_move`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CommentAnchor {
    pub board: BoardId,
    /// The comment card.
    pub item: Id,
    /// The item to anchor to, on the same board; leave out to detach.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<Id>,
    /// Some of the target's words the thread is about. Needs `target`; not together with `spot`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<TextQuote>,
    /// A place on the target the thread points at. Needs `target`; not together with `quote`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spot: Option<Spot>,
    /// A moment of the target's composition, as in `comment_start`: moves a timed thread in time (drag its mark on
    /// the ruler) or makes the thread timed. Needs `target`; not together with `quote`. Leaving it out makes the
    /// thread about no moment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<TimeAnchor>,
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

/// Deletes one of your own messages. Deleting the first message of a pin thread deletes the thread.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CommentDelete {
    pub board: BoardId,
    pub item: Id,
    pub comment: CommentId,
}

/// Deletes a whole thread with every message, from its menu's "Delete thread". Only the author of its first message
/// can (a thread without messages can be deleted by anyone). Undo brings it back.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CommentDeleteThread {
    pub board: BoardId,
    /// The comment card.
    pub item: Id,
}

/// Marks a thread resolved or open again.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CommentResolve {
    pub board: BoardId,
    pub item: Id,
    pub is_resolved: bool,
}

pub(crate) fn apply(doc: &mut Document, cmd: &CommentCommand, stamp: &Stamp) -> Result<Outcome, CommandError> {
    let item = match cmd {
        CommentCommand::Start(start) => return start_thread(doc, start, stamp),
        CommentCommand::Anchor(anchor) => return set_anchor(doc, anchor),
        CommentCommand::Move(command) => return pin::move_pin(doc, command),
        CommentCommand::DeleteThread(delete) => return delete_thread(doc, delete, stamp),
        CommentCommand::Add(args) => args.item,
        CommentCommand::Edit(args) => args.item,
        CommentCommand::Delete(args) => args.item,
        CommentCommand::Resolve(args) => args.item,
        CommentCommand::React(args) => args.item,
        CommentCommand::Attach(args) => args.item,
    };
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
            // The first message of a pin is the pin: without it the popover has no start, so the thread goes.
            if thread.is_pin() && index == 0 {
                doc.remove(&[item]);
            } else {
                thread.messages.remove(index);
            }
        }
        CommentCommand::Resolve(resolve) => thread.is_resolved = resolve.is_resolved,
        CommentCommand::Start(_)
        | CommentCommand::Anchor(_)
        | CommentCommand::Move(_)
        | CommentCommand::DeleteThread(_) => {}
    }
    Ok(Outcome::default())
}

/// `comment_delete_thread`: removes the thread's item. Only the author of its first message may.
///
/// The item is removed outright, not sent to the trash: a thread is a conversation, and undo (the journal) brings it
/// back whole.
// ponytail: K7 also lets the file's admins delete a thread. There are no roles on main (a project has one local
// person, `Author::User`), so today only the first author can; collab roles (`collab/v1`) add the admin check here.
fn delete_thread(doc: &mut Document, delete: &CommentDeleteThread, stamp: &Stamp) -> Result<Outcome, CommandError> {
    match doc.item(delete.item).map(|item| &item.kind) {
        Some(ItemKind::Comment(thread)) => {
            if let Some(first) = thread.messages.first()
                && first.posted.by != stamp.by
            {
                return error("only the author of the first message can delete the thread");
            }
        }
        Some(other) => return Err(wrong_kind(delete.item, "comment card", other)),
        None => return error(format!("item {} does not exist on this board", delete.item)),
    }
    doc.remove(&[delete.item]);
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

/// What part of an item a thread is about, once checked: the words, or the place, or neither (the whole item).
#[derive(Default)]
struct Focus {
    quote: Option<TextQuote>,
    spot: Option<Spot>,
    time: Option<TimeAnchor>,
}

/// The `quote`, `spot` and `time` a command asks for, checked against `target`: refused when words and a place are
/// both given, when the words aren't in the item's text, when the spot isn't on the item, or when the time isn't a
/// moment of one of its compositions (or comes with words).
fn checked_focus(
    doc: &Document,
    target: Id,
    quote: Option<&TextQuote>,
    spot: Option<Spot>,
    time: Option<&TimeAnchor>,
) -> Result<Focus, CommandError> {
    if time.is_some() && quote.is_some() {
        return error("a thread is about some words or about a moment, not both: send `quote` or `time`");
    }
    let time = time.map(|time| time::checked_time(doc, target, time)).transpose()?;
    match (quote, spot) {
        (Some(_), Some(_)) => error("a thread is about some words or about a place, not both: send `quote` or `spot`"),
        (Some(quote), None) => Ok(Focus { quote: Some(quote::checked_quote(doc, target, quote)?), ..Focus::default() }),
        (None, Some(spot)) => Ok(Focus { spot: Some(spot.check()?), time, ..Focus::default() }),
        (None, None) => Ok(Focus { time, ..Focus::default() }),
    }
}

fn start_thread(doc: &mut Document, start: &CommentStart, stamp: &Stamp) -> Result<Outcome, CommandError> {
    let thread = match start.presentation {
        Presentation::Card => card_thread(doc, start)?,
        Presentation::Pin => pin_thread(doc, start)?,
    };
    let (mut thread, place) = thread;
    let mut parts = Vec::new();
    if !start.text.trim().is_empty() {
        let id = CommentId(1);
        thread.messages.push(Comment { id, text: start.text.clone(), posted: stamp.clone(), ..Default::default() });
        parts.push(id.0);
    }
    // ponytail: the card's id comes from the document's counter, like every created item; with sync the issuer will
    // choose it and put it in the command (code-style 8.3).
    let size = if thread.is_pin() { PIN_SIZE } else { NEW_THREAD_SIZE };
    let card = doc.add_item(ItemKind::Comment(thread), place, size);
    follow_anchors(doc);
    Ok(Outcome { items: vec![card], parts, ..Default::default() })
}

/// The checked thread of a card start and where to put its item (`follow_anchors` then places it beside its item).
fn card_thread(doc: &Document, start: &CommentStart) -> Result<(CommentThread, V2), CommandError> {
    let Some(item) = start.item else { return error("a card thread is about an item: send `item`") };
    if start.at.is_some() || start.area.is_some() {
        return error("`at` and `area` are for a pin: send `presentation` `pin`");
    }
    check_anchor_target(doc, item)?;
    let focus = checked_focus(doc, item, start.quote.as_ref(), start.spot, start.time.as_ref())?;
    let thread = CommentThread {
        anchor: Some(item),
        quote: focus.quote,
        spot: focus.spot,
        time: focus.time,
        ..Default::default()
    };
    Ok((thread, V2::ZERO))
}

/// The checked thread of a pin start and the pin's world place: at `spot` of the item (or the corner of `area`
/// on it), or at the free `at` (or the corner of a world `area`).
fn pin_thread(doc: &Document, start: &CommentStart) -> Result<(CommentThread, V2), CommandError> {
    if start.quote.is_some() {
        return error("a pin points at a place, not at words: send `spot` or `area`");
    }
    let Some(item) = start.item else {
        if start.spot.is_some() || start.time.is_some() {
            return error("a spot or a moment is about an item: send `item`, or `at` for a free pin");
        }
        let area = start.area.map(|area| area.check(false)).transpose()?;
        let place = match (start.at, area) {
            (Some(_), Some(_)) => return error("send `at` or `area`, not both: the area's top-left corner is the place"),
            (Some(at), None) => pin::check_world_point(at)?,
            (None, Some(area)) => area.world_top_left(),
            (None, None) => return error("a free pin needs `at` (a world point) or `area`"),
        };
        return Ok((CommentThread { presentation: Presentation::Pin, area, ..Default::default() }, place));
    };
    if start.at.is_some() {
        return error("`at` is for a free pin; on an item send `spot` or `area`");
    }
    check_anchor_target(doc, item)?;
    let area = start.area.map(|area| area.check(true)).transpose()?;
    let spot = match (start.spot, area) {
        (Some(_), Some(_)) => return error("send `spot` or `area`, not both: the area's top-left corner is the spot"),
        (Some(spot), None) => spot,
        (None, Some(area)) => area.top_left_spot(),
        (None, None) => return error("a pin on an item needs a `spot` or an `area`"),
    };
    let focus = checked_focus(doc, item, None, Some(spot), start.time.as_ref())?;
    let place = doc.item(item).zip(focus.spot).map_or(V2::ZERO, |(target, spot)| spot.world(&target.transform));
    let thread = CommentThread {
        anchor: Some(item),
        spot: focus.spot,
        time: focus.time,
        presentation: Presentation::Pin,
        area,
        ..Default::default()
    };
    Ok((thread, place))
}

fn set_anchor(doc: &mut Document, anchor: &CommentAnchor) -> Result<Outcome, CommandError> {
    let focus = match anchor.target {
        Some(target) => {
            if target == anchor.item {
                return error("a comment can't be anchored to itself");
            }
            check_anchor_target(doc, target)?;
            checked_focus(doc, target, anchor.quote.as_ref(), anchor.spot, anchor.time.as_ref())?
        }
        None if anchor.quote.is_some() || anchor.spot.is_some() || anchor.time.is_some() => {
            return error("a quote, a spot or a time is about an item: send `target`, or leave them out to detach");
        }
        None => Focus::default(),
    };
    match kind_mut(doc, anchor.item)? {
        ItemKind::Comment(thread) => {
            let mut updated = thread.clone();
            updated.anchor = anchor.target;
            updated.quote = focus.quote;
            updated.spot = focus.spot;
            updated.time = focus.time;
            // An area means fractions of one item or world units of none: it doesn't survive a new anchor.
            updated.area = None;
            updated.check_pin_shape()?;
            *thread = updated;
        }
        other => return Err(wrong_kind(anchor.item, "comment card", other)),
    }
    follow_anchors(doc);
    Ok(Outcome::default())
}

/// Where a thread of `size` sits right of an item whose right edge is at `item_right`, with its top at `top`.
fn anchored_center(item_right: f32, top: f32, size: V2) -> V2 {
    v2(item_right + ANCHOR_GAP + size.x * 0.5, top + size.y * 0.5)
}

/// Puts every thread where it belongs. Card threads sit next to their item, stacked down its right side in board
/// order. Pin threads sit on their spot of the item (no stacking: a pin is a point, so a pin never pushes a card),
/// free pins about an area sit on its corner, and every pin has [`PIN_SIZE`]. Threads whose item is gone stay where
/// they are. An anchor on a thread (or on itself), which only a hand-edited file holds, is ignored: two threads
/// would chase each other.
pub(crate) fn follow_anchors(doc: &mut Document) {
    // The anchored threads of each item, as their places in `doc.items`, in board order; and the free pins.
    let mut stacks: BTreeMap<Id, Stack> = BTreeMap::new();
    let mut free_pins: Vec<usize> = Vec::new();
    for (index, item) in doc.items.iter().enumerate() {
        let ItemKind::Comment(thread) = &item.kind else { continue };
        match (thread.anchor, thread.presentation) {
            (Some(target), Presentation::Card) => stacks.entry(target).or_default().threads.push(index),
            (Some(target), Presentation::Pin) => stacks.entry(target).or_default().pins.push(index),
            (None, Presentation::Pin) => free_pins.push(index),
            (None, Presentation::Card) => {}
        }
    }
    // Most boards have no thread: they stop here. This runs after every command, a drag's included.
    if stacks.is_empty() && free_pins.is_empty() {
        return;
    }
    // The place of each item that has threads (the first one if a hand-edited file repeats an id). A lookup in the
    // few stacks costs less than a map of the whole board.
    for (index, item) in doc.items.iter().enumerate() {
        if let Some(stack) = stacks.get_mut(&item.id) {
            stack.item.get_or_insert(index);
        }
    }
    for index in free_pins {
        let at = match &doc.items[index].kind {
            ItemKind::Comment(CommentThread { area: Some(area), .. }) => Some(area.world_top_left()),
            _ => None,
        };
        place_pin(&mut doc.items[index], at);
    }
    for stack in stacks.into_values() {
        let Some(item_place) = stack.item else {
            // The item is gone: its pins stay where they are, at their size.
            for pin in stack.pins {
                place_pin(&mut doc.items[pin], None);
            }
            continue;
        };
        let item = &doc.items[item_place];
        if matches!(item.kind, ItemKind::Comment(_)) {
            continue;
        }
        let item_transform = item.transform;
        let bounds = item_transform.aabb();
        let mut top = bounds.min.y;
        for thread in stack.threads {
            let card = &mut doc.items[thread];
            let size = card.transform.size * card.transform.scale;
            let center = anchored_center(bounds.max.x, top, size);
            if card.transform.pos != center {
                card.transform.pos = center;
            }
            top += size.y + STACK_GAP;
        }
        for pin in stack.pins {
            let spot = match &doc.items[pin].kind {
                ItemKind::Comment(thread) => thread.spot,
                _ => None,
            };
            place_pin(&mut doc.items[pin], spot.map(|spot| spot.world(&item_transform)));
        }
    }
}

/// Gives a pin thread's item its size and, if `at` is known, its place.
fn place_pin(pin: &mut crate::model::Item, at: Option<V2>) {
    if pin.transform.size != PIN_SIZE {
        pin.transform.size = PIN_SIZE;
    }
    if let Some(at) = at
        && pin.transform.pos != at
    {
        pin.transform.pos = at;
    }
}

/// The threads of one item, as places in `doc.items`.
#[derive(Default)]
struct Stack {
    /// The item's own place; `None` when it is gone.
    item: Option<usize>,
    /// The card threads, in board order.
    threads: Vec<usize>,
    /// The pin threads, in board order.
    pins: Vec<usize>,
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
    // Most boards have no open thread: they stop here.
    if counts.is_empty() {
        return counts;
    }
    // The counted items that are on the board, found in one pass instead of a search for each of them.
    let existing: BTreeSet<Id> = doc.items.iter().map(|item| item.id).filter(|id| counts.contains_key(id)).collect();
    counts.retain(|target, _| existing.contains(target));
    counts
}

/// Whether `quote` is in the text of `target` now.
pub(super) fn is_quote_in_text(doc: &Document, target: Id, quote: &TextQuote) -> bool {
    let text = doc.item(target).and_then(|item| quotable_text(&item.kind));
    text.is_some_and(|text| quote_range(text, quote).is_some())
}

#[cfg(test)]
mod focus_tests;
#[cfg(test)]
mod time_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::Author;
    use crate::math::{V2, v2};

    /// `comment_start` on `item` of board 1 with `text` as its first message.
    fn start_command(item: Id, text: &str) -> CommentCommand {
        CommentCommand::Start(CommentStart { board: 1, item: Some(item), text: text.to_owned(), ..Default::default() })
    }

    /// `comment_anchor` of comment card `item` of board 1 to `target`, about the whole item.
    fn anchor_command(item: Id, target: Option<Id>) -> CommentCommand {
        CommentCommand::Anchor(CommentAnchor { board: 1, item, target, ..Default::default() })
    }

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
            ..Default::default()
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
        let start = start_command(image, "Too dark?");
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

        let detach = anchor_command(card, None);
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
    fn on_a_board_with_many_threads_each_one_follows_its_own_item() {
        let mut doc = Document::default();
        let user = Stamp::new(Author::User, 1);
        let mut pairs = Vec::new();
        for index in 0..300 {
            let center = v2(index as f32 * 300.0, 0.0);
            let note = doc.add_item(ItemKind::Note { text: "n".into() }, center, v2(100.0, 50.0));
            let card = apply(&mut doc, &start_command(note, "Hm"), &user).unwrap().items[0];
            pairs.push((note, card));
        }
        for &(note, _) in &pairs {
            doc.item_mut(note).unwrap().transform.pos.y = 1_000.0;
        }
        follow_anchors(&mut doc);
        for (note, card) in pairs {
            let note_right = doc.item(note).unwrap().transform.aabb().max.x;
            let thread = doc.item(card).unwrap();
            let left = thread.transform.pos.x - thread.transform.size.x * 0.5;
            assert_eq!(left, note_right + ANCHOR_GAP, "thread of note {note}");
            assert_eq!(thread.transform.pos.y - thread.transform.size.y * 0.5, 975.0, "tops aligned at the new height");
        }
    }

    #[test]
    fn threads_of_one_item_stack_down_its_right_side_oldest_first_and_close_up_when_one_leaves() {
        let mut doc = Document::default();
        let note = doc.add_item(ItemKind::Note { text: "Bat".into() }, v2(100.0, 100.0), v2(200.0, 100.0));
        let user = Stamp::new(Author::User, 1);
        let mut thread = |text: &str| apply(&mut doc, &start_command(note, text), &user).unwrap().items[0];
        let (first, second, third) = (thread("a"), thread("b"), thread("c"));
        let top = |doc: &Document, card: Id| {
            let thread = doc.item(card).unwrap();
            thread.transform.pos.y - thread.transform.size.y * 0.5
        };
        let note_top = 50.0;
        assert_eq!(top(&doc, first), note_top, "the first sits level with the item's top");
        assert_eq!(top(&doc, second), note_top + NEW_THREAD_SIZE.y + STACK_GAP, "the next one below it");
        assert_eq!(top(&doc, third), note_top + 2.0 * (NEW_THREAD_SIZE.y + STACK_GAP));
        let left_of = |card: Id| doc.item(card).unwrap().transform.pos.x;
        assert!(left_of(second) == left_of(first) && left_of(third) == left_of(first), "all on the same side");

        doc.item_mut(first).unwrap().transform.size.y = 200.0;
        follow_anchors(&mut doc);
        assert_eq!(top(&doc, second), note_top + 200.0 + STACK_GAP, "a taller thread pushes the rest down");

        apply(&mut doc, &anchor_command(first, None), &user).unwrap();
        assert_eq!(top(&doc, second), note_top, "when one leaves the others close up");
        assert_eq!(top(&doc, third), note_top + NEW_THREAD_SIZE.y + STACK_GAP);
    }

    #[test]
    fn threads_anchor_only_to_other_items_that_are_not_comments() {
        let mut doc = Document::default();
        let note = doc.add_item(ItemKind::Note { text: "Bat".into() }, V2::ZERO, v2(100.0, 100.0));
        let user = Stamp::new(Author::User, 1);
        let start = start_command(note, "");
        let card = apply(&mut doc, &start, &user).unwrap().items[0];
        let ItemKind::Comment(thread) = &doc.item(card).unwrap().kind else { panic!() };
        assert!(thread.messages.is_empty(), "an empty start is an empty thread");
        let on_comment = start_command(card, "x");
        assert!(apply(&mut doc, &on_comment, &user).is_err());
        let on_itself = anchor_command(card, Some(card));
        assert!(apply(&mut doc, &on_itself, &user).is_err());
        let on_missing = anchor_command(card, Some(999));
        assert!(apply(&mut doc, &on_missing, &user).is_err());
        let not_a_comment = anchor_command(note, Some(card));
        assert!(apply(&mut doc, &not_a_comment, &user).is_err());
    }

    #[test]
    fn open_counts_skip_resolved_threads_and_items_in_the_trash() {
        let mut doc = Document::default();
        let note = doc.add_item(ItemKind::Note { text: "Bat".into() }, V2::ZERO, v2(100.0, 100.0));
        let other = doc.add_item(ItemKind::Note { text: "Cat".into() }, v2(500.0, 0.0), v2(100.0, 100.0));
        let user = Stamp::new(Author::User, 1);
        let start = |item: Id| start_command(item, "Hm");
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
        let start = start_command(note, &text);
        let thread = apply(&mut doc, &start, &agent).unwrap().items[0];
        let free = ItemKind::Comment(CommentThread::default());
        doc.add_item(free, v2(900.0, 0.0), NEW_THREAD_SIZE);
        let all = list_threads(&doc, 1, &ThreadQuery::default(), &[]);
        assert_eq!(all.len(), 2);
        let query = ThreadQuery { anchor: Some(note), filter: ThreadFilter::Open, ..Default::default() };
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
            ..Default::default()
        };
        let agent = Stamp::new(Author::Agent { client: "kiro".into() }, 5);
        thread.prepare_new(&agent).unwrap();
        assert_eq!((thread.messages[0].id, &thread.messages[0].posted), (CommentId(1), &agent));
    }
}
