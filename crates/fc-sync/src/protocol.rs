//! The messages between an app and a collaboration server (`docs/design/collab-server.md` §5).
//!
//! Transport: a WebSocket at `/rooms/<room>/ws`, one JSON message per text frame, tagged by `type`. Files travel
//! over plain HTTP next to it (`PUT` and `GET /rooms/<room>/assets/<hash>`), never inside these messages.
//!
//! Everything here comes from the network, so it is hostile until checked: sizes are capped by the constants
//! below, and a message that doesn't parse ends the connection with a [`Bye`]. Messages change only by adding
//! fields with `#[serde(default)]`, because an app and a server can run different versions (code-style 8.10);
//! anything bigger raises [`PROTOCOL_VERSION`].

use crate::id_space::{IdCursors, ReplicaId};
use fc_core::access::Role;
use fc_core::author::Stamp;
use fc_core::command::Command;
use fc_core::ids::PersonId;
use fc_core::math::V2;
use fc_core::model::Id;
use fc_core::workspace::{BoardId, Workspace};
use serde::{Deserialize, Serialize};

/// The protocol this build speaks. A server refuses a `hello` with another number.
pub const PROTOCOL_VERSION: u32 = 1;

/// Largest message either side accepts (bytes), except the snapshot in a [`Welcome`]. A page edit carries the whole
/// text, and the journal keeps at most 4 MB of commands, so 8 MB fits any one Command and still caps a hostile frame.
pub const MAX_MESSAGE_BYTES: usize = 8 * 1024 * 1024;
/// Largest [`Welcome`] (bytes): it can carry the room's whole workspace. A board of 1 000 cards is ~2 MB of JSON.
pub const MAX_WELCOME_BYTES: usize = 64 * 1024 * 1024;
/// Longest display name a member can give (characters).
pub const MAX_NAME_CHARS: usize = 64;
/// Items a presence message may list as selected; a bigger selection is sent as its first ones.
pub const MAX_PRESENCE_SELECTION: usize = 200;
/// Longest text an agent's presence may carry for what it is doing (characters).
pub const MAX_DOING_CHARS: usize = 200;
/// Fewest time between two presence messages from one member that the server relays (collab-server.md §12). The app
/// sends at most this often; the server drops the rest.
pub const PRESENCE_INTERVAL: std::time::Duration = std::time::Duration::from_millis(50);
/// The server sends [`ServerMessage::StateHash`] every this many operations.
pub const HASH_EVERY_OPS: u64 = 500;
/// The server rewrites its snapshot and truncates its operation log every this many operations.
pub const SNAPSHOT_EVERY_OPS: u64 = 1_000;
/// Submits one connection may have waiting at the server before it is closed with [`ByeReason::BadMessage`].
pub const MAX_QUEUED_SUBMITS: usize = 256;
/// Why the room refuses every submit that follows a refused one, until the replica sends [`ClientMessage::Resync`].
pub const EARLIER_REFUSED: &str = "earlier change refused";

// ------------------------------------------------------------------ server facts

/// What `GET /.well-known/modde` answers, so the app can show the server's name and what it supports before joining.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ServerInfo {
    /// Shown in the Share window ("modde.design", "Studio server").
    pub name: String,
    pub protocol: u32,
    /// The `fc_core` workspace file version the server's rooms are in.
    pub workspace_version: u32,
    pub capabilities: Capabilities,
}

/// What a server offers. The app shows or hides features from these flags, never from the server's name, so one
/// app serves the open server and modde.design alike.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capabilities {
    /// Sign-in with an account, the same identity on every device. Off: invite links and a token per device.
    #[serde(default)]
    pub accounts: bool,
    /// Invites sent by email (DR10.2.1).
    #[serde(default)]
    pub email_invites: bool,
    /// Read-only links that open without the app (DR10.4); needs the web view.
    #[serde(default)]
    pub public_links: bool,
    /// Teams in Settings › Team.
    #[serde(default)]
    pub teams: bool,
    /// Notifications by email or push (DR10.7).
    #[serde(default)]
    pub notifications: bool,
    /// Members a room can have at once.
    pub max_members: u32,
    /// Bytes a room may hold, its files included.
    pub max_room_bytes: u64,
    /// Bytes one file may have.
    pub max_asset_bytes: u64,
}

