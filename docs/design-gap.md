# Design mode: what we have and what is missing

> Rows updated by the `feat/design-output` run (2026-11-30) say which scenario uses them; the summary counts below
> were not recomputed.
>
> **Reference inventory, not the plan.** What to build next comes from the Design scenarios in `docs/ROADMAP.md`
> (DA1–DA7, DP1–DP3). A row's `[x]` means the capability exists in code, not that it works for a person or an agent;
> rows used by a passing scenario name it.

Gap analysis of `docs/design-funciones.md` (the owner's inventory of Figma Design and Pencil functions, 493
functions in parts A to I and K plus the shortcut table J; part K, export, was added on 2026-11-23) against the code
on `main` after the Draft §0–DR6 run (2026-11-22). Every function of the inventory has one row, with its id.

There is no Design mode yet: the app only has Draft. The statuses say whether the **capability** exists anywhere in
the code today (mostly on the Draft canvas), so it can be reused when Design is built.

- `[x]` the app does it today, usable as is or nearly
- `[~]` partly: the cell says what exists and what is missing
- `[ ]` missing
- `n/a` doesn't apply to this app (the cell says why)

How it was made: five agents each read a part of the inventory and checked the code (fc-core, fc-app, fc-mcp) with
grep and by opening the functions. Nobody ran the app for this; statuses come from reading the code. The entry
point from Draft into Design is the design space card, DR5.21 in `draft-funciones-v1.01.md` (not built yet,
tracked in `docs/TODO.md`).

## Summary

