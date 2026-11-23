# Run brief: Draft spec DR7, DR8, DR9, DR11, DR12 (multi-agent, round 2)

The owner asked for DR7 (organisation), DR8 (tasks), DR9 (templates and guides), DR11 (history and recovery) and
DR12 (search). DR10 (collaboration) is skipped for now: it needs a server and comes later.

Everything in `docs/agents/dr0-6-run.md` still applies (sources, skills, worktree setup, ownership, report format),
with these changes:

- **Spec:** `/home/longrun/.t3/projects/kiroween1/docs/draft-funciones-v1.01.md` (v1.01 replaces the first draft).
  Your lines are in `docs/TODO.md` under your DR section.
- **HISTORY:** don't edit `docs/HISTORY.md`; write `docs/agents/history/<agent-id>.md`. Tick only your lines in TODO.
- **At most 5 agents run at once** (provider rate limit). Commit early and often: a run can stop on the rate limit,
  and committed work is never lost.
- **Disk is tight:** never run release builds; never `cargo clean`.
- **What exists:** read `docs/HISTORY.md` (the §0–DR6 run section), `crates/fc-app/src/canvas/README.md` and
  `docs/design-gap.md`'s "What Draft already gives" list before designing. The seams: command sub-enums per area
  (`Command::<Area>(<Area>Command)` in its own file, tools in `fc-mcp/src/tools/<area>.rs`, names `<type>_<op>`,
  checked by a test), per-area `pub const BINDINGS`, per-area `*State` on `FrankApp`, cards in `cards/<kind>.rs`,
  `Field::Part` + `Card::edit_part` + `Card::interact`, `color_picker::pick`, `people_add`.
- **Things that need DR10** (other people, accounts, a server, notifications by email or push) get the smallest
  local hook, a `// ponytail:` and a TODO note. Examples: "deleted by others" in the trash is empty locally; per-person
  undo distinguishes the local user from agents.

## Decisions taken for this round (lead's judgment; flagged to the owner)

- **Trash (DR11.4):** deleting items, boards and projects moves them to a per-project trash stored in the workspace
  (with where they were: board, position, wall, links). Restore puts them back, or in the root board's Unsorted tray
  if the place is gone. Retention: 30 days by default, a project setting; emptying is explicit. Undo still works as
  today. MCP deletes go to the trash too (DR16.6 safety rule).
- **Unsorted tray (DR7.3)** replaces every "free spot" ponytail: dropping cards on a board card, move to board,
  restore from trash. Grep for `Unsorted` / `free spot` ponytails and switch them.
- **Undo per author (DR11.1, DR11.2):** the user's Ctrl+Z undoes the user's own transactions; an agent turn can be
  undone on its own even after later user edits, when nothing conflicts, and reports what it couldn't revert. This
  needs per-transaction before/after data (not only whole-workspace snapshots); keep memory budgets (code-style §6).
- **Version history (DR11.3):** named and automatic snapshots of a project in its folder (for example
  `.history/<id>.json`), automatic before big agent turns and at most hourly while editing, with a size budget;
  view, compare, restore the whole project or one item.
- **Reminders (DR8.2):** an in-app notice while the app is open (and a desktop notification if a pure-Rust crate does
  it without native build pain); email or push is DR10.7.
- **Templates (DR9):** templates are serialised boards (DR9.2). The system library is a small set of invented
  templates (mood board, creative brief, storyboard, project plan, character profile, weekly plan, and the v3 sample
  board) marked `// ponytail:` as invented content. Guides (DR9.4) are templates with front and back per step.
- **Semantic image search (DR12.3, P2):** no local model. Agents (or the user) write descriptions and tags for images
  over MCP; search covers them. Mark the embedding part as a hook.

## Areas (6; 5 run at once)

### R1 · containers (DR7.1, DR7.2, DR7.6)
Free wall (create empty or around a selection, nesting, collapse, themes, header highlight, walls in sequence,
present step by step: hook to DR13), and zone frames (mark an area without grouping; present, export and share are
DR13/DR14 hooks). Decide with the owner's naming decision in TODO in mind: our stacking `Wall` is the spec's Column
(DR7.2, done). Propose names in the report; keep existing data loading. Owns new `fc-core/src/kinds/frame.rs` and the
free wall's files, `fc-core/src/wall.rs` (changes for nesting), cards for both.

### R2 · organisation data (DR7.3, DR7.4, DR7.5, DR7.7)
Unsorted tray per board (and switch every free-spot ponytail to it), project labels (create on the fly, assign,
manage, packs, filter: highlight on the canvas and list), reactions (emoji picker from A16), favourites. Hashtags in
rich text (DR6.10) link to labels when the project setting is on. Owns new `fc-core/src/labels.rs`, `tray.rs`,
`reactions.rs`, `favourites.rs` and their tools, and a tray UI (sidebar or board panel).

### R3 · tasks (DR8)
Due dates, reminders, assignment across to-dos and kanban tickets, My tasks view (across projects, grouped by date
or project, links to the item), calendar or timeline view, task states shared between to-do and kanban. Owns new
`fc-core/src/tasks.rs` (a query over to-dos and tickets), `fc-app/src/my_tasks.rs`, `calendar.rs`, reminder worker.

### R4 · templates and guides (DR9, DR2.7, DR1.1.1)
Template library (categories, search, live preview, keep or clear sample content, suggest when creating a board),
templates as data, save a board as a template (with or without sub-boards), step-by-step guides (front, back, flip,
grid or step view, progress, own guides, context for agents over MCP). Wire "Save as template" (A2's disabled
button) and "create project from a template" (A1's hook). Owns new `fc-core/src/templates/`, `fc-app/src/templates/`,
bundled template files under `crates/fc-app/assets/templates/` or core data.

### R5 · history and trash (DR11)
Trash (decision above) for items, boards and projects, with tabs, grouping by date, restore, empty and retention;
undo per author and agent-turn undo; version history. Owns `fc-core/src/journal.rs`, `history.rs`, new
`fc-core/src/trash.rs`, `fc-core/src/versions.rs`, `fc-app/src/trash.rs`, `fc-app/src/versions.rs`. Changes to
delete paths in `command.rs`, `items/`, `board.rs`, `project_info.rs` are yours; keep them small and list them.

### R6 · search (DR12)
Global search over board names and every item's text (notes, pages, cells, tickets, captions, comments, labels),
with the board path and a highlighted snippet, sort, filters (person, kind, label, date, project), open the result
(board, camera, highlight on the canvas), search as a link, recents; find in the board stepping through matches;
semantic image search through descriptions (decision above). An index rebuilt on change, not per keystroke over the
whole workspace; budgets. Owns new `fc-core/src/search/`, `fc-app/src/search/`, `tools/search.rs`; extends
`board_search` or adds `search` tools.

## Order

R5 (trash) and R2 (tray) change shared delete and placement paths, so they start first, with R6, R3 and R4. R1
starts when the first one finishes. A looker reviews and integrates at the end.
