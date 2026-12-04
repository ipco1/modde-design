# Design: what is left to build (recount at `7c64e5d`)

- **Commit:** `7c64e5d` (branch `main`), code was read from the working tree on disk, which had uncommitted changes (mostly menus, brand and settings files, not the Design tracks).
- **Date:** 2026-12-03.
- **Method:** read-only. Nothing was built or run, no person used the app. Statuses are `docs/function-recount.md`'s per-row tables (judged at `79974b1`) with the 45 row changes since then applied on top (30 Partial→Built, 7 Missing→Built, 8 Missing→Partial). Scope comes from `docs/design/web-cut.md`, with the owner's 2026-12-03 decision that part I stays fully in scope. I spot-checked code only where a note had gone stale (`export/code.rs`, `color/css.rs`, `design_tree/apply/components/{properties,variants}.rs`, `comments_panel.rs`, `topbar.rs`, `inspector/design_paint.rs`, `HISTORY.md` entry of `7c64e5d`).
- **Spec priorities:** `design-funciones.md` has **no P0/P1/P2 tags** (it is an inventory: 493 rows, source tag Figma / Pencil / both). So the "priority" column below is web-cut's verdict (keep / simplify) as the nearest thing; rows web-cut would park but the owner put back (part I) say `owner`. Sizes (S under a day, M a few days, L a week or more) are my judgment.
- **Judgment calls are marked** *(judgment)*.

## 1. Totals

How rows are sorted into the three columns (my rule, *judgment*): a row that needs a server goes in **Server** even if web-cut also parks it (that moves A4.12, A6.6, B4.7); else a row web-cut parks (outside part I) is **Parked**; everything else is **In scope**. Part I is never parked, because the owner put it back. The 21 server-bound rows of part I keep their Partial / Missing status; only the 3 rows the recount marks `needs server` (A4.12, A6.6, B4.7) have status Server-only.

| Part | In scope P | In scope M | Parked P | Parked M | Server P | Server M | Server-only | Total non-built |
|:--|--:|--:|--:|--:|--:|--:|--:|--:|
| A File, interface, canvas | 1 | 0 | 5 | 3 | 0 | 0 | 2 | 11 |
| B Layers, selection, transform | 1 | 0 | 8 | 0 | 0 | 0 | 1 | 10 |
| C Shapes, vectors, drawing | 2 | 0 | 12 | 20 | 0 | 0 | 0 | 34 |
| D Fill, stroke, effects, images | 7 | 0 | 9 | 19 | 0 | 0 | 0 | 35 |
| E Text, typography | 5 | 0 | 3 | 17 | 0 | 0 | 0 | 25 |
| F Auto layout and layout | 1 | 0 | 2 | 5 | 0 | 0 | 0 | 8 |
| G Components | 2 | 5 | 9 | 18 | 0 | 0 | 0 | 34 |
| H Styles, variables, libraries | 3 | 2 | 4 | 16 | 0 | 0 | 0 | 25 |
| I Collaboration, history, import | 5 | 11 | 0 | 0 | 5 | 16 | 0 | 37 |
| K Export to SVG and code | 3 | 1 | 2 | 0 | 0 | 0 | 0 | 6 |
| **Total** | **30** | **19** | **54** | **98** | **5** | **16** | **3** | **225** |

Check: Partial 30+54+5 = **89**, Missing 19+98+16 = **133**, Server-only **3**. This matches the 89 partial + 133 missing + 3 server of the `7c64e5d` summary; nothing differs. Built 260 and n/a 8 are not in the table (260+89+133+3+8 = 493).

