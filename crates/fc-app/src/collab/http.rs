//! The plain HTTP of a collaboration server (collab-server.md §5): who it is (`/.well-known/modde`) and a new room
//! (`POST /rooms`). Files are `assets.rs`; everything live is the WebSocket.
//!
//! The shapes of the room endpoint are written here once: the server's README and `fc-server` must agree with them.

use fc_core::workspace::Workspace;
use fc_sync::protocol::{MAX_NAME_CHARS, ServerInfo};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// modde.design, the private service. The Share window lists it only when `<this>/.well-known/modde` answers, so
/// until the service exists nobody sees it (owner, 2026-12-03; design §15 O1).
pub const MODDE_DESIGN: &str = "https://modde.design";
pub const WELL_KNOWN: &str = "/.well-known/modde";
/// Longest `ServerInfo` the app reads (bytes).
const MAX_INFO_BYTES: usize = 64 * 1024;

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(timeout))
        .timeout_global(Some(timeout))
        .build()
        .into()
}

/// Asks a server who it is. `Err` says why it can't be reached (for "Server not reachable" and Try again).
pub fn server_info(server: &str) -> Result<ServerInfo, String> {
    let url = format!("{}{WELL_KNOWN}", server.trim_end_matches('/'));
    let mut response = agent(Duration::from_secs(5)).get(&url).call().map_err(|error| format!("{server}: {error}"))?;
    let text = response
        .body_mut()
        .with_config()
        .limit(MAX_INFO_BYTES as u64)
        .read_to_string()
        .map_err(|error| format!("{server}: {error}"))?;
    serde_json::from_str(&text).map_err(|error| format!("{server} is not a Modde server: {error}"))
}

/// What `POST /rooms` takes: the project to share and who is sharing it.
#[derive(Serialize)]
struct NewRoom<'a> {
    /// The project's name, for the server's room list.
    name: &'a str,
    /// The owner's display name (at most [`MAX_NAME_CHARS`]).
    owner: &'a str,
    workspace: &'a Workspace,
}

/// What `POST /rooms` answers.
#[derive(Debug, Deserialize)]
pub struct CreatedRoom {
    #[serde(alias = "room_id")]
    pub room: String,
    /// The owner's member token: the credential of every later connection from this device.
    #[serde(alias = "owner_token", alias = "member_token")]
    pub token: String,
}

/// Makes a room from a standalone project workspace. Blocking: the caller runs it on a worker.
pub fn create_room(server: &str, name: &str, owner: &str, workspace: &Workspace) -> Result<CreatedRoom, String> {
    let owner: String = owner.chars().take(MAX_NAME_CHARS).collect();
    let body = serde_json::to_string(&NewRoom { name, owner: &owner, workspace }).map_err(|error| error.to_string())?;
    let url = format!("{}/rooms", server.trim_end_matches('/'));
    let long = agent(Duration::from_secs(120));
    let mut response = long
        .post(&url)
        .header("Content-Type", "application/json")
        .send(body)
        .map_err(|error| format!("{server}: {error}"))?;
    let text = response.body_mut().read_to_string().map_err(|error| format!("{server}: {error}"))?;
    let created: CreatedRoom = serde_json::from_str(&text).map_err(|error| format!("{server} answered something unexpected: {error}"))?;
    if !is_word(&created.room) || created.token.is_empty() {
        return Err(format!("{server} answered with a room id that isn't valid"));
    }
    Ok(created)
}

/// Room ids and tokens are plain `[A-Za-z0-9_-]` words: they end up in URLs and folder names.
pub fn is_word(text: &str) -> bool {
    !text.is_empty() && text.len() <= 128 && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The server a Share window offers besides modde.design: the hidden `collab_server` preference or the
/// `FRANKENCANVAS_SERVER` variable (the variable wins), when it is a valid address.
pub fn custom_server() -> Option<String> {
    let from_env = std::env::var("FRANKENCANVAS_SERVER").ok();
    let chosen = from_env.filter(|value| !value.trim().is_empty()).or_else(|| crate::prefs::get().collab_server);
    chosen.map(|server| server.trim().trim_end_matches('/').to_owned()).filter(|server| is_server_address(server))
}

/// `http://` or `https://` and a host, nothing else.
pub fn is_server_address(server: &str) -> bool {
    let Some(rest) = server.strip_prefix("https://").or_else(|| server.strip_prefix("http://")) else { return false };
    !rest.is_empty() && !rest.contains(['@', '?', '#', ' ', '\\']) && server.bytes().all(|b| b.is_ascii_graphic())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_room_answer_reads_the_names_a_server_may_use() {
        let a: CreatedRoom = serde_json::from_str(r#"{"room":"r1","token":"t1"}"#).unwrap();
        let b: CreatedRoom = serde_json::from_str(r#"{"room_id":"r2","owner_token":"t2"}"#).unwrap();
        assert_eq!((a.room.as_str(), a.token.as_str(), b.room.as_str(), b.token.as_str()), ("r1", "t1", "r2", "t2"));
    }

    #[test]
    fn only_plain_words_are_room_ids_and_only_http_addresses_are_servers() {
        assert!(is_word("a-b_9"));
        for bad in ["", "a/b", "a b", "../x", "é"] {
            assert!(!is_word(bad), "{bad:?}");
        }
        assert!(is_server_address("http://127.0.0.1:4000"));
        assert!(is_server_address("https://studio.example.com"));
        for bad in ["ftp://x", "https://", "https://u@x", "https://x?q", "javascript:alert(1)", "http://a b"] {
            assert!(!is_server_address(bad), "{bad:?}");
        }
    }
}
