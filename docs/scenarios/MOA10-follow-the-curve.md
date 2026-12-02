# MOA10 · A paper plane follows a curve facing where it goes, at an even speed

- **Who:** an agent over MCP (`fc-mcp` built from the branch under test, through `scripts/scenarios/mcp_session.py`).
- **Brief:** a 960 × 540 night sky (*Sky*, "Letters to the haunted house", an orange moon) with a white paper
  plane (Phosphor `paper-plane-right`, 72 px, drawn pointing right) in its middle, placed by auto layout. The plane
  flies an S from 360 px left of and 160 px below its place to 360 px right of and 160 px above it in 2 s, nose
  first all the way, at an even speed (linear), then holds for 0.4 s. 30 fps. The agent looks at the result before
  saying it is done.
- **Why it matters:** "follow the path, face forward" is the first thing anyone animates with a curved path (After
  Effects' Auto-Orient, Rive's path constraint, a plane or a fish or a car). MOA5 left two gaps: nothing turned
  with the path, and speed followed the bezier's parameter, so a linear easing still sped up and slowed down.

## Study (2026-12-01, before building, `fc-mcp` at `50eda20`)

The job tried with the tools of the day, on a throwaway project (`/tmp/fc-moa10-study`): the S with `keys_set` on
`x` and `y` and `motion_path_set`, linear, five instants rendered.

| Try | Result |
|:--|:--|
| `layer_timing_update` with `"orient_along_path": true` (a guess) | **accepted and silently dropped**: the op took unknown fields |
| `keys_set` rotation with `"value": "auto"` | refused: "`auto` is not a colour" (the value parser's last guess, not a word about rotation) |
| `layer_update` with `"auto_orient": true` | refused: no such operation |
| Rotation keys by hand | possible, but the agent has to compute the bezier's tangent at every key: hand-computed values, and wrong between keys |

What broke:

1. **The plane never turns.** The five renders (`plane-trail.png` of the study) show it pointing right the whole
   way, flying sideways up the S.
2. **The speed isn't even.** Under linear easing the plane moved 118, 82, 84 and 115 px in the four 500 ms
   quarters: about 40 % faster at the ends than in the middle, because the S's handles stretch the bezier's
   parameter near its ends.
3. **A guessed field vanished** (`layer_timing_update` had no `deny_unknown_fields`), the same failure MOA5 fixed
   for keys.

What the better tools do (read before deciding):

- **After Effects:** *Layer ▸ Transform ▸ Auto-Orient ▸ Orient Along Path* (Ctrl+Alt+O) is a switch of the layer,
  not keys: the layer's rotation is the path's tangent, and the Rotation property still adds to it (a roll on top
  of the heading). Spatial interpolation is by arc length: under linear temporal easing a layer covers the same
  distance per frame along a curved path (the dots of the motion path are evenly spaced), and temporal easing
  speeds it up and down along the length.
- **Rive:** a *Follow Path* constraint with *Orient* on; the distance along the path is the animated value, so
  speed is by length too.
- **Figma Motion:** paths are bezier motion paths with points; no orient switch today.

## The model (decided before building)

- **Even speed is the rule, not a switch** (After Effects' way). Where a segment's `x` and `y` keys share their
  instants and their easing and the segment has at least one handle, the two axes are one cubic bezier, and the
  easing's progress is the share of its **length** travelled (`fc_core::motion::spatial`, measured with 64 pieces
  per segment, recomputed at evaluation, nothing saved). A straight segment is already even, so every animation
  without handles is unchanged; axes keyed at other instants or with different easings keep following their own
  tracks (the MOA5 fallback). Past the end (a spring's overshoot) the node goes on along the arrival direction at
  the same speed. *(Judgment: a switch would keep MOA5's old speed, but nobody asks for uneven speed on purpose; the
  MOA5 friction log had already flagged it.)*
- **Orient along path is a layer switch** (`TimeLayer::orient_along_path`, MO14.3): the direction the position
  moves at an instant (degrees clockwise from the right) is added to the node's rotation, on top of its rotation
  keys and its Design rotation. Read from the positions around the instant with a chord that grows until the node
  has moved 0.5 px, so it holds for any keys: before the first key it faces the start direction, after the last the
  end direction, at a pause where it last moved. Draw the node pointing right.
- **One new operation, `layer_update`** (also a tool), for a layer's switches: `orient_along_path` here, `matte`
  and `parent` in MOA11. `deny_unknown_fields` on it and on `layer_timing_update`.
- **One new read, `composition_pose_read`**: each node's centre (from the frame's top-left corner), rotation,
  scale and opacity at instants, after everything that moves it. What the viewer shows at the playhead, as numbers;
  the scenario's checks use it, the turn doesn't need it.
- **Lottie:** placements are baked from the evaluator, so the heading reaches the file; rotations are unwrapped
  frame to frame so a heading that crosses ±180° keeps turning the short way.
- **App:** an Orient switch on the layer row and in the properties panel's Layer section (Pencil frame
  `Motion · MOA10 + MOA11`).

