## A1 · projects (DR1)

What changed:
- **Projects dashboard (DR1.4)**, `crates/fc-app/src/dashboard/` (`mod.rs`, `views.rs`, `card.rs`, `dialog.rs`):
  Ctrl+Shift+H or the house button in the sidebar header. Grid of project cards (cover, or a thumbnail drawn from the
  root board's cards, at most 200 cards and 6 decoded images per project), a table sortable by name, status, owner
  and last change, a kanban by status where dropping a card changes the status, status filter chips, and a Recent
  row. While it is open it takes the canvas's place (`dashboard::covers_canvas`), so the board, its islands and its
  media cost nothing under it.
- **Project dialogs (DR1.1, DR1.3):** a new project dialog (name, description, status, cover from the images on the
  boards) from the sidebar "+" and the dashboard, one undo step; a project details dialog; a project menu (open,
  details, status, duplicate, delete with confirmation) on dashboard cards, table rows and sidebar project rows.
- **Reopen where you left it (DR1.2):** `fc-core/src/view_state.rs` (last project, last board per project, camera
  per board, recent list, per person, with budgets) saved as `view-state.json` next to `workspace.json` by
  `fc-app/src/resume.rs` on a worker, at most once a second. Startup opens the last board with its camera.
- **Duplicate (DR1.5):** `fc-core/src/project_copy.rs`, `ProjectCommand::Duplicate`: fresh board, colour, font,
  label and synced-group ids, every reference rewritten (including `project-<id>` colours and `fc://board` /
  `fc://item` links in text), no comment cards, no history.
- **Listing:** `fc-core/src/project_dashboard.rs` (`project_list`), also served live by the app
  (`Request::ProjectList`).
- MCP tools: `project_duplicate`, `project_list`, `view_state_read` (`fc-mcp/src/tools/project.rs`, README rows).

Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test --workspace`
(616 passed, 3 ignored). The app ran on a throwaway project filled over fc-mcp (4 projects, 6 images): grid, table
and kanban looked right after two fixes (the canvas islands drew over the dashboard; kanban columns laid their cards
out sideways). Not verified: clicks, drags and shortcuts in the running app (input injection didn't reach the
window), a release build, a heavy board.
