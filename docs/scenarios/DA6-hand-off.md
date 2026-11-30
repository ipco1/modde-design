# DA6 · Hand-off: SVG and HTML + CSS that look like the render

- **Who:** an agent over MCP (and a person in the app's Export panel), `fc-mcp` built from the branch under test.
- **Brief:** hand DA1's *Customers* screen to a developer: an SVG, and HTML + CSS (and Tailwind) that open in a
  browser and look like the design. The tokens stay tokens (CSS custom properties, light and dark), auto layout
  stays layout (flexbox, CSS grid), fonts come along.
- **Why it matters:** the judges' "can I use it?" question; Figma's Dev Mode and Pencil's code export are the
  references. A picture-perfect export built from absolute positions would be useless to a developer.

## Targets

| Measure | Target |
|:--|:--|
| Calls | ≤ 4 (render, SVG, code) |
| SVG | drawn by Chromium vs `design_render` (resvg): ≤ 2 % of pixels differ (a channel off by > 48/255) |
| HTML + CSS | the page in Chromium vs `design_render`: ≤ 4 % of pixels differ |
| Code | flexbox / grid for auto layout, `var(--token)` for bound values, `data-mode` for modes, no absolute positions inside auto layout |
| Looked at | the Chromium screenshot and the difference picture |

## API shape (after Figma's Dev Mode and Pencil's export)

- `design_export_code` `{board, item, save_to?}` → `html` (links `styles.css`), `css`, `tailwind` (a page with
  Tailwind's browser build and utility classes), `width`, `height`, `assets`, `fonts`, `notes` (what wasn't carried
  over). `save_to` writes `index.html`, `styles.css`, `tailwind.html`, `assets/`, `fonts/` (the bundled Inter,
  Geist and Geist Mono faces the text uses, with `@font-face`).
- One intermediate tree (`fc-core/src/export/code.rs`: elements with their CSS declarations) feeds both outputs
  (`code/emit.rs`), so the CSS page and the Tailwind page can't disagree.
- In the app: properties panel → Export → **Code…** opens a preview window (HTML, CSS, Tailwind tabs) with Copy and
  Save folder…, the same function.

## How to run it

```bash
cargo build -p fc-mcp
python3 scripts/scenarios/design_hand_off.py
```

Needs `chromium` (or Chrome) on `PATH`; without it the script says the comparison wasn't made and fails. Outputs in
`target/scenarios/DA6/`: `render.png`, `customers.svg`, `customers/` (the hand-off folder), `html-chromium.png`,
`svg-chromium.png`, `diff-html.png`, `diff-svg.png`, `result.json`.

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|
| 2026-11-30 | `40b6c79` | passed | 3 calls; SVG 0.64 % of pixels differ, HTML 1.14 %; 0 notes | Chromium screenshot and difference picture looked at |
| 2026-11-30 | `ba1fff3` | passed | 3 calls; SVG 0.64 % of pixels differ, HTML 1.14 %; 0 notes | clean build of the branch's last commit |

## Friction log

- What differs is glyph edges (resvg vs Skia hinting) and buttons and pills 2–4 px wider in the browser: Chromium
  shapes text with kerning, fc-core measures without it (`text_metrics.rs` ponytail), so hugging boxes measured by
  fc-core are a little wider than the browser's text. Layout positions match.
- Chromium refuses fonts from `file://` pages without `--allow-file-access-from-files`; a developer opening the
  folder in a browser directly sees the fallback font until it is served (any static server). The page should
  say so in a comment, or embed the fonts as data URIs (bigger file).
- Children of a frame created in the same `design_apply` (a frame without auto layout inside a grid cell) didn't
  follow it when the layout moved it: their positions were relative to where it was created. Fixed in
  `auto_layout/reflow.rs` (items created by the command keep their creation box for constraints).
