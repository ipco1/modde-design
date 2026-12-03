//! A test MCP session: an offline fc-mcp server on a temp project, called through JSON-RPC.

use fc_core::project;
use fc_mcp::Server;
use serde_json::{Value, json};

pub struct Session {
    _dir: tempfile::TempDir,
    server: Server,
    next_id: u64,
}

impl Session {
    /// An offline server for a temp project, initialized as the client "kiro".
    pub fn new() -> Session {
        let dir = tempfile::tempdir().unwrap();
        let server = Server::new(dir.path().join("proj"), true);
        let mut session = Session { _dir: dir, server, next_id: 0 };
        session.rpc("initialize", json!({ "protocolVersion": "2025-06-18", "clientInfo": { "name": "kiro", "version": "1" } }));
        session
    }

    pub fn rpc(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let message = json!({ "jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params });
        self.server.handle(message).expect("a reply")
    }

    /// `structuredContent` of a tool call that must succeed.
    pub fn ok(&mut self, name: &str, args: Value) -> Value {
        let reply = self.rpc("tools/call", json!({ "name": name, "arguments": args }));
        let result = &reply["result"];
        assert_eq!(result["isError"], false, "{name} {args}: {reply}");
        result["structuredContent"].clone()
    }

    /// Error text of a tool call that must fail.
    pub fn fail(&mut self, name: &str, args: Value) -> String {
        let reply = self.rpc("tools/call", json!({ "name": name, "arguments": args }));
        assert_eq!(reply["result"]["isError"], true, "{name} {args}: {reply}");
        reply["result"]["content"][0]["text"].as_str().unwrap().to_owned()
    }

    pub fn project(&mut self) -> u64 {
        let project = self.ok("project_create", json!({ "name": "Manor" }))["boards"][0].as_u64().unwrap();
        self.ok("history_checkpoint", json!({}));
        project
    }

    #[allow(dead_code, reason = "used by some of the test files that include this module")]
    pub fn create(&mut self, board: u64, kind: Value) -> u64 {
        self.ok("item_create", json!({ "board": board, "kind": kind }))["items"][0].as_u64().unwrap()
    }

    #[allow(dead_code, reason = "used by some of the test files that include this module")]
    pub fn item(&self, board: u64, item: u64) -> fc_core::Item {
        let ws = project::load(self.server.root()).unwrap().unwrap();
        ws.board(board).unwrap().doc.item(item).unwrap().clone()
    }

    /// The project folder.
    #[allow(dead_code, reason = "used by some of the test files that include this module")]
    pub fn root(&self) -> &std::path::Path {
        self.server.root()
    }

    /// Stops the server and starts a new one on the same project, as after a restart.
    #[allow(dead_code, reason = "used by some of the test files that include this module")]
    pub fn restart(&mut self) {
        let root = self.server.root().to_owned();
        self.server = Server::new(root, true);
        self.rpc("initialize", json!({ "protocolVersion": "2025-06-18", "clientInfo": { "name": "kiro", "version": "1" } }));
    }

    #[allow(dead_code, reason = "used by some of the test files that include this module")]
    pub fn item_count(&self, board: u64) -> usize {
        project::load(self.server.root()).unwrap().unwrap().board(board).unwrap().doc.items.len()
    }

}
