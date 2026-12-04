//! The plain HTTP of a collaboration server (collab-server.md §5): who it is (`/.well-known/modde`) and a new room
//! (`POST /rooms`). Files are `assets.rs`; everything live is the WebSocket.
//!
//! The shapes of the room endpoint are written here once: the server's README and `fc-server` must agree with them.

use fc_core::workspace::Workspace;
use fc_sync::protocol::{CreateRoom, CreatedRoom, MAX_NAME_CHARS, ServerInfo};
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

/// Makes a room from a standalone project workspace (`POST /rooms`, `fc_sync::protocol::CreateRoom`). The server's
/// admin token authorises it (the one the app that started the server read from its `listening` line, or the one
/// its owner set). Blocking: the caller runs it on a worker.
pub fn create_room(
    server: &str,
    owner: &str,
    workspace: &Workspace,
    admin_token: Option<&str>,
) -> Result<CreatedRoom, String> {
    let owner_name: String = owner.chars().take(MAX_NAME_CHARS).collect();
    let body = CreateRoom { workspace: workspace.clone(), owner_name: Some(owner_name) };
    let body = serde_json::to_string(&body).map_err(|error| error.to_string())?;
    let url = format!("{}/rooms", server.trim_end_matches('/'));
    let long = agent(Duration::from_secs(120));
    let mut request = long.post(&url).header("Content-Type", "application/json");
    if let Some(token) = admin_token {
        request = request.header("Authorization", format!("Bearer {token}"));
    }
    let mut response = request.send(body).map_err(|error| format!("{server}: {error}"))?;
    let text = response.body_mut().read_to_string().map_err(|error| format!("{server}: {error}"))?;
    let created: CreatedRoom =
        serde_json::from_str(&text).map_err(|error| format!("{server} answered something unexpected: {error}"))?;
    if !is_word(&created.room) || created.member_token.is_empty() {
        return Err(format!("{server} answered with a room id that isn't valid"));
    }
    Ok(created)
}

/// The admin token of a server of your own, for Start live session: `FRANKENCANVAS_SERVER_ADMIN_TOKEN`.
// ponytail: an environment variable only; a server that hands tokens out (modde.design) will sign people in instead.
pub fn custom_admin_token() -> Option<String> {
    std::env::var("FRANKENCANVAS_SERVER_ADMIN_TOKEN").ok().filter(|token| !token.trim().is_empty())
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
