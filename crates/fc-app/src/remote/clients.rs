//! The agents that talk to this window (Settings › Agent and MCP › Connected): who they are, when they were last
//! heard from, whether their fc-mcp is older than the app, and what they changed in their current turn.
//!
//! The socket threads fill the [`Registry`] as request lines arrive (each line from fc-mcp carries a `from`, see
//! `fc_core::remote::ClientHello`), and fc-mcp says hello every `HELLO_INTERVAL` while its agent's session lasts.
//! So an agent is *connected* while hellos keep coming, *idle* once they stop, and in *error* when its fc-mcp is
//! older than the app. A line from an fc-mcp that predates `from` is listed by the client name its commands carry,
//! and is always "older".
//!
//! Agents seen before are kept in the preferences ([`KnownAgent`]), so "Last seen yesterday" survives a restart.
//! Everything here is this computer's: nothing goes into the project.

use fc_core::BoardId;
use fc_core::remote::{ClientHello, Request};
use fc_core::remote::is_older_version;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// An agent counts as connected while its last request or hello is at most this old: three missed hellos.
pub const CONNECTED_FOR_MS: u64 = (fc_core::remote::HELLO_INTERVAL.as_millis() * 3) as u64;
/// Agents kept in the list this run; the one heard from longest ago goes first.
// ponytail: 16 rows of ~200 bytes; nobody runs more agents than that on one project.
const MAX_CLIENTS: usize = 16;
/// Agents remembered across runs, newest first.
pub const MAX_KNOWN_AGENTS: usize = 8;
/// A remembered agent's "last seen" is written again at most this often while it stays connected, so a busy
/// agent doesn't rewrite `prefs.json` on every call.
pub const REMEMBER_EVERY_MS: u64 = 5 * 60_000;

/// The app's own version, which an agent's fc-mcp should not be older than.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// One agent session: a client name and, from an fc-mcp that sends it, its process.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ClientKey {
    pub name: String,
    /// `None`: an fc-mcp from before `from`, known only by the name in its commands.
    pub session: Option<u64>,
}

/// An agent seen on an earlier run, kept in `prefs.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnownAgent {
    pub name: String,
    pub last_seen_ms: u64,
}

/// What a row of the Connected list shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClientState {
    Connected,
    Idle,
    /// Its fc-mcp is older than the app.
    Error,
}

/// One row of the Connected list.
#[derive(Clone, Debug, PartialEq)]
pub struct AgentClient {
    pub key: ClientKey,
    pub state: ClientState,
    pub last_seen_ms: u64,
    /// When it last changed the project in this run.
    pub last_edit_ms: Option<u64>,
}

/// What an agent's turn changed, reported when it ends (`history_checkpoint`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FinishedTurn {
    pub agent: String,
    pub changes: usize,
    /// The board of its last change.
    pub board: Option<BoardId>,
}

#[derive(Clone, Debug)]
struct Entry {
    key: ClientKey,
    fc_mcp_version: Option<String>,
    last_seen_ms: u64,
    last_edit_ms: Option<u64>,
    changes_in_turn: usize,
    last_board: Option<BoardId>,
}

/// Every agent heard from this run, and the sessions the user disconnected.
#[derive(Default)]
pub struct Registry {
    entries: Vec<Entry>,
    /// Sessions refused from now on ("Disconnect"). An old fc-mcp without a session is refused by name.
    disconnected: HashSet<ClientKey>,
}

/// The user disconnected the agent that sent a line.
// Off Unix only this file's tests use it, `Registry::saw` and `client_named_in`: there is no socket to read lines.
#[cfg_attr(all(not(any(unix, windows)), not(test)), expect(dead_code, reason = "only the live transports read request lines"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Disconnected;

/// Why the live bridge refuses a line from a disconnected agent.
#[cfg(any(unix, windows))]
pub const DISCONNECTED: &str = "the user disconnected this agent in Settings › Agent and MCP; nothing was applied. \
     Start a new session of your agent to connect again.";

