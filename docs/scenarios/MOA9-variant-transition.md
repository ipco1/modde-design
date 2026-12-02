# MOA9 · Variant transition: the Button goes default → hover → pressed, keys from the variants

- **Who:** an agent over MCP (`fc-mcp` built from the branch under test, through `scripts/scenarios/mcp_session.py`).
- **Brief:** DA8's design system (`scripts/scenarios/design_system.py`: tokens, the `Button` set of primary/secondary
  × default/hover/disabled, the Customers top bar made of instances). DA8 has no pressed state, so the setup adds
  one per type: a darker fill (`$ink-pressed`, a new semantic token: stone/800 light, stone/400 dark; `$border` for
  secondary) and the content 1 px lower (padding 9/7 instead of 8/8). *(ponytail: the pressed values are the
  scenario's own.)* The turn: both default variants animate to their hover in 150 ms and then to their pressed in
  100 ms, ease out, with **no value typed by the agent**: the keys come from the variants.
- **Why it matters:** a component's states are designed as variants (DA8). Animating between them by hand means
  reading both variants, diffing them and typing every value (MOA4's friction log: "the Button's hover had to be
  written once per variant"). Figma does it with "Change to" + smart animate, Rive with state machine transitions
  between timelines. This is the base of interaction states (MO20).

## Study (2026-12-01, today's tools, `fc-mcp` at `50eda20`)

Done by hand on `/tmp/fc-moa9-study` with DA8's system plus the pressed variants:

1. `design_read` of the three primary variants (`fields: ["tokens"]`) to find what differs: the fill token, and the
   icon and label 1 px lower in pressed (positions read from `x`/`y`).
2. `motion_apply`: `composition_create` on `"Button/state=default, type=primary"` and `keys_set` fill
   (`$ink` → `$ink-hover` → `$ink-pressed`) and `keys_set` y on the icon and the label (`0, 0, 1`). The first try
   named them `"icon"` and `"label"`: refused, those are keys, not layer names (`"@icon"` works).
3. `composition_frame_render` at 150 and 250 ms, `design_render` of hover and pressed.

Result: 4 calls for **one** type, 9 values typed by hand (18 for both types), hover 0 px off, pressed **20 px off**.
The 20 pixels are the frame's corners: the pressed variant's auto layout sums its padding in another order and its
height comes out 34.59 against the default's 34.589996 (one float step), so its rounded corners anti-alias
differently. A hand-written transition can't know that.

How the better tools do it:

- **Figma** (prototype): an interaction on a variant, "Change to" another variant with Smart animate (default
  300 ms, ease out). Layers are matched by name; everything that differs is interpolated at run time; the last
  frame is the target variant. Several steps are a chain of interactions (hover → pressed on mouse down).
- **Rive**: states are timelines; a transition blends between them for a duration with an easing.
- **After Effects**: no variants; you'd copy keys between precomps by hand.

## The model (decided before building)

- **One operation, `variant_transition`** (also a tool). It names the set and the variants it starts from
  (`component: "Button"`, `from: {"state": "default"}` → both types), or one variant main (`composition`), and steps
  (`to` = the values that change, `duration_ms` default 300, `easing` default `ease_out`, `delay_ms`). Each step's
  target is the variant whose values are the one before's with `to` laid over (Figma's variant switching), so one
  call gives the primary default its primary targets and the secondary default its secondary ones.
- **Where it lives:** MOA4's model, unchanged: a main's composition is its animation and every instance plays it.
  A main without a composition gets one (named after the stages, `"default → hover → pressed"`, played once, as long
  as the steps); an existing one keeps its name and grows if shorter. Nothing new in the file format.
- **The keys are computed once, in `apply`** (deterministic: subtractions of the board's own numbers), and are
  ordinary keys afterwards: editable in the timeline, readable in `timeline_read`. Nodes are paired by key path
  (a node's key, else its layer name, the path component overrides use). Per step: `x`/`y` from the root's top-left
  corner (a parent's move carries its children, so each node keys only its own part; the root keeps its top-left,
  as an instance that switches variant), `width`, `height`, `radius`, `opacity` (0 for a layer the target hides),
  `fill` (the target's colour variable when bound, so modes still work). Differences are exact, never rounded: the
  posed node lands on the target's own numbers, float noise included, which is why the pressed corners match.
- **What can't animate** (text colour, stroke, words, font, rotation, icon swap, a layer only one variant has or
  shows) isn't keyed: it stays as in the start variant and the answer lists it in `notes` (new `Outcome::notes`).
- Chosen over a live transition (keys recomputed from the variants whenever they change, as smart animate does at
  run time) because the owner asked for After Effects-style keys you edit, and because a live one would need the
  timeline to show computed keys read-only. *(Lead's judgment; option for the owner: store the steps and recompute,
  like bound colours.)* Running the operation again after editing a variant rewrites the keys.
- **App:** the properties panel of a variant main's composition has a *Variant transition* section (pen
  `Props/VariantTransition` in frame `EOAAw`): From, steps (variant, length, easing), Add step, Write keys, the
  notes. It sends the same operation (`motion/transition.rs`). A main's right-click menu in the browser's
  Components section has "Transition to variant ›": one row per other variant, named by the values that differ
  (`state = hover`, 150 ms), writes a one-step transition and opens it; "Several steps…" opens the section.

## Targets

| Measure | Target |
|:--|:--|
| Calls for the turn (setup not counted) | ≤ 3: transition + a composition for the bar, look at the bar, look at one main |
| Hand-typed values | 0: no key value, colour or `$variable` anywhere in the turn's arguments |
| Last frame of each step = that variant | 0 px off at 2×: each default main at 150 ms against its hover and at 250 ms against its pressed (both rendered by `composition_frame_render`, so both are cut at the frame's box the same way) |
| Sharpened: in context | the top bar at 150 and 250 ms = the bar with both instances switched to hover and pressed (`instance_set`, `design_render`): 0 px off |
| Against `design_render` | the only pixels off are the ones the start variant shows at rest too (a stroke's outer half, which `design_render` draws past the box) |
| Nothing left undone | `notes` empty |
| Looked at | `composition_frame_render` PNGs under `target/scenarios/MOA9/` |

## How to run it

```bash
CARGO_TARGET_DIR=/home/longrun/.t3/projects/kiroween1/target nice -n 10 cargo build -p fc-mcp -j 8
cp …/target/debug/fc-mcp /tmp/fc-mcp-<branch>
FC_MCP=/tmp/fc-mcp-<branch> python3 scripts/scenarios/motion_variant_transition.py
```

The turn:

```json
{"name": "motion_apply", "arguments": {"board": B, "ops": [
  {"op": "variant_transition", "component": "Button", "from": {"state": "default"}, "steps": [
    {"to": {"state": "hover"}, "duration_ms": 150, "easing": "ease_out"},
    {"to": {"state": "pressed"}, "duration_ms": 100, "easing": "ease_out"}]},
  {"op": "composition_create", "frame": "Top bar", "duration_ms": 400}]}}
{"name": "composition_frame_render", "arguments": {"board": B, "composition": "Top bar", "time_ms": [0, 150, 250], "scale": 2}}
{"name": "composition_frame_render", "arguments": {"board": B, "composition": "Button/state=default, type=primary", "time_ms": [150, 250], "scale": 2}}
```

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|
| 2026-12-01 | `9702827` (branch `feat/motion-moa9-12`, rerun after MOA12's timing changes and the browser menu) | passed | same numbers as the row below: turn 3 calls, 0 hand-typed values, notes 0, 0 px off at 2× for both types at 150 and 250 ms and for the top bar; `design_render` secondary 30 px at rest and in each step alike | `bar-250ms.png` looked at again: Ask pressed grey, New customer pressed charcoal |
| 2026-12-01 | see the run below (branch `feat/motion-moa9-12`) | passed | turn 3 calls, 0 hand-typed values; 2 compositions `default → hover → pressed`, 250 ms, 3 layers, 9 keys, 1 instance each; notes 0; both top bar instances play it (0–250 ms); 0 px off at 2× for primary and secondary at 150 (hover) and 250 ms (pressed), and for the top bar against its instances switched to hover and pressed; against `design_render` primary 0 px, secondary 30 px at rest, at 150 and at 250 ms alike (its stroke's outer half) | renders `target/scenarios/MOA9/bar-{0,150,250}ms.png` (2400 × 112) and `primary-{150,250}ms.png` (176 × 69) looked at: at 0 ms Ask is white and New customer black; at 250 ms Ask is the pressed grey and New customer the pressed charcoal, both labels and icons a pixel lower |

## Friction log

- Missing before: everything (no operation computed keys from variants; MOA4's friction log asked for it).
- The study's hand-written pressed was 20 px off from float noise in Design's auto layout (the same box is
  34.589996 or 34.59 tall depending on the padding). Exact differences fix it for the transition; the noise itself
  is Design's (lead: worth a look in `auto_layout`, sums in a fixed order).
- `design_render` draws a stroke's outer half past the node's box and `composition_frame_render` cuts at the box,
  so the two never match on a stroked frame's corners (30 px on the secondary Button at 2×), animated or not. The
  script compares variants through the same renderer and checks `design_render` only for that known difference.
- A component reference `{"component": …, "variant": …}` (MOA4's friction) exists only inside this operation
  (`component` + `from`); other operations still name a variant by its layer path.
- App side (headless tests only, no person yet): the section writes the keys and the browser's one-step pick
  names each variant by what differs and writes it (`motion/transition_tests.rs`). The main's browser menu has
  Open and "Transition to variant ›" only; the frame's other rows in the Pencil menu (Rename, Composition
  settings, Add to queue, Send to Draft, Delete) are on frame tiles, not on mains yet.

## Inventory rows it touches (reference only)

`docs/motion-funciones.md` MO16.2, MO16.1, MO26 (tool `variant_transition`).
