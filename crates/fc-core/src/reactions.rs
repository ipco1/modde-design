//! Emoji reactions on items (DR7.5): each person puts at most one emoji on an item, and the item shows each emoji
//! with how many people chose it. The data is `Item::reactions`, one [`Reaction`] per emoji in the order emojis
//! were first used.
//!
//! [`ReactionCommand`] is wrapped by `Command::Reaction` and serialized as `{"type": "reaction", "op": "set", ...}`;
//! the MCP tool is `reaction_set`.
// ponytail: the person defaults to the local user ("Me"), so an agent reacts on the user's behalf; per-person
// reactions from other people come with accounts (DR10).

use crate::command::{CommandError, Outcome};
use crate::ids::PersonId;
use crate::model::{Id, Item, Reaction};
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Longest emoji kept (characters). Emoji with skin tones or joiners take several characters; 16 holds a family.
const MAX_EMOJI_CHARS: usize = 16;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ReactionCommand {
    Set(ReactionSet),
}

impl ReactionCommand {
    pub fn board(&self) -> BoardId {
        match self {
            ReactionCommand::Set(set) => set.board,
        }
    }
}

/// Sets a person's reaction on an item (the smiley under a selected card, or clicking a reaction chip): `emoji`
/// replaces the person's previous one; `null` takes theirs off. Clicking your own chip again in the app sends
/// `null`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ReactionSet {
    pub board: BoardId,
    pub item: Id,
    /// One emoji, such as "👻". `null` removes the person's reaction.
    #[serde(default)]
    pub emoji: Option<String>,
    /// Who reacts. Default: the local user (`PersonId` 0, "Me").
    #[serde(default)]
    pub person: Option<PersonId>,
}

/// Applies a reaction command. On error nothing is changed.
pub(crate) fn apply(ws: &mut Workspace, command: &ReactionCommand) -> Result<Outcome, CommandError> {
    match command {
        ReactionCommand::Set(set) => self::set(ws, set),
    }
}

fn set(ws: &mut Workspace, request: &ReactionSet) -> Result<Outcome, CommandError> {
    let person = request.person.unwrap_or(PersonId::LOCAL);
    if !ws.people.iter().any(|known| known.id == person) {
        return error(format!("person {person} is not in the people list"));
    }
    let emoji = request.emoji.as_deref().map(checked_emoji).transpose()?;
    let Some(board) = ws.board_mut(request.board) else {
        return error(format!("board {} does not exist", request.board));
    };
    let Some(item) = board.doc.item_mut(request.item) else {
        return error(format!("item {} does not exist on board {}", request.item, request.board));
    };
    set_reaction(item, person, emoji.as_deref());
    Ok(Outcome::default())
}

/// Takes `person` off every emoji of `item`, drops emojis nobody uses any more, then adds them to `emoji`.
pub fn set_reaction(item: &mut Item, person: PersonId, emoji: Option<&str>) {
    for reaction in &mut item.reactions {
        reaction.people.retain(|someone| *someone != person);
    }
    item.reactions.retain(|reaction| !reaction.people.is_empty());
    let Some(emoji) = emoji else { return };
    match item.reactions.iter_mut().find(|reaction| reaction.emoji == emoji) {
        Some(reaction) => reaction.people.push(person),
        None => item.reactions.push(Reaction { emoji: emoji.to_owned(), people: vec![person] }),
    }
}

/// The emoji `person` reacted with on `item`, if any.
pub fn reaction_of(item: &Item, person: PersonId) -> Option<&str> {
    let mine = item.reactions.iter().find(|reaction| reaction.people.contains(&person));
    mine.map(|reaction| reaction.emoji.as_str())
}

/// An emoji: not empty, short, no spaces, and not plain ASCII (letters and digits aren't reactions).
pub(crate) fn checked_emoji(emoji: &str) -> Result<String, CommandError> {
    let emoji = emoji.trim();
    let count = emoji.chars().count();
    let has_space = emoji.chars().any(char::is_whitespace);
    let is_emoji_like = count > 0 && count <= MAX_EMOJI_CHARS && !has_space && !emoji.is_ascii();
    if !is_emoji_like {
        return error(format!("`{emoji}` is not an emoji; send one emoji such as \"👍\""));
    }
    Ok(emoji.to_owned())
}

fn error<T>(message: impl Into<String>) -> Result<T, CommandError> {
    Err(CommandError(message.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::{Author, Stamp};
    use crate::command::{self, Command, ItemCreate};
    use crate::model::ItemKind;
    use crate::people::{PeopleCommand, PersonAdd};

    fn setup() -> (Workspace, BoardId, Id) {
        let mut ws = Workspace::default();
        let board = ws.add_project("Manor");
        let kind = ItemKind::Note { text: "fog".into() };
        let create = ItemCreate { board, kind, pos: None, size: None, name: None, wall: None, index: None };
        let item = command::apply(&mut ws, &Command::ItemCreate(create), &user()).unwrap().items[0];
        (ws, board, item)
    }

    fn user() -> Stamp {
        Stamp::new(Author::User, 1)
    }

    fn react(
        ws: &mut Workspace,
        board: BoardId,
        item: Id,
        emoji: Option<&str>,
        person: Option<PersonId>,
    ) -> Result<Outcome, CommandError> {
        let set = ReactionSet { board, item, emoji: emoji.map(str::to_owned), person };
        command::apply(ws, &Command::Reaction(ReactionCommand::Set(set)), &user())
    }

    fn reactions(ws: &Workspace, board: BoardId, item: Id) -> Vec<Reaction> {
        ws.board(board).unwrap().doc.item(item).unwrap().reactions.clone()
    }

    #[test]
    fn a_person_has_one_reaction_per_item_and_a_new_emoji_replaces_it() {
        let (mut ws, board, item) = setup();
        react(&mut ws, board, item, Some("👻"), None).unwrap();
        react(&mut ws, board, item, Some("🎃"), None).unwrap();
        let found = reactions(&ws, board, item);
        assert_eq!(found, vec![Reaction { emoji: "🎃".into(), people: vec![PersonId::LOCAL] }]);
    }

    #[test]
    fn reactions_are_counted_per_emoji_and_null_takes_yours_off() {
        let (mut ws, board, item) = setup();
        let add = PeopleCommand::Add(PersonAdd { name: "Ana".into() });
        let ana = command::apply(&mut ws, &Command::People(add), &user()).unwrap().people[0];
        react(&mut ws, board, item, Some("👻"), None).unwrap();
        react(&mut ws, board, item, Some("👻"), Some(ana)).unwrap();
        assert_eq!(reactions(&ws, board, item)[0].people.len(), 2);
        react(&mut ws, board, item, None, None).unwrap();
        assert_eq!(reactions(&ws, board, item)[0].people, vec![ana]);
        react(&mut ws, board, item, None, Some(ana)).unwrap();
        assert!(reactions(&ws, board, item).is_empty(), "an emoji nobody uses is dropped");
    }

    #[test]
    fn text_strangers_and_missing_items_are_refused() {
        let (mut ws, board, item) = setup();
        assert!(react(&mut ws, board, item, Some("ok"), None).is_err());
        assert!(react(&mut ws, board, item, Some("👻 👻"), None).is_err());
        assert!(react(&mut ws, board, item, Some("👻"), Some(PersonId(99))).is_err());
        assert!(react(&mut ws, board, 999, Some("👻"), None).is_err());
        assert!(reactions(&ws, board, item).is_empty());
    }
}