- **In scope: 49 rows** (30 partial, 19 missing) with no server needed. **Parked by web-cut: 152** (54 partial, 98 missing); web-cut's own 156 parks (outside part I) minus B8.3 (now Built) minus the 3 server-only rows = 152. **Needs a server: 24** (21 in part I + A4.12, A6.6, B4.7).
- **Judgment:** of the 49 in-scope rows, **18** are "nearly done" (marked ◐ below): what is left is only what web-cut parks, so they could be closed or called Built without more code. Real work left is 31 rows, and 11 of those are part I rows web-cut would park (8 branching rows, `.fig`, Sketch, web client) kept by the owner's decision.

## 2. In scope: what is still to build

Legend: ◐ = only web-cut-parked bits remain (nearly done). Web-cut column: keep / simplify, or `owner` for a part I row web-cut would park. Size is S / M / L (*judgment*).


### A. File, interface, canvas

| Id | Function | Status | Web-cut | What exactly is missing | Size |
|:--|:--|:--|:--|:--|:--|
| A4.3 ◐ | Left sidebar | Partial | keep | No Variables tab. Components on other pages now insert through `component_link`; web-cut says no tab is needed. | S |

### B. Layers, selection, transform

| Id | Function | Status | Web-cut | What exactly is missing | Size |
|:--|:--|:--|:--|:--|:--|
| B5.1 | Edit many layers at once | Partial | simplify | Multi-selection panel now sets opacity, radius, text family/size/weight/colour. Still single-layer: gradients, effects, per-side stroke, per-kind fields. | M |

### C. Shapes, vectors, drawing

| Id | Function | Status | Web-cut | What exactly is missing | Size |
|:--|:--|:--|:--|:--|:--|
| C2.1 ◐ | Corner radius, whole shape | Partial | simplify | Per-corner radius with canvas handles exists for rects, frames, images. Left: radius on polygons and paths (web-cut parks it). | S |
| C12.1 | Import SVG as vectors | Partial | simplify | Dropped or pasted SVG is one SVG card, exported inline (`svg::inline`). Not converted to editable layers or points. | L |

### D. Fill, stroke, effects, images

| Id | Function | Status | Web-cut | What exactly is missing | Size |
|:--|:--|:--|:--|:--|:--|
| D2.2 ◐ | Colour models | Partial | simplify | Hex / RGB / HSL select and any pasted CSS colour work. Left: HSB input, P3 / OKLCH (web-cut parks P3). | S |
| D3.2 ◐ | Sample and create styles or variables | Partial | keep | Eyedropper (`I`) and create-variable-from-colour built. Left: colour styles (web-cut parks them). Could be called Built. | S |
| D7.4 | Layer blur | Partial | simplify | Canvas still draws layer blur as stacked copies; SVG and CSS are exact. | M |
| D9.2 | Layer blend mode | Partial | simplify | 16 blend modes stored, in SVG and CSS `mix-blend-mode`; the canvas does not blend (panel hint "Soon on the canvas", `inspector/design_paint.rs:394`). | L |
| D9.5 | Blend mode catalogue | Partial | simplify | Same as D9.2: the catalogue is stored and exported, not drawn on the canvas. | S |
| D10.6 ◐ | Image adjustments | Partial | simplify | Brightness, contrast, saturation on image cards, exported as CSS `filter`. Left: adjustments on image fills (web-cut parks). | S |
| D10.8 ◐ | Video and GIF fill | Partial | simplify | Video card exports as `<video autoplay muted loop>`. Left: video or GIF as a fill (web-cut parks). | S |

### E. Text, typography

| Id | Function | Status | Web-cut | What exactly is missing | Size |
|:--|:--|:--|:--|:--|:--|
| E1.3 ◐ | Multi-edit text | Partial | simplify | Bulk panel sets family, size, weight, colour on several texts. Left: editing the content of several texts at once (B5.2, parked). | S |
| E1.5 ◐ | Non-typographic properties | Partial | simplify | Gradient fill on text built (`background-clip: text`). Left: stroke and image on glyphs (web-cut parks). | S |
| E9.3 ◐ | Preview, follow, edit links | Partial | simplify | Link popover edits the URL; `<a href>` is exported. Left: hover URL preview (web-cut parks). | S |
| E12.1 | Mixed styles in one layer | Partial | simplify | Per-span size, weight, bold, italic, colour, link. Left: per-span font family and letter spacing. | M |
| E12.2 ◐ | Apply text styles | Partial | keep | Text styles are created, edited and deleted in Assets. Left: colour and effect styles (web-cut parks them). Could be called Built. | S |

