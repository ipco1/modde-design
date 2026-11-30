# DA7 · Design from the mood board

- **Who:** an agent over MCP (`fc-mcp` built from the branch under test).
- **Brief:** the user has a Draft mood board for a haunted-house tour (five swatches, four pictures, a font card).
  Make a landing page in a new design space from it: the board's colours become variables (raw colours plus page,
  text and accent roles that alias them), its font a string variable the texts use, and its pictures the page's
  gallery, by asset reference (no copies, no re-import).
- **Why it matters:** the mood board comes first (owner, 2026-11-22). Design has to start from it, not from a blank
  frame: this is the bridge between the two modes.

## Targets

| Measure | Target |
|:--|:--|
| Calls (after the mood board exists) | ≤ 6 |
| Images | every image node uses an asset of the mood board |
| `design_check` | 0 |
| Looked at | `design_render` PNG under `target/scenarios/DA7/` |

## How to run it

```bash
cargo build -p fc-mcp
python3 scripts/scenarios/design_from_moodboard.py
```

The setup (the user's mood board: `media_import` of four demo pictures, `swatch_create`, a font card) is not
counted. The agent's calls: `moodboard_read`, `board_create` (Design), `variables_set`, `design_apply`,
`design_render`.

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|
| 2026-11-30 | `8e91eee` | passed | 5 calls; 5 colours, 4 images, 1 font read; 4 image nodes, all the board's assets; texts in `$font-display`; `design_check` 0 | render `1-landing.png` looked at |

## Friction log

- First run: the gallery (four pictures at 220 px high) was wider than the page and `design_check` said so. A wrap
  layout fits any number of pictures, but then the page hugged the gallery as if each picture were on its own row:
  reflow didn't lay a wrap frame out again after `fill` gave it its width. Fixed in `auto_layout/reflow.rs`.
- Image nodes stretch to their box (`preserveAspectRatio="none"`), so the agent keeps the aspect from the read's card
  sizes. A cover/fit mode on image nodes would remove that arithmetic.
- The swatch names ("Night plum") come back as variable names (`night-plum`), so nothing is renamed by hand.

## Inventory rows it touches (reference only)

`docs/design-gap.md` H2 (variables), D10 (images); Draft swatches and font cards (DR5.11, DR5.12).
