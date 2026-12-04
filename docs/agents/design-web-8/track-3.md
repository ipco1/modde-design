# Design web, track 3: canvas blend and blur (D9.2, D9.5, D7.4)

Nothing was compiled or run (owner's rule for this round). Everything below is written, not verified.

## What was built, per row

| Row | Status | What |
|:--|:--|:--|
| D9.2 Layer blend mode | done (written) | The canvas draws the blend: the layer is drawn as a picture of what it changes over the items behind it, made from the SVG export with resvg on a worker thread. The "Soon on the canvas" hint is gone (`inspector/design_paint.rs`). |
| D9.5 Blend mode catalogue | done (written) | The 16 stored modes are the 16 CSS ones; resvg implements all 16 for `mix-blend-mode`, so the canvas picture and the export agree by construction (same SVG). |
| D7.4 Layer blur | done (written) | The stacked copies are deleted (`BLUR_COPIES`, `draw_blurred`). A blurred layer is drawn as a picture of the layer alone, blurred by the export's own `feGaussianBlur`, placed through the item's transform (moving, rotating or fading it makes no new picture). |

## How it works

- **Core**: `fc-core/src/export/svg/layer.rs` (new, `pub mod layer` in `svg.rs`): `pass_of(item)` (`Blend` wins over `Blur`), `blur_radius`, `blend_area`, `behind_indices` (indices only, no copies), `Blend::new` / `Blend::pictures` (two SVGs of the same world box: the backdrop without the layer, and with it). `glass.rs` got a small refactor: the "items behind that reach an area" loop is now `glass::reaching`, shared by background blur and blends (behaviour unchanged).
- **Worker cache**: `fc-app/src/media/glass/layers.rs` (new, `LayerFx`), held as `Glasses::layers` so the app's existing `media.glasses.begin_frame(revision)` call reaches it (no change to `app.rs` or `media/mod.rs`).
  - Blend picture = `backdrop_delta(without, with)`: per pixel, the premultiplied colour and alpha that composited source-over onto the backdrop gives the `with` pixel (opaque backdrop: the new pixel if it changed; unchanged pixels are transparent). Laid over what the canvas already drew, it gives the exact blended pixels, and nothing outside what the layer changes is repainted (a semi-transparent backdrop is not doubled).
  - Blur picture = `export::svg::item_picture(item)` rasterized at rest in item space; drawn through `view.transform`.
- **Drawing**: `canvas/vector_paint.rs` `layer_picture`: when the picture is ready it replaces the shape's own drawing (fills, stroke, shadows, inner shadows are all in the picture; a background-blur layer is still drawn under it). Not ready, or a blend that is not where it was made (being dragged, or posed by Motion): the shape draws plainly, as before.

## Budgets (code-style §6)

- One worker thread, newest request per layer wins, the old texture stays until the new one is ready.
- Size: the longest side is 64, 128, ... 2048 px, picked from the size on screen (physical px); a bucket grows when the layer is zoomed past it and never shrinks while the picture is kept.
- Memory: `MAX_BYTES` = 128 MiB of RGBA texture in all. One 2048 px picture = 16 MiB, 1024 px = 4 MiB, 512 px = 1 MiB, 256 px = 0.25 MiB. Eviction: a picture not drawn for 10 s is dropped; over budget, the least recently drawn picture that was not drawn last frame goes first; a new picture that would still not fit is not uploaded and its layer draws plainly (logged once per picture).
- UI thread per frame, per visible blended/blurred layer: only when the app's revision moved: blend = one pass over `doc.items` for the items that reach the layer (indices) plus a serde hash of those items and the layer (about 100 items of a Design board is well under a millisecond); blur = one clone and hash of the item without its position. When nothing changed (pan, zoom, hover): a hash-map lookup and one 4-vertex mesh.
- Worker cost per picture (not on the UI thread): a blend renders the backdrop twice at up to 2048 px; images behind it are read and decoded from `assets/` each time (same as background blur, not cached). Blur renders one small picture. Blurred layers re-render only when what they look like (or their size) changes, not when they move.
- Not measured. There is no bench file for this (`design/glass_bench.rs` is the model: 20 frosted frames over 1 000+ items); if the lead wants one, copy it with `BlendMode::Multiply` instead of the background blur.

## Tests written (not run)

- Core, `export/svg/layer.rs`: pass selection (blend over blur, hidden blur), what is behind (earlier and reaching, not later or far), the two pictures differ by the blended layer (`mix-blend-mode:multiply` only in `with`), nothing behind = no backdrop picture.
- App, `media/glass/layers.rs`: delta maths (laid over the backdrop it reproduces the blended pixel, within 1), a rendered Multiply (yellow × cyan = green, margin transparent), a rendered blur (centre opaque, edge fades, corner clear), the ask-once / re-ask rules (`look`), a moved blur keeps its fingerprint, bucket sizes, "drawn only where made".
- App, `design/layer_fx_tests.rs` (new, registered in `design/mod.rs`): end to end on a harness: a Multiply layer gets a picture covering its area, a moved blend is `Loading`, a normal layer and a blend with nothing behind are `Nothing`, a blurred layer keeps its picture when moved and takes the new opacity.
- No MCP test or tool: there is no new action. `paint_update` (`fc-mcp`) already sets `blend` and `LayerBlur`, and `design_render` already shows both (the export is unchanged).

## Ponytails

- A group's blend mode is not drawn on the canvas (a group draws nothing itself; its members draw plainly). Frames and shapes are.
- A blended layer blends with the items behind it, not the board's background colour (the same as the export, which has a transparent page). A layer with nothing behind it draws normally.
- A blend picture is placed in the world, so while the layer is dragged (or Motion poses it) it draws plainly and the blend returns when it stops. Blur does not have this: it moves with the layer.
- Pictures are at most 2048 px on the longest side, so a layer zoomed in far past that looks soft.
- Colours in the picture are the stored ones, as the export has them (Design spaces draw literal colours already).
- The ancestor frame's opacity is not applied to a blurred layer's picture (the plain path does not either).
- `// ponytail:` in code: `layers.rs` (over-budget picture).

## For the compile step

- `design/layer_fx_tests.rs` is registered in `design/mod.rs` (one line after `glass_bench`).
- `Pixmap::data()` (tiny-skia) is used in `layers.rs`; `fc_render::raster::pixels` is unchanged.
- `glass::reaching` is `pub(super)` in `export/svg/glass.rs`, used by `layer.rs`.

## Requests for the lead

- Update `docs/design-gap.md` D7.4 / D9.2 / D9.5 and `docs/design/design-left.md` rows, and the "Soon on the canvas" lines in `docs/design/pencil-vs-app.md` (they were stale already).
- "Done" for a UI change needs a person to have used it: drag a Multiply layer over a photo and a frame, zoom in and out, change the blend mode in the panel, undo.
