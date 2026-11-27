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
- Item kinds are externally tagged: `{"Note": {"text": "hi"}}`, `{"Wall": {"title": "Refs"}}`, `"Ellipse"`,
  `{"Todo": {"title": "Props", "tasks": [{"text": "Candles"}]}}`. `item_create` accepts every kind with its full
  data: `Page`, `Bookmark` (a link card; YouTube and Vimeo URLs become web videos), `Map`, `File`, `ImageStack`,
  `Swatch`, `Font`, `Todo`, `Table`, `Kanban`, `Drawing`, `Comment`, `Audio`, plus the older ones. Leave the ids of
  parts (tasks, columns, rows, tickets, comments) out: the board gives them. In a new table or kanban whose columns
  come without ids, cells and tickets name their column by position (`"0"`, `0`).
- A swatch shows a project colour and a font card a project font: create those first with
  `project_color_create` / `project_font_create`, which return `colors` / `fonts` ids. `swatch_create` does both
  steps for swatches (new colours get a readable name, an existing colour of the same value is reused), and
  `font_import` for a font file.
- Link ends are `{"item": 5}` (optionally with `"anchor"`) or `{"point": {"x": 0, "y": 0}}`.
- Tools that create things return the new ids (`{"boards": [...], "items": [...], "links": [...], "colors": [...],
  "fonts": [...], "parts": [...], "people": [...]}`), so calls chain. `parts` are ids inside an item (a task, a row,
  a ticket...).
- Assignees are people ids from the people list (`board_read` returns `people`; the local user is `0`). Add someone
  with `people_add` first.
- Asset ids are file names in the project's `assets/` folder as the import names them (`<hash>.<ext>`); a path is
  refused.
