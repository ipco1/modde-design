# MA1 · "Build me a mood board about X" from Kiro

- **Who:** Kiro CLI over ACP with `--agent frankencanvas` (`.kiro/agents/frankencanvas.json`), live with the app open,
  on a fresh project.
- **Brief:** "Build me a mood board for a short horror film set in a 1920s lighthouse: references, a palette, a few
  notes on mood and sound." The agent searches the image bank, adds credited images, extracts a palette, writes notes,
  lays everything out in masonry walls, and checks the result.
- **Why it matters:** it is the demo and most of the "technological implementation" score.

## Targets

| Measure | Target |
|:--|:--|
| Calls | ≤ 15 |
| Images | ≥ 12, every one with author, source and licence |
| Layout | walls in masonry, no overlaps, no hand coordinates |
| Undo | the whole turn in one step |
| Looked at | a render of the board reviewed by the agent before it answers |

## How to run it

First run it for real and write the study below (calls, errors, where it got stuck, compared with Milanote and
Storyflow's agent). Then the script `scripts/scenarios/moodboard_from_kiro.py` for the offline part.

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|

## Study

Not run yet. Known gaps before running: `design_render` skips most Draft cards, so the agent can't see a mood board;
no batch create for Draft boards (one `image_bank_add` per image).
