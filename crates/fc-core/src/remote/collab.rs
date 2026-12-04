//! Live collaboration over MCP (`docs/design/collab-server.md` §10, MCP parity): the requests the `collab_*` tools
//! send to a running app. They change who is in a room or where the app is connected, not the boards, so they are
//! not `Command`s: they follow the `history_undo` path (a live request) and are refused when the app isn't running.

use crate::access::Role;
use crate::ids::PersonId;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The file that marks a project folder as one app's copy of a live room (`collab-server.md` §4): the server, the
/// room, this device's member token and the changes the server hasn't confirmed. `fc-mcp` refuses to write a folder
/// that has it while the app isn't running, because the server would never see the change.
pub const REPLICA_FILE: &str = ".collab.json";

/// Where a live session is kept.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ShareServer {
    /// The server named by the `collab_server` preference or `FRANKENCANVAS_SERVER` when one is set, else this
    /// computer (`collab_host_start`).
    #[default]
    Default,
    /// modde.design, when it answers.
    ModdeDesign,
    /// A server started on this computer (and opened to the internet through `cloudflared` when it is installed).
    ThisComputer,
}

/// Share live: uploads a project to a new room and switches to the room's copy (Share › Start live session).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ShareStart {
    /// Where the room lives. Default: the configured server, else this computer.
    #[serde(default)]
    pub server: ShareServer,
    /// The project (a top-level board) to share. Default: the open board's project.
    #[serde(default)]
    pub project: Option<BoardId>,
}

/// Joins a room from its invite link (opening or pasting the link, then choosing a name and a colour).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CollabJoin {
    /// The invite link: `https://<server>/join/<room>?invite=...` (what Share copies) or
    /// `fc://join?server=...&room=...&invite=...`.
    pub link: String,
    /// The name others see. At most 64 characters.
    pub name: String,
    /// The cursor colour as `#RRGGBB`. Default: one picked from the name.
    #[serde(default)]
    pub color: Option<String>,
}

/// One live-collaboration request. Each is one `collab_*` tool.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum CollabRequest {
    /// `collab_share_start`: answers the invite link and the room.
    ShareStart(ShareStart),
    /// `collab_join`.
    Join(CollabJoin),
    /// `collab_leave`: leaves the room and goes back to the project the app had open before.
    Leave,
    /// `collab_status`: connection state, pending changes, last operation.
    Status,
    /// `collab_members_list`.
    MembersList,
    /// `collab_member_role_set` (owner only).
    MemberRoleSet { person: PersonId, role: Role },
    /// `collab_member_remove` (owner only).
    MemberRemove { person: PersonId },
    /// `collab_invite_link_create` (owner only): a link that joins with `role`. Answers the link.
    InviteLinkCreate { role: Role },
    /// `collab_invite_link_revoke` (owner only): turns the link for `role` off. Members who joined stay.
    InviteLinkRevoke { role: Role },
    /// `collab_presence_list`: who is online, on which board, doing what.
    PresenceList,
    /// `collab_host_start`: starts a server on this computer and, with `cloudflared` installed, a public tunnel.
    HostStart,
    /// `collab_host_stop`.
    HostStop,
}

impl CollabRequest {
    /// Whether the request changes the room or the app's connection (so "Let agents edit" off refuses it).
    pub fn changes_things(&self) -> bool {
        !matches!(self, CollabRequest::Status | CollabRequest::MembersList | CollabRequest::PresenceList)
    }
}
