# DA11 · Separate screens from reusable components

Split a design space into a Screens page and a Components page without moving the existing screen or leaving a page card on the canvas. Put Components first, then reopen the project and confirm the screen and component are still on separate canvases.

- At most 12 MCP calls, including project/space setup, two design batches, page mutations, a second session and a render.
- Zero manually entered positions; exactly two pages, distinct stable board IDs, and no page cards in the design tree.
- Page names and order survive reopening; each page reads back exactly its own root layer.
- In the same 12 calls, add one visual separator above Components before reordering and verify it stays
  with that page after reopening. The Screens page must not gain a separator.
- Render the existing screen after reopening; the user checklist is still open: add, rename, reorder and switch pages;
  add and remove a separator from the page menu (Pencil `W2pbB`/`JZfVQ`); locate local components in Assets; try Design
  Pencil and Comment.

After those checks, use the Components page to verify section, slice and Scale geometry in at most five additional
calls. Scale a 30 × 40 child artboard to 60 × 80 about its top-left corner, leaving it inside its section in the
layer tree and preserving its position. The section export must include the complete child, even beyond the
section's outline, and a slice over that artboard must render a 20 × 15 PNG. The app checklist also covers K,
the pivot grid and numeric factor, a free-placement section and a slice export.

Run `python scripts/scenarios/design_pages.py` with the freshly built `fc-mcp` selected through `FC_MCP`. Set `FC_SCENARIO_OUTPUT` to keep the screen PNG. The script creates an isolated temporary project and removes it when finished.

**Status:** Agent pass with the remotely built Windows MCP. Eleven calls with zero hand-entered coordinates kept
both pages and their artwork separate after reopening, and the 320 × 180 screen PNG was reviewed. Five more calls
verified the anchored Scale edit, the unclipped section export and the 20 × 15 slice. The people pass has not run.

2026-12-03: fresh Windows MCP `0.1.2+a338be5577-dirty` passed in 12 page calls and five geometry calls.
The two pages reopened in order with exactly one separator and no coordinates supplied. The screen PNG
was reviewed. UI built, not tried by a person.
