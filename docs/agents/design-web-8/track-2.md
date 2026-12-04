# Design web, track 2: code export (K3.3, K2.3, K1.4)

Written without cargo (shared rule 2): nothing here has been compiled or run. The lead compiles once at the end.

## K3.3 React + CSS export: built

`CodeExport` gains `react: Vec<ReactFile>` (`Home.tsx`, `Button.tsx`…) and `react_css`. The walk is a second
`Builder` over the same design (`code.rs` `export_with_assets`), so HTML, Tailwind and React share every style rule.

- **New file** `crates/fc-core/src/export/code/react.rs` (+ `react/tests.rs`). Instances of main components become
  component calls; the page is `<Page>.tsx`, each main the page uses is `<Component>.tsx` (a component set is one).
- **Props**: boolean property → `hasIcon?: boolean` (the node is `{hasIcon && (…)}`, default from the property);
  text → `label?: string` (the node's words are `{label}`); instance swap →
  `icon?: ComponentType<{ className?: string }>` (default is the property's default component, imported).
  Variants → `export type ButtonType = "primary" | "secondary"` per axis + an optional prop; the component
  `switch`es on the axes (the first main of the set is `default:`). `children?: ReactNode` for a slot.
  Every component takes `className` on its root so the page can place it.
- **CSS**: one `react/styles.css` (tokens, `@font-face`, rules). A component root's own rule is written
  `:where(.class)` (no specificity) so the page's placement of an instance (`flex`, `left`, `width: auto`…) wins
  whatever the order. Assets and fonts are root-absolute in the React files (`/assets/…`, `/fonts/…`: copy the
  folders into the app's public folder); the HTML files keep `assets/…` next to them (`Builder.url_root`).
- **Wired into**: the Copy as menu (`Copy as React`, Ctrl+Alt+Shift+R, binding `design.copy_as_react`, copies
  `CodeExport::react_bundle()`: every file after a `// ---- react/File.tsx ----` line), the Export as code window
  (a `React` tab, and Save folder… writes `react/`), and `design_export_code` (`format`: `default` (html + css +
  tailwind, as before), `html`, `tailwind`, `react`, `all`; answer keys `react` and `react_css`).
- **Slot mapping**: behind one function, `react.rs` `is_slot(&Item) -> bool`, currently `false` with a `// ponytail:`
  note. The rest already handles a slot (the prop, `{children}`, an instance's slot content between the tags).
- **Notes** (what an instance changes that is not a prop): `N override(s) … are not props of X`, `changes made to
  this instance itself …`, and a property whose target a variant does not have.

## K2.3 notes cases: closed

- Dashed stroke → a real `outline` (`dashed`, or `dotted` when the dash ≤ the width) with `outline-offset` that
  puts it where the ring would be (inside `-w`, centre `-w/2`, outside `0`); the note now only says the dash
  lengths are the browser's.
- Image-fill opacity → the element's own `opacity` for a rectangle/ellipse whose only paint is that image (no colour
  under it, no stroke, no effect); next to other paint it stays a note, now saying what to do.
- Inner shadow on text → still no CSS form; the note says so and what keeps it (drop shadow, SVG export).
- A Draft card inside a design (note, link, table…) → an empty box of its size and a clear note
  (`a Note card has no code form, so it is an empty box of its size`); paths/polygons keep `left out: …`.
- DA-W1 (Chromium pixel match) not run, as asked.

## K1.4 export assets list: built

- **Core** `crates/fc-core/src/export/assets_list.rs`: `list(doc, frame)` (image/GIF/SVG cards, picture-filled
  rectangles/ellipses, icons, polygons/paths, and frames/groups named `Logo…`/`Icon…` as one file; hidden layers
  out; unique file stems), `pick`, `default_presets()` (PNG 1x, 2x, SVG), `ExportAsset::presets/file_names`
  (a picture takes the PNG presets only). Reuses `export/preset.rs`.
- **Render** `fc_render::presets::render_assets(doc, assets, presets, assets_dir)`; a layer that can't be drawn is
  in `skipped`, the rest still come out.
- **MCP** `design_export_assets` (`board`, `item`, `presets`, `only`, `folder`): lists; with `folder` writes.
- **App** `design/export_assets.rs`: "Export assets" section under Export when the selected frame has assets
  (first 8 rows, scale + format rows, Add size, "Export N assets"). Reuses `export_presets::new_preset` and its field
  widths. List cached per `doc_revision`.

## Tests written (not run)

- fc-core: `export/code/react/tests.rs` (8), `export/code/paint/tests.rs` (dashed outline, image opacity, inner text
  shadow; the old dashed test split), `export/code/tests.rs` (folder paths), `export/assets_list.rs` (4).
- fc-mcp: `tests/design_export_react_assets_tools.rs` (2); `handler.rs` `ALL_TOOLS` gets `design_export_assets`.
- fc-app: `design/export_assets/tests.rs` (2), `design/export_presets/tests.rs` (Copy as React),
  `shortcuts.rs` (the Ctrl+Alt+Shift+R case).

## Files touched

core: `export/code.rs`, `export/code/{emit,paint,react,tests}.rs`, `export/code/react/tests.rs`,
`export/code/paint/tests.rs`, `export/assets_list.rs`, `export/mod.rs`. render: `fc-render/src/presets.rs`.
mcp: `tools/design_output.rs`, `tools/design_tree.rs` (guide text), `tests/handler.rs`, new test file.
app: `design/code_export.rs`, `design/export_assets.rs` (+ tests), `design/export_presets.rs` (three consts and
`register_fonts` made `pub(super)`), `design/mod.rs` (one `pub mod`), `inspector/design.rs` (the new section),
`clipboard/design.rs` (menu row), `shortcuts.rs` (test row). `.kiro/skills/mcp-parity/SKILL.md` (inventory rows).

## Ponytails

Global `styles.css` instead of CSS modules; SVG as `dangerouslySetInnerHTML` in a `display: contents` wrapper;
`is_slot` always false; one slot per component; the Ctrl+Alt+Shift+R key is ours; logo = layer name; one preset set
for the whole assets list; list shows 8 rows.

## Requests for the lead

- Compile and watch: `react.rs` borrows (`self.react` taken `as_mut` then `self` again), `emit::Page` now has
  `url_root`, `Builder` has `url_root` and `react`, `emit::stylesheet_of` takes a third argument.
- After merging the slots track: make `react.rs` `is_slot` read their model (and, if slots are named, extend
  `slot_content` and the `children` prop).
- `docs/HISTORY.md`, `docs/TODO.md` rows: K3.3 built (not yet run against a real React app), K2.3 notes closed
  (DA-W1 still open), K1.4 list built (kit G-02 look is a ponytail), MCP-parity inventory rows are in the skill.