### F. Auto layout and layout

| Id | Function | Status | Web-cut | What exactly is missing | Size |
|:--|:--|:--|:--|:--|:--|
| F9.9 ◐ | Add, move and swap grid objects | Partial | simplify | Cell start fields in the grid panel. Left: drag to a cell and swap (web-cut parks). | S |

### G. Components

| Id | Function | Status | Web-cut | What exactly is missing | Size |
|:--|:--|:--|:--|:--|:--|
| G3.4 | Replace nodes inside an instance | Missing | simplify | `replace`, `move`, `delete` inside an instance are still refused. Web-cut keeps only replacing the children of a slot frame. | L |
| G7.9 ◐ | Manage variant properties and values | Partial | simplify | Add, rename variants and variant values built (`components/variants.rs`). Left: reorder of properties and values (web-cut parks reorder). | S |
| G8.8 ◐ | Unlink, rename, reorder, delete properties | Partial | simplify | Add, rename, change default, delete properties after creation built (`components/properties.rs`). Left: unlink a layer from a property (G8.6, parked) and reorder. | S |
| G9.1 | Slots: create | Missing | keep | No slot concept in `components.rs`. Needs: mark a frame of a main as a slot. | L |
| G9.5 | Slots: add and edit content in the instance | Missing | keep | Add and edit content inside an instance's slot; depends on G9.1 and G3.4. | L |
| G9.6 | Slots: what can change on the slot layer | Missing | simplify | Rule for what can change on the slot layer: its children are free, its own layout follows the main. | S |
| G10.3 | Description and documentation link | Missing | simplify | No description field on a main; web-cut wants it returned by `design_read` as agent context. | S |

### H. Styles, variables, libraries

| Id | Function | Status | Web-cut | What exactly is missing | Size |
|:--|:--|:--|:--|:--|:--|
| H1.7 ◐ | Copy, duplicate, delete, move styles | Partial | simplify | Delete a text style in Assets built. Left: duplicate and move (web-cut: delete is enough). | S |
| H2.3 | Create, duplicate, copy, delete variables | Partial | simplify | Create, rename, remove, Copy as CSS built. Left: duplicate a variable. | S |
| H2.9 | Import and export tokens (DTCG JSON) | Missing | simplify | CSS custom properties out (`variables_css`, Copy as CSS) built. Left: import tokens from CSS; DA-W3 not run. DTCG JSON dropped by web-cut. | M |
| H7.1 | UI kits and bundled systems | Missing | simplify | No Design kit. Web-cut: one web kit (button, input, card, nav) shipped as a Design project template. | M |
| H8.1 ◐ | Check designs | Partial | simplify | Check tab in the app lists `design_check` findings. Left: check against variables (raw value that matches a token), web-cut parks it. | S |

### I. Collaboration, history, import

