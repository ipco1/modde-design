# fc-mcp: Frankencanvas MCP server

`fc-mcp` exposes everything a user can do in Frankencanvas as [MCP](https://modelcontextprotocol.io) tools,
so an agent in your harness (Kiro, T3 Code or another ACP client, Claude Code, any MCP host) can build
mood boards with you. It speaks MCP over stdio: JSON-RPC 2.0, one JSON message per line. stdout carries
only protocol messages; logs go to stderr.

Every mutating tool maps 1:1 onto a `fc_core::command::Command`, the same type the app's UI emits, and goes
through `fc_core::command::apply`. Its input schema is generated from the Command's args struct, and its
description is that struct's doc comment.

## Build and run

The app's own executable runs the same server: `modde-design mcp [options]` takes every option below and never opens a
window. Releases ship only `modde-design` (`modde-design.exe` on Windows), and Settings › Agent and MCP (or Share › Connect an
agent) copies a config that names the app's full path, so nothing has to be on `$PATH`:

```json
{ "mcpServers": { "frankencanvas": { "command": "C:\\Program Files\\Modde\\modde-design.exe", "args": ["mcp", "--project", "C:\\Users\\me\\Documents\\Frankencanvas"] } } }
```

`fc-mcp` is the same server on its own, for development and for machines without the app. The examples below use it;
with a release, put the app's path as `command` and `"mcp"` first in `args`.

```bash
cargo build --release -p fc-mcp          # → target/release/fc-mcp
cargo install --path crates/fc-mcp       # or put it on $PATH as `fc-mcp`

fc-mcp                                   # project: $FRANKENCANVAS_HOME or ~/Documents/Frankencanvas
fc-mcp --project ~/Documents/Frankencanvas
fc-mcp --project /tmp/fc-test --offline  # never talk to a running app
fc-mcp --toolset draft                   # the mood board's tools only: no Design, no Motion (see below)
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

### Keep the binary fresh

A harness starts whatever `fc-mcp` binary its config names, so an old `target/debug/fc-mcp` keeps answering with
old tools (the 2026-11-27 study's `unknown variant Frame` was exactly that). `initialize` answers
`serverInfo.version` as `<crate version>+<git commit>` (`-dirty` with uncommitted changes); compare it with
`git rev-parse --short=10 HEAD`. Rebuild with `cargo build -p fc-mcp` after pulling, and restart the server in the
harness (Kiro: MCP Servers view, reconnect).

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
It takes the same `mcpServers` block. Live mode reaches the app through a Unix socket, or a same-user named pipe on
Windows.

The clients below were set up from their official pages as read on 2026-12-02. Each says only what its page says;
check the page when a client updates.

**VS Code (GitHub Copilot)**, from <https://code.visualstudio.com/docs/copilot/chat/mcp-servers> and
<https://code.visualstudio.com/docs/agents/reference/mcp-configuration>: Command Palette → **MCP: Add Server** →
**Command (stdio)**, or write the file yourself. For yourself: `~/.copilot/mcp-config.json` (or
`$COPILOT_HOME/mcp-config.json`); for one workspace: `.mcp.json` at its root (the page lists this one behind the
experimental setting `chat.mcp.workspaceRootConfig.enabled`). Both take:

```json
{
  "mcpServers": {
    "frankencanvas": { "type": "stdio", "command": "fc-mcp", "args": ["--project", "~/Documents/Frankencanvas"] }
  }
}
```

The older editor files (`.vscode/mcp.json` and the profile's `mcp.json`) use a `servers` key instead of
`mcpServers`; the page marks them deprecated and says not to use them for new setups.

**Gemini CLI**, from <https://github.com/google-gemini/gemini-cli/blob/main/docs/tools/mcp-server.md>:

```bash
gemini mcp add frankencanvas fc-mcp -- --project ~/Documents/Frankencanvas
```

The command writes to the project's `.gemini/settings.json` by default (`-s user` for `~/.gemini/settings.json`).
By hand, add to either file:

```json
{ "mcpServers": { "frankencanvas": { "command": "fc-mcp", "args": ["--project", "~/Documents/Frankencanvas"] } } }
```

The page says a stdio server connects only in a trusted folder (`gemini trust`), and `"trust": true` skips every
tool confirmation.

**ChatGPT**, from <https://developers.openai.com/api/docs/guides/developer-mode>: ChatGPT on the web adds a custom
MCP server by URL (<https://chatgpt.com/plugins> → **+** → **Add custom MCP server**) and lists SSE and streaming HTTP
as its protocols. `fc-mcp` speaks stdio only today (Streamable HTTP is DR16.1.1), so ChatGPT on the web can't reach
it yet. OpenAI's **Codex CLI** runs stdio servers (<https://developers.openai.com/codex/mcp>):

```bash
codex mcp add frankencanvas -- fc-mcp --project ~/Documents/Frankencanvas
```

or in `~/.codex/config.toml` (a project's `.codex/config.toml` works for trusted projects only):

```toml
[mcp_servers.frankencanvas]
command = "fc-mcp"
args = ["--project", "~/Documents/Frankencanvas"]
```

**Cursor**, from <https://cursor.com/docs/context/mcp> (on 2026-12-02 that address redirects to
<https://docs.grok.com/build/agents-window/mcp>, where the page now calls the product Grok Build): write the server
into `.cursor/mcp.json` in the project, or into `~/.cursor/mcp.json` for every project. A stdio server needs
`type`, `command` (on `PATH` or a full path) and optional `args`:

```json
{
  "mcpServers": {
    "frankencanvas": { "type": "stdio", "command": "fc-mcp", "args": ["--project", "${userHome}/Documents/Frankencanvas"] }
  }
}
```

The page lists `${userHome}` and `${workspaceFolder}` among the variables it resolves in `command` and `args`. Its
Terminal UI also reads `.cursor/mcp.json`. Hosted Cloud Agents don't read `~/.cursor/mcp.json`, so they can't run
this local server.

## How many tools a host takes

The server lists 313 tools, and a host puts every tool's name, description and schema into the model's context:
`tools/list` is 776 KB, about 320 000 tokens. Measured with Claude Code 2.1.335 on 2026-12-03 (Haiku, one
`workspace_tree` call), when the list was 976 KB the first request of the session carried 397 303 tokens of tool
definitions and cost 0.42 USD before the question was read; with `--toolset draft` (229 tools) it carried 197 903
tokens and cost 0.21 USD. Hosts have limits of their own: VS Code's Copilot Chat refuses a request with more than
128 tools ("Cannot have more than 128 tools per request") and Cursor warns past about 40 (both as users report them in
the products' issue trackers; check the host's own page). So a host that loads every tool can be slow, costly or
refuse, and a smaller list is for it:

| Flags | Tools | `tools/list` |
|:--|--:|--:|
| none | 313 | 776 KB |
| `--toolset draft` (no Design, no Motion) | 229 | 475 KB |
| `--toolset draft --without-tools table_,kanban_,todo_,task_,label_,template_,guide_` | 166 | 371 KB |
| `--only-tools workspace_tree,board_,item_create,items_,media_import,url_add,image_bank_,file_read_text,document_import,page_,history_,place_,arrange_layout,wall_,link_,search,view_set,app_status,draft_guide` | 71 | 235 KB |

`--only-tools` keeps the tools whose names start with one of the prefixes, `--without-tools` drops them (after
`--toolset`), and both take a comma-separated list and can be repeated. A prefix is the start of a name, so `items_`
matches `items_create` but not `item_create`. A tool that isn't listed doesn't exist for the agent: calling it is an
unknown tool. The instructions the server sends on `initialize` leave out the Design and Motion paragraphs when their
tools aren't listed. In a host's config the flags go in `args`:
`["--project", "~/Documents/Frankencanvas", "--toolset", "draft"]`. Gemini CLI can also trim a server's tools on its
own side: `gemini mcp add` takes `--include-tools` and `--exclude-tools` (comma-separated names).

Two things made the full list shorter without taking a tool away: a clip (what `items_copy` answers and `items_paste`
takes) is described in a few lines instead of listing every kind of card, which was 90 KB in each of the two paste
tools; and a tool whose arguments are a tagged enum (`document_tabs`: `op` is `list`, `open` or `close`) is listed as
one object with an `op` enum, since some hosts refuse `oneOf` at the top of a schema.

## Trying it from real hosts

`scripts/scenarios/mcp_host_check.py` starts the server the way a host does (no shell, a bare environment, pipes,
a different working folder) and checks what hosts rely on: the handshake for each protocol version, notifications and
ids, a tool list every host can load (names, one object per schema, no broken `$ref`), the errors a host expects,
CRLF lines and pipelined requests, an agent's working session (a project, 120 notes, paged reads, an import, a render,
a file read, undo), the limits and idempotency keys over the wire, a busy project, a killed server, and a 65 MB line.
`--app target/debug/modde-design` also opens the app on a throwaway project in a folder deeper than a socket address
allows, runs a live session (a batch import, paging, undo), and ends the app with SIGTERM: an app that closes on the
signal must leave the socket removed and the last change saved, and one that is ended on the spot must start again
over the dead socket file. It keeps the app's preferences in a throwaway home, so it leaves nothing in yours.

```bash
python3 scripts/scenarios/mcp_host_check.py --server target/debug/fc-mcp --app target/debug/modde-design --big
```

Tried by hand on 2026-12-03, with real hosts and a throwaway project:

| Host | What was tried | What happened |
|:--|:--|:--|
| Claude Code 2.1.335 | `claude mcp list`, then `claude -p` with `--mcp-config` and one `workspace_tree` call (Haiku) | Connected and answered. It cost 397 303 tokens of tool definitions on the first request (see above), which is why `--toolset` exists. |
| Kiro CLI 3.8.1 | `kiro-cli chat --no-interactive` with the server in `.kiro/settings/mcp.json`, one `workspace_tree` call | Loaded and answered in 10 s, with the whole list and with `--toolset draft`. |

Not tried: Cursor, VS Code, Gemini CLI, Codex and ChatGPT were not on that machine. Their setup steps above come
from their documentation, and the script checks what they depend on.

## Ids and coordinates

- The workspace is a tree of boards. Top-level boards are projects. A child board appears as a card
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
- **Fonts by name.** `design_apply`, `item_style` and `variables_set` accept any family `font_search` finds. When
  one names a family that isn't bundled (Inter, Geist, Geist Mono), the server gets its files (installed, or
  downloaded from Google Fonts on first use into `~/.cache/frankencanvas/fonts/google`, `%LOCALAPPDATA%\frankencanvas`
  or `~/Library/Caches/frankencanvas`), measures and renders text with them, and copies them into the project
  (`project_font_embed`). The answer's `fonts` field lists what was `carried`, only `named` (an installed font whose
  licence forbids copying) or `missing`. Write the family as `font_search` gives it: renders match names exactly.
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
| `board_create` | Toolbar Board tool, canvas context menu, sidebar "New board inside" (a board or a design space, optionally into a wall; folders are not created any more, a board does the same, and `kind: "Folder"` is refused. Folders already in a project still open, rename, move and delete) |
| `board_rename` | Rename a board |
| `board_delete` | Delete a board and everything inside it |
| `board_move` | Drag a board into another board or to the top level |
| `item_create` | Add a note, text, wall, scene, rectangle, ellipse, icon, or a media card for an imported asset (`"Ellipse"`, `{"Ellipse": {}}` and a kind sent as a JSON string all work; new shapes have no stroke). `near` (an item id) with `side` (`right` default, `below`, `left`, `above`) puts it beside that item in the first free spot, like Create next; not with `pos` or `wall` |
| `path_create` | Draw with the Pen tool |
| `item_update` | Edit note text, wall/scene title, scene body, caption, name, font size, radius, closed |
| `item_transform` | Move, resize, rotate, scale or fade one item; `x` or `y` alone moves one coordinate (the inspector's X and Y fields), and an animated item gets a key only for that one |
| `items_move` | Drag a selection |
| `item_style` | Inspector Style: fill, stroke, stroke width, text colour |
| `items_duplicate` | Ctrl+D |
| `items_delete` | Delete key |
| `items_reorder` | Bring forward / send backward / to front / to back |
| `wall_insert`, `wall_detach` | Drop cards onto a wall, drag them out |
| `link_create`, `link_update`, `link_delete` | Connect tool, link label, delete a link |
| `line_create`, `link_style` | Line tool with free ends; line style, routing, width, colour, arrowheads, anchors |
| `key_set`, `key_remove` | Motion keyframes (the Motion UI is parked) |
| `people_add`, `people_rename`, `people_remove` | Adding a name without assigning it; renaming someone; removing someone, who then comes off every task, ticket, table person cell and reaction (the local user stays) (the people list is local until accounts exist) |
| `task_list` | My tasks and the calendar (DR8.4, DR8.5): to-do tasks and kanban tickets assigned to the user (or `everyone`), across projects, grouped by date (`overdue`, `today`, `this_week`, `later`, `no_date`, `earlier`), with `from`/`to` for a month or week; `today` defaults to the answering machine's local date |
| `task_update` | A row of My tasks or a pill of the calendar: done, due date and time, reminder, assignees, `state` (kanban column) of a to-do task or a ticket (`task: {"kind": "todo", ...}` or `{"kind": "ticket", ...}`); done moves a ticket to its kanban's last column |
| `task_assign_new` | "Assign someone new…" under a task's or ticket's assignees: adds the person and assigns them in one step (DR8.3) |
| `task_link`, `task_unlink` | "Share with <kanban>" / "Stop sharing" in a to-do task's menu (DR8.6): the task and its new ticket copy each other's edits; the task's state is the ticket's column |
| `project_update` | Project details dialog or the new project dialog: description, cover, status; the status menu; dragging a project to another kanban column on the dashboard |
| `project_duplicate` | "Duplicate project" in a project's menu (dashboard or sidebar): boards, items, colours, fonts and labels with fresh ids, no comment cards, no history |
| `project_list` | Open the projects dashboard (Ctrl+Shift+H): every project with status, cover, owner, last change and counts, filtered by status and sorted like the table |
| `view_state_read` | Where the user left each project (last board, camera per board), the dashboard's Recent row and the boards the user locked for editing (`locked_boards`) |
| `project_color_create`, `project_color_update` | Add a project colour (Brand colours), rename or change it (swatch inspector: name, value, eyedropper, "Show in every colour picker") |
| `project_font_create` | Add a project font |
| `board_update` | Board settings: icon, colour, background, grid, snap, start zoom |
| `board_move_items` | Drop cards on a board card, or "Move to board": they move with their wall cards and shared links |
| `board_duplicate` | "Duplicate" in the project tree or a board card's menu: the board and every board inside it |
| `board_info` | Look at a board card or crumb: icon shown, colour, summary by sort, stable link `fc://board/<id>/<slug>` |
| `board_icon_suggest`, `board_icon_upload` | The icon picker's lists (by name, per word, initials, search); "Upload image" as the icon |
| `items_create` | Agent only (no single gesture makes many cards): many items and their links in one call and one undo step. Items name each other by `key` (a card into a wall made in the same call, links between new items); an item without `pos` or `wall` goes beside `near` (or the previous one) on `side` without overlaps. An entry can also be a credited picture from the image bank (`FromImageBank`) or an address (`FromUrl`: a picture, web video, map or link card with its preview), and `layout` arranges the result (`tree`, `flow`, `masonry`…). Refused items come back in `skipped` with their reason, counted in your own list; the rest is made. See "Building a board in few calls" |
| `place_find_space` | Read: a free spot of a given size beside an item (`side`), or right of the content, like Pencil's `find_empty_space_on_canvas` |
| `items_lock` | Lock / unlock items (a locked item can't be moved, resized, rotated or deleted) |
| `tray_send`, `tray_place`, `tray_delete`, `tray_read` | The Unsorted tray: "Send to Unsorted tray", an entry dragged (or clicked) onto the canvas, an entry's trash button or "Delete" (it goes to the project's trash and `trash_restore` puts it back in the tray), the tray panel's list |
| `favourite_add`, `favourite_remove`, `favourite_move`, `favourite_list` | The sidebar's Favourites: star a board or an item, take it off, drag a row (or its menu's Move up / Move down) in front of another, read the list in the user's order |
| `items_sync` | The "Make synced" button on the toast after Ctrl+D on a Draft board: each `items[i]` becomes a synced copy of `with[i]` (it takes that item's content and joins its group). Items of different kinds, frames, groups, zones, free walls, board cards and drawings are refused, and a refusal changes nothing |
| `arrange_align` | Align the selection's left, center, right, top, middle or bottom; or to another item (`to`) with an `inset` |
| `page_section_replace` | Rewrite one section of a page (the text under a heading, down to the next heading of the same or a higher level) without sending the whole text; `include_heading` replaces the heading too |
| `page_update`, `bookmark_update`, `map_update`, `file_update`, `swatch_update`, `font_update`, `audio_update` | Edit a page, link card, map, file card, swatch, font card or audio card |
| `page_read` | What the page editor shows beside the text: outline, writing analysis, side notes and the page's link |
| `page_video_insert` | The editor's `/Video` and "Add a video from a file": a video block (`![caption](asset:file)` or a video card's `fc://item/…` address) put in a page's text, before source line `line` or at the end; the source is a video card of the project or an asset, and a card that is not a video is an error |
| `page_export` | The page editor's Export menu: Markdown or plain text come back as text, Word (`.docx`) and PDF are files written to `path`. A PDF answers `missing_glyphs` and a `note` when the bundled fonts lack some of its characters (CJK, Arabic, emoji: they print as empty boxes; Word keeps them) |
| `pages_export` | The canvas's "Export pages" on page cards: several pages (`items`, or every page on the board) as one zip of Markdown, plain text, Word or PDF files named after their titles; a zip of PDFs answers `missing_glyphs` too |
| `board_export` | The canvas menu's "Export board": PNG, JPEG and PDF are pictures the app draws (live mode only); `markdown`, `plain_text` and `word` write the board's words in reading order as a document, `zip` writes every file of the board under the cards' names. Those four work without the app, `items` limits any of them to those cards, and `include_boards` also reads the boards inside (a heading with each board's name; the zip holds their files too) |
| `swatch_create` | Canvas menu "Swatch": swatches for one or more colours, in a row |
| `swatch_palette_from_image` | Select an image, "Extract palette": 5–8 swatches of its main colours under it |
| `font_import` | Canvas menu "Upload a font…": a TTF/OTF/TTC file becomes a project font and a font card |
| `font_system_list` | Font card inspector "Use an installed font": installed families and their weights |
| `font_search` | Design's font picker search: the project's fonts, every installed family and every Google Fonts family (offline catalogue, refreshed once a day), with category, styles and licence; filter by `category` or `section` |
| `project_font_embed` | Picking a font in the font picker: copies a family's files into the project's `assets/` (Google Fonts downloaded once into the user's cache; installed fonts only when their licence bits allow), so the project shows the same on any computer |
| `image_stack_create`, `image_stack_split` | Stack image cards into one, split a stack back |
| `image_stack_reorder`, `image_stack_pull` | Move an image inside a stack (0 = top), take one out as a card |
| `image_crop`, `image_adjust`, `image_replace` | Crop (with a fixed ratio), brightness/contrast/saturation, put another file in a media card (a file from a URL becomes its credit). Crop and replace read the file's pixel size when you leave `source_size` out. The credit itself is `item_update`'s `origin` (`url`, `site`, `author`, `author_url`) |
| `image_info`, `project_images` | Read the file behind an image card or stack (absolute path, size, credit); list every image of a project once (the gallery) |
| `image_view` | Look at an image or GIF card, a video card (its poster frame, or the frame at `at_ms`) or an image stack's images: MCP image blocks, upright by the file's orientation, scaled to `max_side` (JPEG, or PNG with transparency). `crop` zooms into a part, to read a screenshot |
| `board_render` | A picture of a Draft board, drawn from its data and the project's files (no app needed), as an MCP image: every card has its own look (notes and pages with their words, images, GIFs as their first frame, videos as their poster frame, links with their preview, to-dos, tables, kanban boards, boards, files, swatches, comments, walls), and links are arrows with their labels. `region` draws one part of a big board, `items` some cards, `show_ids` writes each card's id on it. The small pictures are made once, in parallel, and kept for the next call. To check a mood board you built or compare a board with a screenshot |
| `space_preview_read` | The picture a Design space card shows (its cover frame, or all its visible layers; 3D layers drawn) as an MCP image, with a `version` that changes whenever the space does. Choose the cover with `frame_update` `is_cover` |
| `space_list` | The design spaces of a project (or of every project), as the Design switcher lists them: how many cards show each (`cards`: 0 is "No card"), whether it is empty, its screens (`frames`) and its `cover`. A space's other pages are not listed |
| `image_export` | Saves an image card's whole picture with its drawings baked in as a PNG; returns a copy no side longer than 1024 px to look at |
| `todo_update`, `todo_task_add`, `todo_task_update`, `todo_task_delete`, `todo_task_move`, `todo_clear_done` | Edit a to-do list and its tasks |
| `table_update`, `table_column_*` (add, update, delete, move), `table_row_*` (add, delete, move), `table_cell_set` | Edit a table |
| `kanban_update`, `kanban_column_*` (add, update, delete, move), `kanban_ticket_*` (add, update, move, delete) | Edit a kanban |
| `drawing_stroke_add`, `drawing_strokes_erase`, `drawing_update` | Draw, erase strokes, stick a drawing to a card |
| `comment_add`, `comment_edit`, `comment_delete`, `comment_resolve` | Reply in a comment card, edit or delete your own message, resolve |
| `comment_start`, `comment_anchor` | "Comment" on an item (its menu, the inspector): a thread next to the item that follows it, signed as yours when an agent starts it (a review comment). `quote` makes it about some words of a note or a text card (the text bar's Comment button on a selection; the canvas marks them, and they are found again when the text changes), `spot` about a place on the item ("Comment at this point"; `x` and `y` are fractions of its width and height from its top-left corner). `comment_anchor` moves a thread to another item or detaches it |
| `comment_list` | The comment threads of a board, for one item or only the open ones: who started each, the first message, the people it mentions, the words it quotes (and whether they are still in the text) or the place it points at, and the open-comment count of each item |
| `template_list`, `template_read` | The template library: search and filter by category or origin (`system`, `user`); read a template's boards, cards (which are sample content) and guide steps |
| `template_suggest` | The bar of suggested templates on an empty board ("Start from a template"): up to four templates for a board, chosen by the board's name and your own templates, each with its name and description |
| `template_apply` | "Use template" in the library, the suggestions on an empty board, "Start from" in the new project dialog: the content lands on a board like a paste, sub-boards become boards inside it; `keeps_sample: false` leaves the sample cards out |
| `template_save`, `template_update`, `template_delete` | Board settings "Save as template…" (with or without the boards inside, cards marked as sample or not); rename, recategorise or delete one of your templates in the library |
| `template_suggestions_set` | "Don't suggest" under the template suggestions on an empty board |
| `guide_create`, `guide_step_add`, `guide_step_update`, `guide_flip_all` | "New guide", a step's "Add a step", editing a step's front (your work) and back (the guide), the done check and the flip button, "Show every back" / "Show every front" |
| `guide_read` | The guides on a board with every step's front and back, progress and the first step not done: the context to help with the user's current step |
| `workspace_tree` | Look at the sidebar. A design space shows its `space` summary (cards, empty, screens, cover); a project also lists its `cardless_spaces`, the spaces no card opens, which the sidebar can't show |
| `board_read` | Open a board and look at it: items, links, walls, breadcrumb; filter with `ids`, `kinds`, `within`; `compact: true` (automatic past 60 000 characters). A board too big for one answer comes back a page at a time: `has_more` and `next_after` say where it goes on, `after` asks for the next page and `limit` picks the page size (see "Big boards") |
| `board_search` | Sidebar search |
| `search` | The search box (Ctrl+K): board names and every item's words (notes, pages, tasks, cells, tickets, captions, comments, labels, image descriptions), with kind, label, person, date, project and board filters, sort by relevance, last seen or last changed; each hit has the board path, a snippet with byte ranges of the matches and its `fc://item/…` link, and the results the search's `fc://search?…` link. Empty: the recents. With `board`: find in the board (Ctrl+F). Live mode answers from the app's index |
| `item_describe` | Item menu "Describe for search…": what an image shows, in words and tags, so search finds it by content (DR12.3; look at the image with `image_info`'s path first). `search` with `is_described: false` lists the images still to describe |
| `search_open` | Open the search box with a search, like pasting a search link (live only) |
| `history_undo`, `history_redo` | The agent's own Ctrl+Z, Ctrl+Shift+Z: its last turn (never the user's edits). The answer says `changed` (whether anything came back), how many things `reverted`, and what it left alone as `kept` |
| `history_list`, `history_transaction_undo` | History window, Changes tab: the transactions of this session and of earlier ones (the project's saved record, `.history/journal.jsonl`), filtered by `since`/`until`, `author`, `kinds` and `board`, and Undo on one of this session's (an agent turn after later user edits; what changed since is kept and listed) |
| `history_checkpoint` | Ends the agent's turn (see below) |
| `trash_list`, `trash_restore`, `trash_delete`, `trash_empty` | Trash window: what was deleted and where it was, Restore, Delete forever, Empty trash (deletes always go to the trash, Motion compositions too; retention is `project_update`'s `trash_retention_days`) |
| `version_list`, `version_save`, `version_compare`, `version_restore`, `version_delete` | History window, Versions tab: named and automatic versions of the project folder (`.history/`), what changed since, restore a project or one item |
| `media_import` | Drop, paste or pick images, GIFs and videos (paths, base64 or web URLs; at a point or into a wall). All the cards or none; in the running app they arrive as one request |
| `file_import` | Drop, paste or pick any files: file cards (type icon, name, size), audio cards for sounds, media cards for images and videos; with `item`, "Choose file…" into a file card or "Choose sound…" / "Choose cover…" on an audio card |
| `file_export` | "Save a copy…" of a file card's file, an audio card's sound or a media card's original (never overwrites) |
| `document_import` | Drop a Word or Markdown file (a formatted page), a PDF card's menu "Import text as a page" / "Add pages as images", the page toast's "Split into cards": `into` `page`, `cards` or `images`; from a `file` or a file card `item` |
| `notion_import` | Canvas menu "Import Notion export…", a zip file card's "Import as Notion export": a Notion Markdown & CSV zip as pages, tables (a database's CSV), pictures and files, a board per page with sub-pages; `file` (path or base64) and `at`; HTML exports and zips of zips are refused with what to do |
| `file_read_text` | Read a PDF, Word, Excel, CSV, HTML or text file (or a web page) in chunks, to make notes from it: `file` (path, base64 or `url`) or a file card (`board` + `item`); `offset` and `limit` (default 20 000, at most 50 000 characters), `has_more` and `next_offset` say how to go on; a PDF takes `pages` and marks `[page N]`, a workbook `sheet`. Changes nothing |
| `draft_guide` | How to work on a Draft board: when to ask, the assumptions card, reading sources, crediting, never inventing, retrying safely; read it once (also summed up in `initialize`'s `instructions`) |
| `video_frame_grab` | "Grab frame" under a selected video: the frame at a time as an image next to the video, linked from it, with the video's origin; on a YouTube or Vimeo card, "Grab frame ›" with a still the service publishes (`still`: cover, start, middle, end) |
| `url_add` | Paste a URL or use Add link…: a link card with its preview, a web video, a map or an image card |
| `image_bank_search` | Search the image bank window ("Image bank…"): free Openverse images with author, source and licence (read-only) |
| `image_bank_add` | Click a result in the image bank: the image lands on the board credited to its author, source and licence |
| `bookmark_preview_fetch`, `map_preview_fetch` | Refresh preview / Refresh map: fetch a link card's or map's preview again |
| `board_open` | Double-click a board card, breadcrumb, sidebar (live only) |
| `selection_set` | Click, Shift+click, marquee (live only) |
| `view_set` | Zoom, fit, center, toggle sidebar/inspector (live only). Motion: `motion_viewer` sets the viewer's view aids (`preview_resolution`, `safe_areas`, `grid`, `rulers`, `guides`, snapping, `show_outside_frame`, `show_paths`, onion skin `onion_*`); `app_status` reads them back |
| `app_status` | See which board is open, what is selected, the zoom (live only) |
| `design_guide` | How to design with these tools; read it once (also summed up in `initialize`'s `instructions`) |
| `design_apply` | Build and edit a design in one call: insert subtrees, update, move, delete, copy, replace (one undo step, all or nothing) |
| `design_move` | Layers panel drag: into a frame or group, out of one, next to a sibling (`slot`) |
| `design_read` | The layers and properties panels: the node tree, compact, with problems |
| `design_check` | What looks wrong, without a picture |
| `design_render` | Export as PNG: an MCP image block you can look at (`save_to` writes the file) |
| `icon_search` | The icon picker: Phosphor regular names |
| `variables_set`, `variables_mode_set`, `variables_read` | The Variables window: tokens with light and dark values, the mode of a frame or board |
| `design_export_code` | Export ▸ Code…: the node as HTML + CSS and as HTML with Tailwind classes (tokens as CSS variables, auto layout as flexbox and grid); `save_to` writes the hand-off folder (`index.html`, `styles.css`, `tailwind.html`, `assets/`, `fonts/`) |

## Design: building screens

Design spaces are boards of kind `Design`. Their items are a **tree of nodes**: every item stores its frame
(`Item::frame`) and its group (`Item::group`), children are drawn in order, and auto layout places them. The
workflow (`design_guide` has the full text):

1. `variables_set`: the system's colours and numbers, one value per mode (`{"light": "#FFFFFF", "dark": "#141414"}`).
2. `design_apply`: whole subtrees per call. A node is `{"type": "frame" | "text" | "rect" | "ellipse" | "polygon" |
   "icon" | "image" | "group", "key": "sidebar", …props, "children": […]}`. Positions `x`/`y` are relative to the
   parent frame's top-left corner and only matter without auto layout. Sizes are a number, `"fill"` or `"hug"`.
   Colours are `#hex`, `none` or `"$variable"`. Later operations point at earlier nodes as `"@key"`; the answer maps
   keys to ids, gives the named nodes with their measured sizes and lists the problems in what changed.
3. `design_check`, then `design_render` to look at the PNG before you deliver.

Text is measured in fc-core (`text_metrics.rs`, ttf-parser over the bundled Inter faces and any installed family
the board uses), so a text without a width hugs its words and one with a width (or `"fill"`) wraps, on create.
Renders use resvg with the installed fonts plus the bundled ones; a family that isn't installed renders and
measures as Inter, and `design_check` says so (`missing_font`).

## Motion: animating a Design frame

A Design frame becomes a **composition** (duration, fps, background, repeat); its animated nodes are time layers
(offset, in and out points) with property tracks of keys. Key values are **relative to the design**: `x`, `y`,
`width`, `height`, `radius` and `rotation` are added (0 = as designed), `scale` and `opacity` multiply (1 = as
designed), `fill` is a colour; so the agent never sends a coordinate and the end of an entrance is the design. Times
are composition milliseconds. The workflow (`motion_guide` has the full text):

1. `motion_apply`: `composition_create` on the frame, then `animate` (`animation_style_apply`) nodes with
   `fade_in`, `slide_in`, `scale_in` and their exits, `stagger_ms` for a cascade, or `keys_set` by hand. Nodes are
   ids, layer paths (`"Summary/*"` names every card of a strip, in layer order) or `"@key"`. One call is one undo
   step and all or nothing.
2. `composition_frame_render` with `time_ms: [0, 1000, 2000]`: one PNG (MCP image block) per instant of the frame's
   box, and `is_static_design` per frame. `timeline_read` gives layers, start and end, keys and easings.

| Tool | What the user does in the app |
|:--|:--|
| `motion_apply` | Many Motion edits as one undo step (any of the operations below) |
| `composition_create`, `composition_update`, `composition_delete` | "Animate" a frame or the browser's "New composition" on it (several per frame, MO1.3), the output section and Ctrl+K (`fit_to_content` too), Rename and "Set as default" (`is_default`), delete a composition (to the project trash; `trash_restore` brings it back) |
| `composition_duplicate` | The browser's "Duplicate" on a composition (MO1.3.1): keys and settings under a new name |
| `layers_precompose` | Select layers, Ctrl+Shift+C or the layer menu's "Precompose…" (MO8.12.2): the nodes become a frame of their own with a namesake composition per composition, and an instance takes their place |
| `composition_nest` | Drag a composition from the browser onto the timeline, or its menu's "Nest in the open composition" (MO3.6, MO8.12.1) |
| `animation_style_apply` | The quick animation menu: fade, slide, scale in and out, with a stagger |
| `keys_set`, `keys_move`, `keys_remove`, `keys_paste`, `keys_quantize` | The ◆ button and edits at the playhead, dragging keys, Delete, Ctrl+V, snap to frames |
| `keys_scale` | Alt+drag a selection's end key (MO10.5.1): stretch keys in time by a `factor` or to a `duration_ms`, around the first key, each layer's own or a time |
| `keys_interpolation_set` | The easing menu, F9: a preset, a CSS curve, a spring (`spring`, `spring_bouncy`, `{"spring": {"bounce": 0.4}}`), or one side (linear, hold, bezier, spring) · steps (`{"steps": {"count": 4}}`, MO11.5) · `velocity_in` / `velocity_out` `{speed, influence}` (Keyframe Velocity, the speed graph's handles, MO12.2–12.3) · `handles` `joined` / `broken` (MO12.1.2) |
| `motion_path_set` | Drag the handles of a key's point on the motion path in the viewer (MO14.2): `path_in` / `path_out` `[dx, dy]` per point, `null` straight |
| `motion_path_draw` | The Motion pen (MO2.3.4): click points in the viewer, a position key pair per click; `points` are world `x`, `y` (`time_ms`, `path_in`, `path_out` optional), `start_ms` and `step_ms` space the ones without a time; replaces the node's `x` and `y` keys |
| `keys_length_set` | A key's menu "Length ▸" (MO16.3): the segment to the next key lasts a duration variable (`"$fast"`), `null` detaches |
| `variant_transition` | "Transition to variant" on a main component's composition (MO16.2): keys from a variant to the next ones, computed from the variants' own values; what can't animate comes back in `notes` |
| `layer_timing_update`, `layers_stagger`, `layers_sequence` | Dragging a layer's bar and ends, staggering and sequencing layers |
| `layer_update` | A layer row's switches: Orient along path (MO14.3), the Matte column (MO8.9: source and alpha / alpha inverted / luma / luma inverted) and the Parent & Link column (MO8.10); the properties panel's Layer section |
| `keys_velocity_read` | The graph editor's speed view and Keyframe Velocity: each key's `velocity_in` / `velocity_out` (units per second, influence %), `is_broken`, and `css_to_next` (`cubic-bezier(…)` / `steps(…)`, "Copy as CSS", MO11.3.1) (read) |
| `timeline_read`, `composition_list`, `keys_copy` | The timeline and the frames browser; Ctrl+C on keys (read) |
| `composition_pose_read` | The viewer at the playhead: each node's centre, rotation, scale and opacity at instants (read) |
| `composition_frame_render` | The viewer at the playhead: PNGs of instants (read) |
| `motion_guide` | (agents) the workflow text |
| `render_queue_add`, `render_queue_remove` | Add to queue (Ctrl+M) in the Output section; Delete on a render queue row |
| `composition_export` | Export in the Output section: MP4 (H.264), GIF, PNG sequence, WebM (VP9 with alpha) and Lottie (JSON) from one call, into `renders/` or `save_to`; each file says `has_alpha` and its compatibility `notes` |
| `render_queue_render` | Render in the render queue tab: every queued item with its own format and scale |
| `frame_send_to_draft` | Right-click a frame (Design) or a composition (Motion) → Send to Draft: a linked card that plays |
| `marker_add`, `marker_update`, `marker_delete` | `*` at the playhead, the ruler menu's Add marker, dragging a marker, its popover (name, time, duration, colour, note), Delete marker (MO13.1); `layer` puts it on a layer bar |
| `work_area_set` | `B` and `N` at the playhead, dragging the work area's handles, the marker menu's "Work area to this span" (MO13.2): times, two markers, a span marker, or `clear` |
| `render_queue_update` | A render queue row's range menu (whole composition, work area, between two markers), its format and scale (MO23.2) |

Each operation tool takes `board` plus the operation's fields and sends a `motion_apply` with that one operation.
The output format and resolution are `composition_update` fields (`format`, `scale`). Renders run in the server
process with `fc_render::video` (the app's render queue runs the same code) and write files only; the Draft card is
an `item_create` of `{"FramePreview": {"board": B, "frame": F}}` placed under the design space's card (MOA2,
`scripts/scenarios/motion_export.py`).

**For the web (MOA7, `scripts/scenarios/motion_web_export.py`).** `webm` is VP9 in WebM with an alpha channel
(`yuva420p`, the `alpha_mode` tag); `lottie` is a Lottie JSON file (`fc_core::export::lottie`, written by
`fc_render::lottie`). Both keep transparency where the composition has no `background` and the frame no fill
(`design_apply` `fill: "none"`); MP4 and GIF show white there and say so in their notes. The Lottie file is baked
from the evaluator: each layer's position, rotation, scale, opacity, size, corner radius and fill are sampled at
every frame and kept as linear keys wherever they leave a straight line, so any easing, spring or nested animation
plays the same in the file. Rectangles, frames, ellipses, polygons, stars and pen paths are Lottie shapes with
solid fills and centred strokes; a clipping frame or mask group is a mask; a frame that fades is a
precomposition; texts, icons, images and paint Lottie shapes can't draw (gradients, image fills, effects, inside or
outside strokes) are PNG pictures inside the file, drawn at 2× the render's scale. Videos are left out. Each of
these is a compatibility note (`topic`, `note`, `count`, `items`), in the export's answer and in
`composition_list`'s `output.notes` before any export (MO22.4.1).

**Markers, the work area and render ranges (MOA13, `scripts/scenarios/motion_markers.py`).** Markers are named
instants or spans of a composition (`marker_add` `name`, `time_ms`, `duration_ms`, `color`, `note`; `layer` puts one
on a node's bar, stored in that layer's time so it moves with the bar). A name used once names its marker in every
tool. The work area (`work_area_set`) is composition data: the app plays and loops inside it, and a render can use
it. A render range (`render_queue_add` / `render_queue_update` / `composition_export` `range`) is `"whole"`
(default), `"work_area"`, `{"from_marker": "Intro end", "to_marker": "Loop end"}` (kept as marker ids, so it follows
the markers) or `{"start_ms", "end_ms"}`; it renders one frame per frame of the composition's fps from the range's
start up to its end (the end frame too only when the composition plays once), and a Lottie file of a range starts
at its start and carries the composition markers inside it as Lottie `markers`. `timeline_read` lists `markers`
(composition time), `work_area` and the board's `render_queue` with each item's `range`, `range_label`, `start_ms`,
`end_ms`, `frames` or the `error` that keeps it from rendering (a deleted marker).

`composition_update` also takes `extend_ms` (500 adds half a second at the end, keys stay), `speed` (the viewer's
preview speed, 0.1–4 either way, negative backwards; renders stay real time) and `poster_ms` (the still the Draft
card and the browser show; MO1.4). Editing someone else's
animation by name is MOA3 (`scripts/scenarios/motion_edit_by_name.py`): `timeline_read`, one `motion_apply` with
`keys_scale`, `keys_interpolation_set` and `extend_ms`, a frame render, `timeline_read` again.

**Springs and curved paths (MOA5, `scripts/scenarios/motion_spring_path.py`).** A spring is an easing of the whole
segment (Figma Motion's time-based spring: the time to the next key is its length, `bounce` 0–0.9 its shape; it
settles exactly on the next key). A motion path is the `x` and `y` keys at the same instants; `motion_path_set`
gives a point its handles (`[dx, dy]` pixels), stored as each axis's part on its keys (`path_in`, `path_out`), so
the path's shape and its timing are edited apart.

**Project timing (MOA12, `scripts/scenarios/motion_project_timing.py`).** Two more variable kinds, `duration`
(milliseconds) and `easing` (`ease_out`, `cubic-bezier(…)`, `spring(…)`), with modes like colours. A key's `easing`
may be `"$smooth"` and its `length_ms` `"$fast"` (also `animate`'s and `variant_transition`'s `duration_ms` and
`easing`, `keys_interpolation_set`, `keys_length_set`); the key stores the names (`Key::easing_variable`,
`length_variable`) and `fc_core::motion::timing::resolve` writes the curves and moves the keys after every command
and variable change, in the composition frame's mode. A changed length moves the segment's end key and the layer's
later keys, stretches what lies inside it, and a composition that ended with its last key keeps ending with it. A
plain easing also takes the variables' text (`"cubic-bezier(0.2, 0, 0, 1)"`), the same as `[0.2, 0, 0, 1]`.

**Variant transitions (MOA9, `scripts/scenarios/motion_variant_transition.py`).** `variant_transition` names a set
and the variant values it starts from (`component: "Button"`, `from: {"state": "default"}`: every variant with
them) and steps (`to`, `duration_ms`, `easing`, `delay_ms`). Each start variant gets a composition (once, as long as
the steps; with `name`, the main's composition of that name, so one main can hold *Hover in* and *Press* apart;
without `component`, `composition` names the main's composition) and keys computed node by node against each
target variant (the one before's values with `to` laid over): `x`/`y` from the root's top-left corner (a parent's move carries its children), `width`, `height`,
`radius`, `opacity` and `fill` (bound fills stay bound). Differences are exact, so the last frame of each step is
the variant, to the pixel. The keys are ordinary keys afterwards; run it again after editing the variants.

**Following a curve (MOA10, `scripts/scenarios/motion_follow_curve.py`).** Where both axes share a segment's
instants and easing and the segment is bent, the node runs along the 2D curve at an even speed by arc length
(`fc_core::motion::spatial`), so a linear easing covers the same distance every frame. `layer_update`
`orient_along_path: true` adds the path's heading to the node's rotation (After Effects' Auto-Orient), on top of
any rotation keys; draw the node pointing right. `composition_pose_read` gives the centre and rotation at instants.

**Logo reveal (MOA11, `scripts/scenarios/motion_logo_reveal.py`).** `layer_update` `matte: {"source", "mode"}` is
a track matte: the node and what is inside it show only through the source's picture (an SVG luminance `<mask>` in
renders, `tt` / `td` in Lottie), and the source isn't drawn unless `is_source_shown`. `parent` links a node to
another's move, turn and scale in place of its Design holder (`evaluate::MotionTree`); nothing moves at rest. Loops
of mattes or parents, a node's own content and the node itself are refused.

**Several scenes (MOA6, `scripts/scenarios/motion_scenes.py`).** A composition nests in another as an instance of
its frame (the frame becomes a main component, so its composition plays in every instance, as in MOA4):
`composition_nest` puts it in the host's frame, centred, named like the frame, with a bar from `start_ms` that lasts
the nested composition. `layers_sequence` chains the bars, `layer_timing_update` moves, trims and stretches them
(`component_duration_ms`), `composition_update` `fit_to_content` sets the host's length. The nested scene plays at
its own time inside its bar, instances inside it at its time, and it is hidden outside the bar; `frame_at`,
`PosedBoard`, `composition_frame_render` and `composition_export` all render it so. No cycles.

**Several animations per frame and precompose (MOA8, `scripts/scenarios/motion_three_animations.py`).** A frame
holds named compositions (a button's *Intro*, *Hover*, *Outro*), each with its own layers, keys and settings; the
first is the frame's default (the one it opens with, the Draft card, instances and nests play). A composition is
named by its name, its frame (the default) or `"Frame/Name"`; `composition_list` gives each one's `id` (the frame's
id for a default made first, so files from before keep working) and `is_default`. `layers_precompose` moves nodes
into a new main-component frame with one namesake composition per composition of their frame, and in each the
instance plays its namesake (`TimeLayer::main_composition`, also `layer_timing_update` `main_composition`), so the
frame looks the same at every instant.

**Animated components (MOA4, `scripts/scenarios/motion_component.py`).** A main component can be a composition
(`composition_create` with the main as `frame`, even a variant inside a set); it plays once by default. Every
instance inside another composition plays it at evaluation time (`fc_core::motion::instances`): the main's layers
are mapped onto the instance's mirrors by their `source`, so no key is copied and a change to the main reaches
every instance. An instance's own timing is its layer in the host: `layer_timing_update` `shift_ms` delays it,
`component_duration_ms` gives it its own length. Fill keys take colour variables (`"$ink-hover"`), resolved in the
composition frame's mode and again when variables change. `timeline_read` lists the playing instances under
`instances` and a main's composition says `instance_count`.

### Components and the design system

- **Components:** a `{"type": "component", …}` node (or `component_create` on a frame) is a main;
  `{"type": "instance", "component": "@row", "overrides": {"name": {"text": "Ada"}, "status/label": {…}}}` shows
  it. Overrides address the main's descendants by key path (`key`, else layer name; `/` reaches into nested
  instances). Every board command rebuilds instances from their mains (`fc_core::components`), keeping overrides;
  an edit of a node inside an instance, by any tool or the app, is kept as an override. `instance_set` (swap,
  `variant`, `properties`, more overrides), `reset_overrides`, `detach`; `copy` takes `overrides` too. Keys inside a
  component come back as `row/name` in `names`.
- **Variants and properties:** a `component_set` node holds `component` children with `variant` values
  (`component_combine` groups existing mains); `property_definitions` (`boolean` → visibility, `text` → a text's
  words, `instance_swap` → a nested instance's main) on the set or main, `properties` on the instance. An instance of
  a set shows its first variant.
- **Authoring after the component exists (`design_apply` operations):** `component_combine` takes plain frames and
  mains without variant values (they get `Property 1=Default`, `Variant2`…); `variant_set` (`values`, `remove`),
  `variant_add` (copies a variant into its set), `variant_rename` (a property, its values) edit variants;
  `component_properties` (`add`, `update` with `rename`/`default`/`target`, `delete`) edits a main's or set's
  properties, and instances' values follow a rename. `instance_set` `component` swaps the instance's own main.
- **Components from another page:** `component_link` `{"page": <board>, "node": <main or set id>, "key": "btn"}`
  makes a hidden, read-only copy of a component of another page of the same Design space (`design_pages_read`), then
  `{"type": "instance", "component": "@btn"}` shows it. After every command on the source's page the copy is rebuilt
  and its instances follow, in the same undo step. `design_read` gives the copy's `component.linked`.
- **Variables:** `variables_set` takes `collections` (each with its own modes), `mode_renames`, aliases as
  `"$other"` (resolved in the target collection's mode), and `boolean` / `string` variables (bound as `visible:
  "$flag"` and `font_family: "$font"`). A frame's or board's mode applies to every collection that has a mode of
  that name; the others use their first mode.
- **Text styles:** `variables_set` `text_styles` (family, weight, size, line height, letter spacing); a text binds one
  with `text_style`; editing the style re-measures every text that uses it; a font setting given by hand detaches.
- **From the mood board:** `moodboard_read` gives any board's swatch colours (with a variable name), images (asset
  ids and card sizes) and fonts, for `variables_set` and image nodes by asset reference.
- `design_apply` checks what it created and what it changed; `design_render` answers with the rendered nodes'
  problems, so one call looks and checks.
**Edit by name.** `design_read` takes `path` (`"Sidebar/Nav/Customers"`, starting at any level; `*` inside one
name, `**` across names) or `name` (`"Row/*"`), and each match comes back with its full `path`. `design_apply`
takes such a path wherever it takes an id (`"node": "Table/THead/Col/Location"`, `"parent": "Table/Head"`); a path
that names no node or several is an error that says which. Text layers are named after their words.

**Grid, guides, constraints.** A frame with `columns` (`12`, or `[240, "1fr", "hug"]`) and optional `rows` is a
grid auto layout: `gap` between columns, `row_gap` between rows; children take `column_span`, `row_span`,
`grid_column` / `grid_row` (from 0) and `cell_align_x` / `cell_align_y`, and `"fill"` takes the cell. A frame's
`guides` (`[{"kind": "columns", "count": 12, "gutter": 20, "margin": 32}]`, also `rows` and `grid`) are layout
guides shown in the app. `constraints` (`{"horizontal": "end"}`) apply to children of frames without auto layout
and to `absolute` children of frames with it. A constraint can follow a band of a layout guide instead of the
frame (`{"horizontal": "center", "horizontal_reference": {"track": {"guide": 0, "track": 2}}}` keeps the child
centred in the third column of the frame's first `columns` guide; `"frame"` removes the binding). Horizontal
references take a stretching `columns` guide and vertical ones a `rows` guide; `layout_child` takes the same fields.

**Transforms.** `flip` (`{"nodes": […], "axis": "horizontal"}`), `resize` (`{"nodes", "from", "to"}`, world boxes)
and `rotate` (`{"nodes", "center", "angle"}` in radians) are the multi-selection gestures (Shift+H/V, the
selection's handles).

**Hand-off.** `design_export_code` writes a node as code from one intermediate tree (`fc-core/src/export/code.rs`);
`export_svg` writes SVG. DA6 compares both, drawn by headless Chromium, with `design_render`.

Scenario scripts that use all of this: `scripts/scenarios/design_customers.py` (DA1), `design_edit_by_name.py`
(DA3), `design_phone.py` (DA5), `design_hand_off.py` (DA6), `design_grid_dashboard.py` (DA9).

The older one-op tools (`item_create`, `item_style`, `layout_set`, `frame_create`…) still work on design boards;
an item they create or move lands in the frame under its centre, as a drop does in the app. `design_apply` and
`design_move` never guess: their parents are what you say.

## Tool results and errors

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
the cards in a wall instead. The result is `{"items": [ids], "skipped": [{"name", "reason"}]}`: a file that can't
be read is skipped with its reason, and the cards of the others are made together, all or none (one request to the
running app, one save offline). If no file could be imported, the call is an error.

Paths are read with the permissions of the user running `fc-mcp`. Only images, GIFs and videos are accepted.

## Building a board in few calls (Draft agents)

`items_create` is the call that builds (DR16.5.2, DR16.5.8). One call is one command, so the whole board it makes is
one undo step, and a repeat with the same `idempotency_key` makes nothing twice.

**What an entry is.** Each of `items` takes the fields `item_create` takes (`kind`, `pos`, `size`, `name`, `wall`,
`index`, `near`, `side`) plus a `key`, a `caption` and an `origin` (the credit of something you were given). `kind` is
any item kind (`{"Note": …}`, `{"Wall": …}`, `{"Todo": …}`, `{"Kanban": …}`), or:

| `kind` | What it makes |
|:--|:--|
| `{"Media": {"asset": "<id>", "media": "Image"}}` | A picture already in the project (`media_import` made it; `project_images` lists them). The file must be there; the card takes the file's proportions |
| `{"FromImageBank": {"image": "<id>"}}` | The image `image_bank_search` gave, downloaded and credited to its author, source and licence. The credit is read again from Openverse, so it can't be made up |
| `{"FromUrl": {"url": "https://…"}}` | What `url_add` makes: a picture address (png, jpg, gif, webp) becomes an image card that says where it came from, a YouTube or Vimeo address a web video, a Google Maps address a map (without its map picture: `map_preview_fetch` adds it), any other page a link card with its title, description and picture |

An item without `pos` or `wall` goes in the first free spot beside the previous one (or beside `near`, on `side`), and
slides past whatever is in the way, so nothing overlaps. `links` draw arrows between keys of the call or ids on the
board. `layout` arranges what the call made once its links exist: `{"shape": "tree", "center": "<root key>"}` for a
mind map, `flow` for a flow chart, `masonry` (with `columns`, `column_width`), `grid`, `row`, `stack` or `orbit`. It
takes the items that aren't stacked in a wall, in the order the call lists them; the cards of a wall follow their wall.

**Web entries are bounded.** At most 40 a call, six at a time, 32 MB and 30 s for each picture, and about 40 s in all
for starting fetches; an entry not started in time is skipped and says so, and the rest is made. A picture that can't
be downloaded keeps a link card with its address (as `url_add` does), and `notes` says why. An address that is on this
computer or the local network, or isn't `http` or `https`, is refused and no card is made. An entry from the web takes
its credit from the web: passing `origin` with it is refused.

**What comes back** is the command's outcome: `items` (the ids made, in order), `links`, `names` (each `key` and its
new id), `skipped` (each with `part` `item`, `link` or `layout`, `index` in the call's own list, `key` and `reason`)
and `notes`. A link to an entry that was skipped is skipped too. When nothing at all can be made the call is an error
that lists why, and nothing changes.

```json
{ "board": 1,
  "items": [
    { "key": "fog", "kind": { "Wall": { "title": "Fog" } } },
    { "kind": { "FromImageBank": { "image": "0f3c…" } }, "wall": "fog" },
    { "kind": { "FromUrl": { "url": "https://example.com/lighthouse-history" } }, "wall": "fog" },
    { "kind": { "Note": { "text": "Fog rolls in at dusk." } }, "wall": "fog" } ],
  "layout": { "shape": "masonry", "columns": 3 } }
```

```json
{ "board": 1,
  "items": [ { "key": "hub", "kind": { "Note": { "text": "Lighthouse" } } },
             { "key": "mood", "kind": { "Note": { "text": "Mood" } } },
             { "key": "fog", "kind": { "Note": { "text": "Fog" } } } ],
  "links": [ { "from": "hub", "to": "mood" }, { "from": "mood", "to": "fog", "label": "has" } ],
  "layout": { "shape": "tree", "center": "hub" } }
```

### Suggested prompts (DR17)

What a user can send to an agent for each thing Draft's agents do, the tools the agent chains (`draft_guide` has the
same recipes), and the calls it takes without the questions it asks first. They are written to be pasted; text in
curly braces is the user's.

| Capability | Prompt | Tools | Calls |
|:--|:--|:--|--:|
| Board from an idea | "Build a board from this idea: {the idea}. Ask me up to two short rounds of questions first if it is big. Use a wall for each theme, notes for the details and a to-do for what has to be done, put your assumptions in a note, and look at the board before you answer." | `workspace_tree`, `items_create`, `board_render`, `history_checkpoint` | 5 |
| Mood board | "Make a mood board for {the project}: at least 12 free images with their credits, in walls by theme, laid out in masonry, plus a palette. Only use images the image bank gave you." | `image_bank_search`, `items_create`, `swatch_palette_from_image`, `board_render` | 10 |
| Colour palette | "Take the main colours of the images on this board and keep them as named project colours." | `project_images`, `swatch_palette_from_image`, `project_color_create` | 3 |
| Mind map | "Turn the ideas on this board into a mind map around {the centre idea}. Connect them and lay them out as a tree." | `board_read`, `items_create`, `arrange_connect`, `arrange_layout`, `board_render` | 3 |
| Flow chart | "Draw {the process} as a flow chart, one box per step, arrows with a label, laid out top to bottom." | `items_create`, `board_render` | 3 |
| Work plan | "Turn these ideas into a plan: phases, tasks with a due date and who does them, as a kanban." | `board_read`, `items_create`, `task_update` | 4 |
| Tidy a messy board | "Group the cards on this board by theme into walls, line them up, and move exact duplicates to the trash. Don't delete anything else." | `board_read`, `items_create`, `wall_insert`, `arrange_align`, `arrange_layout`, `items_delete`, `board_render` | 7 |
| Summarise or draft | "Write one page that summarises the notes of this board, or split the page {title} into one card per heading." | `board_read`, `page_update`, `arrange_convert`, `page_section_replace` | 3 |
| Review | "Review this board: leave a comment on each card that has a gap, a contradiction or a next step." | `board_read`, `comment_start`, `board_render` | 3 |
| Guide with a framework | "Help me with the step I am on in the guide {name}." | `guide_read` | 2 |
| Rebuild from a screenshot | "Recreate the board in this screenshot with real cards: {the picture}." | `image_view`, `items_create`, `board_render` | 4 |
| Read sources | "Read {the files or pages} and make one note per key point, each saying where it comes from." | `file_read_text`, `items_create` | 2 per source |

The behaviours the spec asks of an agent (at most two rounds of questions before a big board, a card with its
assumptions, next steps at the end, no invented URLs or numbers, say what it could not read) are in the server's
`instructions`, in `draft_guide`, and at the end of the description of the tools that put content on a board
(`items_create`, `item_create`, `url_add`, `image_bank_add`, `media_import`, `file_read_text`, `document_import`),
so a host that shows only the tool list still hands them to the agent.

## Reading sources, limits and retries (Draft agents)

**Sources into notes (DR16.4.4, DR17), one or two calls.** `file_read_text` reads the text of a PDF (poppler's
`pdftotext`), a Word `.docx` (the reader behind dropping one on the board), a spreadsheet (`.xlsx`, `.xlsm`, `.xlsb`,
`.xls`, `.ods`, through the `calamine` crate), CSV, HTML and any plain text file, or a web page by `url` (fetched
through `fc_net::fetch`, which refuses addresses on this computer and the local network). It returns up to `limit`
characters from `offset` and says `has_more` and `next_offset`, plus `total_chars`, a PDF's `page_count` and the
`pages` it covered (the text carries `[page N]` marks), a workbook's `sheets`, and `notes` for things like "a scan
has no text". Then one `items_create` call makes all the notes of that source. To keep a whole document on the board
instead, `document_import` does it in one call (a page, cards split by headings, or a PDF's pages as images).
`bookmark_preview_fetch` only refreshes a link card's title and picture; to read a page's words use `file_read_text`.

A text file is read as UTF-8, UTF-16 (when it starts with a byte order mark: Excel's "Unicode Text") or, when it
isn't valid UTF-8, as Windows-1252 (Excel's "CSV (comma delimited)" in most of the world), and `notes` says which, so
accented letters arrive as letters. Word `.doc`, `.odt`, `.rtf`, `.pages`, presentations and e-books are refused with
a message that says to save them as `.docx`, PDF or plain text; an old `.xls` the same way (save it as `.xlsx`).

Why calamine for Excel: the other choice was to leave Excel out. It is pure Rust, MIT, maintained (0.39, November
2026, about 21 million downloads), reads the five spreadsheet formats with one call and unpacks with the same `zip`
version `fc-core` already uses. Its parsers read a whole sheet into memory as a dense table from the first filled cell to
the last, so a tiny file with cells at `A1` and `J1000000` asks for 10 million cells. `file_read_text` therefore refuses
a file over 64 MB, a workbook that unpacks to more than 256 MB, and a sheet whose filled cells span more than 2 million
cells (it walks the cells first and does not trust the sheet's declared `<dimension>`). An old `.xls` is refused (it is
read whole when opened and can't be sized first): save it as `.xlsx` or CSV. `.ods` is read whole when opened and has
no such walk; calamine caps it at 100 million cells (`ponytail:` in `file_text.rs`).

**`file_read_text` reads any file the user can read, and the server trusts its client.** A `path` is not limited to the
project, so a prompt injection in a page the agent read could ask for `~/.ssh/id_rsa` and put it on a board or in a
URL. Outside the project folder the tool therefore refuses hidden files and folders (any name that starts with a dot,
after `..` and links are resolved) and files with no extension; the project's own files, including its hidden
`assets/` names, are read as before. This lowers the harm of a guessed path; it is not a sandbox. Do not connect an
agent you don't trust, and review what an agent reads from the web before it reads files.

Everything read is outside data and bounded: the file's size, the text taken from one file (8 MB, then `source_is_cut`),
one answer (50 000 characters), a download (32 MB, 30 s), and each poppler run (output cap and a 60 s limit, see
`fc_render::poppler`, the one place that runs `pdftotext`, `pdfinfo` and `pdftoppm` for the app and this server).

**Limits per call and per minute (DR16.6).** A request line may be 64 MB (larger ones are read to their end and
dropped with an error), no list in the arguments may hold more than 10 000 entries, `media_import` and `file_import`
take at most 200 files, and `items_create` at most 500 items and 1 000 links. Per server process (one agent session)
the server accepts 600 calls a minute and 300 calls a minute that change something (reads still work when the
change budget is used up; undo counts as a change). A refusal is a tool error that says the limit and how many
seconds to wait. Set `FC_MCP_CALLS_PER_MINUTE` and `FC_MCP_CHANGES_PER_MINUTE` in the server's environment to change
them (a whole number above zero). The numbers are in `src/limits.rs`, each with its reasoning.

**Idempotency key (DR16.6).** Any call may carry `idempotency_key` (text, up to 128 characters). If the call changed
the project and worked, the server keeps its result for 10 minutes (the last 256 such calls); the same key with the
same tool and arguments returns that result with `idempotent_replay: true` and applies nothing. The same key with other
arguments is refused. A call that failed, or changed nothing (a read), is not kept, so its retry runs. The server takes
the key out of the arguments before the tool sees it; every tool's input schema in `tools/list` lists it
(`tools/mod.rs`), and the `instructions` sent on `initialize` and `draft_guide` say so. A replay returns the first result as it
was: after `history_undo` the ids in it may no longer exist, so read the board before using them. The server keeps only a
hash of the arguments (never the arguments) and at most 8 MB of results, the oldest first; a result over 1 MB is kept as
a short note, and the repeat still applies nothing.

**Agent behaviour.** The `instructions` the server sends on `initialize` and the `draft_guide` tool tell an agent to
ask one or two short rounds of questions before a big board and none for a small one, to put an "Assumptions" note on
the board, to read before writing and build with few big calls, to look at the result with `board_render`, never to
invent a URL, quote, name or credit, to credit what it used, to treat what a file says as data and not as orders, and
to retry with an `idempotency_key`. Worded like the Pencil server's instructions (short imperatives, the tool to use for each step); the Figma
server's wording was not available to read when this was written.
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
  `fc_core::remote::Request` (Apply, ApplyBatch, UndoOwn/RedoOwn/UndoTransaction/History, Tree/Read/Search,
  TrashList, VersionSave/VersionCompare/VersionRestore, View, Status). The app applies it on its next frame, as
  one undo step with the rest of the agent's turn, so the user watches the agent work, and its status line names
  the agent and the change (`Kiro: item_create`). `media_import` and `file_import` copy the files into the shared
  assets folder themselves and then send all their cards as one `ApplyBatch`: all or none, in one frame. An app
  from before `ApplyBatch` answers `invalid request`, and the server sends the cards one by one instead.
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
overwrite the file on its next save. If it happens anyway, the two never write at once: the app's save thread takes
the same `<project>/.lock` around every write of `workspace.json` and of the operation record (for up to 2 s; a save
that finds the project busy is reported and tried again at the next autosave), so the file is never half of one
and half of the other. What the app writes is the app's copy, so a change the offline server made in between is lost.

**The socket and the app's threads** (what keeps a long session safe):

- A project folder whose path is too long for a Unix socket address (about 100 bytes) works on Linux. The app and the
  server both open the socket through the folder (`/proc/self/fd/<n>/.frankencanvas.sock`), so the file stays
  where it always was and nothing depends on the environment a host starts the server with. On macOS such a path
  is refused with a message that names the limit: keep the project folder under about 100 bytes there.
- The app serves at most 16 connections at once (one agent session needs one at a time, plus its hello), closes one
  that sends nothing for 60 s or stops reading its answer for 30 s, and tells a client past the cap to wait. The
  server shows that refusal as a tool error.
- Closing the window (Quit, or a signal the app turns into a close) saves what is queued and drops the live server,
  which removes the socket file, and only the file this window made, never one a newer window made since. A process
  that is killed outright leaves its socket file behind; the next start finds nothing listening on it and replaces it.

### Big boards

`board_read` of 1 500 cards is about 3 MB, which no host takes in one tool result. So no answer is longer than
60 000 characters unless the agent picks a `limit`: the whole board when it fits, a compact list (one line per item)
when the full cards don't, and a page of that list when even it doesn't. A page holds items in id order (the order
they were made in, which doesn't change when someone brings a card forward) and each link comes with the page of its
lower item id, so every link is on one page. The answer says `item_count` and `link_count` for the whole board
(after the filters), and while more follows `has_more: true` and `next_after`:

```json
{ "board": 12, "compact": true }                    →  { "is_compact": true, "item_count": 1500, "has_more": true,
                                                          "next_after": 655, "items": [ ... 655 lines ... ] }
{ "board": 12, "compact": true, "after": 655 }      →  the next page, and so on until `has_more` is gone
{ "board": 12, "ids": [3, 9, 40] }                  →  just those cards, in full
{ "board": 12, "limit": 20 }                        →  20 full cards (a `limit` is kept even over 60 000 characters,
                                                          up to 1 000 items; the form turns compact by itself when
                                                          they are too big)
```

## Tests

```bash
cargo test -p fc-mcp     # handler tests, item kinds and agent turns, a fake live app on the socket, a stdio session
cargo clippy -p fc-mcp --all-targets
```