impl Capabilities {
    /// What the open self-hosted server offers by default (collab-server.md §11; the numbers are config flags).
    pub fn self_hosted() -> Capabilities {
        Capabilities {
            accounts: false,
            email_invites: false,
            public_links: false,
            teams: false,
            notifications: false,
            max_members: 10,
            max_room_bytes: 2 * 1024 * 1024 * 1024,
            max_asset_bytes: 500 * 1024 * 1024,
        }
    }
}

// ------------------------------------------------------------------ HTTP bodies

/// The body of `POST /rooms`: the project that becomes a room. The request carries `Authorization: Bearer <admin token>`
/// (the server's, which the app that started it knows). Its assets are uploaded afterwards with the owner's member
/// token (`PUT /rooms/<room>/assets/<asset id>`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CreateRoom {
    pub workspace: Workspace,
    /// The owner's name in the room's people list. At most [`MAX_NAME_CHARS`].
    #[serde(default)]
    pub owner_name: Option<String>,
}

/// The answer to `POST /rooms`: the owner is already a member, so their first WebSocket `hello` uses
/// `Credential::Member { token: member_token }`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreatedRoom {
    pub room: String,
    pub member_token: String,
    pub person: PersonId,
    pub replica: ReplicaId,
}

/// What the server prints as the first line of its standard output once it listens (one JSON object, then a newline;
/// everything else it says goes to standard error). The app that started it reads this line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listening {
    /// Always `"listening"`.
    pub event: String,
    /// Where the server answers on this computer, e.g. `http://127.0.0.1:41233` (no trailing slash).
    pub url: String,
    pub port: u16,
    /// The address people outside should use (`--public-url`), if the server was told one.
    #[serde(default)]
    pub public_url: Option<String>,
    /// The admin token, only when the server made one up because it wasn't given one.
    #[serde(default)]
    pub admin_token: Option<String>,
    pub protocol: u32,
}

// ------------------------------------------------------------------ app → server

/// How a member proves who they are in `hello`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Credential {
    /// The token of an invite link: first join on this device.
    Invite { token: String },
    /// The token the server handed this device when it first joined.
    Member { token: String },
    /// A signed-in session (servers with `accounts`).
    Session { token: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[expect(clippy::large_enum_variant, reason = "submits are most of the traffic; a box would add an allocation")]
pub enum ClientMessage {
    Hello(Hello),
    Submit(Submit),
    /// The gesture or the agent's turn is over.
    Checkpoint,
    Presence(Presence),
    Admin(RoomAdmin),
    /// "I saw that submit `acknowledged` was refused and dropped what followed it": the room accepts this replica's
    /// submits again. See [`crate::room::Room::resync`]. Added after protocol 1's first draft; older servers ignore it.
    Resync { acknowledged: u64 },
}

impl ClientMessage {
    /// Checks a parsed message from the network and trims what is too long, so the rest of the server can trust it.
    /// Names are cleaned with [`clean_name`]; a presence selection is cut to [`MAX_PRESENCE_SELECTION`].
    pub fn validate(&mut self) -> Result<(), String> {
        match self {
            ClientMessage::Hello(hello) => {
                if let Some(name) = hello.name.take() {
                    hello.name = clean_name(&name);
                }
            }
            ClientMessage::Submit(submit) => {
                if let Some(agent) = submit.agent.take() {
                    submit.agent = Some(clean_name(&agent).ok_or("the agent's name is empty")?);
                }
            }
            ClientMessage::Presence(presence) => {
                presence.selection.truncate(MAX_PRESENCE_SELECTION);
                if let Activity::Agent { client, doing } = &mut presence.activity {
                    *client = clean_name(client).unwrap_or_default();
                    *doing = doing.chars().filter(|c| !c.is_control()).take(MAX_DOING_CHARS).collect();
                }
            }
            ClientMessage::Checkpoint | ClientMessage::Admin(_) | ClientMessage::Resync { .. } => {}
        }
        Ok(())
    }
}

/// A display name from the network: control characters removed, trimmed, at most [`MAX_NAME_CHARS`]. `None` if
/// nothing is left.
pub fn clean_name(raw: &str) -> Option<String> {
    let kept: String = raw.chars().filter(|c| !c.is_control()).collect();
    let name: String = kept.trim().chars().take(MAX_NAME_CHARS).collect();
    let name = name.trim_end().to_owned();
    (!name.is_empty()).then_some(name)
}

/// The first message on a connection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hello {
    pub protocol: u32,
    /// The app's version, for "update the app" messages.
    pub app_version: String,
    pub credential: Credential,
    /// The last operation this replica has, to get only what it missed. `None` asks for the whole room.
    #[serde(default)]
    pub since_seq: Option<u64>,
    /// The name others see, on first join. At most [`MAX_NAME_CHARS`].
    #[serde(default)]
    pub name: Option<String>,
}

