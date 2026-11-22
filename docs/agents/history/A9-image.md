## 2026-11-22 · Image and image stack (DR5.5, DR5.6), agent A9 `image`
- **Image edits** (`fc-core/src/kinds/image.rs`): `ImageEdits { crop, ratio, adjust, origin }` on a new common
  field `Item::image` (`None` for other kinds and untouched media), and `Command::Image(ImageCommand)` with
  `crop`, `adjust`, `replace`, `origin_set`. A crop or replace takes the file's pixel size (`source_size`) and sets
  the card's height in the same command, so undo restores both. Asset ids are checked (no paths).
- **Image stack** (`kinds/image_stack.rs`): stacked images keep their edits; stacking a stack with images joins
  them; `Command::ImageStack(ImageStackCommand)` with `reorder` and `pull`.
- **SVG** (`fc-core/src/svg.rs`, `assets.rs`): SVG files import as images, stored as a sanitised copy (no scripts,
  `on…` attributes, foreign content, animations, external `href`/`url()`/`@import`); the app rasterises them with
  resvg at the size on screen (`media/still.rs`), with no file access and Inter as the fallback font.
- **Project gallery** (`fc-core/src/gallery.rs`, `image_viewer/gallery.rs`): every image of a project once; the
  context menu and toolbar More menu entry "Image from the project…" places one again (same asset).
- **App:** the media card draws the crop and adjusted pixels (`still::cache_key`, one cache entry per adjustment),
  edits its caption in place (the card grows by the caption row), and opens the large viewer on double-click. The
  inspector section (`cards/media_panel.rs`) has the caption, file actions, credit and adjustment sliders.
  `image_viewer/` is the viewer (zoom at the pointer, pan, 2× on double-click, caption and credit), the crop tool
  (drag the frame or a corner, ratio presets, Apply/Cancel), the stack's grid view (put on top, take out), and
  Replace / Download original / Copy file path on worker threads. `canvas/image_menu.rs` adds the selection menu
  section (View large, Crop, Add caption, Replace, Download, Copy path, Open gallery, Unstack, Stack images). The
  stack card (`cards/image_stack.rs`) shows two fanned sheets and a count badge.
- **MCP:** `image_crop`, `image_adjust`, `image_replace` (asset id or a file to import), `image_origin_set`,
  `image_info`, `project_images`, `image_stack_reorder`, `image_stack_pull`. Viewer open/zoom/pan are UI-only.
- Ponytails: the viewer's dark backdrop and crop overlay colours are invented (no Pencil frame); SVGs render up to
  2048 px; `source_size` from fc-mcp ignores EXIF rotation; Remove background (DR5.5.6) skipped.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (clean), `cargo test --workspace`
  (fc-core 182 + 5 + 6, fc-app 101, fc-mcp 6 + 3 + 14 + 10 + 5 + 1 + 5). Ran the app on a throwaway project filled
  over MCP: crop, desaturation, caption, stack card, SVG with text, the viewer, the crop tool, the stack grid and the
  gallery panel draw as intended. Not verified: clicks and keys by hand (input injection doesn't reach the app in
  this session; the viewer was opened with a temporary hook, removed), Replace/Download dialogs, a release-build
  frame-time measurement on a heavy board.
