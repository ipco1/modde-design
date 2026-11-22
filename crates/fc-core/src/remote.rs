//! Live-mode protocol between `fc-mcp` and a running app (MCP parity).
//!
//! The app listens on a Unix socket at `<project>/.frankencanvas.sock`. Each connection sends
//! newline-delimited JSON [`Request`]s and gets one [`Response`] line back per request.
//! The app applies requests on its UI thread (next frame), so the user sees the agent work.

use crate::command::Command;
use crate::math::V2;
use crate::model::Id;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const SOCKET_FILE: &str = ".frankencanvas.sock";

pub fn socket_path(root: &Path) -> PathBuf {
    root.join(SOCKET_FILE)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    /// Apply a command as one undo step and save.
    Apply { command: Command },
    Undo,
    Redo,
    /// `query::workspace_tree` of the live workspace.
    Tree,
    /// `query::board_read`.
    Read { board: BoardId },
    /// `query::board_search`.
    Search { query: String },
    /// Things only a running app has: what's on screen, selection, camera.
    View { view: ViewCommand },
    /// Current board, selection, zoom.
    Status,
}

/// Opens a board on screen (double-click a board card, breadcrumb, sidebar). Live mode only.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardOpen {
    pub board: BoardId,
}

/// Selects items on the open board (click, Shift+click, marquee). Live mode only.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SelectionSet {
    /// Board the items are on. It is opened first if it isn't the current one.
    pub board: BoardId,
    /// Empty = clear the selection.
    #[serde(default)]
    pub items: Vec<Id>,
}

/// Camera and panels (zoom pill, Shift+1 fit, sidebar toggle). Live mode only.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ViewSet {
    /// 0.05 .. 8 (1 = 100 %).
    #[serde(default)]
    pub zoom: Option<f32>,
    /// World point to center on screen.
    #[serde(default)]
    pub center: Option<V2>,
    /// Zoom to fit the whole board.
    #[serde(default)]
    pub fit: bool,
    #[serde(default)]
    pub sidebar: Option<bool>,
    #[serde(default)]
    pub inspector: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ViewCommand {
    BoardOpen(BoardOpen),
    SelectionSet(SelectionSet),
    ViewSet(ViewSet),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Status {
    pub current_board: BoardId,
    pub selection: Vec<Id>,
    pub zoom: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub result: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Response {
    pub fn ok(result: impl Serialize) -> Self {
        Response { ok: true, result: serde_json::to_value(result).unwrap_or(serde_json::Value::Null), error: None }
    }

    pub fn err(msg: impl Into<String>) -> Self {
        Response { ok: false, result: serde_json::Value::Null, error: Some(msg.into()) }
    }
}

/// Sends one request to a running app. `Err` = no app listening (use offline mode).
#[cfg(unix)]
pub fn call(root: &Path, req: &Request, timeout: std::time::Duration) -> std::io::Result<Response> {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixStream;
    let mut s = UnixStream::connect(socket_path(root))?;
    s.set_read_timeout(Some(timeout))?;
    s.set_write_timeout(Some(timeout))?;
    let mut line = serde_json::to_string(req).map_err(std::io::Error::other)?;
    line.push('\n');
    s.write_all(line.as_bytes())?;
    let mut out = String::new();
    BufReader::new(&s).read_line(&mut out)?;
    serde_json::from_str(&out).map_err(std::io::Error::other)
}

#[cfg(not(unix))]
pub fn call(_root: &Path, _req: &Request, _timeout: std::time::Duration) -> std::io::Result<Response> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "live mode needs Unix sockets"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_json_shape() {
        let r = Request::Apply { command: Command::BoardDelete(crate::command::BoardDelete { board: 4 }) };
        let j = serde_json::to_string(&r).unwrap();
        assert!(j.contains("\"op\":\"apply\"") && j.contains("\"type\":\"board_delete\""), "{j}");
        assert_eq!(serde_json::from_str::<Request>(&j).unwrap(), r);
        let v = Request::View { view: ViewCommand::ViewSet(ViewSet { fit: true, ..Default::default() }) };
        assert_eq!(serde_json::from_str::<Request>(&serde_json::to_string(&v).unwrap()).unwrap(), v);
    }
}
