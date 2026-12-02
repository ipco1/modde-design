# MOA13 · Markers and work area: mark the intro's end and the loop, play only the work area, render just the range between two markers

- **Who:** an agent over MCP (`fc-mcp` built from the branch under test, through `scripts/scenarios/mcp_session.py`);
  the app side (ruler, `B` / `N` / `*`, the queue row's range) is for a person (MOP1).
- **Brief:** a 640 × 360 *Notification* stage holds a toast with a bell. Someone else animated it in 2400 ms at
  30 fps: the toast fades and rises in (0–600 ms, the intro), the bell rings twice (600–1800 ms, the loop), the toast
  leaves (1800–2400 ms, the outro). Mark the intro's end and the loop's end by name, set the work area between them so
  playback loops only the bell, and render just that range: a GIF that loops seamlessly for a chat, and a Lottie file
  for the web.
- **Why it matters:** spec MO13.1 (markers), MO13.2 (work area) and MO23's per-item render range. Before this, a
  render was always the whole composition, and there was no way to name an instant. After Effects users mark beats
  and render the work area all day; a looping sticker or a hover loop is cut from a longer animation.

## Targets

| Measure | Target |
|:--|:--|
| Calls for the turn (the scene and its animation not counted) | ≤ 4 |
| Markers by name | both markers named in `marker_add`; the work area and both render ranges name them, never an id or a time |
| `timeline_read` | lists both markers at 600 and 1800 ms, the work area 600–1800 ms, and each queue item's range ("Between markers Intro end → Loop end") with its frame count |
| The render has exactly the frames between them | GIF: `ffprobe` counts 36 frames (1200 ms at 30 fps), 1.2 s, loops forever; its first frame is the intro's end and its last the frame before the loop's end (≤ 2 % of pixels off a PNG of the same instant, GIF palette) |
| Lottie | `ip` 0, `op` 36, 30 fps, `markers` `Intro end` at frame 0 and `Loop end` at frame 36 |
| Exactness (a check, not the turn) | a PNG sequence of the work area is 36 files, frame 1 = `composition_frame_render` at 600 ms and frame 36 = at 1766.7 ms, 0 pixels off; the frame before (566.7 ms) differs |
| Looked at | the GIF's frames 0, 6, 12, 35 and the whole composition at 300, 1000 and 2100 ms |

## API

A marker is composition data (`Composition::markers`, `fc_core::motion::markers`): `id`, `time_ms`, optional
`duration_ms` (a span), `name`, `color` (the timeline's six label colours), `note`, and `layer` for a layer marker.
A layer marker is stored in its layer's time, like keys, so moving the layer's bar moves it. A name that one marker
has names it in every tool; names may repeat (beats tapped with `*` have none), and a repeated name is refused as a
reference with "give its id".

The work area (`Composition::work_area`, a `TimeSpan`) is composition data too: every replica plays and renders the
same stretch. It is read clamped into the composition, so shortening the composition never leaves it past the end.
Playing inside it is the app's view state.

A render queue item carries its `range` (`RenderItem::range`): `whole` (default, the old behaviour), `work_area`,
`{"markers": {"from": id, "to": id}}` (kept by id, so it follows the markers when they move; a deleted marker is
reported, not rendered) or `{"custom": {"start_ms", "end_ms"}}`. It resolves to a span when the render starts.

Five operations of `motion_apply`, each also a tool: `marker_add`, `marker_update`, `marker_delete`,
`work_area_set`, `render_queue_update`. `render_queue_add` and `composition_export` take `range`.

```json
{"name": "motion_apply", "arguments": {"board": B, "ops": [
  {"op": "marker_add", "name": "Intro end", "time_ms": 600},
  {"op": "marker_add", "name": "Loop end", "time_ms": 1800, "color": "purple"},
  {"op": "work_area_set", "from_marker": "Intro end", "to_marker": "Loop end"},
  {"op": "render_queue_add", "format": "gif", "range": {"from_marker": "Intro end", "to_marker": "Loop end"}},
  {"op": "render_queue_add", "format": "lottie", "range": {"from_marker": "Intro end", "to_marker": "Loop end"}}]}}
{"name": "render_queue_render", "arguments": {"board": B}}
{"name": "history_checkpoint", "arguments": {}}
```

Decisions (my judgment where no source says):

- **A range is a cut of the timeline:** one frame per frame of the composition's fps from the range's start, up to
  but not including its end; the end frame too only when the composition plays once, and a ping-pong comes back.
  This is the same rule the whole composition already had (`frame_times`), so `whole` renders exactly as before and
  a looping GIF of a range doesn't show its first frame twice. "The frames between the markers" is then
  `round(span × fps)`: 36 here.
- **`work_area_set` follows After Effects' B and N:** a start past the end moves the end to the composition's end; an
  end before the start moves the start to 0. It also takes two markers (`from_marker`, `to_marker`), a span marker
  (`marker`) or `clear`.
- **Lottie:** a range is the file's frames 0 to its length (the file starts at the range's start); the composition
  markers inside it become Lottie `markers` (`cm` name, `tm` frame, `dr` duration in frames), which lottie-web
  plays by name (`playSegments`, `goToAndPlay`). Layer markers are not written (Lottie has none).
- Marker ids come from the command when the caller gives one (`id`), else the next free one in the composition
  (sync rule 8.3); `marker_add` returns the id in `parts`.
- The ops' names are the spec's (MO26: `marker_add`, `marker_update`, `marker_delete`, `work_area_set`,
  `render_queue_update`).

## App (pen frame `Motion · MOA13`, `SKM9w`; exports `docs/design/interfaz/pantallas/motion/MOA13-*.png`)

- The time ruler draws the work area bar with its two handles (drag them, drag the bar to move both), shades the time
  outside it, and draws the composition markers as flags (a span draws its length under the ticks). A marker drags
  in time; a double-click opens its popover (name, time, duration, colour, note, Delete marker); right-click gives
  the marker menu (Edit marker…, Work area to this span, Work area from here / to here, Delete marker); right-click
  on the ruler gives Add marker (`*`), Work area start here (`B`), end here (`N`), Clear work area.
- Layer markers sit on their layer's bar; the layer row's menu has Add layer marker.
- `B` / `N` set the work area's start and end at the playhead. `*` (the numeric keypad's, or Shift+8 on a US
  keyboard: it is read as typed text) adds a marker at the playhead, also while playing: on the selected layer's bar
  when a layer is selected, else on the ruler, as in After Effects. Shift+Home / Shift+End go to the work area's ends;
  J and K stop on markers and the work area's ends too; Delete removes the selected marker when no key is selected.
  Play stays inside the work area and loops there (MO5.1.1); from a playhead outside it, play starts at its start.