impl Registry {
    /// Notes a request line from `from` (or, from an older fc-mcp, the client its request names) at `now_ms`.
    /// Returns who sent it, or `Err` when the user disconnected that agent. Lines that name no agent (scripts,
    /// tests) pass unlisted.
    #[cfg_attr(all(not(any(unix, windows)), not(test)), expect(dead_code, reason = "only the live transports read request lines"))]
    pub fn saw(
        &mut self,
        from: Option<&ClientHello>,
        request: &Request,
        now_ms: u64,
    ) -> Result<Option<ClientKey>, Disconnected> {
        let (key, version) = match from {
            Some(hello) => {
                let key = ClientKey { name: hello.client.clone(), session: Some(hello.session) };
                (key, Some(&hello.fc_mcp_version))
            }
            None => match client_named_in(request) {
                Some(name) => (ClientKey { name: name.to_owned(), session: None }, None),
                None => return Ok(None),
            },
        };
        if self.disconnected.contains(&key) {
            return Err(Disconnected);
        }
        match self.entries.iter_mut().find(|entry| entry.key == key) {
            Some(entry) => {
                entry.last_seen_ms = now_ms;
                entry.fc_mcp_version = version.cloned();
            }
            None => {
                if self.entries.len() >= MAX_CLIENTS
                    && let Some(oldest) = self.oldest()
                {
                    self.entries.remove(oldest);
                }
                self.entries.push(Entry {
                    key: key.clone(),
                    fc_mcp_version: version.cloned(),
                    last_seen_ms: now_ms,
                    last_edit_ms: None,
                    changes_in_turn: 0,
                    last_board: None,
                });
            }
        }
        Ok(Some(key))
    }

    fn oldest(&self) -> Option<usize> {
        let by_age = self.entries.iter().enumerate().min_by_key(|(_, entry)| entry.last_seen_ms);
        by_age.map(|(index, _)| index)
    }

    /// Notes a change `key` made on `board` at `now_ms`.
    pub fn note_change(&mut self, key: &ClientKey, board: Option<BoardId>, now_ms: u64) {
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.key == *key) {
            entry.last_edit_ms = Some(now_ms);
            entry.changes_in_turn += 1;
            entry.last_board = board.or(entry.last_board);
        }
    }

    /// Ends `key`'s turn (`None`: the agent that changed something last, for an fc-mcp without `from`) and says
    /// what it changed, if anything.
    pub fn end_turn(&mut self, key: Option<&ClientKey>) -> Option<FinishedTurn> {
        let entry = match key {
            Some(key) => self.entries.iter_mut().find(|entry| entry.key == *key)?,
            None => {
                let changed = self.entries.iter_mut().filter(|entry| entry.changes_in_turn > 0);
                changed.max_by_key(|entry| entry.last_edit_ms)?
            }
        };
        let changes = std::mem::take(&mut entry.changes_in_turn);
        (changes > 0).then(|| FinishedTurn { agent: entry.key.name.clone(), changes, board: entry.last_board })
    }

    /// The rows of the Connected list at `now_ms`, in [`order`].
    pub fn rows(&self, now_ms: u64) -> Vec<AgentClient> {
        let mut rows: Vec<AgentClient> = self
            .entries
            .iter()
            .map(|entry| AgentClient {
                key: entry.key.clone(),
                state: state_of(entry, now_ms),
                last_seen_ms: entry.last_seen_ms,
                last_edit_ms: entry.last_edit_ms,
            })
            .collect();
        order(&mut rows);
        rows
    }

    /// "Disconnect": refuses `key` from now on and takes it off the list.
    pub fn disconnect(&mut self, key: &ClientKey) {
        self.disconnected.insert(key.clone());
        self.entries.retain(|entry| entry.key != *key);
    }

    /// "Forget" and "Retry": takes `key` off the list. Its next request lists it again, as it is then.
    pub fn forget(&mut self, key: &ClientKey) {
        self.entries.retain(|entry| entry.key != *key);
    }

    /// The names heard from since `since_ms`, with when, to remember them across runs.
    pub fn seen_since(&self, since_ms: u64) -> Vec<KnownAgent> {
        let recent = self.entries.iter().filter(|entry| entry.last_seen_ms >= since_ms);
        recent.map(|entry| KnownAgent { name: entry.key.name.clone(), last_seen_ms: entry.last_seen_ms }).collect()
    }

    pub fn has(&self, name: &str) -> bool {
        self.entries.iter().any(|entry| entry.key.name == name)
    }
}

