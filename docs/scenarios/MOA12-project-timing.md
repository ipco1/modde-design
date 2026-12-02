# MOA12 · Project timing: change `fast` from 150 to 200 ms and every animation using it follows

- **Who:** an agent over MCP (`fc-mcp` built from the branch under test, through `scripts/scenarios/mcp_session.py`).
- **Brief:** DA8's design system and top bar (`scripts/scenarios/design_system.py`) with motion tokens: a `motion`
  collection with the modes `standard` and `reduced`, `fast` = 150 / 75 ms and `smooth` =
  `cubic-bezier(0.2, 0, 0, 1)`. Four animations use them: MOA4's hover on both Button mains (fill and scale, played
  by the top bar's two instances), a Toast whose three rows fade in with a 60 ms stagger in a 1200 ms composition,
  the same Toast in a frame set to `reduced`, and a Badge with a 150 ms fade typed by hand (not a token).
  *(ponytail: the values, the Toast and the Badge are the scenario's own, after Material's 150/200 ms and its
  standard curve.)* The turn: `fast` becomes 200 ms in `standard`, `smooth` becomes `cubic-bezier(0.4, 0, 0.6, 1)`.
- **Why it matters:** a design system's motion is tokens (Material's duration and easing tokens, Figma's number
  variables for prototype durations, CSS custom properties `--duration-fast`). Retiming a product means changing
  the token, not hunting keys. A reduced-motion mode is the same token with another value per mode, the way colour
  modes already work (DA8). Spec MO11.6 (saved easings) and MO16.3 (timing variables with modes).

## Study (2026-12-01, the tools before MOA12, `fc-mcp` of this branch with only older operations)

Done on `/tmp/fc-moa12-study` (script kept out of the repo: the same board, every timing typed by hand).

1. The first `motion_apply` of the setup typed the curve as `"cubic-bezier(0.2, 0, 0, 1)"`, the CSS spelling an
   agent copies from a design token: refused, a key's easing curve was only `[x1, y1, x2, y2]`.
2. `timeline_read` of the whole board, then search the answer by number: every layer whose span is 150 ms. That
   found 6 layers in 4 compositions: both Hovers, the Toast's three rows **and the Badge**, which is 150 ms by
   coincidence. Nothing in the file says which 150 is `fast`.
3. One `motion_apply` with 11 operations: `keys_scale` to 200 ms per composition (`anchor: each_layer`, so the
   Toast keeps its stagger; `nodes` is required, so the layer paths are copied from step 2), `composition_update`
   200 ms on both Hovers (they ended with their keys), and `keys_interpolation_set` `[0.4, 0, 0.6, 1]` on every
   animated composition.
4. `timeline_read` again to check.

Result: 3 calls, 11 operations, **26 hand-typed values** (6 durations, 5 curves of 4 numbers), and two wrong
changes: the Badge moved to 200 ms and lost its own `ease_out`. The reduced Toast stayed at 75 ms only because the
agent skipped it; nothing links 75 to `fast`. After the change, the 200 ms keys look like any other 200 ms keys, so
the next retiming starts the search again.

How the better tools do it:

- **Figma**: number variables can drive a prototype's animation duration; easing presets are named but can't be
  variables. Modes switch the values per frame.
- **Material / CSS**: duration and easing tokens (`--md-sys-motion-duration-short4: 200ms`,
  `--md-sys-motion-easing-standard`), read wherever a transition is written; a `prefers-reduced-motion` media query
  swaps the values.
- **After Effects**: an expression can read a slider on a control layer (`thisComp.layer("Control").effect("fast")`),
  but key times can't be expressions; retiming means moving keys.
- **Rive**: no timing tokens.

## The model (decided before building)

- **Two more kinds of project variable** (`variables.rs`, `VariableKind::Duration` and `Easing`), made, changed and
  read with the same tools as colours (`variables_set`, `variables_read`), in collections with modes: a duration is
  milliseconds (0 to an hour), an easing is a text: a preset (`ease_out`, `ease-out`), `cubic-bezier(x1, y1, x2, y2)`
  or `spring(bounce)` (`motion::timing::parse_easing`). A curve text is guessed as an easing when no kind is given.
  A saved easing (MO11.6) is an easing variable.
- **A key names what it follows** (`Key::easing_variable`, `Key::length_variable`, additive optional fields):
  - `"easing": "$smooth"` on a key: the segment to the next key takes the variable's curve.
  - `"length_ms": "$fast"` on a key: the segment to the next key lasts the variable. When the length changes, the
    segment's end key moves; on that layer the later keys move by the same amount and keys inside the segment on
    other tracks stretch with it, so the layer's motion keeps its shape and a stagger between layers stays. A
    composition that ended with its last key keeps ending with it (the 150 ms Hover becomes 200 ms); a longer one
    keeps its length.
  - `animate`'s and `variant_transition`'s `duration_ms` take `"$fast"` and their `easing` `"$smooth"`; they write
    bound keys. `keys_interpolation_set` binds existing keys (a plain easing detaches them), the new
    `keys_length_set` binds their length (`null` detaches).
  - A key's easing also takes the variables' text spelling (`"cubic-bezier(0.2, 0, 0, 1)"`), the study's first
    error.
