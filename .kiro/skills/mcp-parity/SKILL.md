---
name: mcp-parity
description: Frankencanvas rule. Every function, ability or action a user can do in the app must also be exposed as an MCP tool, so the user's harness (ACP clients such as Kiro or T3 Code, or any MCP host) can do it too. Use this skill whenever you add or change a user-facing feature, command, shortcut, menu item, tool, drag/drop behaviour or setting in Frankencanvas, and whenever you work on the MCP server, the command layer or `fc-core`.
---

# MCP parity: everything the user can do, an agent can do

> Owner (2026-11-22): every function, ability or action the user can do must also be added to MCP, so it can be used
> through ACP or MCP from the user's harness. We build around that from now on.

## The rule

A feature is **not done** until all of these exist:

1. **Command.** The action is one variant of `fc_core::command::Command`, a serde type with plain data and no egui
   types. It is applied by `fc_core::command::apply(&mut Workspace, &Command) -> Result<Outcome, CommandError>`.
2. **UI.** The UI (canvas, sidebar, toolbar, shortcuts, menus) **only emits Commands** for that action. There must be
   no second code path that mutates the model directly.
3. **MCP tool.** The `fc-mcp` server exposes the action as a tool with a JSON Schema input. The tool maps 1:1 onto the
   Command, plus read-only query tools for anything the user can *see*.
4. **Test.** A core test applies the Command. An MCP test calls the tool and checks the resulting workspace.
5. **Inventory.** The row in the table below is ticked, and `docs/HISTORY.md` says so.

If an action really cannot be an MCP tool, write down why in the inventory and mark it **UI-only**. Examples are pure
viewport feedback, such as hover-to-play. Default to exposing it.

## Architecture (target)

```text
 UI (egui)  ──emit──►  Command  ──apply──►  Workspace (fc-core)  ◄──apply── Command ◄── MCP tool call
                                                │                                        ▲
                                         project folder (workspace.json + assets/)       │
                                                                              fc-mcp (stdio JSON-RPC)
```

- **`fc-core::command`** is the single source of truth for mutations, and the only place undo snapshots are taken.
  - Commands address things by stable ids: `BoardId` + item `Id`. Positions are in world units.
  - Commands that create things return the new ids in `Outcome`, so agents can chain calls.
- **`crates/fc-mcp`** is a binary that speaks MCP over stdio (`initialize`, `tools/list`, `tools/call`; `resources/list`
  is optional). It has two modes:
  - **Live:** when the app is running, it forwards Commands to it over a local socket at
    `<project>/.frankencanvas.sock`. The app applies them on its next frame, so the user sees the agent work.
  - **Offline:** otherwise it opens the project folder itself, applies the Command and saves atomically
    (`project::save`). It holds `<project>/.lock` while doing so.
- **Media import** tools take absolute file paths or base64 bytes and go through `assets::import_file` / `import_bytes`.
- Tool names follow MCP rules (`^[a-zA-Z0-9_-]{1,64}$`): `snake_case`, noun first. Examples: `board_create`, `item_move`,
  `media_import`. Every tool gets a one-line description that says what the user would do in the UI to get the same result.
- Errors are tool results with `isError: true` and a plain message, such as "board 12 does not exist". Never panic.
- Harness config example for users (Kiro `.kiro/settings/mcp.json`, T3/ACP clients similar):
  ```json
  { "mcpServers": { "frankencanvas": { "command": "/path/to/modde-design", "args": ["mcp", "--project", "~/Documents/Frankencanvas"] } } }
  ```
  The app's executable serves MCP as `modde-design mcp` (releases ship only it); `fc-mcp` is the same server on its own,
  for development (drop `"mcp"` from `args`).

## How to add or change a feature (checklist)

1. Add or extend the `Command` variant and its `apply` arm in `fc-core`, with a unit test.
2. Make the UI emit that Command (`app.dispatch(cmd)`), and delete any direct mutation it replaces.
3. Add the MCP tool in `fc-mcp`: its schema, the mapping to the Command, the outcome as JSON, and a test.
4. Ask what happens to it when the thing that holds it is deleted, undone or restored (a composition when its
   frame is deleted, a key when its layer goes), and test that path too.
5. Update the inventory below and `docs/TODO.md` / `docs/HISTORY.md`.
6. Verify with `cargo test`. Then try the tool from a real MCP host, or with the stdio smoke script once it exists.

## Inventory of user actions (keep it current)

Status: `[ ]` UI only, needs MCP · `[~]` Command exists, no tool yet · `[x]` UI + Command + MCP tool · `UI-only` (with reason).

### Projects and boards
| Action (UI) | Planned tool | Status |
|:--|:--|:--|
| List projects and the board tree (sidebar) | `workspace_tree` | [x] |
| Search boards by name | `board_search` | [x] |
| New project | `project_create` | [x] |
| New board / design space inside a board (toolbar Board, context menu, sidebar; no folders any more) | `board_create` | [x] |
| Rename board | `board_rename` | [x] |
| Delete board and its subtree | `board_delete` | [x] |
| Move board into another / to top level (sidebar drag, breadcrumb drop) | `board_move` | [x] |
| Open board / go up (double-click card, breadcrumb, Alt+↑) | `board_open` (live only) | [x] |
| File in Drafts or move back to projects (Home project menu); read the filtered sections | `project_update` / `project_list` (`is_draft`) | [x] |
| Open, select or close a tab in this workspace | `document_tabs` (live view) | [x] |
| Follow a board or item link in the current workspace | `link_open` (live view); Windows activation resolves the configured startup workspace | [x] |
| Open another local workspace in a separate window | — | UI-only file picker and native window, not a document edit |
| Enable or disable the Windows or Linux handler for Modde links | — | UI-only; per-user OS registration requires an explicit local user gesture |

### Items on a board
| Action (UI) | Planned tool | Status |
|:--|:--|:--|
| Read a board's items, links, walls | `board_read` | [x] |
| Add note / text / wall / scene / rectangle / ellipse | `item_create` (kind + fields) | [x] |
| Draw a pen path | `path_create` (world points) | [x] |
| Edit note text, wall title, scene title/body, caption, name | `item_update` | [x] |
| Move / resize / rotate | `item_transform`, `items_move` | [x] |
| Style: fill, stroke, text colour, font size, corner radius (inspector) | `item_style` | [x] |
| Duplicate (Ctrl+D) | `items_duplicate` | [x] |
| Delete (Del) | `items_delete` | [x] |
| Bring forward / send backward | `items_reorder` | [x] |
| Put a card into a wall at an index / take it out | `wall_insert`, `wall_detach` | [x] |
| Connect two items, label a link, delete a link | `link_create`, `link_update`, `link_delete` | [x] |
| Select items (pointer marquee, keyboard marquee, click) | `selection_set` (live mode); `selection_set` takes the resulting IDs, not key presses | [x] |

