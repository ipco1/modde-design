# MOA7 · Export for the web: Lottie and WebM with transparency

- **Who:** an agent over MCP (`fc-mcp` built from the branch under test, through `scripts/scenarios/mcp_session.py`).
- **Brief:** take MOA1's animated *Customers* screen (DA1 built by `scripts/scenarios/customers_screen.py`, animated
  with MOA1's `ENTRANCE`), make it see-through so a web page shows behind it, and export it as a WebM with an alpha
  channel and as a Lottie file. Both must play in a browser.
- **Why it matters:** the web formats of spec MO22.4 (WebM VP9 and Lottie, both "with transparency"), and the
  compatibility warnings of MO22.4.1. A landing page can drop the animation over its own background, as video
  (WebM) or as vectors that stay sharp at any size (Lottie, lottie-web or any other player).

## Targets

| Measure | Target |
|:--|:--|
| Calls for the turn (DA1's build and MOA1's animation not counted) | ≤ 3 |
| Transparency | composition `background: null` and the frames that fill the screen without fill (`fill: "none"`): those pixels have alpha 0 in the files |
| WebM | `ffprobe`: VP9, `alpha_mode` 1, 1440 × 1024, 60 frames, 2.0 s; frame 30 decoded with libvpx has the reference's alpha (≤ 1 % of pixels off) and ≥ 10 % clear pixels |
| Lottie | the basic schema fields (`v fr ip op w h layers`, every layer's `ty ind ip op st ks`, `ks` with `a p s r o`, masks with `mode pt o x`, images embedded); 30 fps, frames 0–60, 1440 × 1024, no background layer |
| Both play in a browser | headless Chromium: lottie-web draws frames 12, 30, 59 within 2 % of `composition_frame_render` over the same page colour and keeps ≥ 99 % of the clear pixels clear; plays for 3 s past the loop's end, a frame updated in ≤ 33 ms (the file's cost) and ≥ 5 new frames a second shown (the machine's: CPU painting); the WebM plays in a `<video>`, and paused on frame 30 it reads alpha 0 where the reference is clear and 255 where it is opaque, within 2 % of the reference; no page errors |
| Compatibility notes | each file comes back with `has_alpha` and its `notes`; `composition_list` lists the same before any export |
| Looked at | the Lottie stills, the WebM frame in Chromium and the difference pictures |

The reference is `composition_frame_render`, the viewer's own frames (resvg). Both browsers paint over magenta, so a
clear pixel shows magenta and anything wrongly opaque shows.

## API

No new tool. `composition_export` (and `render_queue_render`, `composition_update` `format`) take two more formats:

```json
{"name": "composition_export", "arguments": {"board": B, "formats": ["webm", "lottie"], "save_to": "..."}}
```

Each file comes back as `{format, path, frames, width, height, bytes, has_alpha, notes}`; a note is
`{topic, note, count, items}` (the first 20 layer ids). `composition_list` gives each composition's `output`:
`{format, scale, has_alpha, notes}`, the notes of its own format before an export (MO22.4.1). Topics:
`no_transparency` (MP4, GIF on a see-through composition), `safari_transparency` (WebM), `text_as_picture`,
`icon_as_picture`, `image_as_picture`, `paint_as_picture`, `keys_on_picture`, `left_out`, `plays_once` (Lottie).

**Transparency (MO22.6)** is what is not drawn: the composition has no `background` and nothing covers the pixel. A
new frame is white, so the agent clears the fill of the frames that fill the screen (`design_apply` `update`
`fill: "none"`). PNG, WebM and Lottie keep it; MP4 and GIF paint white there and say so in a note.

**WebM** is VP9 in `yuva420p` (`-b:v 0 -crf 30 -deadline good -cpu-used 4 -row-mt 1`), fed straight (not
premultiplied) RGBA from the same frames as MP4 and GIF. Safari doesn't show a WebM's alpha (the note says so).

**Lottie** (`fc_core::export::lottie`, written by `fc_render::lottie`; fc-core builds the JSON only, fc-render
draws the pictures and writes the file):

- *Motion is baked from the evaluator.* The board is posed at every frame with `PosedBoard::pose_at`, the posing
  the viewer and the video renders use, and each node's position, rotation, scale, opacity, visibility, size,
  corner radius and fill are read off the posed copy. Each value becomes linear keys, dropped where they sit on the
  line between their neighbours (every frame checked, a hundredth of a pixel), with hold keys where a layer
  appears or disappears. Easing curves are never translated, so springs, curved paths and nested compositions play
  as Motion shows them (checked after a trial merge with MOA5/MOA6, below).
- *Shapes stay vectors:* rectangles and frames (with their corner radius), ellipses, polygons, stars and pen paths
  are shape layers with their solid fills and a centred stroke (caps, joins, dashes), and the blend mode.
- *Clips are masks:* a clipping frame or a mask group puts a mask on each layer drawn inside it, carried into that
  layer's space at every frame; the composition's own box needs none (the player cuts there).
- *A frame that fades is a precomposition,* so its content fades as one picture, as SVG and Design do.
- *Pictures:* texts, icons, images (a GIF's first frame) and shapes with paint Lottie shapes can't carry
  (gradients, image fills, effects, inside or outside strokes) are PNGs inside the file, drawn from
  `export::svg::item_picture` at 2 × the render's scale and placed, turned, scaled and faded like any layer. A
  picture used twice is embedded once. Videos and cards with no picture are left out. Each case is a note.
- Every layer is parented to nothing: each carries its own placement in the file's space.

Pictures were chosen over a vector text layer (Lottie's `ty: 5` with embedded font glyphs) on my judgment:
glyph export needs the font outlines of every family and weight used, and lottie-web draws text layers with its
own line breaking, which wouldn't match Design's. Pictures look the same and move the same; the note says what is
lost (editing the words in a Lottie editor, sharpness past 2 ×).

## How to run it

```bash
CARGO_TARGET_DIR=/home/longrun/.t3/projects/kiroween1/target nice -n 10 cargo build -j 8 -p fc-mcp
cp /home/longrun/.t3/projects/kiroween1/target/debug/fc-mcp /tmp/fc-mcp-moa7
CARGO_TARGET_DIR=/home/longrun/.t3/projects/kiroween1/target FC_MCP=/tmp/fc-mcp-moa7 \
  python3 scripts/scenarios/motion_web_export.py
```

The copy keeps another worktree's build from replacing the binary mid-run (`mcp_session.py` reads `FC_MCP`). The
script installs lottie-web 5 and puppeteer-core 23 with npm into `$CARGO_TARGET_DIR/node` (never the repo), and
drives Chromium through `scripts/scenarios/chromium_page.cjs` in real time: Chromium's own `--dump-dom` with
virtual time can't wait for a video seek. It needs `numpy`, `ffmpeg` with `libvpx-vp9`, `node` and Chromium.

The turn the script plays:

```json
{"name": "design_apply", "arguments": {"board": 2, "ops": [{"op": "update", "node": 1, "fill": "none"},
                                                          {"op": "update", "node": 42, "fill": "none"}]}}
{"name": "composition_export", "arguments": {"board": 2, "formats": ["webm", "lottie"], "save_to": ".../target/scenarios/MOA7"}}
{"name": "history_checkpoint", "arguments": {}}
```

Nodes 1 and 42 are the screen and its main area, by the ids DA1's build answered with (four nodes are named
*Customers*, so a name alone is ambiguous).

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|
| 2026-12-01 | `f4a499b` (branch `feat/motion-moa7`) | passed | turn 3 calls; render 15.0 s; WebM and Lottie as on `acac51b` (same files, same sizes); lottie-web 0.16 %, 0.13 %, 0.13 % off at frames 12, 30, 59; 10.0 ms per update, 67 frames shown in 3 s, one loop; WebM frame 30 0.001 % off; no page errors | the play target as it is now; MOA1 (7/7) and MOA2 (5/5, render 30.5 s) pass on the same commit |
| 2026-12-01 | `acac51b` (branch `feat/motion-moa7`) | passed (old play target, ≥ 15 fps shown) | turn 3 calls; render 15.6 s for both (dev build); WebM VP9 `alpha_mode` 1, 1440 × 1024, 60 frames, 2.0 s, 160 KB, frame 30 24.4 % clear, alpha 0 % off, colour 0.001 % off over magenta; Lottie 1.15 MB, 5.7.0, 30 fps, 0–60, 226 top layers, 115 assets (pictures and precompositions), no schema problem; lottie-web at frames 12, 30, 59: 0.16 %, 0.13 %, 0.13 % of pixels off, 99.998 % of clear pixels clear; 11.6 ms per frame, 60 frames drawn in 3 s, one loop; WebM in `<video>`: plays, frame 30 at 1.0167 s, 0.001 % off, 40 clear points alpha 0 and 40 opaque points 255; no page errors | notes: WebM `safari_transparency`; Lottie `text_as_picture` (104), `icon_as_picture` (13). MOA1 and MOA2 scripts pass on the same commit. Files in `target/scenarios/MOA7/` |

## Friction log

- The first Lottie files drew nothing in lottie-web, with no error on the page: every mask lacked `x` (the
  expansion), which lottie-web reads unconditionally; its loader threw where no page handler saw it. The
  community schema treats `x` as optional; lottie-web doesn't. Masks now carry `x: 0`, the script checks it, and page errors are
  a check of their own (puppeteer reports them; Chromium's `--dump-dom` didn't).
- Chromium's headless screenshot and DOM dump run on virtual time, which never finishes a video seek: the first
  WebM picture showed frame 0 and the alpha samples were taken at whatever instant playback had reached. The
  script now drives Chromium in real time with puppeteer-core.
- A name doesn't find the screen: DA1's screen, its sidebar item, a page title and a table title are all named
  *Customers*. The turn uses the ids DA1's build answered with.
- The shared build folder: the other worktree's build replaced `target/debug/fc-mcp` between this branch's build
  and its run once (the runner refused it as stale, as it should). `FC_MCP` now names a private copy.
- The Lottie file is 1.15 MB, almost all of it the 104 text pictures at 2 ×. Vector text would make it a fraction
  of that (see API, a judgment call).
- lottie-web updates a frame of this file in 12–20 ms (226 layers), but headless Chromium paints on the CPU and
  the frames it shows in 3 s went from 60 to 21 between runs as other builds loaded the machine. The first target
  (≥ 15 fps shown) failed once for that reason; it is now ≥ 5 fps shown plus ≤ 33 ms per update, and the numbers
  are recorded. Not measured with a GPU or on a phone. The likely cost is the masks: every layer inside the table
  carries three nested clips (Main, Content, the table card). Putting a clipping frame's content in one
  precomposition with one mask would cut that (not done; ponytail for a heavier file).
- Frame instants are `index × 1000 / fps` in floats, as in the video renders, so a layer whose bar ends exactly on
  a frame (1000 ms at 30 fps) still shows on that frame in both the WebM and the Lottie file; they agree.

## Trial merge with MOA5 and MOA6

`git merge --no-commit feat/motion-moa5-6` (at `2d2e4df`) merged without conflicts; fc-core's 845 tests and
fc-mcp's motion and handler tests passed on the merged tree, and two throwaway tests (kept outside the repo, in
the worktree's `target/scenarios/MOA7/merge_check_tests.rs`) passed with no exporter change:

- a bar flown in with `spring_bouncy` along a `motion_path_set` curve: every frame of the file within 0.0005 px of
  `frame_at`, 32 keys for 46 frames;
- MOA6's three scenes nested and sequenced in a film: each scene's precomposition opacity equals the instance's
  visibility × opacity from `frame_at` at all 121 frames (363 scene-frames).

The merge was aborted afterwards; nothing of MOA5/MOA6 is on this branch.

## Study

- **What the formats need.** VP9 is the only widely played web codec with alpha (Chrome, Edge, Firefox); its alpha
  travels as a second VP9 stream that only libvpx decodes, so ffmpeg's native `vp9` decoder reads the file as
  opaque (`ffprobe` shows `alpha_mode: 1`; the script decodes with `-c:v libvpx-vp9`). Safari ignores it, which is
  why the note points Safari users at Lottie. Lottie is After Effects' layer model as JSON: layers with
  transforms, shapes, masks, precompositions and keys with bezier timing.
- **Translate or bake.** After Effects' Bodymovin translates keys and easing to Lottie's bezier timing, which is
  exact only for the easings Lottie has. Frankencanvas has springs (MOA5), motion paths and nested compositions
  (MOA6), so the exporter bakes: it samples the evaluator and keeps the fewest linear keys that stay on every
  frame. An eased move costs about one key per frame where it curves; still layers cost none.
- **What tools do.** After Effects' Bodymovin lists the features it can't export before it renders; that is the
  model for the notes in the Output section and in each export's answer (MO22.4.1).

## Inventory rows it touches (reference only)

`docs/motion-funciones.md` MO22.4 (WebM VP9, Lottie), MO22.4.1 (compatibility warnings), MO22.6 (background and
transparency), MO23.3 (output modules with these formats), MO23.6.1 (the notes on a finished queue row, in part),
MO26 (`composition_export`, `composition_list`).
