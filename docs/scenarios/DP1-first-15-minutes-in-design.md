# DP1 · First 15 minutes in Design

- **Who:** the owner or Sebastian, in the app built from `main` (`cargo run --release -- /tmp/fc-dp1`).
- **Brief:** with no help and no docs, open a design space from a Draft board and build a product card: a frame with
  vertical auto layout and padding, an image, a title and a price in two weights, an icon button, the card's colour
  from a variable, then switch the frame to dark mode. Export it as SVG.
- **Why it matters:** nobody has used Design by hand yet. Agents can't click; this is the only check of the
  experience.

## Targets

| Measure | Target |
|:--|:--|
| Time | ≤ 15 min |
| Blockers (had to give up on a step) | 0 |
| "How do I…?" moments | ≤ 3 |
| Friction log | written, one line each |

## Checklist

1. From a Draft board: toolbar → Design space → Open in Design.
2. Frame tool: a 360×480 frame. Name it.
3. Shift+A auto layout; vertical; gap 12; padding 16.
4. Image into the frame (drag a file, or the Image tool); fill width.
5. Two texts: title (semibold 18), price (regular 14). Click to type.
6. Icon button: Icon from the Shapes menu, search "heart".
7. Variables window: a colour `card` with light and dark values; bind the frame's fill to it.
8. Frame mode: dark. Check it in the canvas.
9. Select the frame → Export as SVG.
10. Undo everything step by step, then redo.

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|

## Friction log
