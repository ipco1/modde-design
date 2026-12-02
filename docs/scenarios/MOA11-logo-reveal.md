# MOA11 · Logo reveal: a shape mattes the wordmark, and the mark's pieces follow their parent

- **Who:** an agent over MCP (`fc-mcp` built from the branch under test, through `scripts/scenarios/mcp_session.py`).
- **Brief:** a dark 800 × 450 *Stage* with a mark and the wordmark "HOLLOW HILL" side by side, placed by auto
  layout. The mark is one frame holding an orange moon, a ghost and two sparkles as siblings (Design doesn't nest
  them in the moon). The moon pops in with a spring, turning a quarter turn and dropping 40 px into place in 0.7 s,
  and the ghost and sparkles go with it. Then a white wipe, as big as the wordmark plus 20 px, slides across from
  560 px to the left (0.6–1.6 s, ease in-out) and reveals the wordmark left to right; the wipe itself is never seen.
  2.4 s at 30 fps. The agent looks before saying it is done, and the composition also exports to Lottie.
- **Why it matters:** a logo reveal is the most common motion job there is, and it is made of exactly these two
  After Effects tools: a track matte (a shape reveals the text) and Parent & Link (pieces that move with a
  controller). Without them the agent has to rebuild the Design tree for the animation's sake.

## Study (2026-12-01, before building, `fc-mcp` at `50eda20`)

The job tried with the tools of the day, on a throwaway project (`/tmp/fc-moa11-study`).

