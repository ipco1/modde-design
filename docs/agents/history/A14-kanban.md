## 2026-11-22 · Kanban and ticket cards (DR5.15), agent A14 kanban
- fc-core `kinds/kanban.rs`: `ItemKind::Ticket` (a ticket on its own, DR5.15.3), `KanbanCommand::TicketDetach`
  (a ticket out of its kanban onto the board as a card, data kept) and `TicketAttach` (a ticket card into a
  column; refused for a locked card), `TicketUpdate` edits a ticket in a kanban or a ticket card. Ticket cards are
  checked for unknown labels and people on create (`command.rs`), get the 240×96 default size, resize width-only
  (as kanbans now do, `place.rs`), copy as title + description text (`items/clip.rs`), and their description is
  rich text for `rich_text_read` / `rich_text_check_toggle` (`richtext/command.rs`).
- fc-app `cards/kanban.rs` + `cards/kanban/`: `layout.rs` (one layout shared by paint, hits, drags and drops,
  no text measuring), `look.rs` (ticket, column, label and date colours readable on any fill, DR5.15.4),
  `open.rs` (the open kanban: drag tickets between columns or out onto the board, drag column headers, click a
  ticket for its detail, "+ Add ticket" and "+ Column" composers, double-click to rename, column and ticket menus
  with colour and delete-with-a-target), `detail.rs` (the ticket panel: title, column, due date, assignees,
  labels, colour, rich-text description with `RichEditor`, move to the board, delete), `ticket_card.rs` (the
  card: one-line title, description through the rich text layout cache, chips). "New kanban" and "New ticket" in
  the add menu. A ticket card dropped on a kanban goes into the column under the pointer (`drag.rs` calls
  `cards::drop_ticket_cards`).
- MCP: `kanban_ticket_detach`, `kanban_ticket_attach`; `item_create` takes `{"Ticket": {...}}`.
- Decisions (`// ponytail:`): new kanbans start with To do / Doing / Done; one title line per ticket (in the
  kanban and on a ticket card, so `Card::rich_text` knows where the description sits without measuring); the
  kanban borrows the columns icon until `icons.rs` ships Phosphor's kanban icon; a rotated kanban opens unrotated;
  labels come from the project list, which nothing can fill yet (DR7.4.4); My tasks (DR8.4) is not built.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test
  --workspace` (all green: fc-app 209 + 2 ignored, 6 of them new headless kanban tests; fc-core 284; fc-mcp kind tools 12). App
  run on `/tmp/fc-a14` (kanban with coloured columns and tickets, a ticket card with a checklist): renders as
  expected. Not verified by hand in the app: the open kanban's drags, menus and detail panel (covered by the
  headless tests, not clicked through).
