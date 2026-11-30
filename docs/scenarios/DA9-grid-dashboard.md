# DA9 · A dashboard on a grid

- **Who:** an agent over MCP, `fc-mcp` built from the branch under test.
- **Brief:** a *Sales overview* dashboard for DA1's store, 1440 wide, on a 12-column layout guide (gutter 20,
  margin 32): four KPI cards (3 columns each), revenue by month (8), top products (4), recent orders (12). Then the
  same screen at 1024 wide (a laptop), without touching the cards.
- **Why it matters:** dashboards are the commonest admin screen, and the first thing that breaks when a design is
  placed by hand and the width changes. Figma has grid auto layout (2025) and layout grids; Pencil has neither.

## Targets

| Measure | Target |
|:--|:--|
| Calls | ≤ 6 (build, check, render; resize, check, render) |
| Hand-computed coordinates | 0 |
| Guides | a 12-column layout guide on the root, every card's left and right edge on a guide column at both widths |
| `design_check` | 0 problems at 1440 and at 1024 |
| Looked at | both renders |

## API shape (after Figma's grid auto layout, CSS grid and Figma's layout grids)

- Grid flow on a frame: `layout: "grid"` or just `columns` (`12`, or tracks `[240, "1fr", "2fr", "hug"]`),
  `rows` (rows past those hug), `gap` between columns, `row_gap` between rows, padding as usual.
- A child's cell: `column_span`, `row_span`, `grid_column`/`grid_row` (from 0; children naming both are placed
  first, as in CSS), `cell_align_x`/`cell_align_y`, and `width`/`height` `"fill"` to take the cell area. A row hugs
  its tallest card, then every card that fills the row's height is stretched to it (CSS auto rows).
- Layout guides on a frame: `guides: [{"kind": "columns" | "rows" | "grid", "count", "gutter", "margin",
  "alignment": "stretch" | "start" | "center" | "end", "size", "color", "is_visible"}]`. Shown in the app, listed
  by `design_read` (`fields: ["layout"]`), never exported.
- Constraints inside auto layout: an `absolute` child keeps `constraints` (`{"horizontal": "end"}`) and follows
  them when its auto layout frame is resized.

Code: `crates/fc-core/src/auto_layout/grid.rs` (the pure grid function and its tests), `layout_guides.rs`,
`design_tree/layout_props.rs` (the props and their tests), `auto_layout/reflow.rs` (hug pass for grid rows,
constraints of absolute children).

## How to run it

```bash
cargo build -p fc-mcp
python3 scripts/scenarios/design_grid_dashboard.py
```

The project, design space and DA1's tokens are set up in a first session (not counted). Renders:
`target/scenarios/DA9/dashboard-1440.png`, `dashboard-1024.png`; numbers in `result.json`. The script measures
every card against the guide's columns itself (two `design_read`s, not counted).

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|
| 2026-11-30 | `53f97ac` | passed | 6 calls, 0 coordinates, 0 problems at both widths, 0 cards off the guides | renders looked at |
| 2026-11-30 | `ba1fff3` | passed | 6 calls, 0 coordinates, 0 problems at both widths, 0 cards off the guides | clean build of the branch's last commit; the app drew the guides (one look) |

## Friction log

- A card with `height: "fill"` in a grid row first kept the size it was created with (100): the frame was fixed
  on the axis it fills, so it never hugged its content and its row couldn't measure it. Reflow's hug pass now lets
  a card that fills a grid row's height hug its content first.
- `design_render` doesn't draw the layout guides, so the check is numeric; a `show_guides` render option would let
  an agent see them.
