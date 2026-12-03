# T4 · Update repeated copy and inspect a design at pixel scale

- **Who:** an agent over MCP, then a person in Design.
- **Brief:** Rename the repeated status “Preview” to “Review” on the release screen without changing locked copy or a differently cased label. Inspect alignment at high zoom.

## Targets

| Measure | Target |
|:--|:--|
| MCP edit | One `design_apply` call, no hand-entered coordinates or item IDs |
| Result | Three occurrences changed across two layers; locked and differently cased labels unchanged |
| Undo | One undo restores every label |
| Visual result | One render returned and reviewed |
| Pixel preview | At 600%, a 4 × 4 world-unit rectangle occupies exactly 4 × 4 preview pixels, including at a negative world origin |
| Smart snapping | On: snap a 72-unit moving edge and a 67-unit resizing edge to the sibling at 70. Off: leave both unchanged, but still snap to a ruler at 80 and a visible layout track at 180 |
| Keyboard access | F6 focuses the active Design toolbar group; Shift+F6 draws a marquee; repeat 3 right arrows and press Enter to select exactly two matching layers without the pointer |
| Native accessibility | On Windows UI Automation find the Design artboard and child layers by accessible name, find at least one layer disclosure button, and invoke one layer without the pointer; `app_status` must report that exact selection |
| Person | Within five minutes: replace one match, undo, replace all, toggle the pixel grid at 600%, and disable hover highlighting |

## How to run it

Build a fresh `fc-mcp`, then run `python scripts\scenarios\design_view_preferences.py` with `FC_MCP` pointing to the fresh binary. The script uses an isolated project and runs through `mcp_session.py`.

In the app, open a Design board with repeated text. Open Find, expand Replace, match the exact case, and check both the current-match and all-matches actions. Zoom to 600%, toggle the pixel grid with Ctrl+' twice, and compare the canvas before and after each toggle. Turn off hover highlighting in Settings → Canvas and check both the canvas and the Layers panel.

On Windows, run `scripts\scenarios\design_layers_accessibility.ps1` with fresh `FC_APP` and `FC_MCP` and
an isolated Design workspace containing a named artboard and a named child frame. The DA-T7 fixture can be
used with `-Board 2 -Artwork Cover -Layer "Cover group"` and `-Workspace` set to its printed project path.
The accessibility scenario verifies native UI Automation and uses `mcp_session.py` for the live selection read.
Pencil keyboard focus samples: `yHC0K` and `Z16LGt`.

## Status history

- 2026-12-02 — Passed with a fresh `fc-mcp` (`0.1.2+6e048174ec-dirty`). One edit call without hand-entered coordinates or item IDs changed three occurrences in two layers. The locked and differently cased labels stayed unchanged. One undo restored all labels without undoing setup. Reviewed the 320 × 180 PNG.
- 2026-12-02 — Repeated after integration with the remote Windows `fc-mcp` (`0.1.2+2ceef34035-dirty`): 10 total calls, the same three replacements and one undo, and a reviewed 320 × 180 PNG. Headless checks met the snapping, pixel-preview and keyboard marquee targets. Workspace Clippy and tests passed remotely; the tests needed one retry for the known agent-deletion flake. The downloaded app opened a responsive window.
- 2026-12-03 — Windows UI Automation exposed both named frame rows and the artboard disclosure button. Native
  activation selected only the child frame, confirmed by `app_status` using fresh Windows MCP (`0.1.2+a338be5577-dirty`).
  This verifies the Layers selection action, not an end-to-end screen-reader pass.
- No human run yet.

## Inventory rows (reference only)

A6.1, A8.2, A11.3.