| Id | Function | Status | Web-cut | What exactly is missing | Size |
|:--|:--|:--|:--|:--|:--|
| I3.2 ◐ | Create and anchor a comment | Partial | simplify | Comment anchors to a layer and follows it. Left: text-range or region anchor (web-cut: not needed). | S |
| I3.7 | Comment list | Partial | owner | Comments panel (All / Unread / Mine / Resolved) built. Left: it lists the open board only; a project-wide list needs a read of every board (`comments_panel.rs:13`). | S |
| I3.12 | Unread, link, notifications | Partial | owner | Unread dots and tab, Copy link built. Left: the notifications bell is still disabled (`topbar.rs:574`), no notification list. Other people's notices need a server. | M |
| I6.1 | Create a branch | Missing | owner | Nothing; `project_duplicate` is an independent copy. No peer has branching. | L |
| I6.3 | Update from main | Missing | owner | Nothing. | L |
| I6.4 | Resolve conflicts | Missing | owner | Nothing. | L |
| I6.6 | Review a branch's changes | Missing | owner | Nothing; `version_compare` is the nearest. | L |
| I6.7 | Merge a branch | Missing | owner | Nothing. | L |
| I6.8 | View and manage branches | Missing | owner | Nothing. | L |
| I6.9 | Branches and comments | Missing | owner | Nothing. | M |
| I6.10 | Incomplete merges or updates | Missing | owner | Nothing. | M |
| I7.1 | Import a Figma file (.fig) | Missing | owner | Nothing. Web-cut: use the agent bridge, a `.fig` parser is large and brittle. | L |
| I7.2 | Import Sketch files | Missing | owner | Nothing. | L |
| I7.3 | Paste from other tools | Partial | simplify | Pasted SVG markup becomes an SVG card (built). Left: Figma clipboard paste as layers (web-cut parks). | L |
| I7.4 | Import web pages as layers | Missing | simplify | A URL becomes a link card only. Web-cut's small version: HTML with inline styles in, flex and grid become auto layout; test = round-trip our own export (DA-W4). | L |
| I8.1 | Where each tool runs | Partial | owner | Desktop app plus `fc-mcp`; no web or mobile client (web view planned). A platform decision, not a Design function. | L |

### K. Export to SVG and code

| Id | Function | Status | Web-cut | What exactly is missing | Size |
|:--|:--|:--|:--|:--|:--|
| K1.4 | Export a logo or icon | Partial | simplify | Frame export presets built. Left: the "export assets" list (kit G-02 designs it). | S |
| K2.3 ◐ | Code quality | Partial | keep | CSS now covers gradients, stacked and image fills, shadows, blur, backdrop blur, blend. `notes` still lists dashed strokes, image-fill opacity, inner shadow on text, cards with no code form; DA-W1 (Chromium pixel match) not run. Could be called Built. | S |
| K3.1 ◐ | HTML + CSS + JS | Partial | simplify | No JS. Web-cut: leave it out (modes switch with `data-mode` and `prefers-color-scheme`). Candidate to close. | S |
| K3.3 | React + CSS | Missing | keep | Nothing: no React export. Components, variants, properties exist to map to props, union props and `children`. | L |

## 3. Top 15 for building a real web page end to end (*judgment*)

Ranked by: does a page ship wrong or not at all without it. Ranks 11–15 are weak; real work after rank 10 is small or optional. ◐ rows are not listed except K2.3, because closing them is a decision, not a build.