### Media
| Action (UI) | Planned tool | Status |
|:--|:--|:--|
| Drop / paste / pick images, GIFs, videos (into a wall or at a point) | `media_import` (paths or base64, board, position or wall) | [x] |
| Play / pause a video | — | UI-only: hover/selection playback is viewport feedback; the file is unchanged |
| Image bank: search free images, add one with its credit (toolbar More / canvas menu "Image bank…", DR15.4) | `image_bank_search` (read; `commercial_use` and `orientation` are the window's filters), `image_bank_add` | [x] |
| Play a YouTube / Vimeo card in the mini player (double-click, "Play in mini player") | — | UI-only: playback in a browser window; the card is unchanged |
| Drag a link or an image in from a browser (a page becomes a link card, an image address an image card once it has downloaded; several land in a grid at the drop point) | `url_add`, `media_import` `{url}` | [x] on Linux (X11, XWayland) and Windows through the patched winit (`ipco1/winit`, root `Cargo.toml`); macOS and native Wayland have no browser drops, and paste (Ctrl+V of a link or an image) works everywhere |
| Web clipper (DR15.1): save a page, the text you selected or pictures from the browser extension into a board's Unsorted tray (toolbar popup, right-click menu); the extension talks to `fc-clip-host`, which runs the tool | `tray_clip` (fetches pages and pictures), `tray_add` (the command: items made straight in the tray) | [x] (`extension/web-clipper/`) |

### View and app
| Action (UI) | Planned tool | Status |
|:--|:--|:--|
| Undo / redo (Ctrl+Z, Ctrl+Shift+Z) | `history_undo`, `history_redo` | [x] |
| History window, Changes tab: what changed, who, when, kind, board; filters by person or agent, kind and period; survives a restart (the project's `.history/journal.jsonl`) | `history_list` (`since`, `until`, `author`, `kinds`, `board`, `limit`) | [x] |
| History window, Versions tab: Project / This board switch, save a version of one board, restore a board | `version_save` / `version_list` / `version_compare` (`board`), `version_restore` (`board` without `item`) | [x] |
| History window, Versions tab: View a version on the canvas (read only, bar with Restore, Duplicate and Back; Esc goes back) | `view_set` `view_version` / `leave_version` (live); `app_status` reports `viewing_version`; Restore is `version_restore` with `board` | [x] |
| History window, Versions tab: Duplicate as a new board or project; Rename | `version_duplicate` (also `version_restore` with `duplicate_as`), `version_rename` | [x] |
| Paste SVG markup as text (Ctrl+V, canvas menu Paste): the same sanitised image card an imported `.svg` makes | `items_paste_text` (text that is an `<svg>` document), `media_import` with the file's bytes | [x] |
| Save (Ctrl+S, autosave) | implicit: every tool call saves (live: the app saves) | [x] |
| Zoom in/out/100 %/fit, pan | `view_set` (live mode) | [x] |
| Toggle sidebar / inspector | `view_set` (live mode) | [x] |
| Light / dark theme (top bar menu, Home's moon/sun) | `view_set` `theme` (live); `app_status` reports it | [x] |
| Hide the interface (Ctrl+\, app menu "Hide interface", D-13) | `view_set` `interface_hidden` (live); `app_status` reports it | [x] |
| Share modal: copy the board link, copy the MCP config | — | UI-only: copies to the clipboard; the link is `board_info`'s `link` |
| Export board as image/PDF (canvas menu Export board ▸, item menu Export selection ▸) | `board_export` (live only: the app draws it) | [x] |
| Export the board's words as Markdown, text or Word, in reading order; every file of the board in one zip (Export board ▸ / Export selection ▸, DR14.1.3, DR14.1.4) | `board_export` `format` `markdown`, `plain_text`, `word`, `zip` (written from the data: live or offline; `items` limits it) | [x] |
| Present the board, the selection or the zones; next/previous slide (Ctrl+Alt+P, arrows, Esc) | `present` (live) | [x] |
| Lock editing for me (canvas menu, window menu, Draft inspector); select and inspect while locked; the lock is remembered across restarts | `view_set` `editing_locked`, `app_status`, `selection_set` (live); `view_state_read` lists `locked_boards` | [x] local only; server roles not included |
| Local agent cursor | Live command side effect, not a document edit | [x] Unix socket and same-user Windows named pipe; remote people need a server |
| Hide or show all comments (canvas menu View ▸ Show comments) | `view_set` `comments_hidden` (live) | [x] |
| Onboarding (first run, Help › Welcome tour): your name, your colour, the theme, how to start (sample, empty board, files) | `people_rename` (person 0), `prefs_set` `cursor_color`, `view_set` `theme` / `prefs_set` `theme_follows_system`, `project_import_sample`, `project_create`, `media_import` | [x] (the steps and the tips after them are UI-only view state) |
| Preferences: undo/redo buttons, 12/24 h clock, shortcuts on/off, new board grid and zoom; Settings › General (open on start, restore zoom and position, projects folder, check for updates) and Appearance (System theme, interface scale, reduce motion) | `prefs_set` (live) | [x] |
| Settings: Show in folder, Check now, About's links and Report a problem | — | UI-only: this computer's file manager, browser and network; no shared data changes |
| Shortcuts window (`?`) | — | UI-only: a reference; switching a shortcut off is `prefs_set` | 
| Quit (app menu, Ctrl+Q) | — | UI-only: closes this window; everything is saved first |
| Settings › General › Open on start (last board, Home, a new board) | `prefs_set` `opens_on_start` (`last_board`, `home`, `new_board`) | [x] |
| Settings › Canvas: avoid overlaps (also Arrange menu), double-click adds a note (also View menu, board inspector), Helpers (page for long notes, to-do title, done tasks bin) | `prefs_set` `avoids_overlaps`, `double_click_adds_note`, `suggests_page_for_long_notes`, `suggests_todo_title`, `shows_done_tasks_bin` (live) | [x] |
| Settings › Canvas › Suggest templates on new boards | `template_suggestions_set` | [x] |
| Design › View › Pixel grid, Pixel preview and Outlines; Settings › Canvas › Snap to pixel grid, Highlight layers on hover, and Ctrl+click opens the context menu | `prefs_set` `shows_pixel_grid`, `shows_pixel_preview`, `shows_design_outlines`, `snaps_to_pixels`, `highlights_design_layers`, `opens_context_menu_on_ctrl_click` (live) | [x] |
| Settings › Keyboard shortcuts › Keyboard layout (system labels or physical US positions) | `prefs_set` `keyboard_layout` (live) | [x] |
| Design › Find › Replace / Replace all (unlocked plain-text layers, literal case-sensitive text) | `design_apply` `replace_text` (`node` optional for first match on one layer) | [x] |
| Design › Nudge the selected path anchor | `vector_edit` with new world points; `prefs_set` sets `nudge_small_px` and `nudge_big_px` (live) | [x] |
| Design › Snap to other items on move and resize (ruler guides and layout tracks remain independent) | `prefs_set` `snaps_to_items` (live); position and size commands take the final coordinates | [x] |
| Design › Keyboard marquee selects visible layers | `selection_set` for the resulting selection; toolbar focus and marquee gestures are local UI state | [x] |
| Templates suggested on an empty board, chosen from its name and your own templates | `template_suggest` (read) | [x] |
| Settings › Canvas › Drawing: ink effect and magnet on when draw mode starts | `prefs_set` `draws_with_ink_effect`, `draws_with_magnet` (live) | [x] |
| Settings › Language and region: interface language (English, Español), number format, default currency | `prefs_set` `language`, `number_format`, `currency` (live; the MCP text stays English) | [x] |
| Minimap on/off (toolbar, View menu, board inspector) is saved with the preference | `prefs_set` `shows_minimap` (live); `view_set` `minimap` stays for this session | [x] |
| Note inspector › Text size (8–96, 14 clears it) | `item_update` `font_size` on a note | [x] |
| `/image` in a large page editor (a picture block `![caption](asset:<file>)`); `#tags` drawn in their label's colour | `page_update` with that Markdown line; the tag colour is the project label (`project_color_*`) | [x] |
| Agent-only (no UI yet): many items and their links in one call, find free space near an item, replace one page section, look at an image or a board, read a file's text in chunks (PDF, Word, Excel, CSV, HTML, web page), how to work on a Draft board | `items_create`, `place_find_space`, `page_section_replace`, `image_view`, `board_render`, `file_read_text`, `draft_guide` | [x] (UI: Layout menu lacks Tree/Flow; no section replace in the page editor) |
| Layout menu: Mind map from the first selected, Flow chart | `arrange_layout` `tree`, `flow` | [x] |
| Frame menu "Set as cover" / "Remove as cover"; the Design space card's picture | `frame_update` `is_cover`; `space_preview_read` (read, MCP image) | [x] |
| Image viewer "Download original" on an image with drawings (PNG with the strokes baked in) | `image_export` | [x] |
| Export / import a project as one file (canvas menu) | `project_export`, `project_import` | [x] |
| Open sample project (Home, app menu); the first run opens the same project | `project_import_sample` | [x] |

### Story (parked) and Motion (a launch mode; its tool list is MO26 in `docs/motion-funciones.md`)
| Action (UI) | Planned tool | Status |
|:--|:--|:--|
| Play story preview, choose a choice | `story_start`, `story_choose` | [ ] |
| Keyframes: set/remove key, easing, record | `key_set`, `key_remove` (+ `time`/`record` on transforms) | [x] |

### Motion mode (spec MO1–MO28; core and MCP 2026-12-01, MOA1; app and output 2026-12-01, MOA2; MOP1 awaits a person)
| Action (UI) | Tool | Status |
|:--|:--|:--|
| Many Motion edits as one undo step (every gesture of the Motion screen, `motion/edit.rs`) | `motion_apply` (`Command::Motion`) | [x] |
| Animate a frame (browser "Animate", mode switcher, Ctrl+N); output and composition sections; delete its animation (browser menu) | `composition_create`, `composition_update` (`format`, `scale` too), `composition_delete` | [x] |
| Quick animation menu (magic wand): fade / slide / scale in and out, stagger | `animation_style_apply`, `layers_stagger` | [x] |
| ◆ in the panel and the rows, Add keys button, Alt+Shift+P/S/R/T, auto-key drags and edits at the playhead; drag keys, Alt+arrows; Delete; Ctrl+V | `keys_set`, `keys_move`, `keys_remove`, `keys_paste` | [x] |
| Stretch keys in time (Alt+drag a selection's first or last key, MO10.5.1) | `keys_scale` (MOA3; the app sends one per key, `anchor` at the other end) | [x] |
| Composition length + a hold at the end (Output section's Duration) | `composition_update` (`duration_ms`, `extend_ms`) | [x] |
| Animate a main component: open it from the browser's Components section, key it like any composition; instances in other compositions play it (mark, read-only strip, properties section) | `composition_create` on a main, `keys_set` (fill takes `$variables`), `timeline_read` `instances` (MOA4) | [x] |
| An instance's own start and length for its main's animation (its bar drag; properties *Component animation*: Starts at, Length, Use the main's length) | `layer_timing_update` (`shift_ms`; `component_duration_ms`, `null` for the main's) | [x] |
| Snap to frames | `keys_quantize` (the app snaps each move to whole frames itself) | [x] |
| Quick animation menu: In / Out / Both, from the playhead or the layer's in/out point, fade, slide (any side), scale, rotate, bounce, blur; the "More…" window (duration, easing, angle, blur, chain after the layer's keys) | `animation_style_apply` (`style`, `side`, `angle`, `blur`, `anchor`, `chain`, `easing`; "both" is two operations in one `motion_apply`) | [x] |
| Stagger dialog: amount, order (selection, top layer first, left to right…), easing of the spread | `layers_stagger` (`interval_ms`, `order`, `easing`) | [x] |
| Delete a layer (Delete with no keys selected; its keys wait in the trash), rename (Enter), lock (Ctrl+L, Ctrl+Shift+L), stacking order (Ctrl+Alt+Up/Down) | `items_delete` + `trash_restore`, `item_update` `name`, `items_lock`, `layer_move` | [x] |
| Ctrl+D, and Ctrl+C then Ctrl+Alt+V (copied layers start at the playhead) | `layers_duplicate` (`at_ms`) | [x] |
| "Remove animation" on a layer or one property row (the value at the playhead stays in the design); Delete on the last keys (the last value stays) | `keys_remove` (`keep_value_at_ms`) | [x] |
| Reverse keys (key menu, property row menu, graph editor's Reverse) | `keys_reverse` (`around_ms` to reverse several picks as one selection) | [x] |
| Graph editor: drag keys in time and value, drag a segment's bezier handles; custom easing window's draggable curve | `keys_move` + `keys_set`, `keys_interpolation_set` (`ease_out` on the first key, `ease_in` on the second) | [x] |
| Graph editor: which curves show, fit all, fit selection, auto height | — | UI-only: view state |
| Key easing menu (right-click), F9, Shift+F9, Ctrl+Shift+F9, Ctrl+Alt+H, Custom… (Ctrl+Alt+K) | `keys_interpolation_set` | [x] |
| Drag a layer bar or its ends, `[` `]`, Alt+`[` `]`, Alt+Page Up/Down | `layer_timing_update` | [x] |
| Sequence layers | `layers_sequence` | [~] no app entry yet |
| Spring easing in the key easing menu (Spring, Bouncy spring) | `keys_interpolation_set` (`spring`, `spring_bouncy`, `{"spring": {"bounce": b}}`) (MOA5) | [x] |
| Drag a motion path's handles in the viewer, double-click a point to straighten it (MO14.2) | `motion_path_set` (MOA5) | [x] |
| Nest a composition: browser "Nest in …", drag a thumbnail onto the timeline (MO3.6, MO8.12.1) | `composition_nest` (MOA6) | [x] |
| Open a nested composition (double-click its row, "Open composition") | — | UI-only: opens a tab |
| Fit the composition to its content (MO1.4.3) | `composition_update` `fit_to_content` (MOA6) | [~] no app button yet |
| Eye and lock of a layer row | `layer_hide`, `items_lock` | [x] |
| Ctrl+D duplicates a layer with its keys | `items_duplicate` + `keys_copy` / `keys_paste` | [x] |
| Rectangle, Ellipse, Polygon, Star, Text tools in the viewer | `item_create` (+ `layer_timing_update` for the in point) | [x] |
| Line tool (drag) and Pen (G, clicks) in the viewer (MO2.2) | `path_create` (+ `layer_timing_update` for the in point) | [x] |
| Anchor point tool (Y), the panel's Anchor X and Y, double-click to reset (MO2.1.4) | `layer_anchor_set` (`x`, `y` in frame pixels, `is_centered`, `at_ms`, `keeps_in_place`); `anchor_x` / `anchor_y` keys through `keys_set` | [x] |
| Stroke group in the timeline and the panel's Stroke section: colour, opacity and weight keys of the first stroke | `keys_set` `stroke_color`, `stroke_opacity`, `stroke_width` | [x] |
| Scale handles in the viewer (per axis, Shift proportional), the panel's Scale X and Y (MO4.2, MO9.1) | `keys_set` `scale_x`, `scale_y`; `scale` is shorthand for both axes (no proportional track) | [x] |
| The panel's link button on Position and Scale (Figma's W / H button): linked is the unified row in the timeline, unlinked the separated X and Y rows; linked Scale edits keep the X to Y ratio | `layer_update` `separated_dimensions` (`position`, `scale`; the same flag as the timeline's "Separate dimensions"); the ratio is two `keys_set` calls | [x] |
| Motion browser's pages column: the pages of each design file ("Page 1"), the frames column follows the open page | `design_pages_read` (pages), `board_open` (live), `composition_list` | [x] navigation only |
| Ctrl+handle resize, the panel's Width and Height (MO4.2, MO6.3) | `keys_set` `width`, `height`, `x`, `y` when animated; `design_apply` `resize` / `update` at rest | [x] |
| The composition's pixel size in the panel (MO1.4) | `composition_update` `width`, `height` (resizes the Design frame) | [x] |
| Holding a tool's key keeps the tool only while it is down (MO2.1) | — | UI-only: tool choice is view state |
| Add to queue (Ctrl+M), remove a queue row | `render_queue_add`, `render_queue_remove` | [x] |
| Export (Output section), Render (queue tab): MP4, GIF, PNG sequence, WebM, Lottie; compatibility notes (MO22.4.1) | `composition_export`, `render_queue_render` (files only, each with `has_alpha` and `notes`; `composition_list` shows the notes; the app's progress is UI-only) (MOA7) | [x] |
| Send to Draft (browser, Design's frame menu) | `frame_send_to_draft` (`item_create` `FramePreview`) | [x] |
| The timeline, the browser; Ctrl+C on keys | `timeline_read`, `composition_list`, `keys_copy` (reads) | [x] |
| The viewer at the playhead | `composition_frame_render` (read, MCP images) | [x] |
| Time code field: type a time, `+10` or `-0.5s` from here, Alt+Shift+J (MO5.3); scrub the ruler | `playhead_set` (live; `time_ms`, or `entry` the way the field reads it, `composition`) | [x] |
| Open or close a composition tab, time zoom, fit the time axis, the panel that has the keyboard (`\`, a click) | `view_set` (live): `motion_open_composition`, `motion_close_composition`, `motion_time_zoom_px_per_second`, `motion_time_fit`, `motion_focus` | [x] |
| Settings › Motion: Show time as (time code, seconds, frames), duration and fps of a new composition, Snap to targets | `prefs_set` `time_units`, `default_composition_duration_ms`, `default_composition_fps`, `snaps_in_time` | [x] |
| Settings › Keyboard shortcuts: change or turn off keys, restore defaults, the shortcut sets (switch, save as, rename, delete) | `prefs_set` `custom_shortcuts`, `shortcuts_on`, `active_shortcut_set`, `renames_shortcut_set`, `deletes_shortcut_set`, `lists_shortcuts` (every id, its keys, level and panels) | [x] |
| Settings › Keyboard shortcuts, set menu › Save as… | `shortcut_preset_save` (live; `name`) | [x] |
| The timeline's time grid (footer menu: every frame, every 5 frames, off) | `time_grid_set` (`frames`, or `"off"`); markers, the work area, the poster frame, keys and bars land on it | [x] |
| Timeline gestures: drag keys with snapping, stretch a bar's end with Alt+drag, drag a layer row to reorder or nest it | `keys_move` (`by_ms`), `keys_scale` + `layer_timing_update`, `design_move` | [x] |
| Timeline: the footer's snap magnet and Shift (stick to the playhead, keys, layer ends, markers), marquee and range selection (Shift+click layers, drag on blank space), opening and closing property groups, Space-drag and right-drag pan, wheel zoom, maximize the panel (`` ` ``) | — | UI-only: pointer feedback and view state (spec 0.4.6) |
| Motion browser: grid or list view, sort, page counts | — | UI-only: view state |
| Play, pause, step, J/K/I/O, tabs' order, solo, reveal (P/S/R/T/U), graph editor, recording switch, frame preview lightbox | — | UI-only: view state (spec 0.4.6) |
| — (agent help) | `motion_guide` (read) | UI-only for agents: the workflow text |

### Projects (DR1)
| Action (UI) | Tool | Status |
|:--|:--|:--|
| Project details, status, cover, description; dashboard kanban drag | `project_update` | [x] |
| Duplicate a project | `project_duplicate` | [x] |
| Projects dashboard (grid, table, kanban, filter) | `project_list` (read) | [x] |
| Reopen where you left off, Recent row | `view_state_read` (read) | [x] |
| Project colours and fonts | `project_color_create`, `project_color_update`, `project_font_create` | [x] |
| Hashtags setting (DR6.10) | `project_update` (`uses_hashtags`) | [x] |
| Remove a project from recents (Home's project menu) | `recent_remove` (view state; live or offline) | [x] |
| Add a project to favourites (Home's project menu) | `favourite_add`, `favourite_remove` | [x] |
| Reorder favourites (drag a row of the sidebar's Favourites, or its menu's Move up / Move down) | `favourite_move` (`before`, the favourite it goes in front of; none = last) | [x] |
| Delete an entry straight from the Unsorted tray (the entry's trash button or menu "Delete"); Restore from the trash puts it back in the tray | `tray_delete`, `trash_restore` (`trash_list` rows say `from_tray`) | [x] |
| Open Home, its section, status filter, order and view | — | UI-only: view state |

### Boards (DR2)
| Action (UI) | Tool | Status |
|:--|:--|:--|
| Board settings: icon, colour, background, grid, snap, start zoom | `board_update` | [x] |
| Drop cards on a board card / move to board | `board_move_items` | [x] |
| Duplicate a board (subtree) | `board_duplicate` | [x] |
| Board summary, stable link | `board_info` (read) | [x] |
| Icon picker suggestions, custom icon image | `board_icon_suggest` (read), `board_icon_upload` | [x] |
| Board shortcut card | `item_create` (`BoardShortcut`) | [x] |
| Back / forward (Alt+←/→), deep link | `board_open` | [x] |
| Open a board in a new tab (board card menu, project tree "Open in new tab") | `document_tabs` `open` (live) | [x] (a board in a second OS window is not built: the tab strip is the in-window model) |
| Open an `fc://` link: `fc://board/..`, `fc://item/..`, `fc://page/..`, `fc://search?q=..` (command line, a launch handed to the running app, a click in another program) | `link_open` `url` (live) | [x] |
| Register `fc://` with the operating system (Settings > General > Open Modde links, Windows and Linux) | — | UI-only: this computer's per-user registry key (Windows) or desktop entry and `mimeapps.list` default (Linux), never the project; an agent shouldn't change the user's system |
| A second launch with a link hands it to the window that has the project open (`xdg-open fc://board/3`; Windows pipe, Linux and macOS Unix socket `.frankencanvas-link.sock`) | `link_open` `url` (live) | [x] the socket is the user's own click, so "Server for agents stopped" does not block it |
| A document outside any board in the project tree: new, open, copy link, delete | `project_page_create`; `workspace_tree` lists a project's `documents`; edit with `page_update`, delete with `items_delete` (both on the document's `board`), open with `page_open` / `link_open` | [x] |

### Canvas view (DR3)
| Action (UI) | Tool | Status |
|:--|:--|:--|
| Fit, fit selection, 100 %, minimap, double-click adds a note, avoid overlaps | `view_set` (live) | [x] |
| Select all | `selection_set` (live) | [x] |
| Space+drag, scrollbars, pinch, smart guides, snapping | — | UI-only: the commands carry exact positions |

### Item operations (DR4)
| Action (UI) | Tool | Status |
|:--|:--|:--|
| Create next (Shift/Ctrl+Enter), scale a selection, same size | `place_next`, `place_scale`, `place_match_size` | [x] |
| Design Scale (K): scale from a chosen anchor by handle or factor | `place_scale` | [x] |
| Select by kind or label | `items_find` (read) + `selection_set` | [x] |
| Copy, cut, paste, paste style, paste outside text | `items_copy` (read), `items_paste`, `items_paste_style`, `items_paste_text`; a pasted URL in the app = `url_add` | [x] |
| Synced copy, break the sync | `items_synced_copy`, `items_unsync` | [x] |
| "Make synced" after Ctrl+D on a Draft board (never in Design; Settings › Canvas › Helpers › Offer a synced copy when you duplicate) | `items_sync` (duplicates join their originals' sync group; refuses other kinds, frames, groups, zones and free walls), `prefs_set` `offers_synced_copy_on_duplicate` | [x] |
| Lock / unlock (Ctrl+Shift+L) | `items_lock` | [x] |
| Align, distribute, layouts (masonry, tree, flow), swap, make room, wrap in wall, connect, disconnect, convert | `arrange_align`, `arrange_distribute`, `arrange_layout`, `arrange_swap`, `arrange_make_room`, `arrange_wrap`, `arrange_connect`, `arrange_disconnect`, `arrange_convert` | [x] |
| Alt+drag duplicate, arrow nudge, lasso, Ctrl+click | `items_duplicate`, `items_move`, `selection_set` | [x] |

### Item kinds (DR5)
| Action (UI) | Tool | Status |
|:--|:--|:--|
| Page: edit, outline, analysis, export, open the editor | `page_update`, `page_read`, `page_export`, `page_open` (live) | [x] |
| Page export as Markdown, text, Word or PDF (editor's Export menu, DR5.3.7, DR14.2); several pages as one zip (selection menu "Export pages") | `page_export` (`format` `word`/`pdf`, `path`), `pages_export` | [x] |
| A video in a page (`/Video`, "Add a video from a file" in the page options, DR5.3.3) | `page_video_insert` (a file or a video card); the picture and play are UI-only | [x] |
| Link card, web video, map (add a URL, refresh preview) | `url_add`, `bookmark_update`, `bookmark_preview_fetch`, `map_update`, `map_preview_fetch` | [x] |
| Image: crop, adjust, replace, credit, info, gallery | `image_crop`, `image_adjust`, `image_replace`, `item_update` (`origin`), `image_info`, `project_images` | [x] |
| Image menu "Remove background" (a picture whose edges are one flat colour; refuses a busy background and says why) | `image_remove_background` (`ImageCommand::RemoveBackground`; undo brings the original back) | [x] |
| Image stack: stack, unstack, reorder, take out | `image_stack_create`, `image_stack_split`, `image_stack_reorder`, `image_stack_pull` | [x] |
| Image viewer zoom and pan | — | UI-only: viewing |
| File card: import, fill, page, save a copy | `file_import`, `file_update`, `file_export` | [x] |
| PDF viewer (double-click a PDF card): page, zoom, pan | - | UI-only: viewing. Its one action, "Show on card", is `file_update` `preview_page` |
| Drop a Word or Markdown file (a page), document card menu "Import text as a page" / "Import as a page" / "Add pages as images", the toast's "Split into cards" (DR14.3.1–2) | `document_import` (`into`: `page`, `cards`, `images`) | [x] |
| Video frame grab; speed | `video_frame_grab`; speed is UI-only (playback) | [x] |
| YouTube / Vimeo card "Grab frame ›" (cover, near the start, middle, near the end; DR5.8.3) | `video_frame_grab` `still` | [x] |
| Audio: loop region, sound, cover; play/pause/seek | `audio_update`, `file_import` (`item`); playback UI-only | [x] |
| Swatch: new, edit, palette from an image | `swatch_create`, `swatch_update`, `swatch_palette_from_image` | [x] |
| Font card: edit, upload, installed fonts, Google fonts | `font_update`, `font_import`, `font_system_list` (read), `project_font_create` (`source: library google_fonts`) | [x] |
| Font picker search (installed, Google Fonts, project; categories) | `font_search` (read) | [x] |
| A font used in a project is copied into it (picker pick, font card, text style; the app does it on its own) | `project_font_embed`; `design_apply`, `item_style`, `variables_set` do it too | [x] |
| Font picker's Recent section | — | UI-only: this computer's list in `prefs.json` |
| Eyedropper | — | UI-only: reads screen pixels, the picked colour goes through the swatch/colour commands |
| To-do: tasks, subtasks, move, transfer, clear done, title suggestion | `todo_update`, `todo_task_add`, `todo_task_update`, `todo_task_delete`, `todo_task_move`, `todo_task_transfer`, `todo_clear_done`, `todo_suggest_title` (read) | [x] |
| People for assignees and mentions ("Add a person…"; right-click a person in an assignees list, "Remove from people") | `people_add`, `people_rename`, `people_remove` | [x] |
| Table: columns, rows, cells, styles, merge, sort, filter, row pages, CSV | `table_*` (18 tools) | [x] |
| Kanban: columns, tickets, detach / attach ticket cards | `kanban_*` (11 tools) | [x] |
| Lines: free ends, style, routing, reconnect, waypoints | `line_create`, `link_style`, `link_reconnect`, `link_update` | [x] |
| Drawing: strokes, erase, hide, sketch card | `drawing_stroke_add`, `drawing_strokes_erase`, `drawing_erase`, `drawing_update` | [x] |
| Comment: add, edit, delete, resolve | `comment_add`, `comment_edit`, `comment_delete`, `comment_resolve` | [x] |
| Comment tool (`C` in Design, the toolbar's comment button): a click on a layer starts a thread anchored to it, which follows it; on empty canvas a free thread | `comment_start` (anchored), `comment_add` on a free card, `comment_anchor` | [x] |
| Comment images (attach under a message, Comments panel "Attach image…") and reactions per message | `comment_add` / `comment_attach` (asset ids), `comment_react` | [x] |
| Comments panel (View menu): tabs All, Unread, Mine, Resolved; "Mark all as read"; a thread's link; the layer-deleted note | `comment_list` (`filter`; each thread has `is_unread`, `anchor_is_deleted`, `link`), `comment_read` (local read marks in `view-state.json`) | [x] |
| Comments panel open or closed, pins grouped into clusters at low zoom | — | UI-only: view state |
| `@` list offers the agents that wrote in a thread | `comment_list` (`mentions`) reads the result | [x] |
| Comment on an item (item menu or inspector "Comment"): a thread anchored next to it, following it; detach; the open-comment count on each item; the thread's colour (inspector) | `comment_start`, `comment_anchor`, `comment_list` (read; `open_counts`), `item_style` `fill` | [x] |
| Comment on some words of a note or a heading (the text bar's Comment button with a selection; the canvas marks the words, the card quotes them) | `comment_start` / `comment_anchor` `quote`; `comment_list` shows `quote` and `is_quote_in_text` | [x] |
| Comment on a place of an item (item menu "Comment at this point"; a pin on the item) | `comment_start` / `comment_anchor` `spot` (fractions of the item's width and height); `comment_list` shows `spot` | [x] |
| Comment tool: a click places a pin thread (free at a world point, or on a frame at a spot, or about a dragged area) | `comment_start` `presentation: "pin"` with `at`, or `item` + `spot`, or `area`; `comment_list` shows `presentation`, `area`, `at` | [x] |
| Drag a pin to another place or frame (one undo step) | `comment_move` (`to`: `free` or `anchored`) | [x] |
| Popover menu: Delete thread (first author only); deleting a pin's first message | `comment_delete_thread`, `comment_delete` | [x] |
| Popover menu: Mark as unread | `comment_read` `unread: true` | [x] |
| Comment mode panel: search by text or person (`@me`), sort Newest / Unread, Open / Resolved | `comment_list` `query`, `sort`, `filter` | [x] |
| Mentions in comments (`@name`): a notice when an agent mentions the user; `@` in a reply offers the people list | notices are UI-only (Settings > Notifications); the text is `comment_start` / `comment_add` | UI-only |
| Agent review comments on a board: anchored, marked as the agent's | `comment_start` (`quote`, `spot`), `comment_list`; `draft_guide` §7 says how | [x] |

### Rich text (DR6)
| Action (UI) | Tool | Status |
|:--|:--|:--|
| Tick a checklist box, open/close a toggle | `rich_text_check_toggle`, `rich_text_fold_toggle` | [x] |
| Read a card's text by structure | `rich_text_read` (read) | [x] |
| Typing, toolbar, slash commands, mentions, emoji | the field's update tool (`item_update`, `page_update`, `todo_task_update`...) with Markdown | [x] |

### Organisation (DR7)
| Action (UI) | Tool | Status |
|:--|:--|:--|
| Free wall: create empty or around the selection, collapse, header, themes | `free_wall_create`, `free_wall_collapse`, `free_wall_update`, `free_wall_theme` | [x] |
| Free wall title, walls in sequence (Shift+Enter) | `item_update` `title`, `place_next` | [x] |
| Zone frame: create, rename, slide order | `item_create` `{"Zone": {}}`, `item_update` `title`, `zone_move` | [x] |
| Slides panel: drag a slide to another place (canvas menu Present ▸ "Arrange slides...") | `zone_move` (the panel itself is UI-only view state) | [x] |
| Present a free wall step by step (item menu) | `present` `{"mode": "wall", "item": <free wall>}` (live) | [x] |
| Slide transition between slides while presenting (Settings › Canvas › Presenting) | `prefs_set` `slide_transition` (`glide`, `fade`, `cut`; reduced motion always cuts) | [x] |
| Drag a task pill in the calendar to another day (My tasks) | `task_update` (`due_date`) | [x] |

### Design space cards on Draft (DR5.21)
| Action (UI) | Tool | Status |
|:--|:--|:--|
| Delete a space's card and keep the space (Delete; last card asks) | `board_card_remove` (or `items_delete` to trash the space too) | [x] |
| Drop images, colours, fonts on a space's card | `board_copy_items` | [x] |
| Another card of this space (Ctrl+D, card menu), link a space on another board | `item_create` `BoardShortcut` | [x] |
| The mode switcher's list of the project's spaces, with "No card" on the ones no Draft board shows (a space's other pages are not spaces) | `space_list` (read; `cards`, `is_empty`, `frames`, `cover`; `workspace_tree` carries the same `space` summary) | [x] |
| The picture on a space's card, versioned and kept on disk (redrawn when the space changes; text in the project's fonts; 3D layers drawn) | `space_preview_read` (read, MCP image; `version` changes whenever the space does) | [x] |
| Restore a deleted space from its shortcut card's Restore button | `trash_restore` | [x] |

### Design mode (spec Requirement 6) and SVG export (Requirement 5)
| Action (UI) | Tool | Status |
|:--|:--|:--|
| New design space (toolbar's design space button, context menu) | `board_create` (`kind: "Design"`) | [x] |
| Open a design space, Back to Draft, the mode switcher | `board_open` (live) | [x] |
| Frame sizes (G-01 presets, Frame tool menu): preset or size, name, fill, clip | `frame_create` | [x] |
| Frame tool drag | `item_create` (kind `{"Frame": {}}`, `size`) | [x] |
| Frame clip content | `frame_update` | [x] |
| Line tool | `path_create` (two points) + `item_style` | [x] |
| Layers panel: select, rename, lock | `selection_set` (live), `item_update` (`name`), `items_lock` | [x] |
| Layers panel: hide/show, drag to reorder | `layer_hide`, `layer_move` | [x] |
| Pages: list, add, rename, drag to reorder and open | `design_pages_read`, `design_page_create`, `design_page_rename`, `design_page_move`, `board_open` | [x] |
| Pages: add or remove a separator above a page | `design_page_set_separator`, `design_pages_read` | [x] (separator follows the page when it moves) |
| Layers and Pages: focus and activate named rows with assistive technology | `design_read`, `selection_set` (live), `app_status`, `board_open` | [x] (same selection and navigation paths as pointer activation; Layers disclosure is view-only) |
| Assets: open the source page of local components | `design_pages_read`, `design_read`, `board_open` | [x] |
| Draw a free-placement section around layers | `design_apply` (`section` insert and `move`) | [x] |
| Draw a slice and export its page region | `design_apply` (`slice` insert), `export_svg`, `design_render` | [x] |
| Draw an arrow on a design page | `design_apply` (`arrow`) | [x] |
| Design › Import web page… (URL, HTML file or pasted HTML as layers) | `design_import` (`url`, `file`, `html` sources), `design_apply` `import_layers` | [x] |
| Design › Import SVG as layers… / Convert to layers on an SVG card | `design_import` (`svg`, `file`, `card` sources) | [x] |
| Design › paste SVG or HTML from another tool builds layers | `items_paste_text` on a design space (routes to `design_import`) | [x] |
| Design Pencil and Comment tools | Existing `drawing_*` and `comment_*` tools | [x] |
| Properties: X, Y, W, H, rotation, opacity; radius, font size; fill, stroke, text colour, font family and weight; align to frame | `item_transform`, `item_update`, `item_style` (`font_family`, `font_weight`), `arrange_align` | [x] |
| Export as SVG…, Copy as ▸ SVG | `export_svg` (read-only; the file or clipboard is the caller's) | [x] |
| Layers panel fold, scroll | — | UI-only: view state |
| Text section: line height, letter and paragraph spacing, alignment, vertical alignment, auto width / auto height / fixed, case, italic, max lines | `text_typography` | [x] |
| Font picker (recent, project, installed and Google fonts), weight | `item_style` (`font_family`, `font_weight`) | [x] |
| Auto layout: add (Section "+", Shift+A on a frame), direction, gap, padding, alignment box, distribution, Hug / Fixed; remove | `layout_set`, `layout_remove` | [x] |
| Shift+A on a selection (wrap in a frame with auto layout) | `layout_wrap` | [x] |
| A child's Fixed / Hug / Fill, min and max, Ignore auto layout; constraints in a frame without auto layout | `layout_child` | [x] |
| Ruler guides: drag out of a ruler, move, drag back to remove | `ruler_guide_add`, `ruler_guide_move`, `ruler_guide_remove` | [x] |
| Tool groups (G-13), Ctrl+Shift+K image | the tools' own commands; the image is `media_import` | [x] |
| Assets tab: click a colour or font (fills or sets the selection), drag a colour, font or image onto the canvas | `item_style`, `item_create` | [x] |
| Rulers, Alt measurements, pixel grid, auto layout overlay | — | UI-only: viewing aids; nothing on the board changes |
| Group, Use as mask, Ungroup (Ctrl+G, Ctrl+Alt+M, Ctrl+Shift+G, properties panel) | `group_create` (`is_mask`), `group_ungroup` | [x] |
| Click picks a group, double-click enters it | — | UI-only: which item a click selects (`selection_set` selects members directly) |
| Polygon and Star tools (Y, J); corners, star, ratio | `item_create` (kind `{"Polygon": {"corners": 5, "star_ratio": 0.38}}`), `polygon_update` | [x] |
| Fill and Stroke rows: eye and minus on the shape's own fill and stroke; "+" adds a stroke over the others, each with its own weight, order buttons | `paint_update` (`strokes`, `is_fill_visible`, `is_stroke_visible`), `item_style` (a transparent `fill`, a `stroke_width` of 0 removes), `design_apply` `strokes` | [x] |
| Fills (solid, linear, radial, image), stroke position, dashes, caps, joins, effects (shadows, blurs), blend | `paint_update` | [x] |
| Vector edit: move points and handles, add, delete, corner/smooth (double-click a path) | `vector_edit` (the whole point list) | [x] |
| Vector edit bar: Cut (X) a path at a point (a closed path opens, an open one splits in two); Pen adds points at the end and closes; Lasso selects points (view state); Bend is the corner/smooth toggle | `vector_cut` (`index`), `vector_edit` | [x] |
| Design draw bar (Move, Pen, Brush, Pencil, brush picker, weight, colour): drawn strokes are drawing strokes | `drawing_stroke_add` (`tool`, `color`, `width`) | [x] |
| Flatten (Ctrl+E), Outline stroke (Ctrl+Shift+O), Boolean union/subtract/intersect/exclude | `vector_flatten`, `vector_outline`, `vector_boolean` | [x] |

### Design v2: the node tree (agent-first, 2026-11-27)
| Action (UI) | Tool | Status |
|:--|:--|:--|
| Tools, properties panel, Delete, Ctrl+D, layers drag, Replace: many node edits as one undo step | `design_apply` (`insert` subtrees with keys, `update`, `move`, `delete`, `copy`, `replace`; `Command::Design`) | [x] (app emits it: design-ux) |
| Layers panel drag into / out of a frame, between siblings; drop on a frame | `design_move` (`parent` + `index`, or `slot`) | [x] (app emits it: design-ux) |
| Look at the layers panel and the properties panel | `design_read` (read) | [x] |
| Warnings (overflow, clipped, outside, overlap, fonts, icons, contrast) | `design_check` (read) | [x] |
| Export as PNG, look at the frame | `design_render` (read, MCP image block; `save_to`) | [x] |
| Clipboard: automatic placement, Paste here, Paste over selection, Paste into selected frames, Paste to replace | `items_copy`, `items_design_paste` | [x] (replacement refuses protected subtrees and composition roots) |
| Copy as PNG (selected layers) | `design_render` (`items`; PNG output, never accesses the OS clipboard) | [x] |
| Copy properties, Paste properties (all, paint, typography, effects) | `items_copy_properties`, `items_paste_properties` | [x] (whole-layer typography, not individual rich-text runs) |
| Set or clear 3D transform, perspective and nested depth on a Design layer | `design_apply` (`update.projection`, `null` to clear); `design_read` (`projection`) | [x] (Beta; person scenario pending) |
| Export a whole projected Design context or its containing artboard as PNG | `design_render` (`save_to`, same depth compositor as the canvas) | [x] (Beta; person scenario pending) |
| Variables window (G-11): add, change, rename, remove, modes; a frame's or board's mode | `variables_set`, `variables_mode_set`, `variables_read` (read) | [x] (window: design-ux) |
| Icon picker | `icon_search` (read) + an `icon` node / `item_create` `{"Icon": {"name": …}}` | [x] (picker: design-ux) |
| — (agent help) | `design_guide` (read) | UI-only for agents: the workflow text |
| Create component (Ctrl+Alt+K; a selection that isn't one frame is wrapped first), component sets, variants | `design_apply` `component_create`, `component_combine`, nodes `component` / `component_set` | [x] |
| Place an instance (Assets tab: click or drag a component) | `design_apply` insert `{"type": "instance", "component": …, "overrides": …}` | [x] |
| Components UI (kit `05d · Design components system`): the context menu (Create multiple components, Add variant, Copy as instance, Swap instance, Push changes to main, Select all instances, Reset changes on a layer), the instance panel's per-group reset, Mixed, Restore main component, the swap, slot and property pickers, the canvas "+", a layer's Component property rows, Delete hiding a layer of an instance | `design_apply` `component_create_multiple`, `variant_add`, `insert`/`copy`, `instance_set`, `instance_push`, `instance_reset` (`groups`, `properties`), `main_restore`, `property_bind`, `component_properties` (`preferred`), `slot` (`preferred`), `delete`; `component_instances` for Select all instances | [x] |
| Instance section: variant selects, component properties, Go to main component, Reset all changes, Detach (Ctrl+Alt+B) | `design_apply` `instance_set`, `reset_overrides`, `detach`; go to main = `design_read`'s `component.main` + `selection_set` | [x] |
| Combine as variants (Ctrl+Alt+Shift+V, the multi-selection panel; plain frames get `Property 1=Default`, `Variant2`…) | `design_apply` `component_combine` | [x] |
| Main component panel: set a variant's values, rename a variant property or value, "Add variant" (copies a variant into its set) | `design_apply` `variant_set`, `variant_rename`, `variant_add` | [x] |
| Main component and set panels: Properties section (add a boolean or text property after the component exists, rename, change the default, delete) | `design_apply` `component_properties` | [x] |
| Instance section: swap the instance's own main (this page or another) | `design_apply` `instance_set` `component` (+ `component_link` for another page) | [x] |
| Frame inside a main component: Make slot / Remove slot (Slot section) | `design_apply` `slot` `{node, slot: true\|false}`; `design_read` marks slots with `slot: true` | [x] |
| Instance's copy of a slot: drop, paste or Add layers into it, Clear content (Slot section) | `design_apply` `insert` with the slot as `parent`, `move`, `copy`, `delete`, `replace`, and `slot` `{node, children: […]}` to replace all of it; paste = `items_design_paste` | [x] |
| Main component and set panels: Description field | `design_apply` `component_properties` `description` (or `description` on the `component` node); `design_read` `component.description` | [x] |
| Assets tab: insert a component that lives on another page of the space; the instance follows its main | `design_apply` `component_link` + an `instance` node | [x] |
| Edit a node inside an instance (any panel or tool) | the edit's own command; kept as an override (`components::Before`) | [x] |
| Variables window: collections, add and rename modes, boolean variables, aliases (colour picker's "Alias of") | `variables_set` (`collections`, `modes`, `mode_renames`, `"$alias"` values) | [x] |
| Properties panel Variables section: bind radius, gap, padding, font size, visibility, text style | `design_apply` `update` with `"$name"` / `text_style` | [x] |
| Assets tab: text styles (click applies to the selected texts) | `design_apply` `update` `text_style`; styles made with `variables_set` `text_styles` | [x] |
| Read a mood board's colours, images and fonts from a design space | `moodboard_read` (read) | [x] (the app shows the board itself; the Assets tab lists the project's images) |
| Find layers by name or path (agents), edit them by path | `design_read` (`path`, `name`), `design_apply` (a path as `node` / `parent`) | [x] (DA3) |
| Grid auto layout: columns, rows, row gap (Auto layout section, Grid); a child's column and row span (Layout section) | `design_apply` (`columns`, `rows`, `row_gap`, `column_span`, `row_span`, `grid_column`, `grid_row`, `cell_align_x/y`) | [x] (DA9) |
| Layout guides: add, kind, count, gutter, margin, eye, remove (Layout guide section) | `design_apply` (`guides`) | [x] (DA9) |
| Show or hide all layout guides (Ctrl+Shift+4) | — | UI-only: view state |
| Constraints of a child out of the auto layout flow | `design_apply` (`constraints`), `layout_child` | [x] |
| Flip horizontal / vertical (Shift+H, Shift+V, actions menu) | `design_apply` (`flip`) | [x] |
| Resize and rotate a multi-selection (its box's handles) | `design_apply` (`resize`, `rotate`) | [x] |
| Frame selected siblings (Ctrl+Alt+G) | `design_apply` (`frame_selection`) | [x] |
| Ungroup a free frame (Ctrl+Shift+G) | `design_apply` (`ungroup_frame`) | [x] (preserves world placement and stack; protected frames are refused) |
| Resize a free frame to its content | `design_apply` (`fit_frame`) | [~] menu integration pending |
| Snap to nearby path anchors, straight segments, or layout-guide tracks | Existing move / resize Commands take the resolved coordinates | UI-only: pointer feedback, not saved as a constraint |
| Enter an arithmetic expression in a numeric field | The existing property Command receives the resolved number | Parser only; inspector integration pending |
| Batch rename (Ctrl+R) | `design_apply` (`update` `name` per layer) | [x] |
| Tab / Shift+Tab to the next / previous sibling | `selection_set` (live) | [x] |
| Design Select: invert, same fill/stroke/font, matching siblings, counterparts across variants, or exact objects on the page | `design_selection_find` (`matching_page_objects` for the page-wide scope), then `selection_set` (live) | [x] |
| Design multi-selection: common width, height, base fill, stroke, opacity, radius and each corner, single-line text, and the font family, size, weight and colour of the texts in it (a mixed selection edits the layers that have the property) | `design_apply` (`update` per layer, one batch, one undo step) | [x] |
| Corner radius per corner (radius field, "Independent corners", radius handles on the canvas; frames, rectangles and images) and stroke width per side ("Independent sides"; rectangles and frames) | `design_apply` (`update`: `radius`, `corner_radii`, `stroke_width`, `stroke_widths`), `paint_update` (`stroke.sides`); `design_read` (`style.corner_radii`, `style.stroke_widths`) | [x] |
| Switch the variants or change one axis on selected instances of one component set | `design_apply` (`instance_set` with `component` or `variant`, one batch) | [x] |
| Design Arrange: Tidy up free siblings; Smart selection gap and inspector drag-to-reorder for an aligned free row or column | `arrange_smart_read` (read), `arrange_tidy` (`gap`, `reorder`) | [x] |
| Design Smart selection: infer regular grids; reorder with the same insertion slot from a canvas handle or the inspector | `arrange_smart_read` (`flow`), `arrange_tidy` (`reorder`) | [x] |
| Design Smart selection: duplicate, resize or delete a plain layer and reflow only the explicit selection | `arrange_tidy` (`edit`), `arrange_smart_reflow` | [x] |
| Actions menu (Ctrl+/) | the tools of each action it runs | UI-only: a menu over existing actions |
| Ctrl+= / Ctrl+- zoom the canvas | `view_set` (live) | [x] |
| Export ▸ Code… (HTML, CSS, Tailwind, React; Copy, Save folder…) | `design_export_code` (read; `format` picks html / tailwind / react / all; `save_to` writes the folder) | [x] (DA6, K3.3) |
| Copy as HTML, Copy as Tailwind, Copy as React (context menu ▸ Copy/paste as, Ctrl+Alt+C, Ctrl+Alt+Shift+C, Ctrl+Alt+Shift+R) | `design_export_code` (read; the clipboard is the caller's); its `html`, `tailwind` and `react` (+ `react_css`) are what the menu copies | [x] |
| Export assets section of a frame (K1.4): its images and logos with one set of size and format presets, "Export N assets" | `design_export_assets` (read; `presets`, `only`; `folder` writes the files) | [x] |
| Export section of a frame: presets ("+", scale, format, remove) and "Export <name>" | `frame_exports` (sets the list; `design_apply` `exports`; `design_read` `exports`), `frame_export_files` (writes the files to a folder) | [x] |
| Colour picker (kit G-07): square, hue, opacity, Hex / RGB / HSL field that also takes any CSS colour (`rgb()`, `hsl()`, a name), "On this page" colours, contrast line for a text colour | `design_apply` (`fill`, `stroke`, `color` take `#rrggbb[aa]`, `rgb()`, `hsl()`, a CSS name, `none`, `$variable`); `design_check` (the contrast it shows) | [x] |
| Eyedropper in a colour field, and the `I` key (picks a pixel of the window for the selected layers) | — | UI-only: reads screen pixels; the picked colour goes through `design_apply` |
| Picker's "Create variable" (a colour variable from the layer's colour, bound to it, one undo step) | `variables_from_color` (`board`, `node`, `field` `fill`/`stroke`/`color`, `name`, `collection`) | [x] |
| Variables window: pick rows (Ctrl and Shift click), "Copy as CSS" (`:root` and `[data-mode]` blocks) | `variables_css` (read; `names`, default every variable) | [x] |
| Variables window: "Duplicate" the picked variables (name-copy, every mode, one step) | `variables_duplicate` (`names`, `to` for one) | [x] |
| Variables window: "Import CSS", paste or open a `tokens.css` (`:root` = first mode, `[data-theme=dark]` / `prefers-color-scheme` = another mode; typed, capped, refuses hostile text) | `variables_import_css` (`css`, `collection`; notes list what was left out) | [x] |
| Template library: "Web UI kit" (button, input, card, nav bar components with tokens and text styles) on a design space | `template_apply` with `{"system": "web_kit"}`; `template_list` | [x] |
| Paste Design layers into another project: the variables and text styles they are bound to come along, by name; a name the destination has keeps its value | `items_design_paste` (`source_board` is the project it comes from) | [x] |
| Check tab of the left panel: the `design_check` list (Page or Selection), a row selects its layer | `design_check` (`ids`) | [x] |
| Text: per-span size and weight (`[word]{size=24 weight=700}`), the link popover (edit or remove a link's address) | `design_apply` `update` `rich_text` (the Markdown dialect, spans and links); `design_read` returns `text.rich_text` for a text with formatting | [x] |
| Assets tab, text styles: "+" creates one from the selection, edit it (every text using it follows), delete it (texts keep their values) | `variables_set` `text_styles` (create, change, remove); `design_apply` `update` `text_style` | [x] |
| Check tab, missing fonts: "Replace" swaps one font for another across the board and the project's text styles in one undo step | `variables_replace_font` (`board`, `from`, `to`); `design_check` lists the missing fonts | [x] |
| Fills panel: reorder fills (up and down), gradient bar with draggable stops, Linear / Radial / Angular, a stop or shadow colour bound to a colour variable | `paint_update` `fills` (`type` `angular` with `angle_degrees`; `stops[].variable`; fill order is the array order), `effects` (`shadow.variable`) | [x] |
| Background blur (Effects section; frosted frames draw the blurred picture behind them) and a gradient fill on a text (gradient text) | `paint_update` `effects` (`{"kind": {"type": "background_blur", "radius": …}}`), `fills` on a text; `design_render` and `export_svg` draw both | [x] |
| Auto layout section: Space around, Space evenly, Baseline alignment; grid cell column and row fields | `design_apply` `update` `justify` (`space_around`, `space_evenly`), `align` (`baseline`), `grid_column`, `grid_row`, `is_grid_cell_auto` | [x] |
| Auto layout flow: arrow keys move the selected children along the flow; dropping a dragged layer at the slot under the pointer; Ctrl+D seats the copy after the original | `design_move` / `design_apply` `move` (`parent`, `index` or `slot`; `design_read` gives the flow's order), `items_duplicate` | [x] |
| Design keys of Figma: Alt+A/D/W/S/H/V align, Alt+Shift+H/V distribute, Alt+Shift+A remove auto layout, Ctrl+Shift+] and [ bring to front and send to back, Ctrl+Y redo | `arrange_align`, `arrange_distribute`, `layout_remove`, `items_reorder` (`to`), `history_redo` | [x] |

### Branches (Design, I6; `fc_core::branch`, History window ▸ Branches tab and the review window)
| Action (UI) | Tool | Status |
|:--|:--|:--|
| Branches ▸ New branch: a linked copy of the open project, named "<project> · <name>" (I6.1) | `branch_create` | [x] |
| Branches tab: the list with each branch's state, changes on the branch, on main and conflicts (I6.8) | `branch_list` | [x] |
| Review window: every unit that differs, per board, what each side did, conflicts marked, the held operation, comment threads that would come along (I6.6) | `branch_review` | [x] |
| Review window ▸ Update from main (I6.3) | `branch_update` | [x] |
| Review window ▸ Merge into main (I6.7); a merge that meets conflicts is held until each is chosen (I6.10) | `branch_merge` (`choices`), `branch_resolve` | [x] |
| Review window ▸ Keep main / Keep branch on a conflict (I6.4) | `branch_resolve`, or `choices` of `branch_update` / `branch_merge` | [x] |
| Review window ▸ Cancel a held update or merge: main and the branch stay as they were (I6.10) | `branch_cancel` | [x] |
| Branches tab ▸ Rename, Archive / Restore, Delete (to the trash) (I6.8) | `branch_rename`, `branch_archive`, `branch_delete` | [x] |
| Comments made on a branch stay on it; a merge brings the threads whose layer is in main (I6.9) | part of `branch_merge`; `branch_review` `comments` counts them | [x] |
| Branches tab ▸ Open the branch / main | `board_open` (live) | [x] |

### Status (2026-11-22, after the DR1–DR6 run)
147 tools then, 208 after the Design layout run (2026-11-26), 218 after Design v2 (2026-11-27), 262 after Motion core (2026-12-01), 267 after Motion output (2026-12-01), 268 after MOA3/MOA4 (`keys_scale`, 2026-12-01), 270 after MOA5–MOA7 (`motion_path_set`, `composition_nest`, 2026-12-01) (`fc-mcp/tests/handler.rs` `ALL_TOOLS`, checked
against `tools/list`; `every_command_variant_has_a_tool` reads the `Command` schema). Every tool has an MCP test (`tests/core_tools.rs` covers the older board and item
tools). Gaps: story preview tools, board export, pages outside a board (DR5.3.8).
`image_origin_set` was removed: the credit is `item_update`'s `origin`.

## Don'ts

- Don't add a user action that mutates `Document`/`Workspace` from UI code directly. Route it through a Command.
- Don't put egui, file dialogs or pixels into a Command. Paths and plain numbers only.
- Don't make MCP tools that do more than the user could do, such as editing hidden fields or bypassing the cycle guard.
- Don't break the app when the MCP server is absent. Live mode is optional.
