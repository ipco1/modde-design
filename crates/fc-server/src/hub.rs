//! The rooms this server holds: loads them when someone first asks, makes new ones.

use crate::auth::random_token;
use crate::room_task::{self, Env, RoomCmd, RoomHandle};
use crate::store::{MemberRecord, RoomState, valid_room_id};
use axum::http::StatusCode;
use fc_core::access::Role;
use fc_core::author::unix_ms_now;
use fc_sync::protocol::{CreatedRoom, Credential, clean_name};
use fc_sync::room::Room;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{Mutex, oneshot};

/// A refusal with the HTTP status to answer. The text is shown to the person.
#[derive(Debug)]
pub struct ApiError(pub StatusCode, pub String);

impl ApiError {
    pub fn new(status: StatusCode, message: impl Into<String>) -> ApiError {
        ApiError(status, message.into())
    }

    fn internal(error: impl std::fmt::Display) -> ApiError {
        eprintln!("internal error: {error}");
        ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "the server could not do that")
    }
}

pub struct Hub {
    pub env: Arc<Env>,
    rooms: Mutex<HashMap<String, RoomHandle>>,
}

impl Hub {
    pub fn new(env: Arc<Env>) -> Hub {
        Hub { env, rooms: Mutex::new(HashMap::new()) }
    }

    /// The room with this id, read from the store the first time. `None` if there is no such room.
    pub async fn room(&self, id: &str) -> Result<Option<RoomHandle>, ApiError> {
        if !valid_room_id(id) {
            return Ok(None);
        }
        let mut rooms = self.rooms.lock().await;
        if let Some(handle) = rooms.get(id).filter(|handle| !handle.tx.is_closed()) {
            return Ok(Some(handle.clone()));
        }
        let (store, room_id) = (self.env.store.clone(), id.to_owned());
        let loaded = tokio::task::spawn_blocking(move || store.load(&room_id)).await.map_err(ApiError::internal)?.map_err(ApiError::internal)?;
        let Some(loaded) = loaded else { return Ok(None) };
        let handle = room_task::spawn(id.to_owned(), loaded, self.env.clone()).map_err(ApiError::internal)?;
        rooms.insert(id.to_owned(), handle.clone());
        Ok(Some(handle))
    }

    /// Makes a room out of a project. The owner is its first member.
    pub async fn create_room(&self, workspace: fc_core::workspace::Workspace, owner_name: Option<&str>) -> Result<CreatedRoom, ApiError> {
        let store = self.env.store.clone();
        let existing = tokio::task::spawn_blocking(move || store.list()).await.map_err(ApiError::internal)?.map_err(ApiError::internal)?;
        if existing.len() >= self.env.max_rooms {
            return Err(ApiError::new(StatusCode::INSUFFICIENT_STORAGE, "this server holds as many rooms as it is set to allow"));
        }
        let mut room = Room::new(workspace).map_err(|error| ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, error.0))?;
        let replica = room.add_replica().expect("a new room has replicas to give");
        let name = owner_name.and_then(clean_name).unwrap_or_else(|| "Owner".to_owned());
        let (_, person) = room.add_person(&name, unix_ms_now()).map_err(|error| ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, error))?;
        let new_member = self.env.auth.new_member();
        let members = vec![MemberRecord { person, replica, name, role: Role::Owner, key: new_member.key }];
        let state: RoomState = room_task::state_of(&room);
        let id: String = random_token().chars().take(32).collect();
        let (store, room_id, saved_members, saved_state) = (self.env.store.clone(), id.clone(), members.clone(), state.clone());
        tokio::task::spawn_blocking(move || store.create(&room_id, &saved_state, &saved_members))
            .await
            .map_err(ApiError::internal)?
            .map_err(ApiError::internal)?;
        let loaded = crate::store::LoadedRoom { state, ops: Vec::new(), members };
        let handle = room_task::spawn(id.clone(), loaded, self.env.clone()).map_err(ApiError::internal)?;
        self.rooms.lock().await.insert(id.clone(), handle);
        Ok(CreatedRoom { room: id, member_token: new_member.token.unwrap_or_default(), person, replica })
    }

    /// The role a credential has in a room: for the file endpoints, which only members may use.
    pub async fn role_in(&self, room: &str, credential: Credential) -> Result<Role, ApiError> {
        let handle = self.room(room).await?.ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "no such room"))?;
        let (reply, answer) = oneshot::channel();
        handle.tx.send(RoomCmd::Authorize { credential, reply }).await.map_err(|_| ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "the room is closing"))?;
        answer.await.ok().flatten().ok_or_else(|| ApiError::new(StatusCode::UNAUTHORIZED, "you are not a member of this room"))
    }

    /// Tells every room to say goodbye, save and stop.
    pub async fn shutdown(&self) {
        let rooms: Vec<RoomHandle> = self.rooms.lock().await.drain().map(|(_, handle)| handle).collect();
        for handle in rooms {
            let (reply, answer) = oneshot::channel();
            if handle.tx.send(RoomCmd::Shutdown { reply }).await.is_ok() {
                let _ = tokio::time::timeout(std::time::Duration::from_secs(10), answer).await;
            }
        }
    }
}
