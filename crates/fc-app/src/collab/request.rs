//! The `collab_*` MCP tools, app side (MCP parity): every button of the Share window as a request. They run on the
//! UI thread like `history_undo`. Anything that takes the network (start, join, host) answers at once and goes on
//! in the background; the tool polls `Status` for the end of it.

use super::engine::ToWorker;
use super::ui::{self, Stage};
use super::{leave, presence};
use crate::app::FrankApp;
use eframe::egui;
use fc_core::access::Role;
use fc_core::remote::CollabRequest;
use fc_sync::protocol::RoomAdmin;
use serde_json::{Value, json};
use std::time::Instant;

fn role_name(role: Role) -> &'static str {
    match role {
        Role::Owner => "owner",
        Role::Editor => "editor",
        Role::Commenter => "commenter",
        Role::Viewer => "viewer",
    }
}

pub fn handle_request(app: &mut FrankApp, ctx: &egui::Context, request: CollabRequest) -> Result<Value, String> {
    match request {
        CollabRequest::Status => Ok(status(app)),
        CollabRequest::ShareStart(start) => {
            ui::begin_share(app, ctx, start)?;
            Ok(json!({ "started": true, "next": "poll collab_status until state is live, or share.error is set" }))
        }
        CollabRequest::Join(join) => {
            let Some(link) = fc_core::deep_link::JoinLink::parse_pasted(&join.link) else {
                return Err("expected an invite link like https://<server>/join/<room>?invite=... or fc://join?..."
                    .to_owned());
            };
            ui::begin_join(app, ctx, link, join.name, join.color)?;
            Ok(json!({ "started": true, "next": "poll collab_status until state is live, or join.error is set" }))
        }
        CollabRequest::Leave => leave(app).map(|()| json!({ "left": true })),
        CollabRequest::MembersList => {
            let session = app.collab.session().ok_or(NOT_IN_ROOM)?;
            let info = super::shared::lock(&session.shared.info);
            Ok(json!({ "you": info.person, "role": info.role.map(role_name), "members": info.members.iter().map(member).collect::<Vec<_>>() }))
        }
        CollabRequest::MemberRoleSet { person, role } => admin(app, RoomAdmin::MemberRoleSet { person, role }),
        CollabRequest::MemberRemove { person } => admin(app, RoomAdmin::MemberRemove { person }),
        CollabRequest::InviteLinkCreate { role } => {
            let previous = app.collab.session().and_then(|session| session.invite_link(role));
            admin(app, RoomAdmin::InviteLinkCreate { role })?;
            Ok(json!({ "requested": true, "previous_link": previous, "next": "poll collab_status for invite_links" }))
        }
        CollabRequest::InviteLinkRevoke { role } => {
            let session = app.collab.session().ok_or(NOT_IN_ROOM)?;
            super::shared::lock(&session.shared.info).invites.remove(&role);
            admin(app, RoomAdmin::InviteLinkRevoke { role })
        }
        CollabRequest::PresenceList => {
            let session = app.collab.session().ok_or(NOT_IN_ROOM)?;
            let info = super::shared::lock(&session.shared.info);
            let now = Instant::now();
            let list: Vec<Value> = info
                .presence
                .values()
                .map(|seen| {
                    let name = info.members.iter().find(|m| m.person == seen.person).map(|m| m.name.clone());
                    let mut entry = presence::describe(&seen.presence);
                    entry["person"] = json!(seen.person);
                    entry["name"] = json!(name);
                    entry["seconds_ago"] = json!(now.saturating_duration_since(seen.at).as_secs());
                    entry
                })
                .collect();
            Ok(json!({ "presence": list }))
        }
        CollabRequest::HostStart => {
            ui::begin_host(app, ctx)?;
            Ok(json!({ "started": true, "next": "poll collab_status until hosting.running is true" }))
        }
        CollabRequest::HostStop => {
            if app.collab.share.is_busy() {
                return Err("a live session is starting; wait for it".to_owned());
            }
            let was_hosting = app.collab.host.take().is_some();
            Ok(json!({ "stopped": was_hosting }))
        }
    }
}

const NOT_IN_ROOM: &str = "this window is not in a live session";

fn admin(app: &mut FrankApp, admin: RoomAdmin) -> Result<Value, String> {
    let session = app.collab.session().ok_or(NOT_IN_ROOM)?;
    let role = super::shared::lock(&session.shared.info).role;
    if !role.is_some_and(Role::manages_members) {
        return Err("only the owner of the room can change who has access".to_owned());
    }
    session.send(ToWorker::Admin(admin));
    Ok(json!({ "requested": true }))
}

fn member(member: &fc_sync::protocol::MemberInfo) -> Value {
    json!({ "person": member.person, "name": member.name, "role": role_name(member.role), "online": member.is_online })
}

/// What `collab_status` answers.
fn status(app: &FrankApp) -> Value {
    let share = &app.collab.share;
    let hosting = match &app.collab.host {
        Some(host) => json!({ "running": true, "local_url": host.local_url, "public_url": host.public_url, "is_public": host.is_public }),
        None => json!({ "running": false, "starting": share.hosting.is_some(), "error": share.host_error }),
    };
    let stage = match &share.stage {
        Stage::Idle => "idle",
        Stage::StartingHost { .. } => "starting_host",
        Stage::Uploading { .. } => "uploading",
        Stage::Failed(_) => "failed",
    };
    let share_json = json!({
        "stage": stage,
        "progress": share.progress_text(),
        "error": if let Stage::Failed(error) = &share.stage { Some(error.clone()) } else { None },
    });
    let join = json!({ "joining": app.collab.join.is_running(), "error": app.collab.join.error });
    let Some(session) = app.collab.session() else {
        return json!({ "state": "none", "hosting": hosting, "share": share_json, "join": join });
    };
    let sync = session.shared.status(Instant::now());
    let info = super::shared::lock(&session.shared.info);
    let links: serde_json::Map<String, Value> = info
        .invites
        .keys()
        .filter_map(|role| session.invite_link(*role).map(|link| (role_name(*role).to_owned(), json!(link))))
        .collect();
    json!({
        "state": "live",
        "sync": sync.label().to_lowercase(),
        "detail": sync.detail(),
        "connected": info.is_connected,
        "room": session.file.room,
        "server": session.file.server,
        "role": info.role.map(role_name),
        "pending": info.pending,
        "files_waiting": info.files_waiting,
        "seq": info.seq,
        "members": info.members.len(),
        "invite_links": links,
        "hosting": hosting,
        "share": share_json,
        "join": join,
    })
}
