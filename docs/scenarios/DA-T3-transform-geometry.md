# DA-T3 · Frame and refit a design fragment

**Job.** Wrap two existing, independently placed marks in a frame, then refit the frame after a mark moves.
Use the canvas shortcut and the Design frame action for the people pass; for the agent pass use the same
operations in `design_apply`. The synthetic fixture deliberately uses nonzero and negative coordinates.

**Acceptance.** In at most 5 counted MCP calls (after setup), create one frame for both marks without sending
frame coordinates, move one mark, fit the frame exactly to the new content bounds, and render it. Wrapping must
preserve both world positions and child stacking order. Fitting must change the frame bounds without moving
the marks, and keep both children in that frame. Compare bounds to within 0.01 world units.

**Ungroup extension.** In two additional calls, remove the wrapper and read the page. Both marks must
be page roots at the same world positions and retain their relative order. In a separate fixture,
refuse a locked member or a linked frame without changing the model.

**Runner:** `scripts/scenarios/design_transform_geometry.py` through `mcp_session.py`.
**People pass:** with two siblings selected, press Ctrl+Alt+G; select an inner mark, move it toward the other
mark, select the frame, and use **Resize to fit**. Then choose **Ungroup frame** (Ctrl+Shift+G) and
check the two selected marks are unchanged. The Pencil menu specimen is `WUawj`.

**Agent pass:** 2026-12-02, fresh `0.1.2+6e048174ec-dirty`, 5 counted calls. The wrapper changed from
130 x 46 to 82 x 42 world units. Both world positions, child order and membership matched; the 82 x 42
render was inspected. **People pass:** not run.

2026-12-03: fresh Windows MCP `0.1.2+a338be5577-dirty` repeated the original five calls and both ungroup
calls. Both roots kept their bounds and stack; the 82 × 42 render was reviewed. The Windows app opened a
responsive window. UI built, not tried by a person.
