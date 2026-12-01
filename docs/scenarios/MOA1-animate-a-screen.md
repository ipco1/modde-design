# MOA1 · Animate a screen: DA1's sidebar and cards come in

- **Who:** an agent over MCP (`fc-mcp` built from the branch under test, through `scripts/scenarios/mcp_session.py`).
- **Brief:** take DA1's *Customers* screen (built by `scripts/scenarios/customers_screen.py`), turn its root frame
  into a 2 s, 30 fps composition, bring the sidebar in first (opacity 0 → 100 %, x −24 px → 0), then the four
  summary cards 0.1 s apart with a fade and a small rise, ease out. Look at 0, 1 and 2 s with
  `composition_frame_render` before delivering.
- **Why it matters:** the first Motion job of the demo: the agent animates a real screen next to the user, and the
  result is a picture it can check. It is the core and MCP half of Motion; the app's Motion screen is MOP1.

## Targets

| Measure | Target |
|:--|:--|
| Calls for the turn (the DA1 build not counted) | ≤ 8 |
| Hand-computed coordinates | 0: keys relative to each layer's own position, no `x`/`y` key in any argument |
| Timing | sidebar first; the four cards start 0.1 s apart |
| The 2 s frame | equals the static design (pixel for pixel against `design_render` of the frame) |
| Undo | the turn undoes as one step (compositions gone, the screen intact), redo brings it back |
| Looked at | the three PNGs under `target/scenarios/MOA1/` |

## How to run it

```bash
cargo build -p fc-mcp
python3 scripts/scenarios/motion_customers.py
```

The turn the script plays (one `motion_apply`, then the look):

```json
{"board": B, "ops": [
 {"op": "composition_create", "frame": "@screen", "duration_ms": 2000, "fps": 30},
 {"op": "animate", "nodes": ["@sidebar"], "style": ["fade_in", "slide_in"], "side": "left", "distance": 24,
  "duration_ms": 500, "easing": "ease_out"},
 {"op": "animate", "nodes": ["Summary/*"], "style": ["fade_in", "slide_in"], "side": "bottom", "distance": 12,
  "start_ms": 300, "duration_ms": 500, "stagger_ms": 100, "easing": "ease_out"}]}
```

then `composition_frame_render` with `time_ms: [0, 1000, 2000]` (three MCP images in one answer), `design_render` of
the frame for the comparison, `history_checkpoint`. After the turn the script reads the timeline, undoes, checks and
redoes; those calls are not part of the turn.

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|
| 2026-12-01 | `bc1cf15` (branch `feat/motion-core`) | passed | turn 4 calls (`motion_apply`, `composition_frame_render`, `design_render`, `history_checkpoint`); build 7 calls; 0 `x`/`y` sent; layers Sidebar 0–500 ms, cards 300/400/500/600 → 800–1100 ms; 2 s frame 0 pixels differ from `design_render` (1440 × 1024), 0 s frame 143 542 differ; undo leaves 0 compositions and the screen, redo 1 | renders `customers-0ms.png`, `customers-1000ms.png`, `customers-2000ms.png`, `customers-static.png` looked at; extra looks at 250 and 550 ms (`mid-*.png`) show the sidebar sliding and fading and the cards staggered |

## Friction log

- At 1 s the last card ("Open carts", 600–1100 ms) is still rising, so the 1 s frame is not the design yet; the
  frame render says so (`is_static_design: false`). That is the brief's timing, not a bug.
- `"Customers"` names several nodes in DA1 (the screen, the nav item, the crumb, the title), so the composition is
  named by the screen's design key (`"@screen"`). A path naming several nodes picks the one top-level frame among
  them, so `"frame": "Customers"` also works.
- No study was run first: there was no Motion tool to try. The API follows `design_apply`'s shape (the one that took
  Design from ~340 calls to 9), the spec's model (MO1, MO8, MO10, MO11, MO15, MO26) and Figma Motion's presets and
  relative styles.

## Inventory rows it touches (reference only)

`docs/motion-funciones.md` MO1.2, MO1.4, MO1.5, MO8.4, MO8.5 (stagger, sequence), MO9.1 (P0 properties), MO10.1–
MO10.7, MO10.9, MO11.1–MO11.3, MO15.1–MO15.2, MO25, MO26 (`composition_*`, `timeline_read`, `keys_*`,
`layer_timing_update`, `layers_stagger`, `layers_sequence`, `animation_style_apply`, `composition_frame_render`).
