# Design: the Kiroween cut

## Overview

One model, three front ends. `fc-core` owns the document and the `Command` type. The egui app, the MCP server and (in
this cut) the collaboration server all speak Commands, so parity, undo and authorship come from one place.

```text
 egui app ──┐                       ┌── fc-mcp (stdio, Kiro over ACP)
            ├── Command ─► apply ───┤
 fc-server ─┘   (author, txn)       └── journal ─► undo per author, trash, versions
```

## Components

| Component | Crate / file | Role |
|:--|:--|:--|
| Model and Commands | `fc-core/src/command.rs`, `query.rs` | The only way to change a workspace |
| Journal | `fc-core/src/journal.rs`, `author.rs`, `history.rs` | Author + transaction per Command, undo per author |
| Media | `fc-app/src/media/` | Off-thread decode at display size, video playback budget |
| Fetching | `fc-net` | SSRF-safe fetch with limits, link previews |
| MCP server | `fc-mcp` | One tool per Command, live mode over the app socket (`remote.rs`) |
| Collaboration | `fc-server` (new) | Orders Commands from every client, broadcasts over WebSocket, shared via `cloudflared` |

## Decisions

- **Commands, not diffs.** Collaboration replays the same Commands the UI and MCP already emit, so the server needs no
  separate merge model: it orders them and every client applies them in that order.
- **Assets by hash.** A Command never carries a local path from another machine, only a content hash; the bytes travel
  separately and are checked against the hash.
- **Agent as a collaborator.** `Author::Agent { client }` already exists; presence shows it like a person.

## Error handling

- `apply` returns `CommandError` and leaves the workspace unchanged on failure.
- Batch tools apply what they can in one transaction and return the failures per item.
- Fetches have size and time limits (`fc_net::Limits`) and refuse private addresses.

## Testing strategy

- Core test per Command, MCP test per tool (skill `mcp-parity`).
- Property-based tests (`proptest`) for the invariants that unit tests miss: apply then undo restores the workspace;
  the same Command sequence applied in the same order gives the same workspace on every client; masonry never overlaps
  cards.
- Load check at the target size (100+ images, 30 videos, 40 GIFs) before calling Requirement 1.2 done.