- The range menu shows the pen's Between markers submenu inline, as two lists (From, To) in the same menu
  (`ponytail:` in `render.rs`): the shared menu widget has no submenu yet.
- Not built (P1/P2 in the spec): Shift+0–9 numbered markers, snapping keys and bars to markers (MO13.3), locking the
  work area (MO13.2.3), trimming the composition to it (MO13.2.4).
- A render queue row shows its range in Render settings; clicking it opens the range menu (Whole composition, Work
  area, Between markers ▸ From / To), which sends `render_queue_update`.

## How to run it

```bash
CARGO_TARGET_DIR=/home/longrun/.t3/projects/kiroween1/target nice -n 10 cargo build -j 8 -p fc-mcp
cp /home/longrun/.t3/projects/kiroween1/target/debug/fc-mcp /tmp/fc-mcp-moa13
FC_MCP=/tmp/fc-mcp-moa13 CARGO_TARGET_DIR=/home/longrun/.t3/projects/kiroween1/target \
  python3 scripts/scenarios/motion_markers.py
```

It needs `ffmpeg`, `ffprobe` and `numpy`. Renders and `result.json` go to `target/scenarios/MOA13/`.

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|
| 2026-12-01 | `1ccbb8a` (branch `feat/motion-moa13`, final) | passed | the same numbers | all MOA1–MOA7 scripts pass on the same binary |
| 2026-12-01 | `6024ebb` (branch `feat/motion-moa13`, app side built) | passed | the same numbers as on `1c1b36e` | MOA1, MOA2, MOA3, MOA4, MOA5, MOA6 and MOA7 scripts pass on the same binary; `cargo test --workspace` and clippy clean |
| 2026-12-01 | `1c1b36e` (branch `feat/motion-moa13`) | passed | turn 3 calls; markers and ranges by name only; GIF 36 frames, 1.2 s, loops forever, first and last frames 0 % off the PNGs; Lottie 0–36 at 30 fps, markers `Intro end` 0 and `Loop end` 36, 25 KB; work-area PNG sequence 36 files, 0 pixels off the viewer at 600 and 1766.7 ms, the 566.7 ms frame 0.7 % off the first | looked at GIF frames 0, 6, 12, 35 (bell upright, swung right at 800 ms, upright) and the whole composition at 300, 1000, 2100 ms (intro, in place, outro) |

## Friction log

- The study (today's tools, before this work): `marker_add` was refused (unknown operation), but `composition_update`
  with a `work_area` field and `composition_export` with a `range` field both *succeeded*: serde drops unknown fields,
  so the export silently rendered all 72 frames. An agent that guesses a field name gets no warning. Not fixed here
  (it would touch every args struct); worth `deny_unknown_fields` on the Motion args (request for the lead).
- The shared `target/`: the `fc-mcp` build script's output is shared between worktrees (cargo's metadata doesn't
  include the checkout path), so a build after another worktree's kept its commit and the runner refused the binary as
  stale. Touching `crates/fc-mcp/build.rs` made it run again.

## Study

With today's tools (fc-mcp at `50eda20`, a throwaway project under `/tmp`): there is no way to name an instant, no
work area, and a render is always the whole composition. The workaround is destructive: move every key back 600 ms
(`keys_move`), shorten the composition to 1200 ms, export, then undo, about 5 calls, and the markers exist nowhere
afterwards.

How the tools that do it well handle it:

- **After Effects:** composition markers on the time ruler and layer markers on layer bars, each with a name
  (comment), duration, colour (label) and more; `*` on the numeric keypad adds one at the current time, also during
  preview; Shift+0–9 numbered markers. The work area is the bar over the ruler, `B` / `N` set its ends, preview
  plays only it, and Render Settings' Time Span is "Work Area Only", "Length of Comp" or custom. No marker-to-marker
  span in the render queue; people set the work area to two markers first. Markers export to Lottie through
  Bodymovin as `markers` (`cm`, `tm`, `dr`).
- **Rive:** timeline events and work area ("work area" start / end handles on the timeline) per animation; loops are
  a property of each animation; exports carry named events.
- **Figma (Motion):** no markers; the timeline loops the whole animation.

So the shape follows After Effects (markers with duration and label, the work area bar with B and N), adds the
range between two markers to the render queue item itself (the brief's MO23 render range), and writes markers into
Lottie as Bodymovin does.

## Inventory rows it touches (reference only)

MO13.1, MO13.2, MO22.1, MO23.2, MO5.1.1, MO5.2 (Shift+Home / Shift+End, J / K), MO26 (`marker_add`, `marker_update`,
`marker_delete`, `work_area_set`, `render_queue_update`).
