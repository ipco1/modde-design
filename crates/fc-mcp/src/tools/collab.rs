//! Live collaboration over MCP (collab-server.md §10, MCP parity): every button of the Share window as a tool. Live
//! mode only: they run in the app, which owns the connection. The ones that take the network (start, join, host,
//! invite links) answer once the app says it is done, polling `collab_status` for up to [`WAIT`].

use super::{Desc, NoArgs, Tool, parse};
use crate::Server;
use fc_core::access::Role;
use fc_core::ids::PersonId;
use fc_core::remote::{CollabJoin, CollabRequest, Request, ShareStart, ViewCommand};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// How long a tool waits for the network work it started.
const WAIT: Duration = Duration::from_secs(120);
const POLL_EVERY: Duration = Duration::from_millis(250);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MemberRoleSet {
    /// The member (`collab_members_list`).
    pub person: PersonId,
    pub role: Role,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MemberRemove {
    pub person: PersonId,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct InviteRole {
    /// What the link lets people do: `editor`, `commenter` or `viewer`.
    pub role: Role,
}

fn request(server: &mut Server, request: CollabRequest) -> Result<Value, String> {
    server.live_only(&Request::View { view: ViewCommand::Collab(request) })
}

fn status(server: &mut Server) -> Result<Value, String> {
    request(server, CollabRequest::Status)
}

/// Polls `collab_status` until `done` says something, or [`WAIT`] runs out.
fn wait_for(server: &mut Server, what: &str, mut done: impl FnMut(&Value) -> Option<Result<Value, String>>) -> Result<Value, String> {
    let deadline = Instant::now() + WAIT;
    loop {
        let current = status(server)?;
        if let Some(result) = done(&current) {
            return result;
        }
        if Instant::now() > deadline {
            return Err(format!("timed out waiting for {what}; `collab_status` shows where it is"));
        }
        std::thread::sleep(POLL_EVERY);
    }
}

/// The error a start or a join ended with, if the status says so.
fn failure(status: &Value, part: &str) -> Option<String> {
    status[part]["error"].as_str().map(str::to_owned)
}

fn live_ready(status: &Value) -> Option<Result<Value, String>> {
    (status["state"] == "live" && status["connected"] == true).then(|| Ok(status.clone()))
}

fn share_start(server: &mut Server, args: Value) -> Result<Value, String> {
    let start = parse::<ShareStart>(args)?;
    request(server, CollabRequest::ShareStart(start))?;
    wait_for(server, "the live session to start", |status| {
        failure(status, "share").map(Err).or_else(|| live_ready(status))
    })
}

fn join(server: &mut Server, args: Value) -> Result<Value, String> {
    let join = parse::<CollabJoin>(args)?;
    request(server, CollabRequest::Join(join))?;
    wait_for(server, "joining", |status| failure(status, "join").map(Err).or_else(|| live_ready(status)))
}

fn host_start(server: &mut Server, _: Value) -> Result<Value, String> {
    request(server, CollabRequest::HostStart)?;
    wait_for(server, "the server on this computer", |status| {
        if let Some(error) = status["hosting"]["error"].as_str() {
            return Some(Err(error.to_owned()));
        }
        (status["hosting"]["running"] == true).then(|| Ok(status["hosting"].clone()))
    })
}

fn invite_link_create(server: &mut Server, args: Value) -> Result<Value, String> {
    let InviteRole { role } = parse::<InviteRole>(args)?;
    let answer = request(server, CollabRequest::InviteLinkCreate { role })?;
    let previous = answer["previous_link"].as_str().map(str::to_owned);
    let key = serde_json::to_value(role).map_err(|error| error.to_string())?;
    let key = key.as_str().unwrap_or_default().to_owned();
    wait_for(server, "the invite link", |status| {
        let link = status["invite_links"][&key].as_str()?;
        (Some(link) != previous.as_deref()).then(|| Ok(json!({ "role": key, "link": link })))
    })
}

fn simple(server: &mut Server, request_: CollabRequest) -> Result<Value, String> {
    request(server, request_)
}

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "collab_share_start",
            desc: Desc::Schema(
                "Live mode only: Share live › Start live session. Uploads the project to a new room, switches the app to the room's copy and answers the status (the invite link is `collab_invite_link_create`).",
            ),
            schema: || schemars::schema_for!(ShareStart),
            run: share_start,
        },
        Tool {
            name: "collab_join",
            desc: Desc::Schema("Live mode only: joins a live room from its invite link (`https://<server>/join/...` or `fc://join?...`) with a name."),
            schema: || schemars::schema_for!(CollabJoin),
            run: join,
        },
        Tool {
            name: "collab_leave",
            desc: Desc::Schema("Live mode only: leaves the live session and goes back to the project the app had open."),
            schema: || schemars::schema_for!(NoArgs),
            run: |server, _| simple(server, CollabRequest::Leave),
        },
        Tool {
            name: "collab_status",
            desc: Desc::Schema(
                "Live mode only: the live session's state: connection, changes waiting for the server, last operation, invite links, hosting.",
            ),
            schema: || schemars::schema_for!(NoArgs),
            run: |server, _| status(server),
        },
        Tool {
            name: "collab_members_list",
            desc: Desc::Schema("Live mode only: who has access to the live room, with their role and whether they are online."),
            schema: || schemars::schema_for!(NoArgs),
            run: |server, _| simple(server, CollabRequest::MembersList),
        },
        Tool {
            name: "collab_member_role_set",
            desc: Desc::Schema("Live mode only, owner only: changes what a member of the live room can do."),
            schema: || schemars::schema_for!(MemberRoleSet),
            run: |server, args| {
                let MemberRoleSet { person, role } = parse(args)?;
                simple(server, CollabRequest::MemberRoleSet { person, role })
            },
        },
        Tool {
            name: "collab_member_remove",
            desc: Desc::Schema("Live mode only, owner only: removes a member from the live room."),
            schema: || schemars::schema_for!(MemberRemove),
            run: |server, args| {
                let MemberRemove { person } = parse(args)?;
                simple(server, CollabRequest::MemberRemove { person })
            },
        },
        Tool {
            name: "collab_invite_link_create",
            desc: Desc::Schema(
                "Live mode only, owner only: makes the invite link for a role (a new one replaces the old one) and answers it.",
            ),
            schema: || schemars::schema_for!(InviteRole),
            run: invite_link_create,
        },
        Tool {
            name: "collab_invite_link_revoke",
            desc: Desc::Schema("Live mode only, owner only: turns the invite link of a role off. Members who joined stay."),
            schema: || schemars::schema_for!(InviteRole),
            run: |server, args| {
                let InviteRole { role } = parse(args)?;
                simple(server, CollabRequest::InviteLinkRevoke { role })
            },
        },
        Tool {
            name: "collab_presence_list",
            desc: Desc::Schema("Live mode only: who is in the live room right now, on which board, doing what."),
            schema: || schemars::schema_for!(NoArgs),
            run: |server, _| simple(server, CollabRequest::PresenceList),
        },
        Tool {
            name: "collab_host_start",
            desc: Desc::Schema(
                "Live mode only: Host on this computer. Starts a server here and, with `cloudflared` installed, a public tunnel; answers where it listens.",
            ),
            schema: || schemars::schema_for!(NoArgs),
            run: host_start,
        },
        Tool {
            name: "collab_host_stop",
            desc: Desc::Schema("Live mode only: stops the server and the tunnel this app started."),
            schema: || schemars::schema_for!(NoArgs),
            run: |server, _| simple(server, CollabRequest::HostStop),
        },
    ]
}