/// One Command to apply in the room.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Submit {
    /// This replica's own count of its submits, so the echo and a refusal can name the submit they answer.
    pub local_seq: u64,
    pub command: Command,
    /// Set when an agent sent it through this member's app (`clientInfo.name` of MCP).
    #[serde(default)]
    pub agent: Option<String>,
    /// When the member made the change, by their clock. The server keeps it if it is close to its own clock, so the
    /// replica's early copy carries the same time as the room's (only shown as "edited 5 min ago", never ordered by).
    pub at_ms: u64,
}

/// Where a member is and what they are doing. Never stored: the server only relays it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Presence {
    #[serde(default)]
    pub board: Option<BoardId>,
    /// Pointer position in world units on `board`.
    #[serde(default)]
    pub cursor: Option<V2>,
    /// Selected items on `board`, at most [`MAX_PRESENCE_SELECTION`].
    #[serde(default)]
    pub selection: Vec<Id>,
    /// What part of the board they see, in world units.
    #[serde(default)]
    pub viewport: Option<Viewport>,
    #[serde(default)]
    pub activity: Activity,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Viewport {
    pub min: V2,
    pub max: V2,
}

/// What a member is doing, so others see a clash coming (two people typing in the same note).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Activity {
    #[default]
    Idle,
    Editing { item: Id },
    Dragging,
    /// An agent working for this member, and what it says it is doing.
    Agent { client: String, doing: String },
}

/// Changes to who is in the room. Not Commands: they change the server's member list, not the boards.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum RoomAdmin {
    /// Makes an invite link with a role. Only one link per role is active; making another revokes the old one.
    InviteLinkCreate { role: Role },
    InviteLinkRevoke { role: Role },
    MemberRoleSet { person: PersonId, role: Role },
    MemberRemove { person: PersonId },
}

// ------------------------------------------------------------------ server → app

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[expect(clippy::large_enum_variant, reason = "operations are most of the traffic; a box adds an allocation")]
pub enum ServerMessage {
    Welcome(Box<Welcome>),
    Op(SequencedOp),
    Reject(Reject),
    Presence { replica: ReplicaId, person: PersonId, presence: Presence },
    Members { members: Vec<MemberInfo> },
    /// The room's [`crate::state_hash`] after operation `seq`. A replica whose copy differs asks for the room again.
    StateHash { seq: u64, hash: String },
    /// The answer to a [`RoomAdmin`] that made an invite link.
    InviteLink { role: Role, token: String },
    /// An [`RoomAdmin`] the server refused (not the owner, no such member, the last owner can't be demoted...).
    AdminRefused { message: String },
    Bye(Bye),
}

/// You are in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Welcome {
    pub replica: ReplicaId,
    /// You, in the room's people list.
    pub person: PersonId,
    pub role: Role,
    /// The last operation of the room.
    pub seq: u64,
    /// Present on first join: keep it to come back as the same member.
    #[serde(default)]
    pub member_token: Option<String>,
    pub members: Vec<MemberInfo>,
    pub capabilities: Capabilities,
    pub start: WelcomeStart,
    /// The highest `local_seq` of this replica that the room has applied. After a [`WelcomeStart::Snapshot`] the
    /// replica calls [`crate::replica::Replica::drop_applied`] with it after every welcome (before `reset` when there
    /// is a snapshot), so a submit the room already has is not applied twice and a restarted app keeps counting
    /// its `local_seq` from where the room last saw it.
    #[serde(default)]
    pub applied_local_seq: u64,
}

