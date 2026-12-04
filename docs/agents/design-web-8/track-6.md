# Track 6 · Import web and SVG (I7.4, C12.1, I7.3)

Branch `t3/307ba103`. **Nothing here was compiled or run** (no cargo in this run, by the brief): everything was
written against the types by reading them, and the tests below are written, not run. Expect a first compile pass.

## What was built, per row

### I7.4 · Web page as Design layers
- `fc-core/src/import_layers/` (pure text → node tree, no network, no disk):
  - `html.rs` forgiving HTML parser (caps: 20 000 elements, depth 48, 64 attributes). `css.rs` style sheets and
    inline declarations, selectors (tag, class, id, `*`, attribute, `:root`, descendant, child), specificity.
    `values.rs` lengths (`calc`, `clamp`, `min`, `max`, `%`), colours, `var()`, fonts, gradients (linear, radial,
    conic), shadows, grid tracks. `style.rs` UA sheet, cascade, inheritance, shorthands.
  - `web.rs` the builder: blocks → frames, `display:flex/grid` → auto layout (gap, padding, align, justify, columns,
    rows, spans), margins → gap, text → text layers (font, size, weight, colour, line height, letter spacing,
    alignment, links, inline runs as rich text), `<img>` and `background-image` → image layers/fills (assets by hash),
    backgrounds, borders (per side), radius (per corner), box-shadow (ring shadows → strokes), opacity, overflow →
    clip, absolute positioning, inline `<svg>` (through the SVG converter), form controls as simple frames.
    Everything is clamped to the model's limits (16 fills/effects, 200 px side widths, 10 000 corner radii, …) so a
    hostile or odd page degrades instead of making `design_apply` fail whole. What can't be done is in `warnings`.
- `design_tree/apply/import_layers.rs`: the `import_layers` operation of `design_apply` (`DesignOp::ImportLayers`).
  It takes the **text**, plus the pictures already stored (`assets`), so applying never touches the network.
- `fc-net/src/web_import.rs`: `prepare_html(assets_dir, HtmlSource::{Url, Text, File}, width)` fetches the page
  (`fetch_start`), up to 8 linked sheets and up to 80 pictures through `fc_net::fetch` (SSRF-safe), stores pictures
  with `assets::import_bytes`, and answers the ready operation. A local file may read only inside its own folder
  (canonicalised). Time budget 60 s, byte caps as named constants.
- Round trip: `import_layers/tests.rs` exports a design with the existing code export (DA-W4), imports the HTML and
  compares structure (frames, texts, card layout direction and gap).

### C12.1 · SVG as editable layers
- `import_layers/svg.rs` + `path.rs`: sanitised SVG → frame with groups, rects (with `rx`), ellipses/circles, lines,
  polylines/polygons, **paths as bezier points** (arcs → cubics, transforms, fill-rule via nesting with keyhole holes),
  text, `<use>` (depth 6, cycle-safe), fills, strokes (width, cap, join, dash), linear/radial gradients, opacity,
  `<style>` blocks, `viewBox` + `preserveAspectRatio`. Images inside an SVG become grey placeholders (warning).
- A `PathPoint` has one mirrored handle, so a bezier is fitted (smooth anchors average handles, corners get zero
  handle, adaptive splitting); this is an approximation, noted in warnings when it had to split a lot.
- Entry points: `Convert to layers` on an SVG image card in Design (replaces the card, keeps its place and size),
  `Import SVG or HTML file as layers…` in the canvas menu's Add ▸ submenu, the `design_import` tool.

### I7.3 · Paste from other tools
- `import_layers::sniff_paste(text)` → SVG, HTML or Figma's binary clipboard. On a design space `clipboard::paste_text`
  (UI) and `items_paste_text` (MCP) route SVG and HTML to the same import; Figma's binary payload is explained
  ("use Copy as SVG"), it can't be read here. On a Draft board nothing changes (SVG stays an image card).

