# MOA5 · Spring and a curved path: a card that bounces in along a curve

- **Who:** an agent over MCP (`fc-mcp` built from the branch under test, through `scripts/scenarios/mcp_session.py`).
- **Brief:** a dark 800 × 500 *Stage* frame with a *Ticket* card ("Haunted House Tour, Tickets on sale Friday 31")
  in its middle, placed by auto layout. The card comes in from 320 px left of and 220 px below its place: it rises,
  swings right along an arc, overshoots its place with a spring, swings back and has settled at 900 ms; it fades
  in over the first 250 ms. 1.5 s at 30 fps. The agent looks at the result before saying it is done.
- **Why it matters:** a spring and a curved path are the two things every motion designer reaches for after
  fades and slides (Figma Motion's springs, After Effects' spatial bezier, Rive's elastic). Without them Motion
  reads as a slideshow tool.

## Study (2026-12-01, before building, `fc-mcp` at `3e668ed`)

The job tried with the tools of the day, on a throwaway project (`/tmp/fc-moa5-study`):

| Try | Result |
|:--|:--|
| `"easing": "spring"` on the x key | refused: `data did not match any variant of untagged enum Easing` (says nothing about what an easing may be) |
| `"easing": {"spring": {"bounce": 0.4}}` | the same refusal |
| `"path_out": 0` on a key (a guess at a path handle) | **accepted and silently dropped**: `KeyInput` took unknown fields |
| x `ease_out` and y `ease_out_back` (two easings fake a curve) | works: the card comes in on a bent line and overshoots upwards once |

What broke:

1. **No spring.** `ease_out_back` is one overshoot of a fixed size; there is no bounce and no way to say how much.
2. **The curve is a side effect of timing.** Different easings on `x` and `y` bend the path, so changing the
   easing changes the path's shape: the opposite of MO14.2's rule (shape and timing are edited apart). The path
   can't be shaped on purpose, and the viewer has no handles to drag.
3. **Errors that don't teach.** The untagged `Easing` error names no option, and a mistyped key field vanished.

What the better tools do (read before deciding):

- **Figma Motion** ([easing help](https://help.figma.com/hc/en-us/articles/41414048690839-Adjust-an-animation-s-easing)):
  a segment's easing is a bezier or a spring. Springs come as presets (Gentle, Quick, Bouncy, Slow) or custom, and a
  custom spring is either **time-based** (bounce and duration: you know exactly how long it takes) or physics-based
  (stiffness, damping, mass: the length comes from the physics and may end before or after the next key).
- **Rive** ([interpolation](https://rive.app/docs/editor/animate-mode/interpolation-easing)): interpolation is set on
  the key where a change starts; *Elastic* overshoots and oscillates, with amplitude and period.
- **After Effects:** position has temporal easing (the speed graph) and **spatial** bezier tangents on each key
  (the path's shape), edited apart; with *Separate Dimensions* x and y become two tracks and the spatial tangents
  are lost, which is why a curve then only comes from mismatched easings (try 4 above).

## The model (decided before building)

- **Spring = a segment easing, time-based.** It sits on the out side of the segment's first key, like a hold
  (`Interpolation::Spring { bounce }`), and wins over a curve on either side. The time to the next key is its
  length (Figma's time-based spring), `bounce` (0–0.9) its shape: damping ratio `1 − bounce`, natural frequency
  picked so the swing has shrunk to 1 % at the next key, scaled to land exactly on the next key's value. So keys
  keep their meaning (the value *is* the next key's at its instant), the segment can be stretched with
  `keys_scale` and the spring follows. Agents write `"spring"` (bounce 0.3, one small overshoot),
  `"spring_bouncy"` (0.5, about two bounces) or `{"spring": {"bounce": 0.4}}`; reads give the preset name back
  when it matches. Physics springs are not taken: their length comes from the physics, which keys that fix the
  length can't keep (Figma itself warns they may end before or after the key); their damping ratio is what
  `bounce` holds. *(Judgment; the owner can ask for a physics form that converts to bounce.)*
- **Motion path = spatial handles on the x and y keys.** `x` and `y` stay separate tracks (nothing else moves).
  A position key may carry its axis's share of a spatial handle (`path_out`, `path_in`, pixels from the key's
  value). Between two keys a track follows the cubic bezier through those handles, parametrised by the easing's
  progress, so with `x` and `y` keys at the same instants the two tracks draw the 2D bezier, the shape lives in
  the handles and the speed along it in the easing (MO14.2's rule). A missing handle is the straight line (a third
  of the way), so every existing animation is unchanged. Past the end (a spring's overshoot) the path goes on along
  its arrival tangent: the card swings past its place the way it arrived. Chosen over a combined `position`
  property (a vector key value would touch every track, read and tool) and over a layer-level path list (it would
  have to be kept in step with the keys on every move, scale and paste; handles on the keys travel with them).
- **One new operation, `motion_path_set`** (also a tool): `points: [{time_ms, path_out: [dx, dy], path_in: [dx, dy]}]`,
  `null` straightens a side. A point is an instant where the node has both an `x` and a `y` key; otherwise it is
  refused with what to do. `keys_set` also takes one axis's `path_in` / `path_out` (only on `x` and `y` keys), so
  `keys_copy` / `keys_paste` carry a curve. `timeline_read` shows them on the keys.
- **Errors:** an unknown field on a key is refused (`deny_unknown_fields`), and a bad easing says what an easing
  may be.
- **App:** the key easing menu gets *Spring* and *Bouncy spring* rows; the viewer draws the selected layer's path
  with a box per point and its two handles; dragging a handle previews the bend and sends `motion_path_set` on
  release; double-clicking a point straightens it (a corner).

## Targets

| Measure | Target |
|:--|:--|
| Calls for the turn (the stage build not counted) | ≤ 4 |
| Hand-computed coordinates | 0: key values and handles are offsets from the design (no `x`/`y` field in the turn) |
| A curve | mid-flight (200–400 ms) the card's centre is ≥ 40 px off the straight line from start to place |
| A spring | the card passes its place, swings back before 900 ms, and is exactly the design at 900 and 1200 ms (`is_static_design`, centre measured in the render) |
| Read back | `timeline_read` gives `spring_bouncy` and the handles |
| Looked at | `composition_frame_render` PNGs of twelve instants under `target/scenarios/MOA5/` |

## How to run it

```bash
CARGO_TARGET_DIR=/home/longrun/.t3/projects/kiroween1/target nice -n 10 cargo build -j 8 -p fc-mcp
CARGO_TARGET_DIR=/home/longrun/.t3/projects/kiroween1/target python3 scripts/scenarios/motion_spring_path.py
```

The turn the script plays:

```json
{"name": "motion_apply", "arguments": {"board": B, "ops": [
  {"op": "composition_create", "frame": "@stage", "duration_ms": 1500, "fps": 30},
  {"op": "keys_set", "nodes": ["@ticket"], "property": "x", "keys": [
    {"time_ms": 0, "value": -320, "easing": "spring_bouncy"}, {"time_ms": 900, "value": 0}]},
  {"op": "keys_set", "nodes": ["@ticket"], "property": "y", "keys": [
    {"time_ms": 0, "value": 220, "easing": "spring_bouncy"}, {"time_ms": 900, "value": 0}]},
  {"op": "keys_set", "nodes": ["@ticket"], "property": "opacity", "keys": [
    {"time_ms": 0, "value": 0, "easing": "ease_out"}, {"time_ms": 250, "value": 1}]},
  {"op": "motion_path_set", "nodes": ["@ticket"], "points": [
    {"time_ms": 0, "path_out": [0, -260]}, {"time_ms": 900, "path_in": [-200, 0]}]}]}}
{"name": "composition_frame_render", "arguments": {"board": B, "time_ms": [0, 50, 100, 150, 200, 300, 400, 500, 600, 700, 900, 1200], "scale": 0.5, "save_to": ".../ticket.png"}}
{"name": "history_checkpoint", "arguments": {}}
```

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|
| 2026-12-01 | `2d2e4df` (branch `feat/motion-moa5-6`) | passed | the same numbers as `e7f0548`, re-run with MOA6's nesting in | — |
| 2026-12-01 | `e7f0548` (branch `feat/motion-moa5-6`) | passed | turn 3 calls (`motion_apply`, `composition_frame_render`, `history_checkpoint`); setup 4; 0 `x`/`y` fields; 12 frames; card centre (design px, design at 399, 249): 50 ms (111, 394), 100 ms (131, 290), 150 ms (213, 249), 200 ms (327, 247), 300 ms (482, 249), 400 ms (491, 249), 500 ms (441, 249), 600 ms (399, 249), 700 ms (386, 249), 900 and 1200 ms (399, 249) = the design; off the straight line 44 / 118 / 105 / 42 / 47 / 52 px at 50–400 ms; past its place at 300–500 ms, back left of it at 700 ms | renders `target/scenarios/MOA5/ticket-{0..1200}ms.png` (400 × 250) and `ticket-trail.png` looked at: the card rises out of the lower left (50–100 ms, fading in), turns right along the arc at its row (150–200 ms), passes its place to the right (300–400 ms), swings back (500–700 ms) and sits exactly in the middle at 900 ms. The first run of the WIP sampled 100 ms apart and the trail showed only one frame of the rise, so the arc was hard to see; the script now samples 50 ms apart at the start |

## Friction log

- The study's three breaks (above) are the reason for the model; all three are fixed.
- The first spring settled to 0.1 % inside the segment: the travel took the first ~150 ms of a 900 ms segment and
  the rest was a small wobble, so the card seemed to snap in. Settling to 1 % (and scaling the response so it lands
  exactly on the key) put the first crossing at ~29 % of the segment and the biggest overshoot at ~44 %.
- The path's bend shows mostly in the first 200 ms, because a bouncy spring covers most of the distance early.
  Lower bounces (`"spring"`, 0.3) spread the travel over more of the segment.
- The speed along a bent path follows the bezier's own parameter, not its length (After Effects moves at an even
  speed along the arc under linear easing). Not visible in this brief; worth doing if a person notices.
- App side (headless tests only, no person yet): Spring rows in the key easing menu; the viewer's path points,
  handles, handle drags and double-click to straighten (`motion/path.rs`, `motion/path_tests.rs`). A dragged handle
  doesn't move its twin to keep the point smooth (the pen tool's mirrored handles); flagged `ponytail:` in code.
- Scenario runs with two worktrees on one shared `target/`: the build script's `FC_GIT_COMMIT` and the uplifted
  `target/debug/fc-mcp` are shared between the worktrees, so a build in one worktree can leave the other's binary
  (or its commit stamp) in place, and the runner rightly calls it stale. Touching `crates/fc-mcp/build.rs` before
  the build and copying the binary out at once worked around it.
- Not built: orient along the path (MO14.3: the brief's card doesn't turn, and it needs the x and y tracks evaluated
  together, as even speed along the arc does), follow a vector path (MO14.4), physics springs, a spring editor in the
  keyframe panel (the custom curve window is still bezier only).

## Inventory rows it touches (reference only)

`docs/motion-funciones.md` MO11.1 (spring as a segment type), MO11.4, MO14.1, MO14.2, MO4.6, MO26.
