# T5 · Reuse design layers

**Job:** Reuse a badge on two screens without rebuilding its layer tree, replace an existing placeholder without
breaking its identity, and transfer its appearance independently of its content.

**Acceptance:** At most 16 calls including setup and assertions. One paste call inserts into two frames, with two
different root IDs and each nested child attached to its own root. A locked second target rejects the entire paste.
Replacement keeps the target ID, position and parent. A property paste keeps the destination text and transfers
paint, typography and effects. The rendered payload is a PNG of the selected layers, not a screenshot of the board.

**Run:** `python scripts/scenarios/design_clipboard.py` with the freshly built `FC_MCP` selected. The script uses a
temporary project and checks the binary through `mcp_session.py`.

**People check:** In Design, copy a nested badge, paste into two selected frames, right-click to Paste here and
Paste to replace, then use Copy/paste as to transfer properties and paste the PNG into a local image editor.

**Result:** Passed in 15 calls on `0.1.2+6e048174ec-dirty` with the freshness guard enabled: four unique new IDs,
two correct destination frames, one atomic refusal, one replacement retaining its ID, one transferred color token
and one effect, preserved text and transferred typography, and a 184 × 64 PNG checked visually.
No person has tried the UI or the OS clipboard flow.

The integrated Windows build repeated the same result in 15 calls on `0.1.2+a2faae8a5a-dirty`; the
184 × 64 badge was inspected again and the app opened a responsive window. Core checks also verify that
Sections receive layers, Slices cannot receive them, and replacing a Draft-linked artboard with a Section is refused.
