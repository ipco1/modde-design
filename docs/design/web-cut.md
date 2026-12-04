# Design for web pages: what to cut (2026-12-03)

The owner's goal: Design mode targets **web pages**. This file says which unbuilt rows of the Design function
list can be dropped while the product stays a real peer of Paper (paper.design) and Pen (pen.dev, formerly
pencil.dev). It is a research file: no code was changed, built or run.

Inputs: `docs/function-recount.md` (statuses, recount of 2026-12-02 with the later A/B updates),
`docs/design-funciones.md` (what each row means and whether Figma, Pencil or both have it),
`docs/research/pen.md` (Pen, researched 2026-11-21), Paper's own public pages (read 2026-12-03, linked in
section 8), `docs/ROADMAP.md` (scenarios), and a read of `crates/fc-core/src/export/code.rs` on `889d398`.

The function list is reference, not the plan (`docs/ROADMAP.md`). The counts below say how much of the list
is still in scope, not how far along Design is. Progress stays "scenarios passed".

Result in one line: of 262 unbuilt rows, **28 keep, 38 simplify, 196 park**. The lead's first proposal parks
81; I agree with all 81 and park 115 more.

**Owner's decision (2026-12-03): part I (collaboration, history and import) goes back into scope, all 54
rows.** The verdicts in part I below stay as a record of the review, but none of its 40 parks applies. With
that, the cut parks **156** rows and **106** unbuilt rows stay in scope (counts in section 6).

## 1. What "a web design peer of Paper and Pen" means

A peer is judged by the job, not by the feature list: **design a web page on the canvas, by hand or through
an agent, and leave with code that looks like the canvas.** Stated as tests:

A person in the app can:

| # | Test | Scenario | Status |
|:--|:--|:--|:--|
| P1 | Build a page section from nothing: frame, auto layout or grid, text, image, icon, a token colour | DP1, DP2 | not run |
| P2 | Style it from the panel with what CSS can draw: gradient, image fill, shadow, blur, backdrop blur, one-side border, one-corner radius | DP-W1 (new) | not possible today (rows D5.3, C2.2, D7.5, D2.1) |
| P3 | Make a component with variants, a text and a boolean property and a slot, without an agent | DP-W2 (new) | not possible today (G7, G8, G9) |
| P4 | Copy the selection as HTML + CSS, Tailwind or React | part of DP-W1 | HTML and Tailwind from a window; no React, no "Copy as" |

An agent over MCP can:

| # | Test | Scenario | Status |
|:--|:--|:--|:--|
| A1 | Screen from a brief, restyle, edit by name, phone version, grid, components, design system, from the mood board, fonts | DA1–DA5, DA7–DA10 | passed |
| A2 | Hand off a **styled** page: hero with a gradient, a shadow, an image fill, a blurred nav bar; the HTML in Chromium matches the render | DA6 passed on a screen with solid fills; DA-W1 (new) | would fail today: paint beyond one solid colour goes to `notes` |
| A3 | Export DA8's system as React components that type-check and render like the design | DA-W2 (new) | no React export |
| A4 | Take `tokens.css` from a codebase, make the variables, export the same custom properties back | DA-W3 (new) | not run; `variables_set` and the CSS export may already be enough |
| A5 | Start from an existing page: HTML with inline styles becomes an editable tree with auto layout | DA-W4 (new) | no import |

The new scenario names and their targets are my proposal (judgment). Suggested numbers: DA-W1 ≤ 25 calls,
0 export notes, ≤ 2 % of pixels off in Chromium, `header`/`nav`/`h1`/`a`/`button`/`img alt` present in the
HTML. DA-W2 `tsc --noEmit` clean, ≤ 2 % of pixels off. DA-W3 ≤ 3 calls, the two sets of custom properties
equal. DA-W4 round-trips our own DA6 export first, with no absolute child where the source was flex.

What the bar does **not** ask for: illustration tools, print typography, multiplayer, branching, enterprise
library management, wide-gamut colour.

### Where the three products stand

Sourced from Paper's pages and `pen.md`; "Modde today" from the recount and the code. This table is why the
cut is safe: Paper is taken as a serious tool without components, modes, grid or libraries, and Pen without
multiplayer, grid or rich text.

| Capability | Paper | Pen | Modde today |
|:--|:--|:--|:--|
| Flex layout, hug, fill, absolute | yes | yes | yes (DA1) |
| Flex wrap | yes (Aug 2026) | not documented | yes |
| CSS grid | planned | no | yes (DA9) |
| Min and max size, constraints | constraints panel (Mar 2026) | not documented | yes |
| Components and instances | coming soon | yes | yes |
| Variants | coming soon | yes | yes, authored only through MCP |
| Component props | coming soon | no (overrides by path) | yes, defined only through MCP at creation |
| Slots | coming soon | yes (a frame with suggestions) | no |
| Tokens / variables | yes | yes | yes |
| Modes (light, dark) | roadmap | yes, several axes | yes (DA2) |
| Libraries across files | "working on" | yes (`.lib.pen`, reopen to update) | no |
| Per-corner radius | yes (Sep 2025) | yes | no |
| Per-side border | not confirmed (it has Border and Outline panels) | yes | no |
| Gradients | linear, radial, angle field; mesh as a shader | linear, radial, angular, mesh | linear, radial; no gradient bar |
| Backdrop blur | yes (Mar 2026) | yes | stored, not drawn |
| Shaders | yes, its flagship | yes | no |
| Rich text spans | yes (Oct 2026) | not in the schema | bold, italic, colour, link |
| OpenType features, variable axes | yes | no | no |
| P3, OKLCH | yes | no (sRGB hex) | no |
| Pen tool, point editing | basic (June 2026); booleans on the roadmap | full | basic, plus booleans |
| SVG paste → editable layers | yes | yes | one image |
| Web page → layers | yes (Snapshot extension, paste HTML) | yes (browser, extension, URL) | no |
| Figma in | clipboard paste | `.fig` file and paste | no |
| Code out | Copy as React + CSS, Tailwind | HTML + CSS, HTML + Tailwind; React through the agent | HTML + CSS, Tailwind, solid fills only |
| MCP read, write, screenshot | yes (local and remote) | yes (local) | yes |
| Real-time multiplayer | yes | no ("coming soon") | no |
| Comments | yes (Aug 2026) | yes, on shared snapshots | Draft cards only |
| Version history | not listed | no (Git) | yes |
| Timeline animation | not listed | no | yes (Motion) |

## 2. How to read the verdicts