## Targets

| Measure | Target |
|:--|:--|
| Calls for the turn (the sky build not counted) | ≤ 3 |
| Rotation computed by hand | none (no rotation key in the turn) |
| Faces where it goes | rotation within 1° of the path's tangent at every one of the flight's 61 frames (tangent of the bezier the sent keys describe, computed in the script, at the point nearest the plane) |
| Even speed | distance per frame within 5 % of the mean, over the 60 frame steps of the flight |
| The pixels agree | in a 2× render of each of the 12 instants, the resting plane's pixels turned by the read rotation land on the drawn plane: best fit within 3° |
| Read back | `timeline_read` gives `orient_along_path` |
| Looked at | `composition_frame_render` PNGs of twelve instants under `target/scenarios/MOA10/` |

## How to run it

```bash
touch crates/fc-mcp/build.rs
CARGO_TARGET_DIR=/home/longrun/.t3/projects/kiroween1/target nice -n 10 cargo build -j 8 -p fc-mcp
cp /home/longrun/.t3/projects/kiroween1/target/debug/fc-mcp /tmp/fc-mcp-moa10-11
FC_MCP=/tmp/fc-mcp-moa10-11 CARGO_TARGET_DIR=/home/longrun/.t3/projects/kiroween1/target \
  python3 scripts/scenarios/motion_follow_curve.py
```

The turn the script plays:

```json
{"name": "motion_apply", "arguments": {"board": B, "ops": [
  {"op": "composition_create", "frame": "@sky", "duration_ms": 2400, "fps": 30},
  {"op": "keys_set", "nodes": ["@plane"], "property": "x", "keys": [
    {"time_ms": 0, "value": -360, "easing": "linear"}, {"time_ms": 2000, "value": 360}]},
  {"op": "keys_set", "nodes": ["@plane"], "property": "y", "keys": [
    {"time_ms": 0, "value": 160, "easing": "linear"}, {"time_ms": 2000, "value": -160}]},
  {"op": "motion_path_set", "nodes": ["@plane"], "points": [
    {"time_ms": 0, "path_out": [320, -280]}, {"time_ms": 2000, "path_in": [-320, 280]}]},
  {"op": "layer_update", "nodes": ["@plane"], "orient_along_path": true}]}}
{"name": "composition_frame_render", "arguments": {"board": B, "time_ms": [0, 200, ..., 2000, 2400], "scale": 0.5, "save_to": ".../plane.png"}}
{"name": "history_checkpoint", "arguments": {}}
```

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|
| 2026-12-01 | `e3c0dff` (branch `feat/motion-moa10-11`) | passed | turn 3 calls (`motion_apply`, `composition_frame_render`, `history_checkpoint`); setup 4; no rotation key; rotation off the tangent ≤ 0.022° over 61 frames; steps 13.36–13.49 px, mean 13.41, ≤ 0.6 % off the mean; drawn plane within 0.31° of the read rotation at all 12 instants (−41.2° at 0 ms, −5.7° at 1 000 ms, −41.2° again at 2 000 ms); `orient_along_path` read back. MOA1–MOA7 scripts pass on the same binary | renders `target/scenarios/MOA10/plane-{0..2400}ms.png` (480 × 270) and `plane-trail.png` looked at: the plane climbs out of the lower left nose up, levels off through the middle of the S nose almost flat, climbs again into the moon, evenly spaced on the trail, and holds its last heading at 2 400 ms |

## Friction log

- The study's three breaks are the model's reason; all three are fixed.
- The script's first pixel check took the white pixel farthest from the plane's centre as its nose. The
  `paper-plane-right` glyph's two tail corners are about as far from its centre as its tip, so the "nose" jumped
  between them. Fitting the whole resting glyph by rotation works, at 2× (a degree is then visible), with floors on
  the pixel grid: Python's `round` rounds halves to even and dropped every other pixel of the comparison.
- MOA5's ticket now runs its arc by length too; `motion_spring_path.py` still passes (its numbers move: see the
  report).
- App side: headless tests only, no person yet (MOP1). The viewer's chip for an oriented layer ("Orient along
  path · −20°", its heading at the playhead) sits at the composition frame's bottom-left corner, so it stays still
  while the layer flies; the Pencil frame was moved to match *(judgment: next to the layer would follow it around)*.
- Not built: follow a Design vector (MO14.4); roving keys (even speed across several segments of different
  lengths: each segment is even on its own, After Effects needs roving keys for the same); orient for a node whose
  parent turns (the heading is of its own path, in board axes).

## Inventory rows it touches (reference only)

`docs/motion-funciones.md` MO14.2 (speed by length), MO14.3, MO4.6, MO26; `docs/TODO.md` Motion rows for
orient along path.
