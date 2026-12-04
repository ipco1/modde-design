//! Live collaboration for Modde (design: `docs/design/collab-server.md`).
//!
//! A shared project lives in a [`room::Room`] on a server. Every app holds a [`replica::Replica`] of it. The room
//! applies every member's Commands in one order and numbers them; every replica applies the same operations in the
//! same order, and `fc_core::command::apply` is deterministic, so every copy ends up the same.
//!
//! - [`protocol`]: the messages between an app and a server (serde JSON, one message per WebSocket frame).
//! - [`id_space`]: each replica creates ids in its own range, so a card made offline or before the server answers
//!   keeps its id everywhere.
//! - [`room`]: the server side, which checks roles, stamps the author and orders operations.
//! - [`replica`]: the app side, which shows its own edits at once and rebases them on what the server confirms.
//!
//! The crate does no I/O: no sockets, files, threads or clock. The open server (`fc-server`), the app and the
//! modde.design service all drive it, so editing a board works the same on all of them.

pub mod id_space;
pub mod protocol;
pub mod replica;
pub mod room;

#[cfg(test)]
mod tests;

pub use id_space::{IdCursors, ReplicaId};

/// The blake3 hash of a workspace's JSON, in hex. Two copies with the same hash hold the same data.
pub fn state_hash(ws: &fc_core::workspace::Workspace) -> String {
    let json = serde_json::to_vec(ws).expect("workspace is always serializable");
    blake3::hash(&json).to_hex().to_string()
}
