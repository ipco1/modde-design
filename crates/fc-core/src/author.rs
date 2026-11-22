//! Who made a change and when (spec §0.4, §1.2).
//!
//! Every applied [`Command`](crate::Command) carries a [`Stamp`]. `command::apply` writes it on the
//! items and boards the command touched (`created` / `edited` on items, `created` / `changed` on
//! boards), and the [`Journal`](crate::journal::Journal) keeps it on each recorded operation.
//! fc-core never reads the clock itself except in [`Stamp::now`], which callers use at the edge.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// The person or agent behind a change. Serialized as `{"type": "user"}` or
/// `{"type": "agent", "client": "kiro"}`.
// ponytail: one local user, so `User` has no person id. Add `person: PersonId` (serde default = the
// local person) when collaboration (DR10) and per-person undo (DR11.1) arrive.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Author {
    /// The person using the app.
    #[default]
    User,
    /// An agent working for the user through MCP. `client` is the MCP client's name
    /// (`clientInfo.name` of `initialize`, such as "kiro" or "claude-code"), shown as "You via kiro".
    Agent { client: String },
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
    fn now_is_after_2020() {
        const JAN_2020_MS: u64 = 1_577_836_800_000;
        assert!(Stamp::now(Author::User).at_ms > JAN_2020_MS);
    }
}
