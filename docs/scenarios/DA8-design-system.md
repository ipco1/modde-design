# DA8 · A small design system, then DA1's top bar from it

- **Who:** an agent over MCP (`fc-mcp` built from the branch under test).
- **Brief:** set up a small system for the *Customers* store admin: colour and number tokens in two collections
  (`primitives` with one mode; `semantic` with light and dark, aliasing the primitives), a text style scale
  (display, title, body, label, caption), icon components, a `Button` component set (type primary/secondary ×
  state default/hover/disabled) with properties (label text, icon on/off, icon swap) and an `Input` set (state
  default/focus) with properties (placeholder, icon on/off). Then build DA1's top bar (crumbs, search, Ask, New
  customer) from it: instances only.
- **Why it matters:** this is what a designer does before the second screen. Figma (variants, component properties,
  text styles, collections with modes and aliases) and Pencil (themed variables, reusable nodes) are the models.

## Targets

| Measure | Target |
|:--|:--|
| Calls for the system | ≤ 8 |
| Calls for the bar | ≤ 3 |
| Controls in the bar | instances only, no detached copies |
| `design_check` | 0 |
| Looked at | `design_render` PNGs under `target/scenarios/DA8/` |

## How to run it

```bash
cargo build -p fc-mcp
python3 scripts/scenarios/design_system.py
```

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|
| 2026-11-30 | `8e91eee` | passed | system 6 calls (36 nodes: 4 icon components, 6 Button variants, 2 Input variants in one page frame); bar 3 calls, 3 instances (Input with its placeholder property, Button secondary with the icon swapped to `sparkle`, Button primary); `design_check` 0 and 0 | renders `1-system.png`, `2-bar.png` looked at |

## Friction log

- First run: the two sets inserted on the board without a position overlapped once they hugged their variants
  (free placement happens at insert, before the size is known). Putting the system in one page frame with auto
  layout is the better build anyway.
- First run: the icons inside the icon components were clipped: a new frame without auto layout, placed by its
  parent's layout, left its content behind (reflow only moved content of frames that existed before the command).
  Fixed in `auto_layout/reflow.rs`.
- An instance can name a component set (it shows the first variant, `variant` picks another) and an instance-swap
  property can name a main by `"@key"` made in the same call; without those the bar needed a read for ids.

## Study

Figma: a component set holds variants named `prop=value, prop=value`; component properties (boolean, text, instance
swap) are defined on the set and set per instance; text styles are separate from variables; variable collections
each have their own modes, aliases follow the mode of the alias target's collection, and a frame's mode applies per
collection. Frankencanvas follows that model: `component_set` / `component` nodes with `variant` and
`property_definitions`, `instance` with `variant` and `properties`, `variables_set` with `collections`,
`mode_renames`, `text_styles`, aliases as `"$name"`.

## Inventory rows it touches (reference only)

`docs/design-gap.md` G4 (swap), G7 (variants), G8 (component properties), H1 (text styles), H2 (variables),
H3 (modes), H4 (applying variables).
