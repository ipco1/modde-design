# MOA8 · One button, three animations, then precompose

- **Who:** an agent over MCP (`fc-mcp` built from the branch under test, through `scripts/scenarios/mcp_session.py`).
- **Brief:** a design space with one 280 × 72 pumpkin button (*Button*: a ghost *Icon* and the *Label* "Trick or
  treat" in a centred horizontal auto layout, gap 12). The agent gives the button three named animations on the
  same frame, at 30 fps on a night backdrop: *Intro* (600 ms: the button fades and scales in, then icon and label
  fade and rise in, staggered), *Hover* (200 ms: the button grows to 1.06 and warms to `#F97316`, the icon tilts
  −12°) and *Outro* (400 ms: icon and label fade and rise out, then the button fades and shrinks). It looks at all
  three, then precomposes the icon and label into their own scene *Content*, looks again, and checkpoints.
- **Why it matters:** a UI component has states that animate (Rive's timelines on one artboard, Figma Motion's
  per-variant animations). With one composition per frame, a button with an intro, a hover and an outro is three
  copies of the button that drift apart. Precompose (After Effects' Ctrl+Shift+C) is how a motion designer tidies
  a busy timeline and reuses a part: it must not change a single pixel of what already plays.

## Study (2026-12-01, before building, `fc-mcp` of `main` at `3dc328e`, Motion code as at `50eda20`)

The job tried with the tools of the day on a throwaway project (`/tmp/fc-moa8-study`, the brief's button; the
script was a one-off and is not kept):

| Try | Result |
|:--|:--|
| `composition_create` `frame: "Button"`, `name: "Intro"`, then `animate` the children | works |
| A second `composition_create` on *Button*, `name: "Hover"` | refused: "frame 1 already has a composition; composition_update changes it" |
| `{"op": "composition_duplicate", ...}` (to start the Outro from the Intro) | refused: no such operation |
| `composition_frame_render` `composition: "Intro"` (the composition's name) | refused: "no node matches `Intro`": a composition is only known by its frame |
| `composition_frame_render` `compositions: ["Button/Intro", "Button/Hover"]` | runs, but the unknown field is ignored: one picture of the Intro, nothing says the Hover wasn't drawn |
| Workaround: `design_apply` `copy` the button twice (*Button Hover*, *Button Outro*), one composition each | works, but three frames of the same button; changing the label on *Button* left both copies saying "Trick or treat" (`design_read` of `Button Hover/Label`: width 138, the old text) |
| `{"op": "layers_precompose", ...}` | refused: no such operation |
| Precompose by hand: insert a *Content* frame, `move` Icon and Label into it, `component_create`, insert an instance into *Button* | five design operations, and the animation breaks: the Intro's layers now point at `Content/Icon` and `Content/Label`, nodes outside its frame, and `timeline_read` of *Content* says "frame 10 has no composition", so the instance inside *Button* shows the label still, as designed, during the whole Intro |

What broke:

1. **One composition per frame.** A component's states can't each have an animation without copying the frame.
2. **Copies drift.** Every edit to the button has to be made three times; the study's label change wasn't.
3. **A composition has no name of its own** that tools accept, and a render of several silently draws one.
4. **No precompose.** By hand it takes five design operations and leaves the keys behind, in the wrong frame.
5. **Nothing makes an instance play a chosen animation**: MOA4's instances always play their main's only
   composition.

What the tools that do it well do:

- **Rive:** an artboard holds many timelines (*Intro*, *Hover*, *Idle*), each its own keys over the same design;
  one is the artboard's default; a nested artboard picks which timeline it plays; timelines duplicate.
- **Figma Motion / Smart Animate:** an animation lives per variant transition; the component stays one design.
- **After Effects:** Pre-compose (Ctrl+Shift+C) moves the selected layers with their keys into a new comp and
  puts a layer of that comp where they were, at the same time and place, so nothing changes on screen. Comps are
  named, and many can show the same footage.

## The model (decided before building)

- **Several compositions per frame.** `Composition` keeps one frame and gains `id: Option<Id>`. A frame's
  compositions keep their order in the board's list; the first is its **default** (the one the frame opens with,
  the Draft card plays, instances and nests play, and what the frame's name or id means). Names are unique within
  a frame. `composition_create` on a frame that has one adds another (a `name` is then required);
  `composition_duplicate` copies layers, keys and settings under a new name (default "*name* copy");
  `composition_update` renames (`name`) and `is_default: true` makes another the default; `composition_delete`
  of a default makes the frame's next one the default.
- **How a composition is identified (the compatibility decision).** `Composition::id()` is its own id, or its
  frame's id when it has none. Only a frame's default may lack an id of its own, and it always does in files made
  before MOA8 (each frame had one composition, known by its frame's id everywhere: tabs, the render queue,
  instances, MCP calls). So **every old file, old render queue item and old tool call that names a composition by
  its frame's id or name keeps meaning the same composition**, with no migration and no format change
  (`#[serde(default)]`, skipped when `None`). New compositions after the first get an id from the board's item
  counter (never an item's id; the caller may pick it, `id` on create and duplicate, for sync). Making another
  composition the default gives the old default an id of its own first, so a frame's id keeps meaning "the
  default" and an open tab or queue item keeps pointing at the composition it was on.
  *(Judgment: chosen over a list of compositions inside the frame item, which would move animation data into
  Design's node and break every reader of `timeline.compositions`.)*
- **Names, no ids.** A reference is a composition's name (`"Hover"`), its frame (`"Button"`, the default), or
  `"Frame/Name"` (`"Button/Hover"`) when two frames have a composition of that name; a bare name several frames
  share is refused with the choices (`target::composition`). Ids still work. A render of several compositions suffixes each
  file with `-Frame-Name` (`output::file_stem` of `target::qualified_name`), so three compositions of one frame
  never overwrite each other; an export keeps naming its files after the composition's name (`Hover.mp4`).
- **Instances pick a composition.** `TimeLayer::main_composition` (`layer_timing_update` `main_composition:
  "Hover"`, `null` for the default): which of its main's compositions an instance plays; gone or unset, the
  main's default (`Timeline::played_by`). `composition_nest` of `"Button/Outro"` nests that one.
- **Precompose** (`layers_precompose`, MO8.12.2): sibling nodes of one frame move into a new top-level frame (no
  fill, no clip, a main component), and an instance of it takes their place. In an auto layout the instance sits
  in the flow where they were and the new frame lays them out with the same direction, gap and cross alignment,
  hugging them; without auto layout (or for absolute children) the new frame is their box and the instance sits
  on it. The nodes' tracks move with them: the new frame gets one composition **per composition of the old
  frame**, with the same name, length, fps and repeat, holding their layers, and in each old composition the
  instance plays its namesake at offset 0. So every composition plays as before, at every instant. Refused, with
  the reason: the frame itself, nodes in different parents, a group or an instance's parts, a wrap or grid
  layout, a space-between row, a fill-sized node, a non-contiguous run. One `motion_apply` is one undo step, so
  the precompose and everything before it in the turn undo together.
- **`composition_frame_render` of several**: `compositions: [...]` renders each at `time_ms` or at its own
  start, middle and end (at most 12 pictures in all), the answer listing them in `renders`, the files suffixed
  `-Frame-Name`. `composition` and `compositions` together are refused (the study's silent drop is gone).
- **`composition_list` / `timeline_read`** give each composition's `id`, `frame`, `name` and `is_default`;
  `instances` say which animation each instance plays (`animation`).
- **App** (pen `Motion · MOA8`, `F8rg25`; light `yBWB3`, dark `OOJKt`): tabs hold composition ids and read
  *Frame · Composition* (MO7.1); a frame with several compositions lists them under its thumbnail in the
  browser, the default first with a *Default* tag, then "New composition"; click opens the composition's tab,
  double-click or F2 renames in place, the row's menu (right-click or …) has Open, Rename, Duplicate, Set as
  default (checked and disabled on the default), Add to render queue, Delete. An animated frame's menu starts
  with "New composition" (Ctrl+N on a selected animated frame does the same). The properties panel's *Component
  animation* gets a *Plays* select on instances whose main has several compositions. The layer menu's
  "Precompose…" and Ctrl+Shift+C open the Precompose dialog: the new frame's name, an explainer naming the layers,
  the frame and its compositions, and, when the layers can't be precomposed, the reason with the field and the
  button disabled (checked when the dialog opens, `precompose_refusal`). Every change is a `motion_apply` sent by
  `motion/edit.rs` or `motion/precompose.rs`.
- **Not built, on purpose:**
  - *Send to Draft of a non-default composition* (on the pen's composition-row menu): the Draft card
    (`FramePreview`) points at a frame and plays its default. A card that plays a chosen composition needs a
    `composition` field on the card and in `frame_send_to_draft`; left for a scenario that needs it.
  - *State machines* (Rive's transitions between Intro, Hover and Outro on events): MO16.2 / MOA9's ground.
  - Precompose inside a group, a wrap or grid layout, or of fill-sized nodes (refused with the reason; ponytails
    in `apply/precompose.rs`).

## Targets

| Measure | Target |
|:--|:--|
| Calls for the turn (the button is setup, not counted) | ≤ 5 |
| Ids in the turn | 0 (names only) |
| Three compositions on the one frame | *Intro* 600 ms (default), *Hover* 200 ms, *Outro* 400 ms, all on *Button* |
| Each renders on its own | 9 pictures (start, middle, end of each), the three middles all differ; Intro starts off the design and ends on it, Outro starts on it and ends off it, Hover ends away from the design |
| The precomposed frame looks the same | each composition at its start, middle and end before and after the precompose: 0 pixels off (9 comparisons, 3 instants of each) |
| Tracks moved | *Content* holds *Intro*, *Hover*, *Outro* with the same lengths; *Button*'s layers are only *Button* and *Button/Content*, and in each composition the instance plays its namesake |
| One undo step | one `history_undo` after the checkpoint leaves no composition and only *Button* at the top level |
| Looked at | the before and after contact sheets under `target/scenarios/MOA8/` |

## How to run it

```bash
CARGO_TARGET_DIR=/home/longrun/.t3/projects/kiroween1/target nice -n 10 cargo build -j 8 -p fc-mcp
cp /home/longrun/.t3/projects/kiroween1/target/debug/fc-mcp /tmp/fc-mcp-moa8
FC_MCP=/tmp/fc-mcp-moa8 CARGO_TARGET_DIR=/home/longrun/.t3/projects/kiroween1/target \
  python3 scripts/scenarios/motion_three_animations.py
```

The turn the script plays (ops shortened; the full list is `THREE` in the script):

```json
{"name": "motion_apply", "arguments": {"board": B, "ops": [
  {"op": "composition_create", "frame": "Button", "name": "Intro", "duration_ms": 600, "fps": 30, "background": "#1C1917"},
  {"op": "animate", "nodes": ["Button"], "style": ["fade_in", "scale_in"], "duration_ms": 350},
  {"op": "animate", "nodes": ["Button/*"], "style": ["fade_in", "slide_in"], "start_ms": 150, "stagger_ms": 100},
  {"op": "composition_create", "frame": "Button", "name": "Hover", "duration_ms": 200, ...},
  {"op": "keys_set", "nodes": ["Button"], "property": "scale", ...}, {"op": "keys_set", ... "fill" ...},
  {"op": "keys_set", "nodes": ["Button/Icon"], "property": "rotation", ...},
  {"op": "composition_create", "frame": "Button", "name": "Outro", "duration_ms": 400, ...},
  {"op": "animate", "nodes": ["Button/*"], "style": ["fade_out", "slide_out"], "side": "top", "stagger_ms": 60},
  {"op": "animate", "nodes": ["Button"], "style": ["fade_out", "scale_out"], "duration_ms": 300}]}}
{"name": "composition_frame_render", "arguments": {"board": B,
  "compositions": ["Button/Intro", "Button/Hover", "Button/Outro"], "scale": 2, "save_to": ".../before.png"}}
{"name": "layers_precompose", "arguments": {"board": B, "composition": "Button",
  "nodes": ["Button/Icon", "Button/Label"], "name": "Content"}}
{"name": "composition_frame_render", "arguments": {... the same three ..., "save_to": ".../after.png"}}
{"name": "history_checkpoint", "arguments": {}}
```

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|
| 2026-12-01 | `507d5d0` (branch `feat/motion-moa8`) | passed | turn 5 calls (`motion_apply`, `composition_frame_render`, `layers_precompose`, `composition_frame_render`, `history_checkpoint`); setup 4; 0 ids; *Button*: Intro 600 ms (default), Hover 200, Outro 400; *Content*: Intro 600, Hover 200, Outro 400; *Button*'s layers after: `Button`, `Button/Content`, the instance playing Intro / Hover / Outro in each; 9 pictures, middles differ by 78 654 / 76 375 / 78 654 px (Intro–Hover, Intro–Outro, Hover–Outro), Hover's end vs Intro's end 78 294 px; before vs after precompose 0 px off at all 9 instants; one undo: no composition, only *Button* | contact sheets `target/scenarios/MOA8/before-sheet.png` and `after-sheet.png` looked at, identical: Intro row empty night at 0, the button faded in with the label still faint and low at 300, settled at 600; Hover row as designed at 0, brighter and larger at 100, at 200 the warmest orange and grown past the frame's edges (the 1.06 scale clipped by the composition, as in After Effects); Outro row as designed at 0, darker and half faded at 200, gone at 400. MOA1–MOA7 scripts rerun on the same binary: all pass |

## Friction log

- The study's five breaks (above) are the reason for the model; all five are fixed and tested
  (`fc-core/src/motion/compositions_tests.rs`, `fc-mcp/tests/motion_tools.rs`).
- `is_static_design` is `false` for Hover at 0 ms although it looks as designed: a fill key always counts as a
  change (`NodePose::is_at_rest`). Harmless for the job; the script checks Hover only at its end.
- The Hover's 1.06 scale grows the button past its composition, so the rounded ends are clipped at 200 ms. It is
  what the composition is (the frame's size); a real hover would leave room or scale less.
- Composition ids come from the board's item counter, so a second composition copies the board once per call
  (`Cow`), ponytail in `apply.rs`.
- A precomposed frame lands beside the board's content (`frame::free_position`), as After Effects puts a precomp
  in the project panel, not on the canvas where you are.
- App side (headless tests only, `fc-app/src/motion/compositions_tests.rs`; no person has used it yet): Ctrl+N on
  an animated frame, keys going to the open composition, Set as default keeping tabs on their compositions,
  rename and duplicate, Ctrl+Shift+C precompose in one undo step, a refused name, the dialog's explainer, layers in
  different frames opening the dialog already refused. The browser's menus are not clicked by a test (egui context
  menus are not driven headlessly here). The app was not launched in this run.
- Script runs with several worktrees on one shared `target/`: right after a build the uplifted
  `target/debug/fc-mcp` once still reported another branch's commit; rebuilding with a touched `build.rs` and
  copying at once gave the right one (`serverInfo.version` checked).

## Inventory rows it touches (reference only)

`docs/motion-funciones.md` MO1.3 (several compositions per frame: MO1.3.1 duplicate, MO1.3.2 default), MO7.1
(tabs), MO8.12.2 (precompose), MO16.1 (an instance plays a chosen animation), MO26.
