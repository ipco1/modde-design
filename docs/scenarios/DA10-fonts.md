# DA10 · Fonts travel with the project

- **Who:** an agent over MCP (`fc-mcp` built from the branch under test).
- **Brief:** make a tour card for the haunted-manor project: the title and body in Playfair Display (a Google Fonts
  family nobody installed), the caption in a font installed on this computer. The agent only names the families.
  Then the user copies the project folder elsewhere (another computer, a backup), and the card must look the same
  there, without network and without this computer's font cache.
- **Why it matters:** the owner (2026-11-30): "the app must come with fonts: every normal font the user has
  installed on Windows/Linux/macOS, plus Google Fonts." A mood board's font is only useful if the screen made from
  it still shows that font when the project moves.

## Targets

| Measure | Target |
|:--|:--|
| Calls (after `project_create`) | ≤ 6 |
| Font work the agent does by hand (downloads, copies, embed calls) | 0: naming the family in `design_apply` is enough |
| Families carried by the copied project | both, every face with its file in `assets/` |
| Renders | the copy's PNG identical to the original's |
| `design_check` (missing fonts) | 0 in the original and in the copy |
| Looked at | `target/scenarios/DA10/1-original.png` and `2-copy.png` |

## How to run it

```bash
nice -n 19 cargo build -j 4 -p fc-mcp
python3 scripts/scenarios/design_fonts.py
```

The agent's calls: `font_search` (an installed family that isn't on Google Fonts; `DejaVu Serif` when the machine
has it), `board_create` (Design), `design_apply`, `design_render`. The copy is rendered by a fresh server, offline,
with `XDG_CACHE_HOME` pointed at an empty folder: `design_render`.

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|
| 2026-11-30 | `4f40c0d` (branch `feat/fonts`) | passed | same numbers on the final branch: 5 calls, 1.2 s, renders identical, 0 problems | re-run after the app work |
| 2026-11-30 | `300f1a2` (branch `feat/fonts`) | passed | 5 calls; `design_apply` 1.2 s with the Playfair download (400 and 700, empty cache); Playfair Display 2 faces and DejaVu Serif 1 face carried; renders byte-identical; 0 problems | offline mode only (no app run); renders looked at |

## Friction log

- Text nodes in `design_apply` have no italic field (`text_typography` sets it), so the card has no italic line.
- The family must be written as the font names itself ("Playfair Display"): resvg matches family names exactly,
  so "playfair display" downloads and copies the font but the PNG draws it in Inter. `font_search` gives the exact
  name.

## Inventory rows it touches (reference only)

DR5.12 (fonts), `docs/design-gap.md` E3 (typefaces).
