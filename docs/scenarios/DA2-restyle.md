# DA2 · Restyle: the same screen in dark mode, then a new brand accent

- **Who:** an agent over MCP (`fc-mcp` built from the branch under test).
- **Brief:** take DA1's *Customers* screen (built by `scripts/scenarios/customers_screen.py`, rows as instances) and
  show it in dark mode, then give the brand (the primary action and the logo) a violet in both modes. No node is
  edited by hand: the screen's mode and the tokens do it.
- **Why it matters:** a design system earns its keep the first time the client says "dark mode" or "make it ours".
  The first try (2026-11-27) found four contrast problems in dark mode, all from the guide's `fg3` token.

## Targets

| Measure | Target |
|:--|:--|
| Calls for the restyle | ≤ 3 |
| `design_check` | 0 problems in dark, 0 after the accent, 0 back in light |
| Looked at | `design_render` PNG under `target/scenarios/DA2/` |

## How to run it

```bash
cargo build -p fc-mcp
python3 scripts/scenarios/design_restyle.py
```

It first rebuilds the screen with the guide's own `fg3` (`#A8A29E` light, `#57534E` dark) to show the finding, then
runs the restyle on the fixed tokens: `design_apply` `update` `mode: "dark"` on the screen (its answer checks the
screen), `variables_set` for `brand` / `on-brand`, `design_render` (its answer carries `design_check`'s problems).

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|
| 2026-11-27 | `92d729c` | failing | dark mode: 4 contrast problems | `fg3` dark `#57534E` on `#141414` is 2.4:1 |
| 2026-11-30 | `8e91eee` | passed | 3 calls; 0 problems dark, 0 dark + brand, 0 light + brand; the guide's `fg3` still shows 7 contrast problems (the check is right) | renders `1-dark-brand.png`, `2-light-brand.png` looked at |

## Friction log

- `design_check` was right: the guide's hint colour fails WCAG AA as text in both modes (2.4:1). The scenario's
  tokens use `#736D68` light (4.6:1 on `muted`) and `#8A847E` dark (4.6:1 on `muted`); `designv2.md` is the
  owner's and stays as it is.
- The dark run also caught a real bug in the screen builder: the `Main` column had no fill, so the page head sat on
  a white frame in dark mode. Fixed in the builder (`fill: "$bg"`).
- A restyle in three calls needed two small tool changes: `design_apply` now checks the nodes an `update` touched
  (before, only created ones), and `design_render` answers with the problems of what it rendered.

## Inventory rows it touches (reference only)

`docs/design-gap.md` H3 (modes and themes), H4 (applying variables).
