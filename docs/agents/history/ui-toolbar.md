# ui-toolbar: canvas toolbar, flyouts, ghost placement, zoom, minimap, draw bar

Branch `ui/toolbar`. Commits: `ae7572d` (WIP saved by the lead), then this session's commits (fixes and the rest of
the area, this report).

## What changed, per screen

- **D-02 toolbar** (`toolbar.rs`, `tool.rs`): one floating bar at the bottom centre, 32 px tool buttons
  (`widgets::paint_tool_button`), in the kit's groups: Select, Hand | Note, Heading, To-do, Link, Upload, Wall,
  Board, Line, Comment | Design space (disabled, "Soon" tooltip) | More ▾, Draw. The active tool is the accent
  button. Every button has a quick dark tooltip (name, key, hint). Card tool buttons can still be dragged onto the
  board. The pen's second wall ("wall" with a theme), zone frame and video buttons are left out (no such kinds;
  videos come in through Upload). The hint line stays at the bottom left while there is room.
- **`toolbar::BAR` / `BAR_COMPACT` replace `ToolGroup`**: the bar tables are the one place that says which tool has
  a button; every tool not on the bar shown is a tile in More. `ToolInfo` lost its `group` field.
- **D-05 More flyout**: tiles of 4 per row ("More tools", then "More items" from `cards::ADD_ENTRIES` without a
  bar button). The flyout is held to one row of tiles (it was ~600 px wide). The file entry's tile is "File", not
  a second "Upload" next to the bar's Upload; "From project" and "Upload font" shortened.
- **D-05 click to place**: a bar button or a tile for an add entry arms it; the ghost (accent tint, kind icon)
  follows the pointer with the dark "Click to place · Esc to cancel" pill; the next click on the board adds it there
  and goes back to Select. Esc, another tool, **any tool key (even H)**, another board or a second click on the
  button cancels it. More shows the armed entry's icon in the accent while it waits.
- **CanvasZoom + minimap (D-02)**: zoom pill `− 100% +` | fit, minimap toggle, bottom right; the **minimap card now
  sits above the pill**, as wide as it, `radius/xl` + `shadow/md` like the islands (it was top-right). Both come
  from `toolbar::layout`, so they never overlap the toolbar.
- **E-05 compact**: when the whole bar doesn't fit beside the pill, the bar becomes Select, Hand | Note, Upload,
  To-do, Link, Design space | More, Draw (the pen's compact bar); Wall, Board, Line, Heading, Comment and the rest
  move into More. Narrower still, the pill and the map stack above the toolbar on the right.
- **D-08 draw mode** (`canvas/draw_mode.rs`): the board dims, the draw bar replaces the toolbar at the bottom
  (pencil, highlighter, two erasers, select | inks | widths, ink effect | magnet, hide drawings | undo stroke |
  Discard, Save), "Draw mode · Esc to exit" pill at the top. The zoom pill and the minimap step aside. The bar's
  magnet and stroke undo are view/session state; every change still goes through the drawing Commands
  (`drawing_stroke_add`, `drawing_strokes_erase`, `drawing_erase`, `drawing_update`).
- **D-13** (panels hidden): the toolbar, pill and map are placed from the canvas rect, so they follow the wider
  canvas; checked by the layout tests for widths 400–2400.

MCP parity: no new user action. Picking a tool, arming an entry, the flyout and the minimap toggle are view state
(UI-only; the minimap is already in `view_set`); placing runs the entry's existing Command.

## Verified
- `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings in my files; the one left is the
  older `needless_range_loop` in `image_viewer/mod.rs`), `cargo test --workspace` green (35 suites).
- Fixed `toolbar::tests::picking_another_tool_cancels_an_armed_entry`: the logic was right; the test expected an
  empty board, but a new project starts with a welcome board. It now compares counts.
- New tests: a tool key (H) cancels an armed entry; compact bar keeps every action and every tool stays reachable;
  narrow canvas → compact bar without overlap; no tool twice on a bar; "Upload…" tile name.
- Ran the app (`/tmp/fc-toolbar`), window-only screenshots: light D-02 bar + pill + map, the More flyout (light and
  dark), the click-to-place ghost with its pill and the armed More button, draw mode, a 1024 × 720 window with the
  compact bar and its flyout. States that need a click (open flyout, armed entry, draw mode) were set with
  temporary, uncommitted env-gated hooks, because I won't drive the user's real pointer.

## Not verified
- Real pointer interaction in the running app (hover tooltips, clicking a tile then the board, dragging a tool
  button); the logic is covered by the headless tests.
- Draw mode on a board with content (the dim over cards and ink drawn above it) and draw mode in dark.
- D-13 with the panels really hidden (needs the top bar's toggle; covered by the layout tests only).

## Ponytails
- `canvas/create.rs`: the ghost is an accent tint + outline, not the card at half opacity as in the pen; an armed
  kind's ghost is a fixed 240 × 160 card with the kind's icon (`AddEntry` has no size).
- `toolbar.rs`: the pen's themed wall, zone frame and video buttons left out; the design space button is disabled
  ("Soon"); More is a private wide flyout button (move to `widgets.rs`); tile names derived from the context menu's
  labels plus a short override table; arming borrows the Hand tool (a `Tool::Place` in `pointer.rs` would be
  cleaner); import progress takes over the hint line.
- `canvas/draw_mode.rs`: yellow ink kept (not in the pen's bar) as the highlighter's default.

## Incident
- Another agent's screenshot script had the same path as mine (`/tmp/tb-shot.sh`). I edited it with `sed` by
  mistake and ran it once, which focused that agent's app window and captured it; I deleted the capture, removed
  the one line I had added, and moved my script to `/tmp/kit-toolbar-agent/`. No other file of theirs was touched.

## Requests for the lead
1. **`canvas/README.md`** (not mine), "Add a tool", step 1: drop "group" from "(icon, name, key, hint, group)" and
   add "If it gets a toolbar button, add a line to `toolbar::BAR` (and `BAR_COMPACT`); otherwise it is a tile in
   More." Also the minimap row: "The minimap, above the zoom pill bottom-right; click or drag moves the camera".
2. **Merge with `ui/kit`**: the toolbar's private tooltip can become `widgets::TooltipExt::tooltip_with_shortcut`,
   and the draw bar's `on_hover_text` calls the kit tooltip, once both branches are in.
3. **Merge of `icons.rs`**: `CornersOut` is also added by `ui/topbar`; keep one line.
