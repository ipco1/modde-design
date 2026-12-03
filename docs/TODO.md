# TODO

> **This is a reference backlog, not the plan.** The plan is `docs/ROADMAP.md`: scenarios with numbers, run for real
> (agents with a fresh `fc-mcp`, people in the app). A line here is ticked only when a passing scenario uses it, and
> the line names that scenario (`(DA1)`, `(MP1)`). Lines ticked before 2026-11-27 were ticked by reading the code;
> treat them as "exists", not "works". Never report a share of this list as progress.

Built from `docs/draft-funciones-v1.01.md`, the owner's Draft mode spec (local only, gitignored; v1.01 replaces
`draft-funciones.md` and adds DR5.21, the design space card). The Design mode inventory is
`docs/design-funciones.md`; what we have of it is in `docs/design-gap.md`. The spec is a draft, so
this list follows it but isn't final, and there is more work outside it (last sections). Every function and
subfunction of the spec is listed, with its `DRx.y` id. P0/P1/P2 are the spec's priorities: P0 is the first usable
Draft, P1 the next pass, P2 later.

Legend: `[ ]` open · `[~]` partly done · `[x]` done · `(agent)` who owns it.

## Open decisions (owner)

- **Story** isn't in the draft: its modes are Draft, Design and Motion. Does Story go inside Draft, become its own
  mode, or wait? AGENTS.md still ranks it second.
- **Collaboration**: before or after Story? A public room on a VPS for the judges, or self-hosted only?
- **Sebastian**: the draft says he owns the UI. Add him to AGENTS.md?
- **Naming**: our `Wall` stacks cards in a column, which is the draft's **Column** (DR7.2). The draft's **Wall**
  (DR7.1) places cards freely. Rename ours, or keep "Wall" for the stacked one? Meanwhile (moodboard run,
  2026-11-26) the free one is `ItemKind::FreeWall` ("Free wall" in the UI) and the stacked one stays `Wall`.
- **Rich text** (DR6): a full editor, or Markdown-lite notes for Kiroween?
- **One-key tools** clash with the spec (appendix A). Spec: T to-do, R table, H heading, D document, L line.
  Ours: T Text, R Rectangle, H Hand.
- **Formatting**: there is no `rustfmt.toml`, and `cargo fmt --check` shows 567 diffs at rustfmt's default width
  (100). Proposal: `rustfmt.toml` with `max_width = 120`, then one formatting-only commit while no agent has open
  work (code-style skill §9).
- **The spec's Document (DR5.3) is `ItemKind::Page`** in code, because a board's content is already a `Document`
  (code-style §0). Keep "page", or rename the board content type?