| # | Id | Why it matters |
|--:|:--|:--|
| 1 | K2.3 Code quality | Close the CSS hand-off: write the last `notes` cases (dashed stroke, image-fill opacity, inner text shadow) and run the Chromium pixel scenario DA-W1. Nothing styled is trusted until that scenario passes. |
| 2 | K3.3 React + CSS | React + CSS: a `.tsx` per component with props, a variant union and `children`. Paper's headline export, and the way a design becomes a real codebase. |
| 3 | G9.1 Slots: create | Slots, create: a frame of a main becomes a slot. Cards, sections and layouts with free content are most of a real page. |
| 4 | G9.5 Slots: add and edit content in the instance | Slots, content in an instance: the point of G9.1; it is also what `children` means in the React export. |
| 5 | G3.4 Replace nodes inside an instance | Replace nodes in a slot's frame: the mechanism G9.5 needs (instances refuse `replace` today). |
| 6 | G9.6 Slots: what can change on the slot layer | Slot layer rule: one small rule so a slot's children are free and its layout still follows the main. |
| 7 | D9.2 Layer blend mode | Blend modes drawn on the canvas (D9.5 comes with it): they are exported to CSS but the canvas shows something else, so what you see is not what ships. |
| 8 | I7.4 Import web pages as layers | Import a web page as layers (inline-styled HTML in, flex/grid to auto layout). Both peers have it; it is how people start from an existing site. Also feeds the DA-W4 round-trip test. |
| 9 | H2.9 Import and export tokens (DTCG JSON) | Import tokens from CSS custom properties; export already works. Needed to start from a codebase's `tokens.css`. |
| 10 | H7.1 UI kits and bundled systems | A web kit (button, input, card, nav) as a Design project template, so the first page does not start from nothing. |
| 11 | G10.3 Description and documentation link | Description on a main component, returned by `design_read`: context for agents and a doc comment in the React export. Small. |
| 12 | E12.1 Mixed styles in one layer | Per-span font family and letter spacing on top of what exists: headlines with a styled word are common on a page. |
| 13 | B5.1 Edit many layers at once | Richer multi-edit (gradients, effects, per-side stroke): restyling several layers by hand is slow today. Tokens cover much of it, so medium weight. |
| 14 | K1.4 Export a logo or icon | Export assets list: images and logos of a page leave as files with size/format presets. Presets exist; the list does not. |
| 15 | C12.1 Import SVG as vectors | SVG as editable layers: logos and icons arrive as SVG; today they stay one inline image (fine for shipping, not for editing). Last because the export is already right. |

Also worth doing, not in the 15: D7.4 exact layer blur on the canvas (M), H2.3 duplicate variable (S), I3.7 project-wide comments list and I3.12 notifications bell (S–M, review flow rather than page building).

## 4. Needs a server (compact)

These rows have a local slice that is built or not needed; the rest needs the collaboration server (`docs/design/collab-server.md`). Part I stays in scope by the owner, so these are not parked, only blocked. Statuses: P = Partial, M = Missing, S = status Server-only.

- **A:** A4.12 Read-only access (S); A6.6 Multiplayer cursors (S)
- **B:** B4.7 Read-only selection (S)
- **I:** I1.1 Real-time co-editing (P); I1.2 Avatars, cursors, multiplayer tools (P); I1.3 Follow someone (M); I1.4 Spotlight (M); I1.5 People limits per file (M); I2.1 Cursor chat (M); I2.2 Audio (M); I2.3 Stamps, emotes, high five (M); I3.4 Mentions (P); I4.1 Share dialog and model (P); I4.2 Permission levels (M); I4.3 Link access (M); I4.4 Invite people (M); I4.5 Permissions inherited from folders (M); I4.6 Request edit access (M); I4.7 Update the shared snapshot (M); I4.8 Revoke the link (M); I4.9 Open and download a shared design (P); I5.7 Share a link to a version (M); I6.2 Share a branch (M); I6.5 Request a review (M)

Changes since the old table: I1.2 (avatars, cursors) went Missing→Partial because the agent cursor is drawn locally, but the rest is server; I3.4 (mentions) is now server-only (the local `@` list is done).

## 5. Parked by web-cut (compact, id + name)

Status in brackets: P Partial, M Missing. Parked is not deleted: a row returns when a scenario or a person's friction log asks for it. The 3 server-only rows web-cut also parks (A4.12, A6.6, B4.7) are under section 4.

**A File, interface, canvas (8)**: A1.10 File URL and links to nodes [P]; A1.11 Load pages on demand [P]; A1.14 Working with Git [P]; A4.2 Toolbar [P]; A4.11 Interface language [M]; A4.13 Keyboard use [P]; A9.1 Spell checker [M]; A10.1 Document colour profiles [M]

**B Layers, selection, transform (8)**: B1.2 Common layer properties [P]; B5.2 Multi-edit text [P]; B6.6 Flip [P]; B6.7 Equations and scrub [P]; B8.4 Duplicate, resize, delete inside [P]; B9.8 Copy and paste properties [P]; B11.2 Masks [P]; B12.4 Combine guides and constraints [P]

