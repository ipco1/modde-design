# Frankencanvas v3: the whole workspace

Pencil: `kiroween thing.pen` → `T0uGix` "Frankencanvas · v3 · Workspace (4320×2700, 3× v2, 1:1)" at x 3300, y 0.
Export: `docs/design/frankencanvas-v3.png` (1:1), preview `frankencanvas-v3-preview.png`.
v2 frames (`qRWlK`, `gdhY3`) and the user's `Nufg1` are untouched.

Inputs: `isaac-dsgn.md` (§0, §2.3, §6, §16, §17), `docs/research/milanote.md`, `storyflow.md` (StoryFlow Editor),
`pen.md`, `storyflow-so/storyflow-so.md`, and the v2 brief.

## Size

"Triple the size" was read as **3× each side (4320×2700) at 1:1**. isaac-dsgn §0.13 says never scale the source. The
islands therefore keep their v2 pixel sizes, and the extra room goes to the board. That room now holds one complete
project at 100% zoom instead of a cropped corner of it.
If the intent was a 3× *zoomed* copy of v2 (same layout, everything bigger), that is a separate presentation copy.

## What changed from v2, and where it came from

| Change | Source |
|:--|:--|
| Board split into three **sections** (Mood board · Story · Screens) with a label tab | Figma sections (pen.md); a big canvas needs zones |
| **Walls** with a grey accent bar, a count, and cards inside | storyflow-so.md §2 (Walls), milanote.md (columns) |
| **Tag pills**, file card, link card with preview, character cards, swatches with hex | milanote.md object model, storyflow-so.md §4 |
| **To-do** with due chip + assignee chip, nested-board card with thumbnail | storyflow-so.md §5.5, milanote.md (nested boards) |
| 7-scene story with **speaker**, `if` / `set` pills, **ending** rows, a Variables card, a Routes card | storyflow.md (StoryFlow Editor: variables, conditions, playtest) |
| **Story check**: "The Cellar can't be reached" + amber badge on the node + one-click fix | StoryFlow's debugger idea, applied to the sample graph (the check is real: `has_key` is only set on a path that never reaches The Hall) |
| One **bound screen per scene** (360×640), endings get a title card + Play again | v2 "stitch" (frame ↔ scene) carried through the whole story |
| Choice button **component set** with Default / Hover / Pressed / Locked and its props mapped to story data | pen.md (components, variants) |
| **Pen tool in progress**: anchors, bezier handles, first-point close target, hint | pen.md §9 (pen tool is MVP) |
| **Trailer** strip: one route played as frames + Export GIF | the "Export the trailer GIF" to-do; Motion organ |
| **Assist** panel with prompt + context chips, step cards, "14 board changes · Show · Undo" | storyflow-so.md §5.3 and §7 (best pattern in the product) |
| Live **cursors with name pills**, an "Elin editing" outline, a comment thread | storyflow-so.md §5.6 |
| Inspector and timeline now describe the selected screen (The Hall, Float 2.0 s) | v2 shell |

Chrome stays grey with one blue accent (isaac-dsgn §6.2). Colour is used only for these:
- content (photos, swatches, the game screens)
- people (cursor colours)
- meaning: `if` amber, `set` green, unreachable amber, components violet

## Invented: flag before building

- All sample content: the story, the characters (Elsie, Dr. Vale), the variables, the to-dos, the people (Maya, Theo, Elin, Sam), the comment. The photos are stock.
- The **Assist panel**. None of the requirements included AI. This one is my decision, and the design works without it: (A) keep it as a right-side tab, (B) remove it.
- Story check copy and the "Add Garden → Hall" fix.
- The trailer as a route player + GIF export.
- Collaboration needs a backend. The hackathon build would show it only as a mock.

## Verified

- I exported the frame at 1:1 and read it in crops.
- I re-ran the layout check and it reports no problems.
- I checked the story wires by scanning pixels: source and target ports now line up with their choice rows.

## Not verified

- Contrast of the `if`/`set` pills and of the 11 px grey text. I chose those colours by eye and did not measure them.
- The ghost icon inside The Hall's image is hidden by the photo. The motion path and the "Float · 2.0 s" tag still read.
- There is no skeleton state or motion prototype yet.
