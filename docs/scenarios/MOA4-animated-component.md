# MOA4 · Animated component: the Button's hover plays in every instance

- **Who:** an agent over MCP (`fc-mcp` built from the branch under test, through `scripts/scenarios/mcp_session.py`).
- **Brief:** DA8's design system (built by `scripts/scenarios/design_system.py`'s functions: tokens, the `Button` set
  of primary/secondary × default/hover/disabled, the Customers top bar made of instances). The Button gets an
  animated hover: its fill goes to its hover token (`$ink` → `$ink-hover` for primary, `$surface` → `$muted` for
  secondary) and it scales 1 → 1.03, in 150 ms, ease out. Every instance plays it, with no key copied onto an
  instance. The top bar is animated as a composition where *Ask* plays its hover 300 ms after *New customer* (an
  instance's own timing). Then the main's timing changes from 150 to 250 ms and every instance follows.
- **Why it matters:** components are how a design system scales (DA4, DA8); an animation that lives on the main and
  reaches every instance is the same promise in Motion (spec MO16.1, 1.3 "Componentes").

## The model (decided before building, 2026-12-01)

- **Where the animation lives:** a composition on the **main component** (`composition_create` with a main as the
  `frame`; a main inside a set is allowed, unlike other nested frames). Its layers are the main's own nodes, keyed
  by their ids like any composition. A main's composition plays **once** by default (a hover that loops would
  flicker).
- **How instances get it:** nothing is copied. When a composition is evaluated (`frame_at`, `pose_at`, the viewer's
  posed board, renders, video export), every instance inside its frame, at any depth, plays its main's
  composition: each main layer is mapped to the instance's mirror of that node through the mirror's `source` (the
  part ids the existing sync keeps stable; the main itself maps to the instance). The instance shows the variant
  it follows, so each variant main can carry its own animation (MO16.2's "transition between variants" is not
  computed: the agent writes the keys).
- **An instance's own timing (MO16.1):** the instance's layer in the host composition. Its `offset_ms` (moving its
  bar, `layer_timing_update` `shift_ms`) starts the inherited animation that much later; `component_duration_ms`
  (`layer_timing_update`) stretches it to its own length. Without them the instance follows the main, so changing
  the main changes every instance. Keys the host puts on an instance's nodes are laid over the inherited ones (the
  host's fill wins; moves, scales and fades compose), which is MO16.1.1's key override without key paths.
- **What "hover" means without interactivity:** the main's composition is a *named animation* ("Hover") that every
  instance plays in the composition that holds it, from that composition's start plus the instance's offset. When
  the state machine arrives (MO20, P2) a pointer-enter will play the same composition; nothing in the model
  changes. Chosen over a variant transition because it needs no interactivity and no new kind of data: a
  composition is already what Motion knows how to edit, read and render.
- **The hover token:** fill keys take a colour variable (`"$ink-hover"`), resolved in the main's mode when set and
  again whenever variables change (the same pass that resolves bound Design values).

## Targets

