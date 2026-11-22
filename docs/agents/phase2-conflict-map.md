# Phase 2 conflict map (looker, after the phase 1 merge)

Phase 2 runs about 16 agents at once on the merged layout. This file lists the places most of them will touch, who
should own each one, and the seams that keep their edits apart. It is the looker's judgment; the lead decides.

Git conflicts when two branches change the **same or adjacent lines**. A table where every agent appends a line at
the end conflicts every time. A table where each agent's line already exists (and the agent only edits it) or
where each agent writes in its own file doesn't.

## Seams already in place

| Seam | Where | What an agent edits |
|:--|:--|:--|
| One file per kind, data and commands | `fc-core/src/kinds/<kind>.rs` (`<Kind>Command`, `apply`) | its kind's file only |
| One file per kind, MCP tools | `fc-mcp/src/tools/<kind>.rs` (exhaustive `tool_name` per kind) | its kind's file only |
| One file per kind, card | `fc-app/src/canvas/cards/<kind>.rs` (13 stubs that draw the placeholder) | its kind's file only |
| Kind's context-menu entries | `ADD` slice in `cards/<kind>.rs`, collected by `cards::ADD_ENTRIES` | its kind's file only |
| Kind's inspector section | `Card::inspector` in `cards/<kind>.rs` | its kind's file only |
| Selection menu sections | `menu.rs` `SELECTION_SECTIONS`, one per line | one new line + its own function |
| Colour choice everywhere | `fc_core::color::ColorRef` (+ `palette`) | nobody redefines colours |
| Rich text engine | `fc_core::richtext`, `fc_app::richtext` | DR6 agent owns; others call it |

## Hot spots that still need an owner

| Hot spot | Who touches it | Conflict risk | Proposal |
|:--|:--|:--|:--|
| `fc-core/src/command.rs` (1 324 lines): `Command` enum, `board()`, `edited_items()`, `apply_unstamped`, `apply_doc`, `check_references` | DR1 projects, DR2 boards, DR3 canvas, DR4 ×3 | **High**: every new workspace or item command adds an arm to five matches | Before phase 2 the lead adds `Command::Project(ProjectCommand)` (in `project_info.rs`), `Command::Board(BoardCommand)` (in `board_settings.rs` or a new `board.rs`) and `Command::Items(ItemsCommand)` (DR4, in a new `items.rs`), each with one real variant and its own `apply`, like the kinds. Agents then add inner variants in their own file. Existing top-level commands stay where they are |
| `fc-mcp/src/tools/mod.rs` `tool_name` + `tools/core.rs` | same agents | High for `core.rs` | `tools/project.rs` (DR1), a new `tools/board.rs` (DR2), `tools/items.rs` (DR4), each with its own exhaustive `tool_name`, matching the sub-enums above |
| `fc-core/src/model.rs` `ItemKind::label`, `default_style`; `command.rs` default size; `kinds/mod.rs` `prepare_new` | DR5 kind agents | Medium: one line per kind, adjacent lines | Tell kind agents not to change these lines (labels and sizes are set). If one must, the change goes through the lead. Later: a `KindInfo` trait in each kind file and one dispatch match |
| `fc-app/src/shortcuts.rs` (`Action`, `run`, `bindings()`) | DR3, DR4 ×3, DR2 | High: three edits per shortcut, order matters | The lead owns it. Agents list wanted shortcuts in their report, or the lead pre-creates one `Action` per planned shortcut. Free keys: everything except V H N W B C T S R O P |
| `fc-app/src/tool.rs` `Tool` + `TOOLS`, plus exhaustive `match app.tool` in `pointer.rs` (`cursor`, `click`) and `drag.rs` (`begin`) | DR3 canvas tools, DR5 Drawing (pen), DR5.16 connector | Medium | DR3 owns `tool.rs`, `pointer.rs`, `drag.rs`. New kinds are created from the context menu (`ADD`), not new tools, unless the kind is a drawing tool |
| `fc-app/src/inspector.rs` `item_panel` (119 lines) | DR4 (locked, hidden, labels, caption, synced), DR5.11 colours | Medium | One DR4 agent owns it and splits it into `content_section` / `style_section` / `transform_section` / `item_fields_section` first |
| `fc-app/src/app.rs` `FrankApp` fields and `new()` | almost everyone | High: two edits per field, lead-only file | Each area keeps its UI state in its own `*State` struct inside its module (like `projects_ui`, `import_ui`); the lead adds one field per area before phase 2 |
| `fc-app/src/canvas/mod.rs` `CanvasState` + manual `Default`, `Drag` (3 exhaustive matches in 2 files) | DR3, DR4 ×3, DR5.16, DR5.17 | High | DR3 owns `canvas/mod.rs`, `drag.rs`, `pointer.rs`. Others request fields. Later: sub-states with derived `Default` |
| `canvas/editor.rs` `EditTarget`, `Field` | DR6 + every kind with text (page, todo, table, kanban, comment) | Medium | DR6 owns them; it adds an `EditTarget::RichText` once and kinds reuse it |
| `toolbar.rs` `ACTIONS` (one inline line), `MORE` | DR3, DR5 | Low | Split `ACTIONS` to one entry per line when first touched |
| `docs/TODO.md`, `docs/HISTORY.md` | everyone | Always | Each agent ticks only its own lines; HISTORY entries go at the top, so every branch conflicts there: the lead resolves by keeping both |
| `crates/*/Cargo.toml`, `Cargo.lock` | DR5.4 (HTTP client), DR5.9 (audio) | Medium | New dependencies go through the lead, who adds them before phase 2 or merges them one at a time |

