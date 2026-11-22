//! fc-mcp: the Frankencanvas MCP server (stdio, JSON-RPC 2.0, one message per line).
//!
//! Every user action is a tool (MCP parity, `.kiro/skills/mcp-parity/SKILL.md`). Each call picks a mode:
//! - **Live:** the app is running and listens on `<project>/.frankencanvas.sock`; the call is
//!   forwarded as a `fc_core::remote::Request` and the user sees the change.
//! - **Offline:** no app (or `--offline`); the server edits `<project>/workspace.json` itself under
//!   `<project>/.lock` (see [`store`]).
//!
//! OWNER: agent `mcp-server`.

mod base64;
pub mod media;
pub mod store;
pub mod tools;

use fc_core::command::{self, Command, Outcome};
use fc_core::query::BoardView;
use fc_core::remote::{self, Request};
use fc_core::{BoardId, Document, Workspace};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub use media::{MediaFile, MediaImport};
pub use tools::tool_name;

/// Protocol versions we speak, newest first.
pub const PROTOCOL_VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

/// The app gives up on a request after 10 s and says so; wait a bit longer so its message gets through.
const LIVE_TIMEOUT: Duration = Duration::from_secs(12);

pub const NOT_RUNNING: &str = "Frankencanvas isn't running; open the app to use this tool";

const INSTRUCTIONS: &str = "Frankencanvas is an infinite-canvas mood board. The workspace is a tree of boards: \
top-level boards are projects, and a board can hold child boards and folders, which appear as cards on its canvas. \
Each board has its own items (notes, walls, media, scenes, text, shapes, pen paths, board cards) and links between items. \
Boards are addressed by board id; items and links by id, which is unique only within its board, so always pass both. \
Start with workspace_tree, then board_read. Positions are item centers in world units; sizes are width and height in world units. \
Item kinds are tagged objects, e.g. {\"Note\": {\"text\": \"hi\"}} or {\"Wall\": {\"title\": \"Refs\"}}. \
Tools that create things return the new ids. When the app is running, changes appear live and board_open, selection_set, \
view_set and app_status work; otherwise the project folder is edited directly.";

/// Command-line options.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub root: PathBuf,
    pub force_offline: bool,
}

/// Parses `[--project <dir>] [--offline]`. `Ok(None)` = `--help` was asked for.
pub fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Option<Config>, String> {
    let mut root = None;
    let mut force_offline = false;
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--project" | "-p" => root = Some(it.next().ok_or("--project needs a directory")?),
            "--offline" => force_offline = true,
            "--help" | "-h" => return Ok(None),
            _ => match a.strip_prefix("--project=") {
                Some(dir) => root = Some(dir.to_owned()),
                None => return Err(format!("unknown argument `{a}`")),
            },
        }
    }
    let root = match root {
        Some(dir) if !dir.is_empty() => media::expand_tilde(&dir),
        _ => fc_core::project::default_root(),
    };
    Ok(Some(Config { root, force_offline }))
}

pub const USAGE: &str = "usage: fc-mcp [--project <dir>] [--offline]\n\
  Frankencanvas MCP server over stdio.\n\
  --project <dir>  project folder (default: $FRANKENCANVAS_HOME or ~/Documents/Frankencanvas)\n\
  --offline        never talk to a running app; edit the project folder directly";

pub struct Server {
    root: PathBuf,
    force_offline: bool,
    store: store::Store,
    tools: Vec<tools::Tool>,
}

/// A JSON-RPC error.
struct RpcError(i64, String);

