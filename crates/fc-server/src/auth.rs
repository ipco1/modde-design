//! Who is allowed in (collab-server.md §3 and §7): the `Auth` plug-in.
//!
//! `Auth` turns what a member sends in `hello` into an identity, and makes and revokes invite links. The room, not
//! `Auth`, keeps each member's person, replica and role. So the open server and modde.design differ only here:
//! [`InviteAuth`] checks invite and member tokens; modde.design's own `Auth` checks a signed-in session.
//!
//! Tokens are random 256-bit values shown once and stored only as a blake3 hash.

use fc_core::access::Role;
use fc_sync::protocol::Credential;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

/// Why a credential was refused. The text is shown to the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthError(pub String);

/// Who a credential belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Identity {
    /// A device or account that joined before. `key` is what the room's member list stores for it (a hash, never
    /// the token itself).
    Member { key: String },
    /// A valid invite link: the person may join with this role.
    Invited { role: Role },
}

/// The credential a device gets when it joins by invite.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewMember {
    /// What the room's member list stores (`Identity::Member { key }` for the next `hello`).
    pub key: String,
    /// What the device keeps and sends next time. `None` when sign-in is the credential (modde.design).
    pub token: Option<String>,
}

pub trait Auth: Send + Sync + 'static {
    fn identify(&self, room: &str, credential: &Credential) -> Result<Identity, AuthError>;
    /// A credential for a device that just joined by invite.
    fn new_member(&self) -> NewMember;
    /// Makes the room's invite link for `role`, replacing the old one. Returns the token to put in the link.
    fn invite_create(&self, room: &str, role: Role) -> Result<String, AuthError>;
    fn invite_revoke(&self, room: &str, role: Role) -> Result<(), AuthError>;
    /// The room was deleted: forget its invites.
    fn room_removed(&self, room: &str);
}

/// 32 random bytes as 64 hex characters.
pub fn random_token() -> String {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).expect("the operating system has randomness");
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn hash_token(token: &str) -> String {
    blake3::hash(token.as_bytes()).to_hex().to_string()
}

/// Invite links with a role, and a member token per device. Invites are kept in `<data>/auth.json`.
pub struct InviteAuth {
    path: PathBuf,
    invites: Mutex<AuthFile>,
}

#[derive(Default, Serialize, Deserialize)]
struct AuthFile {
    /// Per room, the hash of the active invite token of each role.
    #[serde(default)]
    rooms: BTreeMap<String, Vec<InviteRecord>>,
}

#[derive(Clone, Serialize, Deserialize)]
struct InviteRecord {
    role: Role,
    token_hash: String,
}

impl InviteAuth {
    pub fn open(path: PathBuf) -> std::io::Result<InviteAuth> {
        let file = match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, format!("{}: {error}", path.display())))?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => AuthFile::default(),
            Err(error) => return Err(error),
        };
        Ok(InviteAuth { path, invites: Mutex::new(file) })
    }

    fn save(&self, file: &AuthFile) -> Result<(), AuthError> {
        let write = || -> std::io::Result<()> {
            let tmp = self.path.with_extension("json.tmp");
            let mut out = std::fs::File::create(&tmp)?;
            std::io::Write::write_all(&mut out, &serde_json::to_vec_pretty(file).expect("auth file serializes"))?;
            out.sync_all()?;
            std::fs::rename(&tmp, &self.path)
        };
        write().map_err(|error| AuthError(format!("the invite list could not be saved: {error}")))
    }
}

impl Auth for InviteAuth {
    fn identify(&self, room: &str, credential: &Credential) -> Result<Identity, AuthError> {
        match credential {
            Credential::Member { token } => Ok(Identity::Member { key: hash_token(token) }),
            Credential::Invite { token } => {
                let hash = hash_token(token);
                let file = self.invites.lock().expect("auth lock");
                let invite = file.rooms.get(room).and_then(|invites| invites.iter().find(|invite| invite.token_hash == hash));
                invite.map(|invite| Identity::Invited { role: invite.role }).ok_or_else(|| AuthError("this invite link is no longer valid".into()))
            }
            Credential::Session { .. } => Err(AuthError("this server has no accounts; use an invite link".into())),
        }
    }

    fn new_member(&self) -> NewMember {
        let token = random_token();
        NewMember { key: hash_token(&token), token: Some(token) }
    }

    fn invite_create(&self, room: &str, role: Role) -> Result<String, AuthError> {
        let token = random_token();
        let mut file = self.invites.lock().expect("auth lock");
        let invites = file.rooms.entry(room.to_owned()).or_default();
        invites.retain(|invite| invite.role != role);
        invites.push(InviteRecord { role, token_hash: hash_token(&token) });
        self.save(&file)?;
        Ok(token)
    }

    fn invite_revoke(&self, room: &str, role: Role) -> Result<(), AuthError> {
        let mut file = self.invites.lock().expect("auth lock");
        if let Some(invites) = file.rooms.get_mut(room) {
            invites.retain(|invite| invite.role != role);
        }
        self.save(&file)
    }

    fn room_removed(&self, room: &str) {
        let mut file = self.invites.lock().expect("auth lock");
        if file.rooms.remove(room).is_some() {
            let _ = self.save(&file);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn auth() -> (tempfile::TempDir, InviteAuth) {
        let dir = tempfile::tempdir().unwrap();
        let auth = InviteAuth::open(dir.path().join("auth.json")).unwrap();
        (dir, auth)
    }

    #[test]
    fn an_invite_carries_its_role_and_a_new_one_replaces_the_old() {
        let (_dir, auth) = auth();
        let first = auth.invite_create("room1", Role::Editor).unwrap();
        let invite = |token: &str| auth.identify("room1", &Credential::Invite { token: token.to_owned() });
        assert_eq!(invite(&first), Ok(Identity::Invited { role: Role::Editor }));
        let second = auth.invite_create("room1", Role::Editor).unwrap();
        assert!(invite(&first).is_err());
        assert!(invite(&second).is_ok());
        assert!(auth.identify("room2", &Credential::Invite { token: second.clone() }).is_err(), "a token is for one room");
        auth.invite_revoke("room1", Role::Editor).unwrap();
        assert!(invite(&second).is_err());
    }

    #[test]
    fn only_hashes_are_stored_and_they_survive_a_restart() {
        let (dir, auth) = auth();
        let token = auth.invite_create("room1", Role::Viewer).unwrap();
        let saved = std::fs::read_to_string(dir.path().join("auth.json")).unwrap();
        assert!(!saved.contains(&token));
        let reopened = InviteAuth::open(dir.path().join("auth.json")).unwrap();
        assert!(reopened.identify("room1", &Credential::Invite { token }).is_ok());
    }

    #[test]
    fn a_member_token_maps_to_the_key_the_room_stored() {
        let (_dir, auth) = auth();
        let member = auth.new_member();
        let token = member.token.clone().unwrap();
        assert_eq!(auth.identify("room1", &Credential::Member { token }), Ok(Identity::Member { key: member.key }));
        assert!(auth.identify("room1", &Credential::Session { token: "x".into() }).is_err());
    }
}