fn state_of(entry: &Entry, now_ms: u64) -> ClientState {
    let is_older = entry.fc_mcp_version.as_deref().is_none_or(|version| is_older_version(version, APP_VERSION));
    if is_older {
        return ClientState::Error;
    }
    if now_ms.saturating_sub(entry.last_seen_ms) <= CONNECTED_FOR_MS {
        return ClientState::Connected;
    }
    ClientState::Idle
}

/// The pen's order of the Connected list: connected, then idle, then errors, each newest first.
pub fn order(rows: &mut [AgentClient]) {
    rows.sort_by_key(|row| (state_rank(row.state), std::cmp::Reverse(row.last_seen_ms)));
}

fn state_rank(state: ClientState) -> u8 {
    match state {
        ClientState::Connected => 0,
        ClientState::Idle => 1,
        ClientState::Error => 2,
    }
}

/// The client name an older fc-mcp's request carries, if any.
#[cfg_attr(all(not(any(unix, windows)), not(test)), expect(dead_code, reason = "only the live transports read request lines"))]
fn client_named_in(request: &Request) -> Option<&str> {
    match request {
        Request::Apply { agent: Some(turn), .. } => Some(&turn.client),
        Request::ApplyBatch { agent, .. } | Request::VersionRestore { agent, .. } => Some(&agent.client),
        Request::UndoOwn { client }
        | Request::RedoOwn { client }
        | Request::UndoTransaction { client, .. }
        | Request::VersionSave { client, .. } => Some(client),
        Request::Apply { agent: None, .. }
        | Request::Checkpoint
        | Request::Undo
        | Request::Redo
        | Request::History
        | Request::VersionCompare { .. }
        | Request::Tree
        | Request::Read { .. }
        | Request::Search { .. }
        | Request::SearchItems { .. }
        | Request::ProjectList { .. }
        | Request::TrashList { .. }
        | Request::Branch { .. }
        | Request::TaskList { .. }
        | Request::Templates { .. }
        | Request::View { .. }
        | Request::Status
        | Request::Organisation { .. }
        | Request::Hello => None,
    }
}

/// `known` with the agents in `seen` moved to the front with their newer times, at most [`MAX_KNOWN_AGENTS`].
pub fn remember(known: &[KnownAgent], seen: &[KnownAgent]) -> Vec<KnownAgent> {
    let mut merged: Vec<KnownAgent> = seen.to_vec();
    for agent in known {
        if !merged.iter().any(|newer| newer.name == agent.name) {
            merged.push(agent.clone());
        }
    }
    merged.sort_by_key(|agent| std::cmp::Reverse(agent.last_seen_ms));
    merged.truncate(MAX_KNOWN_AGENTS);
    merged
}