- **keep**: a web page needs it and at least one peer has it, or the hand-off is wrong without it.
- **simplify**: keep a smaller, web-only version. The cell says which.
- **park**: not needed for the bar. No work now; what is already built stays. Parked is not deleted: the
  row returns when a scenario or a person's friction log asks for it.

"Now" is the recount status. "Lead" is the lead's first proposal: `park`, or `in` (left in scope).
Source keys in the last column:

| Key | Meaning |
|:--|:--|
| `F`, `P`, `F+P` | The spec tags the row Figma only, Pencil only, or both (`design-funciones.md`) |
| `pen §n` | Section of `docs/research/pen.md` |
| `paper:roadmap`, `:log`, `:tokens`, `:svg`, `:figma`, `:html`, `:mcp`, `:cmp` | Paper's pages, section 8 |
| `CSS` | A CSS property exists for it (named in the cell), or none does |
| `code` | Read in this repo's code |
| **J** | My judgment |

Every verdict is my judgment; the key says what it rests on. A cell with only **J** has no source behind it.

## 3. Verdict for every unbuilt row

### A. File, interface and canvas (11 unbuilt: keep 1, park 10)

| Id | Function | Now | Verdict | Lead | Why |
|:--|:--|:--|:--|:--|:--|
| A1.10 | File URL and links to nodes | [~] | park | in | Board and item links work; what is left is OS registration. Not a web-page function. F, **J** |
| A1.11 | Load pages on demand | [~] | park | in | A performance decision gate, not tied to the web target. F, **J** |
| A1.14 | Working with Git | [~] | park | in | The project is already readable JSON in a folder (A1.12). Pen's own merge story is manual (pen §4.13). P, **J** |
| A4.2 | Toolbar | [~] | park | in | Left: Text on path (parked with C11.1) and a Zoom tool. **J** |
| A4.3 | Left sidebar | [~] | keep | in | Insert a component that lives on another page (DA11 keeps them on a Components page). The Variables window exists; no tab needed. **J** |
| A4.11 | Interface language | [ ] | park | park | Owner: English everywhere (AGENTS 2026-11-30). Pen ships 8 languages (pen §5.3) |
| A4.12 | Read-only access | server | park | in | The local lock exists; roles need a server |
| A4.13 | Keyboard use | [~] | park | in | Stays on the app's general backlog; a screen-reader pass is not specific to Design for web. F, **J** |
| A6.6 | Multiplayer cursors | server | park | park | The agent cursor, the part Pen has (pen §4.1), works locally |
| A9.1 | Spell checker | [ ] | park | park | F. **J** |
| A10.1 | Document colour profiles | [ ] | park | park | Paper has P3 and OKLCH per element, Pen is sRGB hex (paper:cmp). We match Pen; see D2.2 |

### B. Layers, selection and transformation (11 unbuilt: simplify 1, park 10)

| Id | Function | Now | Verdict | Lead | Why |
|:--|:--|:--|:--|:--|:--|
| B1.2 | Common layer properties | [~] | park | in | Left: a flip flag and per-property enable. Pen has flip (pen §3.3); Paper drops flips on Figma paste (paper:figma). Rare on a web page. **J** |
| B4.7 | Read-only selection | server | park | in | Local part done; the rest needs a server |
| B5.1 | Edit many layers at once | [~] | simplify | in | Add mixed radius, opacity and the text fields of E1.3; stop there. F, **J** |
| B5.2 | Multi-edit text | [~] | park | in | Editing the content of several texts at once. F, **J** |
| B6.6 | Flip | [~] | park | in | Same as B1.2. Shift+H/V stay as they are. **J** |
| B6.7 | Equations and scrub | [~] | park | in | X, Y, W, H take expressions, as Pen's fields do (pen §4.1). The other fields can wait. **J** |
| B8.3 | Reorder layers (smart selection) | [~] | park | in | Free-placement tool; a web page orders children with auto layout (F8). F, **J** |
| B8.4 | Duplicate, resize, delete inside | [~] | park | in | Same. F, **J** |
| B9.8 | Copy and paste properties | [~] | park | in | Works; the leftovers are small. F, **J** |
| B11.2 | Masks | [~] | park | in | Paper has no masks (paper:figma). Image in a rounded box is an image fill plus clip content, both built. Alpha masks would be CSS `mask-image`. **J** |
| B12.4 | Combine guides and constraints | [~] | park | in | F. **J** |

### C. Shapes, vectors, drawing and illustration (35 unbuilt: keep 1, simplify 2, park 32)

Paper calls its own vector editing "just getting started": no booleans, no convert-to-path yet
(paper:svg). On a web page, logos and illustrations arrive as SVG or images and icons come from the icon
library (built). So vector editing stops where it is.

| Id | Function | Now | Verdict | Lead | Why |
|:--|:--|:--|:--|:--|:--|
| C1.1 | Shape menu and modifiers | [~] | park | in | Left: Alt from centre while drawing, and Arrow. **J** |
| C1.4 | Arrow | [~] | park | in | Pen has no arrow type (pen §3.2). On a page an arrow is an icon. **J** |
| C1.6 | Arc, ring, sector | [ ] | park | in | Pen has it (pen §3.2); `pen.md` §9 already ruled it out as niche. **J** |
| C2.1 | Corner radius, whole shape | [~] | simplify | in | Rectangles, frames and images are what CSS `border-radius` covers: done. Park radius on polygons and paths; a canvas handle is optional. **J** |
| C2.2 | Per-corner radius | [ ] | keep | in | Both have it (pen §3.2, paper:log Sep 2025). CSS `border-radius` with four values. Same work as D6.2 |
| C2.3 | Radius on vector points | [ ] | park | park | F |
| C2.4 | Corner smoothing | [ ] | park | park | F. No widely supported CSS form. **J** |
| C3.2 | Shape builder | [ ] | park | park | F. On Paper's long-term list only (paper:svg) |
| C4.1 | Vector model | [~] | park | in | Vector networks are Figma's. Independent handles and several contours only matter if SVG must become editable layers (see C12.1). **J** |
| C4.4 | Path fill rule | [ ] | park | park | P. Boolean results already store holes as keyholed paths (code: `vector/triangulate.rs`) |
| C5.3 | Curves and bezier handles | [~] | park | in | Mirrored handles only. Pen breaks symmetry (pen §4.2). First row to return if DP2 hits it. **J** |
| C5.4 | Straighten a segment | [ ] | park | in | P. **J** |
| C5.5 | Close paths, join points | [~] | park | in | Left: join. **J** |
| C5.6 | Delete points, segments, handles | [~] | park | in | Left: delete and heal. **J** |
| C5.7 | Cut | [ ] | park | park | Illustration |
| C5.8 | Lasso (points) | [~] | park | park | F |
| C5.9 | Bounding box for several points | [ ] | park | park | F |
| C5.10 | Eraser and split vector | [~] | park | park | F |
| C5.11 | Paint closed regions | [ ] | park | park | F |
| C5.12 | Edit several vector layers | [ ] | park | park | F |
| C5.13 | Duplicate points | [ ] | park | park | P |
| C6.1 | Switch Design / Draw | [~] | park | park | F (Figma Draw) |
| C7.1–C7.3 | Pencil tool, brushes, custom brushes | [~] [~] [ ] | park | park | F. Draft keeps its Draw mode |
| C8.1–C8.2 | Variable width tool, width profiles | [~] [ ] | park | park | F |
| C9.3–C9.5 | Simplify, offset, swap fill and stroke | [ ] ×3 | park | park | F |
| C10.1–C10.2 | Pattern fill or stroke, repeat | [ ] ×2 | park | park | F. Image fills already tile (D10.3) |
| C11.1 | Text on a path | [ ] | park | park | F. No CSS form outside SVG |
| C12.1 | Import SVG as vectors | [~] | simplify | in | Both peers turn SVG into layers (pen §4.8, paper:svg). Smaller version: the SVG stays one node, goes inline in the export, and takes a colour override. Conversion to editable points waits for C4.1. **J** |
| C12.2 | Vectorize image | [ ] | park | park | P; an online, paid service in Pen (pen §4.8) |

