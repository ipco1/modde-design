---
inclusion: fileMatch
fileMatchPattern: "crates/**"
---

# Structure

Who owns what is the "Code layout" table in AGENTS.md §2. The short version:

| Change | Where |
|:--|:--|
| New user action | `Command` variant + `apply` arm in `crates/fc-core/src/`, core test, tool in `crates/fc-mcp/src/tools/<area>.rs`, MCP test, UI emits it through `app.dispatch` |
| New item kind | `fc-core/src/kinds/<kind>.rs`, `fc-mcp/src/tools/<kind>.rs`, `fc-app/src/canvas/cards/<kind>.rs` |
| Canvas | `crates/fc-app/src/canvas/` (map in `canvas/README.md`) |
| App shell and state | `crates/fc-app/src/app.rs`, `main.rs`: lead only |

`tool_name()` in fc-mcp is an exhaustive match: a new Command variant won't compile until it has a tool.
