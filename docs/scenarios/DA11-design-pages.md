# DA11 · Separate screens from reusable components

Split a design space into a Screens page and a Components page without moving the existing screen or leaving a page card on the canvas. Put Components first, then reopen the project and confirm the screen and component are still on separate canvases.

- At most 12 MCP calls, including project/space setup, two design batches, page mutations, a second session and a render.
- Zero manually entered positions; exactly two pages, distinct stable board IDs, and no page cards in the design tree.
- Page names and order survive reopening; each page reads back exactly its own root layer.
- Render the existing screen after reopening; the user checklist is still open: add, rename, reorder and switch pages; locate local components in Assets; try Design Pencil and Comment.

Run `python scripts/scenarios/design_pages.py` with the freshly built `fc-mcp` selected through `FC_MCP`. Set `FC_SCENARIO_OUTPUT` to keep the screen PNG. The script creates an isolated temporary project and removes it when finished.