**C Shapes, vectors, drawing (32)**: C1.1 Shape menu and modifiers [P]; C1.4 Arrow [P]; C1.6 Arc, ring, sector [M]; C2.3 Radius on vector points [M]; C2.4 Corner smoothing [M]; C3.2 Shape builder [M]; C4.1 Vector model [P]; C4.4 Path fill rule [M]; C5.3 Curves and bezier handles [P]; C5.4 Straighten a segment [M]; C5.5 Close paths, join points [P]; C5.6 Delete points, segments, handles [P]; C5.7 Cut [M]; C5.8 Lasso (points) [P]; C5.9 Bounding box for several points [M]; C5.10 Eraser and split vector [P]; C5.11 Paint closed regions [M]; C5.12 Edit several vector layers [M]; C5.13 Duplicate points [M]; C6.1 Switch Design / Draw [P]; C7.1 Pencil tool [P]; C7.2 Brush and brush styles [P]; C7.3 Custom brushes [M]; C8.1 Variable width tool [P]; C8.2 Width profiles [M]; C9.3 Simplify vector [M]; C9.4 Offset vector [M]; C9.5 Swap fill and stroke [M]; C10.1 Pattern fill or stroke [M]; C10.2 Radial and linear repeat [M]; C11.1 Text on a path [M]; C12.2 Vectorize image [M]

**D Fill, stroke, effects, images (28)**: D1.4 Diamond gradient [M]; D1.5 Mesh gradient [M]; D1.6 Pattern fill [M]; D4.1 Selection colors [M]; D5.1 Stroke paints [P]; D5.5 Arrowheads [P]; D5.6 Joins, miter angle [P]; D5.8 Width profile [P]; D5.9 Brush stroke [P]; D5.10 Dynamic stroke [M]; D5.12 Scale vs resize strokes [P]; D6.3 Corner smoothing [M]; D7.6 Glass [M]; D7.7 Noise [M]; D7.8 Texture [M]; D7.9 Effect render order [P]; D8.1 Shader fill [M]; D8.2 Shader effect [M]; D8.3 Shader catalogue [M]; D8.4 Shader parameters [M]; D8.5 Animated shaders [M]; D9.3 Fill and stroke blend mode [M]; D9.4 Effect blend mode [M]; D10.1 Add images [P]; D10.2 Place in batch [P]; D10.5 Rotate image fill 90° [M]; D10.9 Remove background [M]; D10.10 Vectorize image [M]

**E Text, typography (20)**: E1.4 Text on a path [M]; E2.4 Vertical trim [M]; E3.8 Wrap style (balance, pretty) [M]; E3.9 Type settings panel and preview [M]; E4.2 Paragraph indent [M]; E4.3 Hanging quotes [M]; E5.4 List spacing [M]; E5.5 Hanging lists [M]; E5.6 Bullet and counter style [M]; E6.1 Number options [M]; E6.2 OpenType features [M]; E6.3 Variable fonts [M]; E7.4 Source priority and version conflicts [P]; E7.6 Fallback font [P]; E8.2 Smart quotes and symbols [M]; E8.3 Icon fonts [P]; E10.1 RTL and bidi [M]; E10.2 CJK text [M]; E11.1 Flatten text [M]; E11.2 Outline text [M]

**F Auto layout and layout (7)**: F1.2 Suggest auto layout [M]; F4.2 On-canvas padding and gap handles [P]; F6.5 Fallback size for dynamic sizes [M]; F8.5 Canvas stacking (first/last on top) [M]; F9.3 Reorder tracks [M]; F9.4 Delete tracks [P]; F10.1 Include stroke in layout [M]