| Part | Topic | Functions | [x] | [~] | [ ] | n/a |
|:--|:--|--:|--:|--:|--:|--:|
| A | File, interface and canvas | 57 | 13 | 28 | 15 | 1 |
| B | Layers, selection and transformation | 58 | 22 | 19 | 17 | 0 |
| C | Shapes, vectors, drawing and illustration | 47 | 11 | 15 | 21 | 0 |
| D | Fill, stroke, effects and images | 56 | 12 | 21 | 22 | 1 |
| E | Text and typography | 53 | 22 | 9 | 22 | 0 |
| F | Auto layout and layout | 43 | 17 | 7 | 17 | 2 |
| G | Components | 63 | 1 | 7 | 54 | 1 |
| H | Styles, variables and libraries | 46 | 3 | 12 | 29 | 2 |
| I | Collaboration, history and import | 54 | 5 | 9 | 40 | 0 |
| K | Export to SVG and code (owner's, New) | 16 | 2 | 2 | 11 | 1 |
| **Total** | | **493** | **108** | **129** | **248** | **8** |

The two merged runs of 2026-11-26 each recounted their own parts (A, E, F; B, C, D); this table keeps each part's
latest count. H and B2/B3 are not re-scored after Design v2 (2026-11-27, below).

Shortcuts (J): of 178 shortcuts in the table, 34 use the same key in our app, 16 exist under another key and 128
have no binding.

After the Design basic and Design layout runs (2026-11-26): about 17 % is there, 26 % partly, 55 % missing. What Draft already gives Design is the canvas and the hands-on
basics; the parts that make Design a design tool (frames, auto layout, components, variables) are almost entirely
missing.

## Update 2026-11-27 (Design v2, MCP side)

The rows below are from 2026-11-22 and not re-scored one by one. Since then, for agents and the core model:
- **B2/B3 hierarchy:** containment is explicit (`Item::frame` + `Item::group`, file version 5), children are
  ordered inside their frame, `design_move` re-parents and reorders (layers drag), `design_read` is the layer tree
  with positions relative to the parent.
- **F auto layout:** fill / hug / fixed sizes are set on create (`design_apply`), text wraps at a fill width and
  frames hug the result; `design_check` reports overflow, clipping, nodes outside their parent and overlaps.
- **H variables:** project variables (colour, number, string) with modes (light, dark by default), bound from
  fills, strokes, text and icon colours, stroke widths, radii, font sizes, gaps and paddings, resolved on apply,
  so the canvas and the SVG export show them; a frame or a board picks its mode. No collections or libraries yet.
- **Icons:** an `Icon` item draws any of the 1,512 vendored Phosphor regular icons; `icon_search` finds them.
- **K export:** `design_render` rasterizes the SVG export to PNG (resvg) for agents; frames export their corner
  radius; text wraps in the SVG as it is measured.
- Still missing on that side: components and instance overrides (G), text and effect styles, the app's UI for
  all of the above (design-ux run).

## What Draft already gives Design

- **Canvas:** infinite canvas, pan (Space, middle button, scroll), zoom and fit (all, selection, 100 %), minimap,
  dot grid with snap, smart guides, board background colour or image, spatial index (A3).
- **Selection and transform:** click, Shift/Ctrl+click, marquee, lasso, select all and by kind; move with axis lock
  and arrow nudge; resize, rotate (15° steps with Shift) and scale a selection; align, distribute, row/stack/grid/
  masonry layouts; layer order; lock; rename; duplicate, copy, paste, paste style (A4, A5, A6).
- **Shapes and drawing:** rectangle (one corner radius), ellipse, Pen paths with bezier handles, connector lines
  with dashes and arrowheads, freehand pencil and highlighter with two erasers, SVG import (A9, A15).
- **Style and colour:** one solid fill and one stroke per item, layer opacity, colour picker with eyedropper (in the
  window), project colours that update everything that references them (A11, A16).
- **Text:** a Markdown rich-text engine with headings, lists, bold, italic, underline, strike, links, colours and
  highlights; font cards with system and uploaded fonts (F2, A16, A11).
- **Images:** crop with ratios, brightness/contrast/saturation, replace, viewer (A9).
- **Platform:** one Command per action with undo per transaction, an MCP tool for each (147 tools), live editing by
  agents over a socket, a readable JSON project folder that Git can version.

## Biggest gaps, by weight for a Design mode

1. **Frames and groups (B3, B11):** no clip-content containers, no groups, no masks; walls are the only parent and
   only one level deep. Everything in F and G builds on this.
2. **Auto layout (F):** walls are a fixed vertical stack; there is no layout property on a container (direction,
   gap, padding, sizing modes, wrap, grid, absolute children, nesting).
3. **Components (G):** none. Synced copies (DR4.6) are the nearest thing, with no main component, overrides,
   variants, properties or slots.
4. **Variables and styles (H):** project colours act as one colour-only variable list, but shape fill and stroke are
   raw colours that don't follow them; no number/string/boolean variables, modes, text or effect styles, libraries.
5. **Vector editing (C4, C5, C9):** a pen path can't be edited after it is placed; no booleans, outline, flatten.
6. **Paint (D1, D7, D8, D9):** no stacked fills, gradients, image fills, effects, blend modes; dashed strokes and
   arrowheads exist only on connectors.
7. **Typography (E3, E6, E10):** text always draws in Inter; no line height, letter spacing, justified or right
   alignment, OpenType features, right-to-left or CJK text. Most of these are missing in our code, not in egui:
   egui 0.37 shapes with harfrust (kerning, ligatures, complex scripts), reads variable-font axes, has line
   height, letter spacing, justify and alignment, and draws colour fonts (the feature is on). Its real limits:
   no bidi (right-to-left order) and no way to pick OpenType features (`ShapeOptions::new()` only).
8. **Layers panel (B2):** the owner had the Layers sidebar removed for Draft; Design will want one back.
9. **Collaboration (I):** no second human user, presence, sharing, permissions, version history or branches (DR10,
   DR11 territory).

## Problems found while checking (fix independently of Design)

- Fixed 2026-11-26 (`design-shapes`): closed pen paths filled with `convex_polygon`, so concave shapes filled
  wrongly; they now fill through ear clipping (`canvas/vector_paint.rs`, `fc_core::vector::triangulate`).
- `Ctrl+=`, `Ctrl+-` and `Ctrl+0` probably scale the whole interface (egui's default keyboard zoom, never turned
  off); Figma and Pencil use them for canvas zoom. Not confirmed by running the app.
- The inspector's board panel lists shortcuts that aren't bound (Space, Home, F, Ctrl+O; `inspector.rs:68`).
- The inspector can't be opened or closed by the user from the interface (`show_inspector`, `app.rs:87`).
- `place_scale` (scaling a multi-selection) doesn't scale stroke widths.
- Number fields don't evaluate equations (`10*2`).
- Our keys that clash with the keys Figma and Pencil share: `C` (Connect here, Comment there), Ctrl+click (adds to
  the selection here, selects a nested layer there), Shift+Enter (create next here, select parent there),
  Ctrl+Shift+H (dashboard here, hide layer in Figma), `Ctrl+\` (centre text here, hide interface in Figma). Nudge
  is 4/40 units here, 1/10 there.

---

## A. File, interface and canvas

Summary: 57 functions · [x] 45 · [~] 6 · [ ] 3 · needs server 2 · n/a 1, following the [Design recount](function-recount.md#a-file-interface-and-canvas). Design has pages with separators, Sections, view aids, Find and Replace, workspace tabs, local edit locks and an agent cursor. Wider keyboard accessibility and server roles/presence remain open.

### A1 Files
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| A1.1 | Create a file | Figma + Pencil | [~] | Projects (`project_create`, new project dialog, DR1.1). There is no Design file of its own and no template choice (DR1.1.1) |
| A1.2 | Drafts | Figma + Pencil | [x] | Home has a Drafts area; projects keep their identity when filed or returned, and the draft flag survives reopen (`project_update`, `project_list`; DA-T6) |
| A1.3 | File browser and Home | Figma + Pencil | [~] | Projects dashboard (DR1.4, Ctrl+Shift+H, `project_list`): grid with thumbnails, sortable table, kanban, Recent row, status filter. No search by name or content |
| A1.4 | Open files and document tabs | Figma + Pencil | [x] | Document tabs open, focus and close within a workspace (`document_tabs`); Open Project picks another `workspace.json` and opens an independent window (DA-T6) |
| A1.5 | Saving | Figma + Pencil | [x] | Ctrl+S plus autosave at rest; atomic write through a temp file and rename (`project::save`, fc-core/src/project.rs:63). No Save As |
| A1.6 | Recovery copy | Pencil | [ ] | Autosave writes `workspace.json` directly; the atomic rename only prevents a half-written file. There is no separate recovery copy |
| A1.7 | File name, location and menu | Figma + Pencil | [~] | Rename (`board_rename` on the root board, F2) and a project menu (details, status, duplicate, delete). The location is the folder chosen at start; it can't be moved from the app |
| A1.8 | Duplicate a file | Figma | [x] | `project_duplicate` (DR1.5): boards, items and assets with fresh ids, internal links rewritten; leaves out comments and history like Figma |
| A1.9 | Delete and restore files | Figma + Pencil | [~] | Delete a project with a confirmation, and undo brings it back (DR1.6). No trash, restore or permanent delete (DR11.4) |
| A1.10 | File URL and links to nodes | Figma | [~] | `link_open` focuses local boards and items. Windows has an opt-in reversible `fc:` handler; external activation of workspaces other than the startup workspace remains open (DA-T6) |
| A1.11 | Load pages on demand | Figma | [~] | Media decodes near the view; all boards load at start. The versioned board-store decision is in [Design A/B decisions](design/ab-decisions.md) |
| A1.12 | Document format | Figma + Pencil | [x] | Readable JSON (`workspace.json` + `assets/`), versioned with migrations for versions 1–4 (`fc-core/src/migrate.rs`). Like `.pen`, it is open and local |
| A1.13 | Save a local copy and import it | Figma | [~] | The project folder is already local and can be copied by hand. No one-file export or import of a whole project (DR14.4) |
| A1.14 | Working with Git | Pencil | [~] | JSON and hash-named assets can be committed. A board-store split for more isolated diffs is a decision gate ([options](design/ab-decisions.md)) |
| A1.15 | Editing inside the IDE | Pencil | n/a | Pencil's VS Code and Cursor extension. Agents reach us through fc-mcp and the live socket instead |
| A1.16 | External resources of the document | Pencil | [x] | Images, videos, sounds and uploaded fonts are stored in `assets/` by hash and referenced by id (`assets.rs`, `font_import`) |

### A2 Pages
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| A2.1 | Multiple pages | Figma | [x] | Add, rename, reorder and open isolated pages; optional separators follow their page. DA11 reopened two pages with one separator on Windows. UI built, not tried by a person |

### A3 Canvas organisation
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| A3.1 | Sections | Figma | [x] | Design Section wraps fully contained top-level items without moving or clipping them. Its child artboard exported in full in DA11. UI built, not tried by a person |
| A3.2 | Sticky notes | Pencil | [x] | Note tool (N at the pointer, double-click on the background), rich text, fill colour through `item_style` |

### A4 Editor interface
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| A4.1 | General layout | Figma + Pencil | [x] | Projects sidebar on the left, canvas, inspector on the right, toolbar at the bottom, breadcrumb, zoom pill and minimap (app.rs:329-350) |
| A4.2 | Toolbar | Figma + Pencil | [~] | Design adds Section, Arrow, Pencil, Comment, Slice and Scale to the G-13 groups. Pencil is freehand ink rather than an editable vector path. Text on path and a dedicated Zoom tool remain open |
| A4.3 | Navigation bar and left sidebar | Figma + Pencil | [~] | Design adds a Pages tab, a page breadcrumb and local library source links in Assets. No Variables tab or component insertion across pages |
| A4.4 | Properties panel (right sidebar) | Figma + Pencil | [~] | `inspector.rs`: per-kind content, style, transform, lock, author, multi-selection and link panels. Only swatch and font cards or `view_set` open it, and its board panel text is stale |
| A4.5 | Minimize panels | Figma + Pencil | [~] | The projects sidebar hides and shows from buttons; `view_set` toggles both panels. No shortcut, and the inspector has no button |
| A4.6 | Hide the whole interface | Figma + Pencil | [ ] | Nothing hides the chrome; Present mode (DR13.1) is not built |
| A4.7 | Interface theme | Figma + Pencil | [ ] | Only the v3 light theme exists (`theme.rs`); dark, system and high contrast are open (DR13.5, DR18) |
| A4.8 | Actions menu and command palette | Figma + Pencil | [x] | Ctrl+/ actions menu in design spaces (`design/actions.rs`): searches the Design tools and actions (auto layout, groups, booleans, flip, rename, align, export, variables, guides, zoom) by every word, Enter runs the first. Not used by a scenario yet |
| A4.9 | In-app shortcut reference | Figma + Pencil | [~] | Tooltips and the hint line show keys (`toolbar.rs` `tooltip`). No shortcut panel ("? or /" is open in TODO appendix A); the inspector's list (inspector.rs:68-75) is stale |
| A4.10 | Interface scale | Figma | [~] | Ctrl+= / Ctrl+- zoom the canvas (egui's `zoom_with_keyboard` is off, `theme::apply`); no interface scale setting |
| A4.11 | Interface language | Pencil | [ ] | English only; the localization dependency is a decision gate ([options](design/ab-decisions.md)) |
| A4.12 | Read-only access | Figma + Pencil | needs server | Local per-board Lock editing with a read-only inspector (`view_set.editing_locked`; DA-T6). Public viewers and shared roles need a server |
| A4.13 | Keyboard use | Figma | [~] | F6 focuses the toolbar; Shift+F6 selects via keyboard marquee. Windows UI Automation found named Layers rows, a disclosure button and selected the exact layer over MCP. End-to-end keyboard and screen-reader navigation across the app remain unverified |

### A5 Canvas and navigation
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| A5.1 | Canvas and coordinate system | Figma + Pencil | [x] | Infinite canvas with negative coordinates and a stacking order (DR3.1, `items_reorder`). Cards in walls are placed by the wall |
| A5.2 | Pan | Figma + Pencil | [x] | Space+drag, middle button, scroll and trackpad, Shift+wheel horizontal (egui), Hand tool H, scrollbars (`camera.rs`). Arrow keys don't pan when nothing is selected |
| A5.3 | Canvas zoom | Figma + Pencil | [x] | Ctrl+scroll, pinch, zoom pill (−, %, +, fit), Shift+0/1/2, 5–800 %, camera remembered per board (DR1.2, DR3.3). No typed percentage, Zoom tool or wheel-zoom setting |
| A5.4 | Canvas background colour | Figma | [x] | Board background colour or image per board (DR2.6.1, `board_update`, background menu) |

### A6 View options
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| A6.1 | Pixel grid | Figma + Pencil | [x] | Design View or Ctrl+' toggles the 1 px grid visible from 600% |
| A6.2 | Snap to pixel grid | Figma + Pencil | [x] | Independent 1 px rounding for Design moves and resizes, configurable in Canvas preferences |
| A6.3 | Snap to objects | Pencil | [x] | `Snap to other items` controls sibling bounds, anchors and segments during moves and resizes; headless T4 checks keep ruler and layout-track snapping independent |
| A6.4 | Pixel preview | Figma | [x] | View toggles a bounded 1× raster at high zoom; T4 verified a 4 × 4 pixel square at a negative origin |
| A6.5 | Show or hide layout guides | Figma | [x] | Ctrl+Shift+4 shows or hides every layout guide (view state, `design/layout_guides.rs`); each guide has its own eye. DA9 |
| A6.6 | Multiplayer cursors | Figma | needs server | Pencil agent cursor fed by authorized local live commands on the Unix socket or Windows named pipe. Other users and cursor chat need a server |
| A6.7 | Outlines view | Figma | [x] | Design View or Ctrl+Y displays outlines; media and text use their bounds. Draft and Motion keep Ctrl+Y redo |
| A6.8 | Rulers | Figma | [x] | Design spaces: rulers along the canvas's top and left edges in world units, with the selection's span marked (`design/rulers.rs`). No toggle (Shift+R) |
| A6.9 | Guides | Figma | [~] | Ruler guides: drag out of a ruler, drag to move, drag back to remove; saved in the board settings (`ruler_guide_add`, `ruler_guide_move`, `ruler_guide_remove`). Items don't snap to them yet |

### A7 Measuring
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| A7.1 | Measure distances between layers | Figma | [x] | Alt with one item selected: red lines and distances to the item under the pointer, or to the edges of the frame holding it (`design/overlay.rs`, kit G-12). UI-only (viewing) |

### A8 Find and replace
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| A8.1 | Find in the document | Figma + Pencil | [~] | The sidebar search finds boards by name (`board_search`); Select ▸ Every kind or label; `items_find` for agents. No find in board content or by id (DR12.1, DR12.2) |
| A8.2 | Replace text | Figma | [x] | Replace or Replace all in unlocked plain-text layers. DA-T4 verified three literal replacements and one undo |

### A9 Spell check
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| A9.1 | Spell checker | Figma | [ ] | No dictionary; offline spell checking is a decision gate ([options](design/ab-decisions.md)) |

### A10 Colour management
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| A10.1 | Document colour profiles | Figma | [ ] | sRGB only; working-space conversion is a decision gate ([options](design/ab-decisions.md)) |

### A11 Preferences
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| A11.1 | Access and scope of preferences | Figma + Pencil | [~] | Session-only view toggles in the canvas menu (`ViewPrefs`: minimap, double-click note, avoid overlaps) and settings per board. No preferences window or file (DR18) |
| A11.2 | Nudge amount | Figma + Pencil | [x] | Preferences set normal and large nudges; Design path anchors use the same amounts |
| A11.3 | Highlight layers on hover | Figma | [x] | Canvas preference toggles Design canvas and Layers hover outlines |
| A11.4 | Ctrl+click opens the context menu | Figma | [x] | Opt-in canvas preference, off by default to keep existing selection behavior |
| A11.5 | Keyboard layout | Figma | [x] | System layout or physical US key positions for shortcuts; text input and native clipboard remain system-controlled |
| A11.6 | Interface animations and effects | Pencil | [~] | The skeleton shimmer stops when egui `animation_time` is 0 (canvas/items.rs:27). No user setting |

### A12 File thumbnail
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| A12.1 | File thumbnail or preview | Figma + Pencil | [x] | Dashboard grid uses the project cover or an automatic thumbnail of the root board (DR1.4.1); the cover is set in the project dialog (`project_update`) |

---

---

## B. Layers, selection and transformation

Summary: 58 functions · [x] 47 · [~] 10 · [ ] 0 · needs server 1 · n/a 0, following the [Design recount](function-recount.md#b-layers-selection-and-transformation). Frame fitting and ungrouping, variant-axis editing, page-wide matching, Sections, Slices, Scale, layout guides, smart spacing, clipboard placement and beta 3D exist; persistent flips, free-run reflow, full mask rendering and track-bound constraints are still open.

### B1 Layer types and basic properties
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| B1.1 | Layer types | Figma + Pencil | [x] | Design has components plus Section and Slice roles (`kinds/frame.rs`). DA11 verified the section tree and the Slice crop. UI built, not tried by a person |
| B1.2 | Common layer properties | Figma + Pencil | [~] | `Transform` (centre pos, size, rotation, scale, opacity), `name`, `Style` fill/stroke/width, design paint (`Item::paint`: fills, stroke style, effects, blend); properties sections per kind. No flip or per-property enable |

### B2 Layers panel and hierarchy
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| B2.1 | Layers panel | Figma + Pencil | [x] | In design spaces only (`design/layers.rs`, G-02): z-order front to back, frame content indented, select, rename, hide (`layer_hide`), lock, fold, drag to reorder (`layer_move`). Draft keeps the projects sidebar |
| B2.2 | Parent, child, sibling; reparenting | Figma + Pencil | [x] | The parent is stored (`Item::frame`, `Item::group`); dropping a layer on a frame or dragging it out re-parents it, and the layers panel drags rows into a frame or group and between parents (`design_move`). X/Y in the panel and `design_read` are relative to the parent |
| B2.3 | Stacking order (Z) | Figma + Pencil | [x] | `items_reorder` forward/backward/front/back, menu Order, Ctrl+Shift+Up/Down (DR4.9). No drag in a panel; no `[`/`]` keys |
| B2.4 | Find layers | Figma + Pencil | [~] | Agents: `design_read` `path` / `name` with `*` and `**`, and paths as node references in `design_apply` (DA3). No Ctrl+F over layer names in the app, no replace |

### B3 Containers: frames, groups and sections
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| B3.1 | Create frames | Figma + Pencil | [x] | `ItemKind::Frame` (`kinds/frame.rs`), Frame tool (F, drag or click), `item_create` with `{"Frame": {}}`. No "frame selection" (Ctrl+Alt+G) yet |
| B3.2 | Frame presets | Figma | [x] | Desktop 1440×1024, Tablet 768×1024, Phone 390×844 (`FRAME_PRESETS`): empty space (G-01), properties panel, resize a frame to one. No social or custom list |
| B3.3 | Frame properties and Clip content | Figma + Pencil | [x] | Title (name), fill, stroke, clip content (`frame_update`), content follows the frame, the title selects the frame. A rotated frame clips to its axis-aligned box: egui clips to rectangles only (ponytail in `canvas/items.rs`) |
| B3.4 | Resize frames, fit to content | Figma + Pencil | [x] | Ctrl+Alt+G frames free siblings; Resize to fit refits a free frame; Ctrl+Shift+G ungroups it without moving its children. DA-T3 verified world positions and stack; protected frames are refused. UI built, not tried by a person |
| B3.5 | Groups | Figma + Pencil | [x] | `ItemKind::Group` (`kinds/group.rs`); members point at it (`Item::group`). Ctrl+G / Ctrl+Shift+G (`group_create`, `group_ungroup`), a click picks the group, a double-click enters it, the layers panel nests it; moving, resizing and rotating it carries the members; delete, duplicate and copy take them along |
| B3.6 | Frame vs group vs section | Figma + Pencil | [x] | Frames can clip; groups carry explicit members; sections organize freely placed roots without clipping or becoming artwork. DA11 passed; UI built, not tried by a person |

### B4 Selection
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| B4.1 | Basic and nested selection | Figma + Pencil | [x] | Figma's rules (`design/pick.rs`): a click picks the top-level layer or a top-level frame's child, clicks stay at the selected depth, double-click goes deeper, Ctrl/⌘+click the deepest, Enter children, Shift+Enter parents, a marquee from a frame's empty area picks its children. Tab / Shift+Tab select the next and previous sibling (`design/keys.rs`); no Select layer menu |
| B4.2 | Multi-select and marquee | Figma + Pencil | [x] | Shift/Ctrl+click toggles, marquee and Alt lasso touch rule (`select.rs`, DR4.2.2-3), `selection_set`. No Selection colors |
| B4.3 | Select all and deselect | Figma + Pencil | [x] | Ctrl+A, Esc, click on empty canvas (`selection_keys.rs`, DR4.2.4) |
| B4.4 | Invert and select by property | Figma | [x] | Design Select can invert or match fill, stroke and font among visible siblings (`design_selection_find`, `selection_set`). DA-T2 passed; UI built, not tried by a person |
| B4.5 | Matching objects | Figma | [x] | Match equivalent siblings, counterparts in variants, or static layers and nested geometry anywhere on the page. DA-T2 found exactly two artboards and three leaves; hidden contexts were excluded. UI built, not tried by a person |
| B4.6 | Selection colour by type | Pencil | [ ] | One accent outline for everything (`overlays.rs`); no components to tell apart |
| B4.7 | Read-only selection | Figma | needs server | Local Lock editing keeps canvas and Layers selection and inspection without accepting local edits (`selection_set`, `view_set`; DA-T6). Shared permission roles need a server |

### B5 Bulk editing
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| B5.1 | Edit many layers at once | Figma | [~] | Common width, height, base fill and stroke show mixed values in the inspector and edit in one `design_apply` batch. Other paint and per-kind properties are not exposed in bulk |
| B5.2 | Multi-edit text | Figma | [~] | Edit plain single-line text and font size for selected text layers in one undoable batch. Rich text, multiline edits and the rest of the type controls are not exposed in bulk |
| B5.3 | Multi-edit variants | Figma | [x] | Switch all axes or edit one mixed axis for selected instances of one set; DA-T2 preserved other axes and proved rollback when a combination is missing. UI built, not tried by a person |

### B6 Position, size, rotation and scale
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| B6.1 | X/Y position | Figma + Pencil | [x] | Inspector X/Y and drag (`item_transform`, `items_move`). X/Y are the item centre, not top-left; no parent-relative coordinates |
| B6.2 | Keyboard nudge | Figma + Pencil | [x] | Arrows 4 units, Shift+arrows 40 (`selection_keys.rs`, DR4.3.2). Amounts not configurable |
| B6.3 | Resize | Figma + Pencil | [x] | Four corners and four edges (`design/handles.rs`), Shift keeps the ratio, Alt from the centre, W × H label, per-kind rules (`place::resize_rule`); an auto-width text switches to fixed width when resized. No aspect-lock toggle |
| B6.4 | Scale tool | Figma + Pencil | [x] | K / Move › Scale uses a nine-point pivot and numeric factor or a uniform corner drag (`place_scale`). DA11 verified 2× at the upper-left pivot. UI built, not tried by a person |
| B6.5 | Rotation | Figma + Pencil | [x] | Rotate knob, Shift snaps 15° (`drag.rs`), degrees field, `item_transform rotation`. In Design a multi-selection rotates around its box's centre from just outside a corner (`design_apply` `rotate`); pivot fixed at the centre |
| B6.6 | Flip | Figma + Pencil | [~] | Shift+H / Shift+V and the actions menu: `design_apply` `flip` mirrors positions, rotations and path points across the selection's centre. Text, icons and images move but aren't drawn mirrored (no flip flag) |
| B6.7 | Equations and scrub in number fields | Figma | [~] | Single-layer X/Y/W/H accept arithmetic and percentages; mixed size and font size fields apply relative expressions per original value. Other numeric fields still use `DragValue` |

### B7 Align, distribute and snapping
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| B7.1 | Align | Figma + Pencil | [x] | Arrange ▸ Align six edges, `arrange_align` (DR4.10.1). No Alt+W/A/S/D keys, panel buttons or align to parent |
| B7.2 | Distribute | Figma | [x] | Equal gaps, outer items fixed, `arrange_distribute` (DR4.10.2). No spacing field |
| B7.3 | Tidy up | Figma | [x] | Tidy up (`arrange_tidy`) infers rows and tracks from the current positions of free siblings. DA-T2 passed; UI built, not tried by a person |
| B7.4 | Snapping on move and resize | Figma + Pencil | [x] | Design smart guides snap on move and resize; geometry targets include visible path anchors and straight segments (`design/guides/geometry.rs`), with curves limited to anchors. UI built, not tried by a person |

### B8 Smart selection
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| B8.1 | Create a smart selection | Figma | [x] | Aligned free rows and columns are recognized automatically (`arrange_smart_read`). DA-T2 passed; UI built, not tried by a person |
| B8.2 | Adjust spacing between layers | Figma | [x] | The smart inspector changes a free row or column's gap in one `arrange_tidy` edit. DA-T2 passed at 16 → 8; UI built, not tried by a person |
| B8.3 | Reorder layers | Figma | [~] | Drag to reorder a smart run with a drop indicator in the inspector. No canvas reorder or smart grid |
| B8.4 | Duplicate, resize, delete inside | Figma | [~] | Inside a wall the stack reflows on add, delete and resize (`wall::layout`). Not for free rows or grids |

### B9 Copy, paste and duplicate
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| B9.1 | Copy, paste, cut, delete | Figma + Pencil | [x] | Ctrl+C/X/V, Delete (`items_copy`, `items_paste`, `items_delete`, DR4.5.2, DR4.7) |
| B9.2 | Auto placement on paste | Figma | [x] | Design paste uses the active viewport or an eligible selected container and preserves relative placement (`items_design_paste`; DA-T5) |
| B9.3 | Duplicate | Figma + Pencil | [x] | Ctrl+D offset 24 (`items_duplicate`), Alt+drag copies (DR4.5.1). No repeat of the last transform |
| B9.4 | Paste to replace | Figma + Pencil | [x] | Design layer action and `items_design_paste` replace a compatible layer without changing its ID or parent; locks and incompatible references refuse the batch (DA-T5) |
| B9.5 | Paste over, paste here, multi-paste | Figma | [x] | Design actions paste over a selection, at the pointer, or into each selected container via `items_design_paste` (DA-T5) |
| B9.6 | Paste images from clipboard | Figma | [x] | Pasted images go through the import and become media cards (`import.rs`, `media_import`, DR4.5.4) |
| B9.7 | Copy as image | Figma + Pencil | [x] | Copy as PNG uses the shared selection renderer (`design_render`; DA-T5). Copy as SVG remains available |
| B9.8 | Copy and paste properties | Figma | [~] | Copy paint, layer typography, effects and tokens together and select sections when pasting (`items_copy_properties`, `items_paste_properties`; DA-T5). Copy by section and transferring run formatting are open |

### B10 Lock, hide and rename
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| B10.1 | Lock layers | Figma | [x] | `items_lock`, Ctrl+Shift+L, menu, inspector, badge (DR4.8). Locked items stay selectable on canvas; no parent-child lock |
| B10.2 | Hide and show | Figma + Pencil | [~] | `Item.is_hidden` exists but only drawings toggle it (`drawing_update`, DR5.17.7). No general command, shortcut or eye |
| B10.3 | Rename a layer | Figma + Pencil | [x] | Inspector layer-name field, `item_update name` (`inspector.rs`). No rename on canvas for shapes |
| B10.4 | Batch rename | Figma | [x] | Ctrl+R renames the selected layers with `$&` (current name), `$n` (counting up), `$N` (down), one `design_apply` (`design/keys.rs`). Not used by a scenario yet |

### B11 Flatten and masks
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| B11.1 | Flatten | Figma | [x] | `vector_flatten`, Ctrl+E, properties panel Vector ▸ Flatten: rectangles (rounded too), ellipses, polygons and stars become pen paths that look the same, keeping style and paint |
| B11.2 | Masks | Figma | [~] | Mask groups (`group_create` with `is_mask`, Ctrl+Alt+M, "Use as mask"): the lowest member clips the others and isn't drawn. The canvas clips to the mask's box (egui clips to rectangles); SVG clips to its outline. No alpha or luminance masks |

### B12 Constraints and layout guides
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| B12.1 | Constraints | Figma | [x] | Constraints per child of a frame without auto layout: left, right, left and right, centre, scale, and the same down (`layout_child`); applied when the frame is resized from the UI or MCP. No Ctrl to ignore them |
| B12.2 | Layout guides: types and settings | Figma | [x] | Columns, rows or a square grid per frame, with count, gutter, margin, alignment (stretch, start, centre, end), size, colour (`fc_core::layout_guides`, `design_apply` `guides`). DA9 |
| B12.3 | Manage layout guides | Figma | [x] | Layout guide section in the frame's properties (add, kind, count, gutter, margin, eye, remove); Ctrl+Shift+4 hides all; `design_read` lists them. DA9 |
| B12.4 | Combine guides and constraints | Figma | [~] | DA9 checks the auto-layout grid at 1440 and 1024. Moving and resizing can snap to visible tracks of upright, unscaled frames; constraints are still not bound to tracks |

### B13 3D transform and perspective
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| B13.1 | 3D transform effect | Figma | [x] | Beta X/Y rotation, Z and pivot (`design_apply.update.projection`), shared canvas and PNG compositor (DA-T7) |
| B13.2 | Perspective effect | Figma | [x] | Beta perspective distance for a projected context; near/far geometry verified within 1 px (DA-T7) |
| B13.3 | Keep nested layers 3D, flat plane | Figma | [x] | Preserve 3D resolves nested depth; Flatten composites descendants as a single plane. Unsupported effects and output formats report an error (DA-T7) |

## C. Shapes, vectors, drawing and illustration

Summary: 47 functions · [x] 3 · [~] 17 · [ ] 27 · n/a 0. Draft gives rectangles, ellipses, a Pen tool with bezier handles, connector lines with arrowheads and dashes, freehand drawing with erasers and SVG import as an image. Everything after drawing is missing: no vector edit mode, booleans, arcs, polygons, stars, per-corner radius, outline, flatten or text on a path.

### C1 Shape tools
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| C1.1 | Shape menu and creation modifiers | Figma + Pencil | [~] | Rect (R), Ellipse (O), Polygon (Y) and Star (J) on the Design toolbar (Draft: More menu); click or drag, Shift makes it square (`create.rs`, `drag.rs`). No Alt from centre; keys Y/J are ours (Figma has none) |
| C1.2 | Rectangle | Figma + Pencil | [x] | `ItemKind::Rect { radius }`, R key, `item_create`, fill/stroke via `item_style` |
| C1.3 | Line | Figma | [~] | Connector lines with free ends (`line_create`, `link_style`: width, colour, dashed, DR5.16). They are links, not shape layers; no L key |
| C1.4 | Arrow | Figma | [~] | Connector arrowheads none, arrow, dot, diamond per end (`link_style` `start_head`/`end_head`). No Shift+L arrow shape |
| C1.5 | Ellipse | Figma + Pencil | [x] | `ItemKind::Ellipse`, O key, `item_create`. Can't be opened as a vector |
| C1.6 | Arc, ring and sector | Figma + Pencil | [ ] | Ellipse has no sweep, start or inner radius |
| C1.7 | Polygon | Figma + Pencil | [x] | `ItemKind::Polygon` (`kinds/polygon.rs`), Polygon tool (Y), 3 to 60 corners in the properties panel (`polygon_update`), `item_create` `{"Polygon": {"corners": 6}}`; SVG `<polygon>` |
| C1.8 | Star | Figma | [x] | A polygon with `star_ratio`: Star tool (J), points and ratio in the properties panel (`polygon_update` `is_star`, `star_ratio`), filled right though concave |

### C2 Corner radius and smoothing
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| C2.1 | Corner radius for the whole shape | Figma + Pencil | [~] | One radius on Rect only: inspector slider 0-120, `item_update radius` (`cards/shapes.rs`). No canvas handle, no paths or polygons, no variables |
| C2.2 | Per-corner radius | Figma + Pencil | [ ] | Single `radius` value |
| C2.3 | Radius on vector points | Figma | [ ] | Nothing |
| C2.4 | Corner smoothing (squircle) | Figma | [ ] | Nothing |

### C3 Boolean operations and shape builder
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| C3.1 | Boolean operations | Figma | [x] | `vector_boolean` union, subtract, intersect, exclude (`vector/`, pure-Rust `i_overlay`), properties panel Boolean row for 2+ closed shapes. The result is a pen path (curves cut into short lines, holes joined by a cut), several pieces come back as a group; not a live boolean group |
| C3.2 | Shape builder | Figma | [ ] | Nothing |

### C4 Pen and vector model
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| C4.1 | Vector model: networks vs SVG path | Figma + Pencil | [~] | `Path { points: Vec<PathPoint>, closed }`, one mirrored handle per point. Closed paths fill right when concave (ear clipping, `vector/triangulate.rs`). No branches, regions or several contours (boolean holes are keyholed) |
| C4.2 | Pen tool | Figma + Pencil | [x] | P key, click corners, drag curves, click first point closes, Esc/Enter leaves open (`create.rs`, `path_create`). No Shift angle lock, no extending a path |
| C4.3 | End caps of open paths | Figma + Pencil | [x] | Stroke caps none, round, square on open paths (`paint_update` `stroke.cap`), canvas and SVG; arrowheads stay on connectors |
| C4.4 | Path fill rule | Pencil | [ ] | No `fillRule` |

### C5 Vector edit mode
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| C5.1 | Enter and exit the mode | Figma + Pencil | [x] | Double-click a path in a design space, or properties ▸ Vector ▸ Edit points (`design/vector_edit.rs`); Esc, Enter or a click away exits. Points are stored with `vector_edit` |
| C5.2 | Select, move and add points | Figma + Pencil | [x] | Click selects a point, drag moves it, a click on a segment adds a point there (`vector_edit`, one undo step per gesture). No multi-point selection |
| C5.3 | Curves and bezier handles | Figma + Pencil | [~] | Drag a selected point's handles (the other side mirrors), Alt+drag a corner pulls a curve out, double-click switches corner/smooth. Handles are always mirrored (one handle per point in the model) |
| C5.4 | Straighten a segment | Pencil | [ ] | Nothing |
| C5.5 | Close paths and join points | Figma + Pencil | [~] | Close on the first point while drawing; Closed checkbox (`item_update closed`). No join of points |
| C5.6 | Delete points, segments, handles | Figma + Pencil | [~] | Delete removes the selected point in vector edit (a path keeps two). No delete and heal, no segment deletion |
| C5.7 | Cut | Figma + Pencil | [ ] | Nothing for paths |
| C5.8 | Lasso | Figma | [~] | Alt+drag lasso selects items (DR4.2.3), not points |
| C5.9 | Bounding box for several points | Figma | [ ] | Nothing |
| C5.10 | Eraser and split vector | Figma | [~] | Draw mode part eraser cuts freehand strokes (`drawing/erase.rs`, `drawing_strokes_erase`). Not on paths or shapes; no Split vector |
| C5.11 | Paint closed regions | Figma | [ ] | Nothing |
| C5.12 | Edit several vector layers | Figma | [ ] | Nothing |
| C5.13 | Duplicate points | Pencil | [ ] | Nothing |

### C6 Figma Draw (illustration mode)
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| C6.1 | Switch between Design and Draw | Figma | [~] | Draw mode (D) with its own bar, Done/Discard as one undo step (`draw_mode.rs`, DR5.17.1). `view_state::Mode` has a Design slot; no mode switcher |

### C7 Pencil and brushes
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| C7.1 | Pencil tool | Figma | [~] | Draw-mode pencil, Shift straight line, colours, three widths, stays active (DR5.17.2, `drawing_stroke_add`). Strokes aren't editable vectors; no fill, no Ctrl+click sampling |
| C7.2 | Brush and brush styles | Figma | [~] | Only the translucent highlighter pen. No stretch or scatter brushes |
| C7.3 | Custom brushes | Figma | [ ] | Nothing |

### C8 Variable stroke width
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| C8.1 | Variable width tool | Figma | [~] | Strokes store per-point `pressure` and the ink effect thins fast strokes (`StrokePoint`, `ink.rs`). No width points to place or edit |
| C8.2 | Width profiles | Figma | [ ] | Nothing |

### C9 Geometry operations on vectors
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| C9.1 | Outline stroke | Figma | [x] | `vector_outline`, Ctrl+Shift+O, properties ▸ Vector ▸ Outline stroke: the stroke becomes a filled path keeping width, position, caps and joins (`i_overlay` stroke); an open path is replaced |
| C9.2 | Flatten | Figma | [x] | `vector_flatten` (Ctrl+E), see B11.1 |
| C9.3 | Simplify vector | Figma | [ ] | Only paint-time point decimation of ink (`ink.rs`); stored points are never simplified |
| C9.4 | Offset vector | Figma | [ ] | Nothing |
| C9.5 | Swap fill and stroke | Figma | [ ] | Nothing |

### C10 Patterns and repeat transforms
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| C10.1 | Pattern fill or stroke | Figma | [ ] | Fill is one `Rgba` |
| C10.2 | Radial and linear repeat | Figma | [ ] | No repeat groups. Layout orbit and row (`arrange_layout`, DR4.11.5) only place existing items once |

### C11 Text on a path
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| C11.1 | Text on a path | Figma | [ ] | Nothing; link labels sit at a line's midpoint only (DR5.16.3) |

### C12 Import vectors
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| C12.1 | Paste or import SVG and Illustrator vectors | Figma + Pencil | [~] | Drop, paste or pick an SVG: sanitised (`svg.rs`) and drawn sharp as a media card (resvg, DR5.5.8). Not converted to editable layers |
| C12.2 | Vectorize image | Pencil | [ ] | Nothing |

---

## D. Fill, stroke, effects and images

Summary: 56 functions · [x] 5 · [~] 18 · [ ] 32 · n/a 1. Reusable: one solid fill, stroke colour and width per item (`item_style`), layer opacity, rectangle radius, link dash and arrowheads, the eyedropper, and the image pipeline (crop, adjust, replace, video and GIF playback). Biggest gaps: the paint model itself (stacked fills, gradients, image fills), effects, shaders and blend modes.

### D1 Fills
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| D1.1 | Manage and stack fills | Figma + Pencil | [~] | `Style.fill` plus a list of fills over it (`Paint::fills`, `paint_update`): add, hide, opacity, remove in the properties panel's Fills section. No drag to reorder |
| D1.2 | Solid colour | Figma + Pencil | [x] | `Style.fill` `Rgba` with alpha, inspector Style picker (`inspector.rs`), `item_style`; no colour variables yet |
| D1.3 | Linear, radial and angular gradients | Figma + Pencil | [~] | Linear (angle) and radial gradients with 2 to 16 stops (`FillKind::Linear`, `Radial`): a mesh with a colour per vertex on the canvas, `<linearGradient>`/`<radialGradient>` in SVG. No angular gradient |
| D1.4 | Diamond gradient | Figma | [ ] | No gradients |
| D1.5 | Mesh gradient | Pencil | [ ] | No gradients |
| D1.6 | Pattern fill | Figma | [ ] | Nothing repeats another object as a fill |

### D2 Colour picker and colour models
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| D2.1 | Colour picker | Figma + Pencil | [~] | egui picker (HSV square, hue, alpha) for fill/stroke; `color_picker::pick` has palette, project colours, HEX, eyedropper. Two pickers, no fill-type tabs |
| D2.2 | Colour models and notation | Figma + Pencil | [~] | HEX field, egui sRGB 0–255 fields; swatch shows HEX/RGB/HSL/CMYK (`color/convert.rs`, OKLab too); no CSS, HSB input or P3 |
| D2.3 | Contrast check (WCAG) | Figma | [~] | `color::palette::contrast` and `readable` keep chrome text ≥ 4.5:1 automatically; no user-facing checker, AA/AAA badges or auto-fix |

### D3 Eyedropper
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| D3.1 | Eyedropper | Figma + Pencil | [~] | `swatch_font/eyedropper.rs` with loupe and HEX, in `color_picker::pick` and swatch inspector; app window only; not on fill/stroke buttons, no `I` key, no copy |
| D3.2 | Sample and create styles or variables | Figma | [ ] | No colour styles or variables; project colours (DR5.11.4) are the planned base |

### D4 Colours of a mixed selection
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| D4.1 | Selection colors | Figma | [ ] | Multi-selection inspector only offers Duplicate, Lock, Delete; `items_paste_style` and "Select ▸" by kind exist, not by colour |

### D5 Strokes
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| D5.1 | Add strokes and stroke paints | Figma + Pencil | [~] | One solid `Style.stroke` + `stroke_width` per item (`item_style`); no multiple paints, hide toggle or non-solid paints |
| D5.2 | Stroke position | Figma + Pencil | [x] | Inside, centre or outside (`StrokeStyle.align`, `paint_update`), canvas (outline pushed in or out) and SVG (doubled width clipped or masked); defaults as before (rectangles and frames inside) |
| D5.3 | Weight and per-side weight | Figma + Pencil | [~] | `stroke_width` 0–200 (inspector, `item_style`); no per-side widths |
| D5.4 | Stroke caps | Figma + Pencil | [x] | None, round, square (`StrokeStyle.cap`), canvas and SVG `stroke-linecap` |
| D5.5 | Arrowheads | Figma | [~] | Connectors and free lines: `Arrowhead` None/Arrow/Dot/Diamond per end (`link.rs`, `link_style`); not on paths, no reverse triangle |
| D5.6 | Joins and miter angle | Figma + Pencil | [~] | Miter, round, bevel stored and exported (`stroke-linejoin`); the canvas draws round joins, bevel as miter. No miter angle |
| D5.7 | Dashed and dotted strokes | Figma + Pencil | [x] | Item strokes take a dash pattern (`StrokeStyle.dashes`, the panel edits dash and gap), canvas and SVG `stroke-dasharray`. Links keep Solid/Dashed/Dotted |
| D5.8 | Width profile | Figma | [~] | Freehand pencil strokes vary width with pen pressure (`canvas/ink.rs`); no profiles for paths |
| D5.9 | Brush stroke | Figma | [~] | Drawings have two stroke tools, Pencil and Highlighter (`StrokeTool`, `drawing_stroke_add`); no brush styles or direction |
| D5.10 | Dynamic stroke | Figma | [ ] | Nothing like frequency or wiggle |
| D5.11 | Stroke properties per layer type | Figma | n/a | Reference table, not a user action; follows from D5.1–D5.8 |
| D5.12 | Scale vs resize strokes | Figma + Pencil | [~] | Resize keeps stroke width; `transform.scale` (inspector Scale, `item_transform`) scales it; the multi-selection scale box (`place_scale`) keeps widths |

### D6 Corner radius and smoothing
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| D6.1 | Uniform corner radius | Figma + Pencil | [x] | `Rect { radius }`, inspector slider 0–120, `item_update` radius; rectangles only, no on-canvas radius handles |
| D6.2 | Per-corner radius | Figma + Pencil | [ ] | One radius per rectangle |
| D6.3 | Corner smoothing (squircle) | Figma | [ ] | Not drawn or stored |

### D7 Effects
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| D7.1 | Manage effects | Figma + Pencil | [x] | An effect list per item (`Paint::effects`, `paint_update`): add, hide, remove in the properties panel's Effects section |
| D7.2 | Drop shadow | Figma + Pencil | [x] | Offset, blur, spread, colour; the canvas draws layers of the outline across the blur, SVG a filter (spread left out). Shapes, paths and frames; text and images keep it in the file and SVG |
| D7.3 | Inner shadow | Figma + Pencil | [x] | Offset, blur, spread, colour; canvas rim strokes clipped to the shape's box (ponytail), SVG an exact filter |
| D7.4 | Layer blur | Figma + Pencil | [~] | Radius stored; the canvas spreads copies of the fills around a circle (an approximation), SVG `feGaussianBlur` |
| D7.5 | Background blur | Figma + Pencil | [~] | Stored (`EffectKind::BackgroundBlur`); the panel says Soon: no render-to-texture on the canvas, no SVG form |
| D7.6 | Glass | Figma | [ ] | None |
| D7.7 | Noise | Figma | [ ] | None |
| D7.8 | Texture | Figma | [ ] | None |
| D7.9 | Effect render order | Figma + Pencil | [ ] | No effects to order |

### D8 Shaders
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| D8.1 | Shader fill | Figma + Pencil | [ ] | egui painter only; no GPU shader paints |
| D8.2 | Shader effect | Figma + Pencil | [ ] | None |
| D8.3 | Shader catalogue | Figma + Pencil | [ ] | None |
| D8.4 | Shader parameters | Figma + Pencil | [ ] | None |
| D8.5 | Animated and interactive shaders | Figma + Pencil | [ ] | None |

### D9 Opacity and blend modes
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| D9.1 | Layer opacity | Figma + Pencil | [x] | `Transform.opacity`, inspector Opacity row, `item_transform`; separate from fill alpha |
| D9.2 | Layer blend mode | Figma | [~] | 16 blend modes per layer (`Paint::blend`, `paint_update`), written to SVG as `mix-blend-mode`; the canvas doesn't blend yet (Soon in the panel) |
| D9.3 | Fill and stroke blend mode | Figma + Pencil | [ ] | None |
| D9.4 | Effect blend mode | Figma + Pencil | [ ] | None |
| D9.5 | Blend mode catalogue | Figma + Pencil | [~] | Normal, multiply, screen, overlay, darken, lighten, colour dodge and burn, hard and soft light, difference, exclusion, hue, saturation, colour, luminosity; canvas Soon |

### D10 Images and video
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| D10.1 | Add images | Figma + Pencil | [~] | Drop, paste, picker, URL (`media_import`, `url_add`), PNG/JPG/WebP/BMP/GIF/SVG (DR5.5.1); a Media card, not a shape fill; SVG stays one image |
| D10.2 | Place images and videos in batch | Figma | [~] | Dropping or `media_import` of many files lays a grid; no place-by-click cursor with counter, no fill replacement |
| D10.3 | Image fill modes | Figma + Pencil | [x] | Image fills on shapes (`FillKind::Image`): fill, fit, crop and tile with a scale, any image on the board; canvas textured meshes cut to the outline, SVG patterns. Media cards keep cover |
| D10.4 | Replace image or video | Figma | [x] | `image_replace`, inspector "Replace…": keeps place, width, caption, adjustments; clears the crop |
| D10.5 | Rotate image fill 90° | Figma | [ ] | Only the whole item rotates |
| D10.6 | Image adjustments | Figma | [~] | `image_adjust`: brightness, contrast, saturation −100..100 (DR5.5.5); no temperature, tint, highlights, shadows |
| D10.7 | Crop image | Figma + Pencil | [x] | `image_crop`, non-destructive, ratios free/original/1:1/4:5/3:2/16:9/9:16 (`image_viewer/crop.rs`); no rotate inside crop |
| D10.8 | Video and GIF fill | Figma | [~] | Video and GIF Media cards with playback budget (`media/video.rs`, DR5.8.2); not usable as a fill of other layers |
| D10.9 | Remove background | Pencil | [ ] | DR5.5.6 skipped: no cheap local model |
| D10.10 | Vectorize image | Pencil | [ ] | None |

## E. Text and typography

Summary: 53 functions · [x] 22 · [~] 9 · [ ] 22 · n/a 0. Reusable: the Text tool and heading item, the Markdown rich-text engine (bold, italic, underline, strike, colour, lists, indent, links, emoji), the scale box that scales font size, and project fonts (system and uploaded). Design text labels now have any installed or project font, weights, line height, letter and paragraph spacing, four alignments, vertical alignment, three resizing modes, case and max lines (`fc_core::typography`, `text_typography`, 2026-11-26). Biggest gaps: real italic faces, per-span font and size, OpenType features, RTL, CJK fallback, saved text styles.

### E1 Text layer: create and edit
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| E1.1 | Create a text layer | Figma + Pencil | [x] | Text tool `T`: in Design a click types an empty auto-width label where clicked (dropped if left empty) and a drag draws a fixed-width box (`design/text_tool.rs`); `item_create`, `design_apply` |
| E1.2 | Edit the content | Figma + Pencil | [x] | Double-click edits; typing on a selected card starts editing (DR5.1.1); `item_update` text |
| E1.3 | Multi-edit text | Figma | [ ] | Editing is one card at a time |
| E1.4 | Text on a path | Figma | [ ] | None |
| E1.5 | Non-typographic text properties | Figma + Pencil | [~] | `Style.text_color` (`item_style`) and per-span colour and highlight; no stroke, gradient or effects on glyphs |

### E2 Layer dimensions and resizing
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| E2.1 | Bounding box and dimensions | Figma + Pencil | [x] | Notes take W in the inspector, height follows text; Design text labels show W and H when they wrap (auto height, fixed) and resizing sets the box; auto width hugs and resizing scales the font |
| E2.2 | Resizing modes (auto width, auto height, fixed) | Figma + Pencil | [x] | Auto width, auto height and fixed per text label (`text_typography` `resize`, Text section buttons, `canvas/cards/text.rs`) |
| E2.3 | Scale text with the Scale tool | Figma + Pencil | [x] | Multi-selection scale box (`place_scale`) multiplies heading `font_size`; resizing a heading does the same |
| E2.4 | Vertical trim | Figma | [ ] | None |

### E3 Basic typographic properties
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| E3.1 | Font family | Figma + Pencil | [x] | Design text labels: bundled Inter and Geist Mono, the project's fonts and every installed family, through the font picker (G-05) and `item_style` `font_family`; faces load lazily in the font cards' library and budget (`design/typefaces.rs`). Notes in Draft still draw Inter |
| E3.2 | Font weight and style | Figma + Pencil | [~] | Weights 100–900 drawn with the installed face nearest the weight; bold spans use the face 300 heavier. Italic (`text_typography` `is_italic`) is egui's slanted glyphs, not the italic face |
| E3.3 | Font size | Figma + Pencil | [~] | Heading `font_size` (inspector 6–160, `item_update`); notes use fixed block sizes (headings 1–3, body, small); no per-span size |
| E3.4 | Line height | Figma + Pencil | [x] | Line height in % of the font size, or the font's own (`text_typography` `line_height_percent`); drawn and exported to SVG |
| E3.5 | Letter spacing | Figma + Pencil | [x] | Letter spacing in % of the font size (`letter_spacing_percent`); drawn and exported |
| E3.6 | Horizontal alignment | Figma + Pencil | [x] | Left, centre, right and justify per text label (`text_typography` `align`); notes keep left or centred per line (`{.center}`) |
| E3.7 | Vertical alignment | Figma + Pencil | [x] | Top, middle, bottom in a fixed-size text box (`vertical_align`) |
| E3.8 | Wrap style | Figma | [ ] | None |
| E3.9 | Type settings panel and preview | Figma | [ ] | None |

### E4 Paragraph, case, decoration and truncation
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| E4.1 | Paragraph spacing | Figma | [x] | Paragraph spacing in world units (`paragraph_spacing`); drawn and exported |
| E4.2 | Paragraph indent | Figma | [ ] | Tab indents list levels, not a first-line indent |
| E4.3 | Hanging quotes | Figma | [ ] | None |
| E4.4 | Letter case | Figma | [x] | As typed, UPPER, lower, Title case, drawn without changing the text (`case`, `typography::apply_case`); exported cased |
| E4.5 | Underline and strikethrough | Figma + Pencil | [x] | Spans `++u++` (Ctrl+U) and `~~s~~` (Ctrl+Shift+X), format bar (DR6.3); no underline style, thickness or offset |
| E4.6 | Truncation and max lines | Figma | [x] | Max lines with "…" on the last one (`max_lines`); drawn and exported |

### E5 Lists
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| E5.1 | Bulleted list | Figma | [x] | `- ` or `* `, format bar, Enter continues (DR6.2, DR6.5) |
| E5.2 | Numbered list | Figma | [x] | `1. ` and slash menu, counts on (`lines::list_numbers`), Backspace removes the marker; numbers at every level, no letters or roman |
| E5.3 | List item indent | Figma | [x] | Tab and Shift+Tab, up to 8 levels (`MAX_INDENT`), Enter on an empty item ends the list |
| E5.4 | List spacing | Figma | [ ] | None |
| E5.5 | Hanging lists | Figma | [ ] | No option |
| E5.6 | Bullet and counter style | Figma | [ ] | None |

### E6 Numbers, OpenType and variable fonts
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| E6.1 | Number options | Figma | [ ] | egui shapes with harfrust's default features but can't pick others (tabular figures, fractions), so this needs a change in epaint |
| E6.2 | OpenType features | Figma | [ ] | None |
| E6.3 | Variable fonts | Figma | [ ] | Font cards load faces per weight; no axes |

### E7 Fonts
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| E7.1 | Font picker | Figma + Pencil | [x] | Design's font picker (G-05): search, "In this file" in their own faces, "All fonts" from the installed families (`design/font_picker.rs`); font cards keep theirs |
| E7.2 | Bundled fonts | Figma + Pencil | [~] | Inter and Geist Mono bundled; "Library" fonts (Google Fonts) only resolve if installed, no download (DR5.12) |
| E7.3 | Add your own fonts | Figma + Pencil | [x] | System fonts and TTF/OTF/TTC upload per project (`font_import`, `project_font_create`, `swatch_font/fonts.rs`) |
| E7.4 | Source priority and version conflicts | Figma | [ ] | None |
| E7.5 | Missing fonts | Figma + Pencil | [~] | Font card shows "not installed on this computer" per weight; no warning list or bulk replace |
| E7.6 | Fallback font | Figma | [~] | egui default fonts stay after Inter as fallback for symbols and emoji (`theme.rs`); no Noto CJK or RTL fallback |

### E8 Emoji, symbols and icons
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| E8.1 | Emoji in text | Figma + Pencil | [x] | `:name` search, `/emoji`, toolbar picker with skin tones (DR6.9, `richtext/emoji.rs`); monochrome glyphs only |
| E8.2 | Smart quotes and symbols | Figma | [ ] | `edit::after_typing` only converts Markdown markers |
| E8.3 | Icon fonts | Figma | [ ] | Text can't use an uploaded font |
| E8.4 | Library icon layer | Pencil | [ ] | No icon item; the Phosphor board-icon set and picker (`boards/`, DR2) could be reused |

### E9 Links in text
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| E9.1 | Create a link | Figma + Pencil | [x] | Ctrl+K and format bar wrap a span, `[text](url)` (DR6.8); http(s), mailto and internal `fc://` targets |
| E9.2 | Copy internal links for text | Figma | [x] | Board "Copy link" (`fc://board/<id>/<slug>`), page link in the page editor, `/` lists boards and items to link |
| E9.3 | Preview, follow, edit and remove links | Figma | [~] | Click opens the board, centres the item or opens the browser; broken targets struck through; no hover URL preview, edit in source |

### E10 Languages and writing systems
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| E10.1 | Right-to-left and bidirectional text | Figma | [ ] | egui text layout has no bidi |
| E10.2 | Chinese, Japanese and Korean text | Figma | [ ] | No CJK font bundled or used as fallback |

### E11 Convert text to vector
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| E11.1 | Flatten text | Figma | [ ] | None |
| E11.2 | Outline text | Figma | [ ] | None |

### E12 Rich text, text styles and variables
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| E12.1 | Mixed styles in one layer | Figma | [~] | Per-span bold, italic, underline, strike, code, colour, highlight, link (`richtext` spans); no per-span font, size or spacing |
| E12.2 | Apply text styles | Figma | [~] | Fixed block styles in notes; the Assets tab lists the project's fonts as text styles that set a label's family on click or make a label when dragged. No saved style with size and spacing |
| E12.3 | Variables in text properties | Figma + Pencil | [ ] | No variables |

---

## F. Auto layout and layout

Summary: 43 functions · [x] 17 · [~] 7 · [ ] 17 · n/a 2. The wall (`wall::layout`) is a live vertical stack with fixed gap, padding, hug height and fill width, and `arrange_layout` / `arrange_distribute` / `arrange_align` give one-shot row, stack, grid and spacing. Since 2026-11-26 frames have live auto layout (`fc_core::auto_layout`, `layout_*`): direction and wrap, gap, padding, the alignment box, space between, Hug / Fixed / Fill with min and max, absolute children and nesting, applied by the commands. Missing: grid flow and tracks, on-canvas handles to drag, stroke in layout, baseline alignment, components.

### F1 Turn auto layout on and off
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| F1.1 | Add auto layout | Figma + Pencil | [x] | Shift+A wraps a selection in a frame with auto layout (`layout_wrap`, flow from how the items are spread, their average gap) or turns it on for a selected frame; the Auto layout section's "+" (`layout_set`) |
| F1.2 | Suggest auto layout | Figma | [ ] | Nothing infers containers; `arrange_layout` only applies a shape the user picks |
| F1.3 | Remove auto layout | Figma + Pencil | [x] | The Auto layout section's "−" (`layout_remove`); children stay where they are. No recursive removal |
| F1.4 | Auto layout engine version | Figma | n/a | Legacy-engine compatibility; a new engine implements only the new behaviour (the inventory's own note) |

### F2 Flows (direction)
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| F2.1 | Horizontal and vertical flow | Figma + Pencil | [x] | Horizontal and vertical flow on frames, live (`fc_core::auto_layout`, applied by every board command) |
| F2.2 | Wrap | Figma | [x] | Wrap: rows break at the frame's width |
| F2.3 | Grid flow | Figma | [x] | Live grid flow (`Direction::Grid`, `auto_layout/grid.rs`): `columns`, `rows`, spans, cells. DA9 |
| F2.4 | Manual grids and tables | Pencil | [ ] | Containers can't nest (walls refuse walls); the Table card (DR5.14) is content, not layout |

### F3 Spacing between children (gap)
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| F3.1 | Numeric gap | Figma + Pencil | [x] | Gap in world units, negative allowed (-1000–10000) |
| F3.2 | Auto gap and distribution | Figma + Pencil | [~] | Packed or space between (`distribution`); no evenly or around |
| F3.3 | Gap between wrapped lines | Figma | [x] | Gap between wrapped rows (`line_gap`) |

### F4 Padding
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| F4.1 | Frame padding | Figma + Pencil | [x] | Padding per side, set together per axis or each side (`layout_set` `padding`) |
| F4.2 | On-canvas padding and gap handles | Figma | [~] | The selected auto layout frame shows its padding and gaps as tinted bands with their values and its sizing ("Hug × Fixed", kit G-04); they can't be dragged yet |

### F5 Child alignment
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| F5.1 | Alignment box | Figma + Pencil | [x] | The 3 × 3 alignment box on frames (`align_x`, `align_y`) |
| F5.2 | Text baseline alignment | Figma | [ ] | `AlignEdge` has no baseline |

### F6 Resizing behaviour
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| F6.1 | Fixed size | Figma + Pencil | [x] | Fixed per axis for frames with auto layout and their children (`width`, `height`) |
| F6.2 | Hug contents | Figma + Pencil | [x] | Hug per axis: a frame wraps its children and padding, nested frames inside out |
| F6.3 | Fill container | Figma + Pencil | [x] | Fill per child and axis (`layout_child`), shared among fill children along the flow |
| F6.4 | Min and max width and height | Figma | [x] | Min and max width and height per child (`layout_child`; 0 removes a limit) |
| F6.5 | Fallback size for dynamic sizes | Pencil | [ ] | No dynamic sizes to fall back from |
| F6.6 | Text layers inside auto layout | Figma + Pencil | [x] | Text labels in auto layout keep their size or fill; fill switches a hugging label to auto height |

### F7 Absolute position inside auto layout
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| F7.1 | Ignore auto layout | Figma + Pencil | [x] | "Ignore auto layout" (`is_absolute`): the child keeps its place. Hidden children take no room |
| F7.2 | Constraints with auto layout | Figma | [x] | An absolute child of an auto layout frame keeps constraints and follows them when the frame is resized (`auto_layout/reflow.rs`, `design_apply` `constraints`, the panel shows them under Ignore auto layout) |

### F8 Children: order, insertion, visibility and stacking
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| F8.1 | Reorder children | Figma + Pencil | [~] | Flow order is layer order, so `layer_move` and the layers panel reorder; no drag inside the flow on the canvas |
| F8.2 | Add children by dragging | Figma | [~] | An item dropped inside a frame with auto layout joins it, at the end of the flow; no slot under the pointer |
| F8.3 | Duplicate inside the flow | Figma | [~] | Ctrl+D on a card in a wall keeps the copy in that wall (`items::duplicate`), but at the end, not right after |
| F8.4 | Remove or hide children | Figma | [x] | Moving a child out of the frame takes it out of the flow; hidden children (`layer_hide`) take no room; deleting re-flows on the next command |
| F8.5 | Canvas stacking | Figma | [ ] | No overlapping children in walls, no first/last-on-top option |

### F9 Grid auto layout
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| F9.1 | Number of columns and rows | Figma | [x] | `columns` / `rows` as a count or tracks; the panel's Cols and Rows. DA9 |
| F9.2 | Track sizes | Figma | [x] | Fixed (`240`), `fr` (`"2fr"`) and Hug tracks; rows past the given ones hug. DA9 |
| F9.3 | Reorder tracks | Figma | [ ] | No tracks |
| F9.4 | Delete tracks | Figma | [ ] | No tracks |
| F9.5 | Grid gap and padding | Figma | [x] | Column gap (`gap`), row gap (`row_gap`), padding. DA9 |
| F9.6 | Automatic placement | Figma | [x] | Reading-order placement, explicit `grid_column` / `grid_row` placed first (CSS rule). DA9 |
| F9.7 | Span across cells | Figma | [x] | `column_span`, `row_span`; the panel's Col span and Row span. DA9 |
| F9.8 | Align objects in their cell | Figma | [x] | `cell_align_x` / `cell_align_y` per child, the frame's alignment by default |
| F9.9 | Add, move and swap grid objects | Figma | [ ] | No grid; `arrange_swap` swaps two items' places, which could back the swap gesture |
| F9.10 | Cell object sizing | Figma | [x] | Fill takes the cell area, fixed and hug keep their size; a row hugs its tallest card and stretches the ones that fill it. DA9 |

### F10 Strokes and layout
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| F10.1 | Include stroke in layout | Figma + Pencil | [ ] | Layouts use item boxes; stroke width never counts |

### F11 Content clipping
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| F11.1 | Clip content in an auto layout frame | Figma + Pencil | [x] | Frames clip their content ("Clip content", `frame_update`), with or without auto layout |

### F12 Nesting
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| F12.1 | Nested auto layout | Figma + Pencil | [x] | Frames with auto layout nest: inner ones hug first, outer ones place and fill them |

### F13 Auto layout in components and instances
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| F13.1 | What an instance may change | Figma | [ ] | No components or instances (see part G) |

### F14 Relation to CSS flexbox and grid
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| F14.1 | CSS equivalences | Figma + Pencil | n/a | Reference table for building the engine, not a feature; `wall::layout` covers only column, gap, padding, fill width |

## G. Components

Summary: 63 functions · [x] 1 · [~] 7 · [ ] 54 · n/a 1. The only reuse mechanism is synced copies (DR4.6, `items/sync.rs`): peer items that share kind data, caption and style on any board, with Break sync as detach. There is no main component, no per-property override, no variants, component properties, slots, swap or component panel.

### G1 Create and manage main components
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| G1.1 | Create a component | Figma + Pencil | [x] | `component_create` / `component` nodes (`fc_core::components`), Ctrl+Alt+K in the app. Used by DA4, DA8 |
| G1.2 | Create several components at once | Figma | [ ] | Nothing |
| G1.3 | Turn a component back into a layer | Figma + Pencil | [ ] | No components; Break sync (G5.1) is the nearest |
| G1.4 | Delete and restore a main component | Figma | [ ] | No main; deleting a synced copy leaves the others, nothing to restore |
| G1.5 | Visual marks for components and instances | Figma + Pencil | [x] | Purple selection outlines (`theme::selection_component`), diamond marks and violet names in the layers panel, instance section in the properties panel. Used by DA4 (agent side; app not used by a person yet) |
| G1.6 | Component derived from an instance | Pencil | [ ] | Nothing |

### G2 Instances: model, insertion and navigation
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| G2.1 | Main component and instance relation | Figma + Pencil | [x] | Instances are real items rebuilt from their main after every board command, ids kept (`design_tree/apply/components.rs`). Used by DA4, DA8 |
| G2.2 | Insert an instance from a components panel | Figma + Pencil | [x] | Assets tab "Components": click places an instance in the view, drag drops one (`design/components.rs`); `design_apply` insert `{"type": "instance"}`. Used by DA4, DA8 (MCP side) |
| G2.3 | Component details modal and playground | Figma | [ ] | Nothing |
| G2.4 | Quick insert from the keyboard | Figma | [ ] | No insert palette |
| G2.5 | Create instances by copying or duplicating | Figma + Pencil | [~] | `copy` of an instance makes another instance; `copy` takes `overrides`; built and tested, no passing scenario uses it yet |
| G2.6 | Go to main component | Figma + Pencil | [x] | "Go to main component" in the instance section; `design_read`'s `component.main`. Used by DA4 |
| G2.7 | Nested instances | Figma + Pencil | [x] | An instance inside a main becomes an instance in every instance of it; overrides reach it by key path (`status/label`). Used by DA4, DA8 |

### G3 Overrides
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| G3.1 | What an instance can override | Figma + Pencil | [x] | Any node property (text, fills, colours, visibility, fonts, icon, size) by key path; the instance's own look (`own`). Used by DA4 |
| G3.2 | Precedence when the main changes | Figma + Pencil | [x] | Overrides win over the main; everything else follows it. Used by DA4 (change of the main keeps each row's text) |
| G3.3 | Address inner and nested layers | Figma + Pencil | [x] | Key paths: `key`, else layer name; `/` steps into nested instances. Used by DA4, DA8 |
| G3.4 | Replace nodes inside an instance | Pencil | [ ] | Nothing |
| G3.5 | Keep overrides on variant change or swap | Figma | [~] | Overrides are by key, so they survive a variant switch or a swap; built and tested, no passing scenario uses it yet |
| G3.6 | Reset overrides | Figma | [~] | `reset_overrides` (all, or by key), "Reset all changes". Used by DA4 (core and MCP tests); built and tested, no passing scenario uses it yet |
| G3.7 | Push overrides to the main | Figma | [~] | Every edit on a synced copy already reaches all copies (`sync::propagate`); no main, no selective push |

### G4 Swap instances
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| G4.1 | Instance menu | Figma | [~] | Instance section: variant selects and instance-swap properties; no context menu yet |
| G4.2 | Replace by dragging from Assets | Figma | [ ] | No Assets panel |
| G4.3 | Replace with quick insert | Figma | [ ] | No quick insert |
| G4.4 | Swap from the context menu | Figma | [ ] | Nothing |
| G4.5 | Bulk library swap | Figma | [ ] | No libraries |

### G5 Detach instances
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| G5.1 | Detach an instance | Figma + Pencil | [~] | `detach` / Ctrl+Alt+B / "Detach instance": plain frames, nested instances stay instances. Synced copies still have "Break sync". Used by DA4 (tests); built and tested, no passing scenario uses it yet |

### G6 Edit the main component
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| G6.1 | Edit the main and propagate | Figma + Pencil | [x] | Edit the main (any tool): every instance follows on the next command. Used by DA4 |

### G7 Variants and component sets
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| G7.1 | Component set | Figma + Pencil | [x] | `component_set` node / `component_combine`; the set frame wraps its variants. Used by DA8 |
| G7.2 | Variant properties and values | Figma + Pencil | [x] | `variant` values per main; `design_read` lists a set's `variants`. Used by DA8 |
| G7.3 | Variant name syntax | Figma | [x] | Variants are named `prop=value, prop=value`. Used by DA8 |
| G7.4 | Create variants | Figma | [ ] | Nothing |
| G7.5 | Combine as variants | Figma | [~] | `component_combine`. Core test; built and tested, no passing scenario uses it yet |
| G7.6 | Pick a variant on an instance | Figma + Pencil | [x] | `variant` on insert and `instance_set`; variant selects in the instance section. Used by DA8 |
| G7.7 | Default variant | Figma + Pencil | [x] | An instance of a set shows its first variant. Used by DA8 |
| G7.8 | Component set layout and style | Figma + Pencil | [ ] | Nothing |
| G7.9 | Manage variant properties and values | Figma | [ ] | Nothing |
| G7.10 | Multi-edit variants | Figma | [ ] | Nothing |

### G8 Component properties
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| G8.1 | Instance properties panel | Figma | [x] | Instance section: a switch, text field or select per property. Used by DA8 (MCP side) |
| G8.2 | Boolean property | Figma | [x] | `boolean` property → the target's visibility. Used by DA8 |
| G8.3 | Text property | Figma | [x] | `text` property → the target text's words. Used by DA8 |
| G8.4 | Instance swap property | Figma | [x] | `instance_swap` property → a nested instance's main. Used by DA8 (Ask button's sparkle icon) |
| G8.5 | Preferred instances | Figma | [ ] | Nothing |
| G8.6 | Change a layer's linked property | Figma | [ ] | Nothing |
| G8.7 | Change a property's default | Figma | [ ] | Nothing |
| G8.8 | Unlink, rename, reorder, delete properties | Figma | [ ] | Nothing |
| G8.9 | Expose nested instances | Figma | [ ] | Nothing |

### G9 Slots
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| G9.1 | Create a slot | Figma + Pencil | [ ] | Nothing |
| G9.2 | Slot settings on the main | Figma | [ ] | Nothing |
| G9.3 | Slot preferred instances or suggestions | Figma + Pencil | [ ] | Nothing |
| G9.4 | Slot limits and warnings | Figma | [ ] | Nothing |
| G9.5 | Add and edit slot content in an instance | Figma + Pencil | [ ] | Nothing |
| G9.6 | What the slot layer allows in an instance | Figma + Pencil | [ ] | Nothing |
| G9.7 | Hide an unused slot | Pencil | [ ] | Nothing |
| G9.8 | Reset and empty a slot | Figma | [ ] | Nothing |
| G9.9 | Remove a slot from the main | Figma | [ ] | Nothing |
| G9.10 | Component properties and slots | Figma | [ ] | Nothing |
| G9.11 | Migrate placeholders to native slots | Figma | [ ] | Nothing |

### G10 Naming, organisation and documentation
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| G10.1 | Name components | Figma + Pencil | [ ] | Items have a layer `name`, but no component list to search or group by slashes |
| G10.2 | Organise by file structure | Figma | [ ] | No assets panel |
| G10.3 | Description and documentation link | Figma | [ ] | No description field on items (caption is visible text under the card) |

### G11 Practices that affect behaviour
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| G11.1 | Choose the right mechanism | Figma + Pencil | n/a | User guidance on variants, properties, swaps and slots; no behaviour of its own |
| G11.2 | Breaking and non-breaking changes | Figma | [ ] | Depends on properties, variants and name-matched overrides, none exist |
| G11.3 | Name inner layers | Figma | [~] | Every item has a `name`, editable in the inspector and by `item_update`; names drive no override matching |

---

## H. Styles, variables and libraries

Summary: 46 functions · [x] 0 · [~] 13 · [ ] 31 · n/a 2. Project colours (`ProjectInfo::colors`, referenced through `ColorRef::Project`) already behave like a single, colour-only variable list: named, editable in one place, shown in pickers, and followed by swatches, rich text, board colours, kanban and links. The biggest gaps: shape fill and stroke store raw `Rgba` (not linked), there are no number, string or boolean variables, no modes the user controls, no style entity (text, effect, grid) and no libraries.

### H1 Styles
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| H1.1 | Style types and model | Figma | [x] | Text styles (`variables/text_styles.rs`): family, weight, size, line height, letter spacing. Used by DA8 |
| H1.2 | Create styles | Figma | [x] | `variables_set` `text_styles`. Used by DA8 |
| H1.3 | Apply styles | Figma | [x] | `text_style` on a text (`design_apply`), the Variables section's Text style select, Assets tab text styles. Used by DA8 |
| H1.4 | Detach a style | Figma | [~] | A font setting given by hand detaches the style; "None" in the select. Core test; built and tested, no passing scenario uses it yet |
| H1.5 | Edit a style | Figma | [~] | Editing a style re-measures and re-lays out every text that uses it. Core test (DA8 uses the styles); built and tested, no passing scenario uses it yet |
| H1.6 | Organize styles | Figma | [ ] | No list of project colours or fonts; swatch and font cards on the board are the only view |
| H1.7 | Copy, duplicate, delete, move styles | Figma | [~] | `project_duplicate` copies colours and fonts with fresh ids and rewrites refs; no delete, duplicate or move of one colour |

### H2 Variables: model and management
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| H2.1 | Variable types | Figma + Pencil | [x] | Colour, number, string and boolean variables (`variables.rs`). Used by DA2, DA7, DA8 |
| H2.2 | Variables view | Figma + Pencil | [x] | The Variables window (G-11, `design/variables.rs`): collections by kind, a column per mode, edit colour (picker, hex), number and string values, create and remove (`variables_set`) |
| H2.3 | Create, duplicate, copy, delete variables | Figma + Pencil | [~] | Create and rename colours (`project_color_create`/`_update`, `swatch_create` reuses same value); no duplicate, copy or delete |
| H2.4 | Edit variables (panel, bulk) | Figma | [~] | Swatch inspector edits name, value (with eyedropper) and "Show in every colour picker"; no description, scope or bulk edit |
| H2.5 | Variable scoping | Figma | [~] | `is_in_palette` hides a colour from every picker; no per-property scopes |
| H2.6 | Variable collections | Figma | [x] | `collections` with their own modes; the Variables window lists them and makes new ones. Used by DA8 |
| H2.7 | Variable groups | Figma | [x] | `group/name` names; the window groups rows under their prefix. Used by DA8 |
| H2.8 | Variable aliases | Figma + Pencil | [x] | `"$other"` values, resolved in the target collection's mode; loops and kind mismatches refused. Used by DA8 |
| H2.9 | Import and export tokens (DTCG JSON) | Figma | [ ] | Missing; `workspace.json` is JSON but there is no token import or export |
| H2.10 | Variables when copying between files | Figma + Pencil | [~] | `project_duplicate` rewrites colour refs (`project_copy.rs`); pasting a clip into another project doesn't carry colours, no conflict dialog |
| H2.11 | Extended collections (multi-brand) | Figma | [ ] | Missing |

### H3 Modes and themes
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| H3.1 | Create and manage modes | Figma + Pencil | [x] | Modes per collection; the window adds a mode (+) and renames one (double-click), `mode_renames`. Used by DA2, DA8 |
| H3.2 | Default mode | Figma + Pencil | [~] | A collection's first mode is its default; a mode without values takes the default's. Core test; built and tested, no passing scenario uses it yet |
| H3.3 | Assign a mode to a layer or page, inheritance | Figma + Pencil | [x] | A frame's or board's mode, inherited per collection by name. Used by DA2 |
| H3.4 | Mode conflicts | Figma | [ ] | Missing (needs libraries and modes) |
| H3.5 | Variables in variant properties | Figma | [ ] | Missing (no variants, see Part G) |

### H4 Applying variables to properties
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| H4.1 | Variable picker | Figma + Pencil | [x] | Colour rows of the Design panel list the colour variables with their swatch (`inspector/design/tokens.rs`); a bound row shows the variable in a pill. No search in the list |
| H4.2 | Colour variables | Figma + Pencil | [~] | `ColorRef::Project` works for board colour, rich text, kanban, links, swatches; not item fill or stroke (`Style` is `Rgba`), no gradients or shadows |
| H4.3 | Number variables | Figma + Pencil | [x] | Radius, gap, padding, font size, stroke width bound to number variables (Variables section, `"$name"`). Used by DA8 |
| H4.4 | String variables | Figma + Pencil | [x] | String variables bind a text's font family (`font_family: "$font"`). Used by DA7 |
| H4.5 | Boolean variables | Figma + Pencil | [~] | Boolean variables bind visibility (`visible: "$flag"`). Core test; built and tested, no passing scenario uses it yet |
| H4.6 | Variables inside styles | Figma | [ ] | Missing (no style entity) |
| H4.7 | Variables in components and instances | Figma + Pencil | [x] | Instances copy their main's bindings and resolve them in their own mode (dark rows in DA2). Used by DA2, DA4 |
| H4.8 | Detach a variable | Figma | [x] | "Detach variable" on a bound colour row keeps the colour as a plain one (`design_apply` update) |

### H5 Styles versus variables
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| H5.1 | When to use styles or variables | Figma | n/a | Guidance, not a feature; informs our own model decision (TODO §20.1, §20.2) |

### H6 Libraries
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| H6.1 | Publish or create a library | Figma + Pencil | [ ] | Missing; projects share only the `assets/` folder by hash |
| H6.2 | Publish updates | Figma + Pencil | [ ] | Missing |
| H6.3 | Hide assets when publishing | Figma | [ ] | Missing |
| H6.4 | Unpublish a library | Figma | [ ] | Missing |
| H6.5 | Add or remove a library in a file | Figma + Pencil | [ ] | Missing |
| H6.6 | Libraries in drafts | Figma | n/a | Figma cloud drafts space; we have no drafts |
| H6.7 | Review and accept updates | Figma + Pencil | [ ] | Missing |
| H6.8 | Swap library | Figma | [ ] | Missing |
| H6.9 | Move published components between files | Figma | [ ] | Missing |
| H6.10 | Paste library assets into another document | Figma + Pencil | [ ] | Missing; a pasted swatch from another project loses its colour (reads grey) |
| H6.11 | Asset descriptions and docs | Figma | [ ] | Project colours and fonts have names only; projects have descriptions (`project_update`) |
| H6.12 | Library analytics | Figma | [ ] | Missing |

### H7 Ready-made design systems
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| H7.1 | UI kits and bundled systems | Figma + Pencil | [ ] | No templates or kits (DR9 not started) |

### H8 Design review against the system
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| H8.1 | Check designs | Figma | [ ] | Missing; contrast helpers (`palette::contrast`, `readable`) exist but only pick text colours automatically |

## I. Collaboration, history and import

Summary: 54 functions · [x] 5 · [~] 9 · [ ] 40 · n/a 0. Reusable today: comment cards with threads, resolve, own-message edit and delete, Markdown, emoji and `@` mentions; undo and redo per transaction; agents editing live over the app socket; a plain-JSON project folder that Git can version; SVG and image import. Missing: everything that needs other people (presence, sharing, permissions, live chat), version history, branches, anchored comments and `.fig`, Sketch or web-page import.

### I1 Multiplayer and presence
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| I1.1 | Real-time co-editing | Figma + Pencil | [~] | Agents edit the open project live over `.frankencanvas.sock` (`remote.rs`); no second human (fc-server, DR10.6 not started) |
| I1.2 | Avatars, cursors, Multiplayer tools | Figma | [ ] | Missing; agents have no presence or cursor (DR10.6.2, DR10.6.3) |
| I1.3 | Follow someone | Figma | [ ] | Missing |
| I1.4 | Spotlight | Figma | [ ] | Missing |
| I1.5 | People limits per file | Figma | [ ] | No multiplayer yet; caps would come with fc-server (DR10) |

### I2 Live communication
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| I2.1 | Cursor chat | Figma | [ ] | Missing |
| I2.2 | Audio | Figma | [ ] | Missing |
| I2.3 | Stamps, emotes, high five | Figma | [ ] | Missing; reactions are still open (DR5.21.10, DR10.4.4) |

### I3 Comments
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| I3.1 | Comment mode | Figma + Pencil | [ ] | No Comment tool in `tool.rs`; comments are cards added from the canvas menu "New comment" |
| I3.2 | Create and anchor a comment | Figma + Pencil | [~] | Comment card at a canvas point (DR5.18); no anchoring to an item, text range or region (DR10.5.1) |
| I3.3 | Content: formatting, emoji, images | Figma + Pencil | [~] | Messages are rich text (Markdown) with `:` emoji completion; no image attachments |
| I3.4 | Mentions | Figma | [~] | `@` completion over the people list (`richtext/complete.rs`, DR6.7); no notifications or real accounts |
| I3.5 | Threads: reply and react | Figma + Pencil | [~] | Reply in the card, `comment_add`; no reactions |
| I3.6 | Show and hide comments on canvas | Figma + Pencil | [~] | Comment cards are on the canvas, resolved ones fold and dim; no hide-all (DR10.5.6) or clusters |
| I3.7 | Comment list: sort, filter, navigate | Figma + Pencil | [ ] | No comment panel or list; `board_read` returns the cards |
| I3.8 | Resolve and reopen | Figma + Pencil | [x] | `comment_resolve`, card menu and inspector |
| I3.9 | Edit a comment | Figma | [x] | `comment_edit`, double-click your own message; only the author can edit |
| I3.10 | Move a comment's pin | Figma | [x] | The comment card moves like any card; there are no pins |
| I3.11 | Comments when the anchored layer changes | Figma + Pencil | [ ] | No anchoring; `project_duplicate` drops comment cards, like Figma's duplicate |
| I3.12 | Unread, link, notifications | Figma | [ ] | Missing (DR10.7); `fc://item` links exist but no "Copy link" on comments |
| I3.13 | Delete a comment or thread | Figma | [x] | `comment_delete` for your own message; deleting the card (`items_delete`) removes the thread |

### I4 Sharing and file permissions
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| I4.1 | Share dialog and model | Figma + Pencil | [ ] | Missing (DR10.3, DR10.4) |
| I4.2 | Permission levels | Figma + Pencil | [ ] | Missing (DR10.1 roles) |
| I4.3 | Link access (audience) | Figma + Pencil | [ ] | Missing (DR10.4 public link, password) |
| I4.4 | Invite specific people | Figma + Pencil | [ ] | Missing (DR10.2); the people list (`people_add`) is names only |
| I4.5 | Permissions inherited from folders | Figma | [ ] | Boards and folders nest, but carry no permissions |
| I4.6 | Request edit access | Figma | [ ] | Missing |
| I4.7 | Update the shared snapshot | Pencil | [ ] | Missing |
| I4.8 | Revoke the link | Pencil | [ ] | Missing (DR10.4.1) |
| I4.9 | Open and download a shared design | Pencil | [ ] | Missing; no one-file project export (DR14.4) |

### I5 History and version control
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| I5.1 | Undo and redo | Figma + Pencil | [x] | Ctrl+Z, Ctrl+Shift+Z, `history_undo`/`_redo`; one step per gesture or agent turn (`journal.rs`), 200 steps |
| I5.2 | Version history and auto checkpoints | Figma | [ ] | Missing (DR11.3); the operation log is in memory only |
| I5.3 | Create and name versions | Figma | [ ] | Missing |
| I5.4 | View an earlier version | Figma | [ ] | Missing |
| I5.5 | Restore a version | Figma | [ ] | Missing |
| I5.6 | Duplicate a version | Figma | [ ] | Missing; `project_duplicate` copies only the current state |
| I5.7 | Share a link to a version | Figma | [ ] | Missing |
| I5.8 | Delete a version's info | Figma | [ ] | Missing |
| I5.9 | Git versioning and recovery copy | Pencil | [~] | Project is a folder (`workspace.json` + `assets/`), saved atomically, Git-friendly; no recovery copy after a crash |

### I6 Branching
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| I6.1 | Create a branch | Figma | [ ] | Missing |
| I6.2 | Share a branch | Figma | [ ] | Missing |
| I6.3 | Update from main | Figma | [ ] | Missing |
| I6.4 | Resolve conflicts | Figma | [ ] | Missing |
| I6.5 | Request a review | Figma | [ ] | Missing |
| I6.6 | Review a branch's changes | Figma | [ ] | Missing |
| I6.7 | Merge a branch | Figma | [ ] | Missing |
| I6.8 | View and manage branches | Figma | [ ] | Missing; nearest is `project_duplicate` (an independent copy) |
| I6.9 | Branches and comments | Figma | [ ] | Missing |
| I6.10 | Incomplete merges or updates | Figma | [ ] | Missing |

### I7 Import
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| I7.1 | Import a Figma file (.fig) | Figma + Pencil | [ ] | Missing |
| I7.2 | Import Sketch files | Figma | [ ] | Missing |
| I7.3 | Paste from other tools | Figma + Pencil | [~] | SVG files import as sanitised vectors (`svg.rs`), images paste from the OS clipboard; pasted SVG markup becomes a note, not layers |
| I7.4 | Import web pages as layers | Pencil | [ ] | Missing; a pasted URL becomes a link card with a preview (`fc-net` `page.rs`, `url_add`) |

### I8 Platforms
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| I8.1 | Where each tool runs | Figma + Pencil | [~] | Native desktop app (Rust, egui; Linux is the tested one) plus `fc-mcp` for harnesses; no web editor or mobile app |

## K. Export to SVG and code

Added 2026-11-23 with part K of the inventory (the owner's own functions, `[Nuevo]`, not from Figma or Pencil).
Nothing exports yet. What exists to build on: the shape model (`ItemKind::Rect { radius }`, `Ellipse`,
`Path { points, closed }` in `fc-core/src/model.rs`), SVG **import** and sanitising (`fc-core/src/svg.rs`, drawn with
resvg), `wall::layout` (a column with gap and padding, the only flex-like layout), the inspector and `fc-mcp`.

### K1 Export as SVG
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| K1.1 | Export to an SVG file | New | [x] | `fc-core/src/export/svg.rs`: rectangles, ellipses, bezier paths, text as `<text>`, frames with clip paths, images as `data:` URIs, SVGs nested. "Export as SVG…" in the context menu and the Design panel; `export_svg` |
| K1.2 | Copy as SVG | New | [x] | Context menu Copy as ▸ SVG and the Design panel's Copy as SVG |
| K1.3 | Fidelity and limits | New | [~] | What SVG can't draw is left out and named. Chromium draws the SVG within 0.64 % of the render's pixels (DA6). Image crops aren't applied; text has no outlines |
| K1.4 | Export a logo or icon | New | [~] | Select a frame, Export as SVG…: the frame's box is the `viewBox`. No "mark as export asset" list |

### K2 Code export model
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| K2.1 | Intermediate tree | New | [x] | `fc-core/src/export/code.rs`: one tree of elements with CSS declarations feeds HTML + CSS and Tailwind. DA6 |
| K2.2 | Design to code mapping | New | [x] | Auto layout → flexbox, grid → CSS grid, free frames → absolute positions, variables → custom properties with `data-mode`, text with its type, icons inline, images from `assets/`. DA6 |
| K2.3 | Code quality | New | [~] | Readable classes from layer names, tokens kept as `var()`, no absolute positions inside auto layout. Effects and multi-fill paint are listed in `notes`, not exported |

### K3 Code formats
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| K3.1 | HTML + CSS + JS | New | [~] | HTML + CSS (`index.html`, `styles.css`, `@font-face` for the bundled fonts), no JS. DA6: the page in Chromium is within 1.14 % of the render's pixels |
| K3.2 | HTML + Tailwind | New | [x] | `tailwind.html`: the same elements with utilities and arbitrary values, tokens as CSS variables. DA6 writes it; not compared by pixels |
| K3.3 | React + CSS | New | [ ] | Missing; K3.3.1 variants and slots need components (G) |

### K4 Where you export
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| K4.1 | Export panel | New | [x] | Properties panel Export ▸ Code… |
| K4.2 | Code preview | New | [x] | Code window with HTML, CSS and Tailwind tabs, Copy, Save folder…, Refresh (`design/code_export.rs`) |
| K4.3 | Menu and shortcut | New | [ ] | Missing; `Ctrl + Alt + V` pastes style here, `Ctrl + Alt + C` is free in the app but means different things in Figma and Pencil |
| K4.4 | Destination | New | [~] | A folder (pages, stylesheet, `assets/`, `fonts/`, `assets::write_hand_off`); no zip |
| K4.5 | From the agent (MCP) | New | [x] | `design_export_code` (read only; `save_to` writes the folder). DA6 |

### K5 Order and dependencies
| Id | Function | Source | Status | What we have / what's missing |
|:--|:--|:--|:--|:--|
| K5.1 | What each part needs | New | n/a | A plan, not a feature. SVG (K1) can ship on Draft shapes before Design; code (K2–K3) waits for F, then G and H |

Counts: K: 16 functions · [x] 0 · [~] 0 · [ ] 15 · n/a 1.

---

## J. Keyboard shortcuts (compared table)

Summary: 178 shortcuts · same key 34 · other key or gesture 16 · none 128. The common core is already ours: tools V, H, R, O, P, T and N, select all, Esc, the Delete and Ctrl+D/C/X/V/Z/S basics, Ctrl+Shift+L lock, Shift+1/2/0 and the Shift-drag modifiers. What's missing is mostly keys for features we don't have yet (frames, auto layout, components, point editing, booleans, view aids). A few of our keys clash with the shared Figma/Pencil set (listed after the tables).

How to read "Ours today":
- **same**: our key or gesture does that action.
- **other**: we do the action with a different key or gesture.
- **none**: no shortcut. The action may still exist from a menu (named in the cell) or not at all.

Where our keys come from (all in `crates/fc-app/src/`):
- Tool keys: `tool.rs:63` (`TOOLS`).
- Bindings: `app.rs:32`, `clipboard/mod.rs:34`, `breadcrumb.rs:21`, `canvas/mod.rs:85`, `canvas/selection_keys.rs:31`, `boards/mod.rs:30` and `dashboard/mod.rs:35`, joined in `shortcuts.rs:80` (`AREAS`).
- Rich text keys: `richtext/editor.rs:55` (`SHORTCUTS`).
- Pointer modifiers: `canvas/drag.rs`, `canvas/view.rs:55` and `canvas/draw_mode.rs`.
- Copy, cut and paste: egui events, in `clipboard/mod.rs:76` and `import.rs`.
- Other keys outside the binding lists: F2 (`projects.rs:358`), image viewer keys (`image_viewer/mod.rs:315`), and egui's own interface zoom.

### Tools
Same 7 · other 2 · none 11.

| Action | Figma | Pencil | Ours today | Match |
|:--|:--|:--|:--|:--|
| Move | `V` | `V` | `V` Select | same |
| Hand | `H`; hold `Space` | `H`; `Space` + drag | `H`; `Space` + drag; middle button | same |
| Scale | `K` | `K` | No tool; corner handles of a multi-selection scale it (`place_scale`) | none |
| Frame | `F` or `A` | `A` or `F` | No frames; `F` and `A` are free | none |
| Section | `Shift + S` | — | No sections; `S` alone adds a scene | none |
| Rectangle | `R` | `R` | `R` | same |
| Ellipse | `O` | `O` | `O` | same |
| Line | `L` | — | Lines are dragged from a card's side handles (`connectors.rs`); `L` is free | none |
| Arrow | `Shift + L` | — | `C` Connect draws an arrow between two cards | other |
| Polygon and Star | — | — | No polygon or star | none |
| Place image | `Ctrl + Shift + K` | — | Toolbar Upload button (`import::open_file_dialog`) | none |
| Pen | `P` | `P` | `P` | same |
| Pencil (freehand) | `Shift + P` | — | `D` Draw mode (pencil, highlighter, erasers) | other |
| Text | `T` | `T` | `T` (places a text label at the pointer) | same |
| Comment | `C` | `C` | Comment cards from the context menu; `C` is Connect (clash) | none |
| Sticky note | — | `N` | `N` (note at the pointer, ready to type) | same |
| Zoom tool | hold `Z` [nd] | hold `Z` | No Zoom tool; `Z` is free | none |
| Eyedropper | `I` | `I` | Eyedropper button in the colour picker (`swatch_font/eyedropper.rs`) | none |
| Actions menu / command palette | `Ctrl + /` (`Ctrl + K` [nd]) | `Ctrl + P` | No palette | none |
| Focus the toolbar | `Ctrl + F6` | — | None | none |

Our tool keys that neither tool lists: `W` wall, `B` board, `S` scene, `D` draw (Figma uses `Shift + D` for Dev Mode).

### Selection
Same 3 · other 2 · none 8.

| Action | Figma | Pencil | Ours today | Match |
|:--|:--|:--|:--|:--|
| Select all | `Ctrl + A` | `Ctrl + A` | `Ctrl + A` (with only walls selected, their cards) | same |
| Add to selection | `Shift + click` | `Shift + click` | `Shift + click` or `Ctrl + click`, toggles | same |
| Deep select (nested layer) | `Ctrl + click` | `Ctrl + click` | `Ctrl + click` adds to the selection (clash); cards in walls are selected directly | none |
| Marquee over nested layers | `Ctrl + drag` | `Ctrl + drag` | A plain marquee already takes cards in walls; `Ctrl + drag` adds to the selection | other |
| Select children | `Enter` (or double-click) | `Enter` | `Ctrl + A` with a wall selected selects its cards | other |
| Select parent | `Shift + Enter` (`\` [nd]) | `Shift + Enter` | None; `Shift + Enter` creates the next item (clash) | none |
| Next / previous sibling | `Tab` / `Shift + Tab` | — | None | none |
| Clear selection | `Esc` | `Esc` | `Esc` (also returns to Select) | same |
| Invert selection | `Ctrl + Shift + A` | — | None | none |
| Select matching layers | `Ctrl + Alt + A` | — | Menu Select ▸ Every <kind> or Label (`items_find`) | none |
| Keyboard marquee | `Ctrl + Space` | — | None | none |
| Range / loose select in the layers panel | `Shift + click` / `Ctrl + click` | — (not listed) | No layers panel | none |
| "Select layer" menu under the cursor | `Ctrl + right-click` [tt] | — | None | none |

Our own: `Alt + drag` on empty space draws a lasso (`drag.rs` `begin_select`).

### Transform
Same 3 · other 3 · none 12.

| Action | Figma | Pencil | Ours today | Match |
|:--|:--|:--|:--|:--|
| Move 1 / 10 units | arrows / `Shift + arrows` | arrows / `Shift + arrows` | arrows / `Shift + arrows`, but 4 / 40 units (`NUDGE_STEP`) | same |
| Reorder auto layout / flex children | arrows | arrows | None; wall cards reorder by drag only | none |
| Resize keeping proportions | `Shift + drag` | — (not listed) | `Shift + drag` keeps the ratio; on images it frees it, since images keep it by default | same |
| Resize from the centre | `Alt + drag` | — (not listed) | None | none |
| Resize ignoring constraints | `Ctrl + drag` | — | None (no constraints); `Ctrl` inverts grid snap | none |
| Rotate in 15° steps | `Shift + drag` | — (not listed) | `Shift` on the rotate handle (`ROTATE_SNAP_DEGREES`) | same |
| Show and move the rotation origin | `Alt + R` | — | None | none |
| Flip horizontal | `Shift + H` | `Shift + H` | `Shift + H` | same |
| Flip vertical | `Shift + V` | `Shift + V` | `Shift + V` | same |
| Align top / left / bottom / right | `Alt + W/A/S/D` | `Alt + W/A/S/D` | Menu Arrange ▸ Align (`arrange_align`) | none |
| Centre horizontal / vertical | `Alt + H` / `Alt + V` | `Alt + H` / `Alt + V` | Menu Arrange ▸ Align | none |
| Distribute horizontal / vertical | `Alt + Shift + H/V` [nd] | — | Menu Arrange ▸ Distribute (`arrange_distribute`) | none |
| Tidy up | `Ctrl + Alt + Shift + T` [nd] | — | Menu Arrange ▸ Layout grid (`arrange_layout`) | none |
| Resize frame to fit content | `Ctrl + Alt + Shift + R` | — | None; notes and walls fit their height on their own | none |
| Turn snapping off for a moment | hold `Ctrl` | — | Hold `Ctrl`: inverts the board's grid snap (`view.rs:55`), so with snap off it turns it on | other |
| Toggle snap to pixel grid | `Ctrl + Shift + '` | `Ctrl + Shift + '` | None; grid snap per board in settings and the background menu | none |
| Step a number field by 1 / 10 | `↑` / `↓`, with `Shift` [nd] | — (not listed) | Inspector fields (egui `DragValue`) step with `↑` / `↓`; no ×10 with Shift | other |
| Drag to change a value (scrub) | `Alt` + drag on the field | — (not listed) | Plain drag on an inspector field; `Shift` slows it | other |

### Layers
Same 4 · other 3 · none 20.

| Action | Figma | Pencil | Ours today | Match |
|:--|:--|:--|:--|:--|
| Group | `Ctrl + G` | `Ctrl + G` | No groups | none |
| Ungroup (also remove a frame) | `Ctrl + Shift + G` or `Ctrl + Backspace` | `Ctrl + Shift + G` | No groups | none |
| Wrap in a frame | `Ctrl + Alt + G` | `Ctrl + Alt + G` | Menu Arrange ▸ Wrap in a wall (`arrange_wrap`) | none |
| Add auto layout / flex | `Shift + A` | `Shift + A` | Menu Arrange ▸ Layout (one-off, not live) | none |
| Remove auto layout / flex | `Alt + Shift + A` | `Shift + Alt + A` | None | none |
| Suggest auto layout | `Ctrl + Alt + Shift + A` | — | None | none |
| Duplicate | `Ctrl + D` | `Ctrl + D` | `Ctrl + D` (doesn't repeat the last offset) | same |
| Duplicate by dragging | `Alt + drag` | — (not listed) | `Alt + drag` (skips locked items and board cards) | same |
| Delete | `Delete` / `Backspace` | `Delete` / `Backspace` | `Delete` / `Backspace` | same |
| Bring forward | `Ctrl + ]` | `Ctrl + ]` | `Ctrl + Shift + ↑` | other |
| Send backward | `Ctrl + [` | `Ctrl + [` | `Ctrl + Shift + ↓` | other |
| Bring to front | `Ctrl + Shift + ]` | `]` | Menu Order (`items_reorder`) | none |
| Send to back | `Ctrl + Shift + [` | `[` | Menu Order (`items_reorder`) | none |
| Show / hide layer | `Ctrl + Shift + H` | — | Only drawings hide (menu); `Ctrl + Shift + H` opens the dashboard (clash) | none |
| Lock / unlock | `Ctrl + Shift + L` | — | `Ctrl + Shift + L` (`items_lock`) | same |
| Rename | `Ctrl + R` | — (not listed) | `F2` renames the current board (sidebar) | other |
| Use as mask | `Ctrl + Alt + M` | — | No masks | none |
| Flatten | `Alt + Shift + F` | — | None | none |
| Booleans: union / subtract / intersect / exclude | `Alt + Shift + U/S/I/E` | — | No booleans | none |
| Outline stroke | `Ctrl + Alt + O` | — | None | none |
| Layer opacity | `1`–`9`, `0` [nd] [tt] | — | Opacity only in the inspector (`item_transform`); digits are free | none |
| Padding on opposite / all sides | `Alt` / `Alt + Shift` on the padding handle | — | No padding | none |
| Padding on all sides (panel) | `Ctrl + click` on the padding field | — | No padding | none |
| Hug / Fill from the canvas | double-click / `Alt` + double-click an edge | — | None | none |
| Auto layout alignment box | arrows, `W A S D`, `B`, `X` | — | None | none |
| Drop into a nested auto layout | hold `Ctrl` while dragging | — | Dropping on a wall stacks the card, no key needed | none |
| Avoid nesting while dragging | hold `Space` [nd] | — | None | none |

### View and zoom
Same 5 · other 1 · none 17.

| Action | Figma | Pencil | Ours today | Match |
|:--|:--|:--|:--|:--|
| Zoom in / out | `Ctrl + +` / `Ctrl + -` (`Shift + +` / `Shift + -`) | `Ctrl + +` / `Ctrl + -` | Zoom pill buttons only; `Ctrl + =` / `Ctrl + -` scale the whole interface (egui default, clash) | none |
| Zoom with the wheel | `Ctrl + wheel` | `Ctrl + wheel` | `Ctrl + wheel`, pinch | same |
| Zoom to 100 % | `Shift + 0` [tt] (`Ctrl + 0` [nd]) | `Ctrl + 0` | `Shift + 0`, or click the zoom percentage | same |
| Fit everything | `Shift + 1` | `Shift + 1` | `Shift + 1` | same |
| Fit the selection | `Shift + 2` | `Shift + 2` | `Shift + 2` | same |
| Next / previous frame | `N` / `Shift + N` [nd] | — | None; `N` adds a note | none |
| Zoom tool | hold `Z`; `Alt + Z` out [nd] | `Z` + click / `Alt` + click / drag | None | none |
| Pan the canvas | `Space + drag`; arrows with nothing selected | `Space + drag`, middle button, `Shift + wheel` | `Space + drag`, middle button, scroll, `Shift + wheel` (egui); arrows don't pan | same |
| Pixel grid | `Ctrl + '` | `Ctrl + '` | Dot grid toggle in the background menu, no key | none |
| Pixel preview | `Ctrl + Alt + P` | — | None | none |
| Layout guides | `Shift + G` (or `Ctrl + Shift + 4`) | — | None | none |
| Rulers | `Shift + R` [nd] [tt] | — | None | none |
| Outlines view | `Ctrl + Shift + O` | — | None | none |
| Multiplayer cursors | `Ctrl + Alt + \` | — | None | none |
| Show / hide comments | `Shift + C` | — | None | none |
| Hide the whole interface | `Ctrl + \` | — (`Cmd + \` on macOS) | None; `Ctrl + \` centres text while editing rich text | none |
| Minimize the sidebars | `Ctrl + Shift + \` | — | Buttons hide and show the projects sidebar; no key | none |
| Interface scale bigger / smaller / default | `Ctrl + Shift + Alt + =` / `-` / `0` | — | `Ctrl + =` / `Ctrl + -` / `Ctrl + 0` (egui default; not verified by running the app) | other |
| File tab (pages and layers) | `Alt + 1` | — | None | none |
| Assets tab | `Alt + 2` | — | None | none |
| Libraries | `Alt + 3` | — | None | none |
| Design panel | `Alt + 8` [nd] | — | None | none |
| Switch file tab | `Ctrl + Tab` [nd] | — | No tabs | none |

Our own: `Alt + ←` / `Alt + →` back and forward between boards, `Alt + ↑` to the parent board, `Ctrl + Shift + H` the projects dashboard.

### Text
Same 3 · other 3 · none 6.

| Action | Figma | Pencil | Ours today | Match |
|:--|:--|:--|:--|:--|
| Edit the selected text | `Enter` (or double-click) | — (double-click) | Double-click, or start typing on a selected note (`start_typing_on_selection`); `Enter` does nothing | other |
| End editing | `Esc` [nd] | — (not listed) | `Esc` (`canvas/editor.rs:111`) | same |
| Multi-edit text | `Enter` with several texts | — | None | none |
| Bold / italic / underline | `Ctrl + B` / `Ctrl + I` / `Ctrl + U` | — | `Ctrl + B` / `Ctrl + I` / `Ctrl + U` | same |
| Font size | `Ctrl + Shift + <` / `>` | — | None | none |
| Font weight | `Ctrl + Alt + <` / `>` | — | None | none |
| Letter spacing | `Alt + <` / `>` | — | None | none |
| Line height | `Alt + Shift + <` / `>` | — | None | none |
| Align text left / centre / right / justify | `Ctrl + Alt + L/T/R/J` [nd] | — | `Ctrl + \` centres a block; no other alignments | other |
| Bulleted / numbered list | `Ctrl + Shift + 8` / `7` [nd] | — | Type `- ` or `1. ` (Markdown), or the `/` menu | other |
| Add a link | `Ctrl + Shift + U` (`Ctrl + K` [nd]) | — | `Ctrl + K` | same |
| Paste without formatting | `Ctrl + Shift + V` | — | None | none |

Our own, while editing rich text: `Ctrl + Shift + X` strikethrough, `Ctrl + J` highlight, `Ctrl + Shift + 1/2/0/9` heading 1, heading 2, body, small, `Tab` / `Shift + Tab` indent, `Shift + Enter` line break.

### Components
Same 0 · other 0 · none 10.

| Action | Figma | Pencil | Ours today | Match |
|:--|:--|:--|:--|:--|
| Create a component | `Ctrl + Alt + K` | `Ctrl + Alt + K` | No components; the closest is "Synced copy" in the menu (`items_synced_copy`) | none |
| Detach an instance | `Ctrl + Alt + B` | `Ctrl + Alt + X` | Menu "Break sync" on a synced copy (`items_unsync`), no key | none |
| Go to the main component | `Ctrl + Alt + Shift + K` | — | None | none |
| Insert an instance (quick insert) | `Shift + I` | — | None | none |
| Swap an instance | `Alt` + drag from Assets | — | None | none |
| Replace content inside an instance | — | `Alt + Shift + R` | None | none |
| Turn a frame into a slot | `Ctrl + Shift + S` | — | None | none |
| Remove a slot's frame, keep the property | `Ctrl + Shift + G` | — | None | none |
| Multi-edit variants | `Q` | — | None | none |
| Duplicate a component or variant | `Ctrl + D` | `Ctrl + D` | `Ctrl + D` duplicates items; there are no components | none |

### Vector editing
Same 1 · other 1 · none 27. A pen path can't be edited after it is made: no point-edit mode.

| Action | Figma | Pencil | Ours today | Match |
|:--|:--|:--|:--|:--|
| Enter point editing | `Enter` (or double-click) | `Enter` | No point-edit mode | none |
| Leave point editing | `Enter` (`Esc` [nd]) | `Enter` | No point-edit mode | none |
| Move or select points | `V` | `V` | `V` picks Select on the canvas; no point selection | none |
| Pen inside editing | `P` | `P` | `P` picks the Pen tool for a new path | none |
| Cut paths | `X` | `X` | None | none |
| Lasso | `Q` | — | `Alt + drag` lassoes items, not points | none |
| Eraser | `Shift + E` | — | Draw mode erasers work on ink strokes only, no key | none |
| Paint closed regions | `Shift + B` | — | None | none |
| Bend | hold `Ctrl` [nd] | `Ctrl + drag` a segment | None | none |
| Bend a segment without moving its neighbours | — (not listed) | `Ctrl + Alt + drag` | None | none |
| Straighten a segment | — (not listed) | `Ctrl + double-click` | None | none |
| Toggle smooth / corner point | `Ctrl + click` [nd] | double-click the point | None | none |
| Pull out symmetric handles | — (not listed) | `Ctrl + drag` a point | Drag while placing a point with Pen pulls a curve handle (`Drag::PenHandle`) | other |
| Break handle symmetry | `Alt + drag` [nd] | `Alt + drag` the handle | None | none |
| Move both handles together | `Shift + click` each, then drag | — | None | none |
| Join points | `Ctrl + J` [nd] | `Ctrl + J` | None | none |
| Select all points | — (not listed) | `Ctrl + A` | None | none |
| Duplicate points | — (not listed) | `Ctrl + D`; `Alt + drag` | None | none |
| Move points 1 / 10 | — (not listed) | arrows / `Shift + arrows` | None | none |
| Delete points, segments or handles | `Delete` | `Delete` / `Backspace` | None | none |
| Delete and heal | `Shift + Delete` | — | None | none |
| Add several vector layers to editing | `Shift + click` | — | None | none |
| Switch to another vector layer | `Ctrl + click` | — | None | none |
| Insert a point on a segment with Pen | click the path | `Alt + click` the segment | None | none |
| Move a point with Pen without drawing | — (not listed) | `Alt + drag` the point | None | none |
| Finish an open path | `Esc` | `Esc` | `Esc` or `Enter`; clicking the first point closes it | same |
| Multi-point box: ratio / centre / 15° / reposition | `Shift` / `Alt` / `Shift` / hold `Space` | — | None | none |
| Shape builder: subtract a region | `Alt + click` | — | No shape builder | none |
| Measure between points | `Alt` + hover | — | None | none |

### Drawing
Same 4 · other 0 · none 7.

| Action | Figma | Pencil | Ours today | Match |
|:--|:--|:--|:--|:--|
| Squares, circles and regular polygons | `Shift + drag` | — (not listed) | `Shift + drag` with Rectangle or Ellipse (`update_create`) | same |
| Draw or resize from the centre | `Alt + drag` | — (not listed) | None | none |
| Pencil: straight stroke | hold `Shift` | — | Hold `Shift` in Draw mode | same |
| Leave Pencil | `Esc` | — | `Esc` or the Done button ends the draw session | same |
| Radius of one corner | `Alt` + drag the corner handle | — (not listed) | One radius for all corners, in the inspector (`item_update` radius) | none |
| Crop image: apply / opposite sides / change ratio | `Enter` / `Alt` / `Ctrl` | — | Image viewer crop: `Enter` applies, `Esc` cancels; fixed ratios from a menu | same |
| Eyedropper: make a style or variable | hold `Ctrl + Shift`, then `Enter` or click | — | None | none |
| Remove fill / remove stroke | `Alt + /` / `Shift + /` [nd] | — | None | none |
| Swap fill and stroke | `Shift + X` [nd] | — | None | none |
| Lighten or darken a hex value | `Shift + ↑` / `↓` on the hex [nd] | — | None | none |
| Open the variable picker in a number field | `=` | — | No variables | none |

### Other
Same 4 · other 1 · none 10.

| Action | Figma | Pencil | Ours today | Match |
|:--|:--|:--|:--|:--|
| Show the shortcut reference | `Ctrl + Shift + ?` | `?` | None; the inspector's shortcut text (inspector.rs:68-75) lists keys that aren't bound (Space, Home, F, Ctrl+O) | none |
| Find | `Ctrl + F` | `Ctrl + F` | None; the sidebar search field finds boards by name | none |
| Copy / cut / paste | `Ctrl + C` / `Ctrl + X` / `Ctrl + V` | same | `Ctrl + C` / `Ctrl + X` / `Ctrl + V` | same |
| Paste to replace the selection | `Ctrl + Shift + R` | `Ctrl + Shift + R` | None; "Replace" on a media card picks a file (`image_replace`) | none |
| Paste over the selection | `Ctrl + Shift + V` | — | None | none |
| Copy as PNG | `Ctrl + Shift + C` | `Ctrl + Shift + C` | None; `Ctrl + C` on an image card also puts the image on the OS clipboard | none |
| Copy as HTML | — | `Ctrl + Alt + C` | None | none |
| Copy / paste properties | `Ctrl + Alt + C` / `Ctrl + Alt + V` | — | `Ctrl + C`, then `Ctrl + Alt + V` pastes the style (fill, stroke, width, text colour) | same |
| Undo / redo | `Ctrl + Z` / `Ctrl + Shift + Z` [tt] | `Ctrl + Z` / `Ctrl + Shift + Z` | `Ctrl + Z` / `Ctrl + Shift + Z` or `Ctrl + Y` | same |
| Save to version history | `Ctrl + Alt + S` | — | No version history (DR11.3) | none |
| Save / save as | — (not listed) | `Ctrl + S` / `Ctrl + Shift + S` | `Ctrl + S` (plus autosave); no Save As | same |
| New file / Home / open file | — (not listed) | `Ctrl + Shift + N` / `Ctrl + N` / `Ctrl + O` | `Ctrl + Shift + H` toggles the projects dashboard; no new or open key | other |
| Cursor chat | `/` | — | None | none |
| Measure distances | hold `Alt` + hover | — | None | none |
| Duplicate variables | `Shift + Enter` | — | None; `Shift + Enter` creates the next item | none |

### Clashes with the shared Figma and Pencil set
These keys would surprise a Figma or Pencil user in a Design mode:
- `C` is Connect; both tools use it for Comment.
- `Ctrl + click` adds to the selection; both tools use it for deep select.
- `Shift + Enter` creates the next item; both tools use it to select the parent.
- `Ctrl + Shift + H` opens the projects dashboard; Figma uses it to show or hide a layer.
- `Ctrl + =`, `Ctrl + -` and `Ctrl + 0` scale the whole interface (egui default); both tools use them for canvas zoom.
- `Ctrl + Shift + ↑` / `↓` reorder layers; both tools use `Ctrl + ]` / `[`, and those keys are free here.
- `Ctrl + \` centres rich text; Figma uses it to hide the interface.
- `N` adds a note, like Pencil; Figma [nd] uses it for the next frame.
- `D` opens Draw mode and `S` adds a scene. Neither tool binds these keys alone (Figma has `Shift + D` and `Shift + S`).

The common set's free keys here are `F`/`A` (Frame), `K` (Scale), `G` combinations (group), `I` (eyedropper) and `Z` (Zoom tool). The single-letter keys we already use are V H N W B C D T S R O P.

Counts: A: 57 functions · [x] 11 · [~] 27 · [ ] 18 · n/a 1. J: 178 shortcuts · same 34 · other 16 · none 128.