- Clearable fields take `null` to clear (`"cover": null`); a missing field is left as it is.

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
| `line_create`, `link_style` | Line tool with free ends; line style, routing, width, colour, arrowheads, anchors |
| `key_set`, `key_remove` | Motion keyframes (the Motion UI is parked) |
| `people_add`, `people_rename` | Renaming someone, or adding a name without assigning it; renaming someone (the people list is local until accounts exist) |
| `task_list` | My tasks and the calendar (DR8.4, DR8.5): to-do tasks and kanban tickets assigned to the user (or `everyone`), across projects, grouped by date (`overdue`, `today`, `this_week`, `later`, `no_date`, `earlier`), with `from`/`to` for a month or week; `today` defaults to the answering machine's local date |
| `task_update` | A row of My tasks or a pill of the calendar: done, due date and time, reminder, assignees, `state` (kanban column) of a to-do task or a ticket (`task: {"kind": "todo", ...}` or `{"kind": "ticket", ...}`); done moves a ticket to its kanban's last column |
| `task_assign_new` | "Assign someone new…" under a task's or ticket's assignees: adds the person and assigns them in one step (DR8.3) |
| `task_link`, `task_unlink` | "Share with <kanban>" / "Stop sharing" in a to-do task's menu (DR8.6): the task and its new ticket copy each other's edits; the task's state is the ticket's column |
| `project_update` | Project details dialog or the new project dialog: description, cover, status; the status menu; dragging a project to another kanban column on the dashboard |
| `project_duplicate` | "Duplicate project" in a project's menu (dashboard or sidebar): boards, items, colours, fonts and labels with fresh ids, no comment cards, no history |
| `project_list` | Open the projects dashboard (Ctrl+Shift+H): every project with status, cover, owner, last change and counts, filtered by status and sorted like the table |
| `view_state_read` | Where the user left each project (last board, camera per board) and the dashboard's Recent row |
| `project_color_create`, `project_color_update` | Add a project colour (Brand colours), rename or change it (swatch inspector: name, value, eyedropper, "Show in every colour picker") |
| `project_font_create` | Add a project font |
| `board_update` | Board settings: icon, colour, background, grid, snap, start zoom |
| `board_move_items` | Drop cards on a board card, or "Move to board": they move with their wall cards and shared links |
| `board_duplicate` | "Duplicate" in the project tree or a board card's menu: the board and every board inside it |
| `board_info` | Look at a board card or crumb: icon shown, colour, summary by sort, stable link `fc://board/<id>/<slug>` |
| `board_icon_suggest`, `board_icon_upload` | The icon picker's lists (by name, per word, initials, search); "Upload image" as the icon |
| `items_lock` | Lock / unlock items (a locked item can't be moved, resized, rotated or deleted) |
| `arrange_align` | Align the selection's left, center, right, top, middle or bottom |
| `page_update`, `bookmark_update`, `map_update`, `file_update`, `swatch_update`, `font_update`, `audio_update` | Edit a page, link card, map, file card, swatch, font card or audio card |
| `swatch_create` | Canvas menu "Swatch": swatches for one or more colours, in a row |
| `swatch_palette_from_image` | Select an image, "Extract palette": 5–8 swatches of its main colours under it |
| `font_import` | Canvas menu "Upload a font…": a TTF/OTF/TTC file becomes a project font and a font card |
| `font_system_list` | Font card inspector "Use an installed font": installed families and their weights |
| `image_stack_create`, `image_stack_split` | Stack image cards into one, split a stack back |
| `image_stack_reorder`, `image_stack_pull` | Move an image inside a stack (0 = top), take one out as a card |
| `image_crop`, `image_adjust`, `image_replace` | Crop (with a fixed ratio), brightness/contrast/saturation, put another file in a media card (a file from a URL becomes its credit). Crop and replace read the file's pixel size when you leave `source_size` out. The credit itself is `item_update`'s `origin` (`url`, `site`, `author`, `author_url`) |
| `image_info`, `project_images` | Read the file behind an image card or stack (absolute path, size, credit); list every image of a project once (the gallery) |
| `todo_update`, `todo_task_add`, `todo_task_update`, `todo_task_delete`, `todo_task_move`, `todo_clear_done` | Edit a to-do list and its tasks |
| `table_update`, `table_column_*` (add, update, delete, move), `table_row_*` (add, delete, move), `table_cell_set` | Edit a table |
| `kanban_update`, `kanban_column_*` (add, update, delete, move), `kanban_ticket_*` (add, update, move, delete) | Edit a kanban |
| `drawing_stroke_add`, `drawing_strokes_erase`, `drawing_update` | Draw, erase strokes, stick a drawing to a card |
| `comment_add`, `comment_edit`, `comment_delete`, `comment_resolve` | Reply in a comment card, edit or delete your own message, resolve |
| `template_list`, `template_read` | The template library: search and filter by category or origin (`system`, `user`); read a template's boards, cards (which are sample content) and guide steps |
| `template_apply` | "Use template" in the library, the suggestions on an empty board, "Start from" in the new project dialog: the content lands on a board like a paste, sub-boards become boards inside it; `keeps_sample: false` leaves the sample cards out |
| `template_save`, `template_update`, `template_delete` | Board settings "Save as template…" (with or without the boards inside, cards marked as sample or not); rename, recategorise or delete one of your templates in the library |
| `template_suggestions_set` | "Don't suggest" under the template suggestions on an empty board |
| `guide_create`, `guide_step_add`, `guide_step_update`, `guide_flip_all` | "New guide", a step's "Add a step", editing a step's front (your work) and back (the guide), the done check and the flip button, "Show every back" / "Show every front" |
| `guide_read` | The guides on a board with every step's front and back, progress and the first step not done: the context to help with the user's current step |
| `workspace_tree` | Look at the sidebar |
| `board_read` | Open a board and look at it: items, links, walls, breadcrumb |
| `board_search` | Sidebar search |
| `search` | The search box (Ctrl+K): board names and every item's words (notes, pages, tasks, cells, tickets, captions, comments, labels, image descriptions), with kind, label, person, date, project and board filters, sort by relevance, last seen or last changed; each hit has the board path, a snippet with byte ranges of the matches and its `fc://item/…` link, and the results the search's `fc://search?…` link. Empty: the recents. With `board`: find in the board (Ctrl+F). Live mode answers from the app's index |
| `item_describe` | Item menu "Describe for search…": what an image shows, in words and tags, so search finds it by content (DR12.3; look at the image with `image_info`'s path first). `search` with `is_described: false` lists the images still to describe |
| `search_open` | Open the search box with a search, like pasting a search link (live only) |
| `history_undo`, `history_redo` | The agent's own Ctrl+Z, Ctrl+Shift+Z: its last turn (never the user's edits) |
| `history_list`, `history_transaction_undo` | History window, Changes tab: the recent transactions, and Undo on one of them (an agent turn after later user edits; what changed since is kept and listed) |
| `history_checkpoint` | Ends the agent's turn (see below) |
| `trash_list`, `trash_restore`, `trash_delete`, `trash_empty` | Trash window: what was deleted and where it was, Restore, Delete forever, Empty trash (deletes always go to the trash; retention is `project_update`'s `trash_retention_days`) |
| `version_list`, `version_save`, `version_compare`, `version_restore`, `version_delete` | History window, Versions tab: named and automatic versions of the project folder (`.history/`), what changed since, restore a project or one item |
| `media_import` | Drop, paste or pick images, GIFs and videos (paths, base64 or web URLs; at a point or into a wall) |
| `file_import` | Drop, paste or pick any files: file cards (type icon, name, size), audio cards for sounds, media cards for images and videos; with `item`, "Choose file…" into a file card or "Choose sound…" / "Choose cover…" on an audio card |
| `file_export` | "Save a copy…" of a file card's file, an audio card's sound or a media card's original (never overwrites) |
| `video_frame_grab` | "Grab frame" under a selected video: the frame at a time as an image next to the video, linked from it, with the video's origin |
| `url_add` | Paste a URL or use Add link…: a link card with its preview, a web video, a map or an image card |
| `image_bank_search` | Search the image bank window ("Image bank…"): free Openverse images with author, source and licence (read-only) |
| `image_bank_add` | Click a result in the image bank: the image lands on the board credited to its author, source and licence |
| `bookmark_preview_fetch`, `map_preview_fetch` | Refresh preview / Refresh map: fetch a link card's or map's preview again |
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

## Authorship and agent turns

Every change through `fc-mcp` is the agent's. It is stamped `{"type": "agent", "client": "<name>"}`, where the name is
`clientInfo.name` from `initialize` (`mcp-client` if the host sends none), together with the time. Items show it in
`created` and `edited`, boards in `created` and `changed`, comments in `posted`. A comment can only be edited or
deleted by its author, so an agent can't change what the user wrote.

The changes of one agent turn form one transaction, so `history_undo` takes back the whole turn at once, even if it
created 50 items. Undo is per author: the agent's `history_undo` undoes its own turns and the user's Ctrl+Z the
user's own gestures. Any one transaction undoes with `history_transaction_undo` (the History window's Undo, or
Ctrl+Alt+Z for the newest agent turn), even after later changes by someone else: what nobody changed since is
reverted, and the rest comes back in the report's `kept`. A turn of 20+ operations or with a delete saves a version of
the project as it was before the turn. MCP has no "turn" message, so the server decides:

- **`history_checkpoint`** ends the turn now. Agents should call it when they finish a request.
- **An idle gap** of 60 s without a change ends the turn too (`TURN_IDLE` in `src/lib.rs`), for agents that never
  call `history_checkpoint`.
- **`history_undo` and `history_redo`** end the turn, so what comes after is a new step.
- **A user edit** in the app ends it (live mode): a transaction never mixes the user and an agent.

Turn numbers start at the server's start time in ms, so two servers for the same client don't share turns. In live
mode each command goes to the app as `Request::Apply { command, agent: {client, turn} }` and the app's journal groups
them; `history_checkpoint` sends `Request::Checkpoint`. Offline, the server's own journal does the same.

## Live and offline mode

The server decides the mode on every call:

- **Live**: the app is running and listens on `<project>/.frankencanvas.sock`. The call is forwarded as a
  `fc_core::remote::Request` (Apply, UndoOwn/RedoOwn/UndoTransaction/History, Tree/Read/Search, TrashList,
  VersionSave/VersionCompare/VersionRestore, View, Status). The app applies it on its next
  frame, as one undo step, so the user watches the agent work. `media_import` copies the files into the shared
  assets folder itself and then sends one Apply per card.
- **Offline**: there is no socket, or the connection is refused, or `--offline` is set. The server edits the
  project folder itself. It takes `<project>/.lock` (waits up to 2 s; a lock older than 30 s counts as stale and is
  removed), loads `workspace.json`, applies the command, saves atomically and releases the lock. Undo and redo use
  an in-process journal of the changes made by this server, one step per turn. If `workspace.json` changed on disk
  since the last save, the server reloads it and clears that history.
- The live-only tools (`board_open`, `selection_set`, `view_set`, `app_status`) fail offline with
  "Frankencanvas isn't running; open the app to use this tool".

If the app accepts the connection but doesn't answer within 12 s, the call fails. It doesn't fall back to offline,
because the app may already have applied the change.

Don't use `--offline` while the app has the same project open: the app keeps its own copy in memory and will
overwrite the file on its next save.

## Tests

```bash
cargo test -p fc-mcp     # handler tests, item kinds and agent turns, a fake live app on the socket, a stdio session
cargo clippy -p fc-mcp --all-targets
```