### D. Fill, stroke, effects and images (43 unbuilt: keep 7, simplify 8, park 28)

| Id | Function | Now | Verdict | Lead | Why |
|:--|:--|:--|:--|:--|:--|
| D1.1 | Manage and stack fills | [~] | simplify | in | Up and down buttons instead of drag. Stacked fills are CSS multiple backgrounds; both peers stack (pen §3.5, paper:log Jan 2026). **J** |
| D1.3 | Gradients | [~] | keep | in | A gradient bar with stops, and angular as CSS `conic-gradient`. Pen has angular (pen §3.5), Paper edits gradients on the canvas (paper:log Dec 2025) |
| D1.4 | Diamond gradient | [ ] | park | park | No CSS form; Paper turns it into a radial (paper:figma) |
| D1.5 | Mesh gradient | [ ] | park | park | P. No CSS form; in Paper it is a shader |
| D1.6 | Pattern fill | [ ] | park | park | F. Tiled image fills exist (D10.3) |
| D2.1 | Colour picker | [~] | keep | in | Design still uses egui's stock picker. Both peers have a real one; the kit designs it (G-07) |
| D2.2 | Colour models | [~] | simplify | in | Hex, RGB, HSL fields, and paste any CSS colour string (both accept them: pen §3.5, paper:log Dec 2025). Park P3 and OKLCH storage: Paper only. **J** |
| D2.3 | Contrast check | [~] | simplify | in | Show the ratio `design_check` already computes in the picker. F, **J** |
| D3.1 | Eyedropper | [~] | keep | in | Both have `I` (pen §4.2, paper:log). Reuse Draft's |
| D3.2 | Sample and create styles or variables | [~] | keep | in | "Create a variable from this colour" only; Paper added it in Sep 2026 (paper:log). No colour styles (H1.1) |
| D4.1 | Selection colors | [ ] | park | in | Paper has it (paper:log Nov 2025), Pen does not. Restyling goes through tokens (DA2, 3 calls). Returns with web import. **J** |
| D5.1 | Stroke paints | [~] | park | in | One solid stroke is what a CSS border is. Gradient strokes have no CSS form (paper:figma) |
| D5.3 | Per-side weight | [~] | keep | in | CSS `border-top` and friends: dividers, table rows, nav bars, inputs. Pen has it (pen §3.6) |
| D5.5 | Arrowheads | [~] | park | in | F. Connectors keep theirs. **J** |
| D5.6 | Joins, miter angle | [~] | park | in | Vector detail. **J** |
| D5.8 | Width profile | [~] | park | park | F |
| D5.9 | Brush stroke | [~] | park | park | F |
| D5.10 | Dynamic stroke | [ ] | park | park | F |
| D5.12 | Scale vs resize strokes | [~] | park | in | The Scale tool is built (B6.4). **J** |
| D6.2 | Per-corner radius | [ ] | keep | in | Same work as C2.2 |
| D6.3 | Corner smoothing | [ ] | park | park | F |
| D7.4 | Layer blur | [~] | simplify | in | Keep the canvas approximation; write CSS `filter: blur()` in the export (K2.3). **J** |
| D7.5 | Background blur | [~] | keep | in | Both have it (pen §3.7, paper:log Mar 2026). CSS `backdrop-filter`; glass nav bars are a web staple. Draw it on the canvas |
| D7.6 | Glass | [ ] | park | park | Paper falls back to background blur (paper:figma) |
| D7.7 | Noise | [ ] | park | park | No CSS form; dropped by Paper on Figma paste (paper:figma) |
| D7.8 | Texture | [ ] | park | park | Same |
| D7.9 | Effect render order | [~] | park | in | CSS fixes the order; the export decides it. **J** |
| D8.1–D8.5 | Shaders: fill, effect, catalogue, parameters, animated | [ ] ×5 | park | in | Both peers have them (pen §3.5, paper:roadmap). Not needed to design or ship a page, and the dearest item on the list: a GPU pass in the app, in the raster renders and in the export. `ROADMAP.md` already leaves D8 out of Design 1.0. **J**, the most debatable call here |
| D9.2 | Layer blend mode | [~] | simplify | in | Stored and in the SVG, so `design_render` is right. Write CSS `mix-blend-mode` in the export; blending on the live canvas waits for a GPU pass. **J** |
| D9.3 | Fill and stroke blend mode | [ ] | park | park | Pen has it per fill (pen §3.5). Rare. **J** |
| D9.4 | Effect blend mode | [ ] | park | park | Same |
| D9.5 | Blend mode catalogue | [~] | simplify | in | Same as D9.2: the 16 stored modes are CSS's 16 |
| D10.1 | Add images | [~] | park | in | A media card exports as `<img>`, which is what a page wants. Image fills on shapes exist (D10.3). **J** |
| D10.2 | Place in batch | [~] | park | in | F. **J** |
| D10.5 | Rotate image fill 90° | [ ] | park | in | F. **J** |
| D10.6 | Image adjustments | [~] | simplify | in | Export the three that exist as CSS `filter` (Paper's filter panel, paper:log Jan 2026). Park adjustments on fills. **J** |
| D10.8 | Video and GIF fill | [~] | simplify | in | Export a video card as `<video autoplay muted loop>`; park video as a fill. Not checked whether a video card exports today. **J** |
| D10.9 | Remove background | [ ] | park | in | Needs a model or a service; paid and online in Pen (pen §4.8). **J** |
| D10.10 | Vectorize image | [ ] | park | park | Same |

### E. Text and typography (27 unbuilt: keep 1, simplify 6, park 20)

The canvas text engine sets the limit here: egui cannot pick OpenType features or do bidi (recount, E6.1,
E10.1). Anything that needs a shaper is parked as one block until that changes.

| Id | Function | Now | Verdict | Lead | Why |
|:--|:--|:--|:--|:--|:--|
| E1.3 | Multi-edit text | [ ] | simplify | in | Family, size, weight and colour across a multi-selection, through B5.1. No multi-caret editing. F, **J** |
| E1.4 | Text on a path | [ ] | park | park | F |
| E1.5 | Non-typographic properties | [~] | simplify | in | Gradient fill on text only: CSS `background-clip: text`, a common headline look; Paper has it (paper:log Sep 2025). Park stroke and image on glyphs. **J** |
| E2.4 | Vertical trim | [ ] | park | in | F. A new CSS property (`text-box-trim`), not in every browser. Canvas and export agree without it. **J** |
| E3.3 | Font size | [~] | simplify | in | Per-span size, with E12.1 |
| E3.8 | Wrap style (balance, pretty) | [ ] | park | in | CSS `text-wrap` exists, but neither peer documents it, and canvas and export agree without it. If wanted later: `balance` on headings only. F, **J** |
| E3.9 | Type settings panel and preview | [ ] | park | park | F |
| E4.2 | Paragraph indent | [ ] | park | park | F |
| E4.3 | Hanging quotes | [ ] | park | park | F |
| E5.4 | List spacing | [ ] | park | in | F. Lists in Design labels already measure and export as plain text (section 5). **J** |
| E5.5 | Hanging lists | [ ] | park | park | F |
| E5.6 | Bullet and counter style | [ ] | park | in | F. **J** |
| E6.1 | Number options | [ ] | park | park | F. Needs a shaper |
| E6.2 | OpenType features | [ ] | park | in | Paper has them (paper:log Mar 2026), Pen does not (paper:cmp). CSS `font-feature-settings`. Blocked by the text engine. **J** |
| E6.3 | Variable fonts | [ ] | park | in | Paper has axes (paper:log Nov 2025), Pen does not. Static faces per weight (built, Google Fonts) already cover CSS `font-weight`. **J** |
| E7.4 | Source priority and version conflicts | [~] | park | in | F. **J** |
| E7.5 | Missing fonts | [~] | simplify | in | A list in the app with replace-one; `design_check` already finds them. Matters once imports exist. **J** |
| E7.6 | Fallback font | [~] | park | in | Goes with E10 |
| E8.2 | Smart quotes and symbols | [ ] | park | park | F |
| E8.3 | Icon fonts | [~] | park | in | The Icon item and `icon_search` cover icons. F, **J** |
| E9.3 | Preview, follow, edit links | [~] | simplify | in | Edit the URL in the app and write `<a href>` in the export (today no link is exported: code). Park the hover preview. **J** |
| E10.1 | RTL and bidi | [ ] | park | park | Blocked by the text engine |
| E10.2 | CJK text | [ ] | park | park | Both peers render CJK (pen §3.8, paper:log Sep 2026). Parked knowingly |
| E11.1 | Flatten text | [ ] | park | park | A page keeps text as text |
| E11.2 | Outline text | [ ] | park | park | Same |
| E12.1 | Mixed styles in one layer | [~] | simplify | in | Per-span size and weight on top of bold, italic, colour, link; exported as `<span>`. Paper shipped rich text in Oct 2026 (paper:log); Pen has one style per text (pen §3.8). Park per-span spacing. **J** |
| E12.2 | Apply text styles | [~] | keep | in | Create and edit a text style in the app; agents already can (DA8). No colour or effect styles |

### F. Auto layout and layout (13 unbuilt: keep 4, simplify 2, park 7)

Layout is already ahead of both peers: grid, wrap, min and max, constraints.

| Id | Function | Now | Verdict | Lead | Why |
|:--|:--|:--|:--|:--|:--|
| F1.2 | Suggest auto layout | [ ] | park | in | F. Agents never need it. **J** |
| F3.2 | Auto gap and distribution | [~] | keep | in | CSS `justify-content: space-around` and `space-evenly`. Pen has space-around (pen §3.4). Small |
| F4.2 | On-canvas padding and gap handles | [~] | park | in | Paper has them (paper:log Jan 2026). The values edit in the panel. DP1's friction log decides. **J** |
| F5.2 | Text baseline alignment | [ ] | keep | in | CSS `align-items: baseline`: icon next to a label, price next to its unit. Pen lacks it (pen §3.4) |
| F6.5 | Fallback size for dynamic sizes | [ ] | park | in | P, a detail of the `.pen` schema |
| F8.1 | Reorder children | [~] | simplify | in | Arrow keys reorder in the flow, as in Pen (pen §4.3). Park canvas drag. **J** |
| F8.2 | Add children by dragging | [~] | keep | in | Drop at the slot under the pointer, not at the end. Basic for building by hand. **J** |
| F8.3 | Duplicate inside the flow | [~] | keep | in | Ctrl+D puts the copy after the original, as `design_apply` `copy` does. Small |
| F8.5 | Canvas stacking | [ ] | park | in | F. Only matters with negative gaps. **J** |
| F9.3 | Reorder tracks | [ ] | park | in | Grid extras: Pen has no grid (pen §3.4), Paper's is planned (paper:roadmap) |
| F9.4 | Delete tracks | [~] | park | in | Same |
| F9.9 | Add, move and swap grid objects | [~] | simplify | in | Column and row start fields in the panel (MCP has them). Park drag to a cell and swap. **J** |
| F10.1 | Include stroke in layout | [ ] | park | in | Pen has the option (pen §3.4). Today layout ignores strokes and the export writes them as inset shadows, so both agree (code). Revisit only if K2.3 moves to real `border`. **J** |

### G. Components (42 unbuilt: keep 9, simplify 6, park 27)

Paper has no components yet (paper:roadmap, paper:log Sep 2026; Pen says the same of it on
[pen.dev/compare/paper](https://www.pen.dev/compare/paper)). So the bar is Pen's: components, instances,
overrides, variants, simple slots. The gap that matters is the recount's: the app can use components but
not author them.

| Id | Function | Now | Verdict | Lead | Why |
|:--|:--|:--|:--|:--|:--|
| G1.2 | Create several components at once | [~] | park | in | F. **J** |
| G1.3 | Turn a component back into a layer | [~] | park | in | Undo or detach do it. **J** |
| G1.4 | Delete and restore a main | [~] | park | in | F. **J** |
| G1.6 | Component derived from an instance | [ ] | park | in | P, a `.pen` schema feature with no documented UI |
| G2.3 | Component details modal and playground | [ ] | park | park | F |
| G2.4 | Quick insert from the keyboard | [ ] | park | in | The Assets panel and agents insert. F, **J** |
| G3.4 | Replace nodes inside an instance | [ ] | simplify | in | Only replacing the children of a slot frame: the mechanism Pen's slots use (pen §3.9). Park replacing any node |
| G3.7 | Push overrides to the main | [ ] | park | park | F |
| G4.1 | Instance menu | [~] | keep | in | Swap the instance's own main from the panel; MCP `instance_set` already does it |
| G4.2 | Replace by dragging from Assets | [ ] | park | in | One way to swap (G4.1) is enough. F, **J** |
| G4.3 | Replace with quick insert | [ ] | park | in | Same |
| G4.4 | Swap from the context menu | [ ] | park | in | Same |
| G4.5 | Bulk library swap | [ ] | park | park | Needs libraries |
| G7.1 | Component set | [~] | keep | in | Done once G7.5 has an app entry |
| G7.2 | Variant properties and values | [~] | keep | in | Set a variant's values in the app. Pen has variant axes (pen §3.9) |
| G7.4 | Create variants | [ ] | keep | in | "+ Add variant" duplicates the selected variant. **J** on the shape |
| G7.5 | Combine as variants | [~] | keep | in | One app action over `component_combine` |
| G7.9 | Manage variant properties and values | [ ] | simplify | in | Rename a property or a value. Park reorder. **J** |
| G7.10 | Multi-edit variants | [ ] | park | in | F. **J** |
| G8.2 | Boolean property | [~] | keep | in | Define it in the app, and after the component exists (today not even MCP can). A React prop |
| G8.3 | Text property | [~] | keep | in | Same |
| G8.4 | Instance swap property | [~] | park | in | Stays MCP-defined; a slot covers "pass a component in". F, **J** |
| G8.5 | Preferred instances | [ ] | park | park | F |
| G8.6 | Change a layer's linked property | [ ] | park | in | F. **J** |
| G8.7 | Change a property's default | [ ] | simplify | in | Editable where the property is defined; part of G8.2 and G8.3. **J** |
| G8.8 | Unlink, rename, reorder, delete properties | [ ] | simplify | in | Rename and delete. Park reorder. **J** |
| G8.9 | Expose nested instances | [~] | park | in | Overrides reach nested instances by key path through MCP. F, **J** |
| G9.1 | Slots: create | [ ] | keep | in | Mark a frame of a main as a slot. Pen's slot is this (pen §3.9); Paper promises slots (paper:roadmap). In React it is `children` |
| G9.2 | Slots: settings on the main | [ ] | park | in | F: minimum, maximum, only preferred |
| G9.3 | Slots: preferred instances | [ ] | park | in | Pen's suggestions don't restrict anything (pen §3.9). **J** |
| G9.4 | Slots: limits and warnings | [ ] | park | in | F |
| G9.5 | Slots: add and edit content in the instance | [ ] | keep | in | The point of a slot. F+P |
| G9.6 | Slots: what can change on the slot layer | [ ] | simplify | in | One rule: the slot's children are free, its own layout follows the main. **J** |
| G9.7 | Slots: hide an unused slot | [ ] | park | in | P. An empty slot can simply take no room. **J** |
| G9.8 | Slots: reset and clear | [ ] | park | in | Instance reset is built. F, **J** |
| G9.9 | Slots: remove from the main | [ ] | park | in | Unmarking the frame is part of G9.1. F |
| G9.10 | Slots: component properties | [ ] | park | in | F |
| G9.11 | Slots: migrate placeholders | [ ] | park | in | F; nothing to migrate from |
| G10.1 | Name components | [~] | park | in | Left: `/` grouping. **J** |
| G10.2 | Organise by file structure | [ ] | park | park | F |
| G10.3 | Description and documentation link | [ ] | simplify | in | One description field on a main, returned by `design_read`: context for agents, as Pen's `context` (pen §3.3). No link. **J** |
| G11.2 | Breaking and non-breaking changes | [~] | park | park | F |

### H. Styles, variables and libraries (29 unbuilt: keep 2, simplify 7, park 20)

Neither peer has styles in Figma's sense: Pen has variables only, Paper has tokens only (pen §3.10,
paper:tokens). Text styles stay because they are built and DA8 uses them; colour and effect styles go.

| Id | Function | Now | Verdict | Lead | Why |
|:--|:--|:--|:--|:--|:--|
| H1.1 | Style types and model | [~] | park | in | Text styles only. Colours are variables in both peers. F |
| H1.2 | Create styles | [~] | keep | in | "+" for a text style in the app (with E12.2) |
| H1.5 | Edit a style | [~] | keep | in | Same |
| H1.6 | Organise styles | [~] | park | in | F. **J** |
| H1.7 | Copy, duplicate, delete, move styles | [~] | simplify | in | Delete in the app. **J** |
| H2.3 | Create, duplicate, copy, delete variables | [~] | simplify | in | "Copy as CSS" for the selected variables, which is how Paper shares tokens (paper:tokens). **J** |
| H2.4 | Edit variables (panel, bulk) | [~] | park | in | F. **J** |
| H2.5 | Variable scoping | [ ] | park | in | F |
| H2.9 | Import and export tokens (DTCG JSON) | [ ] | simplify | in | **CSS custom properties in and out, no DTCG.** Neither peer has a token file format: Pen has no native import or export (pen §4.5), Paper copies tokens as CSS and reads the codebase's CSS variables through the agent (paper:tokens). Run DA-W3 first: it may pass with what exists |
| H2.10 | Variables when copying between files | [~] | simplify | in | A paste brings the variables it uses, by name; no conflict dialog. Paper's copied tokens don't sync either (paper:tokens). **J** |
| H2.11 | Extended collections (multi-brand) | [ ] | park | park | F |
| H3.4 | Mode conflicts | [ ] | park | park | Needs libraries |
| H3.5 | Variables in variant properties | [ ] | park | in | F |
| H4.2 | Colour variables | [~] | simplify | in | Bind shadow colours and gradient stops, written as `var()`. Park image. **J** |
| H4.4 | String variables | [~] | park | in | Text content comes from the agent, as in Paper's "real content" guide (paper:mcp). **J** |
| H4.6 | Variables inside styles | [ ] | park | in | F |
| H6.1–H6.5, H6.7–H6.11 | Libraries: publish, updates, hide, unpublish, add or remove, review, swap, move, paste across, descriptions | [ ] ×10 | park | in | Pen has file libraries that update on reopen (pen §4.4); Paper has none (paper:tokens). One site is one project, with its components on a page (DA11). `ROADMAP.md` already leaves H6 out of 1.0. When a second project must share a system, bring back H6.1, H6.5 and H6.2 in Pen's shape: another project of the workspace, reloaded on open, no publish or review step. **J** |
| H6.12 | Library analytics | [ ] | park | park | F |
| H7.1 | UI kits and bundled systems | [ ] | simplify | in | One web kit (button, input, card, nav, from DA8) shipped as a Design project template; templates on new project exist (A1.1). Pen bundles shadcn (pen §4.4), Paper promises kits (paper:roadmap). Needs no library. **J** |
| H8.1 | Check designs | [~] | simplify | in | Show `design_check`'s list in the app. Park the check against variables. **J** |

### I. Collaboration, history and import (44 unbuilt: simplify 4, park 40)

> **Overridden by the owner (2026-12-03): the whole part stays in scope.** The verdicts below are the
> review's proposal only; no row of part I is parked.

Pen is single-user: no multiplayer, read-only snapshot links, comments on those snapshots (pen §4.12).
Paper is multiplayer (paper:cmp). Everything that needs a server belongs to the paid-service plan, not
to this cut. The natural thing to share from a web design is the exported page.

| Id | Function | Now | Verdict | Lead | Why |
|:--|:--|:--|:--|:--|:--|
| I1.1 | Real-time co-editing | [~] | park | in | Agents edit live, which is the part Pen has. A second person needs a server |
| I1.2–I1.5 | Avatars and cursors, follow, spotlight, people limits | [ ] ×4 | park | park | Server |
| I2.1–I2.3 | Cursor chat, audio, stamps | [ ] ×3 | park | park | Server |
| I3.1 | Comment mode | [~] | simplify | in | The Comment tool and `C` in Design. The A4.2 note says the tool was already added to Design's toolbar; if so this is nearly done. Both peers have `C` |
| I3.2 | Create and anchor a comment | [~] | simplify | in | Anchor to a layer and follow it. No text range or region. **J** |
| I3.3 | Content: formatting, emoji, images | [~] | park | in | Left: image attachments. **J** |
| I3.4 | Mentions | [~] | park | in | Notifications need other people |
| I3.5 | Threads: reply and react | [~] | park | in | Replies work. **J** |
| I3.6 | Show and hide comments | [~] | park | in | **J** |
| I3.7 | Comment list | [ ] | park | in | Agents have `comment_list`; a panel earns its place when reviews are shared. **J** |
| I3.11 | Comments when the anchored layer changes | [ ] | park | in | Covered by the simple rule in I3.2. **J** |
| I3.12 | Unread, link, notifications | [ ] | park | in | Needs other people |
| I4.1 | Share dialog and model | [~] | park | in | The local modal is built; the rest is server |
| I4.2–I4.4 | Permission levels, link access, invite | [ ] ×3 | park | in | Server |
| I4.5–I4.6 | Inherited permissions, request access | [ ] ×2 | park | park | Server |
| I4.7–I4.8 | Update the snapshot, revoke the link | [ ] ×2 | park | in | P, server |
| I4.9 | Open and download a shared design | [~] | park | in | The one-file archive is built; a link needs a server |
| I5.4 | View an earlier version | [~] | park | in | Neither peer has version history at all (pen §4.13; none on Paper's pages). Compare and restore are built. **J** |
| I5.6 | Duplicate a version | [ ] | park | in | Same |
| I5.7 | Share a link to a version | [ ] | park | in | Server |
| I6.1–I6.10 | Branching | [ ] ×10 | park | park | F. Neither peer |
| I7.1 | Import a Figma file (.fig) | [ ] | park | in | Pen imports `.fig` (pen §4.11); Paper does not: clipboard paste, and its own guide moves a Figma system with the two MCP servers side by side (paper:figma, paper:mcp). A `.fig` parser is a large, brittle job on a closed format. Use the agent bridge and say so in `design_guide`. **J** |
| I7.2 | Import Sketch files | [ ] | park | park | F |
| I7.3 | Paste from other tools | [~] | simplify | in | Pasted SVG markup becomes the same SVG node as a file (C12.1). Park the Figma clipboard. **J** |
| I7.4 | Import web pages as layers | [ ] | simplify | in | Both peers have it (pen §4.11, paper:html). Smaller version, Paper's: HTML with **inline styles** in, flex and grid become auto layout; no browser, no extension. First test is our own export, round-tripped (DA-W4). **J** on the shape |
| I8.1 | Where each tool runs | [~] | park | in | A platform decision, not a Design function |

### K. Export to SVG and code (7 unbuilt: keep 3, simplify 2, park 2)

| Id | Function | Now | Verdict | Lead | Why |
|:--|:--|:--|:--|:--|:--|
| K1.3 | Fidelity and limits (SVG) | [~] | park | in | SVG is for assets; 0.64 % off in DA6 is enough. **J** |
| K1.4 | Export a logo or icon | [~] | simplify | in | A format and scale preset per frame, as both peers' export panels have (pen §4.14, paper:log Oct 2025). Park the "export assets" list. **J** |
| K2.3 | Code quality | [~] | keep | in | **The first thing to build.** The export writes one solid colour per box and lists gradients, image fills, extra fills and every effect in `notes` (code: `export/code.rs:298`). See section 5 for what K2.2 also lacks |
| K3.1 | HTML + CSS + JS | [~] | simplify | in | No JS. Modes already switch with `data-mode`; add `prefers-color-scheme`. **J** |
| K3.3 | React + CSS | [ ] | keep | in | Paper's launch feature (paper:log Sep 2025); Pen leaves React to the agent (pen §4.10). One `.tsx` per component: properties as props, variants as a union prop, the slot as `children` |
| K4.3 | Menu and shortcut | [~] | keep | in | Copy as HTML, Tailwind, React in the context menu, with a shortcut. Both have one (pen §5.1, paper:log Dec 2025). Small |
| K4.4 | Destination | [~] | park | in | A folder is enough; no zip. **J** |

## 4. Where I disagree with the lead's proposal

I agree with all 81 parks. No row the lead parks should come back. The disagreements are rows the lead
leaves in scope:

1. **Shaders (D8.1–D8.5): park.** The lead keeps them. Both peers have shaders, so this is the one cut that
   costs peer standing. But a page ships without them, they are the dearest item on the list, and
   `ROADMAP.md` already excludes them from Design 1.0. Our animated answer is Motion, which neither peer has
   (pen §4.7; no timeline on Paper's roadmap or build log). If the owner wants them anyway, the smallest
   version is D8.1 and D8.4 with three to five bundled shaders, after the top 10. Paper Shaders is open
   source; check its licence before relying on it.
2. **Slots: 3 rows, not 11.** The lead keeps "slots". Figma's eleven rows (limits, preferred instances,
   migration) are enterprise weight. Pen's slot is a frame whose children an instance may replace
   (G9.1, G9.5, G9.6 over G3.4), and that is also what `children` is in React.
3. **DTCG tokens (H2.9): CSS custom properties instead.** Neither peer reads or writes DTCG. Both move
   tokens as CSS variables, mostly through the agent.
4. **`.fig` import (I7.1): park.** Paper has none and is not judged for it. The agent bridge covers the job.
5. **Variable fonts, OpenType, text-wrap (E6.3, E6.2, E3.8): park.** OpenType is blocked by the canvas text
   engine. Static weights already give every CSS `font-weight`. `text-wrap` is in neither peer, and without
   it canvas and export still agree.
6. **Libraries (H6, 10 rows the lead keeps): park all; ship one web kit as a project template (H7.1).** A
   template copy is not a synced library, and that is enough while one project is one site.
7. **Vector editing (C1.1, C1.4, C1.6, C4.1, C5.3–C5.6): park.** The lead parks the illustration rows but
   keeps these eight. Paper is a peer with less vector editing than we already have.
8. **Server sharing (I4.1–I4.4, I4.7–I4.9, I5.7) and most of comments (I3.3–I3.12): park.** The lead parks
   only inherited permissions and request access. All of it needs a server or other people; Pen is
   single-user.
9. **Leftovers of built rows in A and B (16 rows): park.** They are remainders (OS registration, flip,
   smart-selection reorder, masks) with no tie to the web target.
10. **What the lead's list does not rank: K2.3 comes first.** The lead's keeps name React export and
    background blur but not the plain fact that today's HTML export drops every gradient, image fill and
    effect. Nothing else on the keep list shows up in a hand-off until that is fixed.

## 5. Built rows that are not web-ready, or not worth more work

Marked `[x]` in the list. Short, by weight.

Built, but the web target shows a hole (fix under K2.3):

| Row | Problem | Source |
|:--|:--|:--|
| K2.2 Design to code mapping | Marked built, but the export only writes `div`, `p`, `img` and inline `svg`. No chosen tag (`header`, `nav`, `button`, `h1`), no `<a>`, no `alt`, no `<span>` runs, no shared class per component (K2.2.1, K2.2.6, K2.2.7, K2.2.9, K2.3.3 of the spec) | code: `export/code.rs:134`, `:298` |
| K3.2 HTML + Tailwind | Same tree, so the same holes; never compared by pixels | recount, DA6 |
| D10.3 Image fill modes | Drawn on the canvas, dropped by the code export (first solid colour is used) | code: `export/code.rs:298` |
| D7.2, D7.3 Shadows | Drawn and in the SVG; not in the CSS | same |
| E5.1–E5.3 Lists | Drawn as lists, measured and exported as plain text. Export `<ul>` / `<ol>`, or turn lists off in Design labels | recount, caveat on E5 |
| D5.2 Stroke position | CSS has inside (`border`) and outside (`outline`), as Paper's two panels; centre has no CSS form. Default boxes to inside | paper:figma, **J** |
| D5.7 Dashed strokes | CSS cannot set dash lengths; the export will approximate | paper:figma |
| E8.1 Emoji | Monochrome glyphs on the canvas; a browser shows colour emoji | design-gap, **J** |

Built, harmless, not worth extending for web pages (my judgment):

- **B13.1–B13.3 3D transform and perspective.** Beta, Figma only, PNG output only. `ROADMAP.md` left it out
  of 1.0. Keep it behind its beta mark; add nothing.
- **C3.1 booleans, C9.1 outline stroke, C9.2 / B11.1 flatten, C1.7–C1.8 polygon and star.** They export as
  inline SVG, so they cost nothing. No further vector work.
- **B8.1–B8.2 smart selection, B1.1 Slice, A6.4 pixel preview.** Figma-only helpers for free placement and
  pixel work. Leave as they are.
- **Arrow and Pencil in Design's toolbar (A4.2).** Illustration tools in a web-page mode. They are in the
  owner's kit (G-13), so this is only a flag, not a proposal to remove them.

Gaps the list does not name (my judgment, for the scenario work, not new rows to count):

- A link on any layer, not only on a text span, exported as `<a>`.
- A variant axis named State (hover, focus, disabled) exported as CSS pseudo-classes.
- Responsive pages: both peers do one frame per breakpoint and let the agent write the media queries
  (pen §4.3, paper:mcp). Paper adds breakpoint tokens. Do not build a breakpoint system; DA5 and DA9 are
  the tests.

## 6. Counts before and after

"Before" is the recount's per-part line (the summary table at the top of `function-recount.md`, 191 / 130 /
164, predates the A/B updates). In part I, 20 of the partial and missing rows need a server. "After" counts
the rows still in scope with their current status; a simplified row keeps its status and has less left to
do.

| Part | Rows | Before: built / partial / missing / server / n/a | After, in scope: built / partial / missing | Parked |
|:--|--:|:--|:--|--:|
| A File, interface, canvas | 57 | 45 / 6 / 3 / 2 / 1 | 45 / 1 / 0 | 10 |
| B Layers, selection, transform | 58 | 47 / 10 / 0 / 1 / 0 | 47 / 1 / 0 | 10 |
| C Shapes, vectors, drawing | 47 | 12 / 14 / 21 / 0 / 0 | 12 / 2 / 1 | 32 |
| D Fill, stroke, effects, images | 56 | 12 / 23 / 20 / 0 / 1 | 12 / 14 / 1 | 28 |
| E Text, typography | 53 | 26 / 9 / 18 / 0 / 0 | 26 / 6 / 1 | 20 |
| F Auto layout | 43 | 28 / 7 / 6 / 0 / 2 | 28 / 5 / 1 | 7 |
| G Components | 63 | 20 / 13 / 29 / 0 / 1 | 20 / 6 / 9 | 27 |
| H Styles, variables, libraries | 46 | 15 / 11 / 18 / 0 / 2 | 15 / 7 / 2 | 20 |
| I Collaboration, history, import | 54 | 10 / 12 / 32 / 0 / 0 | 10 / 3 / 1 | 40 |
| K Export to SVG and code | 16 | 8 / 6 / 1 / 0 / 1 | 8 / 4 / 1 | 2 |
| **Total** | **493** | **223 / 111 / 148 / 3 / 8** | **223 / 49 / 17** | **196** |

| | Unbuilt rows in scope | Partial | Missing | Server | Parked |
|:--|--:|--:|--:|--:|--:|
| Today | 262 | 111 | 148 | 3 | 0 |
| Lead's proposal | 181 | 102 | 77 | 2 | 81 |
| This file | 66 (28 keep, 38 simplify) | 49 | 17 | 0 | 196 |
| This file, part I back in scope (owner, 2026-12-03) | 106 | 58 | 48 | 0 | 156 |

With part I in scope, the rows in scope are 223 built, 58 partial and 48 missing (329 rows, 68 % built).
Part I keeps its recount status: 10 / 12 / 32, with 20 of those rows needing a server.

Verdicts by part (keep / simplify / park): A 1 / 0 / 10 · B 0 / 1 / 10 · C 1 / 2 / 32 · D 7 / 8 / 28 ·
E 1 / 6 / 20 · F 4 / 2 / 7 · G 9 / 6 / 27 · H 2 / 7 / 20 · I 0 / 4 / 40 · K 3 / 2 / 2.

## 7. The top 10, in build order

Ordered for web pages: first what makes the hand-off true, then what CSS draws that the model cannot hold,
then what a person needs to author, then React. The order is my judgment. Each step should be driven by
the scenario named, not by the row.

| # | Rows | What | Why here | Scenario |
|:--|:--|:--|:--|:--|
| 1 | K2.3 (with K2.2's holes) | CSS for everything already designable: gradients, image fills, stacked fills, shadows, layer blur, blend mode; a tag per frame, `<a href>`, `alt`, heading tags | No model change, export only. Until it lands, nothing styled survives the hand-off | DA-W1 |
| 2 | D5.3 | Per-side stroke → `border-*` | Dividers, table rows, nav bars, inputs. Not expressible today, by a person or an agent | DA-W1 |
| 3 | C2.2, D6.2 | Per-corner radius → four-value `border-radius` | Cards, tabs, sheets. Both peers have it | DA-W1 |
| 4 | D7.5 (with D7.4) | Background blur drawn on the canvas, `backdrop-filter` in the CSS | Stored today and shown as "Soon"; what you see must be what you export | DA-W1 |
| 5 | D2.1 (with D2.2, D3.1, D3.2) | A real colour picker: hex, RGB, HSL, any CSS colour pasted, eyedropper, "create variable" | The most used popup in a design tool is still egui's stock one | DP-W1 |
| 6 | D1.3 | Gradient bar with stops; angular as `conic-gradient` | A person cannot edit a gradient comfortably today | DP-W1 |
| 7 | G7.5, G7.4 (with G7.1, G7.2, G7.9) | Variants made and extended in the app | Sets exist but only an agent can create one | DP-W2 |
| 8 | G8.2, G8.3 (with G8.7, G8.8) | Text and boolean properties defined in the app, also after the component exists | Not even MCP can add one later; they become React props | DP-W2, DA-W2 |
| 9 | G9.1, G9.5, G9.6 over G3.4 | A slot, Pen-sized | Cards and sections with free content; `children` in React | DA-W2 |
| 10 | K3.3 (with K4.3) | React + CSS: a `.tsx` per component, props, variant union, `children`; "Copy as" in the menu | Paper's headline export; needs 7–9 to be worth it | DA-W2 |

Next after the ten, in this order: flex completeness (F5.2 baseline, F3.2 space-around, F8.2 and F8.3,
small and cheap); text styles in the app (E12.2, H1.2, H1.5); per-span size and weight (E12.1, E3.3);
HTML import (I7.4), which both peers have and which comes this late only because an agent can already
rebuild a page with `design_apply`; tokens in from CSS (H2.9); the web kit template (H7.1).

DP1 has still not been run by a person. Its friction log outranks this order for anything about building by
hand.

## 8. Sources and limits

Paper, read 2026-12-03:

- Roadmap: https://paper.design/roadmap (`paper:roadmap`)
- Build log: https://paper.design/build-log (`paper:log`)
- Tokens: https://paper.design/docs/tokens (`paper:tokens`)
- Vector editing: https://paper.design/docs/svg (`paper:svg`)
- Paste from Figma, with its translation notes: https://paper.design/docs/paste/figma (`paper:figma`)
- Paste from HTML: https://paper.design/docs/paste/html (`paper:html`)
- MCP server and guides: https://paper.design/docs/mcp (`paper:mcp`)
- Paper vs Pencil: https://paper.design/compare/pencil (`paper:cmp`); Paper vs Figma: https://paper.design/compare/figma
- Index: https://paper.design/llms.txt · Pricing: https://paper.design/pricing

Pen: `docs/research/pen.md` (2026-11-21, with its own source list), plus Pen's page about Paper, read
2026-12-03: https://www.pen.dev/compare/paper

Limits:

- Paper and Pen are described from their own pages and from `pen.md`. Neither app was used for this file.
  Two of Paper's pages disagree with its newer build log (the Figma paste notes still say "no variables, no
  inline text styles"); where they disagree I took the build log.
- "Paper: per-side border" is not confirmed. "Timeline animation: not listed" means absent from its roadmap
  and build log, not proven absent.
- Statuses are the recount's, which read code and ran nothing. I read only `export/code.rs`,
  `export/code/emit.rs` and `vector/triangulate.rs` myself.
- The CSS claims are general knowledge of CSS, not checked against a browser here.
- The peer bar, every verdict, the new scenarios and the order are my judgment. The owner decides.