## Proposed ownership (16 agents)

| Agent | Owns (may edit freely) | Small additive edits allowed |
|:--|:--|:--|
| DR1 projects | `projects.rs`, `fc-core/src/project_info.rs`, `fc-mcp/src/tools/project.rs` | `breadcrumb.rs` |
| DR2 boards | `breadcrumb.rs`, `fc-core/src/board_settings.rs` (+ `board.rs`), `fc-mcp/src/tools/board.rs` | `workspace.rs` |
| DR3 canvas | `canvas/mod.rs`, `camera.rs`, `pointer.rs`, `drag.rs`, `hit.rs`, `overlays.rs`, `handles.rs`, `tool.rs`, `toolbar.rs` | `shortcuts.rs` via lead |
| DR4 a (select, move, align, group) | new `fc-core/src/items.rs` (`ItemsCommand`), `fc-mcp/src/tools/items.rs` | `menu.rs` one section line |
| DR4 b (lock, hide, labels, captions, synced) | `inspector.rs` | `menu.rs` one section line |
| DR4 c (copy, paste, duplicate, delete, z-order) | `import.rs` (paste) | `menu.rs` one section line |
| DR5 per kind group (×7 or so) | `kinds/<kind>.rs`, `tools/<kind>.rs`, `cards/<kind>.rs` for its kinds | none outside |
| DR5.16 connectors | `canvas/links.rs`, `fc-core/src/link.rs`, `tools/links.rs` | `hit.rs` link hit |
| DR6 rest | `fc-core/src/richtext/`, `fc-app/src/richtext/`, `canvas/editor.rs`, `cards/note.rs`, `cards/text.rs` | `color/palette.rs` |
| Lead | `app.rs`, `main.rs`, `command.rs`, `model.rs`, `lib.rs`s, `Cargo.toml`s, `shortcuts.rs`, `kinds/mod.rs` | — |

Before phase 2 starts, the lead (or the looker on request) lands the sub-enum seams for DR1, DR2 and DR4 in
`command.rs` and `tools/`, and the per-area state fields in `FrankApp`. Those are the only shared lines left that
every feature agent would otherwise edit.
