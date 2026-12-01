# MOA3 · Edit someone else's animation by name: slower cards, ease-in-out, a hold at the end

- **Who:** an agent over MCP (`fc-mcp` built from the branch under test, through `scripts/scenarios/mcp_session.py`).
- **Brief:** a project holds MOA1's result: DA1's *Customers* screen with its 2 s entrance (the sidebar, then the four
  summary cards 0.1 s apart, 500 ms each, ease out). Someone else made it. The agent knows only names: the
  composition is *Customers*, the cards are the *Summary* strip. It reads the timeline, makes the cards 1.5× slower,
  changes their easing to ease-in-out, and adds a 0.5 s hold at the end of the composition. It looks at the result
  and reads the timeline again before delivering.
- **Why it matters:** the second half of working with an agent: it edits an animation it didn't make, by what the
  timeline says, without ids or hand-computed times (spec MO10.5 scale keys in time, MO11.2 presets, MO1.4
  composition settings, MO26).

## Targets

Decided before building (2026-12-01):

| Measure | Target |
|:--|:--|
| Calls for the turn (DA1's build and MOA1's animation not counted) | ≤ 5, with `timeline_read` before and after |
| Ids sent in the turn | 0: the composition and the nodes by name or path only |
| Hand-computed times | 0: no key time and no duration computed by the agent; "1.5×" and "0.5 s more" are what it sends |
| Cards | every card's animation lasts 750 ms (1.5 × 500); the stagger grows with it (100 → 150 ms, the whole strip is 1.5× slower, as After Effects' Alt+drag of a key selection) |
| Easing | every card segment reads `ease_in_out` after the turn |
| The sidebar | its keys are the same before and after |
| The composition | 2000 → 2500 ms; the last key (1500 ms) holds to the end |
| The last frame | the 2500 ms frame equals the static design (0 pixels off `design_render`) |
| Undo | the turn undoes as one step (500 ms cards, 2000 ms again), redo brings it back |
| Looked at | the PNGs under `target/scenarios/MOA3/` |

## How to run it

```bash
nice -n 19 cargo build -p fc-mcp -j 4
python3 scripts/scenarios/motion_edit_by_name.py
```

The turn the script plays:

```json
{"name": "timeline_read", "arguments": {"board": B, "composition": "Customers", "nodes": ["Summary/*"]}}
{"name": "motion_apply", "arguments": {"board": B, "ops": [
  {"op": "keys_scale", "composition": "Customers", "nodes": ["Summary/*"], "factor": 1.5},
  {"op": "keys_interpolation_set", "nodes": ["Summary/*"], "easing": "ease_in_out"},
  {"op": "composition_update", "extend_ms": 500}]}}
{"name": "composition_frame_render", "arguments": {"board": B, "composition": "Customers", "time_ms": [0, 750, 1500, 2500]}}
{"name": "timeline_read", "arguments": {"board": B, "composition": "Customers"}}
{"name": "history_checkpoint", "arguments": {}}
```

After the turn the script undoes, checks and redoes; those calls are not part of the turn.

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|
| 2026-12-01 | `84f536c` (branch `feat/motion-34`) | passed | same numbers as below; the app now has Alt+drag for `keys_scale` (headless test) | re-run after the app gesture |
| 2026-12-01 | `78647a5` (branch `feat/motion-34`; first pass on `66effe1`) | passed | turn 5 calls (`timeline_read`, `motion_apply`, `composition_frame_render`, `timeline_read`, `history_checkpoint`); setup 9 calls; 0 ids and 0 times sent (`factor: 1.5`, `extend_ms: 500`); cards 300–800 … 600–1100 → 300–1050, 450–1200, 600–1350, 750–1500 (750 ms each); every card segment `ease_in_out`; sidebar keys identical; 2000 → 2500 ms; the 2500 ms frame 0 pixels off `design_render` (1440 × 1024); undo gives 500 ms cards and 2000 ms, redo 2500 ms | renders `customers-0ms.png`, `-750ms`, `-1500ms`, `-2500ms`, `customers-static.png` looked at: at 750 ms the sidebar is in, the first card is done, the second is fading and rising, the third barely shows, the fourth is still hidden |

## Friction log

- The core had no way to stretch keys in time (MO10.5.1) and no relative duration change: `keys_scale` (`factor` or
  a new span `duration_ms`; anchor `first_key` by default, `each_layer`, or a time) and `composition_update`'s
  `extend_ms` were added for this scenario. Without them the agent had to read every key and send a
  `keys_move` per key with times it computed.
- "1.5× slower" has two readings: the whole strip stretched as one (the stagger widens to 150 ms, After Effects'
  Alt+drag of a key selection) or each card stretched from its own start (the stagger stays 100 ms). The default is
  the first; `anchor: "each_layer"` is the second.
- "A 0.5 s hold at the end" is read as 0.5 s more composition. The cards end at 1500 ms, so the composition already
  held 500 ms before the edit; `extend_ms` adds to the length, not to the gap after the last key.
- The app had no gesture for `keys_scale` (Alt+drag of a selection's end key, MO10.5.1). Added after the first
  pass: in the timeline, Alt+drag the first or last selected key and the selection stretches around the other end
  (`motion/timeline/rows.rs`, `edit::scale_keys`; one `keys_scale` per key, one undo step). Headless test only.

## Inventory rows it touches (reference only)

`docs/motion-funciones.md` MO1.4 (duration), MO10.5.1 (scale keys in time), MO11.2 (presets), MO26
(`timeline_read`, `keys_scale`, `keys_interpolation_set`, `composition_update`, `composition_frame_render`).