/// "just now", "5 minutes ago", "an hour ago", "3 hours ago", "yesterday", "4 days ago", for "Last seen …" and
/// "edits …".
pub fn ago(then_ms: u64, now_ms: u64) -> String {
    const MINUTE_MS: u64 = 60_000;
    const HOUR_MS: u64 = 60 * MINUTE_MS;
    const DAY_MS: u64 = 24 * HOUR_MS;
    let age = now_ms.saturating_sub(then_ms);
    match age {
        age if age < MINUTE_MS => "just now".to_owned(),
        age if age < 2 * MINUTE_MS => "a minute ago".to_owned(),
        age if age < HOUR_MS => format!("{} minutes ago", age / MINUTE_MS),
        age if age < 2 * HOUR_MS => "an hour ago".to_owned(),
        age if age < DAY_MS => format!("{} hours ago", age / HOUR_MS),
        age if age < 2 * DAY_MS => "yesterday".to_owned(),
        age => format!("{} days ago", age / DAY_MS),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hello(name: &str, session: u64, version: &str) -> ClientHello {
        ClientHello { client: name.into(), session, fc_mcp_version: version.into() }
    }

    #[test]
    fn an_agent_is_connected_while_it_says_hello_and_idle_after() {
        let mut registry = Registry::default();
        registry.saw(Some(&hello("Kiro", 1, APP_VERSION)), &Request::Hello, 1_000).unwrap();
        assert_eq!(registry.rows(1_000 + CONNECTED_FOR_MS)[0].state, ClientState::Connected);
        assert_eq!(registry.rows(1_001 + CONNECTED_FOR_MS)[0].state, ClientState::Idle);
    }

    #[test]
    fn an_older_fc_mcp_and_one_without_from_are_errors() {
        let mut registry = Registry::default();
        registry.saw(Some(&hello("Claude Desktop", 2, "0.0.1+old")), &Request::Status, 5).unwrap();
        let turn = fc_core::remote::AgentTurn { client: "T3 Code".into(), turn: 1 };
        let command = fc_core::Command::BoardDelete(fc_core::command::BoardDelete { board: 1 });
        let apply = Request::Apply { command, agent: Some(turn) };
        let key = registry.saw(None, &apply, 6).unwrap().expect("named by its command");
        assert_eq!(key.session, None);
        let rows = registry.rows(7);
        assert!(rows.iter().all(|row| row.state == ClientState::Error), "{rows:?}");
        assert_eq!(registry.saw(None, &Request::Tree, 8), Ok(None), "an anonymous read is not listed");
    }

    #[test]
    fn a_disconnected_session_is_refused_and_a_new_session_of_the_same_agent_is_not() {
        let mut registry = Registry::default();
        let key = registry.saw(Some(&hello("Kiro", 1, APP_VERSION)), &Request::Hello, 1).unwrap().unwrap();
        registry.disconnect(&key);
        assert!(registry.rows(2).is_empty());
        assert_eq!(registry.saw(Some(&hello("Kiro", 1, APP_VERSION)), &Request::Tree, 3), Err(Disconnected));
        assert!(registry.saw(Some(&hello("Kiro", 2, APP_VERSION)), &Request::Tree, 4).is_ok());
    }

    #[test]
    fn a_turn_reports_its_changes_once() {
        let mut registry = Registry::default();
        let key = registry.saw(Some(&hello("Kiro", 1, APP_VERSION)), &Request::Hello, 1).unwrap().unwrap();
        assert_eq!(registry.end_turn(Some(&key)), None, "nothing changed");
        registry.note_change(&key, Some(4), 2);
        registry.note_change(&key, Some(5), 3);
        let finished = registry.end_turn(Some(&key)).unwrap();
        assert_eq!((finished.agent.as_str(), finished.changes, finished.board), ("Kiro", 2, Some(5)));
        assert_eq!(registry.end_turn(None), None, "reported once");
    }

    #[test]
    fn the_list_keeps_at_most_sixteen_agents_dropping_the_quietest() {
        let mut registry = Registry::default();
        for session in 0..20 {
            registry.saw(Some(&hello("Agent", session, APP_VERSION)), &Request::Hello, session).unwrap();
        }
        let rows = registry.rows(20);
        assert_eq!(rows.len(), MAX_CLIENTS);
        assert!(rows.iter().all(|row| row.key.session >= Some(4)));
    }

    #[test]
    fn remembered_agents_keep_the_newest_times_and_at_most_eight() {
        let known = vec![KnownAgent { name: "Kiro".into(), last_seen_ms: 1 }];
        let seen = vec![KnownAgent { name: "Kiro".into(), last_seen_ms: 9 }];
        assert_eq!(remember(&known, &seen), seen);
        let agent = |index: u64| KnownAgent { name: format!("A{index}"), last_seen_ms: index };
        let many: Vec<KnownAgent> = (0..12).map(agent).collect();
        let kept = remember(&[], &many);
        assert_eq!(kept.len(), MAX_KNOWN_AGENTS);
        assert_eq!(kept[0].name, "A11");
    }

    #[test]
    fn ages_read_as_people_say_them() {
        let now = 10 * 24 * 3_600_000;
        assert_eq!(ago(now - 5_000, now), "just now");
        assert_eq!(ago(now - 2 * 60_000, now), "2 minutes ago");
        assert_eq!(ago(now - 3_600_000, now), "an hour ago");
        assert_eq!(ago(now - 30 * 3_600_000, now), "yesterday");
        assert_eq!(ago(now - 4 * 24 * 3_600_000, now), "4 days ago");
        assert_eq!(ago(now + 1_000, now), "just now", "a clock a little ahead is not the future");
    }
}