/// How the replica catches up.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WelcomeStart {
    /// The whole room as of `seq`. Both fields travel as JSON text inside the message: serde reads an internally
    /// tagged enum through a buffer in which map keys are strings, and a workspace's maps are keyed by numbers.
    Snapshot {
        #[serde(with = "json_string")]
        workspace: Box<Workspace>,
        #[serde(with = "json_string")]
        cursors: IdCursors,
    },
    /// The operations after the replica's `since_seq`, up to `seq`.
    Ops { ops: Vec<SequencedOp> },
}

/// One applied operation, in the room's order. Sent to everyone, its sender included (the echo).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SequencedOp {
    pub seq: u64,
    /// Whose id range the Command created ids in.
    pub replica: ReplicaId,
    /// The sender's `Submit::local_seq`; `None` for the server's own changes.
    #[serde(default)]
    pub local_seq: Option<u64>,
    /// Who and when, written by the server.
    pub stamp: Stamp,
    pub command: Command,
}

/// A submit the room refused. Nothing changed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reject {
    pub local_seq: u64,
    /// For the person and the agent: "board 12 does not exist", "a viewer can't edit this room".
    pub reason: String,
    /// The room had already applied this submit (a replica sent it again after a reconnect). Nothing is wrong: the
    /// replica drops only this pending submit, and the operation reaches it in order. The server doesn't send these.
    #[serde(default)]
    pub duplicate: bool,
}

impl Reject {
    pub fn new(local_seq: u64, reason: impl Into<String>) -> Reject {
        Reject { local_seq, reason: reason.into(), duplicate: false }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberInfo {
    pub person: PersonId,
    pub name: String,
    pub role: Role,
    pub is_online: bool,
}

/// The server is closing the connection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bye {
    pub reason: ByeReason,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ByeReason {
    /// The app speaks another protocol: `message` says which version to get.
    UpdateTheApp,
    /// The credential is wrong, revoked or expired.
    NotAllowed,
    Removed,
    RoomDeleted,
    RoomFull,
    ServerStopping,
    /// A message didn't parse, was too big, or came too fast.
    BadMessage,
    /// The same member connected again (another window or a reconnect): this older connection is closed.
    Replaced,
}

/// A value that travels as a string holding its own JSON (see [`WelcomeStart::Snapshot`]).
mod json_string {
    use serde::de::{DeserializeOwned, Error as _};
    use serde::ser::Error as _;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<T: Serialize, S: Serializer>(value: &T, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&serde_json::to_string(value).map_err(S::Error::custom)?)
    }

    pub fn deserialize<'de, T: DeserializeOwned, D: Deserializer<'de>>(deserializer: D) -> Result<T, D::Error> {
        let text = String::deserialize(deserializer)?;
        serde_json::from_str(&text).map_err(D::Error::custom)
    }
}

/// Reads one message from an app: size-checked, parsed and validated (see [`ClientMessage::validate`]).
pub fn parse_client(text: &str) -> Result<ClientMessage, String> {
    let mut message: ClientMessage = parse(text, MAX_MESSAGE_BYTES)?;
    message.validate()?;
    Ok(message)
}

/// Reads a message from the network: refuses one bigger than `max_bytes` before parsing it.
pub fn parse<T: serde::de::DeserializeOwned>(text: &str, max_bytes: usize) -> Result<T, String> {
    if text.len() > max_bytes {
        return Err(format!("message of {} bytes is over the limit of {max_bytes}", text.len()));
    }
    serde_json::from_str(text).map_err(|error| format!("message doesn't parse: {error}"))
}

/// Writes a message for the network.
pub fn to_text<T: Serialize>(message: &T) -> String {
    serde_json::to_string(message).expect("protocol messages are always serializable")
}
