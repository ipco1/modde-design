# ui-home: Home screen and Ctrl+K search (branch `ui/home`)

Commits: `5f8e59d` (remove from recents: core, live, MCP, tests; home icons), `0372aa8` (Home, search, D-01),
`20fab52` (view toggle fix, suggestions bar), `e16c806` (ponytails, parity inventory), plus this report.
`app.rs` and `main.rs` are untouched: the two stubs the frame loop calls live in `dashboard/mod.rs`.

## What changed, per screen

**Home takes the whole window** (`dashboard::covers_window` is `is_open`; `dashboard::show_home` draws it). The
app still resumes the last board at startup; Home is the logo menu's Home or Ctrl+Shift+H, Esc or the brand goes
back to the board.

- **HomeTopBar** (`dashboard/bar.rs`, 56 px): mark + "Frankencanvas" (back to the board), "Search projects (Ctrl+K)"
  field centred (opens the search box over itself; an icon button when the bar is too narrow), primary
  **New project**, moon/sun (`prefs::toggle_theme`), bell (disabled, Soon), the local person's avatar.
- **HomeSidebar** (`sidebar.rs`): Recent, All projects, Shared with me (disabled, Soon), Templates, Trash (opens the
  trash window), each with its count; Favourites (favourite projects with their board icon, or a hint); Settings
  and Help and shortcuts at the bottom (disabled, Soon). The open section is `accent_subtle`.
- **Header** (`home.rs`, `menu.rs`): section title, "Status: all ▾" (checkbox per status with counts, Clear
  filters, H-03), "Last opened ▾" (Last opened, Last change, Name, Status), view segmented (grid, list, kanban).
- **H-01** (`start.rs`): "Create your first project", New project and the three featured templates (Mood board,
  Creative brief, Project plan); a tile opens the new project modal with it chosen. Also empty-section states:
  "Nothing opened lately" (→ All projects) and "No matching projects" (→ Clear filters).
- **H-02** grid (`views.rs`, `card.rs`): "New project" dashed tile first, then `ProjectCard`s (thumbnail of the root
  board or the cover, name, status dot, "Edited …"), responsive columns ≥ 240 px; "…" on hover and right-click open
  the project menu. Recent = projects opened lately (from the view state), most recent first.
- **H-03** list: Name, Status, Owner (avatar), Last change, Created; headers sort (caret), "…" on the hovered row.
  The kanban by status (DR1.4.3) stays as the third view, restyled, drag a card to change its status.
- **H-04** project menu: Open in Draft, Open in Design (Soon), Rename, Project details…, Duplicate, Change status ▸,
  Share (Soon), Add to / Remove from favourites, Remove from recents, Move to trash…. The left panel's project rows
  reuse `project_entries` (details, duplicate, status submenu) in the kit's rows.
- **H-05** new project modal (`dialog.rs`): kit modal, Name, Description (optional), Starting point (Empty + the
  featured templates as tiles with a radio, "Other templates…" menu for the rest, a line saying what the chosen one
  gives), "More options" (status, cover). Create applies the template and opens the project (D-01). Details,
  Rename and Move to trash are kit modals too.
