# design-ux: Design mode that feels like Figma (app side of the Design v2 run)

Branch `feat/design-ux`, from `main` `89929b7`, with `feat/design-mcp` merged twice (`b2b95d8` explicit parent,
`f9eb518` design_apply, design_move, variables, Icon). Brief: `docs/agents/design-v2-run.md`, "The app side".

## What changed (all in `crates/fc-app`)

### Layer tree and selection (`design/tree.rs`, `design/pick.rs`, `design/hover.rs`)
- `DesignTree`: each item's parent (group, else stored frame, else wall) and children back to front, rebuilt once per
  board revision (`design::begin_frame`, called by the canvas after the index refresh). Everything below reads it.
- Figma's selection rules: a click picks the top-level layer; a top-level frame is an artboard, so a click inside it
  picks its child and a click on its empty area starts a marquee (an empty frame is picked; its title always picks
  it). Once a nested layer is selected, clicks stay at that depth. Double-click goes one level deeper (on the leaf
  it edits text / path points). Ctrl/⌘+click picks the deepest. Shift toggles. Enter selects the children (or edits
  the selected text / path), Shift+Enter the parents. A marquee from a frame's empty area selects that frame's
  children; from the board, top-level layers.
- Hover outline in the selection blue around what a click would pick (deepest with Ctrl), and around the layer of
  the hovered row in the layers panel.
- Replaced `groups::pick` / `enter_group_at` / `picks` and `DesignState::entered_group`: groups are layers like
  frames now. `lift_into_frames` removed (core keeps frame children after their frame).

### Handles, resize, snapping (`design/handles.rs`, `design/guides.rs`, `canvas/drag.rs`, `canvas/snap.rs`)
- Four corner squares plus four edges grabbable along their length (8 resize handles), rotation in a 20 pt zone
  outside each corner, resize cursors turned with the layer, no rotate knob or connect port in Design. Size label
  "W × H" under the selection.
- Resize: Shift keeps the ratio (an edge scales the other side around its middle), Alt resizes from the centre.
- Smart guides in Design: to siblings on screen and the parent frame (edges and centres), equal spacing (halfway
  between two neighbours, or a gap that matches one between siblings of the row) with the gap values, resized edges
  snap to the same lines, all in the kit's measurement red. While moving, the frame the layer will drop into is
  outlined. Alt measurements go to the layer a click would pick.

### Text (`design/text_tool.rs`)
- Text tool click: an empty auto-width label with its top-left at the pointer, typing at once; drag: a fixed-width
  (auto height) box. A label left empty when typing ends is deleted. Labels grow from their aligned side and top.
- A handle drag on an auto-width label switches it to auto height (left/right edge) or fixed (other handles) and
  keeps the font; typing W or H in the panel does the same.

### Layers panel (`design/layers.rs`)
- Rows come from the tree. Drag a row: upper/lower part = in front of / behind that layer in its parent, middle of
  a frame's or group's row = inside it (`design_move`, so it re-parents across frames and reorders). Selection made
  on the canvas unfolds its ancestors and scrolls to it. Double-click on a frame's title on the canvas renames it in
  the panel.

### Properties panel, variables, icons
- `design/variables.rs`: the Variables window (G-11): collections by kind (colours, numbers, strings), a column per
  mode, colour picker with hex, number and string fields, create and remove (`variables_set`). Opened from the
  panel with nothing selected ("Local variables").
- `inspector/design/tokens.rs`: fill, stroke, text and icon colour rows take a variable: a pill when bound, a list
  of colour variables (bind or switch), "Detach variable" (both `design_apply` updates). Frame section: variable
  mode (inherit, light, dark: `variables_mode_set`).
- `design/icon_picker.rs`: Phosphor search over `fc_core::kinds::icon::search` (cached per query), 8-column grid; a
  click inserts the icon centred in the selected frame / the selection's frame / the frame at the middle of the view
  (`design_apply` insert), or changes the selected icon. Shapes group "Icon", and "Change icon…" on a selected icon.
- Only top-level frames show their name above them, and a frame's corner radius is drawn and editable (Appearance,
  a `design_apply` update).
- The palette and the selected item's mode are cached per board revision (`variables::palette`, `mode_of`), as
  design-mcp's notes ask; the Variables window renames a variable on double-click (`variables_set` `rename`).

### Small edits outside the owned files (said here so the lead can review them)
- `canvas/mod.rs`: `camera` stays private; `drag`, `hit`, `paint`, `snap`, `handles` are `pub(crate)`;
  `CanvasState::drag()`; `design::begin_frame` after `view::refresh_index`; Enter falls through to
  `design::pick::enter` when no pen path is open.
- `canvas/selection_keys.rs`: Shift+Enter selects the parents in a design space instead of "create next".
- `canvas/overlays.rs`: the hover outline hands over to `design::hover`; the Text box drag preview.
- `canvas/cards/frame.rs`: nested frames show no title; the frame's radius is drawn.
- `canvas/items.rs`: a design label's content resize keeps its aligned side (`text_tool::grown_position`).
- `shortcuts.rs`: none left (a Tab sibling binding was tried and removed: egui moves focus with Tab first).

## Verified
- `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test --workspace
  --no-fail-fast` (all green; fc-app 516 tests).
- New tests: `design/ux_tests.rs` (clicks, double-click, Ctrl+click, Enter / Shift+Enter, marquee depth, edge and
  Alt resize, Text tool, text resize, drag into and out of a frame, token bind and detach), `pick.rs`, `tree.rs`,
  `handles.rs`, `guides.rs`, `layers.rs` (drop zones → `design_move`), `icon_picker.rs`, `variables.rs`.
- `design/bench.rs` (ignored): 500 layers (20 phone screens × 24) in a debug build: hover ~1.0 ms per frame (worst
  1.6), dragging a layer ~6.2 ms (worst 7.7), which includes the move command, settle and every per-revision cache.
  No release build (disk rule).

## Not verified
- **No look at the app.** The app window opened on another workspace than the one in use. Moving it onto the
  active workspace tiled it beside the owner's browser, and the capture by its geometry caught the browser
  instead (the layout hadn't settled). That image was deleted at once and nothing more was tried, so the
  owner's screen is left alone. Drive it over live MCP with `/tmp/mcp.py`-style calls (`board_open`, `variables_set`,
  `design_apply`, `selection_set`) and look while on the app's workspace.
- Visual details untested by eye: the Variables window layout, the token list popover, the icon grid, the drop
  indicators in the layers panel, the size label and the guides' colour on dark boards.

## Not done
- Number tokens in the panel (radius, gap, padding, stroke width): the core binds them, the panel shows plain
  numbers only.
- Variables window: no add or rename of modes, no groups inside collections, no search over values.
- Figma's Tab / Shift+Tab sibling walk (egui takes Tab for focus before the canvas sees it).
- Multi-selection resize is still the uniform scale box (Figma resizes a selection freely), and no rotate for
  several layers.
- The hover of a frame's title on the canvas, frame-title rename on the canvas itself (it renames in the panel).
