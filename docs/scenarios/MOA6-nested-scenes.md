# MOA6 · Several scenes: intro, screen and outro as nested compositions in one timeline

- **Who:** an agent over MCP (`fc-mcp` built from the branch under test, through `scripts/scenarios/mcp_session.py`).
- **Brief:** a design space with three 800 × 500 scenes, each already animated as its own composition at 30 fps:
  *Intro* (a purple title card, "Haunted House" and "A Kiroween tour" rise and fade in, 1.5 s), *Screen* (MOA5's
  stage: the ticket card bounces in along a curve, 1.5 s) and *Outro* (a rust card, "See you there" and "Friday 31
  · 9 pm" fade and scale in, 1 s). The agent makes a *Film* that plays intro, screen and outro one after another
  in one timeline, looks at it and exports one MP4.
- **Why it matters:** a real piece is several scenes. After Effects does it with precomps, and a Motion that can only
  animate one frame at a time can't make a trailer, a product video or an onboarding sequence. It is also the
  shape of the demo video: Draft, Design and Motion scenes cut together.

## Study (2026-12-01, before building, `fc-mcp` at `9aa0163`)

The job tried with the tools of the day on a throwaway project (`/tmp/fc-moa6-study`, three animated scenes):

| Try | Result |
|:--|:--|
| `{"op": "composition_nest", ...}` (the obvious name) | refused: no such operation |
| `design_apply`: `component_create` on the three scenes, a *Film* frame with three `instance` children at `x: 0, y: 0` | works: Design's instances are the only way one frame shows inside another |
| `composition_create` on Film + `layers_sequence` of the three instances | runs, but wrong: an instance's layer has no keys, so its "end" is the film's end (3500 ms); Screen and Outro were both moved to 3500 ms, past the end |
| `composition_frame_render` at 500 / 1500 / 3000 ms | every frame shows the Outro: the three scenes are stacked, nothing hides one before its time |
| `layer_timing_update` by hand (`shift_ms`, `in_ms`, `out_ms` on each, six hand-computed times) | the in and out points are right, but `shift_ms` added to the earlier wrong shift: Screen played from 4500 ms and Outro from 6000 ms, so the Outro's title never faded in inside the film |
| `timeline_read` | two different times for the same thing: the layer says `start_ms: 1000`, `instances` says the animation starts at 4500 |
| A cycle (Film made a component, an instance of it inside Intro) | refused only by accident: `"Intro"` had become ambiguous (the scene and its instance) |
| `composition_export` of Film | an MP4 of the wrong film |

What broke:

1. **No nesting.** It took three concepts (component, instance, layer timing) and two tools to fake one.
2. **A nested scene has no length.** Its bar is the whole host, so sequencing, trimming and fitting don't work.
3. **Stacked scenes all show.** Nothing hides a scene outside its time, and trimming the instance only hid the
   instance frame (the viewer would still draw what is inside it).
4. **Hand-computed times** (six of them for three scenes, plus the film's length), and they compound.
5. **Two levels deep goes wrong.** A component instance inside a nested scene (a Button inside the Screen) played at
   the film's time, not the scene's.

What the tools that do it well do:

- **After Effects:** a precomp is a layer with time of its own: its bar is the precomp's length, it moves, trims (the
  content stays where it is) and time-stretches; double-click opens it; *Sequence Layers* chains bars; *Trim Comp to
  Work Area* fits the length. Precompose (Ctrl+Shift+C) moves selected layers into a new comp. No cycles.
- **Figma Motion / Rive:** no nesting of timelines in Figma Motion; Rive nests artboards (a *nested artboard* with
  its own timeline) and plays the nested timeline at the host's time.

## The model (decided before building)

- **A composition inside another is an instance of its frame.** `composition_nest` makes the scene's frame a main
  component if it isn't one, and puts an instance of it into the host's frame: on top, centred (as AE drops a
  precomp), out of any auto layout, named like the scene. Its composition is the animation every instance plays,
  which is MOA4's model (`fc_core::motion::instances`), so nothing is copied: the scene's keys stay on the scene, and
  editing them changes every film that holds it. Chosen over a new "composition layer" item kind, which would need
  its own drawing in Design, SVG export, rasters and the layers panel; an instance already draws, exports and
  renders everywhere. *(Judgment; the cost is that a nested scene shows in Design's Components and the frames
  browser's Components section.)*
- **How a composition sits inside another (one decision for start, trim and stretch).** The instance's time layer
  in the host is the nested bar, with the fields layers already have:
  - **start** = `offset_ms`: where the scene's time 0 sits in host time (`composition_nest`'s `start_ms`, moved
    with `shift_ms`, `layers_sequence`, the bar drag);
  - **trim** = `in_ms` / `out_ms`: the bar's ends; trimming doesn't move the content (AE);
  - **stretch** = `component_duration_ms`: the scene plays over that length; a bar that ended where the scene ended
    keeps ending there (AE's time stretch).
  A nest sets `in_ms = start`, `out_ms = start + the scene's length`. Outside its bar the scene is hidden with
  everything inside it. Nothing new in the file format.
- **Sequencing** uses a layer's bar when it has both trims (`TimeLayer::span`), so `layers_sequence` chains nested
  scenes by their lengths. **Fit to content** (`composition_update` `fit_to_content`, MO1.4.3) sets the host's length
  to where the last key, out point or nested scene ends: no hand-computed length.
- **Nested time all the way down.** An instance inside a nested scene plays at the scene's time: its start is where
  the scene's composition starts it, moved and stretched like the scene's bar (`instances::plays_in`, a clock per
  instance in tree order).
- **No cycles:** a composition can't go inside itself or inside one it holds, at any depth through instances.
- **Names, no ids.** The instance takes the scene's name: inside the film `"Intro"` is the nested bar, and as a
  `composition` `"Intro"` is still the scene (composition references pick the frame that can hold a composition).
  `composition_nest`'s outcome names the new instances.
- **`timeline_read`** lists each nested scene in the host's `instances` with `start_ms`, `end_ms` (what plays) and
  `in_ms`, `out_ms` (its bar); instances inside a scene follow with their paths under it (`Film/Screen/…`).
- **Rendering:** `frame_at`, `pose_at`, `PosedBoard` (the viewer), `composition_frame_render` and
  `composition_export` all go through `instances::with_instances`, so they render each scene at its local time;
  a hidden bar hides its subtree in both `evaluate::apply_pose` and `PosePlan::apply`.
- **Not built, on purpose:**
  - *Precompose* (MO8.12.2): this job starts from scenes that are already frames; nothing to precompose.
  - *Several compositions per frame* (MO1.3): each scene is its own frame, so one composition per frame is enough.
    MO1.3 is for named states of one frame (Rive's timelines, "Hover" and "Press" of one button).
  - *Slip* (MO8.4.4, move the content inside a fixed bar): `shift_ms` with `in_ms`/`out_ms` given back does it over
    MCP; the app has no gesture yet.
- **App:** the browser's frame menu gets "Nest in *open composition*" (at the playhead), and a composition's
  thumbnail dragged onto the timeline nests it at the drop's time (MO3.6); the new bar is selected. The nested bar
  moves and trims like any layer's (the existing bar drags send `layer_timing_update`); its length is the
  properties panel's *Component animation* Length (stretch). Double-click on a nested row's name, or its menu's
  "Open composition", opens the scene in its tab (AE).

## Targets

| Measure | Target |
|:--|:--|
| Calls for the turn (the three scenes are setup, not counted) | ≤ 6 |
| Ids and computed times in the turn | 0 ids (names only); no length or start computed by hand |
| The film's length | exactly 1500 + 1500 + 1000 = 4000 ms |
| Each scene at its own time | the film's frame at 750 / 1800 / 2600 / 3500 ms equals the scene's own frame at 750 / 300 / 1100 / 500 ms, 0 pixels off |
| One export plays all three | one MP4: ffprobe reads H.264, 800 × 500, 4.0 s, 120 frames; frames sampled at 0.75 / 2.25 / 3.5 s show the intro's, the screen's and the outro's background in that order; at 2.6 s the ticket card has settled in the middle |
| Looked at | `composition_frame_render` PNGs of four instants of the film, under `target/scenarios/MOA6/` |

## How to run it

```bash
CARGO_TARGET_DIR=/home/longrun/.t3/projects/kiroween1/target nice -n 10 cargo build -j 8 -p fc-mcp
CARGO_TARGET_DIR=/home/longrun/.t3/projects/kiroween1/target python3 scripts/scenarios/motion_scenes.py
```

The turn the script plays:

```json
{"name": "design_apply", "arguments": {"board": B, "ops": [{"op": "insert", "node": {"type": "frame",
  "name": "Film", "x": 0, "y": 700, "width": 800, "height": 500, "fill": "#000000"}}]}}
{"name": "motion_apply", "arguments": {"board": B, "ops": [
  {"op": "composition_create", "frame": "Film", "fps": 30},
  {"op": "composition_nest", "nested": ["Intro", "Screen", "Outro"]},
  {"op": "layers_sequence", "nodes": ["Intro", "Screen", "Outro"]},
  {"op": "composition_update", "fit_to_content": true}]}}
{"name": "composition_frame_render", "arguments": {"board": B, "composition": "Film",
  "time_ms": [750, 1800, 2600, 3500], "scale": 0.5, "save_to": ".../film.png"}}
{"name": "composition_export", "arguments": {"board": B, "composition": "Film", "formats": ["mp4"],
  "save_to": ".../MOA6"}}
{"name": "history_checkpoint", "arguments": {}}
```

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|
| 2026-12-01 | see the final report of branch `feat/motion-moa5-6` | passed | turn 5 calls (`design_apply`, `motion_apply`, `composition_frame_render`, `composition_export`, `history_checkpoint`); setup 5; 0 ids, 0 hand-computed times; film 4000 ms; bars Intro 0–1500, Screen 1500–3000, Outro 3000–4000 ms; film frame = scene frame at all four instants (0 pixels off); MP4 H.264 800 × 500, 120 frames, 4.0 s, render 4.5 s (dev build); sampled corners (45, 15, 100) intro, (18, 16, 12) screen, (124, 43, 16) outro; card orange in the middle at 2.6 s | renders `target/scenarios/MOA6/film-{750,1800,2600,3500}ms.png` and `film-sheet.png` looked at: the intro's title on purple; the ticket past its place to the right (the spring's overshoot, 300 ms into the Screen); the ticket settled in the middle; the outro's title on rust. MP4 frames looked at (0.2 / 1.6 / 1.75 / 3.1 s): the intro title fading in, the ticket half faded at the lower left, the ticket past its place, the outro title fading in |

## Friction log

- The study's five breaks (above) are the reason for the model; all five are fixed and tested
  (`fc-core/src/motion/nest_tests.rs`).
- A text layer named like a scene ("Intro" inside *Intro*) makes `"Intro"` inside the film name both the nested
  bar and that text, because paths match at any depth: `layers_sequence` then chains four layers. Found in the MCP
  test; the scenario's scenes name their texts *Title* and *Subtitle*. `"Film/Intro"` or the outcome's names avoid
  it. Worth a rule later: a bare name prefers the shallowest match.
- A nested scene becomes a main component, so it shows in Design's Components list and the browser's Components
  section too. Correct for the model, maybe surprising for a person: MOP1-style check needed.
- Keys a scene puts on nodes inside one of *its* instances (the Screen keying a Button's label) don't reach that
  label inside the film: inherited layers map one instance level at a time. Pre-existing with MOA4; not in this
  brief.
- App side (headless tests only, `fc-app/src/motion/nest_tests.rs`; no person has used it yet): drop from the
  browser at the drop's time, the bar drag, the hidden scene outside its bar in the viewer, double-click to open.
  The browser menu entry is not clicked by a test (egui context menus are not driven headlessly here).
- Script runs with two worktrees on one shared `target/` (see MOA5's friction log): `build.rs`'s commit stamp and
  the uplifted `target/debug/fc-mcp` are shared, so the binary was copied out right after a build with a touched
  `build.rs`.

## Inventory rows it touches (reference only)

`docs/motion-funciones.md` MO8.12.1, MO3.6, MO8.4 (move, trim, stretch of a nested bar), MO1.4.3, MO8.5.1, MO16.1
(nested instances), MO22 (export of a film), MO26.
