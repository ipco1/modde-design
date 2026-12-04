---
inclusion: fileMatch
fileMatchPattern: "crates/**"
---

# Structure

The full "who owns what" table is in AGENTS.md §2 (Code layout). Where a change goes:

| Change | Where |
|:--|:--|
| New user action | `Command` variant + `apply` arm in `crates/fc-core/src/`, core test, tool in `crates/fc-mcp/src/tools/<area>.rs`, MCP test, the UI emits it through `app.dispatch` |
| New item kind | `fc-core/src/kinds/<kind>.rs`, `fc-mcp/src/tools/<kind>.rs`, `fc-app/src/canvas/cards/<kind>.rs` (list it in `kinds::asset_ids` and `prepare_new`) |
| Draft canvas | `crates/fc-app/src/canvas/` (map in `canvas/README.md`), cards in `canvas/cards/` |
| Design mode | `crates/fc-app/src/design/`, `inspector/design/`; core `kinds/{frame,group,polygon}.rs`, `design_tree/`, `auto_layout/`, `variables.rs`; tools `fc-mcp/src/tools/{design,design_tree,layout,vector}.rs` |
| Motion mode | `crates/fc-app/src/motion/` (`edit.rs` sends every `Command::Motion`); core `motion/`; tools `fc-mcp/src/tools/{motion,motion_output}.rs` |
| Crossing modes (Draft ↔ Design ↔ Motion) | design space card `canvas/cards/board.rs`, "Animate in Motion" `design/export.rs`, Send to Draft `fc-mcp/src/tools/motion_output.rs` (`frame_send_to_draft`) + `canvas/cards/frame_preview.rs`, lightbox `motion/lightbox.rs`, breadcrumb `breadcrumb.rs` |
| Comments | core comment threads (`comment_*` tools), app `canvas/comment_mode/`, `canvas/comments_panel/`, `canvas/comment_pins.rs`; timed comments in `motion/` |
| Live collaboration | engine `crates/fc-sync/`, server `crates/fc-server/`, app `crates/fc-app/src/collab/` (`host.rs` Host on this computer, `ui.rs` Join), Share modal `topbar/share/`, tools `fc-mcp/src/tools/collab.rs` |
| Exports | `fc-core/src/export/` (SVG, code, Lottie), renders `crates/fc-render/` |
| App shell and state | `crates/fc-app/src/app.rs`, `main.rs`, both `Cargo.toml`s: lead only |

`tool_name()` in fc-mcp is an exhaustive match: a new Command variant won't compile until it has a tool.

## Gotchas

- `app.ws.boards[app.current].doc` is stale while that board is open; read `app.doc`.
- Commands run `wall::layout` themselves; UI code never calls it.
- Navigation goes through `app.open_board(id)` / `app.go_up()`.
- Card text: pass world-unit font sizes to `Geo::galley` / `line_mid`; they scale by the zoom.
