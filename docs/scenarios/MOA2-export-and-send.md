# MOA2 · Export it: MP4 and GIF of the composition, and send it to Draft as a playing card

- **Who:** an agent over MCP (`fc-mcp` built from the branch under test, through `scripts/scenarios/mcp_session.py`).
- **Brief:** take MOA1's animated *Customers* screen (DA1 built by `scripts/scenarios/customers_screen.py`, animated
  with MOA1's `motion_apply`), export it as an MP4 and a GIF, and put it on the project's Draft board as a card that
  plays the animation in a loop.
- **Why it matters:** the end of the Motion demo: the agent's animation leaves the app as files that play anywhere,
  and shows on the mood board next to the references it came from (spec MO22, MO23, MO28).

## Targets

| Measure | Target |
|:--|:--|
| Calls for the turn (DA1's build and MOA1's animation not counted) | ≤ 3 |
| The files play | `ffprobe` reads both: the MP4 is H.264 at the frame's size with the composition's length and frame count; the GIF has several frames and loops forever |
| The Draft card | exists on the project board, is a `FramePreview` of the composition's frame, and loops (it is animated and the composition repeats) |

## How to run it

```bash
cargo build -p fc-mcp
python3 scripts/scenarios/motion_export.py
```

The turn the script plays:

```json
{"name": "composition_export", "arguments": {"board": B, "formats": ["mp4", "gif"], "save_to": ".../target/scenarios/MOA2"}}
{"name": "frame_send_to_draft", "arguments": {"board": B, "frame": "@screen"}}
{"name": "history_checkpoint", "arguments": {}}
```

After the turn the script reads the Draft board and the composition and runs `ffprobe` on both files; those calls
are not part of the turn.

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|
| 2026-12-01 | `3028e04` (branch `feat/motion-app`) | passed | turn 3 calls; MP4 h264 1440 × 1024, 60 frames, 2.0 s, 132 KB; GIF 1440 × 1024, 60 frames, 2.0 s, loops forever, 470 KB; render 31.7 s for both (dev build); card `FramePreview {board 2, frame 1}` on the project board, `is_animated`, repeat `loop` | files `target/scenarios/MOA2/Customers.mp4`, `Customers.gif`, `result.json`; a frame at 0.4 s of each looked at (`mid.png`, `mid-gif.png`): the sidebar sliding in, the first card fading in, the rest still hidden |

## Friction log

- The render is the slow part: 60 frames of a 467-node screen at 1440 × 1024 took 31.7 s in a dev build (the SVG
  export and resvg per frame, both formats drawn from the same frames). A release build should be several times
  faster; not measured (no release builds on this machine for now).
- `save_to` is a folder; without it the files go to `<project>/renders/` and are named after the composition
  (`Customers.mp4`). An existing file of the same name is replaced.
- The GIF plays at 30 fps at most (GIF delays are hundredths of a second); this composition is 30 fps anyway.

## Inventory rows it touches (reference only)

`docs/motion-funciones.md` MO6.1, MO22.1–MO22.4, MO22.6, MO23.1–MO23.5 (queue in the board, render on a copy,
states in the app), MO28 (§28.2, the Draft card), MO26 (`composition_export`, `render_queue_*`,
`frame_send_to_draft`).