## New operation / tool
- `DesignOp::ImportLayers(ImportLayersOp)` in the existing `design_apply` enum (arm in `items()`, `describe()`, `Run::op`).
- MCP tool `design_import` (`fc-mcp/src/tools/design_import.rs`): `source` = `svg` | `html` | `url` | `file` | `card`,
  `parent`, `at`, `width`, `height`, `key`. Answers the outcome plus `warnings` and `missing_images`.
- UI emits the same operation through `app.dispatch(Command::Design(DesignCommand::Apply(..)))`.

## Files
New: `crates/fc-core/src/import_layers/{mod,html,css,values,style,web,path,svg,tests}.rs`,
`crates/fc-core/src/design_tree/apply/import_layers.rs`, `crates/fc-net/src/web_import.rs`,
`crates/fc-mcp/src/tools/design_import.rs`, `crates/fc-mcp/tests/design_import_tools.rs`,
`crates/fc-app/src/design/import_layers.rs`.
Small additive edits: `fc-core/src/lib.rs`, `design_tree/apply.rs`, `fc-net/src/lib.rs`, `fc-mcp/src/tools/{mod,items,design}.rs`
(`check_design_space` became `pub(super)`), `fc-app/src/{net,web,clipboard/mod,design/mod,canvas/menu,canvas/image_menu}.rs`
(`Job::WebImport`, `DoneResult::Layers`, `Purpose::Page`, `web::queue`), `.kiro/skills/mcp-parity/SKILL.md` (3 rows).

## Tests written (not run)
- fc-core `import_layers`: parser, CSS, values, style, path and SVG unit tests; page → structure; images; centred
  max-width; inline svg; round trip of our own HTML export; two imports in one call (no key clash); card replace;
  tree from outside validated; hostile inputs (deep nesting, huge counts, bad numbers, cyclic `<use>`, huge paths).
- fc-net `web_import`: blocked `127.0.0.1` is refused before anything is written; local page reads its sheet and
  picture and refuses `../` and absolute paths outside its folder; `data:` pictures; SVG answered for a page.
- fc-mcp `design_import_tools.rs`: page → layers + one undo; SVG → editable path; card errors; paste routes; bad input.
- fc-app `design/import_layers.rs`: paste SVG on a design space makes layers; plain text left alone; HTML waits for the
  worker; Figma binary explained.

## Shared helper for Track 8
"Build layers from a neutral tree": `fc_core::import_layers::LayerSource::Tree(LayerTree { root: NodeSpec, paths })`
inside `ImportLayersOp` (`DesignOp::ImportLayers`). Paths are named by `key` rectangles in `root` plus `paths`
(points with one mirrored handle); keys are re-prefixed per operation so two imports in a call can't meet.

## Ponytails (invented)
- Menu entries "Import web page…", "Import SVG or HTML file as layers…", "Convert to layers" and the reuse of the
  "Add link" modal (titled "Import web page") are not in the Pencil kit.
- Blocking `rfd` picker, like the other import dialogs.
- Viewport width 1280 is assumed for `%`/`vw` and the page width; media queries, pseudo-classes, transforms,
  `position: sticky` and `z-index` are skipped with warnings.

## Requests for the lead
- Pencil frames for the three new entries and the URL prompt (they follow the existing menu rows now).
- A `docs/TODO.md` tick for I7.4, C12.1, I7.3 **after** a scenario uses them (per AGENTS.md, not ticked here).
- Compile pass watch-points: let-chains (edition 2024) in several files; `&mut Vec<&Element>` → `&[&Element]`
  coercions in `css.rs`/`style.rs`; `JsonSchema` for `LayerSource::Tree` inside an internally tagged enum (schemars may
  want a wrapper object); `Item.key` field use in `import_layers.rs` (op); `crate::export::code::export` path in
  `import_layers/tests.rs`; some lines over 120 columns; unused-import warnings; clippy on `match` with guards.
- A real-page scenario (people use it) is still owed before this row is "done".