impl Server {
    pub fn new(root: PathBuf, force_offline: bool) -> Self {
        Server { store: store::Store::new(root.clone()), root, force_offline, tools: tools::tools() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn tool_names(&self) -> Vec<&'static str> {
        self.tools.iter().map(|t| t.name).collect()
    }

    pub(crate) fn store(&mut self) -> &mut store::Store {
        &mut self.store
    }

    // ------------------------------------------------------------- JSON-RPC

    /// Handles one line from stdin. Returns the line to write to stdout, if any.
    pub fn handle_line(&mut self, line: &str) -> Option<String> {
        let line = line.trim();
        if line.is_empty() {
            return None;
        }
        let out = match serde_json::from_str::<Value>(line) {
            Err(e) => Some(error_response(Value::Null, RpcError(-32700, format!("parse error: {e}")))),
            Ok(Value::Array(batch)) if batch.is_empty() => Some(error_response(Value::Null, RpcError(-32600, "empty batch".into()))),
            Ok(Value::Array(batch)) => {
                let replies: Vec<Value> = batch.into_iter().filter_map(|m| self.handle(m)).collect();
                (!replies.is_empty()).then_some(Value::Array(replies))
            }
            Ok(msg) => self.handle(msg),
        };
        out.map(|v| v.to_string())
    }

    /// Handles one JSON-RPC message. `None` for notifications and responses.
    pub fn handle(&mut self, msg: Value) -> Option<Value> {
        let Some(obj) = msg.as_object() else {
            return Some(error_response(Value::Null, RpcError(-32600, "a message must be a JSON object".into())));
        };
        let id = obj.get("id").cloned();
        let Some(method) = obj.get("method").and_then(Value::as_str) else {
            // A response to a request we never send, or garbage.
            return match (obj.contains_key("result") || obj.contains_key("error"), id) {
                (true, _) => None,
                (false, id) => Some(error_response(id.unwrap_or(Value::Null), RpcError(-32600, "missing `method`".into()))),
            };
        };
        let Some(id) = id else {
            // Notifications (`notifications/initialized`, `notifications/cancelled`, …) get no reply.
            return None;
        };
        if method.starts_with("notifications/") {
            return None;
        }
        let params = obj.get("params").cloned().unwrap_or(Value::Null);
        let result = match method {
            "initialize" => Ok(self.initialize(&params)),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": self.tools.iter().map(tools::Tool::listing).collect::<Vec<_>>() })),
            "tools/call" => self.call(&params),
            _ => Err(RpcError(-32601, format!("method not found: {method}"))),
        };
        Some(match result {
            Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
            Err(e) => error_response(id, e),
        })
    }

    fn initialize(&self, params: &Value) -> Value {
        let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or("");
        let version = PROTOCOL_VERSIONS.iter().find(|v| **v == asked).copied().unwrap_or(PROTOCOL_VERSIONS[0]);
        json!({
            "protocolVersion": version,
            "capabilities": { "tools": { "listChanged": false } },
            "serverInfo": { "name": "frankencanvas", "version": env!("CARGO_PKG_VERSION") },
            "instructions": INSTRUCTIONS,
        })
    }

    fn call(&mut self, params: &Value) -> Result<Value, RpcError> {
        let name = params.get("name").and_then(Value::as_str).ok_or_else(|| RpcError(-32602, "tools/call needs a `name`".into()))?;
        let args = match params.get("arguments") {
            None | Some(Value::Null) => json!({}),
            Some(v @ Value::Object(_)) => v.clone(),
            Some(_) => return Err(RpcError(-32602, "`arguments` must be an object".into())),
        };
        let run = self.tools.iter().find(|t| t.name == name).map(|t| t.run).ok_or_else(|| RpcError(-32602, format!("unknown tool: {name}")))?;
        // A bug in a tool must not take the server down. Offline edits work on a copy and the
        // lock guard drops while unwinding, so the project stays consistent.
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(self, args)))
            .unwrap_or_else(|_| Err(format!("internal error in {name}; see the server log")));
        Ok(tool_result(out))
    }

    // ------------------------------------------------------------- modes

    /// Sends `req` to a running app. `None` = no app listening (or `--offline`): use offline mode.
    fn live(&self, req: &Request) -> Option<Result<Value, String>> {
        if self.force_offline {
            return None;
        }
        match remote::call(&self.root, req, LIVE_TIMEOUT) {
            Ok(r) if r.ok => Some(Ok(r.result)),
            Ok(r) => Some(Err(r.error.unwrap_or_else(|| "the app refused the request".into()))),
            Err(e) => {
                use std::io::ErrorKind as K;
                match e.kind() {
                    K::NotFound | K::ConnectionRefused | K::Unsupported | K::InvalidInput => None,
                    // Connected but no proper answer: the app may have applied it, so don't retry offline.
                    _ => Some(Err(format!("Frankencanvas didn't answer: {e}"))),
                }
            }
        }
    }

    /// Applies a command live (one undo step in the app) or offline.
    pub(crate) fn apply(&mut self, cmd: Command) -> Result<Outcome, String> {
        if let Some(r) = self.live(&Request::Apply { command: cmd.clone() }) {
            return r.and_then(outcome);
        }
        self.store.mutate(|ws| command::apply(ws, &cmd).map_err(|e| e.to_string()))
    }

    /// Live-mode `apply` only (the caller already knows the app is running).
    pub(crate) fn apply_live(&mut self, cmd: Command) -> Result<Outcome, String> {
        match self.live(&Request::Apply { command: cmd }) {
            Some(r) => r.and_then(outcome),
            None => Err("Frankencanvas closed during the import".into()),
        }
    }

    /// A read: the live workspace if the app runs, else the project on disk.
    pub(crate) fn query(&mut self, req: &Request, offline: impl FnOnce(&Workspace) -> Result<Value, String>) -> Result<Value, String> {
        match self.live(req) {
            Some(r) => r,
            None => self.store.read(offline),
        }
    }

    pub(crate) fn live_only(&mut self, req: &Request) -> Result<Value, String> {
        self.live(req).unwrap_or_else(|| Err(NOT_RUNNING.into()))
    }

    pub(crate) fn history(&mut self, redo: bool) -> Result<Value, String> {
        let req = if redo { Request::Redo } else { Request::Undo };
        if let Some(r) = self.live(&req) {
            // The app answers `null`; keep the result an object.
            return r.map(|v| if v.is_null() { json!({}) } else { v });
        }
        let changed = self.store.step(redo)?;
        Ok(json!({ "changed": changed }))
    }

    /// The canvas of `board` and whether it came from the live app.
    pub(crate) fn board_doc(&mut self, board: BoardId) -> Result<(Document, bool), String> {
        if let Some(r) = self.live(&Request::Read { board }) {
            let view: BoardView = serde_json::from_value(r?).map_err(|e| format!("unexpected answer from the app: {e}"))?;
            return Ok((Document { items: view.items, links: view.links, ..Document::default() }, true));
        }
        let doc = self.store.read(|ws| ws.board(board).map(|b| b.doc.clone()).ok_or_else(|| format!("board {board} does not exist")))?;
        Ok((doc, false))
    }
}

fn outcome(v: Value) -> Result<Outcome, String> {
    // An app that answers `null` for "nothing created" is fine too.
    if v.is_null() {
        return Ok(Outcome::default());
    }
    serde_json::from_value(v).map_err(|e| format!("unexpected answer from the app: {e}"))
}

fn error_response(id: Value, e: RpcError) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": e.0, "message": e.1 } })
}

/// Wraps a tool's output as an MCP `CallToolResult`.
pub fn tool_result(out: Result<impl serde::Serialize, String>) -> Value {
    match out.and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())) {
        Ok(v) => {
            let text = serde_json::to_string_pretty(&v).unwrap_or_default();
            let structured = if v.is_object() { v } else { json!({ "result": v }) };
            json!({ "content": [{ "type": "text", "text": text }], "structuredContent": structured, "isError": false })
        }
        Err(msg) => json!({ "content": [{ "type": "text", "text": msg }], "structuredContent": { "error": msg }, "isError": true }),
    }
}
