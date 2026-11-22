## 2026-11-22 · Table card (DR5.14), agent A13 table
- fc-core `kinds/table/` (split from `kinds/table.rs`): typed columns with alignment and currency, cells stored in
  one canonical form per type (`cell.rs`: parse what a user types in their region, format values for a region,
  validity, link targets), merged blocks, cell styles (alignment, fill), sort by type, filters, a page per row
  with the title kept equal to the first cell both ways (`page_title_changed`, called from `command.rs`), CSV
  import and export (`csv.rs`, 2 MB / 10 000 rows / 200 columns). New `formula.rs`: `=` formulas with A1
  references and ranges, SUM, IF, MIN, MAX, COUNT, AVERAGE and a few more, error codes, cycle guard.
- MCP: `table_cells_style`, `table_merge`, `table_split`, `table_sort`, `table_filter_set`,
  `table_row_page_create`, `table_row_page_attach`, `table_csv_import`, `table_csv_export` (read only).
- fc-app `cards/table.rs` + `cards/table/`: `layout.rs` (fixed row height, so culling and hits are arithmetic),
  `display.rs` (what each cell shows per type, the editor's starting text, the system region), `cache.rs` (formula
  values, shown rows and cell texts worked out once per change, keyed on a content hash, budget 200 000 cells,
  10 s eviction), `look.rs` (title, letters, row numbers, grid, rich text cells through the shared layout cache,
  numbers, checkboxes, stars, chips, links, page cells, red corner on invalid values, red error codes), `open.rs`
  (the open table: select, Shift+click and drag ranges, type to replace, Enter/Tab/Shift+Tab/arrows, Delete,
  checkbox and rating clicks, Ctrl+click links, drag headers and row numbers to reorder, drag header edges to
  resize, "+ Row" and "+"), `cell_editor.rs` (rich text editor for text cells, plain field for the rest, title
  and column name composers, choices under status/tags/person cells), `menu.rs` (cell, row, column and table
  menus: merge, split, align, colour, clear, insert, move, page, sort, filter, type, delete), `inspector.rs`
  (title, region, columns with type, currency and coloured choices, filters, CSV on a worker). "New table" in the
  add menu.
- Shared files, additive: `cards/mod.rs` (`PartEdit::doc`, `DoubleClick::OpenItem`, re-export of
  `drop_page_on_table_row`), `editor.rs` (fills `PartEdit::doc`), `pointer.rs` (the `OpenItem` arm), `drag.rs`
  (a page card dropped on a table row attaches to it), `icons.rs` (Table, Star, ArrowSquareOut), `arrange/convert.rs`
  (its test builds a `Table` with the new fields).
- Decisions (`// ponytail:`): new tables start with Name / Notes / Status (To do, Doing, Done) and three rows;
  stars are amber; the user's region comes from `LC_ALL` / `LC_NUMERIC` / `LANG`, else en-US; a fixed list of 8
  regions; inspector choice colours show the palette without project colours (`Card::inspector` gets no
  workspace); a rotated table paints every row and opens unrotated; CSV dialogs block like the other pickers.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test
  --workspace` (all green: fc-app 270 + 2 ignored, 28 of them table tests with 7 headless canvas tests; fc-core
  384; fc-mcp table tools 4). App run on `/tmp/fc-a13` (debug build): every column type, a rich text cell, a cell
  colour, a merged block, an invalid value and a `#DIV/0!` render as expected; a 5 000-row table with a formula
  per row imports in 0.14 s over MCP, paints only the rows on screen and the app idles at 0 % CPU. Not clicked
  through by hand: the open table's menus, drags and inspector (covered by headless tests where they emit
  commands). Not measured in a release build.
