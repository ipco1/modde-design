# Phase 2 briefs (DR1–DR6 features)

Every phase 2 agent reads `docs/agents/dr0-6-run.md` (shared rules), `docs/agents/phase2-conflict-map.md` (hot
spots), `crates/fc-app/src/canvas/README.md` (where things go), then its own section below. Your spec lines are the
`DRx.y` and `DRx.y.z` lines of `docs/TODO.md` listed in your section: build every one of them, P0, P1 and P2, unless
the line needs accounts, a server or a section after DR6 (then do the smallest hook, `// ponytail:`, and say so).

Rules that differ from phase 1:
- **HISTORY:** don't edit `docs/HISTORY.md`. Write your entry in `docs/agents/history/<your-agent-id>.md`.
- **TODO:** tick only your own lines in `docs/TODO.md`. Don't move or rewrap other lines.
- **Shared files** (`command.rs`, `model.rs`, `app.rs`, `main.rs`, `lib.rs`, `Cargo.toml`s, `tools/mod.rs`,
  `cards/mod.rs`, `menu.rs`, `shortcuts.rs`, `canvas/mod.rs`, `kinds/mod.rs`): only additive lines (a `mod` line, a
  match arm, a field, a section line). List each in your report.
- **New dependencies:** allowed in your own crate's `Cargo.toml`; say why. Prefer pure Rust.
- **MCP parity** for every user action (Command + tool + core test + MCP test), per the mcp-parity skill.
- **Performance** at the target load (code-style §6): culling, caches with budgets, nothing slow on the UI thread.
- **Design:** v3 look (`docs/design/frankencanvas-v3.png`), AGENTS.md design rules, Phosphor duotone icons from
  official SVGs (`crates/fc-app/assets/`, `icons.rs`), colours and sizes from `theme.rs`. Mark invented UI
  `// ponytail:`.
- **Seams from S1** (see `canvas/README.md`): command sub-enums `Command::Project/Board/Items/Arrange` and one per
  kind, each with its own file and MCP tools file (tool names `<type>_<op>`, enforced by a test); per-area shortcut
  lists (`pub const BINDINGS` in your module, exact modifier matching); per-area `*State` fields on `FrankApp`;
  `Field::Part` + `Card::edit_part` for editing a part of a card inside its card file; `cards::ADD_ENTRIES` feeds
  the context menu and the toolbar's More menu; `canvas/snap.rs`; `color_picker::pick`; `fc-net` for HTTP.
- **Locked items** (`items::check_unlocked`) refuse moves, resizes and deletes: drop them from a mixed selection.
- Other agents work at the same time in the areas below. If you need something from another area, use what exists,
  add the smallest hook in your own files, and write a "Request for the lead" in your report.

## A1 · projects (DR1)
Spec lines: DR1.1–DR1.6 and their subfunctions. Owns `projects.rs`, `dashboard.rs`, `fc-core/src/project_info.rs`
(`ProjectCommand`), `fc-mcp/src/tools/project.rs`, `fc-core/src/workspace.rs` (project-level functions).
Notes: DR1.2 reopen where you left off (last board and camera per board, per person) can be local view state saved
next to `workspace.json`, with an MCP read of it; DR1.4 dashboard with thumbnails, table, kanban by status, recents
and filter; DR1.5 duplicate (fresh ids, no comments or history); DR1.1.1 from a template is DR9: hook only.

## A2 · boards (DR2)
Spec lines: DR2.1–DR2.7. Owns `breadcrumb.rs`, `boards.rs`, `canvas/cards/board.rs`, `fc-core/src/board.rs`
(`BoardCommand`), `fc-core/src/board_settings.rs`, `fc-mcp/src/tools/board.rs`.
Notes: board card summary by kind, automatic icon from the name (a keyword map to Phosphor icons) and an icon
picker, board colour (`color_picker.rs`), thumbnail (a cached low-res render of the child board, rebuilt when it
changes, with a budget), drop cards on a board card (`BoardCommand::MoveItems`; the drag end lives in A4's
`drag.rs`: expose a function A4 calls, and say so), back/forward history, project tree actions, a stable deep link
(`frankencanvas --board <id>` or a `fc://board/<id>` URL), board shortcuts (DR2.4), board settings (DR2.6, also
read by A3 for grid and snap), template is DR9 (hook only).

## A3 · canvas view (DR3)
Spec lines: DR3.1–DR3.7. Owns `canvas/camera.rs`, `canvas/hit.rs`, `canvas/overlays.rs`, `canvas/snap.rs`, new
`canvas/minimap.rs` and `canvas/grid.rs`, `canvas/paint.rs`, the view part of `fc-core/src/remote.rs` (`ViewSet`).
Notes: spatial index per board (rebuilt on change, not per frame) used by hit testing and culling, also for links;
Space+drag pan, scrollbars, pinch; fit selection, 100 %; minimap; dot grid and snap from the board settings, smart
guides; background menu entries (select all, background, file placeholder); a setting for double-click-to-note.
Measure: frame time on a heavy board in a release build before and after.