- **New projects start as To-do** (`ProjectStatus` default, lead's judgment; the spec doesn't say).
- **Agent turn length**: a turn ends after 60 s without a change (`TURN_IDLE`), or on `history_checkpoint`. A guess.
- Recommendations for the open points below (video, frames, export, what to cut): `docs/agents/recommendations-2026-11-23.md`
- **YouTube / Vimeo inside the app** (DR5.8.1): today the card plays them in a mini player window (a Chromium-family
  browser's app window, `web/player.rs`) or the browser, because egui can't embed a web player. Still open: a
  webview (`wry`) over the selected card that follows the camera, if the video should sit inside the board.
- **Frames from YouTube / Vimeo** (DR5.8.3): no download. Options: the video's public thumbnails, or a screen-region
  capture the user makes while watching (desktop screenshot portal), saved as an image linked to the video and minute.
- **"Project" means two things**: the folder on disk (`project.rs`, `--project`) and a top-level board in the sidebar
  (`ProjectCreate`). Rename one of them? (code-style skill §0)

## Kiroween cut

Replaced on 2026-11-27 by the scenario order in `docs/ROADMAP.md` ("Order until the deadline"). The old function
cut (mood board v3, operation log, collaboration, MCP for the demo, SVG export, story) is in git history.

## Design A/B scenario evidence

- [x] A2.1 Reopen and reorder isolated pages with their separators (DA11, MCP).
- [x] B3.4 Frame, fit and ungroup without moving the children (DA-T3, MCP).
- [x] B4.5 Match exact visible subtrees at different page positions (DA-T2, MCP).
- [x] B5.3 Edit one variant axis without changing the others (DA-T2, MCP).
- [x] B13.1–B13.3 Depth, perspective and nested flattening (DA-T7, MCP).
- [ ] People passes for these scenarios; UI built, not tried by a person.

## Draft spec backlog (reference)

Every function (`DRx.y`) and subfunction (`DRx.y.z`) of the spec has a line here, in the spec's order. A subfunction
has its parent's priority unless the line says otherwise. Origin: M = Milanote, S = Storyflow, New = neither.
Status comes from reading the code, not from running the app.

### §0.4 Architecture principles
- [x] 1. Every change is an operation: a `Command` through one `apply`
- [x] 1. Operation record: id, transaction, author (user or agent), timestamp, the command (`fc_core::journal`,
  bounded log); the "before" is the transaction's undo snapshot. [ ] saved with the project (DR11.3, DR10.8)
- [x] 2. Agents use the same operations as the user (fc-mcp sends Commands); [ ] permissions per agent
- [x] 3. Every operation belongs to a transaction: one gesture or one agent turn undoes at once (`Journal`; agent
  turns end on `history_checkpoint`, 60 s idle, undo/redo or a user edit; see fc-mcp README)
- [x] 4. Autosave, no save button (Ctrl+S also works); [ ] continuous sync between users (DR10.6)
- [x] 5. Colours, fonts and images are project assets that Design and Motion can reference: images and files in
  `assets/<hash>`, colours and fonts in `ProjectInfo` with workspace-unique ids (`project_color_create`,
  `project_font_create`). [x] generic file import (any type, for DR5.7; A10)

### §1 Data model
- [~] 1.1 Entities. Have: project with description, cover, status and dates; board with icon, colour, background,
  grid, snap, start zoom and dates (order = `projects` / card order); item; connection (`Link` with free ends and
  style); assets for images, video and files, project colours and fonts; labels (data only); a local people list
  (one local user); comment threads (comment card); operation and transaction (`Journal`). Missing: owner,
  members, roles (cloud / DR10); template, guide (DR9); notification, agent connection (DR10, DR16)
- [x] 1.2 Common item fields: id, kind, board, container (`parent`), position, size, z, fill, `caption` (every
  kind; old media captions migrated), `is_locked`, `is_hidden`, `labels`, `reactions`, `created` / `edited` (author
  and time, stamped by `apply`), `synced` group. [x] command to lock (`items_lock`, DR4.8); [ ] commands to hide,
  label, react, sync (DR5.17.7, DR7.4, DR7.5, DR4.6)
- [x] 1.3 An item lives on one board; [ ] board shortcuts and synced copies for showing it in several places
- [x] 1.3 Positions inside a stacking container follow the container; [ ] free positions inside a free wall
- [x] 1.3 Deleting sends to the trash instead of removing for good (`fc_core::trash`, R5)

### DR1 Projects and entering Draft
- [x] **DR1.1 Create a project** (P0 · M+S): name; description and cover through `project_update` (F1); new project
  dialog with name, description, status and cover, from the sidebar "+" and the dashboard (A1)
  - [x] DR1.1.1 Create from a template: "Start from" in the new project dialog applies the template to the new root
    board in the same undo step; agents chain `project_create` + `template_apply` (R4)
  - [x] DR1.1.2 An agent creates a project (`project_create`); [ ] behind a permission (DR16.6)
- [x] **DR1.2 Reopen a project where you left it** (P0 · New): last project, last board per project and camera per
  board for the local person in `view-state.json`, restored at startup and when a project opens; `view_state_read`
  (A1). Mode is stored (only Draft exists). [ ] per user for real once accounts exist (DR10)
  Rule: switching mode doesn't reload the project
- [x] **DR1.3 Project status** (P1 · S): Backlog, To-Do, In Progress, Completed: data, `project_update`, shown in
  `workspace_tree` (F1); status in the project details dialog, the project menu (sidebar and dashboard) and the
  kanban (A1)
- [x] **DR1.4 Projects dashboard** (P1 · S): Ctrl+Shift+H or the house button; `project_list` (A1)
  - [x] DR1.4.1 Thumbnails: the cover or an automatic thumbnail of the root board (drawn from its cards, capped;
    [ ] swap in DR2's cached board thumbnail)
  - [x] DR1.4.2 Table: name, status, owner, last change; sortable
  - [x] DR1.4.3 Kanban by status; dragging a project changes its status
  - [x] DR1.4.4 Recent projects, boards and documents: the page editor records each page it opens
    (`resume::note_document_opened`, looker-2)
  - [x] DR1.4.5 Filter by status
- [x] **DR1.5 Duplicate a project** (P1 · S): boards, items and assets. Rule: not members, sharing, comments or history.
  `project_duplicate`: fresh board, colour, font, label and synced ids, internal links point at the copy (A1)
- [~] **DR1.6 Delete a project** (P0 · M+S): with a confirmation, from the sidebar and the dashboard; goes to the
  trash with its whole tree and comes back at its place in the sidebar (R5); undo brings it back; [ ] owner only (DR10)

### DR2 Boards and hierarchy
- [x] **DR2.1 Root board** (P0 · M): a normal canvas, not a separate panel
- [x] **DR2.2 Nested boards** (P0 · M+S): any depth, shown as a board card on the parent
  - [x] DR2.2.1 Create like any item; starts with its name selected for renaming
  - [x] DR2.2.2 Content summary per sort ("1 board, 7 cards, 1 doc") on the card (`board_info::BoardSummary`, A2)
  - [x] DR2.2.3 Automatic icon from the name: keyword library of 177 Phosphor icons, English + Spanish words (A2)
  - [x] DR2.2.4 Icon picker: suggested, per word, initials, uploaded image, free search (`board_icon_suggest`, A2)
  - [x] DR2.2.5 Board colour from the shared palette (DR6.1): settings window, icon chip on card and crumb (A2)
  - [~] DR2.2.6 Open: double-click navigates, also shortcuts; [ ] open in a new window (needs egui multi-viewport
    over one workspace; two processes on one project would overwrite each other's saves). ponytail (moodboard
    run): not cheap, the second viewport needs its own `CanvasState`, open board and media cache over one `ws`
  - [x] DR2.2.7 Drop cards on a board card to move them inside, into its Unsorted tray (M): `BoardMoveItems`
    command and `board_move_items` tool (wall cards, stuck drawings and shared links go along; without `at` they
    land in the target's Unsorted tray, DR7.3, board cards on its canvas); the move drag's end calls
    `boards::drop_on_board` (`canvas/drag.rs`)
  - [x] DR2.2.8 Board card thumbnail: the board's cards as blocks, up to 8 images drawn small (A2)
- [x] **DR2.3 Navigate between boards** (P0 · M+S). Done for M1 (m1, 2026-11-26, lead's judgment): what is left
  in DR2.3.4 needs another area: a second window needs egui multi-viewport over one workspace, and pages in the tree
  are `projects.rs` (the Design agent's file during this run)
  - [x] DR2.3.1 Breadcrumb, with each board's icon and colour
  - [x] DR2.3.2 Go to the parent (Alt+↑, ↑ button)
  - [x] DR2.3.3 Back and forward history for the session (Alt+←/→, mouse buttons, breadcrumb arrows; A2)
  - [~] DR2.3.4 Project tree (sidebar) with rename, new inside, move, delete, duplicate, settings, icon, copy link;
    [ ] open in another window (with DR2.2.6), documents in the tree (A7's pages, `projects.rs`)
  - [x] DR2.3.5 Stable, readable link `fc://board/<id>/<slug>` (copy from menus and settings; `frankencanvas
    fc://board/<id>` or `--board <id>` opens it). [ ] OS registration of the `fc://` scheme
- [x] **DR2.4 Board shortcuts** (P1 · M): `ItemKind::BoardShortcut`, "Create shortcut" in a board card's menu, link
  badge, opens the original, "Missing board" once it's deleted (A2)
- [x] **DR2.5 Move a board** (P0 · M+S), also to another project. Rule: never into itself or a descendant.
  [ ] Permission check on both sides (with DR10)
- [x] **DR2.6 Board settings** (P0/P1 · M+S): settings window (board card menu, tree, background menu; A2)
  - [x] DR2.6.1 Background colour or image (images on the board or a file)
  - [x] DR2.6.2 Grid: show or hide (P0), cell size (P1) (S)
  - [x] DR2.6.3 Snap to grid per board (P1, S)
  - [x] DR2.6.4 Start zoom for a new board (P2, S): replaces the fit on the board's first visit in a session
- [x] **DR2.7 Turn a board into a template** (P1 · M+S): see DR9.3. "Save as template…" in the board settings (R4)

### DR3 Canvas
- [x] **DR3.1 Infinite canvas** (P0 · M+S), negative coordinates too; camera is local to each user
  - [x] Rule: draw only items near the view; a spatial index per board (`canvas/index.rs`, a uniform grid of world
    cells rebuilt on `doc_revision`, used by hover hits, culling, link hits, minimap, scrollbars, guides).
    [ ] "sync only near the view" is cloud / DR10
- [x] **DR3.2 Pan** (P0 · M+S): Hand tool, middle button, scroll and trackpad, Space+drag, scrollbars
- [x] **DR3.3 Zoom** (P0 · M+S)
  - [x] DR3.3.1 Zoom in and out: Ctrl+scroll, pinch (egui's `zoom_delta`, tested with a synthetic `Zoom` event;
    not tried on real trackpad hardware), zoom pill, limits 5 %–800 %
  - [x] DR3.3.2 Back to 100 % (click the zoom percentage, Shift+0)
  - [x] DR3.3.3 Fit everything (Shift+1, zoom pill, `view_set fit`)
  - [x] DR3.3.4 Fit the selection (Shift+2, `view_set fit_selection`); [ ] a zoom-pill entry (toolbar is A4's)
- [x] **DR3.4 Minimap** (P1 · S): item boxes only, top-right; click or drag moves the camera; toggle in the canvas
  menu and `view_set minimap`
- [x] **DR3.5 Grid and snap** (P1 · M+S)
  - [x] DR3.5.1 Dot grid, following the board setting (DR2.6.2), with fewer dots when zoomed out
  - [x] DR3.5.2 Snap when moving (top-left corner) or resizing (whole cells); Ctrl/⌘ while dragging inverts the
    board setting
  - [x] DR3.5.3 Smart guides to edges and centres of the items on screen, while moving and the grid doesn't snap;
    [ ] guides while resizing
- [x] **DR3.6 Background menu** (P0 · M): new note, wall, board, folder, upload at that point; select all, background
  colour (and Default), upload placeholder (an empty file card), grid / snap / minimap / double-click toggles.
  [x] background image picker (DR2.6.1, A2's board settings window)
- [x] **DR3.7 Double-click creates a note** (P0 · M), ready to type; the setting to turn it off is in the canvas menu
  and `view_set double_click_creates_note` [ ] persisted with the app preferences (DR18)

### DR4 Item operations
- [x] **DR4.1 Create items** (P0 · M+S): every path ends in a Command (`item_create`, `board_create`, `place_next`)
  - [x] DR4.1.1 Drag from the toolbar: a card tool's button dropped on the board puts its card there
  - [x] DR4.1.2 Pick a tool and click to place (S); ghost preview under the cursor (also while dragging a button)
  - [x] DR4.1.3 One key per kind (S): N, W, B, T, S put their card down at the pointer and open it; with the pointer
    off the board, and for R, O, P, C, V, H, the key picks the tool. [ ] settle the keys of appendix A (owner)
  - [x] DR4.1.4 Background context menu (DR3.6)
  - [x] DR4.1.5 Create next (`place_next`): Shift+Enter adds an empty item of the same kind to the right (below,
    inside a wall); Ctrl+Enter also adds an arrow; menu "Add next". Media, files, links refuse (duplicate them)
  - [x] DR4.1.6 Create inside a container: notes, boards and media stack in the wall under the point (kanban columns
    hold tickets, not items: A14)
- [x] **DR4.2 Selection** (P0 · M+S)
  - [x] DR4.2.1 Click
  - [x] DR4.2.2 Shift+click or Ctrl+click adds or removes
  - [x] DR4.2.3 Marquee and lasso (Alt+drag on empty space). Rule: an area selects every item whose box it touches,
    cards in walls included; Shift or Ctrl adds (`canvas/select.rs`)
  - [x] DR4.2.4 Select all (Ctrl+A); with only walls selected, their cards; menu Select ▸ Cards in the wall
  - [x] DR4.2.5 Select by kind or label: menu Select ▸ Every <kind> / Label: <name>; `items_find` for agents
- [x] **DR4.3 Move** (P0 · M+S)
  - [x] DR4.3.1 Drag the whole selection; Shift locks one axis; Alt+drag moves a copy; locked items stay behind
  - [x] DR4.3.2 Nudge with arrow keys: 4 units, 40 with Shift
  - [x] DR4.3.3 Into and out of containers (walls)
  - [x] DR4.3.4 Into a sub-board: drop on a board card (`board_move_items`; outlined while over it)
  - [x] DR4.3.5 Move to another board: menu "Move to board ▸" (A5) and `board_move_items`. [x] Unsorted tray (DR7.3):
    the items wait in the target board's tray
- [x] **DR4.4 Resize** (P0 · M+S) with handles, rules per kind (`place::resize_rule`): notes and walls set the width
  and the height follows the content; images keep their ratio unless Shift frees it; text labels scale their font;
  the rest (tables, pages, shapes) resize freely, Shift keeps the ratio. Locked items have no handles
  - [x] DR4.4.1 Resize a selection together: corner handles on the box around a multi-selection (`place_scale`)
  - [x] DR4.4.2 Equal widths or heights: menu Same size ▸ width / height / both, from the largest
    (`place_match_size`, also smallest or first)
- [x] **DR4.5 Duplicate, copy, cut and paste** (P0 · M+S)
  - [x] DR4.5.1 Duplicate (Ctrl+D, menu) keeps labels, drops reactions, takes a wall's cards and the links between
    copies (`items::duplicate`); Alt+drag on an item duplicates and moves the copies (`drag.rs`, A4), skipping
    locked items and board cards (looker-2)
  - [x] DR4.5.2 Copy, cut, paste (Ctrl+C/X/V, menu): internal `Clip` (`items_copy`, `items_paste`), the words, a
    media path or the image for other apps; relative positions kept on any board. Cut keeps locked items
  - [x] DR4.5.3 Paste style only (Ctrl+Alt+V, menu, `items_paste_style`): fill, stroke, width, text colour
  - [x] DR4.5.4 Paste outside content (`items_paste_text`): plain text → note, Markdown → formatted note, URL →
    link card, YouTube/Vimeo → web video, Google Maps → map; images and file paths through the import (A10). In the
    app a pasted URL goes through `web::add_url`, so it gets its preview or downloads its image (MCP: `url_add`);
    one URL reader, `kinds::bookmark::kind_for_url` (looker-2)
  - [x] Rule: paste always uses the newest clipboard content: our clip only while the OS clipboard still holds it
- [x] **DR4.6 Synced copies** (P1 · M): shared kind data, caption and style, own position and size, on any board
  (`items_synced_copy`, menu "Synced copy", "Paste synced copy"); edits propagate in `items::sync::propagate`
  - [x] DR4.6.1 Break the sync (`items_unsync`, menu, inspector); a copy left alone stops being synced too
- [x] **DR4.7 Delete** (P0 · M+S): Delete key and menu; links to deleted items go too; a wall takes its cards;
  attached drawings go and come back with undo and with a restore from the trash (test
  `a_drawing_stuck_to_a_card_is_deleted_with_it_and_comes_back_with_undo_and_with_restore`); locked items stay; to
  the trash with their links and walls (DR11.4, R5). Cut also goes through `items_delete`, so a cut leaves a trash
  entry
- [x] **DR4.8 Lock position** (P0 · M+S): can't move, resize or delete; content still editable. `ItemsLock`,
  `items_lock` and the rule in `items::check_unlocked` (also a wall holding a locked card); menu Lock/Unlock,
  Ctrl+Shift+L, inspector checkbox, lock badge on hover/selection, delete and cut skip locked items. Move drags
  skipping locked items in a mixed selection are A4's (`drag.rs`). Also refused: stacking a locked image,
  splitting a locked stack, deleting or moving a board whose card is locked (looker-2)
- [x] **DR4.9 Layer order** (P0 · M+S): forward, backward, front, back; menu "Order", Ctrl+Shift+↑/↓
- [x] **DR4.10 Align and distribute** (P1 · S): item menu Arrange › Align ▸ / Distribute (cards in a wall are
  skipped, locked items left out)
  - [x] DR4.10.1 Align left, centre, right, top, middle, bottom: `ArrangeCommand::Align`, `arrange_align`
  - [x] DR4.10.2 Distribute horizontally or vertically (equal gaps, outer items stay): `arrange_distribute`
- [x] **DR4.11 Auto layout of a selection** (P1 · S), one transaction: Arrange › Layout ▸, `arrange_layout`
  (`shape`, `gap`, `columns`, `column_width`, `center`, `order`)
  - [x] DR4.11.1 Row
  - [x] DR4.11.2 Stack
  - [x] DR4.11.3 Grid with N columns (the Layout submenu's Columns field, Auto ≈ √count)
  - [x] DR4.11.4 Masonry (matters for the mood board): one column width, images keep their aspect, shortest
    column first
  - [x] DR4.11.5 Orbit around a centre item (the first selected), clockwise from the top
- [x] **DR4.12 Swap two items** (P2 · S): position and size, also two cards in walls (their slots): `arrange_swap`
- [x] **DR4.13 Avoid overlaps** (P1 · M): a card that grows while edited pushes the neighbours it would cover
  (`arrange_make_room`, locked neighbours stay); Arrange › "Avoid overlaps" or `view_set avoids_overlaps` turns it
  off (session only until the preferences file, DR18)
  - [x] DR4.13.1 Make room: dropping a wall into a row of walls opens a gap (P2, S)
- [x] **DR4.14 Wrap the selection in a wall** (P1 · S), sized to its bounds plus a margin: `arrange_wrap`; the
  menu selects the new wall and edits its title
- [x] **DR4.15 Bulk connect** (P2 · S): chain, star, cycle; disconnect the selection: `arrange_connect`,
  `arrange_disconnect` (Connect ▸ in the item menu; already-linked pairs are skipped)
- [x] **DR4.16 Item context menu** (P0 · M+S): open, cut, copy, paste style, duplicate, synced copy, break sync,
  move to board (this project's boards), lock, order, delete, and an authorship footer (created by, last edited by);
  convert is A6's section (DR4.17)
- [x] **DR4.17 Convert an item** (P1 · M+S): note → document (suggest past a length); document → notes by headings
  (P2); notes → document (P2); notes ↔ to-do (P2, New); table → kanban by a Status column (P2).
  `arrange_convert` (`to`: page, note, notes, todo, kanban); item menu "Convert to ▸"; the converted item keeps its
  id, links, wall slot and creator


### DR5 Item kinds
- [x] **DR5.1 Note** (P0 · M+S): rich text (DR6) drawn through the layout cache and edited with `RichEditor`,
  colour from the palette and Transparent in the inspector (`item_style`), placeholder, "Start typing…" hint.
  Left: per-note font size (the model has none; P2/S)
  - [x] DR5.1.1 Type right away: a new note opens for editing; typing a letter or digit on a selected note or
    heading starts editing with it appended (it wins over the one-key tool shortcuts)
  - [x] DR5.1.2 Height follows the text (measured at 100 %, so zooming never resizes); the user sets the width
  - [x] DR5.1.3 Suggest turning a long note into a document: past 150 words the text toolbar shows the count and a
    "Convert to page" button, and the item menu a "Turn this long note into a page" entry (`arrange_convert`)
- [x] **DR5.2 Heading** (P0 · M+S): the `Text` item, no card behind it, semibold rich text whose box hugs it
- [x] **DR5.3 Document** (P0 · M+S): title, content (DR6), cover, icon, word count: `ItemKind::Page`, `page_update`
  (F1; called page because a board's content is a `Document`); card and large editor (A7)
  - [x] DR5.3.1 Compact card: icon, title, word count (cover across the top when set)
  - [x] DR5.3.2 Preview: show the start of the text instead of the icon (`shows_preview`, inspector and editor)
  - [~] DR5.3.3 Large editor, docked or full screen (`page_open` live), own link `fc://item/<board>/<item>` that
    opens it when followed; DR6 with the `/ @ :` popup, toggles and tables, text toolbar; left: video inside the
    text (no video block in the dialect yet), a deep link from outside the app (A2's `--board`/`fc://` handler)
  - [x] DR5.3.4 Automatic outline from headings (Outline tab, click jumps; `page_read`)
  - [x] DR5.3.5 Side notes that aren't part of the text (Notes tab, `page_update` `side_notes`)
  - [x] DR5.3.6 Writing analysis: readability, words, sentences, hard sentences (Analysis tab; `page_read`)
  - [~] DR5.3.7 Export to Markdown and plain text (save or copy; `page_export`); PDF and Word wait for DR14
  - [ ] DR5.3.8 A document outside any board, in the project tree (P1, S). Plan: a hidden per-project "Pages"
    board (`BoardKind::Pages`, made on first use by a `ProjectCommand::PageCreate`, tool `project_page_create`) holds
    the page items, so every page command keeps its `(board, item)` address and undo, sync and search work as they
    are; A1's tree lists that board's pages under the project (a row per page, double-click calls
    `page_editor::open`), the board itself is never shown as a canvas, and A2's deep link `fc://item/<board>/<item>`
    opens a page in the editor when its board is a Pages board. Not built: it touches the board model, the tree
    and the deep link at once (looker-2)
- [x] **DR5.4 Link** (P0 · M+S): url, title, description, preview image, domain, show image, show text, ratio:
  `ItemKind::Bookmark`, `bookmark_update`, http(s) only (F1); v3 card, preview fetch, `url_add` (A8)
  - [x] DR5.4.1 Automatic preview: Open Graph image, title, description, favicon; bare URL if it fails.
    Rule: fetch off the UI thread, no redirects to private IPs (SSRF), time and size limits. fc-net `cards`, app
    worker `net.rs`; ICO/SVG favicons are skipped (globe icon instead)
  - [x] DR5.4.2 Edit what shows: hide image or text, change title or image (M+S): inspector, `bookmark_update`
  - [x] DR5.4.3 Open in the browser: double-click, context menu, inspector
  - [x] DR5.4.4 YouTube/Vimeo URL → web video (thumbnail + play disc, opens the browser); Google Maps URL → map
- [x] **DR5.5 Image** (P0 · M+S): asset, caption, crop, fixed ratio, adjustments (`Item::image`, `kinds/image.rs`,
  `image_crop` / `image_adjust` / `image_replace`), origin with attribution (`Item::origin`, `item_update`)
  - [x] DR5.5.1 Add: upload, drag in, paste, SVG files, from a URL (`url_add`, `media_import` `{url}`, Add link…,
    with origin, A8); from the image bank (DR15.4)
  - [x] DR5.5.2 Project gallery to reuse uploaded images: "Image from the project…" in the context menu and the
    toolbar's More menu; `project_images` lists them, `item_create` places one
  - [x] DR5.5.3 Large viewer with zoom, pan, caption and credit (double-click an image; UI-only, viewing only)
  - [~] DR5.5.4 Draw on top: nothing image-side is needed, a drawing's `attached_to` names the image (DR5.17.6, A15)
  - [x] DR5.5.5 Crop (free, original, 1:1, 4:5, 3:2, 16:9, 9:16) and adjust (brightness, contrast, saturation)
  - [ ] DR5.5.6 Remove background (P2): skipped, no cheap local model; hook: a `cutout` asset would be a Replace
  - [x] DR5.5.7 Download the original, replace the image, copy its path (menu, inspector, viewer; `image_info`)
  - [x] DR5.5.8 SVG as a vector, sanitised on import (`fc-core/src/svg.rs`), rendered by resvg at the size on
    screen up to 2048 px
  - [x] DR5.5.9 Attribution: the item's `origin` (web address, or an image bank with author, author page and
    picture page), shown as "From …" or "Author · Bank" in the viewer, the inspector and `image_info`; one type for
    every kind since file version 4 (`migrate.rs` moves the old `image.origin`, looker-2)
  - [x] Caption shown under the card; double-click the caption (or "Add caption") edits it in place
- [x] **DR5.6 Image stack** (P1 · S): stacked card with a count badge, opens as a gallery grid in the viewer,
  "Stack images" from a selection (stacks join), "Unstack", reorder ("Put on top") and take one out:
  `image_stack_create`, `image_stack_split`, `image_stack_reorder`, `image_stack_pull`
- [x] **DR5.7 File** (P0 · M+S): downloadable card with type icon, name and size: `ItemKind::File(Attachment)`,
  `file_update` (F1); any file imports as a file card (drop, paste, "Upload…", MCP `file_import`), sounds as
  audio cards; double-click opens it in the system's app, "Save a copy…" (`file_export`) (A10)
  - [x] DR5.7.1 PDF preview (P1, S): a page rendered by `pdftoppm` on a worker (skipped without poppler), page
    badge and arrows under the card (`file_update preview_page`) (A10). [ ] a large page-by-page viewer
  - [x] DR5.7.2 Size limits: 100 MB per image, 5 GB per other file (Storyflow's paid limits) on every import;
    per plan in the cloud (DR10) (A10)
  - [x] DR5.7.3 File placeholder: an empty file card (background menu "Add upload placeholder"), a dashed drop zone
    that takes the next file dropped on it or one picked with a double-click (`file_import` with `item`) (A10)
- [x] **DR5.8 Video** (P1 in the spec, P0 for the owner's mood board · M+S). DR5.8.3 for web videos waits for the
  frames decision below; the rest is done
  - [x] DR5.8.1 YouTube and Vimeo in the card: oEmbed title, channel and thumbnail. Double-click (or "Play in mini
    player") plays it in a small app window of a Chromium-family browser (Chromium, Chrome, Brave, Edge, Vivaldi;
    `web/player.rs`), the official player with no tabs; without one it opens the default browser ("Open in
    browser" is always in the menu). Recommendations option A without `wry` (lead's judgment, m1). [ ] the player
    inside the board (option B, a webview over the card)
  - [x] DR5.8.2 Uploaded: our player (ffmpeg, muted autoplay, loop, play/pause, poster, playback budget); speed
    0.25×–4× in the bar under a selected video and its menu (playback only, UI-only like play/pause) (A10)
  - [~] DR5.8.3 Grab the current frame as a new image next to the video, linked to it, with the video's origin:
    bar and menu "Grab frame", MCP `video_frame_grab` (A10); YouTube / Vimeo: not viable as written (it needs a
    download, which YouTube doesn't allow); alternatives wait for the decision below
  - [x] DR5.8.4 Caption: shown under the card, edited in the inspector
- [x] **DR5.9 Audio** (P2 · S): cover, player, loop a region, streaming links: card with cover, title, time and
  progress with the loop marked; play/pause (double-click or the bar), seek, loop from the playhead, choose sound
  or cover (`file_import` with `item`), streaming link in the inspector; played by `ffplay`, one sound at a time
  (A10). Transcription is DR17
- [x] **DR5.10 Map** (P2 · M): from a Google Maps URL: name, address, coordinates, a view: `ItemKind::Map(Place)`,
  `map_update`, URL parsing (place, @, !3d!4d, ?q=, short links, consent page), OSM map picture, card (A8)
- [x] **DR5.11 Swatch** (P0 · M+S): high-precision value (16-bit sRGB or OKLCH), name, shown format (HEX, RGB, HSL,
  CMYK, hidden), card style (Classic, Spec, Chip). Rule: each swatch points at a project colour asset.
  16-bit sRGB `Color16` with HSL/CMYK/OKLab conversions, card in three styles, `swatch_create` / `swatch_update`,
  inspector edits the project colour (A11)
  - [x] DR5.11.1 Automatic readable name (M): nearest of ~140 named colours in OKLab (`color::names`), offered
    again in the inspector ("Name it …")
  - [x] DR5.11.2 Picker and eyedropper from any image on the board (S): egui picker + HEX field + eyedropper in the
    swatch inspector, eyedropper in every `color_picker::pick`; samples the window (outside the window: not
    possible in egui)
  - [x] DR5.11.3 Palette from an image: 5–8 swatches of its main colours (P1, New/S): menu "Extract palette" on an
    image or stack (worker thread), `swatch_palette_from_image`
  - [x] DR5.11.4 Project colours, shown in every colour picker; the base of Design colour styles (S): swatch
    inspector "Show in every colour picker" (`project_color_update`); `color_picker::pick` lists them (A16)
- [x] **DR5.12 Font card** (P1 · S): sample text, name, weights; system, library and uploaded fonts, as a project
  asset: card with one sample line per weight in its own face (loaded on a worker, with a budget), inspector
  (font, sample, weights, installed fonts, upload), `font_import`, `font_system_list` (A11). Library fonts (Google
  Fonts) are looked up among the installed fonts: no download yet
- [x] **DR5.13 To-do** (P0 · M+S): optional title; tasks with text, done, indent, due date, time, reminder,
  assignees: data and `todo_*` tools (F1); card, keyboard, controls and details popup (A12, `cards/todo/`)
  - [x] DR5.13.1 Enter adds a task; Enter on an empty task leaves the list (also Backspace on an empty task goes up)
  - [x] DR5.13.2 Subtasks by indent (Tab, Shift+Tab, or drag right); progress chip on a parent (New)
  - [x] DR5.13.3 Optional list title, suggested when the list grows (M): `todo_suggest_title`, muted in the title
    row while hovered or selected, Enter in the empty title takes it
  - [x] DR5.13.4 Mark done (dimmed); delete completed tasks (M): bin in the title row, inspector button
  - [~] DR5.13.5 Due date, reminder and assignees (DR8): "…" popup per task (quick dates, no past dates, time,
    reminder presets, assignees from the people list, "Assign someone new…" adds and assigns: `task_assign_new`,
    looker-2, R3); reminders notify in the app (DR8.2); [ ] email/push (DR10.7), inviting real members (DR10)
  - [x] DR5.13.6 Reorder tasks by drag, also into another list (`todo_task_move`, `todo_task_transfer`)
- [x] **DR5.14 Table** (P1 · M+S): card `cards/table.rs` + `cards/table/`, core `kinds/table/`, `formula.rs`,
  tools `table_*` (A13)
  - [x] DR5.14.1 Edit cells: Tab, Shift+Tab, Enter; basic formatting (text cells are rich text, Ctrl+B and `**b**`)
  - [x] DR5.14.2 Column types: text, number, currency, percent, date and time, duration, checkbox, rating, status,
    labels, person, URL, email, phone, document (S); invalid values marked; choices with colours in the inspector
  - [x] DR5.14.3 Formulas with `=`, A1 references and ranges: SUM, IF, MIN, MAX, COUNT, AVERAGE; errors marked (M)
  - [x] DR5.14.4 Insert, delete and reorder rows and columns (menus and drags); merge and split; alignment and cell
    colour; column resize by dragging the header edge
  - [x] DR5.14.5 Sort and filter by column type (P2): column menu, filters listed in the inspector
  - [~] DR5.14.6 A document per row, its title synced with the first cell (P2, S): create, attach by dropping a
    page card on a row, detach, title sync both ways; double-click on the row's page cell selects the page and runs
    its double-click, which opens A7's page editor
  - [x] DR5.14.7 Regional formats for currency, numbers and dates (M): table region or the system locale
  - [x] DR5.14.8 CSV import and export (P2, New): inspector, file read and write on a worker
- [~] **DR5.15 Kanban** (P1 · S): columns and tickets on the canvas (`cards/kanban.rs` and `cards/kanban/`),
  data and `kanban_*` tools. Double-click opens the kanban: then tickets and columns drag, a click opens a ticket,
  right-click has the column and ticket menus. [x] Rule: its tickets show in My tasks with to-dos (DR8.4)
  - [x] DR5.15.1 Columns: add ("+ Column"), rename (double-click the name), reorder (drag the header, menu,
    inspector), colour (menu, `color_picker`), delete with a choice: move the tickets to another column or delete
    them (menu and inspector)
  - [x] DR5.15.2 Tickets: "+ Add ticket" per column (Enter keeps adding), drag between columns and positions
    (`kanban_ticket_move`, data kept), a click opens the detail panel: title, column, due date, assignees,
    labels, colour, rich-text description (`RichEditor`), move to the board, delete
  - [x] DR5.15.3 A ticket on its own: `ItemKind::Ticket` card (title, rich description with clickable boxes,
    chips); drag a ticket out of an open kanban or "Move to the board" (`kanban_ticket_detach`), drop a ticket
    card on a column (`kanban_ticket_attach`), "New ticket" in the add menu; edited with `kanban_ticket_update`.
    [ ] labels are picked from the project's list, which has no UI or tool to make labels yet (DR7.4.4)
  - [x] DR5.15.4 Ticket text, due date, label chips and column headers keep 4.5:1 on any colour (tested over the
    palette and a dark custom colour)
- [x] **DR5.16 Line or connector** (P0 · M+S): ends on items (with anchors) or free points, waypoints, style,
  routing (straight, curved, elbow), width, colour, arrowheads (none, arrow, dot, diamond) and a label, drawn and
  edited on the canvas and in the link inspector (`line_create`, `link_style`, `link_reconnect`)
  - [x] DR5.16.1 Create by dragging: the Connect tool drags card to card; side handles show on hover at each edge
    and drag into a line to a card or a free point
  - [x] DR5.16.2 Anchors follow their cards (side or auto, picked when dropped near a side); a link goes when
    either card is deleted; a selected line's ends drag to reconnect it, its bends drag and double-click away
  - [x] DR5.16.3 Label on the line (`link_update`), at the middle of its path
  - [x] DR5.16.4 Bulk connect: DR4.15 (`arrange_connect`, `arrange_disconnect`)
- [x] **DR5.17 Freehand drawing** (P1 · M+S): draw mode (D) with its bar; data and `drawing_*` tools
  - [x] DR5.17.1 Draw mode: pencil, highlighter (translucent, under the pencil), stroke eraser, part eraser
    (`drawing_erase`), select
  - [x] DR5.17.2 Ink colours, three widths per pen, ink effect (speed thins the pencil); Shift draws a straight
    line. [ ] device pressure: egui gives none on most platforms
  - [x] DR5.17.3 A draw session is one undo step; Done keeps it, Discard undoes it
  - [x] DR5.17.4 Nearby strokes on the same card form one drawing, a far stroke starts another; double-click a
    drawing to draw more into it
  - [x] DR5.17.5 Magnet: a new drawing sticks to the card under it, follows its moves, resizes and turns, stays
    above it, is copied (duplicate) and deleted with it; stick/unstick from the context menu and inspector.
    [ ] copy/paste (A5) and moving to another board (A2) don't carry it yet
  - [~] DR5.17.6 Draw on an image: strokes stretch with the image and stay above it; [ ] cropped with it
    (A9's crop) and baked into the download (A9)
  - [x] DR5.17.7 Hide and show drawings (draw bar, `drawing_update` `is_hidden`; hidden ones aren't hit)
  - [x] DR5.17.8 Sketch card: a framed white card (New sketch), strokes cut at the frame, double-click to draw
- [x] **DR5.18 Comment card** (P1 · M): a thread as its own card (DR10.5): `CommentThread`, `comment_*` tools,
  signed by the command's author, only the author edits (F1); card with messages, authors from the people list,
  reply, edit and delete your own, resolve and reopen (menu, inspector), a resolved thread folds and dims (A7)
- [x] **DR5.19 Board card** (DR2.2)
- [x] **DR5.20 Containers**: our stacking wall (see the naming decision), the free wall (DR7.1), kanban (DR5.15),
  zone frame (DR7.6)
- [~] **DR5.21 Design space card** (P0 · New, v1.01; basic built 2026-11-26: the space is a `BoardKind::Design`
  board and its card a board card, not a separate `DesignSpace` entity): a board card that points at a Design-mode workspace
  (`DesignSpace` entity: name, content version, preview asset and version, empty flag, dates). The card only points
  at the space (`space_id`), so the space outlives the card and can have several cards. Card fields: `space_id`,
  preview (`all` or `cover`), cover frame, size. Needs Design mode for the inside; the card, the entity, the empty
  state and the mode switch can be built first
  - [x] DR5.21.1 Create a new space (toolbar's design space button, context menu, `board_create` `kind: Design`):
    card + empty space in one command; the frame sizes are offered inside the empty space (G-01). Was: card + empty `DesignSpace` in one transaction, named "New design space";
    optional starting frame size (desktop, tablet, phone, social, custom) (P1)
  - [x] DR5.21.2 (canvas menu "Link a design space ▸", `item_create` `BoardShortcut`) Link an existing space, so one space has cards on several boards (P1)
  - [~] DR5.21.3 Empty state (the board card's empty tile; G-01 inside): a blank preview with the name and an empty marker, no image generated
  - [~] DR5.21.4 Live preview (the board card's thumbnail, live; no Design renderer, no cover frame): the whole content framed (or a cover frame, P1); regenerated 2–5 s after the last
    change when the preview version is older than the content version; keeps the old one marked "updating";
    rendered by Design's renderer and stored as a versioned asset; small and large sizes; read-only. Waits for the
    Design renderer
  - [~] DR5.21.5 Enter the space (done: double-click, "Open in Design" on the card, the mode switcher; missing: frame
    everything the first time) (double-click, "Open in Design"): switch to Design without reloading the project
    (`view_state::Mode` already has the slot), frame everything the first time, then the user's last camera there;
    straight to the cover frame (P1)
  - [x] DR5.21.6 Back to Draft (top bar button and the switcher's Draft; the breadcrumb crosses modes): a command returns to the board and the card; back/forward (DR2.3.3) and the
    breadcrumb (DR2.3.1) cross modes (`Project / Draft / Board "Idea" / Space "Mobile app"`)
  - [x] DR5.21.7 Name synced (the card's name is the board's) both ways between the card(s) and the space
  - [x] DR5.21.8 (already true: free resize, uniform thumbnail scale; core test) Card resizes freely; the preview fits without distortion; nothing changes in Design
  - [~] DR5.21.9 Delete: removing a card keeps the space; the last card asks whether to trash the space too
    (default no); a space deleted in Design leaves its cards as "space deleted" with restore (needs DR11.4). Done:
    `board_card_remove` (keeps the board), Delete on a space card uses it, the last card's question window
    (`boards/space_card.rs`); a deleted space's shortcuts read "deleted" as before. [ ] a restore button on them
  - [x] DR5.21.10 Common card functions (it is a board card): labels, comments, reactions, links to and from other cards, lock, order
    (mostly free once it is an `ItemKind`)
  - [ ] DR5.21.11 Presence: avatar of whoever works inside (P2, needs DR10)
  - [x] DR5.21.12 (`board_copy_items` into the space's tray; the dragged cards go back) Drop images, colours or fonts on the card to add them to the space's resources by reference (P2)
  - [x] DR5.21.13 (Ctrl+D and "Another card of this space" add a shortcut; "Duplicate space" = `board_duplicate`) Duplicate the card = another card of the same space; "Duplicate space" copies the design
  - [ ] DR5.21.14 Permissions: view the preview with project access, edit with the space's permission (DR10.1)
  - [~] DR5.21.15 Without a card (the switcher opens the board's first design space; no list yet): the mode switch opens the last space or a list of spaces, marking those with no
    card in Draft
  - [~] DR5.21.16 Agents (`board_create` `kind: Design`, `workspace_tree`, `frame_update`, `layer_hide`,
    `layer_move`, `export_svg`; no preview read): MCP tools to create and list spaces, read the preview, link one on a board; tools for
    inside the space come with the Design spec
  - Spec note: Motion should get the same pattern later (an "animation space" card)
- Not in the spec: the `Scene` kind (story), `Rect` and `Ellipse` shapes, Motion keyframes

### DR6 Rich text (one shared engine)
- [~] One rich-text model and engine for notes, headings, documents, cells, tickets, line labels and comments, so
  content moves between them without losing format. Done (F2): Markdown source as the stored format,
  `fc_core::richtext` (parse, serialize, tree, edits) and `fc-app/src/richtext` (layout, cache, editor). Notes and
  headings use it (`Card::rich_text`); `rich_text_check_toggle`, `rich_text_fold_toggle` and `rich_text_read` edit
  and read it by structure. Left: the other kinds' cards (their agents)
- [x] **DR6.1 Shared colour palette** (P0 · M): about 12 solid colours, 7 pastels or neutrals, a custom HEX, the
  project colours; adapted to light and dark themes. Data in `color::palette` (contrast ≥ 4.5:1 tested), picker
  `color_picker::pick`, note colours, the text toolbar's 6 text and 6 highlight colours; rich text resolves
  `project-<id>` colours. Left: the dark theme itself (DR13.5)
- [x] **DR6.2 Block styles** (P0 · M+S): large heading, heading, heading 3, body, small, quote, code block, callout
  (info, warning, success, error), bullets, numbered list, checklist, divider; in documents also toggle and table
- [x] **DR6.3 Inline formatting** (P0 · M+S): bold, italic, underline, strikethrough, inline code, link, text colour
  (6), highlight (6)
- [x] **DR6.4 Indent and alignment** (P0 · M+S): Tab and Shift+Tab, left or centred (`Ctrl+\`)
- [x] **DR6.5 Markdown** (P0 · New): engine and editor, used by notes and headings on the canvas
  - [x] DR6.5.1 At line start: `#`, `##`, `###`, `*` and `-`, `1.`, `[]`, `>`, ```` ``` ````, `!`, `---`
  - [x] DR6.5.2 Inline while typing: `**bold**`, `*italic*`, `~~strike~~`, `` `code` ``, `[text](url)`
  - [x] DR6.5.3 Pasted Markdown keeps its formatting (S)
- [x] **DR6.6 Slash commands** (P1 · New/S): blocks, table and toggle (documents), divider, emoji, mention, link to a
  board or item, date (`complete.rs` + `richtext/popup.rs`). Left: "image" (a note can't hold one inline)
- [~] **DR6.7 Mentions** (P0 · M+S): suggests project people, marks those without access and offers to invite them;
  sends a notification. Done: the token, and the `@` popup over the workspace's people list. Left: access and
  invites are cloud / DR10; notifications DR10.7
- [x] **DR6.8 Internal links** (P1 · M) to a board, document or item; navigate and centre; marked broken if deleted.
  Done: `fc://board/<id>` and `fc://item/<board>/<item>` links, `/` lists of boards and items, a click opens the
  board or centres and selects the item, http(s)/mailto open in the browser, a deleted target is struck through in
  red and says so on click. [ ] the large page editor doesn't strike broken links yet
- [x] **DR6.9 Emoji picker** (P1 · M): categories, search, skin tone (`richtext/emoji.rs`, the `emojis` crate),
  from `:name`, `/emoji` and the toolbar. Only emoji egui's monochrome fallback font draws as one glyph are offered;
  the inserted text keeps the full Unicode (skin tone included)
- [x] **DR6.10 Hashtags as labels** (P2 · New), behind a setting. Done: the token, the project setting
  (`uses_hashtags`, `project_update`, the toolbar's `#` button) and the tag look; with it on, `#word` links the item
  to the label named `word` for filters and usage (`labels::item_labels`), and the label manager offers to create
  labels for tags that have none. Left: tags aren't drawn in their label's colour

### DR7 Organisation
- [x] **DR7.1 Free wall** (P1 · S): a titled area that groups items and moves them as one; free placement inside.
  `ItemKind::FreeWall` (`fc-core/src/kinds/free_wall.rs`, containment by geometry like Design frames, always at the
  back of the board), `free_wall_*` tools, card `canvas/cards/free_wall.rs`, item menu Free wall ▸
  - [x] DR7.1.1 Create empty, or around a selection (DR4.14): canvas menu "Free wall", item menu "Group in a free
    wall", `free_wall_create`
  - [x] DR7.1.2 Walls inside walls (the smallest bigger wall holds a wall)
  - [x] DR7.1.3 Collapse to the title (header chevron, `free_wall_collapse`; content hidden and still follows)
  - [x] DR7.1.4 Themes: background, header and note colours at once; recolour notes only; several walls; reset (S).
    Six invented themes (ponytail), `free_wall_theme`
  - [x] DR7.1.5 Header highlight style (P2, S): bar, underline, filled, plain (`free_wall_update`)
  - [x] DR7.1.6 Walls in sequence (DR4.1.5): `place_next` on a free wall
  - [ ] DR7.1.7 Present a wall step by step (P2, S)
- [x] **DR7.2 Column** (P0 · M): our `Wall` stacks cards at its width, grows with them, reorders by drag, shows a count
- [x] **DR7.3 Unsorted tray per board** (P0 · M): items with no position yet, from board-card drops, move to board,
  clipper, phone capture, or a command. `Document::tray` (`fc-core/src/tray.rs`), `tray_send`, `tray_place`,
  `tray_read`; `board_move_items` without `at` fills the target's tray (board cards still land on the canvas);
  `tray::add_clip` for the trash restore (R5) and the clipper (DR15). Left: the clipper and phone capture (DR15),
  deleting straight from the tray (place it, then delete), synced copies in a tray don't follow their group
  - [x] DR7.3.1 Count (the bottom-left island, "Unsorted N")
  - [x] DR7.3.2 Drag out onto the canvas to place (or click an entry: middle of the view)
  - [x] DR7.3.3 Send the selection to the tray (M): item menu "Send to Unsorted tray"
- [x] **DR7.4 Labels** (P0 · M+S): `fc-core/src/labels.rs`, `label_*` tools, app `organise/labels.rs`; pills on
  cards (`organise/badges.rs`)
  - [x] DR7.4.1 Create on the fly from a new name (item menu Labels ▸, type, Create)
  - [x] DR7.4.2 Add and remove; several per item (`label_assign`, `label_unassign`)
  - [x] DR7.4.3 Manage: rename, recolour, delete, usage count (M): label manager window (tag button, bottom-left)
  - [x] DR7.4.4 Project-wide scope, grouped by board (New): `label_usage` per board, `label_items` by board
  - [x] DR7.4.5 Ready-made packs: Priority, Status (P2, S): `label_pack_add`
  - [x] DR7.4.6 Filter by label: highlight on the canvas or list (P1, New): eye button in the manager dims the
    rest and outlines matches; the manager lists them per board and opens a board with them selected
- [x] **DR7.5 Reactions** (P1 · M+S): one emoji per user and item, counted. `reaction_set`, chips on cards (click
  your own to take it off), item menu React ▸ with the A16 emoji picker. Left: other people react with DR10
- [x] **DR7.6 Zone frames** (P2 · S; `ItemKind::Zone`, `kinds/zone.rs`, slide order `zone_move`): marks an area of a Draft board without grouping; for presenting, exporting
  and sharing a zone. v1.01: not a Design frame (those live inside a design space, DR5.21)
- [x] **DR7.7 Favourites** (P2 · S/New): boards and items in a quick list. `Workspace::favourites`,
  `favourite_add`, `favourite_remove`, `favourite_list`; sidebar Favourites section, item menu and project tree
  row menu entries. Left: one list for the local user until accounts (DR10), no reordering

### DR8 Tasks and planning
- [x] **DR8.1 Due date** (P0 · M+S), optional time, no past dates when setting it, shown as a chip: to-do tasks
  (popup) and tickets (detail panel: date, time; past days refused in both); chips on cards and in My tasks.
  `task_update` takes any date (agents may record past work)
- [~] **DR8.2 Reminder** (P1 · M): none, 9:00 on the day, 9:00 the day before (to-dos and tickets); custom time over
  MCP (`reminder`). In-app notice bottom-right with Open / Dismiss and a desktop notification on Linux (D-Bus,
  `reminders.rs`), times in the local zone (`clock.rs`). [ ] email/push (DR10.7); [ ] remembering which were shown
  across restarts (missed ones up to 12 h back show once per run); [x] custom time in the UI ("Custom" field under the presets, `task_fields::custom_reminder`)
- [x] **DR8.3 Assignment** (P0 · M+S) to one or more people; "Assign someone new…" adds and assigns in one step
  (`task_assign_new`); a task an agent assigns to you shows a notice. Inviting a real member needs accounts: it
  moves to DR10.1 (lead's judgment, m1)
- [x] **DR8.4 My tasks** (P1 · New): every task and ticket assigned to me across projects, by date (overdue, today,
  this week, later, no date) or project, "Everyone" and "Show done" filters, tick done, right-click due dates, click
  opens the card (`my_tasks.rs`, sidebar row, Ctrl+Shift+T; `task_list`, `task_update`)
- [x] **DR8.5 Calendar or timeline** (P2 · New): month and week views in My tasks (`calendar.rs`), pills open the
  card, right-click moves the date. [ ] drag a pill to another day
- [x] **DR8.6 Task states** (P2 · S): a to-do task shared with a kanban ("Share with <kanban>" in its popup,
  `task_link`) takes the ticket's column as its state; done ⇄ last column, text ⇄ title, dates and assignees copy
  both ways, survives dragging the ticket out and back (`fc-core/src/tasks/link.rs`). [ ] state chip on the to-do
  card (state shows in the popup and My tasks)

### DR9 Templates and guides
- [~] **DR9.1 Template library** (P1 · M+S): window from the board background menu "Templates…" and the
  suggestions' "More templates…"; 8 invented system templates (mood board, creative brief, storyboard, project plan,
  character profile, weekly plan, the v3 sample board "The Manor", the three-act guide) in 7 categories, plus "My
  templates"; `template_list`, `template_read` (R4). [ ] lean canvas and more of Milanote's catalogue; real copy
  - [x] DR9.1.1 Search and filter by category (and by origin: system or mine)
  - [x] DR9.1.2 Live preview on the empty board before confirming: the template's cards drawn faded through the real
    cards, camera fitted, nothing applied until "Use template" (`canvas/template_preview.rs`)
  - [x] DR9.1.3 Keep or clear the sample content: sample marks per item; clearing keeps walls, headings and help
    notes (`keeps_sample`)
  - [~] DR9.1.4 Suggest templates on an empty board (bottom right, four fixed suggestions, close for this board, "Don't
    suggest" = `template_suggestions_set`, stored in the workspace). [ ] suggestions by the board's name; the
    setting in a preferences screen (DR18)
- [x] **DR9.2 Templates are data** (P1 · New): `TemplateContent` (boards, colours, fonts, labels, sample marks),
  applied like a paste with fresh ids and every reference rewritten (`templates/place.rs`); user templates live in
  `workspace.json`, shared between undo snapshots
- [~] **DR9.3 Save as template** (P1 · M+S): private; with or without sub-boards; cards marked as sample or not;
  rename and delete in the library (`template_save`, `template_update`, `template_delete`). [ ] team (DR10)
- [x] **DR9.4 Step-by-step guides (Tactics)** (P2 · S): `ItemKind::GuideStep`, `Command::Guide` (R4)
  - [x] DR9.4.1 Front: title, subtitle, content (rich text), image (from the board's images)
  - [x] DR9.4.2 Back: why it matters, how, questions, weak and strong examples, exercise
  - [x] DR9.4.3 Flip one card (its button), or show every back (`guide_flip_all`, inspector)
  - [x] DR9.4.4 Grid view (the board) or one step at a time (step view window, previous / next)
  - [x] DR9.4.5 Progress: done check per step; "2 of 5 done" on the hovered or selected step and in the step view
  - [~] DR9.4.6 Your own guides ("New guide", "Add a step", `guide_create`); shared as a saved template inside the
    project folder. [ ] sharing with other people (DR10)
  - [x] DR9.4.7 Context for agents over MCP: `guide_read` (steps, backs, progress, current step), `template_read`

### DR10 Collaboration
Our approach (proposal): self-hosted first. `fc-server` holds the document, applies everyone's Commands in one
order and broadcasts them over WebSocket. The app starts it plus `cloudflared tunnel --url` to share. The same
binary can run in the cloud later.
- [ ] `fc-server` with the WebSocket protocol, sharing a link with a token, guests reconciling with the host's order
- [ ] Assets travel by hash. Guests can never make the host read local paths (`media_import`)
- [ ] **DR10.1 Roles** (P0 · M+S): owner, editor, commenter, viewer; optional overrides per board or document.
  Rule: checked on the server for every operation and MCP call
- [ ] **DR10.2 Invite** (P0 · M+S)
  - [ ] DR10.2.1 By email with a role; a sign-up link for new people (M). Needs accounts (cloud)
  - [ ] DR10.2.2 By invite link with a role; turn on, off, regenerate
  - [ ] DR10.2.3 Guests collaborate for free (M+S)
- [ ] **DR10.3 Share by scope** (P1 · S): the whole project, a board with its sub-boards, or one document or guide;
  list of who has access; remove people
- [ ] **DR10.4 Public read-only link** (P1 · M+S), no account needed
  - [ ] DR10.4.1 Turn on, off, regenerate
  - [ ] DR10.4.2 Password
  - [ ] DR10.4.3 Welcome message
  - [ ] DR10.4.4 Allow comments, reactions and drawing; visitors give a name or sign in
  - [ ] DR10.4.5 Show download links for files
  - [ ] DR10.4.6 Embed code (iframe)
  - [ ] DR10.4.7 View counter
  - [ ] DR10.4.8 Copy to my space (P2, S)
- [ ] **DR10.5 Comments** (P0 · M+S)
  - [ ] DR10.5.1 Anchored to an item, a text range or a canvas point (DR5.18)
  - [ ] DR10.5.2 Thread: reply, edit, delete, author and date
  - [ ] DR10.5.3 Resolve and reopen; resolved ones stay readable (S)
  - [ ] DR10.5.4 Mentions (DR6.7)
  - [ ] DR10.5.5 Open-comment count on each item
  - [ ] DR10.5.6 Hide all comments (view setting, M)
  - [ ] DR10.5.7 Comment colour (P2, S)
- [ ] **DR10.6 Real time** (P0 · M+S)
  - [ ] DR10.6.1 Sync under a second, with conflict handling (CRDT or an authoritative server; we pick the server).
    Rich text needs character-level merging
  - [ ] DR10.6.2 Presence: who is online, cursor, selection, board
  - [ ] DR10.6.3 Agents in presence as "Agent of …", with their own cursor (S). Today their changes show live, but
    not who made them
  - [ ] DR10.6.4 Mark what others changed since your last visit (P2, S)
  - [ ] DR10.6.5 Queue changes during a short disconnect (S); full offline mode is P2
  - Product decision in the spec: real-time editing on every plan, like Milanote
- [ ] **DR10.7 Notifications** (P1 · M+S): invite, mention, assignment, reply on something you follow, reminder,
  changes in a shared project, daily digest; in app, desktop or push, email, each on or off per channel; follow an item
- [ ] **DR10.8 Board activity** (P1 · S): what changed, who, when; filters; agent changes as "[user] via agent"

### DR11 History and recovery
- [x] **DR11.1 Undo and redo** (P0 · M+S): one stack per author: Ctrl+Z undoes only the user's transactions, an
  agent's `history_undo` only its own turns (`Journal::undo_own`); 200 steps, bounded by `MAX_UNDO_WEIGHT`. Steps
  hold per-unit before/after (`history::diff`), not whole-workspace snapshots (R5). [ ] one stack per person once
  there are several people (DR10: `Author::User` has no person id yet)
- [x] **DR11.2 Undo an agent turn** (P0 · S): the whole turn is one step (F1); it undoes after later user edits,
  reverting what nobody changed since and reporting the rest (`UndoReport::kept`): History window's Changes tab,
  Ctrl+Alt+Z, `history_transaction_undo`, `history_list` (R5)
- [x] **DR11.3 Version history** (P1 · New): named and automatic versions of the project folder in `.history/`
  (hourly while editing, before an agent turn of 20+ operations or with a delete, before a restore; 48 automatic /
  200 MB kept, named ones stay); History window's Versions tab and `version_list`, `version_save`,
  `version_compare`, `version_restore` (a project or one item), `version_delete` (R5). [ ] versions per board;
  restore is not a `Command` (the version is on disk), like `history_undo`
- [x] **DR11.4 Trash** (P0 · M+S): `Workspace::trash`, `Command::Trash`, `trash_list`, `trash_restore`,
  `trash_delete`, `trash_empty`; trash window from the sidebar's trash button (R5)
  - [x] DR11.4.1 Deleted items, boards, documents (pages) and projects, with where they were: board, place in the
    draw order and wall, links, the boards inside a deleted board card
  - [~] DR11.4.2 Tabs: all, deleted by me, deleted by others (agents); [ ] other people (DR10)
  - [x] DR11.4.3 Grouped by day (today, yesterday, earlier this week, earlier; UTC days)
  - [x] DR11.4.4 Restore to the old place with the same ids; if the board is gone, to the project's root board's
    Unsorted tray (`trash::restore_elsewhere` already used the tray; the tick was stale)
  - [~] DR11.4.5 Empty (per project, per tab, with a confirmation) and delete forever; [ ] only the owner empties
    other people's (DR10)
  - [x] DR11.4.6 Retention: 30 days by default, a project setting (`project_update` `trash_retention_days`,
    1–3650; the window offers 1 week, 30 days, 3 months, 1 year); expired entries go on load. Trash capped at
    5 000 items (`MAX_TRASH_ITEMS`)

### DR12 Search
- [x] **DR12.1 Global search** (P0 · M+S): the search box (Ctrl+K, R6) over board and project names and the words of
  every item: notes, headings, pages and side notes, tasks, cells, tickets, captions, comments, link previews, places,
  file names, labels, image descriptions (`fc-core/src/search/`, `fc-app/src/search/`, tool `search`). Index rebuilt
  on change, reparsing only changed items. Sidebar `board_search` stays for names
  - [x] DR12.1.1 Results with the board path, a snippet with the matches marked, the item kind
  - [x] DR12.1.2 Sort by relevance, last seen (view-state recents), last changed
  - [x] DR12.1.3 Filters: person (changed by me or an agent, assigned to), kind, label, date (24 h, 7 d, 30 d or a
    link's range), project. People are local until DR10
  - [~] DR12.1.4 Open the result: board, camera on the item (readable zoom), selected, a fading accent ring;
    [ ] mark the matching words inside the card (needs per-range backgrounds in the card painters)
  - [x] DR12.1.5 Share a search as a link: `fc://search?q=…` (copy button, paste in the box, click in a card,
    `search_open`); [ ] a command-line deep link like `fc://board/`
  - [x] DR12.1.6 Recents when the box is empty (boards and documents from the view state)
- [x] **DR12.2 Find in the board** (P1 · New): Ctrl+F bar, Enter / Shift+Enter step through matches in reading
  order, the camera follows, every match ringed (`search` with `board` for agents)
- [~] **DR12.3 Semantic image search** (P2 · S): descriptions and tags per item (`item_describe`, item menu
  "Describe for search…"), searched like text; `is_described` filter lists images to describe. [ ] Embeddings (no
  local model: hook in `search/describe.rs`)

### DR13 View and presentation
- [x] **DR13.1 Present** (P1 · M+S): full screen without chrome or grid; the board, the selection or frames
  (`present.rs`, canvas menu, Ctrl+Alt+P, MCP `present`; arrows, Space, Home/End, Esc; click a card to zoom to it)
- [x] **DR13.2 Present the selection** (P1 · M): only the selected items are drawn
- [~] **DR13.3 Frames as slides** (P2 · S), reorder, transitions; record to video (P2). Done: zone frames are the
  slides, reordered with `zone_move` (no UI to drag slides yet). [ ] transitions, [ ] record
- [x] **DR13.4 Lock editing** for the current user (P1 · M): a view setting of this window per board (not a board
  setting, which everyone would share), canvas menu "Lock editing", `view_set editing_locked`. ponytail: not
  remembered across restarts
- [x] **DR13.5 Light and dark themes** (P0 · M+S), item colours stay readable in both (merged with M2)

### DR14 Import and export
- [~] **DR14.1 Export a board** (P1 · M+S): `board_export.rs` draws the board without interface and reads it back
  (2×2 tiles for high quality), MCP `board_export` (live only: the app draws it)
  - [x] DR14.1.1 PNG or JPEG of the board, a selection or a zone frame
  - [x] DR14.1.2 PDF, standard or high quality (M): one page with the picture (`board_export/pdf.rs`)
  - [ ] DR14.1.3 Linear document (Word, Markdown, text) ordered by position and containers, optionally with
    sub-boards (M)
  - [ ] DR14.1.4 Every file in a zip (M+S)
- [ ] **DR14.2 Export a document** (P1 · M+S) to PDF, Word, Markdown or text; several at once in a zip (S)
- [ ] **DR14.3 Import** (P2 · S/New)
  - [~] DR14.3.1 Loose files: images, GIFs and videos work; [ ] PDF and documents
  - [ ] DR14.3.2 Markdown or Word → a document, or cards split by headings
  - [ ] DR14.3.3 CSV → a table
  - [ ] DR14.3.4 Exports from other tools: Notion (Markdown, CSV) is viable; Milanote gives back only text and files
    (no API, no board layout); Miro needs its API with OAuth. Rebuild from a screenshot is DR17
  - [ ] DR14.3.5 Upload material and let an agent organise it (S)
- [x] **DR14.4 Own project format** (P1 · New): the project folder (`workspace.json` + `assets/`), and one project
  as one `.fcproject` zip with its boards (all modes) and assets (`fc-core/src/project_archive.rs`, canvas menu
  "Export project…" / "Import project…", `project_export`, `project_import`). ponytail: people and labels of
  other projects aren't carried

### DR15 Capturing outside content
- [ ] **DR15.1 Browser extension (web clipper)** (P2 · M+S): page, selected text, full-size images, video frames,
  into a board's Unsorted tray
- [~] **DR15.2 Drag in from outside** (P0 · M+S): files at the drop point, many in a grid. Rule: imports go through
  a queue with retry and progress (Storyflow lost images on big drops). Links and images dragged from a browser:
  **blocked by winit**. winit 0.30 on X11/XWayland only reads `file://` URIs from a drop and drops `https://` ones
  before egui sees anything; native Wayland has no drops in winit (ponytail in `import.rs`). The way in is paste:
  Ctrl+V of a copied link makes its card, of a copied image an image card. [ ] a drop handler of our own for
  `text/uri-list` / `text/x-moz-url` (a winit fork or patch), or a newer winit
- [ ] **DR15.3 Phone capture (Quick Notes)** (P2 · M), or a link or QR to upload phone photos to a board
- [x] **DR15.4 Built-in image bank** (P1 · M): free images from Openverse (Flickr, Wikimedia Commons, museums;
  Creative Commons and public domain; no API key), added with attribution: author, "<source> via Openverse",
  licence (`Origin::license`, file format unchanged) and the picture's page. `fc_net::image_bank`, app window
  "Image bank…" (toolbar More, canvas menu; `web/image_bank.rs`), MCP `image_bank_search` (read-only) and
  `image_bank_add`. Openverse instead of Pexels or Unsplash because those need a key (lead's judgment, m1).
  [ ] filter by licence (commercial use) and orientation

### DR16 MCP server (Draft)
- [~] **DR16.1 Transport and connection** (P0 · S): today local stdio plus the live socket
  - [ ] DR16.1.1 One remote URL with Streamable HTTP (with `fc-server` or the cloud)
  - [ ] DR16.1.2 OAuth discovered from the URL
  - [ ] DR16.1.3 Personal keys: shown once, expire (30 days), revocable
  - [~] DR16.1.4 Setup steps per client: Kiro, T3/ACP, Claude Code and Claude Desktop in the README; [ ] ChatGPT,
    Cursor, VS Code, Gemini CLI
- [ ] **DR16.2 Authorisation screen** (P0 · S): which projects, read-only or read and write, can create projects;
  warning for unknown clients; a recent sign-in to allow writes
- [ ] **DR16.3 Connection management** (P0 · S): list with last use, revoke one or all within seconds, expiry,
  password change cuts every connection
- [~] **DR16.4 Read tools** (P0 · S)
  - [x] DR16.4.1 List and search (`workspace_tree`, `board_search`); [ ] documents, search inside content
  - [~] DR16.4.2 Read a board with kinds, content, positions, containers and links (`board_read`); [ ] labels, a
    hierarchical summary plus detail on demand, pagination
  - [ ] DR16.4.3 Read items by id, with a document's full content
  - [ ] DR16.4.4 Read files: text from PDF, Word, Excel, CSV, plain text, in chunks
  - [ ] DR16.4.5 See images: return the image or a thumbnail for vision agents
  - [ ] DR16.4.6 What changed in a period, with author and date (from DR10.8)
  - [ ] DR16.4.7 Project people, for assigning tasks
  - [ ] DR16.4.8 Guides and templates
  - [x] DR16.4.9 The user's selection and visible area (`app_status`)
- [~] **DR16.5 Write tools** (P0 · S), grouped in the turn's transaction
  - [~] DR16.5.1 Create any kind at a position (`item_create`); [ ] automatic placement near an item or in a
    container without overlaps
  - [~] DR16.5.2 Batch: `media_import` takes many files; [ ] a wall or column with N cards in one call (Storyflow:
    up to 40), partial success
  - [~] DR16.5.3 Edit content, colour and caption (`item_update`, `item_style`); [ ] labels, replace one section of
    a document
  - [x] DR16.5.4 Move and resize (`item_transform`, `items_move`); align and layouts (`arrange_align`, `arrange_distribute`, `arrange_layout`)
  - [x] DR16.5.5 Connect with a label (`link_create`)
  - [ ] DR16.5.6 Tables: create, add rows and columns, write cells
  - [ ] DR16.5.7 Tasks with due date and assignee
  - [ ] DR16.5.8 Structures as editable items: mind map, flow chart with server layout, kanban, palette
  - [ ] DR16.5.9 Apply a template or guide, then fill it
  - [ ] DR16.5.10 Images from a URL, stored as assets with attribution
  - [x] DR16.5.11 Create boards, sub-boards and projects (`board_create`, `project_create`); [ ] per permission
  - [ ] DR16.5.12 Leave review comments anchored to items, marked as the agent's (New)
  - [~] DR16.5.13 Let the user hand over photos: `media_import` accepts base64; [ ] an upload link (S)
- [ ] **DR16.6 MCP safety rules** (P0 · S + New)
  - [x] No permanent delete: `items_delete` and `board_delete` go to the trash (R5); `trash_delete` and
    `trash_empty` delete for good, as the user can
  - [ ] Can't touch sharing links, permissions, password, plan or billing
  - [ ] Limits per call (items per batch, rows) and per minute per connection
  - [ ] Quota per plan, with a clear error and no change to the board
  - [x] Authorship: "[user] via [client]" on everything an agent does (`Author::Agent { client }`, F1)
  - [x] Undo per turn (DR11.2) (F1, R5); an automatic version before big turns (DR11.3, R5)
  - [ ] Idempotency key on every call, so a repeat doesn't duplicate content
- [x] **DR16.7 Live client** (P1 · S): the user watches the agent's changes on the canvas; [ ] a board view inside
  the agent's chat when the client supports it
- [x] Our rule on top of the spec: every UI action has a tool (`tool_name()` is an exhaustive match)

### DR17 AI through agents (check the MCP can do each, and write a suggested prompt)
- [ ] Board from an idea: walls, notes, tasks and structure from a description (DR16.5.1, .2, .8)
- [ ] Mood board: find references, add them with attribution, lay them out in masonry (DR16.5.10, .4)
- [ ] Colour palette: propose or extract colours, save them as project colours (DR16.5.8, DR5.11.4)
- [ ] Mind map or diagram from the board's ideas (DR16.4.2, DR16.5.8)
- [ ] Work plan: phases, tasks with dates and assignees, or a kanban (DR16.5.7, .8)
- [ ] Tidy a messy board: group by theme into walls, align, move duplicates to the trash (DR16.4.2, DR16.5.4, DR4.14)
- [ ] Summarise or draft: cards into a document, or a document into cards (DR16.5.3, DR4.17)
- [ ] Review: comments on gaps, contradictions and next steps (DR16.5.12)
- [ ] Guide with a framework: use a guide's back for the current step (DR16.4.8, DR9.4)
- [ ] Rebuild a board from a screenshot (DR16.4.5, DR16.5.2)
- [ ] Read sources: key points from PDF, Word or web pages into notes (DR16.4.4, DR16.5.1)
- [ ] Publish the recommended agent behaviour in the tool descriptions: at most two rounds of questions, a card with
  assumptions, next steps at the end, no invented URLs or numbers, say when something couldn't be read

### DR18 User preferences (P1 unless marked)
- [x] Double-click creates a note (P0); [ ] a setting to turn it off
- [~] Avoid overlaps when items grow (DR4.13): the switch exists (Arrange menu, `view_set`); [ ] saved with the
  preferences
- [x] Show the grid by default; start zoom for new boards (Preferences window, `prefs_set`)
- [ ] Suggest templates when creating a board
- [ ] Helpers: offer synced copy on duplicate, suggest a document, suggest a to-do title, offer to delete done tasks
- [ ] Ink effect and drawing magnet by default
- [x] Show undo and redo buttons (canvas top-left; Preferences)
- [ ] Theme: light, dark or system (P0); interface size small, medium or large
- [x] Turn each keyboard shortcut on or off (S): the shortcuts window (`?`), `prefs_set disabled_shortcuts`
- [~] Language ES and EN (P0); number and date formats, default currency, 12 or 24 h clock (M). Done: the
  12/24 h clock (due chips). [ ] the rest
- [ ] Notifications per event and channel (DR10.7)
- [ ] Privacy: whether owners of a public board can see you visited (M)

### DR19 Limits and quotas (cloud only; not for Kiroween)
- [ ] Count and limit items per account (both tools: 100 on free)
- [ ] Uploads and storage (both: 10 uploads and 1 GB on free)
- [ ] Projects (Storyflow: 3 on free)
- [ ] MCP actions per week (Storyflow: 25 on free)
- [ ] Trash and version history retention
- [ ] Usage panel
- Spec recommendation: guests always collaborate for free, and real time doesn't depend on the plan

### §20 Touch points with Design and Motion (don't build yet; keep the model ready)
- [ ] 1. Project colours (DR5.11.4) become Design colour styles or variables: assets with stable ids
- [ ] 2. Font cards (DR5.12) become Design text styles
- [~] 3. Images are shared assets referenced by id, never copied (done for images and video); [ ] SVG
- [ ] 4. Sketches and zone frames (DR5.17.8, DR7.6) can start a design space (DR5.21) as an overlaid reference
- [ ] 5. Links between modes: the design space card (DR5.21) is the first one and is part of Draft's first version
  (v1.01); [ ] a generic `link(source, target)` between ids of any mode for the rest
- [ ] 6. Search, comments, permissions, trash, history and MCP as project-wide services, common to all three modes

### Appendix A Shortcuts (spec suggestions; the UI owner decides)
- [~] Note / Heading / To-do / Table / Wall / Kanban / Document / Line / Board: N H T R W K D L B. Ours: N note,
  W wall, B board, T text label, S scene (each creates at the pointer, A4), D draw (A15); H hand, R rectangle; K, L
  unused (see Open decisions)
- [ ] Design space: E; open in Design / back to Draft: double-click or Enter on the card / a back command (v1.01,
  DR5.21)
- [x] Note on background double-click
- [x] Create next / next with arrow: Shift+Enter / Ctrl+Enter (A4)
- [~] Draw mode: D (A15); [ ] Shift+D
- [x] Select all / deselect: Ctrl+A / Esc
- [x] Duplicate: Ctrl+D, Alt+drag (A4, A5)
- [x] Cut, copy, paste, paste style: Ctrl+X / C / V / Ctrl+Alt+V (A5)
- [x] Undo / redo: Ctrl+Z / Ctrl+Shift+Z
- [~] Layer order: Ctrl+Shift+↑ / ↓ forward and backward (A5); [ ] front and back (Ctrl+Alt clashes with window
  managers)
- [ ] Send to Unsorted: Alt+` (needs DR7.3)
- [x] Search: Ctrl+K (every project; inside a text field Ctrl+K stays the link shortcut), Ctrl+F (find in the board) (R6)
- [~] Fit all / 100 % / zoom in / zoom out: Shift+1, Shift+0, Shift+2 fit selection (A3); [ ] Z, Ctrl+0, Ctrl++, Ctrl+-
- [~] Parent / back / forward: Alt+↑, Alt+← / Alt+→ and mouse buttons (A2); [ ] Ctrl+U, Ctrl+[, Ctrl+]
- [x] Present: Ctrl+Alt+P
- [ ] Dark theme: Ctrl+Shift+D
- [x] Text formatting: Ctrl+B / I / U, Ctrl+Shift+X strikethrough, Ctrl+K link (F2, A16)
- [x] Block styles: Ctrl+Shift+1 / 2 / 0 / 9 (F2)
- [x] Show shortcuts: ? (the shortcuts window)
- [ ] Settle the clashes: Ctrl+K (search or link), Ctrl+Shift+D next to Shift+D, F (folder or frame in Storyflow)

### Appendix B The spec's own P0 cut (for comparison with ours above)
- Projects and boards: root board, sub-boards with breadcrumb, infinite canvas with pan and zoom
- Items: note, heading, document, link with preview, image, file, swatch, to-do, anchored line, column, and
  (v1.01) the design space card with its empty state and the switch in and out of Design; its live preview waits for
  Design's renderer
- Operations: create, select, move, resize, duplicate, copy and paste (outside content too), delete to trash, lock,
  layer order
- Rich text with full Markdown and mentions; labels, Unsorted tray, due dates and assignment
- Collaboration: roles, invites, comments, real time with presence; undo per transaction and trash
- Global search; drag files in; MCP with authorisation, read, write and undo per turn
- The spec's P1: walls, typed tables with formulas, kanban, drawing, video, fonts, minimap, align and layouts,
  templates, My tasks, version history and activity, public link, notifications, project status and dashboard, export

## Engineering backlog (outside the draft)

### MCP parity follow-ups (see `.kiro/skills/mcp-parity/SKILL.md`)
- [ ] Try fc-mcp from a real host (Kiro / T3) and fix whatever the host trips on
- [ ] App respects/takes `<project>/.lock` while saving (offline fc-mcp + open app can race)
- [ ] Remove the socket on SIGTERM too (only Drop removes it now; the next start replaces a stale one)
- [ ] Move import `grid_centers`/`card_size` into fc-core (duplicated in fc-app/import.rs and fc-mcp/media.rs)
- [ ] A read tool for the operation log (`history_read`: recent transactions, who, when), once the app has a view
- [ ] Undo snapshots keep the whole workspace (200 steps); drawings, tables and pages make it heavier. Measure at the
  target load and consider per-board snapshots or command inverses
- [ ] Shared `build-dir` across worktrees: cargo can call fc-core "Fresh" after another worktree built its own
  copy (same unit hash), and then fails with missing modules. `touch crates/*/src/lib.rs` before building works
  around it; a per-worktree build dir for workspace crates would fix it
- [ ] Undo/redo reply `{changed: bool}` in live mode too; optional batch Apply so a live media import is one undo step
- [ ] `ItemTransform` optional `x`/`y` (inspector X edit writes a Y key when animated)
- [ ] Status line: say when a change came from an agent ("Agent: board_create")
- [ ] Inspector still uses emoji glyphs (🗑 ⬆ ⬇ ➡ ◆ ◇): switch to Phosphor icons

### Bugs, performance and polish
- [ ] egui's `dnd_release_payload::<T>` takes the payload whatever its type, so `pointer.rs`'s toolbar-tool drop
  swallows any other drag released over the canvas. The tray drop runs first and checks the type
  (`has_payload_of_type`); the tool drop should do the same (R2)
- [ ] Label pills and reaction chips hang half off a card's bottom edge; in a wall they can touch the next card.
  Cards could reserve a strip for them (R2, my judgment)
- [x] Notes and text labels are Markdown since file version 3, and their cards draw it with `richtext`, so a
  migrated note's escapes (`5\*3\*2`) show as the plain text they stand for
- [ ] Re-seed `/home/longrun/.t3/fc-dep-seed` with fc-net's dependencies (ureq, rustls, ring, webpki-roots), or
  every worktree compiles them once
- [ ] Owner: re-test selecting ~50 videos; tune `MAX_PLAYING` (media/mod.rs) if needed
- [ ] Optional: "play all" mode that round-robins the budget across selected videos
- [ ] Test by hand: drag files from a file manager, paste an image, picker, drag cards into/out of walls (owner)
- [x] Import copies on a worker thread; `import::poll` places the cards when the copy ends (one undo step, as before)
- [x] `at_rest` compares the workspace with the last undo snapshot only after a change (`has_uncommitted_changes`)
- [ ] `draw_order` rebuilds its sets and maps every frame; cache it on a revision that `dispatch` bumps
- [x] Images and GIFs decode near the size on screen (`decode_side`, sharper on zoom); GIF frames share
  `GIF_TEXTURE_BUDGET` (equal shares, frames thinned, off-screen GIFs dropped first)
- [ ] GIFs decoded while fewer GIFs were on screen keep their bigger budget share until they leave the screen;
  re-decode them smaller on zoom-out if the total runs over in practice
- [ ] Import progress only shows in the hint line ("Importing · 3 of 30 files"); a placeholder card at the drop point
  would show it in place
- [ ] Live socket path over 107 bytes (the Unix limit) fails to bind, so live mode is silently off for project folders
  longer than ~87 characters. Fall back to `$XDG_RUNTIME_DIR/frankencanvas-<hash>.sock`, with fc-mcp computing the same
- [ ] `app.status` is never drawn: save failures, import results and command refusals reach nobody (MCP `app_status`
  doesn't carry it either)
- [ ] Nothing saves on exit (no `eframe::App::on_exit`): a change made while busy (typing, mid-drag) right before
  closing the window is lost
- [ ] Dev builds decode media several times slower than release (stress board: ~10 s vs ~2 s after fit), probably
  overflow checks and debug assertions in dependencies. Try `debug-assertions = false` and `overflow-checks = false`
  under `[profile.dev.package."*"]` (root Cargo.toml, lead)
- [x] Autosave clones the workspace and writes the JSON on the UI thread after each edit; move it to a worker
  (`autosave.rs`, 2026-11-23)
- [~] `Document::item(id)` is a linear scan. The link loop (`canvas/links.rs`) and link hit test now build an id map
  once per frame; [ ] links aren't culled; [ ] the media card checks `selection.contains` per card (a scan of the
  selection for every media card, every frame)
- [ ] Stress board generator in the repo (100+ images, 30 videos, 40 GIFs, hundreds of notes). The 2026-11-22 run used
  throwaway scripts: ffmpeg `testsrc` media (with `hue` varied so files differ), fc-mcp offline `media_import` and
  `item_create`, then the app on a hidden Hyprland workspace driven over MCP live (see HISTORY). Measure frame time
  in a release build.
- [ ] Id newtypes: `Id` and `BoardId` are both `u64` aliases, so swapped ids compile (`#[serde(transparent)]` keeps
  the JSON)
- [~] Colours declared outside theme.rs: `projects.rs` `tone` (a ponytail copy "until theme.rs exposes light-chrome
  tokens", which it does now); theme.rs's four legacy aliases. The canvas now uses `theme::CANVAS_BG`, `ACCENT`, `LINE`
  and `SLIME` where its colours had the same value; [ ] the rest (`INK_2`, `MUTED`, skeleton, link, wall bar, Start
  pill background) wait in `canvas/paint.rs` for theme tokens
- [ ] Inspector board panel lists shortcuts that don't exist ("Space play/pause · Home rewind · F fit · Ctrl+O open";
  fit is Shift+1). Generate the list from `shortcuts::bindings()` and `tool::TOOLS`
- [ ] Show media error messages (MediaFrame::Failed text) in a tooltip
- [ ] Phosphor `minus` + `corners-out` icons for the zoom pill
- [ ] Remember sidebar expand/collapse state between runs
- [ ] Checkbox/control borders below 3:1 (LINE_2 on white); decide darker border
- [ ] Wayland-native drag & drop (needs a winit with Wayland DnD, or a portal)
- [ ] Skeleton first paint for media cards (isaac-dsgn §16)
- [ ] README: the "Status" paragraph and the "29 dead-code warnings" line are out of date

### Phase 1 review follow-ups (looker, 2026-11-22; details in `docs/agents/phase2-conflict-map.md`)
- [x] Notes become rich text: run `richtext::escape_plain` once on older note text (a version 3 migration), or
  `5*3*2`, `a==b`, `#{x}` and `! ` at a line start change meaning. `\\server` paths lose one backslash either way
  (done by S1, `migrate.rs`)
- [ ] `check_references` ends in `_ => Ok(())` over `Command` and `ItemKind`: project colour ids in `BoardUpdate`,
  `LinkStyle`, kanban and table colours aren't checked (they draw grey when missing). List every variant
- [ ] Stamps: `BoardDelete` and `BoardMove` don't mark the old parent/project changed; `ProjectColorUpdate` marks
  nothing; `ItemsReorder` and wall siblings re-laid out aren't marked edited
- [ ] `Journal::apply` closes the open transaction before a command that then fails (an empty step, `can_undo` true)
- [ ] Rich text layout: a zoom step change re-lays out every visible card in one frame (hitch risk with hundreds of
  cards); cap re-layouts per frame or draw the old step scaled. Measure first
- [x] Rich text hashtags are always parsed; DR6.10 says they are a project preference (they only look like tags
  with `uses_hashtags` on)
- [ ] `shortcuts::bindings()` and `toolbar::slots()` build a `Vec` every frame; make them static
- [ ] Two `Table` types (`kinds::Table` item, `richtext::Table` pipe table) and `kinds::Stroke` vs egui's `Stroke`
- [ ] `color::palette::Theme` reads like fc-app's `theme` module; rename (`ColorTheme`) before the dark theme

### Final integration follow-ups (looker-2, 2026-11-22; what parallel work left, biggest first)
- [x] Autosave runs on the UI thread after every gesture: `FrankApp::save` clones the workspace, serialises it and
  fsyncs (`app.rs`, `project::save`). Done in `autosave.rs`: one save thread, newest snapshot only, at most every
  `SAVE_INTERVAL` (1 s), flushed on Ctrl+S and on close; live MCP no longer saves per command
- [ ] `autosave.rs` and `resume::spawn_writer` are the same pattern (a thread that writes the newest value it gets).
  Make one generic writer with flush and finish, so the view state stops losing its last write at quit
- [x] Live MCP read requests (`Tree`, `Read`, `Search`, ...) cloned the whole workspace each. They now use
  `FrankApp::read_workspace`, which moves the open doc into `ws` for the read; so do the agent's version save,
  compare and restore
- [ ] `board_read` of a 1 500-card board answers ~3 MB of JSON (~190 ms in a debug build). DR16.4.2's summary plus
  detail on demand and pagination would cut it
- [ ] Right after an agent creates many cards, the first frames lay out all the new text at once, and live
  requests wait for those frames (~1 s per request in a debug build at 1 500 cards). Spread the layout over frames
- [ ] A kill (SIGTERM, logout) skips `on_exit`, so up to `SAVE_INTERVAL` of changes can be lost. Flush on SIGTERM too
  (the socket cleanup has the same gap)
- [ ] Every command bumps `doc_revision`, so a move drag rebuilds the whole board index (`canvas/index.rs`) on every
  frame. Plan: a transform-only path that updates the moved items' bounds and cells in place
- [ ] Two board thumbnails, neither cached: the board card (`cards/board.rs`, `paint_thumbnail`) and the dashboard's
  project card (`dashboard/card.rs`) each walk up to 200 items of the child board every frame. Plan: one
  `boards/thumbnail.rs` that caches a mesh per (board, revision) with a budget, used by both
- [ ] Threads per request instead of a pool: import copy, frame grab, open file, save copy, font upload, palette,
  image replace, page export, and one `fc-remote-conn` thread per socket connection (`remote.rs`, unbounded). Plan: a
  small shared I/O pool (2 workers) and a cap on live connections
- [ ] Pasting an image reads the clipboard image and encodes it as PNG on the UI thread (`import.rs`
  `clipboard_image_png`, `clipboard/os.rs` `read`); a 4K screenshot stalls the frame. Move it to a worker
- [ ] `Item::image` (crop, ratio, adjustments) sits beside `ItemKind::Media` on every item. Moving it into the
  variant (`Media { asset, media, edits }`) needs a file version 5 step in `migrate.rs` and touches A9's viewer, the
  stack and the clip; worth it only with the next media change
- [ ] Synced copies share kind data, caption and style but not an image's crop, adjustments or origin
  (`items/sync.rs` `SharedContent`). Decide with the owner whether a crop is content (shared) or layout (per copy)
- [ ] To-do task text has its own layout cache next to the shared one and no project colours or hashtag setting
  (`cards/todo/measure.rs`): pass the board's `RichContext` to `measure` and `task_text`, and use
  `richtext::cache::shared_layout`
- [ ] On-canvas popups that close on Escape (to-do details, ticket card) still let the canvas's Escape clear the
  selection in the same frame; consume Escape in the popup. The page editor, dashboard, viewer, URL prompt,
  eyedropper and cards open for editing are handled (`shortcuts::is_canvas_covered`)
- [ ] One-key tools versus typing on a selected note (DR5.1.1): with one note or heading selected, V, H, D and the
  other tool letters type into it. Owner's call: keep, or let tool keys win and start typing only on Enter
- [ ] Alt+drag (lasso on empty space, duplicate on an item) is taken by most Linux window managers (GNOME, KDE,
  Xfce move windows with it); Hyprland leaves it. Offer a second binding if the owner hits it
- [ ] `check_references` still ends in `_ => Ok(())` over `Command` and over `ItemKind`; asset ids are checked on
  create only (`kinds::asset_ids`), updates rely on `assets::asset_path` refusing paths. List every variant
- [ ] People: add and rename only (`people_add`, `people_rename`); removing someone (and taking them off every task,
  ticket and comment) waits for DR10's members list
- [ ] The toolbar's More menu repeats the toolbar's Upload button (both come from the same entry lists)
- [ ] Colours outside `theme.rs` in new code: to-do chips (overdue, person colours), image viewer backdrop and crop
  overlay (all marked `ponytail:`)

## Later (other modes)
- [ ] Story: scenes, choices, variables, story check, bound screens (waits for the Story decision)
- [ ] Design mode: inventory in `docs/design-funciones.md` (Figma + Pencil, 477 functions, plus 16 of our own in
  part K); what Draft already gives it and what is missing: `docs/design-gap.md`. Entry point from Draft: DR5.21
  - [ ] Export (part K, owner 2026-11-23): SVG for logos, icons and vectors (K1), then code as HTML + CSS + JS,
    HTML + Tailwind and React + CSS from one intermediate tree (K2, K3), in an Export panel, "Copy as" and MCP (K4)
    - [x] K1 SVG export: in the Kiroween cut (step 5 above), on the Draft shapes and paths that exist today
  - [x] Design basic (spec Requirement 6, task 7): design spaces, Design toolbar (Frame F, Line L), frames with
    containment by geometry, layers panel, properties panel, font family and weight on text labels
  - Found in the Design basic run (2026-11-26):
    - [ ] Dark text on a light frame looks grey in the dark theme (probably egui's text coverage tuned for light on
      dark); check in the light theme and with the lead
    - [ ] Items inside a hidden frame are hidden but still picked by clicks (`index.rs` hit skips only hidden items)
    - [ ] Rotated frames clip their content to their axis-aligned box
    - [ ] A frame's title isn't clickable (Figma selects the frame by its title; here clicking inside selects it,
      so a marquee can't start inside a frame)
    - [x] Tool flyouts (G-13: Move, Frame, Shapes, Pen, Text) and the Assets tab (G-02: colours, fonts, images)
    - [ ] The colour picker of G-07, effects (D7)
    - [x] Dark text on a light frame looks grey in the dark theme: every text run was made readable on the dark
      board under the label (`richtext::look::run_format`); with literal colours the backdrop is now the black or
      white the stored colour reads on (`rich_card::look`)
    - [x] Items inside a hidden frame are hidden but still picked by clicks (`hit.rs` skips them now)
    - [~] Rotated frames clip their content to their axis-aligned box: egui clips to rectangles only; documented
      (ponytail in `canvas/items.rs`); exact clipping needs a render-to-texture or a stencil
    - [x] A frame's title isn't clickable: a click on the title selects the frame (`design::frames::title_at`)
    - [ ] Frame tool flyout and shape flyouts (G-13), Assets tab (G-02), the colour picker of G-07
  - [x] Design v2, MCP side (`design-mcp` run, 2026-11-27, brief `docs/agents/design-v2-run.md` items 1–11):
    explicit parent (`Item::frame`, file version 5), node tree with relative positions (`design_read`),
    `design_apply` batch, `design_move`, `design_check`, `design_render` (PNG), text measured in fc-core,
    variables with light/dark modes, `Icon` item + `icon_search`, `design_guide`, version with the git commit,
    Ellipse as a string, no default stroke, compact `board_read`, `arrange_align` `to` + `inset`. Acceptance: the
    Customers screen in 9 calls, `design_check` clean
  - Found in the Design v2 MCP run (2026-11-27):
    - [ ] App side (design-ux): emit `design_move` from the layers panel and drops, `design_apply` from the panels;
      draw a frame's `radius` (stored and exported, not drawn on the canvas yet); the icon picker and the Variables
      window over `kinds::icon::search` and `variables::Palette`
    - [ ] `copy` overrides apply to the copy's root only; per-descendant overrides by key (Figma's instance
      overrides) would let a table row be copied and refilled in one op
    - [ ] Kerning and shaping are left out of fc-core's text measure (`text_metrics.rs`): fine for Latin UI text,
      not for other scripts; text in a group inside auto layout flows as the group, whose box layout doesn't move
      its members yet
    - [ ] `design_apply` deletes skip the trash (undo still brings them back); route through `trash` if the owner
      wants them restorable from the Trash window
    - [ ] Geist isn't installed on the dev machine; bundle it next to Inter if designv2 screens should render in it
    - [ ] F15 of the study (a board in `workspace_tree` that `board_read` didn't find): both answer from the same
      workspace (`app.read_workspace` live, the store offline), so a delete between the two calls is the likely
      cause; not reproduced
  - [x] Design shapes (`design-shapes` run, 2026-11-26): groups and mask groups (Ctrl+G, Ctrl+Shift+G,
    Ctrl+Alt+M), polygon (Y) and star (J) tools, vector edit mode (double-click a path), booleans, flatten
    (Ctrl+E), outline stroke (Ctrl+Shift+O), stacked fills, linear and radial gradients, image fills (fill, fit,
    crop, tile), stroke position, dashes, caps and joins, drop and inner shadows, layer blur, background blur and
    blend modes (stored and exported; not drawn on the canvas yet), concave fills fixed
  - Found in the Design shapes run (2026-11-26):
    - [ ] Background blur and blend modes on the canvas: need render-to-texture (a wgpu callback) or a stencil
    - [ ] Masks and rotated frames clip to boxes on the canvas (egui clips to rectangles); SVG is exact
    - [ ] Booleans are destructive (a path, curves cut into lines); Figma keeps a live boolean group
    - [ ] Paths have one contour: boolean holes are joined by a cut, which a stroke shows
    - [ ] Gradient handles on the canvas (G-07), angular and diamond gradients, fill reorder by drag
    - [ ] Vector edit: several points at once, unmirrored handles, delete and heal, bend tool
    - [ ] Layer blur is an approximation (copies around a circle); shadows are layers of the outline (no real blur)
    - [ ] Polygon and Star keys (Y, J) are ours; ask the owner (Figma has none)
    - [ ] Design shapes paint every frame without a cache (triangulation, gradient meshes); cache per revision if a
      heavy design space gets slow
    - [ ] Creating a frame over existing items doesn't take them in (they stay under it); Figma wraps them
    - [ ] Hidden/visible and lock for several rows at once; Shift-range select in the layers panel
    - [x] Text labels in Design draw any installed or project font (E3.1, font picker G-05), with line height,
      spacing, alignment, resizing modes, case and max lines (`text_typography`)
    - [x] Auto layout on frames (F: `layout_set`, `layout_remove`, `layout_child`, `layout_wrap`, Shift+A), constraints
      (B12.1), rulers and guides (`ruler_guide_*`), Alt measurements, pixel grid (A6.1, A6.8, A6.9, A7.1)
  - [x] Design UX (`design-ux` run, 2026-11-27): Figma selection rules and keys, hover outline, edge and rotate
    handles, Alt/Shift resize, smart guides with spacing, Text tool click/drag, layers panel re-parent
    (`design_move`), Variables window (G-11), colour variables in the panel, frame mode, icon picker
  - Found in the design-ux run (2026-11-27):
    - [ ] Look at the Design UX in the running app (not done: the app's window wasn't on the active workspace)
    - [ ] Number variables in the properties panel (radius, gap, padding, stroke width)
    - [ ] Variables window: add and rename modes, groups inside a collection
    - [ ] Tab / Shift+Tab to the next sibling (egui moves focus with Tab before the canvas sees it)
    - [ ] Multi-selection resizes freely and rotates (today: the uniform scale box)
    - [ ] `item_style` on a field bound to a variable is undone by the next resolve (request in
      `docs/agents/history/design-ux-requests.md`)
    - [ ] Frames with a corner radius still clip their content to the square box (egui clips to rectangles)
  - Found in the design-layout run (2026-11-26):
    - [ ] Italic is egui's slanted glyphs; load the family's italic face (`swatch_font::fonts` has no style in its key)
    - [ ] Items don't snap to ruler guides; no Shift+R to hide the rulers, no Ctrl+' for the pixel grid
    - [ ] Auto layout's padding and gap bands can't be dragged on the canvas (F4.2); no grid flow (F9)
    - [ ] Deleting a child of a frame with auto layout re-flows it on the next board command (deletes go through the
      trash, outside the board-command path that runs `auto_layout::Before::reflow`)
    - [ ] Absolute children of an auto layout frame don't follow constraints (F7.2); no Ctrl to resize a frame without
      its constraints
    - [ ] Shapes group rows for Arrow, Polygon and Star and a Design pencil (G-13) wait for those tools
    - [ ] Letter case in display also cases link URLs inside the label (the layout cases the whole source)
    - [ ] SVG export doesn't wrap auto-height and fixed labels (SVG text has no wrapping)
    - [ ] K2–K3 code export: waits for frames and auto layout (part F), then components (G) and variables (H)
- [ ] Motion mode (a launch mode, owner 2026-11-30): old timeline parked in `crates/fc-app/parked/timeline.rs`; build from `docs/motion-funciones.md` (P0 cut in its Appendix B) and the Pencil screens `40/41`
  - [x] Function spec: `docs/motion-funciones.md` (local only, like the other specs; MO1-MO27, P0 cut in Appendix B)
  - [ ] Owner decisions in the spec: time unit (ms vs frames, §1.2), editing an animated property in Design (§1.3),
    linked vs loose animation styles (MO15.3), shortcut storage by physical key or by character (MO27.1.10)
  - [x] Motion interface in Pencil: icons (02 L-O), `07 · Componentes Motion`, `07b · Barras y paneles Motion`,
    screens `40/41 · Motion` (M-01 to M-09), send to Draft (D-14 to D-16, G-14, M-07); HD in `Pantallas HD/Motion`
  - [x] Re-export every HD folder with the current accent and the Motion changes (local only, 278 + 18 PNG)
  - [x] Core and MCP for MOA1 (2026-12-01): compositions, time layers, relative keys, per-side easing, styles,
    `frame_at`, `motion_apply` + operation tools, `timeline_read`, `composition_frame_render` (MOA1 passed)
  - [ ] The app's Motion screen on that core (MOP1): viewer from `motion::evaluate::pose_at`, transport, timeline,
    properties with ◆, emitting `Command::Motion`; the mode switcher without "Soon". Built 2026-12-01 (branch
    `feat/motion-app`); tick when a person passes MOP1
  - [x] Output and render queue (MOA2 passed 2026-12-01): MP4 / GIF / PNG sequence through ffmpeg (`fc-render`),
    `composition_export`, `render_queue_*`, send to Draft (`frame_send_to_draft`, `FramePreview` card)
  - [x] Spring and curved paths (MOA5 passed 2026-12-01): time-based spring easing (`bounce`; `spring`,
    `spring_bouncy`), motion path handles on x/y keys (`motion_path_set`), path drawn and edited in the viewer
  - [x] Nested scenes (MOA6 passed 2026-12-01): `composition_nest` (a scene is an instance of its frame; start,
    trim, stretch with the layer's own fields; no cycles), `composition_update` `fit_to_content`, browser nesting
  - [x] Web export (MOA7 passed 2026-12-01): WebM VP9 with alpha, Lottie baked from the evaluator, compatibility
    notes (MO22.4.1) in exports, `composition_list`, the Output section and queue rows
  - [ ] Found in MOA5–MOA7: orient along the path (MO14.3), even speed along a path, mirrored path handles,
    physics springs and a spring editor, slip gesture for nested bars (MO8.4.4), a Fit to content button, a bare
    name prefers the shallowest match (a text named like its scene), keys a scene puts inside its own instances
    don't reach the film, precompose (MO8.12.2), vector text in Lottie, one precomposition per clip instead of
    nested masks in Lottie
  - [x] Edit an animation by name (MOA3 passed 2026-12-01): `keys_scale` (factor or span; around the first key,
    each layer or a time), `composition_update` `extend_ms`
  - [x] Animated components for agents (MOA4 passed 2026-12-01): a main's composition plays in every instance (no
    copied keys), an instance's own delay and length, fill keys from colour variables
  - [x] Found in MOA3/MOA4: app gesture for `keys_scale` (Alt+drag the first or last selected key), the instance's
    own start and length in the properties panel, fill variables resolved in each instance's mode (2026-12-01;
    the app parts need a person, MOP1)
  - [ ] Variant transitions (MO16.2, P1): "go to the hover variant" computes the keys from the variant's values;
    a `{"component": …, "variant": {…}}` reference for agents instead of the variant's layer name
  - [ ] Motion's missing P0 bits found while building MOP1: anchor point tool and property, pen in Motion, work
    area, layer rename/delete from the rows, label colours, Mode menu, keyframe section (MO6.4), graph editor value
    and handle drags, shortcut editor (MO27.1.2), a render's range and its own settings, background field
  - [ ] Motion keeps time layers through the trash (today only undo restores them) and when a node is duplicated
- [ ] Short context menus and floating bars (owner 2026-11-30; design done in Pencil `07c`, rules in
  `docs/design/menus-and-bars.md`)
  - [ ] Draft canvas menu: regroup `canvas/menu.rs` `ADD_SECTIONS` + `cards::ADD_ENTRIES` into one "Add ›"
    submenu; move the `view_menu.rs` toggles into View ›, Board background ›, Present ›; drop Preferences
  - [ ] Draft card menu: fold order, arrange, connect, convert, select into submenus; each kind's `menu_section`
    becomes a submenu named after the kind (Image ›, Video ›, Link ›, Board ›)
  - [ ] Floating bar on selection (note, text, image, shape, line, video, board, several) reusing
    `canvas/format_bar.rs` parts; button states on/mixed; hide while dragging; flip below when no room
  - [ ] Design layer and canvas menus (Figma order), Design text and frame bars
  - [ ] Motion layer, keyframe and composition menus (with Motion)
  - [x] Look: rebuilt after Figma/FigJam (owner: "it must look like Figma"); menus, bars, popovers and tooltips are
    always dark (`overlay/*` tokens, same values in both themes), Pencil `07c` frame `eGS4e`
  - [ ] `theme.rs`: add the `overlay_*` token functions (pen variables `overlay/*`) and use them for every menu,
    popover, tooltip and floating bar, in both themes
  - [ ] Selection handles like FigJam: white corner squares, connector dots 18 px out, handles hidden while a
    popover is open
- [ ] Icons from the kit's icon pass (owner 2026-11-30): `icons.rs` maps Draft text/heading to the T, Design space
  to the frame card, mode Design to `bounding-box`, sketch to `notepad`, and the other changed glyphs (list in
  HISTORY 2026-11-30 "Icons")
- [ ] Settings window and Preferences menu (design `50 · Settings`, rows in `docs/design/settings-account-collab.md`
  part 1): replace the egui Preferences window (`prefs_window.rs`) with the sectioned window, move Preferences ›
  and Settings… to the app menu, add the new prefs keys with a `prefs_set` tool each; shortcut recording and
  conflicts (MO27.1)
- [ ] Account (design `51 · Account`, part 2): needs accounts and a server; until then only the signed-out states
  (account menu signed out, Settings › Sign in panel)
- [ ] Collaboration (design `52 · Collaboration`, part 3): the signed-out Share is today's `topbar/share.rs` in the
  new look; presence, comments panel, notifications, activity and versions need Commands and MCP tools (invite,
  role, link access, comment, resolve, save and restore a version)

## Done before the draft

### Milestone 1: mood board
- [x] Workspace: projects + nested boards/folders, path, move, delete, rename (lead)
- [x] Item kinds `Media`, `Wall`, `BoardRef`; `Item.parent` for wall membership (lead)
- [x] Wall layout: stack cards, auto height, insertion index, insert/detach, tests (core-wall)
- [x] Assets: detect kind by magic bytes, hash-named copy into `assets/`, dedupe, image size probe, tests (core-assets)
- [x] Project folder: load/save `workspace.json` atomically, migrate old `.frank.json`, tests (core-assets)
- [x] Shell: Layers sidebar removed, Motion timeline parked, inspector hidden by default (lead)
- [x] Projects sidebar: projects list, board/folder tree, new/rename/delete, open, drag a board into another (projects-nav)
- [x] Breadcrumb + back (Alt+↑), double-click a board card to open it (projects-nav, canvas-moodboard)
- [x] Media cache: images + animated GIFs on background threads, texture upload, eviction (media-image)
- [x] Video: ffmpeg child process, muted autoplay, loop, play/pause, poster, playback budget (media-video)
- [x] Drag & drop one or many files, drop into a wall, Ctrl+V image paste, file picker (import-dnd)
- [x] Canvas: render image/GIF/video/wall/board cards in v3 style; drag cards into/out of walls; Wall + Board tools (canvas-moodboard)
- [x] Floating bottom toolbar with Phosphor icons, Upload button, zoom pill (toolbar)
- [x] Theme: v3 light tokens, Inter font, Phosphor duotone icons rendered from official SVGs (theme-icons)
- [x] Media cache, video and icons wired into canvas and toolbar
- [x] Integration pass, run end to end, fix, commit (lead)

### MCP parity
- [x] `fc-core::command`: `Command` enum + `apply` + `Outcome`; undo snapshots moved there, workspace-wide
- [x] Every UI mutation goes through `app.dispatch(Command)` (sidebar, canvas, import, toolbar, inspector)
- [x] `crates/fc-mcp`: stdio MCP server (initialize, tools/list, tools/call), offline mode on the project folder with a lock
- [x] Live mode: local socket `<project>/.frankencanvas.sock`, app applies forwarded Commands each frame
- [x] Tools for every Command plus reads, history, media import and live view tools
- [x] Docs: harness config snippet in README (Kiro / T3 / any MCP host)

## App interface design (Pencil, `kiroween thing.pen`)
- [x] Phases 1-5 done: foundations, icons, components, bars and panels, screens (Inicio, Draft, Design, transition).
- [x] `text/tertiary` limited to disabled states; other uses moved to `text/secondary`.
- [x] Accent darkened to #0070D6 (4.9:1 with white).
- [ ] Owner: review the 88 hand-drawn icons (sheet in `02 · Iconos`).
- [x] Reconcile AGENTS.md visual rules with the new interface brief (accent #0070D6, Phosphor regular, light/dark).
- [ ] Re-export `docs/design/interfaz/flujo/*.png` if H-05, D-01, D-06, G-01, G-02 or D-02 change (transition row uses them).
- [x] Extra states: Motion disabled, loading, errors/offline, read-only, compact window.
- [ ] Re-export the HD folders (components, bars, screens) so they show the new accent.

### Interface kit in the app (run `docs/agents/ui-kit-run.md`)
- [x] Tokens light/dark, theme preference + MCP, Phosphor regular, kit widgets, toasts.
- [x] Top bar, panels, toolbar, Home, Ctrl+K search, cards, every other window; D-13, E-01, E-02, E-03, E-05.
- [x] Review fixes (both reviews' majors).
- [ ] Owner: white text on `status/danger` is 3.67:1 light, 2.83:1 dark (pen colour). Darker button fill `#C9381A`?
- [ ] Owner: Home drops the Recent boards row and the Boards column (pen has neither), keep that?
- [ ] Context menu Delete says why it is disabled (`menu::danger_entry` gets `why_disabled`; then drop
  `inspector::delete_entry`).
- [ ] Home: `CardPaint` gets `doc_revision` so thumbnail boxes are cached; `recent_projects` built once per frame.
- [ ] Kit `NumberInput` draggable (value left, unit right), then inspector Size/Spacing/Columns use it.
- [ ] D-03 swatches 24 px in rows of 6 (`color_picker.rs`).
- [ ] Remaining `on_hover_text` in `inspector/`, `draw_mode.rs`, `projects*`, `tray.rs`, `arrange_menu.rs` → kit tooltip.
- [ ] Tray toggle drawn active (accent) while open; panel toggles aren't.
- [ ] Offline signal from `net.rs` so the E-03 banner can show.
- [ ] Edge resize handles (one-axis resize in `drag.rs`), then the 8 handles of the pen.
- [ ] `widgets.rs` (~900 lines) and `theme.rs` (~715) over the 400-line ceiling: split by topic.
- [ ] UI text renders 1–2 px larger than the pen at the same size (hinting?); compare side by side.
- [ ] Draw bar (874 px) overflows a 1024 px window.
- [ ] Fix `migrate` test: `app/workspace.json` is no longer a version 1 sample (or ignore `app/` in git).
- [ ] Not verified by hand: menus, click to place, draw mode, Share, Ctrl+\, hover states, Home menus.
