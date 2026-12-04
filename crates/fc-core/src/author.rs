//! Who made a change and when (spec §0.4, §1.2).
//!
//! Every applied [`Command`](crate::Command) carries a [`Stamp`]. `command::apply` writes it on the
//! items and boards the command touched (`created` / `edited` on items, `created` / `changed` on
//! boards), and the [`Journal`](crate::journal::Journal) keeps it on each recorded operation.
//! fc-core never reads the clock itself except in [`Stamp::now`], which callers use at the edge.

use crate::ids::PersonId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// The person or agent behind a change. Serialized as `{"type": "user"}` or
/// `{"type": "agent", "client": "kiro"}` on a local project, and as `{"type": "member", "person": 3}` or
/// `{"type": "member_agent", "client": "kiro", "person": 3}` in a live room (`fc-sync`), where the server writes
/// the author from the member who sent the change, so nobody can sign as someone else.
///
/// `User` and `Agent` mean "the person using this app", which is enough while one person edits a folder. A room has
/// several people, so its changes name the person in the room's people list.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Author {
    /// The person using the app.
    #[default]
    User,
    /// An agent working for the user through MCP. `client` is the MCP client's name
    /// (`clientInfo.name` of `initialize`, such as "kiro" or "claude-code"), shown as "You via kiro".
    Agent { client: String },
    /// A member of a live room, by their entry in the room's people list.
    Member { person: PersonId },
    /// An agent working for a member of a live room, through that member's app.
    MemberAgent { client: String, person: PersonId },
}

impl Author {
    /// The person this change belongs to in a live room; `None` for the local `User` and `Agent`.
    pub fn member(&self) -> Option<PersonId> {
        match self {
            Author::User | Author::Agent { .. } => None,
            Author::Member { person } | Author::MemberAgent { person, .. } => Some(*person),
        }
    }

    /// The agent's client name (`clientInfo.name` of MCP), when an agent made the change.
    pub fn agent_client(&self) -> Option<&str> {
        match self {
            Author::User | Author::Member { .. } => None,
            Author::Agent { client } | Author::MemberAgent { client, .. } => Some(client),
        }
    }
}

/// An author and a time: the "who and when" stored on items, boards and operations.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Stamp {
    pub by: Author,
    /// Milliseconds since the Unix epoch (UTC).
    pub at_ms: u64,
}

impl Stamp {
    pub fn new(by: Author, at_ms: u64) -> Self {
        Stamp { by, at_ms }
    }

    /// A stamp for `by` at the current system time.
    pub fn now(by: Author) -> Self {
        Stamp { by, at_ms: unix_ms_now() }
    }
}

/// Milliseconds since the Unix epoch. A clock set before 1970 counts as 0.
pub fn unix_ms_now() -> u64 {
    let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    u64::try_from(since_epoch.as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authors_serialize_as_tagged_objects() {
        assert_eq!(serde_json::to_value(Author::User).unwrap(), serde_json::json!({ "type": "user" }));
        let agent = Author::Agent { client: "kiro".into() };
        let json = serde_json::to_value(&agent).unwrap();
        assert_eq!(json, serde_json::json!({ "type": "agent", "client": "kiro" }));
        assert_eq!(serde_json::from_value::<Author>(json).unwrap(), agent);
    }

    #[test]
    fn room_authors_name_their_person() {
        let member = Author::Member { person: PersonId(3) };
        assert_eq!(serde_json::to_value(&member).unwrap(), serde_json::json!({ "type": "member", "person": 3 }));
        let agent = Author::MemberAgent { client: "kiro".into(), person: PersonId(3) };
        assert_eq!(agent.member(), Some(PersonId(3)));
        assert_eq!(agent.agent_client(), Some("kiro"));
        assert_eq!(Author::User.member(), None);
    }

    #[test]
    fn now_is_after_2020() {
        const JAN_2020_MS: u64 = 1_577_836_800_000;
        assert!(Stamp::now(Author::User).at_ms > JAN_2020_MS);
    }
}