- **Values are written into the keys** (`motion::timing::resolve`, called with the colour keys' resolve after every
  board command, every Motion command and every change of variables or modes), in the mode of the composition's
  frame. Evaluation, exports and renders need no palette; `resolve` does nothing when the keys already agree, and a
  removed variable leaves the keys as they were. Deterministic: additions and one multiplication of saved numbers.
- **Reads:** `timeline_read` shows `"easing": "$smooth"` and `"length_ms": "$fast"` on bound keys.
- Chosen over storing durations only on compositions or layers (Figma's prototype duration) because Motion's
  timing lives in keys (After Effects), and one layer may have several segments with different tokens. *(Lead's
  judgment.)* Dragging a bound key alone is undone by the binding: detach first (the menu has Detach).
- **App** (pen frame `EOAAw`, "Timing and easing variables"): the Variables window lists Duration (timer icon, a
  milliseconds field) and Easing (bezier icon, the curve text, sent once it parses) and *Create variable* offers
  both. The key menu (timeline right-click, toolbar's easing button) lists the project's easings under *Saved
  easings* (a check on the bound one), *Save as easing…* (the first key's segment becomes `easing`, `easing-2`… and
  the keys follow it), *Detach (keep the curve)*, and a *Length ›* submenu with each duration variable and its value,
  *New duration variable…* and *Detach (keep N ms)*. The properties panel shows a *Keyframe* section for the selected
  keys: Length and Easing, each a variable or "—".

## Targets

| Measure | Target |
|:--|:--|
| Calls for the change (setup not counted) | ≤ 3: `variables_set`, `timeline_read`, one render |
| Hand-typed values | 2: the new duration and the new curve |
| Every bound composition follows | both Hovers 200 ms with keys 0–200; the top bar's instances play 0–200; the Toast's rows 0–200, 60–260, 120–320 and the Toast keeps 1200 ms |
| Modes and hand-typed timing | the reduced Toast keeps 75 ms; the Badge keeps 150 ms and its `ease_out` |
| `timeline_read` names the variable | `"easing": "$smooth"`, `"length_ms": "$fast"` on all 10 bound keys |
| The saved easing changed everywhere | the Toast's first row at 100 ms has the new curve's opacity (grey 128 ± 2 of 255; the old curve gives 31) |
| Looked at | `composition_frame_render` PNGs under `target/scenarios/MOA12/` |

## How to run it

```bash
CARGO_TARGET_DIR=/home/longrun/.t3/projects/kiroween1/target nice -n 10 cargo build -p fc-mcp -j 8
cp …/target/debug/fc-mcp /tmp/fc-mcp-<branch>
FC_MCP=/tmp/fc-mcp-<branch> python3 scripts/scenarios/motion_project_timing.py
```

The turn:

```json
{"name": "variables_set", "arguments": {"board": B, "variables": [
  {"name": "fast", "values": {"standard": 200}}, {"name": "smooth", "value": "cubic-bezier(0.4, 0, 0.6, 1)"}]}}
{"name": "timeline_read", "arguments": {"board": B}}
{"name": "composition_frame_render", "arguments": {"board": B, "composition": "Toast", "time_ms": [0, 100, 320], "scale": 1}}
```

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|
| 2026-12-01 | `5b9635b` (branch `feat/motion-moa9-12`) | passed | the change 3 calls (setup 9), 2 hand-typed values; both Hovers 150 → 200 ms with keys 0–200; the top bar's two instances play 0–200; the Toast's rows 0–200, 60–260, 120–320 and it keeps 1200 ms; reduced Toast 0–75, 60–135, 120–195; Badge 0–150; 10 of 10 bound keys read `"$smooth"` / `"$fast"`; Toast row 1 at 100 ms grey 127 (new curve 128, old curve 31) | renders `target/scenarios/MOA12/` looked at: `toast-100ms.png` row 1 mid grey, row 2 light, row 3 not yet in; `toast-reduced.png` (37.5 ms) row 1 half in, row 2 not started; `primary-200ms.png` the hover's charcoal fill, grown |

## Friction log

- Study: a key's easing took `[x1, y1, x2, y2]` but not the CSS text the tokens use; it takes both now.
- Study: nothing recorded which 150 ms was `fast`, so a search by number caught the Badge. Bound keys fix it for
  everything made after the tokens; older keys have to be bound once (`keys_length_set`, `keys_interpolation_set`).
- A bound key dragged alone in the timeline jumps back on the next command. The guide says to detach first; the app
  could warn while dragging (not built).
- Duration and easing variables aren't exported by Design's code export (`--fast: 200ms` would be natural); the
  export lists colours and numbers only.
- App side: headless tests only, no person yet.

## Inventory rows it touches (reference only)

`docs/motion-funciones.md` MO11.6 (saved easings), MO16.3 (timing variables with modes), MO26 (tool
`keys_length_set`).
