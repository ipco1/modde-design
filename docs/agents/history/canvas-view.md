## 2026-11-22 · Canvas view (DR3.1–DR3.7), agent A3 `canvas-view`
- **Spatial index** (`canvas/index.rs`): a uniform grid of 512-unit world cells over the open board, plus draw order,
  cards per wall, item and link bounds and content bounds. Rebuilt when the new `FrankApp::doc_revision` changes
  (bumped in `take_doc`, so after every command, undo, redo and board switch), never per frame. Items spanning more
  than 64 cells go to a list every query checks. Used by hover hit testing (`hit::hit_at`), item culling and the
  draw order in `items.rs`, `link_at`, the minimap, the scrollbars and smart guides. A test checks the indexed hit
  against the full scan at 2 000 points.
- **Pan and zoom** (`camera.rs`): Space+drag pans (pointer tools are skipped while Space is held and no tool drag
  runs), pinch goes through egui's `zoom_delta` (test with a synthetic `Zoom` event), Shift+2 fits the selection,
  Shift+0 goes to 100 %. **Scrollbars** (`scrollbars.rs`) on the right and bottom edges, shown per axis when the
  content reaches past the view; drag the thumb or click the track.
- **Minimap** (`minimap.rs`), top-right: item boxes from the index (mesh cached per index generation), selection in
  blue, the view outlined; click or drag moves the camera; hidden on a canvas under 640 × 480.
- **Background and dot grid** (`grid.rs`): the board's background colour or a screen-fixed cover image, and the dot
  grid when `grid.is_shown`, doubling the spacing until dots are ≥ 16 pt apart and ≤ 40 000 on screen; mesh cached
  by camera.
- **Snap** (`snap.rs`): with `grid.snaps` (Ctrl/⌘ while dragging inverts it) a moved item's top-left corner and a
  resized size land on the grid; otherwise smart guides snap edges and centres to the items on screen within 6 pt,
  and `overlays.rs` draws them.
- **Background menu** (`view_menu.rs`, one line in `menu.rs`): select all, "Add upload placeholder" (an empty file
  card), Background (Default or a palette colour, via `color_picker::pick`), Show grid, Snap to grid, Show minimap,
  Double-click adds a note. The double-click setting is read in `pointer.rs`.
- **MCP:** `view_set` gains `fit_selection`, `minimap` and `double_click_creates_note` (`fc-core/src/remote.rs`;
  applied by `canvas::apply_view_set`, called from `remote.rs`). Grid, snap and background go through `board_update`,
  select all through `selection_set`, the placeholder through `item_create`. Snapping and guides are UI-only: the
  commands carry exact positions.
- Decisions / `ponytail:`: minimap on by default and top-right; view preferences live for the session only (DR18);
  background image is screen-fixed and cover-fitted; dot colour is the background mixed 16 % toward its text colour.
- Measured (debug build, our crates unoptimised, headless `show` only, no tessellation; machine under load ~10):
  1 380 items zoomed in at 100 %: 0.86–1.09 ms → 0.26–0.33 ms per frame; all on screen at 9 %: 1.71–1.91 ms →
  1.36–1.48 ms (with the minimap and scrollbars added). Not measured: a release build (it would rebuild every
  dependency in release, too much disk with 16 worktrees), media-heavy boards, real trackpad pinch.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test
  --workspace` (all pass; fc-app 111 + 1 ignored, fc-core 163, new fc-mcp `tests/view.rs` 2). Ran the app on
  `/tmp/fc-a3` and drove it over MCP live: dot grid, minimap, scrollbars and selection look right.
