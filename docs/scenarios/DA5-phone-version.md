# DA5 · The phone version of DA1

- **Who:** an agent over MCP, `fc-mcp` built from the branch under test.
- **Brief:** "now the phone version": DA1's *Customers* screen at 390 wide, same tokens, data and Geist weights,
  next to the desktop screen on the same board. A phone isn't a squeezed desktop: top bar with the menu and one
  add button, search, the four numbers in two rows, the customers as a list (name and email, amount and status).
- **Why it matters:** responsive variants are a daily design job, and the first place hand-placed layouts break.

## Targets

| Measure | Target |
|:--|:--|
| Calls | ≤ 10 |
| Sizes | fill / hug only: no fixed width on a frame or a text except the root's 390 (avatars and icons keep their own size) |
| Coordinates | 0 (the board places the new root) |
| `design_check` | 0 problems, light and dark |
| Looked at | render at scale 2, both modes |

## How to run it

```bash
cargo build -p fc-mcp
python3 scripts/scenarios/design_phone.py
```

DA1 is built first in a session that isn't counted. The counted session inserts the phone root (height `hug`,
it grows with its content like a scrolling screen), then the list, checks and renders in light and dark:
`target/scenarios/DA5/customers-phone.png`, `customers-phone-dark.png`, `result.json`.

Rebuild over copy: copying the desktop root and overriding props keeps the desktop's fixed table columns (260,
150, 130 px), which can't fit 390. The helpers of `design_customers.py` (text, icons, pills, tokens) are reused.

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|
| 2026-11-30 | `5f0b2af`+fix (`-dirty`) | passed | 8 calls, 135 nodes, 390 × 1020, 0 fixed widths, 0 problems light and dark | renders looked at |
| 2026-11-30 | `ba1fff3` | passed | 8 calls, 135 nodes, 0 fixed widths, 0 problems light and dark | clean build of the branch's last commit |

## Friction log

- First render: the summary cells were ~100 px tall with empty room under the numbers. A hairline with `height:
  "fill"` held its hugging row open at its own 100 px height. Fixed in `auto_layout/arrange.rs`: a child that fills
  across asks for no room across (only its minimum), as in Figma. DA1's desktop summary had the same gap.
- The title sits 6 px right of centre between a 20 px menu icon and a 32 px button (`space_between`). A real phone
  bar would centre it absolutely; fine for the target.
