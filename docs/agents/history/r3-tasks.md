## R3 · tasks (DR8), round 2

**What changed**

- **Core, `fc-core/src/tasks/`** (new): `TaskRef` (a to-do task `TodoTaskAt` or a ticket `TicketAt`), the task list
  behind My tasks and the calendar (`list.rs`: `entries`, `task_list`, `DateGroup` overdue / today / this week /
  later / no date / earlier, Monday-first weeks), `TaskCommand` (`command.rs`: `Update`, `AssignNew`, `Link`,
  `Unlink`) wrapped by `Command::Task`, and shared tasks (`link.rs`, DR8.6): after a Todo, Kanban or Task command
  the shared side copies text/title, done/last column, dates, reminder and assignees to its partner; a moved side
  (ticket dragged out of or into a kanban, task moved to another list) claims its partner again. A ticket is done
  in the last column of a kanban with two or more columns (ponytail).
- **Data**: `Ticket` gets `due_time`, `reminder`, `task`; `KanbanTicketUpdate` gets `due_time`, `reminder`;
  `Task` gets `ticket`. All optional with serde defaults, so old files load.
- **fc-mcp**: `tools/task.rs` with `task_update`, `task_assign_new`, `task_link`, `task_unlink`, `task_list` (live
  via the new `Request::TaskList`); README rows.
- **App**: `my_tasks.rs` (screen over the canvas like the dashboard: list by date or project, Assigned to me /
  Everyone, Show done, tick done, right-click due dates, click opens the card; sidebar row and Ctrl+Shift+T),
  `calendar.rs` (month and week), `reminders.rs` (in-app notices bottom-right, desktop notification on Linux over
  D-Bus from a worker thread, "assigned to you" notices for an agent's assignments read from the operation log),
  `clock.rs` (local time via `localtime_r`; the to-do chips' "today" now uses it), `task_fields.rs` ("Assign
  someone new…" field, ticket time and reminder rows, the to-do popup's Kanban section).
- **Edits outside my files** (small): `command.rs` (variant and arms, `sync_after` call), `items/mod.rs`,
  `items/sync.rs` (match arms), `kinds/kanban.rs`, `kinds/todo.rs` (fields), `lib.rs`, `remote.rs` (core and app),
  `tools/mod.rs`, `tests/handler.rs`, `app.rs` (two state fields, `covers_canvas`, two `show` calls),
  `main.rs`, `shortcuts.rs`, `projects.rs` (sidebar row), `dashboard/mod.rs` (`chip` made `pub(crate)`),
  `icons.rs` + two SVGs (Calendar, Clock), `canvas/mod.rs` + `rich_card.rs` (`center_on_item` public),
  `cards/mod.rs`, `cards/todo.rs`, `todo/chips.rs`, `todo/details.rs`, `kanban/detail.rs`, `ticket_card.rs`,
  `kanban/open.rs`, `canvas/drag.rs` (boxed `original_kind`: tickets grew past clippy's large-variant limit),
  removed `fc-app/src/people.rs` (replaced by `task_fields::assign_new_field`), both `Cargo.toml`s (`zbus`,
  `async-io`, `libc`, all already built), AGENTS.md layout rows.

**Verified**: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test
--workspace` (962 passed). New tests: 11 core (`tasks/tests.rs`), 4 MCP (`tests/task_tools.rs`), 13 app
(my_tasks, calendar, reminders, clock). Ran the app on `/tmp/fc-r3` filled over MCP: the to-do and kanban cards
with chips, the reminder notice, My tasks list, month and week views (screenshots of the app window only); live
`task_list` and an agent `task_update` against the running app.

**Not verified**: the desktop notification popping up (sent; not looked at), heavy-board timing in a release build
(the list is cached per `doc_revision`; the reminder scan runs once per command and reads no rich text).
