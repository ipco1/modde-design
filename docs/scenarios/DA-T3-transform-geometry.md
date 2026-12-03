# DA-T3 · Frame and refit a design fragment

**Job.** Wrap two existing, independently placed marks in a frame, then refit the frame after a mark moves.
Use the canvas shortcut and the Design frame action for the people pass; for the agent pass use the same
operations in `design_apply`. The synthetic fixture deliberately uses nonzero and negative coordinates.

**Acceptance.** In at most 5 counted MCP calls (after setup), create one frame for both marks without sending
frame coordinates, move one mark, fit the frame exactly to the new content bounds, and render it. Wrapping must
preserve both world positions and child stacking order. Fitting must change the frame bounds without moving
the marks, and keep both children in that frame. Compare bounds to within 0.01 world units.

**Runner:** `scripts/scenarios/design_transform_geometry.py` through `mcp_session.py`.
**People pass:** with two siblings selected, press Ctrl+Alt+G; select an inner mark, move it toward the other
mark, select the frame, and use **Resize to fit**. Check the marks stay put when the frame changes.

**Agent pass:** 2026-12-02, fresh `0.1.2+6e048174ec-dirty`, 5 counted calls. The wrapper changed from
130 x 46 to 82 x 42 world units. Both world positions, child order and membership matched; the 82 x 42
render was inspected. **People pass:** not run.
