### R2 · organisation (DR7.3, DR7.4, DR7.5, DR7.7, DR6.10)
_2026-11-22 · Unsorted tray, project labels, reactions, favourites, agent R2 organisation_

- **Unsorted tray (DR7.3)**, `fc-core/src/tray.rs`: `Document::tray` holds items with no place on the board and the
  links waiting for them. Items keep their ids in and out, so links come back; a wall goes with its cards, an item
  with its stuck drawings; a card sent without its wall leaves it. Board cards never go to the tray (the project
  tree reads them off the canvas). `TrayCommand::Send` / `Place` (`tray_send`, `tray_place`), read `tray_read`.
  `board_move_items` without `at` (board-card drops, "Move to board ▸") now fills the target's tray instead of a free
  spot; board cards still land on the canvas. `tray::add_clip(doc, clip)` puts copies of a clip in a tray (for R5's
  restore when the place is gone, and DR15's clipper). App: an island at the canvas's bottom-left (above the hint
  line) with "Unsorted N", opening into the list; drag an entry onto the canvas, or click it to place it in the
  middle of the view; item menu "Send to Unsorted tray".
- **Labels (DR7.4)**, `fc-core/src/labels.rs`: `LabelCommand` create (names unique per project, case ignored), update,
  delete (off every item and kanban ticket on every board of the project), assign, unassign, pack add (Priority,
  Status). Reads: `labels::usage` (count per label and per board), `items_with` (by board), `item_labels`
  (stored + ticket + hashtag). App `organise/labels.rs`: item menu "Labels ▸" (find, tick, create on the fly with the
  next palette colour), the label manager window (tag button on the island: rename, recolour with
  `color_picker::pick`, delete, usage with a per-board tooltip, packs, tags without a label), and the filter (eye
  button): the canvas dims items without the label and outlines those with it; the manager lists them per board and
  opens a board with them selected. Pills along a card's bottom-left edge (`organise/badges.rs`).
- **Hashtags (DR6.10)**: with `uses_hashtags` on, `#word` (or `#{two words}`) links the item to the label named
  `word` for the filter and the counts, without storing it; the manager offers to create labels for tags with none.
- **Reactions (DR7.5)**, `fc-core/src/reactions.rs`: `reaction_set` (one emoji per person and item, `null` takes it
  off; person defaults to the local user). App: chips along a card's bottom-right edge (yours in the accent; click
  yours to take it off, hover for names), item menu "React ▸" with quick reactions and A16's emoji picker.
- **Favourites (DR7.7)**, `fc-core/src/favourites.rs`: `Workspace::favourites` (boards and items, at most 200),
  `favourite_add`, `favourite_remove`, `favourite_list`. App: sidebar Favourites section (opens the board, or the
  item's board with it selected and in view), item menu and project tree row menu entries.
- **Live reads**: `remote::Request::Organisation { read }` answered by `organisation::read` in the app and offline.
- Shared files (small, additive): `model.rs` (`Document::tray`), `workspace.rs` (`favourites`), `command.rs`
  (4 variants, `Outcome::labels`, exhaustive arms), `items/mod.rs`, `items/sync.rs` (arms), `board.rs` (moves
  without `at` go to the tray; one test passes `at`), `remote.rs` (core and app), `lib.rs`, fc-mcp `tools/mod.rs`,
  `tests/handler.rs` (`ALL_TOOLS`), `tests/area_tools.rs` (passes `at`); fc-app `app.rs` (field, two calls),
  `main.rs`, `canvas/mod.rs` (`items_near_view`, badges call), `canvas/pointer.rs` (tray drop before the tool drop),
  `canvas/menu.rs` (section), `projects.rs` (sidebar section, row menu entry), `boards/mod.rs` (doc, status, test),
  `canvas/create_select_tests.rs`, `icons.rs` + `assets/icons/{tag,tray}-duotone.svg` (official Phosphor),
  `canvas/cards/kanban/detail.rs` (the "no labels" hint now points at the manager).
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test
  --workspace` (969 passed, 3 ignored). App run (debug) on `/tmp/fc-r2` seeded over offline fc-mcp, on a headless
  Hyprland output, screenshot of the app window only: pills, chips, sidebar Favourites and the island draw. Not
  verified by hand: clicks in the open tray list and the label manager (headless tests cover chip clicks, the tray
  drop, the filter and opening a favourite), a release-build measurement on a heavy board.
