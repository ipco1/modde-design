//! `.collab.json`: what a replica folder keeps next to its `workspace.json` (collab-server.md §4, §10).
//!
//! The folder is the room's project saved as a normal project folder. This file says which room it is a copy of,
//! who this device is in it, and which of this person's changes the server hasn't confirmed, so a change made
//! offline survives closing the app. It is rewritten whole and atomically, at most once a second while changes
//! wait (`engine.rs`).
//!
//! Not kept: the room's id cursors and the confirmed workspace. The app asks the server for a snapshot whenever it
//! connects, so a restart never has to trust a stale pair of files. // ponytail: a big room downloads its snapshot
//! on every start; keep both files and ask only for the operations since `seq` when that becomes slow.

use fc_core::ids::PersonId;
use fc_core::remote::REPLICA_FILE;
use fc_sync::protocol::{Credential, Submit};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CollabFile {
    /// The server this app connects to, `http(s)://host[:port]`.
    pub server: String,
    /// The address invite links carry, when it isn't the one this app uses (a server on this computer reached
    /// through a tunnel by everyone else).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_server: Option<String>,
    pub room: String,
    /// Proves who this device is: an invite token until the first welcome, then the member token it brings.
    pub credential: Credential,
    /// The name and cursor colour (`#RRGGBB`) the person chose.
    pub name: String,
    pub color: String,
    #[serde(default)]
    pub person: Option<PersonId>,
    /// The project folder the app had open before it switched to this one; "Leave" goes back there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opened_from: Option<PathBuf>,
    /// The highest `local_seq` this device has used in the room. A reopened replica numbers its next change past
    /// it: the room ignores a `local_seq` it already applied as a repeat.
    #[serde(default)]
    pub local_seq_floor: u64,
    /// Changes the server hasn't confirmed, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending: Vec<Submit>,
}

impl CollabFile {
    /// The address for invite links.
    pub fn link_server(&self) -> &str {
        self.public_server.as_deref().unwrap_or(&self.server)
    }

    /// The token files travel with (the member token; an invite token only before the first welcome).
    pub fn token(&self) -> &str {
        match &self.credential {
            Credential::Invite { token } | Credential::Member { token } | Credential::Session { token } => token,
        }
    }
}

pub fn path(root: &Path) -> PathBuf {
    root.join(REPLICA_FILE)
}

/// The file of `root`, or `None` when the folder isn't a replica (or the file can't be read).
pub fn load(root: &Path) -> Option<CollabFile> {
    let text = std::fs::read_to_string(path(root)).ok()?;
    match serde_json::from_str(&text) {
        Ok(file) => Some(file),
        Err(error) => {
            eprintln!("modde: {} is not readable: {error}", path(root).display());
            None
        }
    }
}

/// Writes the file next to a temporary one and renames it over.
pub fn save(root: &Path, file: &CollabFile) -> Result<(), String> {
    std::fs::create_dir_all(root).map_err(|error| format!("{}: {error}", root.display()))?;
    let target = path(root);
    let tmp = root.join(format!("{REPLICA_FILE}.tmp"));
    let json = serde_json::to_string_pretty(file).map_err(|error| error.to_string())?;
    std::fs::write(&tmp, json).map_err(|error| format!("{}: {error}", tmp.display()))?;
    std::fs::rename(&tmp, &target).map_err(|error| format!("{}: {error}", target.display()))
}

/// Where a room's copy lives: `<projects home>/Frankencanvas Shared/<server host>/<room>` next to the default
/// project folder, so it never sits inside another project.
pub fn replica_folder(server: &str, room: &str) -> PathBuf {
    let home = fc_core::project::default_root();
    let shared = home.with_file_name(format!("{} Shared", home.file_name().map_or("Frankencanvas".into(), |n| n.to_string_lossy())));
    shared.join(host_folder_name(server)).join(room)
}

/// A folder name for a server address: its host and port with anything but letters, digits and `-.` replaced.
fn host_folder_name(server: &str) -> String {
    let host = server.split_once("://").map_or(server, |(_, rest)| rest).split('/').next().unwrap_or("server");
    let name: String = host.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '.' { c } else { '_' }).collect();
    // `..` and hidden names never name a folder.
    let name = name.trim_start_matches('.').to_owned();
    if name.is_empty() { "server".to_owned() } else { name }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::command::Command;

    fn sample() -> CollabFile {
        CollabFile {
            server: "http://127.0.0.1:4000".into(),
            public_server: Some("https://x.trycloudflare.com".into()),
            room: "r1".into(),
            credential: Credential::Member { token: "m-1".into() },
            name: "Ana".into(),
            color: "#F25B02".into(),
            person: Some(PersonId(3)),
            opened_from: Some(PathBuf::from("/tmp/home")),
            local_seq_floor: 4,
            pending: vec![Submit {
                local_seq: 4,
                command: Command::BoardRename(fc_core::command::BoardRename { board: 1, name: "x".into() }),
                agent: Some("kiro".into()),
                at_ms: 9,
            }],
        }
    }

    #[test]
    fn the_file_round_trips_with_its_pending_changes_and_names_the_link_address() {
        let dir = tempfile::tempdir().unwrap();
        let file = sample();
        save(dir.path(), &file).unwrap();
        assert_eq!(load(dir.path()), Some(file.clone()));
        assert_eq!(file.link_server(), "https://x.trycloudflare.com");
        assert_eq!(file.token(), "m-1");
        assert_eq!(load(&dir.path().join("elsewhere")), None);
    }

    #[test]
    fn a_server_address_becomes_a_safe_folder_name() {
        assert_eq!(host_folder_name("http://127.0.0.1:4000"), "127.0.0.1_4000");
        assert_eq!(host_folder_name("https://a-b.trycloudflare.com/x"), "a-b.trycloudflare.com");
        assert_eq!(host_folder_name("https://../"), "server");
    }
}
