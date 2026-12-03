# T2 follow-up · Reorder and reflow free card selections

**Job:** Reorder a row, column and small grid of product cards, then make room for a duplicate and a wider or taller card, and close the gap after deletion. Keep a locked card and a nonmatching card out of the changes.

**Agent targets:** At most 39 calls including setup and render (including three calls to isolate and verify the smart undo). For a row, column and two-column grid at 16 world units, assert visual order and track gaps after reorder, duplicate after source, resize, and delete. One undo restores a smart edit in one step. The ordinary resize path leaves the next card at its old position; a locked participant rejects the whole smart edit; none of the operations creates auto layout or admits an auto-layout child. Save and inspect a final render.

**People targets:** Select the cards in Design. Drag an item by its blue canvas handle; the blue insertion line must agree with the inspector list when dropping in the equivalent slot. Drop outside the run, then drag from the body instead of the handle: neither gesture should invoke smart reflow. Click a row in Smart selection without changing the canvas selection; duplicate, resize, and delete that card using the section. Confirm the gaps at 100% in both themes and undo once per edit.

**Script:** `scripts/scenarios/design_smart_reflow.py`, using the Windows binary and `mcp_session.py`.

**Status:** Agent pass on 2026-12-03 with the remote-built Windows MCP (`0.1.2+9597f02501-dirty`): 39 calls,
16-unit track gaps and exact order after all four operations on each layout; locked selection and auto layout
refused, controls unchanged, ordinary resize left its neighbour in place, one undo restored the grid delete.
Reviewed the 496 × 392 render. The unchanged T2 scenario also passed in 19 calls. No person has run the UI.
