# fc-mcp: Frankencanvas MCP server

`fc-mcp` exposes everything a user can do in Frankencanvas as [MCP](https://modelcontextprotocol.io) tools,
so an agent in your harness (Kiro, T3 Code or another ACP client, Claude Code, any MCP host) can build
mood boards with you. It speaks MCP over stdio: JSON-RPC 2.0, one JSON message per line. stdout carries
only protocol messages; logs go to stderr.

Every mutating tool maps 1:1 onto a `fc_core::command::Command`, the same type the app's UI emits, and goes
through `fc_core::command::apply`. Its input schema is generated from the Command's args struct, and its
description is that struct's doc comment.

## Build and run

```bash
cargo build --release -p fc-mcp          # → target/release/fc-mcp
cargo install --path crates/fc-mcp       # or put it on $PATH as `fc-mcp`

fc-mcp                                   # project: $FRANKENCANVAS_HOME or ~/Documents/Frankencanvas
fc-mcp --project ~/Documents/Frankencanvas
fc-mcp --project /tmp/fc-test --offline  # never talk to a running app
```

`--project` accepts a leading `~/`, which `fc-mcp` expands itself, because harnesses start servers without a shell.

Smoke test without a harness:

```bash
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}' \
  '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"workspace_tree","arguments":{}}}' \
  | target/release/fc-mcp --project /tmp/fc-test --offline
```

## Harness configuration

Use the absolute path of the binary if it isn't on `$PATH`.

**Kiro**: per workspace in `.kiro/settings/mcp.json`, or for every workspace in `~/.kiro/settings/mcp.json`:

```json
{
  "mcpServers": {
    "frankencanvas": {
      "command": "fc-mcp",
      "args": ["--project", "~/Documents/Frankencanvas"],
      "disabled": false,
      "autoApprove": ["workspace_tree", "board_read", "board_search", "app_status"]
    }
  }
}
```

**T3 Code and other ACP clients**: add a stdio MCP server in the client's MCP settings. The client passes it to the
agent in ACP `session/new` as:

```json
{ "name": "frankencanvas", "command": "fc-mcp", "args": ["--project", "~/Documents/Frankencanvas"], "env": [] }
```

**Claude Code**:

```bash
claude mcp add frankencanvas -- fc-mcp --project ~/Documents/Frankencanvas
```

or commit a `.mcp.json` at the repo root with the same `mcpServers` block as the Kiro example, without `autoApprove`
and `disabled`.

**Claude Desktop**: `claude_desktop_config.json` (macOS: `~/Library/Application Support/Claude/`, Windows: `%APPDATA%\Claude\`).
It takes the same `mcpServers` block. Live mode needs Unix sockets, so on Windows only offline mode works.

## Ids and coordinates

- The workspace is a tree of boards. Top-level boards are projects. A child board or folder appears as a card
  (`BoardRef`) on its parent's canvas.
- Boards have a board id. Items and links have ids that are unique **per board**, so tools take both `board` and `item`.
- Positions are item **centers** in world units. Sizes are width and height in world units.
- Item kinds are externally tagged: `{"Note": {"text": "hi"}}`, `{"Wall": {"title": "Refs"}}`, `"Ellipse"`.
- Tools that create things return the new ids (`{"boards": [...], "items": [...], "links": [...]}`), so calls chain.

## Tools

| Tool | What the user does in the app |
|:--|:--|
| `project_create` | Sidebar "+" next to Projects |
| `board_create` | Toolbar Board tool, canvas context menu, sidebar "New board inside" (board or folder, optionally into a wall) |
| `board_rename` | Rename a board |
| `board_delete` | Delete a board and everything inside it |
| `board_move` | Drag a board into another board or to the top level |
| `item_create` | Add a note, text, wall, scene, rectangle, ellipse, or a media card for an imported asset |
| `path_create` | Draw with the Pen tool |
| `item_update` | Edit note text, wall/scene title, scene body, caption, name, font size, radius, closed |
| `item_transform` | Move, resize, rotate, scale or fade one item |
| `items_move` | Drag a selection |
| `item_style` | Inspector Style: fill, stroke, stroke width, text colour |
| `items_duplicate` | Ctrl+D |
| `items_delete` | Delete key |
| `items_reorder` | Bring forward / send backward / to front / to back |
| `wall_insert`, `wall_detach` | Drop cards onto a wall, drag them out |
| `link_create`, `link_update`, `link_delete` | Connect tool, link label, delete a link |
| `key_set`, `key_remove` | Motion keyframes (the Motion UI is parked) |
| `workspace_tree` | Look at the sidebar |
| `board_read` | Open a board and look at it: items, links, walls, breadcrumb |
| `board_search` | Sidebar search |
| `history_undo`, `history_redo` | Ctrl+Z, Ctrl+Shift+Z |
| `media_import` | Drop, paste or pick images, GIFs and videos (paths or base64; at a point or into a wall) |
| `board_open` | Double-click a board card, breadcrumb, sidebar (live only) |
| `selection_set` | Click, Shift+click, marquee (live only) |
| `view_set` | Zoom, fit, center, toggle sidebar/inspector (live only) |
| `app_status` | See which board is open, what is selected, the zoom (live only) |

Every result has the form `{"content": [{"type": "text", "text": <pretty JSON>}], "structuredContent": {...}, "isError": false}`.
Array results are wrapped as `{"result": [...]}`. A failure, such as "board 12 does not exist", comes back as a
result with `isError: true` and a plain text message. Protocol errors use JSON-RPC codes: -32601 for an unknown
method, -32602 for an unknown tool or malformed params.

### media_import

```json
{ "board": 1,
  "files": [ { "path": "~/Pictures/fog.png" }, { "base64": "iVBORw0…", "name": "pasted.png" } ],
  "at": { "x": 800, "y": 0 } }
```

Each file is copied into `<project>/assets/` under a content-hash name, so identical files are stored once. The file
type comes from its magic bytes. One media card is created per file: 280 units wide, with the height from the image
aspect ratio (videos 16:9, unknown sizes 4:3). Several files form a grid of `ceil(sqrt(n))` columns with a 16-unit
gap, centered on `at`. The default `at` is to the right of the board's content. Pass `wall` (and `index`) to stack
the cards in a wall instead. The result is `{"items": [ids], "skipped": [{"name", "reason"}]}`. If no file could be
imported, the call is an error.

Paths are read with the permissions of the user running `fc-mcp`. Only images, GIFs and videos are accepted.

## Live and offline mode

The server decides the mode on every call:

- **Live**: the app is running and listens on `<project>/.frankencanvas.sock`. The call is forwarded as a
  `fc_core::remote::Request` (Apply, Undo/Redo, Tree/Read/Search, View, Status). The app applies it on its next
  frame, as one undo step, so the user watches the agent work. `media_import` copies the files into the shared
  assets folder itself and then sends one Apply per card.
- **Offline**: there is no socket, or the connection is refused, or `--offline` is set. The server edits the
  project folder itself. It takes `<project>/.lock` (waits up to 2 s; a lock older than 30 s counts as stale and is
  removed), loads `workspace.json`, applies the command, saves atomically and releases the lock. Undo and redo use
  an in-process history of the changes made by this server. If `workspace.json` changed on disk since the last
  save, the server reloads it and clears that history.
- The live-only tools (`board_open`, `selection_set`, `view_set`, `app_status`) fail offline with
  "Frankencanvas isn't running; open the app to use this tool".

If the app accepts the connection but doesn't answer within 12 s, the call fails. It doesn't fall back to offline,
because the app may already have applied the change.

Don't use `--offline` while the app has the same project open: the app keeps its own copy in memory and will
overwrite the file on its next save.

## Tests

```bash
cargo test -p fc-mcp     # handler tests, a fake live app on the socket, and a stdio session with the real binary
cargo clippy -p fc-mcp --all-targets
```