| Try | Result |
|:--|:--|
| `layer_timing_update` with `"matte": {"source": "@wipe", "mode": "alpha"}` | **accepted and silently dropped** |
| `layer_timing_update` with `"parent": "@moon"` | **accepted and silently dropped** |
| `keys_set` with `"property": "matte"` | refused, naming the properties |
| `group_create` of the wordmark and the wipe with `is_mask: true` (Design's mask) | made a group: it took the wordmark out of the auto layout, its "mask" member is the group's lowest one (the wordmark, a text, which has no outline), and a mask group clips by outline only: no alpha, no luma, no inverted |
| Pieces that follow the moon | only by moving them into the moon in Design (the moon is an ellipse: it can't hold children), or by copying the moon's keys onto every piece and computing their swing by hand |

Also found: `"fill"` on a text node is ignored in `design_apply` (`color` is the text's colour); the study's
wordmark came out near-black on the dark stage. Not changed here (Design's field names), noted for the lead.

What the better tools do (read before deciding):

- **After Effects:** *Track Matte* on a layer names the matte layer (since 2023 any layer, not only the one above)
  and its type: Alpha, Alpha Inverted, Luma, Luma Inverted. The matte layer's video switch goes off by itself; it
  can be turned back on. *Parent & Link*: a layer's parent column (pick whip or menu) makes it inherit the parent's
  position, rotation and scale (not opacity); parenting doesn't make the child jump (AE recomputes the child's
  values at the current time); no cycles.
- **Rive:** clipping by a shape, and bones / groups for parenting (structural).
- **Figma Motion:** masks are Design's; no matte or parent of its own.

## The model (decided before building)

- **Track matte = a field of the matted layer** (`TimeLayer::matte`: source node, mode `alpha` / `alpha_inverted`
  / `luma` / `luma_inverted`, `is_source_shown`). The Design tree doesn't change (MO8.9: the matte is Motion's
  version of Design's mask). The source is animated like any layer and isn't drawn unless `is_source_shown`.
  Refused: the node itself, a node it holds or that holds it, and any loop of mattes.
  - **Renders** (`export/svg/matte.rs`): the matted node and its content go inside a `<g mask>`; every mode is a
    luminance mask over the export's area (black under the source; alpha paints the source white keeping its
    opacity; inverted modes invert), so resvg (`fc-render`) draws all four. The posed board carries no matte; the
    caller passes the composition's mattes in `Framing::mattes` (`motion::evaluate::mattes`, with the mattes of
    animated components and nested scenes), so Design's own SVG export never mattes.
  - **Lottie** (`export/lottie/mattes.rs`): Lottie's own `td` layer right above a `tt` layer; a matted node with
    content becomes a precomposition so the matte covers it whole. A source that holds layers or isn't one shape or
    picture is left out with a compatibility note (`matte_left_out`); its node shows unmatted.
- **Parent = a field of the child's layer** (`TimeLayer::parent`). The child follows the parent's move, turn and
  scale (not its opacity, as in After Effects) **in place of** the frame or group that holds it in Design
  (`evaluate::MotionTree`: one chain of carriers, never two, so nothing moves twice). Values are relative to the
  design, so linking moves nothing at rest: both stay where Design puts them, and only the parent's animation
  carries the child. That is After Effects' "keep position" taken at the design pose; AE's Alt-jump has no meaning
  here and isn't offered. Offsets stay in board axes, as for Design nesting (a turning parent swings the child
  around it; the child's own `x` keys still move it right). Refused: the node itself, a node it holds in Design,
  and a loop of links; a loop in a hand-edited file is ignored at evaluation. *(Judgment: After Effects puts the
  child's own keys in the parent's space; doing that here would differ from how Design nesting already behaves.)*
- **Same operation as MOA10, `layer_update`** (`matte`, `parent`, `null` clears each), and `timeline_read` shows
  `matte` and `parent` with the nodes' paths. `composition_frame_render` says `is_static_design: false` when the
  composition has a matte (a matte hides part of the design even at rest).
- **App:** the Matte and Parent & Link columns of the layer rows become dropdowns (Pencil frame
  `Motion · MOA10 + MOA11`), the properties panel's Layer section has the same, and the viewer draws mattes.

## Targets

| Measure | Target |
|:--|:--|
| Calls for the turn (the stage build not counted) | ≤ 5 |
| Pixels outside the matte clear | at 8 instants (0, 800, 1 000, 1 100, 1 200, 1 400, 1 600, 2 400 ms), every pixel of the wordmark's box right of the wipe's edge (read from `composition_pose_read`) is the stage colour (±3 per channel); the wordmark is fully hidden at 0 ms and whole at 2 400 ms; mid-reveal (1 000–1 400 ms) the words show left of the edge |
| The matte source isn't drawn | no white pixel of the wipe outside the wordmark's box, at any of those instants |
| Moving the parent moves every child | for the 26 frames of the moon's motion, each child's centre is the moon's move, turn and scale applied to its design place (≤ 0.5 px) and its rotation is the moon's (≤ 0.1°) |
| Lottie | the file has the wipe as a `td` layer right above the wordmark's `tt` layer, and lottie-web in Chromium shows it hidden at frame 0, clear right of the edge at frame 33 (≤ 0.2 % of those pixels off), whole at frame 72 |
| A loop is refused | `layer_update` making the moon follow the ghost (which follows it), and the wipe matted by the wordmark (which it mattes), are both tool errors that say "loop" and name the nodes' paths; the timeline is unchanged |
| Read back | `timeline_read` names the matte's source and each child's parent by path |
| Looked at | `composition_frame_render` PNGs of twelve instants under `target/scenarios/MOA11/` |

## How to run it

```bash
touch crates/fc-mcp/build.rs
CARGO_TARGET_DIR=/home/longrun/.t3/projects/kiroween1/target nice -n 10 cargo build -j 8 -p fc-mcp
cp /home/longrun/.t3/projects/kiroween1/target/debug/fc-mcp /tmp/fc-mcp-moa10-11
FC_MCP=/tmp/fc-mcp-moa10-11 CARGO_TARGET_DIR=/home/longrun/.t3/projects/kiroween1/target \
  python3 scripts/scenarios/motion_logo_reveal.py
```

The setup reads the wordmark's laid-out box and puts the wipe there (out of the auto layout); that is the stage
build, not the turn. The turn the script plays:

```json
{"name": "motion_apply", "arguments": {"board": B, "ops": [
  {"op": "composition_create", "frame": "@stage", "duration_ms": 2400, "fps": 30},
  {"op": "keys_set", "nodes": ["@moon"], "property": "scale", "keys": [
    {"time_ms": 0, "value": 0, "easing": "spring"}, {"time_ms": 700, "value": 1}]},
  {"op": "keys_set", "nodes": ["@moon"], "property": "rotation", "keys": [
    {"time_ms": 0, "value": -90, "easing": "ease_out"}, {"time_ms": 700, "value": 0}]},
  {"op": "keys_set", "nodes": ["@moon"], "property": "y", "keys": [
    {"time_ms": 0, "value": -40, "easing": "ease_out"}, {"time_ms": 700, "value": 0}]},
  {"op": "layer_update", "nodes": ["@ghost", "@spark1", "@spark2"], "parent": "@moon"},
  {"op": "keys_set", "nodes": ["@wipe"], "property": "x", "keys": [
    {"time_ms": 600, "value": -560, "easing": "ease_in_out"}, {"time_ms": 1600, "value": 0}]},
  {"op": "layer_update", "nodes": ["@word"], "matte": {"source": "@wipe", "mode": "alpha"}}]}}
{"name": "composition_frame_render", "arguments": {"board": B, "time_ms": [0, 150, ..., 1600, 2400], "save_to": ".../logo.png"}}
{"name": "history_checkpoint", "arguments": {}}
```

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|
| 2026-12-01 | `e3c0dff` (branch `feat/motion-moa10-11`) | passed | turn 3 calls; setup 6; wordmark box 438 × 92 at (281, 179); right of the edge 0 of 40 296 / 32 476 / 23 828 / 15 088 / 2 208 pixels off the stage colour at 0 / 1 000 / 1 100 / 1 200 / 1 400 ms, words left of it (1 526 → 7 270 ink pixels); 0 wipe pixels seen; children ≤ 0.037 px and 0° off their parent's carry over 26 frames (21 with the moon turning or scaling); parent loop and matte loop refused ("node 4 (Stage/Mark/Ghost) already follows node 3 (Stage/Mark/Moon); parents can't make a loop"), timeline unchanged; Lottie: `Wipe` `td` 1 right above `Wordmark` `tt` 1, lottie-web 0 pixels off right of the edge at frame 33, 7 438 ink pixels at frame 72. MOA1–MOA7 scripts pass on the same binary | renders `target/scenarios/MOA11/logo-{0..2400}ms.png`, `logo-sheet.png` and `lottie-stills.png` looked at: the moon grows out of nothing at 150 ms with the ghost and sparkles tiny and turned around it, swings upright as it lands (300–600 ms) with the pieces orbiting with it, and the wordmark appears letter by letter behind an edge nobody sees (HC, HOLL, HOLLOW, HOLLOW HILL); lottie-web's stills match (HOLL at frame 33, whole at 72) |

## Friction log

- The study's breaks are the model's reason; the silent drops are fixed (`deny_unknown_fields` on
  `layer_timing_update` and `layer_update`).
- The script's first mid-reveal check used 800 ms, when the ease in-out wipe hasn't reached the words yet; the
  check now names 1 000–1 400 ms, where the edge crosses them.
- Placing the wipe takes a read of the wordmark's laid-out box and an absolute rect there (setup). A "matte the
  size of its target" shortcut would save that call; not built (After Effects has none either).
- The study's script didn't try a loop; the final run does (both refusals now name the nodes' paths, not only
  their ids, so an agent can tell which is which).
- App side: headless tests only, no person yet (MOP1). The layer menus grey a refused layer out with how it is
  tied to the row ("Ghost (follows this layer)", "Mark (holds this layer)"); a pick whip dropped on such a row
  sends nothing and the properties panel's Layer section says why, in the layers' names. The composition frame
  is an allowed parent (the Pencil menu had greyed it out; the core allows it, After Effects too), and the Pencil
  frame now shows it enabled.
- Not built: After Effects' "keep position" at a time other than the design pose; parenting opacity (AE doesn't
  either); a matte's source that holds layers in Lottie (noted); preserve transparency (MO8.8).

## Inventory rows it touches (reference only)

`docs/motion-funciones.md` MO8.2 (Matte and Parent & Link columns), MO8.9, MO8.10, MO22.4.1 (Lottie notes), MO26.