| Measure | Target |
|:--|:--|
| Calls for the turn (DA8's build not counted) | ≤ 4: animate + look, change the timing + look |
| Copied keys | 0: the host composition holds 0 keys; the instances' layers have no tracks |
| Every instance plays it | `timeline_read` of the top bar lists both Button instances as playing their main's *Hover* |
| The hover | at 150 ms *New customer*'s fill is `$ink-hover` (#3F3B37) and its box is ~3 % wider; *Ask* (offset 300 ms) is still at rest; at 450 ms *Ask*'s fill is `$muted` (#F4F4F2) |
| The main's timing change | after 150 → 250 ms on the mains, at 150 ms *New customer* is between `$ink` and `$ink-hover`, at 250 ms it is `$ink-hover`; *Ask* reaches `$muted` at 550 ms (300 + 250) |
| Looked at | `composition_frame_render` PNGs of the top bar under `target/scenarios/MOA4/`, both instances in each |

## How to run it

```bash
nice -n 19 cargo build -p fc-mcp -j 4
python3 scripts/scenarios/motion_component.py
```

The turn the script plays (abridged):

```json
{"name": "motion_apply", "arguments": {"board": B, "ops": [
  {"op": "composition_create", "frame": "Button/state=default, type=primary", "name": "Hover", "duration_ms": 150},
  {"op": "keys_set", "nodes": ["Button/state=default, type=primary"], "property": "fill",
   "keys": [{"time_ms": 0, "value": "$ink", "easing": "ease_out"}, {"time_ms": 150, "value": "$ink-hover"}]},
  {"op": "keys_set", "nodes": ["Button/state=default, type=primary"], "property": "scale",
   "keys": [{"time_ms": 0, "value": 1, "easing": "ease_out"}, {"time_ms": 150, "value": 1.03}]},
  "... the same for state=default, type=secondary ($surface → $muted) ...",
  {"op": "composition_create", "frame": "Top bar", "duration_ms": 600},
  {"op": "layer_timing_update", "nodes": ["@ask"], "shift_ms": 300}]}}
{"name": "composition_frame_render", "arguments": {"board": B, "composition": "Top bar", "time_ms": [0, 75, 150, 450], "scale": 2}}
{"name": "motion_apply", "arguments": {"board": B, "ops": [
  {"op": "keys_scale", "composition": "Button/state=default, type=primary", "nodes": ["Button/state=default, type=primary"], "duration_ms": 250},
  {"op": "composition_update", "duration_ms": 250}, "... the same for the secondary main ..."]}}
{"name": "composition_frame_render", "arguments": {"board": B, "composition": "Top bar", "time_ms": [150, 250, 450, 550], "scale": 2}}
```

No `history_checkpoint` in the turn: the budget is four calls, and each `motion_apply` is one undo step already.

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|
| 2026-12-01 | `84f536c` (branch `feat/motion-34`) | passed | same numbers as below; instances in another mode play its colours (core tests); the app edits an instance's start and length (headless test) | re-run after the fixes from the friction log |
| 2026-12-01 | `78647a5` (branch `feat/motion-34`) | passed | turn 4 calls (`motion_apply`, `composition_frame_render`, `motion_apply`, `composition_frame_render`); setup 5 calls; top bar composition 0 keys; 2 instances listed playing *Hover* (New customer 0–150 ms, Ask 300–450 ms); sampled at 2×: 0 ms New #0C0A09 / Ask #FFFFFF, 75 ms New #2F2C28, 150 ms New #3F3B37 and 1 px left of its box already #3F3B37 (the 3 % grow) / Ask #FFFFFF, 450 ms Ask #F4F4F2; after 150 → 250 ms: 150 ms New #34302D (halfway), 250 ms #3F3B37, 450 ms Ask #F6F6F5, 550 ms Ask #F4F4F2; both mains 250 ms, 1 instance each | renders `target/scenarios/MOA4/bar-150ms-main-{0,75,150,450}ms.png` and `bar-250ms-main-{150,250,450,550}ms.png` (2400 × 112) looked at: at 0 ms both buttons as designed; at 450 ms New customer is the lighter ink and a little wider, Ask is grey and a little wider |

## Friction log

- Missing before this scenario: a composition could only sit on a top-level frame (a variant main sits inside its
  set), instances knew nothing of their main's composition, and fill keys refused `$variables`. All three were
  added (`motion/target.rs`, `motion/instances.rs`, `motion/variables.rs`); `keys_scale` came from MOA3.
- The Button's hover had to be written once per variant (primary and secondary default): each variant main is its
  own component. A "transition to the hover variant" operation (MO16.2) would compute the fill keys from the hover
  variant's tokens in one operation; not built.
- Naming a variant by path reads `"Button/state=default, type=primary"`, the layer name Design gives a variant.
  It works, but a `{"component": "Button", "variant": {...}}` reference would read better for agents.
- A fill key resolved its variable in the main's mode, so an instance inside a dark-mode frame played the light
  colours. Fixed after the first pass: a main's composition keeps the colours its instances in other modes play
  (`Composition::instance_colors`, written by `motion/variables.rs` with the keys' own colours), and an inherited
  key takes them (`motion/instances.rs`). Core tests `an_instance_in_another_mode_plays_its_variables_in_that_mode`
  and `an_instance_moved_into_another_mode_follows_on_the_next_command`.
- App side (headless test only, no person yet): the browser lists the board's mains under *Components* (open one
  to edit its animation), an instance's row in another composition shows a component mark and a hollow strip with
  the main's keys, the properties panel says what it plays, and dragging the instance's bar delays its animation.
  Added after the first pass: the properties panel's *Component animation* section edits the instance's own start
  (Starts at, on the frame grid) and length (Length, `component_duration_ms`), and "Use the main's … ms" clears it.

## Inventory rows it touches (reference only)

`docs/motion-funciones.md` MO16.1, MO16.1.1 (by host keys), 1.3 "Componentes", MO1.2 (a composition on a main),
MO8.4.1 (an instance's bar), MO26.