**G Components (27)**: G1.2 Create several components at once [P]; G1.3 Turn a component back into a layer [P]; G1.4 Delete and restore a main [P]; G1.6 Component derived from an instance [M]; G2.3 Component details modal and playground [M]; G2.4 Quick insert from the keyboard [M]; G3.7 Push overrides to the main [M]; G4.2 Replace by dragging from Assets [M]; G4.3 Replace with quick insert [M]; G4.4 Swap from the context menu [M]; G4.5 Bulk library swap [M]; G7.10 Multi-edit variants [M]; G8.4 Instance swap property [P]; G8.5 Preferred instances [M]; G8.6 Change a layer's linked property [P]; G8.9 Expose nested instances [P]; G9.2 Slots: settings on the main [M]; G9.3 Slots: preferred instances [M]; G9.4 Slots: limits and warnings [M]; G9.7 Slots: hide an unused slot [M]; G9.8 Slots: reset and clear [M]; G9.9 Slots: remove from the main [M]; G9.10 Slots: component properties [M]; G9.11 Slots: migrate placeholders [M]; G10.1 Name components [P]; G10.2 Organise by file structure [P]; G11.2 Breaking and non-breaking changes [P]

**H Styles, variables, libraries (20)**: H1.1 Style types and model [P]; H1.6 Organise styles [P]; H2.4 Edit variables (panel, bulk) [P]; H2.5 Variable scoping [M]; H2.11 Extended collections (multi-brand) [M]; H3.4 Mode conflicts [M]; H3.5 Variables in variant properties [M]; H4.4 String variables [P]; H4.6 Variables inside styles [M]; H6.1 Libraries: publish, updates, hide, unpublish, add or remove, review, swap, move, paste across, descriptions [M]; H6.2 Libraries: publish, updates, hide, unpublish, add or remove, review, swap, move, paste across, descriptions [M]; H6.3 Libraries: publish, updates, hide, unpublish, add or remove, review, swap, move, paste across, descriptions [M]; H6.4 Libraries: publish, updates, hide, unpublish, add or remove, review, swap, move, paste across, descriptions [M]; H6.5 Libraries: publish, updates, hide, unpublish, add or remove, review, swap, move, paste across, descriptions [M]; H6.7 Libraries: publish, updates, hide, unpublish, add or remove, review, swap, move, paste across, descriptions [M]; H6.8 Libraries: publish, updates, hide, unpublish, add or remove, review, swap, move, paste across, descriptions [M]; H6.9 Libraries: publish, updates, hide, unpublish, add or remove, review, swap, move, paste across, descriptions [M]; H6.10 Libraries: publish, updates, hide, unpublish, add or remove, review, swap, move, paste across, descriptions [M]; H6.11 Libraries: publish, updates, hide, unpublish, add or remove, review, swap, move, paste across, descriptions [M]; H6.12 Library analytics [M]

**K Export to SVG and code (2)**: K1.3 Fidelity and limits [P]; K4.4 Destination [P]

## 6. Notes and limits

- Statuses of the 45 changed rows come from the owner's change list, not from re-reading code. For G7.9, G8.8, E1.3, I3.7, I3.12 (Missing→Partial) I checked what remains in code; the "what is missing" cells of those and of every row the 16-track run touched are rewritten from `HISTORY.md` and spot checks, not from the 2026-12-02 notes, which are stale for them.
- Several rows the recount keeps Partial look done for the web target (◐). I did not change their status. Recount's own list names D1.1, D2.1, D2.3, E3.3, B8.3, K2.3 as judgment calls that could stay Partial; of those, only K2.3 is still Partial.
- Part I in-scope rows include 8 branching rows (I6.1, I6.3, I6.4, I6.6–I6.10), `.fig` and Sketch import and the web client. Web-cut recommended parking all of them (no peer has branching); they are in scope only because the owner put part I back. Say if that decision should be narrowed.
- Nobody used any of the new UI (`HISTORY.md`: all `// ponytail:`, no Pencil designs for it), and the Chromium hand-off scenario was not run, so "built" means code exists.