## A4 · create, select, move, resize (DR4.1–DR4.4)
Spec lines: DR4.1–DR4.4. Owns `canvas/pointer.rs`, `canvas/drag.rs`, `canvas/create.rs`, `canvas/handles.rs`,
`tool.rs`, `toolbar.rs`.
Notes: drag from the toolbar, ghost preview, one key creates at the cursor, create next (Shift+Enter, Ctrl+Enter
with an arrow), create inside a container; Ctrl+click, lasso, select a container's contents, select by kind or
label; axis lock, arrow-key nudge, move into a sub-board and to another board (`BoardCommand::MoveItems`, call A2's
drop function when it exists), resize rules per kind, resize a selection, equal sizes. Call `snap::snap_point` and
`snap::snap_size` (A3 fills them). The one-key shortcuts stay as they are (decision in `dr0-6-run.md`).

## A5 · clipboard, synced copies, delete, lock, order, item menu (DR4.5–DR4.9, DR4.16)
Spec lines: DR4.5–DR4.9 and DR4.16. Owns `clipboard.rs`, `inspector.rs`, `canvas/menu.rs`,
`fc-core/src/items.rs` (`ItemsCommand`), `fc-mcp/src/tools/items.rs`.
Notes: internal copy/cut/paste keeping relative positions (also across boards), plain text/image for other apps,
paste style, paste outside content (text → note, Markdown → formatted note, URL → bookmark, YouTube/Vimeo → video
bookmark, Maps URL → map, file → file card): the paste event arrives in `import.rs` (A10's): add one call there;
the newest clipboard content always wins; Alt+drag duplicate (the drag is A4's: expose a function and say so);
synced copies and breaking them; delete takes a container's contents; lock; layer order with Ctrl+Shift+↑/↓; the
full item context menu with an authorship footer. Split `inspector.rs`'s `item_panel` into sections first.

## A6 · arrange (DR4.10–DR4.15, DR4.17)
Spec lines: DR4.10–DR4.15 and DR4.17. Owns `fc-core/src/arrange.rs` (`ArrangeCommand`), `fc-mcp/src/tools/arrange.rs`,
new `canvas/arrange_menu.rs` (one section line in `menu.rs`).
Notes: align and distribute, auto layouts (row, stack, grid, masonry, orbit) as one transaction, swap, avoid
overlaps (with the setting) and make room, wrap the selection in a wall, bulk connect (chain, star, cycle,
disconnect), convert between kinds (note ↔ page, page → notes by headings, notes → page, notes ↔ to-do,
table → kanban). Masonry matters most: it's the mood board layout.

## A7 · page and comment card (DR5.3, DR5.18)
Spec lines: DR5.3 and DR5.18. Owns `fc-core/src/kinds/page.rs`, `kinds/comment.rs`, `tools/page.rs`,
`tools/comment.rs`, `cards/page.rs`, `cards/comment.rs`, `page_editor.rs`.
Notes: compact card and preview, the large editor (full screen or docked, with `fc_app::richtext::RichEditor`),
outline from headings, side notes, writing analysis (readability, words, sentences), export to Markdown and plain
text (PDF/Word export is DR14: hook only), a page outside any board in the project tree (DR5.3.8, needs a small
hook in A1's tree: request it). Comment card with a thread, resolve and reopen, authors from the people list.

## A8 · web: bookmark, web video, map, images from a URL (DR5.4, DR5.8.1, DR5.10, DR5.5.1 URL part)
Spec lines: DR5.4, DR5.8.1, DR5.10, and "from a URL" in DR5.5.1. Owns `crates/fc-net`, `kinds/bookmark.rs`,
`kinds/map.rs`, `tools/bookmark.rs`, `tools/map.rs`, `cards/bookmark.rs`, `cards/map.rs`, new `fc-app/src/net.rs`
(fetch worker), and the URL source in `fc-mcp/src/media.rs`.
Notes: preview fetch off the UI thread (Open Graph image, title, description, favicon), editing what shows, opening
in the browser, YouTube/Vimeo as a bookmark with an embed (thumbnail, opens in the browser), map from a Google Maps
URL (name, address, coordinates; a static view or a card), images from a URL stored as assets with attribution,
also as an MCP tool. SSRF rules are in fc-net.

## A9 · image and image stack (DR5.5, DR5.6)
Spec lines: DR5.5 (except the URL part, A8) and DR5.6. Owns `cards/media.rs` (image and GIF parts),
`media/still.rs`, `kinds/image_stack.rs`, `tools/image_stack.rs`, `cards/image_stack.rs`, new `image_viewer.rs`.
Notes: caption shown under the card, large viewer with zoom and pan, project gallery, draw on top (DR5.17.6 is A15:
coordinate through the drawing's `stuck_to`), crop and adjust, background removal (P2: skip unless cheap, say so),
download the original, replace, copy the path, sanitised SVG as vector (`resvg` is a dependency already),
attribution; image stack create, gallery view, split.

## A10 · file, video, audio (DR5.7, DR5.8.2–DR5.8.4, DR5.9)
Spec lines: DR5.7, DR5.8.2–DR5.8.4, DR5.9. Owns `import.rs`, `media/video.rs`, new `media/audio.rs` and
`media/pdf.rs`, `kinds/file.rs`, `kinds/audio.rs`, `tools/file.rs`, `tools/audio.rs`, `cards/file.rs`,
`cards/audio.rs`, and the video parts of `cards/media.rs` (A9 owns the image parts: keep your edits in separate
functions), `fc-core/src/assets.rs` (generic files).
Notes: import any file as a file card (type icon, name, size), PDF preview with `pdftoppm` when present (like
ffmpeg), size limit, file placeholder; video speed control, grab the current frame as an image next to the video and
linked to it, caption; audio card with player and loop region (an audio output crate if needed). Imports stay on
the worker thread with progress.

## A11 · swatch and font card (DR5.11, DR5.12)
Spec lines: DR5.11 and DR5.12. Owns `kinds/swatch.rs`, `kinds/font.rs`, `tools/swatch.rs`, `tools/font.rs`,
`cards/swatch.rs`, `cards/font.rs`, `fc-core/src/color/` (except `palette.rs`, A16's).
Notes: swatch values in high precision, shown format, card styles (Classic, Spec, Chip), automatic colour names,
picker and eyedropper from board images, palette extraction from an image (5–8 colours, on a worker), project
colours as the shared list in every picker; font card with sample text, name and weights, system fonts and uploaded
fonts as project assets.

## A12 · to-do (DR5.13)
Spec lines: DR5.13. Owns `kinds/todo.rs`, `tools/todo.rs`, `cards/todo.rs`.
Notes: Enter adds a task, Enter on an empty one leaves; Tab/Shift+Tab subtasks with progress; title suggested;
done dimmed, delete completed; due date chip and assignee chips (data from DR8.1/DR8.3, people list); reorder by
drag, also into another list. Task text is rich text where it makes sense.

## A13 · table (DR5.14)
Spec lines: DR5.14. Owns `kinds/table.rs`, `tools/table.rs`, `cards/table.rs`, new `fc-core/src/formula.rs`.
Notes: cell editing with Tab, Shift+Tab, Enter; every column type; formulas (`=`, A1 refs and ranges, SUM, IF,
MIN, MAX, COUNT, AVERAGE, errors marked), insert/delete/reorder/merge, sort and filter, document per row (hook to
A7's page), regional formats, CSV import and export. Cull rows outside the view on big tables.

## A14 · kanban (DR5.15)
Spec lines: DR5.15. Owns `kinds/kanban.rs`, `tools/kanban.rs`, `cards/kanban.rs`.
Notes: columns (add, rename, reorder, colour, delete with a target), tickets (create, drag between columns, full
detail with rich text description, labels, due date, assignees), a ticket on its own, readable colours on any fill.

## A15 · connectors and drawing (DR5.16, DR5.17)
Spec lines: DR5.16 and DR5.17. Owns `canvas/links.rs`, `fc-core/src/link.rs`, `tools/links.rs`,
`kinds/drawing.rs`, `tools/drawing.rs`, `cards/drawing.rs`, new `canvas/draw_mode.rs`.
Notes: free endpoints, waypoints and curvature, styles, routing (straight, curved, orthogonal), arrowheads, a
connector handle on hover at a card's edge, anchors that follow cards, labels; draw mode (pencil, highlighter under
the pencil, stroke and partial erasers), ink effect, straight lines with a modifier, a session as one transaction,
grouping strokes, magnet to cards, drawing on images, hide/show, sketch card. A draw tool goes in `tool.rs` (A4's:
one additive entry) and its input in `draw_mode.rs` (one hook line in `pointer.rs`).

## A16 · rich text in the app, notes and headings (DR6, DR5.1, DR5.2)
Spec lines: DR6.1–DR6.10, DR5.1, DR5.2. Owns `fc-core/src/richtext/`, `fc-app/src/richtext/`, `canvas/editor.rs`,
`cards/note.rs`, `cards/text.rs`, `fc-core/src/color/palette.rs`, `color_picker.rs`.
Notes: wire the engine into notes and headings (render with the layout cache, edit with `RichEditor`, checkbox and
toggle clicks as Commands), note colour and transparent, typing on a selected note starts editing, suggest
converting a long note to a page (A6 converts); DR6.1 palette in `color_picker.rs` (used by every other agent);
slash commands, mentions with a people popup, internal links that navigate and show broken targets, emoji picker
(emoji are content here, not icons), hashtags as labels behind a project setting. Measure a board with 300 rich
notes in a release build.