- **Templates section**: every template as a tile; a click starts a new project from it.
- **H-06 / D-12 search** (`search/panel.rs`, new `search/results.rs`): a kit popover in a modal; over a board it
  sits under the top bar on a scrim (D-12), on Home it opens exactly over the bar's field (H-06). Field with "Esc",
  copy-link and a funnel that shows the older filters (kind, label, person, date, order); type tabs All, Notes,
  Images, Colours, Tasks; scope menu (Every project, This project, This board, other projects). Results grouped
  (Projects, Boards, Notes, Images, Colours, Tasks, Other items; Recent when empty) with a leading tile (board
  icon, swatch colour, the image itself, or the kind's icon), matches marked, "Kind · path", "Enter" on the picked
  row, footer with the keys and the count. Grouping and tiles are worked out once per search run.
- **D-01** "Start your idea" (`start.rs`): on an empty project root board, painted over the canvas, with Add note
  (the Note tool's path), the featured templates (applied with `template_apply`) and See all templates (library).
  The text is only painted and the button/tiles are small areas, so a double-click elsewhere still adds a note.
  The bottom-right suggestions bar (`templates/suggest.rs`) steps aside on empty project roots.

## MCP parity
- New: **`recent_remove`** (`fc-core/view_state.rs` `RecentRemove`/`forget_recent_project`, live
  `ViewCommand::RecentRemove` answered by `resume::forget_recent_project`, offline edit of `view-state.json` in
  `fc-mcp/tools/project.rs`). Tests: core rule, app rule, MCP offline (added to `ALL_TOOLS`).
- Reused: favourites (`favourite_add`/`favourite_remove`), `project_create`, `project_update`, `project_duplicate`,
  `board_rename`, `board_delete`, `template_apply`, `item_create`. Section, filter, order, view: UI-only view state.
- Inventory rows added in `.kiro/skills/mcp-parity/SKILL.md`.

## Verified
- `cargo build --workspace`; `cargo clippy --workspace --all-targets`: no warnings in my files (only the older
  `image_viewer/mod.rs` one); `cargo test --workspace --no-fail-fast`: all green except the known
  `migrate::tests::the_version_1_sample_project_loads_with_every_item_and_link`. New tests in
  `dashboard/tests.rs` (order menu, template project, favourite toggle, remove from recents, Home covers the
  window), `search/results.rs` (grouping, tiles), `search/panel.rs` (type tabs, scope), `resume.rs`,
  `view_state.rs`, `fc-mcp/tests/project_tools.rs`. One run hit the timing-sensitive
  `media::video::tests::double_speed_takes_frames_twice_as_often` while another agent was compiling; it passes alone
  and in the next full run.
- Ran `frankencanvas /tmp/fc-home` (seeded with fc-mcp offline: 5 projects, images, notes, swatches, recents) and
  screenshotted only the app window (pid matched in `hyprctl clients -j`, workspace checked, window floated and
  resized to 1440×960 only when it was the active window), light and dark: Home grid, list, kanban, templates,
  filtered-empty, H-01, project menu, new project modal, search over Home, search over a board, D-01. States were
  opened through a temporary, uncommitted hook (no input injection). Screenshots: `/tmp/home-agent/*.png`.
- Found and fixed in the run: the view toggle's left segments were drawn under the order menu (see requests).

## Not verified
- Clicking through by hand: hover "…", submenus, the status filter menu, drag in the kanban, Esc paths, Ctrl+K
  typed from Home (the box was opened through `search::open_with`).
- E-05 compact: the top bar's field turns into an icon button when narrow; the sidebar doesn't collapse.
- H-01 never shows in practice: the app keeps at least one project (deleting the last one makes "Untitled"), so I
  forced it for the screenshot.

## Ponytails
- `card.rs`: thumbnail budget (6 images, ~45 MB at 30 visible projects); root board drawn from its cards each frame
  (capped); no collaborator avatars until project members exist (DR10).
- `bar.rs`: app name "Frankencanvas" (pen: "Nombre de la app"); a copy of the top bar's mark painter and of its
  first-person colour; bell disabled.
- `sidebar.rs`: Shared with me, Settings, Help and shortcuts disabled with Soon; the row is a private helper.
- `menu.rs`: Open in Design and Share disabled with Soon; private checkbox painter and menu button.
- `mod.rs`: status colours (grey, grey, accent, green), not the pen's orange.
- `dialog.rs`: no cover upload.
- `search/results.rs`: matches on `accent_subtle`, not the pen's yellow (one accent).

## Requests for the lead
1. **`canvas/overlays.rs::empty_hint`** (cards agent's file): skip the hint on an empty project root, which now
   shows D-01; today both draw at the canvas centre and the old line runs into the template tiles:
   `if app.doc.items.is_empty() && !super::template_preview::is_showing(app) && !crate::dashboard::is_empty_project_root(app) {`.
2. **`widgets/choices.rs::segmented`** (kit): it allocates each segment after the track with `ui.allocate_rect`, so in
   a right-to-left row the cursor moves back over its own left segments and the next widget paints on top. Use
   `ui.interact(rect, id, Sense::click())` for the segments; then the child-ui workaround in `dashboard/home.rs`
   `header` can go.
3. Files outside my list that I touched, all small: `widgets.rs` (removed the two `#[expect(unused_imports)]` that
   became unfulfilled once Home used `choices` and `surfaces`; the cards branch may do the same), `templates/mod.rs`
   (deleted `choices` and `picker`, only the old dialog used them), `templates/suggest.rs` (one line, request 1's
   twin), `icons.rs` (`// home` lines at the end), `fc-core/remote.rs`, `fc-app/remote.rs`, `fc-mcp/tools/project.rs`
   and its tests (the `recent_remove` tool), `resume.rs` (mine), the parity skill's inventory.
4. `widgets::empty_state` ignores its 240 px text width inside `vertical_centered` (H-01's line runs wide), and the
   kit `Input` is 24 tall where H-05 draws 32: kit calls.
5. Share one person-colour helper and the logo painter between `topbar.rs` and `dashboard/bar.rs`.
