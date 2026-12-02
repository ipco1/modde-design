# Pencil kit vs app: what the app does not have yet

Audit of `kiroween thing.pen` against the code on `main` (`6c6be3b`, 2026-12-01), asked by the owner ("revisa el
pencil por diseños que no tenemos en la app ahora"). Read-only: nothing was built or run, so "Present" means the
code draws it, not that a person checked it. Light frames were compared; the dark copies mirror them. Four parts,
one per area of the kit (A components, B Home/Draft/states/menus, C Design/Motion, D Settings/Account/Collaboration).

The app is now **Modde Design** (short **Modde**, domain modde.design). Every "Frankencanvas" string in the kit and the
app is listed in part D.

## Biggest gaps, by the product's priority (mood board → story → design → motion)

1. **Menus and floating bars (07c), for every mode.** There is no floating bar when an item is selected (only the
   text-editing bar), there are no always-dark `overlay/*` tokens, and the Draft right-click menu is still flat
   (~40 rows, none of the Add › / View › / Order › / per-kind submenus). Design has no layer menu with Add motion ›;
   Motion's menus have 3–4 of the kit's 10–20 rows.
2. **Stale "Soon" labels on things that work:** Present in the top bar (`topbar.rs:417`, `:445`), "Open in Design"
   in the Home project menu (`dashboard/menu.rs:67`), "Keyboard shortcuts" in the app menu (`topbar.rs:278`).
3. **Draft cards and lightbox (D-06, D-14–D-16):** the design-space and frame-preview cards lack the meta line,
   states and hover; the lightbox has no header, play/pause, time or progress.
4. **Collaboration on the canvas:** no live cursors (people or agent), no comment pins or threads, notifications
   bell disabled. Comments on a local board and the agent's cursor can be built without a server.
5. **Settings window (50):** today four checkboxes in a small window. Missing the section list, all rows (system
   theme, reduce motion, interface scale, snap and nudge defaults, media limits), shortcut rebinding, Agent and MCP
   status, About. All local.
6. **Design (G-xx):** no pages, no libraries or local styles, no Draw mode, no vector-edit bar; the colour picker is
   egui's default; angular/diamond gradients, noise/texture/glass/3D effects, per-corner radius, per-side stroke
   missing; background blur and blend modes saved but not drawn.
7. **Motion:** MOA9–MOA13 not built (variant transitions, timing variables, orient along path, mattes, parenting,
   markers, work area, render range); no keyframe panel (M-03); thin render queue; no anchor point; Mode, Matte and
   Parent columns are static text. MOA8 matches its frame except small items.
8. **Account (51) and server-side collaboration (52):** missing entirely; they need accounts and a server.
9. **Icons:** every Phosphor regular SVG is in the assets, 192 wired into `Icon`; 9 features use a different glyph
   than the kit; the kit names 3 icons Phosphor 2 lacks (`circle-wavy-check` → `seal-check`, `activity` → `pulse`,
   `play-fill` breaks the one-weight rule).
10. **Kit fixes:** Spanish left in H-05 New project, D-11 Share and the D-09 weekday initials; "Frankencanvas" in 20
    texts and 7 "F" logos.


## Part A · Kit components vs app: what the app does not have yet

Scope: `03 · Base components` (EtTVv), `04 · Draft components` (hqWmw), `05 · Design components` (KELfE),
`06 · Bars and panels` (WEDZ9), `07 · Motion components` (kXscc), `07b · Motion bars and panels` (MbAyr),
`02 · Icons` (VxxJu). Light sheets checked (the dark sheets are instances of the same components; the app has a
dark theme, `theme.rs` `ThemeMode::Dark`). Read-only audit of the code on 2026-12-01 (no build, no run), so
"Present" means the code draws it, not that a person checked the pixels.

Paths are relative to `crates/fc-app/src/` unless they start with `crates/`.

### 03 · Base components (EtTVv)

| Component | Status | What is missing | Where it would live |
|:--|:--|:--|:--|
| `JvaWl` Badge (count, beta, soon) | Partial | No `Badge/beta`: `BadgeKind` has only `Soon` and `Count`. The kit uses Beta on 3D transform / Perspective effects. | `widgets.rs:435` `BadgeKind`, `paint_badge` |
| `pKSWZ` IconButton, rows `24 · menu yes` / `32 · menu yes` | Partial | `icon_button` has no "opens a menu" variant (the 4×3 caret, `UtU94`). Only `tool_button` draws a flyout marker (`paint_flyout_marker`). | `widgets.rs:271` `icon_button` (add a `has_menu` flag reusing `paint_flyout_marker`) |
| `cX3Ta` Input: `prefix` (X / 1280), `unit` (100 %), `mixed` column | Partial | `Input` has only `None` and `Search` affixes. Number fields in the inspectors are egui `DragValue` with a `.suffix()` and a separate label, so no inline prefix label. No "Mixed" state anywhere: a multi-selection never shows mixed values. | `widgets/fields.rs:41` `Affix`, `widgets.rs:691` `drag_value`; callers in `inspector/design.rs`, `inspector/item.rs` |
| `bLYZZ` Cursor (`Cursor/person` María, `Cursor/agent` "Sebastian's agent") | Missing | No live cursor of another person or of the agent on the canvas. Agent edits arrive through `remote.rs` without any presence or pointer. | New `canvas/presence.rs` (overlay), fed by `remote.rs` / `fc-core` `remote.rs` |
| `R5y1gA` Slider (`/no`, `/yes` with value field) | Present (egui) | Sliders are egui `Slider` dressed by `theme.rs` visuals, not a kit widget; rail and knob sizes are egui's. Low priority. | `theme.rs:465` visuals; optional `widgets/choices.rs` |

Present: Button (4 kinds × md/sm × default/hover/pressed/disabled, with icon), ToolButton (flyout no/yes),
Tooltip (with and without shortcut), StatusBadge (dot + label, `dashboard/card.rs:134`), ShortcutKey,
SegmentedControl (text and icon), ModeSwitcher (Draft/Design/Motion, compact), Menu (MenuItem default/checked/
submenu/disabled/danger, header, separator), Select (default/open/disabled), Tabs, Checkbox (incl. indeterminate),
Switch, Radio, ColorChip and ColorField, PropertyRow and PanelSection, TreeRow (levels, hover, selected, renaming;
hidden/locked in `design/layers.rs`), Avatar and AvatarStack, Breadcrumb (short, truncated), Toast (info/success/
error with action), Modal, Popover, EmptyState, ProjectCard (preview/empty), NewProjectCard, ProjectRow.

### 04 · Draft components (hqWmw)

| Component | Status | What is missing | Where it would live |
|:--|:--|:--|:--|
| `o7mkE` CommentPin (default, unread, resolved, open) and CommentThread popover | Missing | Comments exist only as a card (`Card/Comment`). No pin anchored on an item or a point, no unread/resolved pin, no floating thread that opens from a pin. `fc-core/src/kinds/comment.rs` notes anchored comments are DR10.5, not built. | New `canvas/comment_pins.rs`; core anchor in `crates/fc-core/src/kinds/comment.rs` |
| `GNeJ4` Card/DesignSpace (empty, preview, updating, deleted, presence, hover, selected) | Partial | Drawn as a generic board tile (`canvas/cards/board.rs:358`) with "Open in Design". Missing: the 280-wide card with a row of screen thumbnails, the body line "3 screens · edited 5 min ago", the "Updating" badge, the deleted state with a Restore button, presence avatars, the hover "Open" overlay. | `canvas/cards/board.rs` (or a new `canvas/cards/design_space.rs`) |
| `llce9` Card/FramePreview (motion/design × default/hover/selected) | Partial | Card shows the picture, a film badge and the length. Missing: the header (MOTION / DESIGN source with mode icon, linked icon), the body (title "Card · Intro", meta "Composition · 60 fps · 2 min ago" or "390 × 844"), the play button, the hover hint "Double-click to expand". | `canvas/cards/frame_preview.rs` |
| `llce9` Draft/FrameLightbox (motion, design) | Partial | Has previous/next, "1 of N", Edit in Motion/Design, fullscreen, close. Missing: the top header (title + "Motion · composition · 2.0 s · 60 fps"), and in the action bar play/pause, the timecode "0:00:01:12 / 0:00:02:00", loop toggle and copy link. | `motion/lightbox.rs` |
| `llce9` ContextMenu/Frame | Present | (Send to Draft is in the browser menu and Design menus.) | — |
| `q4rNVM` TextFormatBar (closed, open) | Partial | The comment button is drawn disabled ("Comments on text are coming soon"); waits on anchored comments. | `canvas/format_bar.rs:245` |
| `PLEmk` Card footer chips: `Chip/Due` (default, soon, overdue, done) | Partial | Due chips have overdue and done tones only; no "soon" tone. Label, reaction and assignee chips are present. | `canvas/cards/todo/chips.rs:105` |

Present: content samples, Chip/Label, Chip/Reaction, Chip/Assignee (`organise/badges.rs`, `todo/chips.rs`),
Card/Note (colours, editing, footer), Card/Heading (`text.rs`), Card/Document (`page.rs`, compact and preview),
Card/Link (image, no-image, loading, failed), Card/Image (plain, caption) and Card/ImageStack, Card/File (generic,
pdf), Card/Video and Card/Audio, Card/Map, Card/Font, Card/Swatch (classic, spec, chip), Card/Todo and TaskRow,
Card/Table, Card/Kanban and Ticket, Card/Board (drop target via `canvas/drag.rs:669`), Card/Comment, Wall /
Column / ZoneFrame, Connector with label, SelectionOverlay (single, multiple with "N items"), UnsortedItem
(`organise/tray.rs`), Minimap.

### 05 · Design components (KELfE)

| Component | Status | What is missing | Where it would live |
|:--|:--|:--|:--|
| `cgEzX` Toolbar/VectorEdit | Missing | Vector edit mode works (`design/vector_edit.rs`) but has no floating bar: no move/pen/bend/paint-bucket/cut/lasso tools, no mirror none/angle/angle+length choice, no Done button. | `design/vector_edit.rs` (+ a bar fn like `canvas/draw_mode.rs` `bar`) |
| `cgEzX` Toolbar/Draw (Design: move, pen, brush, pencil; Stretch · Ink, weight, colour, brush types Ink/Marker/Points) | Missing | No Design pencil or brush. `design/flyouts.rs:51` says the Pencil row waits for it; Draft's draw mode is separate. | New `design/draw.rs`; `tool.rs` |
| `nfSC4` Layers/PageRow (`vZksl`: Components, Page 1) | Missing | A design space has no pages: the layers panel lists the board's items only. | `design/layers.rs`; core page model in `crates/fc-core/src/layers.rs` |
| `MUMk8` Popover/ColorPicker | Partial | Colour fields open egui's `color_picker_hsva_2d` (`inspector/design/tokens.rs:94`). Missing: Custom / Libraries tabs, the fill-type row inside the picker (solid, linear, radial, angular, diamond, image, video, pattern), the gradient bar with stops, eyedropper, format select + hex + alpha fields, "On this page" swatches. | `inspector/design/tokens.rs`, shared with `color_picker.rs` |
| `MUMk8` Popover/EffectMenu | Partial | Has drop shadow, inner shadow, layer blur, background blur. Missing: Noise, Texture, Glass, 3D transform (Beta), Perspective (Beta). Background blur and non-normal blend modes are kept in the file but not drawn on the canvas ("Soon on the canvas", `inspector/design_paint.rs:518`, `:546`). | `inspector/design_paint.rs:442`; paint in `canvas/vector_paint.rs` |
| `KVV3u` Props/Position | Partial | Align row, X/Y and angle present. Missing the rotate-90, flip horizontal and flip vertical buttons (flip exists only as an action/key, `design/actions.rs`). | `inspector/design.rs` `position_rows` |
| `KVV3u` Props/Appearance | Partial | Opacity, radius and blend present. Missing the per-corner radius toggle and fields (`shape/corner-individual`) and the visibility eye. | `inspector/design.rs` `appearance_rows` |
| `rCBda` Props/Fill | Partial | Solid, linear, radial, image present. Missing angular and diamond gradients, video and pattern fills. | `inspector/design_paint.rs`; core `crates/fc-core/src/paint.rs` |
| `rCBda` Stroke part | Partial | Colour, width, position (inside/center/outside), dash, caps none/round/square, joins present. Missing per-side strokes (`stroke/per-side`) and arrow/triangle/circle/diamond caps. | `inspector/design_paint.rs` `stroke_style`; core `paint.rs` |
| `i9Jxjh` Props/Typography | Partial | Font, weight, size, line height, letter and paragraph spacing, align, vertical align, resize modes, truncate, case present. Missing the OpenType features button/panel and a text-style picker from the section header (`style/text`). | `inspector/design/text.rs` |

Present: Canvas/FrameLabel (`canvas/cards/frame.rs`), Canvas/Selection with size label (`design/overlay.rs:166`),
Canvas/Measure (Alt), Canvas/SmartGuide (`design/guides.rs`), Canvas/AutoLayoutOverlay, Canvas/VectorPoints,
Canvas/Ruler (`design/rulers.rs`), Layers/Row (lock, eye, nesting), Assets/ComponentTile (`design/components.rs`),
Props/Layout (fixed/auto, direction, wrap, grid, gap, padding, min/max, clip), Props/Component (variant, boolean,
text, instance swap, go to main, detach), Modal/Variables (`design/variables.rs`: collections, modes, create).

### 06 · Bars and panels (WEDZ9)

| Component | Status | What is missing | Where it would live |
|:--|:--|:--|:--|
| `feJRQ` Toolbar/Design-Draw | Missing | Same gap as 05 Toolbar/Draw: no draw bar in Design. | `toolbar.rs` `DESIGN_BAR`, new `design/draw.rs` |
| `XaRY8` Toolbar/Design (none, move, frame, shape, pen, text) | Partial | Groups Move/Frame/Shapes/Pen/Text present (`design/flyouts.rs`). Missing rows: Arrow (Shift+L), Pencil (Shift+P), Text on path. Missing the bar's Comment and Draw buttons (`DESIGN_BAR` ends at Text, `toolbar.rs:144`). | `design/flyouts.rs:38-53`, `toolbar.rs:144`, `tool.rs` |
| `IxEM9` LeftPanel/Design | Partial | Layers and Assets tabs present. Missing the Pages section on top of the layer tree (Page 1, Components, "+"), and the Libraries part of Assets ("Recipe app system · 24 components · updated", "Icons · 377 icons"). | `design/layers.rs`, `design/assets.rs` |
| `miOUA` RightPanel/Design (nothing selected) | Partial | App shows frame sizes and "Open variables". Missing: Page section (page background), Local styles list (Colours · 12, Text · 8, Effects · 3), and Export for the page. Colour and effect styles don't exist (text styles live in Assets, `design/styles.rs`). | `inspector/design.rs:62` `frame_sizes_panel` |
| `B6xJG` RightPanel/Draft | Partial | Board settings, note, multiple-selection sections present. Missing: "Lock editing" works (it is disabled with a Soon badge, `inspector/board.rs:173`); the Design space section for a selected space card (name, preview mode Fit/Fill/Crop/Tile, "Updating preview…", Open in Design, Duplicate space); the board card inspector is three plain egui buttons (`canvas/cards/board.rs:131`). | `inspector/board.rs`, `canvas/cards/board.rs` `inspector` |
| `OEnm3` Home: SelectionBar ("3 projects selected · Change status · Duplicate · Move to trash") | Missing | Home has no multi-select of projects, so no bulk bar. | `dashboard/views.rs`, `dashboard/mod.rs` |
| `OEnm3` Home: ProjectMenu | Partial | "Open in Design" is still disabled with "Soon" ("Design mode is coming soon", `dashboard/menu.rs:67`) although Design ships; "Share" also disabled. Menu otherwise matches (Open in Draft, Rename, Duplicate, Change status, favourites, recents, trash). | `dashboard/menu.rs:54` |

Present: Window structure (6.1), TopBar (`topbar.rs`, short/truncated, compact), Toolbar/Draft with More flyout
(`toolbar.rs`, `toolbar/flyout.rs`), Toolbar/DraftDrawing (`canvas/draw_mode.rs`), CanvasZoom, LeftPanel/Draft
(boards and unsorted tabs, `projects.rs`, `organise/tray.rs`), HomeTopBar, NavItem, HomeSidebar
(`dashboard/bar.rs`, `sidebar.rs`), HomeHeader (status filter, sort, grid/list), HomeLayout (`dashboard/start.rs`).

### 07 · Motion components (kXscc)

| Component | Status | What is missing | Where it would live |
|:--|:--|:--|:--|
| `umeVY` Marker (composition "Intro", layer "Beat") | Missing | No markers at all (no `marker` anywhere in `motion/`). | `motion/timeline/mod.rs` ruler, `rows.rs`; core `crates/fc-core/src/motion/composition.rs` |
| `T6sYdL` Graph/Toolbar (value graph, speed graph, fit, ease linear/in/out/in-out/hold/custom) | Missing | The graph editor (`motion/timeline/graph.rs`) has no toolbar: no speed graph, no fit, no ease buttons. Easing is set from the key right-click menu or the toolbar's quick easing menu. | `motion/timeline/graph.rs` |
| `X68lT` Props/Keyframe (time, value, interpolation, easing, ease buttons, cubic-bezier + copy) | Missing | Selecting a key shows no Keyframe section in the properties panel. | `motion/properties.rs` |
| `IhBKG` Timeline/ColumnHeader, `MsBc3` Timeline/LayerRow | Partial | Columns are painted, but Mode, Matte and Parent & Link are static "Normal"/"None" text (`rows.rs:392-393`): no blend-mode select, no track matte, no pick-whip parenting. Missing the T (preserve transparency), shy and motion-blur switches. | `motion/timeline/rows.rs` |
| `c6KC2R` RenderQueue/Item, `D7gC5` RenderQueue/Header | Partial | Rows show status (Queued, Rendering %, Done, Failed), output module and path. Missing: the column header (# · Composition name · Status · Started · Render time), the per-item render checkbox, the "Needs output / Not chosen" state, the Started and Render time columns. | `motion/render.rs:231` `queue_tab`, `:272` `queue_row` |
| `mE9nj` Viewport/Transport | Partial | Timecode, fps, start/step/play/step/end, loop, zoom present. Missing the preview resolution dropdown ("Full"). | `motion/bars.rs` |
| `xrQqZ` Navigator/Bin, `G6dtT` Navigator/FrameThumb | Present | (Search and grid/list toggle are panel features, see 07b.) | — |
| `b7sVq` Props/Output | Partial | Add to queue, Export, summary, Format, Resolution present. Missing Color (sRGB) and Range (All, 0 to 2 s) selects. | `motion/properties.rs` |
| `TPvb5` Props/Composition | Partial | Duration, FPS, Repeat present. Missing Background colour and Motion blur (180°). | `motion/properties.rs` |
| `Eff4Z` Props/Transform | Partial | Position, Scale, Rotation, Opacity present. Missing Anchor (X, Y). | `motion/properties.rs`; core transform property |

Present: Keyframe (bezier/linear/hold × default/selected, `rows.rs:551`), KeyButton (property diamonds),
Timeline/Playhead, Timeline/PropertyRow, Timeline/Ruler, Timeline/Track (flat bars in label colour),
Timeline/CompTab, Timeline/Footer ("Frame render time", `timeline/mod.rs:262`), Graph/Area.

### 07b · Motion bars and panels (MbAyr)

| Component | Status | What is missing | Where it would live |
|:--|:--|:--|:--|
| `S2vzab` Toolbar/Motion (off, on) | Partial | Select, Hand, Zoom, Rotate, shapes, text, add keys, auto-key, presets, easing present. Missing the Anchor point tool (Y), the Pen tool and the Motion path toggle (`MotionTool` has 4 tools, `motion/mod.rs:60`). | `motion/mod.rs` `MotionTool`, `motion/bars.rs`, `motion/keys.rs` |
| `Je9yc` LeftPanel/Motion (thumbnails, list) | Partial | Pages, frames, durations, "Not animated", Animate present. Missing the header's search and the grid/list view toggle (only one view). | `motion/browser.rs` |
| `OGJ29` BottomPanel/Motion (layers, graph, queue) | Partial | Tabs, layers, graph and queue present. Missing in the layers header: the timecode field, layer search, shy / motion-blur / time-stretch toggles, the "Switches / modes" toggle. Missing in the queue: Pause, and the status footer ("Message: rendering…", "Memory in use", "Renders started"). | `motion/timeline/mod.rs`, `motion/render.rs` |
| `iT1ip` RightPanel/Motion (composition, layer, keyframe) | Partial | Composition and layer variants present with the gaps listed in 07 (Color, Range, Background, Motion blur, Anchor); the keyframe variant is missing. | `motion/properties.rs` |

Present: Motion window layout (`motion/mod.rs`), TopBar · motion (shared `topbar.rs`).

### 02 · Icons (VxxJu)

The app vendors the whole Phosphor regular set (1 512 SVGs in `crates/fc-app/assets/icons/regular/`) and wires
192 of them into the `Icon` enum (`icons.rs:250`, `icon_table!`). The kit's light sheet (`sPJgS`) has 403
Phosphor icons.

**Kit icons with no SVG in the app (3).** The kit names slugs that are not in Phosphor regular 2.1.1. These are kit
fixes, not app work:

| Kit icon | Kit slug | Fix |
|:--|:--|:--|
| `home/status` (J) | `circle-wavy-check` | renamed `seal-check` in Phosphor 2 (file present) |
| `collab/activity` (A) | `activity` | renamed `pulse` (file present) |
| `media/play` (K) | `play-fill` | fill weight breaks "one weight"; regular is `play` (the app uses it) |

**Hand-drawn icons (`vWs8Y`, 83).** None exists in the app: there is no folder for custom SVGs, and `icons.rs` only
loads Phosphor. Some have a Phosphor stand-in in the app today (bool ops use `unite`/`subtract`/`intersect`/
`exclude`; text align and bold use `text-align-*`, `text-b`; distribute uses `arrows-out-line-*`). The rest have
no glyph: draft/design-space, draft/eraser-partial, arrange/layout-masonry, text/color, design/text-on-path,
vector/mirror-* (3), vector/outline-stroke, vector/offset, vector/width-profile, vector/lasso, vector/pattern,
brush/scatter, bool/shape-builder, prop/flip-h/v, prop/constraint-* (10), layout/* (11: auto-layout, gap, padding,
padding-individual, align-matrix, size-fixed/hug/fill, min-max, absolute), shape/corner-* (3), stroke/* (15:
inside/center/outside, per-side, dash, 7 caps, 3 joins), fill/* (7), effect/* (4), type/* (7), text/paragraph,
text/slash, collab/comment-resolved, draft/heading. Where: a new `crates/fc-app/assets/icons/custom/` plus a second
table in `icons.rs`.

**Same concept, different glyph** (the app draws the feature with another Phosphor icon than the kit):

| Kit | Kit slug | App slug (where) |
|:--|:--|:--|
| action/undo, action/redo | `arrow-u-up-left`, `arrow-u-up-right` | `arrow-counter-clockwise`, `arrow-clockwise` (`topbar.rs:265-268`) |
| view/lock | `lock-simple` | `lock` (`canvas/lock_badge.rs`, `design/layers.rs`) |
| misc/settings | `gear` | `gear-six` (`canvas/view_menu.rs`, `dashboard/sidebar.rs`) |
| draft/pen | `pen` | `pen-nib` (`canvas/draw_mode.rs`, `topbar.rs`) |
| draft/wall | `rectangle` | `columns` (`canvas/menu.rs`) |
| draft/link | `link-simple` | `link` (`canvas/cards/bookmark.rs`) |
| view/grid | `hash-straight` | `grid-four` / `hash` |
| design/polygon, layer/polygon | `triangle` | `polygon` (`tool.rs`) |
| action/duplicate | `copy-simple` | `copy` |

**Kit Phosphor icons not wired into `Icon` (178).** The SVG file is there; each is one `icon_table!` line. Most
belong to features that don't exist yet: Q · Settings, account and collaboration (47), I · layers, components,
styles, variables (23: comp/create, push-to-main, lib/*, branch/*, var/* types, collab/cursor-chat, spotlight,
audio), H · properties panel (16: rotate-90, shader, noise, texture, glass, 3D, perspective, valign-*, rtl,
to-vector…), B · Draft tools and kinds (14: image-stack `cards`, video-camera, swatches, palette-extract,
guide-card, web-clipper, quick-notes, stock-images, ai…), A · shared (12: duplicate, import, lock/unlock, grid,
user-add, activity, key, code-embed, plug, settings), P · menus and bars (9), F · Design toolbar (8: scale, section,
brush, draw-mode, find-replace, outline-view, thumbnail…), D · text editor (8: highlight, toggle, indent, outdent,
mention, emoji, internal-link, hashtag), N · transport and render (7: step-back/forward, stop, transparency,
queue, folder, rendering), C · operations (7), E · tasks (6), G · vector (5), M · timeline (5: shy, motion-blur,
pick-whip, marker, work-area), L · motion tools (4: anchor-point, stagger, speed-graph, ease-custom),
J · Home (3), K · playback (3), O (1: exit-fullscreen `corners-in`).

### Summary of the biggest gaps

1. Presence and anchored comments: no Cursor/person or Cursor/agent on the canvas, no CommentPin/thread popover,
   and the format bar's comment button is disabled. These are the kit's collaboration pieces on the canvas.
2. Design editing bars: Toolbar/VectorEdit and the Design draw bar (Toolbar/Draw, Toolbar/Design-Draw) are
   missing; the Design toolbar lacks Arrow, Pencil, Text on path, Comment and Draw.
3. Design pages and styles: no Pages section or PageRow, no Libraries, and the empty-selection right panel lacks
   Page, Local styles (colour/text/effect) and page Export.
4. Design property gaps: the colour picker is egui's default (no fill types, gradient stops, hex/alpha, page
   swatches); effects lack Noise/Texture/Glass/3D/Perspective; no per-corner radius, per-side stroke, arrow caps,
   angular/diamond gradients, OpenType, flip/rotate-90 buttons; background blur and blend modes are not drawn.
5. Motion: no Markers, no Props/Keyframe section, no graph toolbar (speed graph, ease buttons); layer Mode/Matte/
   Parent columns are static text; Anchor, Background, Motion blur, Color and Range are missing from properties;
   the toolbar lacks Anchor, Pen and Motion path; render queue lacks header columns, checkboxes, Pause and footer.
6. Draft cards: Card/DesignSpace and Card/FramePreview are simplified versions of the kit (no meta lines, states,
   presence, hover overlays); the lightbox has no header, play/pause or timecode.
7. Home: no multi-select SelectionBar; the project menu still shows "Open in Design" as "Soon" although Design
   ships. RightPanel/Draft's "Lock editing" is disabled.
8. Base widgets: no Badge/beta, no IconButton menu caret, no Input prefix/unit affixes and no "mixed" state.
9. Icons: 83 hand-drawn kit icons have no asset; 9 shipped features use a different Phosphor glyph than the kit;
   the kit itself names 3 slugs that Phosphor 2 doesn't have.

## Part B · Pencil vs app: Home (08), Draft (10), Extra states (30), Context menus and floating bars (07c)

Read-only audit, 2026-12-01. Sources: `kiroween thing.pen` (frames `brMHZ`, `zZiQ3`, `B0kVK`, `eGS4e`; dark copies
`ftQbq`, `XDzPi`, `F0fk3` have the same screen codes, none is dark-only), `docs/design/menus-and-bars.md`, and the
code in `crates/fc-app/src`. Paths below are relative to `crates/fc-app/src` unless they start with `crates/`.
Nothing was built or run; statuses come from reading the code.

### 07c · Context menus and floating bars (`eGS4e`)

The biggest gap of this area. The 07c look and structure is not built. `docs/TODO.md` lines 1144-1158 are still open, except the Pencil design line.

| Screen | Status | What is missing | Where it would live in code |
|:--|:--|:--|:--|
| §1 Foundations, overlay tokens | Missing | No `overlay_*` functions in `theme.rs` (only `overlay_scrim`). Menus follow the theme (`widgets::menu_frame` = `bg_elevated`, light in the light theme). The kit wants always-dark `#1E1E1E` with hover `#2C2C2C`, accent-filled hovered row, 24 px rows, 11 px medium text, 8 px padding, radius 12, no icons. Today: 28 px rows (`widgets.rs:52`), icons in rows, 4 px padding, `RADIUS_MD`, separators 4+1+4. | `theme.rs` (tokens), `widgets.rs` `menu_row`, `menu_frame`, `menu_separator` |
| §2 Floating bar parts (BarButton, BarMenuButton, BarColor, BarTextMenu, BarSelect, BarField, BarDivider; states rest/hover/pressed/on/mixed/disabled/open) | Missing | None of these parts exist as widgets. The only floating bar is the text-edit bar (`canvas/format_bar.rs`), with its own 32 px buttons, light `menu_frame` style and an "on" state only (no mixed, no open-with-hover-fill). | new `widgets/bar.rs` (or `canvas/floating_bar/`), reusing `format_bar.rs` pieces |
| §3 Floating bars by selection kind (Note, Text, Shape, Shape with text, Image, Line, Video/audio, Board card, Several, Design text, Design frame, Locked) | Missing | No bar shows when an item is **selected**. The rule "8 px above the selection, flipped below when there's no room, hidden while dragging, resizing or panning" is not built. The only bar is `format_bar.rs`, and it shows only while text is being edited. | new `canvas/selection_bar.rs` + one `bar` hook per card in `canvas/cards/<kind>.rs`; Design bars in `design/` |
| §4 Popovers (note colour, text colour + highlight, fill, stroke, shape, font style, text style, list, weight, align, line width, dash, line ends, route, speed, align and distribute, layout, board icon) | Missing | None exists as a dark bar popover. Some values have other UI: text colour and highlight lists in `format_bar.rs`; align, layout and route in the inspector and the context menu; board icon picker `design/icon_picker.rs`, `boards/icon.rs`. "Font style" (Sans/Serif/Mono/Hand) for notes has no model counterpart that I found. | popovers next to the selection bar; data from `fc_core::color::palette` |
| §5 Tooltip | Partial | Dark tooltip with shortcut exists (`widgets/hints.rs`). Missing: the 5 px arrow toward the button, the fixed 500 ms delay and hide-on-press (egui defaults are used). | `widgets/hints.rs` |
| §6 Note bar, every state in place; FigJam selection | Missing | No note bar. Selection handles are the app's own (`canvas/handles.rs`: 4 corners, a rotate knob, a connect port on the right). Missing: FigJam's 1.5 px `#0D99FF` box, 10 px white corner squares, 4 connector dots 18 px out, handles hidden while a popover is open. | `canvas/handles.rs`, `canvas/overlays.rs` |
| §7 Other selection kinds in place | Missing | Same cause as §3: text, shape, image, line, video, board card, several items, Design text and Design frame have no bar. | as §3 |
| §8 Draft · empty canvas (X-01, Add/View open, Paste greyed) | Partial | The entries exist but sit flat: about 40 rows (`canvas/menu.rs` `ADD_SECTIONS` + 20 `cards::ADD_ENTRIES` + `view_menu.rs` + `present::menu_section`). Missing: the 11-row layout with **Add ›**, **Paste special ›**, **View ›** (grid, snap, minimap, double-click toggles are top-level today), **Present ›**, "Board background ›" (named "Background" today, and drawn with a plain egui `menu_button`). Paste is always enabled; the kit wants it greyed with "Nothing to paste: copy something first". "Preferences…" is still in the canvas menu (the kit moves it to the app menu). Shortcut hints are missing on add rows (N, T, W, B, Ctrl+K, Ctrl+U). | `canvas/menu.rs`, `canvas/view_menu.rs`, `present.rs` `menu_section` |
| §8 Draft · one item (note: Copy/paste as open) | Partial | `SELECTION_SECTIONS` emits about 25 flat rows. Missing submenus: **Copy/paste as ›** (Synced copy, Break sync and Paste style are top-level today; "Copy link Ctrl+L" for an item was not found), **Order ›** (Bring forward and Send backward are top-level today), **Move to board ›** with "Send to Unsorted tray" inside, **Search ›**, **Export ›**. The primary row "Edit text (Enter)" is missing for notes; only board cards get "Open". Shortcuts `]` and `[` are missing on front/back. The kit's top-level "Connect ›" and "Convert to ›" exist. | `canvas/menu.rs`, `canvas/selection_menu.rs`, `canvas/arrange_menu.rs` |
| §8 Draft · image (X-02, Image › open) | Partial | Image entries are flat in the main menu (`canvas/image_menu.rs`). Missing: one **Image ›** submenu with View large (Space), Crop… (C), Add caption, Replace…, Download original…, Copy file path, Open gallery, Stack (Ctrl+Shift+S; today "Stack images" with no shortcut), Unstack, Extract palette. The same applies to the other kind submenus (Video ›, Link ›, Note ›, Board ›). | `canvas/image_menu.rs`, `canvas/media_controls.rs`, `web.rs`, `boards/mod.rs` `menu_section`, `swatch_font/palette.rs` |
| §8 Draft · several items (Arrange › Align open) | Present, small gaps | Arrange › Align/Layout/Same size/Swap/Wrap in wall/Avoid overlaps exist. Missing: the Align rows' shortcuts (Alt+A/H/D/W/V/S), "Wrap in wall Ctrl+G", and "Group in a free wall" inside Arrange (today it is a separate free-wall section). "Same size" is a separate section, not inside Arrange. | `canvas/arrange_menu.rs`, `canvas/cards/free_wall.rs` |
| §8 Design · empty canvas | Missing | Design boards use the Draft canvas menu. Missing: Figma's 7 rows: Paste, Paste here, Select all, Show/hide UI `Ctrl+\`, Rulers `Shift+R`, Layout guides ›, Variables…. | `canvas/menu.rs` (branch on design board) or `design/menu.rs` |
| §8 Design · layer (X-06, Add motion › open) | Missing | Only "Send to Draft", "Animate in Motion" and "Copy as › SVG" are added to the Draft menu (`design/export.rs:28-43`). Missing as menu rows: Paste here, Paste to replace, Copy as PNG, Copy/Paste properties, **Add motion ›** (Position, Scale, Rotation, Opacity, More ›, Apply animation style…), Move to page ›, Group/Frame/Ungroup, Flatten, Outline stroke, Use as mask, Add auto layout, Create component, Show/hide, Flip. Most of these actions exist in the Design action palette (`design/actions.rs`), so only the menu is missing. | `design/` new menu section; actions from `design/actions.rs` |
| §8 Motion · layer | Partial | The timeline row menu (`motion/timeline/rows.rs:404-420`) has Open composition, Stagger selected layers and Remove animation. Missing: Copy, Paste, Duplicate, Trim in/out at playhead, Split layer, Sequence layers…, Precompose, Parent ›, Track matte ›, Motion blur, Send to Draft, Delete. | `motion/timeline/rows.rs` |
| §8 Motion · keyframe (X-07, Easing › open, opens left) | Partial | A right-click on a key opens the easing rows directly (`motion/bars.rs:144` `easing_rows`, with spring rows added). Missing: the **Easing ›** submenu level, Interpolation…, Velocity… (Ctrl+Shift+K), Copy, Paste, Reverse, Select keys at this time, Delete. "Custom…" uses Ctrl+Alt+K, which differs from the kit. | `motion/timeline/rows.rs`, `motion/bars.rs` |
| §8 Motion · composition | Partial | The browser menu (`motion/browser.rs:208-232`) has Send to Draft, Open in Design, Nest in …, and Delete animation / Animate. Missing: Open (Enter), Duplicate (Ctrl+D), Rename (F2), Add to render queue (Ctrl+M). | `motion/browser.rs` |
| §9 X-03 note bar with colour, X-04 image bar, X-05 several items with align, X-08 Design text bar, X-09 heading bar flipped below with text style | Missing | Same cause as §3: no selection bars. | as §3 |
| §9 X-01, X-02, X-06, X-07 | Partial or missing | As the §8 rows above, plus the dark look from §1. | as above |

### 08 · Home · Light (`brMHZ`)

| Screen | Status | What is missing | Where it would live in code |
|:--|:--|:--|:--|
| H-04 Project menu (`FtfHe`, `ProjectMenu dG20a`) | Partial | "Open in Design" is disabled with "Soon" and the ponytail says Design isn't built, but Design mode exists now (`dashboard/menu.rs:67-70`). "Share" is "Soon". "Open (Enter)" is missing as a row separate from "Open in Draft". Missing shortcuts: Rename F2, Duplicate Ctrl+D, Move to trash Del. The app adds "Project details…", which is not in the kit. | `dashboard/menu.rs` |
| H-02 Recent (grid) (`W0OE4`) | Partial | The card has no collaborator avatars on the name line (ponytail at `dashboard/card.rs:114`). Thumbnail, status, "Edited … ago" and the hover "…" exist. | `dashboard/card.rs` |
| H-05 New project (`Po9sf`) | Partial | The starting points are Empty + Mood board, Creative brief, Project plan (`dashboard/shelf.rs:11`). The kit's **"Mobile app"** (mood board + an empty design space) has no template. **Spanish in Pencil:** "Descripción (opcional)" (`kYpyf`, also the layer name `TbLJ7`), the sample text "App para cocinar en casa con lo que hay en la nevera." (`x149nJ`), "Punto de partida" (`PJg3O`), "«App móvil» crea un moodboard en Draft con un espacio de diseño vacío para las pantallas." (`jd9Gn`), and the layer names "Vacío" (`U8tBSO`) and "App móvil" (`bfQH0`). The dark copy has the same strings (`H2yyg0` …). | `dashboard/dialog.rs`, `dashboard/shelf.rs`, `crates/fc-core/src/templates/system.rs` |
| H-01 First use (`c0jy77`) | Partial (small) | The empty state exists (`dashboard/start.rs`). The third featured tile is "Project plan"; the kit has "Mobile app · Mood board + design space". The copy differs slightly ("A project holds your mood board…" vs the kit's "…your mood board in Draft and your screens in Design. Start empty or from a template."). | `dashboard/start.rs`, `dashboard/shelf.rs` |
| H-06 Project search | Present, small gap | Groups Projects, Boards and Items with context exist (`search/results.rs`). **Spanish layer names in Pencil:** "Proyectos" (`U29FNh`), "Tableros" (`GpOBE`), "Elementos" (`S0oWb`), "Recetas favoritas" (`P7uV5e`). The visible text is English. | n/a (Pencil only) |

Present: **H-03** List view with Name, Status, Owner, Last opened and Created columns, plus the status filter menu with "Clear filters" (`dashboard/views.rs`, `dashboard/menu.rs`). The Home bar still shows "Frankencanvas" (`dashboard/bar.rs:17`), which the pending Modde rename will change.

### 10 · Draft · Light (`zZiQ3`)

| Screen | Status | What is missing | Where it would live in code |
|:--|:--|:--|:--|
| D-10 Collaboration (`AbNbh`) | Missing (mostly) | No live cursors for people or agents (`Cursor/person`, `Cursor/agent`), and no "Agent note · Writing a mood board summary…" indicator. The kit's **CommentPin** (default, unread, resolved, open) does not exist: comments are cards (`canvas/cards/comment.rs`). The top bar's AvatarStack exists (`topbar.rs:450`). | `canvas/` new presence overlay fed by `remote.rs`; comment pin in `canvas/cards/comment.rs` |
| D-11 Share (`x0Oou`) | Partial | The modal exists (`topbar/share.rs`). Invite, roles, public link and embed are shown disabled with "Soon". Missing entirely: the public link's options (password, allow download, show comments) and the embed code box. **Spanish in Pencil:** "Puede editar", "Invitar", "Personas con acceso", "Sebastian (tú)", "sebastian@correo.com", "MCP · conectado hace 1 h", "Enlace público de solo lectura", "Cualquiera con el enlace puede ver este tablero y sus sub-tableros", "app.ejemplo.com/s/recetas-9f2k", "Pedir contraseña", "Permitir descargar", "Mostrar comentarios", "Código para insertar en una web" (`TGaCI`; the dark copy `cLXtZ` has the same). Layer name "Agente de Sebastian". | `topbar/share.rs` (needs accounts and hosting for the rest) |
| D-14 Frames sent from Design and Motion (`R0NRvZ`, `Card/FramePreview K8wIMt`) | Partial | The card is only the picture plus a film badge and the length (`canvas/cards/frame_preview.rs`). Missing: the header with the source icon and "MOTION"/"DESIGN", the **linked** icon ("updates when the original changes"), the body with the title and meta ("Composition · 60 fps · 2 min ago" / "Frame · 390×844"), the centred play glyph, and the hover hint "Double-click to expand". | `canvas/cards/frame_preview.rs` |
| D-15 Expanded composition (`Wl60M`, `Draft/FrameLightbox/motion`) | Partial | The lightbox has the name, "1 of N" previous/next, Edit in Motion, fullscreen and close; it plays unless reduce motion is on (`motion/lightbox.rs`). Missing: pause/play, the time readout, repeat toggle, progress bar, copy link, and close on a click outside (only Esc and X were found). | `motion/lightbox.rs` |
| D-16 Expanded Design frame (`U3aKj`) | Partial | Same lightbox, still frame, with Edit in Design and fullscreen. Missing: copy link. | `motion/lightbox.rs` |
| D-06 Design space selected (`j6Rs8t`) | Partial | The card says "Open in Design" and a double-click opens it (`canvas/cards/board.rs:358-363`). Missing: the hover overlay with an "Open in Design" button, the "Updating" state while its preview rebuilds, and in the right panel the preview mode (All or Cover) and an "Open in Design" button (`inspector/board.rs` only shows the kind "Design space"). | `canvas/cards/board.rs`, `inspector/board.rs`, maybe a `BoardSettings` field in core |
| D-09 Tasks (`yL9BQ`) | Partial | Dates, reminders, assignees and overdue chips exist (`canvas/cards/todo/details.rs`, `todo/chips.rs`). The kit's **month date picker** is missing: the app uses quick dates (Today, Tomorrow, Next week) and a "YYYY-MM-DD" text field, built from plain egui widgets. **Spanish in Pencil:** the weekday initials "L M X J V S D" (`V1KV12`) should be English "M T W T F S S". | `canvas/cards/todo/details.rs` (a shared date grid could come from `calendar.rs`) |
| D-12 Search (`r0t8Tb`) | Partial (small) | The search box, type tabs, scope, filters, groups and highlighted matches exist (`search/panel.rs`, `search/results.rs`). Missing: automatic image matching by content or colour ("Has *orange* tones"). Images match only a description someone wrote (`crates/fc-core/src/search/describe.rs`, ponytail: no embeddings). The footer's "Ctrl+Enter to open in another tab" doesn't apply because there are no tabs. **Spanish layer names in Pencil:** "Colores", "Notas". | `crates/fc-core/src/search/` (index the palette from `color/extract.rs` as colour words) |
| D-03 Editing a note (`iPiph`) | Present, small gap | The format bar, block dropdown and note inspector (colour, labels, reactions, organise) exist. The bar is not in the 07c dark style (see §1). The comment button is disabled: "Comments on text are coming soon" (`format_bar.rs:248-251`). | `canvas/format_bar.rs` |

Present (one line each):
- **D-01** "Start your idea" panel with Mood board, Project brief and Plan, plus "See all templates" (`dashboard/start.rs`).
- **D-02** Board with every card kind shown (`canvas/cards/*`) and the board settings panel (`inspector/board.rs`).
- **D-04** Multiple selection: marquee, context menu and the right panel with align, distribute, layouts and connect (`inspector/selection.rs`). The menu has the 07c gaps listed above.
- **D-05** The More flyout and the click-to-place ghost (`toolbar/flyout.rs`, `canvas/create.rs`).
- **D-07** Shortened breadcrumb with "…", back and forward, the tree and the Unsorted tray (`breadcrumb.rs`, `boards/history.rs`, `organise/tray.rs`).
- **D-08** Draw mode with every bar control and the pill (`canvas/draw_mode.rs`).
- **D-13** Hidden interface (Ctrl+\) with the restore pill (`topbar/panels.rs`, `topbar.rs:197`).

Sample-content layer names left in Spanish in Pencil: "Note portada", "Swatch Limón", "Todo viernes", "Column favoritas", "Board referencias", "Board marca", "Idea de María", "Cursor agente", "Preview Inicio" (also "Label Inicio" and "Frame Inicio" in 07c X-06). AGENTS.md asks for English layer names.

### 30 · Extra states · Light (`B0kVK`)

| Screen | Status | What is missing | Where it would live in code |
|:--|:--|:--|:--|
| E-04 Read only (public link) (`wTG10`) | Missing | There is no viewer bar ("Recipe app / Mood board · Read only · Duplicate to my account · Sign in") and no read-only role. The local "Lock editing" (`present.rs`, DR13.4) covers only the no-edit canvas. This needs hosting and accounts. | new `viewer.rs` + `topbar.rs`; server side out of the app |
| E-03 Errors and offline (`B3W3QR`) | Partial | The offline banner widget exists but nothing shows it, because there is no offline signal (`banner.rs` docs, `expect(dead_code)`). Missing: a failed-upload **card in place** ("Couldn't upload · cheesecake.heic · format not supported · Retry"). Copy failures raise a toast with Retry (`import.rs:13`), and unsupported formats are only counted as skipped (`import.rs:332`), with no card. The link card without a preview and the error toast with Retry exist (`web.rs`). | `import.rs`, `canvas/cards/file.rs` (failed placeholder), `banner.rs` + a sync/network signal |
| E-02 Loading the board (`hr2VP`) | Partial | Skeleton blocks exist (`widgets/surfaces.rs:143-153`), and media cards, the gallery and the image viewer use them while decoding. Missing: the board-open first paint with card-shaped skeletons on the canvas and skeleton rows in the left and right panels. Boards load synchronously, so this state never shows. | `canvas/mod.rs`, `projects.rs`, `inspector.rs` (only if loading becomes async) |
| E-01 Switch to Motion (`WJw2d`) | Partial | The mode switcher works (`topbar.rs:105-110`). Missing: the Ctrl+1/2/3 mode shortcuts (no binding found) and the tooltip "Motion · Ctrl+3". The `topbar.rs:286` doc comment still says Motion shows "Soon"; the code doesn't. | `topbar.rs` `mode_switcher`, `shortcuts.rs` |

Present: **E-05** Compact window: icon-only modes, the "⋮" menu, panels as sheets, `BAR_COMPACT` and the compact zoom pill (`topbar.rs`, `topbar/panels.rs`, `toolbar.rs:125`).

### Stale "Soon" placeholders found in this area

- `topbar.rs:417-421`: the Present button says "Present: coming soon", but presenting works (`present.rs`, Ctrl+Alt+P, canvas menu).
- `topbar.rs:445`: the compact "⋮" menu shows "Present · Soon" for the same reason.
- `dashboard/menu.rs:67-70`: "Open in Design · Soon", but Design mode exists.

### Summary of the biggest gaps

1. **07c is not built.** No floating bar appears when an item is selected, for any kind, in Draft or Design. None of the bar parts or popovers exist, and the always-dark `overlay/*` menu look is missing (`theme.rs`, `widgets.rs`). Menus still follow the theme, with 28 px rows and icons.
2. **The Draft context menu is still flat, about 40 rows.** Add ›, View ›, Paste special ›, Present ›, Copy/paste as ›, Order › and the per-kind submenus (Image ›, Video ›, Link ›, Board ›) are missing. Paste never greys out.
3. **The Design and Motion context menus are thin.** The Design layer menu with Add motion › is missing (the actions exist in `design/actions.rs`). The Motion layer, keyframe and composition menus have 3–4 of the 10–20 kit rows.
4. **D-10 collaboration presence is missing:** live cursors for people and agents, the agent-writing indicator, and comment pins.
5. **D-14 to D-16 preview cards are partial.** The cards lack the header, title, meta, linked icon and hover hint. The lightbox lacks pause, time, repeat, progress and copy link.
6. **Smaller UI gaps:** the D-09 month date picker, the D-06 design-space hover/Updating/preview-mode controls, the E-03 failed-upload card in place, Ctrl+1/2/3 mode shortcuts (E-01), and Home collaborator avatars (H-02).
7. **Stale placeholders and copy:** "Soon" on Present (top bar) and "Open in Design" (Home menu) though both work. The "Mobile app" starting point (H-01, H-05) has no template.
8. **Spanish left in Pencil:** H-05 New project modal (Descripción (opcional), Punto de partida, the «App móvil» hint, the sample description, the Vacío and App móvil layer names); D-11 Share modal (about 13 strings); D-09 weekday initials L M X J V S D; plus many Spanish sample layer names. The same strings are in the dark copies.
9. **Missing because they need a server:** E-04 read-only viewer bar and the D-11 public link and embed options.

## Part C · Design and Motion screens: Pencil kit vs app

Audited against `main` at `6c6be3b` (2026-12-01 21:43, the merge of `feat/motion-moa8`, which landed during the
audit). Read-only: nothing was built or run, so every status comes from reading the code. Pencil text comes from
`kiroween thing.pen`, with instance overrides (`descendants`) resolved. Dark copies (VWmoM, lABwq, and the dark
halves of the MOA frames) were not compared.

Paths are relative to `crates/fc-app/src/` unless they start with `fc-core/`.

---

### 20 · Design · Light (b3W41)

| Screen (code + Pencil id) | Status | What is missing | Where it would live in code |
|:--|:--|:--|:--|
| G-10 Draw (R9oUPW) | **Missing** | Design has no Draw submode (`toolbar.rs:143` says "Design has no More flyout and no Draw mode"). Missing: the `Toolbar/Draw` bar (Move, Pen, Brush, Pencil, brush picker "Stretch · Ink", weight in px, colour chip) and the Brushes menu (Ink, Marker, Points). The core has no brush strokes and no variable width. | New `design/draw.rs`, plus a Design variant of `canvas/draw_mode.rs`; core brush or stroke-width data in `fc-core/src/vector/` or `paint.rs`; MCP `tools/vector.rs` |
| G-09 Vector editing (j2wvPo) | **Partial** | Point editing works (`design/vector_edit.rs`). Missing: the rest of the page dimmed while editing; the frame label "Logo · editing vector"; the `Toolbar/VectorEdit` bar that replaces the toolbar (Move, Pen, Bend, Paint bucket, Cut, Lasso, the three mirror modes "none / angle / angle and length", and **Done**). Today the mode ends only with Esc, Enter or a click away. | `design/vector_edit.rs` (state), `toolbar.rs` (bar swap, like the draw bar), `design/overlay.rs` (dim) |
| G-07 Colour picker (VbTaR) | **Partial** | The fill editor is panel rows (`inspector/design_paint.rs` `fill_rows` and `stop_rows`), and colours open egui's stock HSVA picker (`inspector/design/tokens.rs:94`). Missing: the kit's `Popover/ColorPicker` with Custom / Libraries tabs; a fill-type row (solid, linear, radial, **angular, diamond, video, pattern**: the last four don't exist in `fc-core/src/paint.rs` `FillKind`); a gradient bar with draggable stops and adding or removing stops; colour format select (Hex/RGB/HSL); "On this page" colours. The eyedropper exists only in the shared Draft `color_picker.rs`, not in the Design picker. | New `inspector/design/color_popover.rs`, or extend `color_picker.rs`; `FillKind` in `fc-core/src/paint.rs` |
| G-08 Effects (S3Er0) | **Partial** | The menu offers Drop shadow, Inner shadow, Layer blur and Background blur (`design_paint.rs:446`). Missing: **Noise, Texture, Glass, 3D transform (Beta), Perspective (Beta)**, both in the menu and in `EffectKind` (`fc-core/src/paint.rs:201`). Background blur is stored but not drawn ("Soon on the canvas" hint, `design_paint.rs:517`). The menu is a plain egui popup with no icons and no checked row, unlike the kit's `Popover/EffectMenu`. | `inspector/design_paint.rs` `effects_section`; `fc-core/src/paint.rs`; canvas paint in `canvas/vector_paint.rs` |
| G-13 Tool menus (XtHRP) | **Partial** | The flyouts are present (`design/flyouts.rs`). Missing entries the kit lists: Move › **Scale (K)**; Frame › **Section (Shift+S)**; Shape › **Arrow (Shift+L)**; Pen › **Pencil (Shift+P)**; Text › **Text on path**. `ponytail:` comments in `flyouts.rs:38,51` already note Arrow and Pencil. The app adds an icon picker row that the kit doesn't show. | `design/flyouts.rs`, `tool.rs` `TOOLS`; new core kinds for section and text on path |
| G-02 Space with screens (Dpxo6) | **Partial** | The layers panel is present (`design/layers.rs`). Missing: (1) the **Pages** list in the left panel (Page 1, Components, "+" add page); a design space is one canvas, and the breadcrumb's "Page 1" level doesn't exist; (2) the right panel's **page** variant: Page background (colour, eye, remove), **Local styles** (Colours · n, Text · n, Effects · n, "+" add style) and page **Export**. With nothing selected, the app shows the frame presets and "Local variables" instead (`inspector/design.rs:63`). | `design/layers.rs` (pages header), core pages model or nested boards; `inspector/design.rs` `frame_sizes_panel` |
| G-06 Components (A2D8s) | **Partial** | Instance section, variants, properties, Go to main and Detach are present (`inspector/design/component.rs`); the Assets tab lists components (`design/components.rs:195`). Missing: component **tiles with thumbnails** (the app shows text rows); the **Libraries** section and button (H6: "Recipe app system · 24 components", "Icons · 377 icons"); Go to main and Detach as header icon buttons (the app uses wide buttons). | `design/components.rs` `assets_section`, `design/assets.rs` |
| G-14 Send to Draft (E5oERK) | **Partial** | The canvas right-click menu on a top frame has "Send to Draft" and "Animate in Motion" (`design/export.rs:28-35`). The toast has "Open in Draft" (`motion/edit.rs:656`). Missing: the same menu on a **Layers row** (`layers.rs` has no context menu); a **board choice** (the card always goes to `draft_board_above`, `motion/edit.rs:626`); the kit's label "Open in Motion". | `design/layers.rs` (row `context_menu`), `motion/edit.rs` `send_to_draft` |
| G-03 Selected element (OCdwd) | **Partial (small)** | Selection box, handles, size label and the sections are present. Missing from `Props/Position`: **Rotate 90°, Flip H, Flip V** buttons (flip exists only as Shift+H/V in `design/keys.rs`). Missing from `Props/Appearance` and `Props/Stroke`: **individual corner radii** and **per-side stroke**. | `inspector/design.rs` `position_rows`, `appearance_rows`, `stroke_rows` |
| G-01 Empty space (E4vqp) | **Partial (small)** | Empty state with presets is present (`design/empty.rs`). It differs from the kit: presets are Tablet 768 × 1024 and "Phone" 390 × 844, where the kit has Tablet 834 × 1194 and "Mobile" 375 × 812 (`fc-core/src/kinds/frame.rs:93-95`). The "More sizes in the Frame tool (F)" line is missing. The breadcrumb "/ Page 1" level depends on the pages gap in G-02. | `fc-core/src/kinds/frame.rs` `FRAME_PRESETS`, `design/empty.rs` |

Present (one line each):
- **G-04 Auto layout (KayTt)**: padding and gap bands with values and "Hug × Hug" (`design/overlay.rs`); the full section with direction, 3 × 3 box, gap, padding and clip (`inspector/design/layout.rs`).
- **G-05 Text (ElMOF)**: caret editing (`design/text_tool.rs`); Text section (`inspector/design/text.rs`); font menu with search and sections (`design/font_picker.rs`). The kit's OpenType button is the only missing control.
- **G-11 Variables (zECpz)**: the modal with collections, modes, search and Create variable (`design/variables.rs`).
- **G-12 Measurements and guides (SQ6zI)**: Alt measurements (`design/overlay.rs`), smart guides (`design/guides.rs`), rulers with the selected span (`design/rulers.rs`).

---

### 40 · Motion · Light (smUKp)

| Screen (code + Pencil id) | Status | What is missing | Where it would live in code |
|:--|:--|:--|:--|
| M-03 Selected keyframe (gCo0T) | **Missing** | The right panel never switches to **Keyframe** (`Props/Keyframe`): Time, Value (X, Y), Interpolation select (Bezier…), Easing select, the editable curve, the preset buttons (linear, in, out, in-out, hold) and "copy as CSS". `motion/properties.rs` only has Output, Composition and the layer sections. Easing is set only from the toolbar menu, the key right-click menu, or the "Custom easing" window (four numbers, `motion/edit.rs:744`). The selected key's box on the motion path is not filled differently. | `motion/properties.rs` (new keyframe branch), `motion/path.rs` |
| M-06 Render queue (ZCKJP) | **Partial** | The tab, Render, Stop, progress, status, output module and output path are present (`motion/render.rs`). Missing: the **column header** (#, Composition name, Status, Started, Render time); the per-item **enable checkbox**; the **Render settings** line ("Best quality · Whole composition (0 to 2.0 s) · 60 fps"); "Time left"; **Pause**; the footer (Message, Memory in use, Renders started). The output path can't be chosen: it is always `renders/<file>`, and `RenderItem` in `fc-core/src/motion/output.rs:117` has no path, range or quality. | `motion/render.rs` `queue_tab` and `queue_row`; `RenderItem` |
| M-09 Render errors (AVqPV) | **Partial** | A failed item shows "Failed: reason" in red (`render.rs:330`), and an error toast appears (`render.rs:203`). Missing: the **"Not chosen" output path state in amber** (an item that waits for a path; needs a choosable path first); the toast's **"View log"** action (there is no render log); status colour on a status icon. | `motion/render.rs`, `toast.rs` |
| M-02 Open composition (V8Dvi) | **Partial** | The layout, viewer, motion path dots, transport, tabs, layer rows and bars are present. Missing in the **toolbar** (`motion/bars.rs`): Anchor point tool, Pen flyout, motion-path toggle; presets and easing are present. Missing in the **transport**: the preview resolution select ("Full"). Missing in the **viewer**: the **anchor point**; the core has no anchor property (`fc-core/src/motion/composition.rs` `Property`). Missing in **Properties**: Transform › Anchor; Composition › **Background** colour and **Motion blur (180°)**; Output › **Color** (sRGB) and **Range**. Missing in the **timeline** (`motion/timeline/rows.rs`): the layer search field; the shy, motion blur and time-stretch switches; the "T" column; "Switches / modes"; working **Matte** and **Parent & Link** cells (they are painted text "None", `rows.rs:392-393`). | `motion/bars.rs`, `motion/viewer.rs`, `motion/properties.rs`, `motion/timeline/rows.rs`, `fc-core/src/motion/composition.rs` |
| M-04 Graph editor (xtRgF) | **Partial** | The value graph replaces the time area on Shift+F3, and keys select and drag (`motion/timeline/graph.rs`, 101 lines). Missing: the editor bar with the **speed graph** toggle, **fit**, and the **easing preset buttons** (linear, in, out, in-out, hold, custom); value-axis labels; editing Bezier handles on the curve. The right panel can't "stay on the keyframe" because M-03 is missing. | `motion/timeline/graph.rs` |
| M-07 Send to Draft (J9orL6) | **Partial** | Works from the browser frame menu (`motion/browser.rs:211`), with the toast and "Open in Draft". Missing: the menu in the **viewer** and on the **composition tab** (neither has a context menu); "Send to Draft" on a **composition row** (`browser/compositions.rs` menu); the **board choice** ("by default, the last one used"). | `motion/viewer.rs`, `motion/timeline/mod.rs` `tabs`, `motion/browser/compositions.rs`, `motion/edit.rs` |
| M-08 Browser as a list (k02TI) | **Partial** | Only the thumbnail view exists. Missing: the header's **search**, **grid / list toggle** and the **list view** (icon, name, "2.0 s · 60 fps" or "Not animated"); the tooltip; the kit's side-by-side Pages / Frames columns (the app stacks them). | `motion/browser.rs` |
| M-01 Entering Motion (pptX5) | **Partial (small)** | Empty viewer, right panel and bottom panel messages are present, and so is "Animate" on frames without a composition (`viewer.rs:523`, `properties.rs:43`, `timeline/mod.rs:181`, `browser.rs`). Missing: only the browser header controls (search, grid, list) noted in M-08. | `motion/browser.rs` |

Present (one line each):
- **M-05 Recording keyframes (nReVj)**: red Record button, red viewer border and "Recording" pill; a drag writes position keys (`motion/viewer.rs`, `motion/bars.rs`).

---

### Motion · MOA8 (F8rg25): several compositions per frame and precompose

Built while I audited (`feat/motion-moa8`, merged in `6c6be3b`; scenario doc `docs/scenarios/MOA8-several-animations-per-frame.md`).

| Screen (code + Pencil id) | Status | What is missing | Where it would live in code |
|:--|:--|:--|:--|
| 1 · Browser, several compositions (M21mF6) | **Partial (small)** | Present: rows under the frame, default first with a *Default* tag, length · fps, "…" menu, F2 or double-click rename, "New composition" (`motion/browser/compositions.rs`). Missing: the **disclosure** (the rows can't fold); the frame caption "**3 compositions**" and "**Precomposed · 3 compositions**"; the inline rename error "**Button already has a composition named Intro**" (a refused rename is dropped silently or shown in the status line, `rename_row` at `compositions.rs:172`). | `motion/browser/compositions.rs`, `motion/browser.rs` `frame_tile` |
| 3 · Menus (klSyv) | **Partial (small)** | Composition row menu: Open, Rename, Duplicate, Set as default / checked Default composition, Add to render queue, Delete. Frame menu: New composition. Layer menu: Precompose… Ctrl+Shift+C (`timeline/rows.rs:417`). All present. The kit's later MOA9 menu also has "Composition settings… Ctrl+K", "Open recent ›", "Send to Draft" and "Transition to variant ›" on this row; none of them exist. | `motion/browser/compositions.rs` |

Present (one line each):
- **2 · Composition tabs (azFUL)**: tabs named "Frame · Composition", one per composition, Render queue last (`motion/timeline/mod.rs:136`).
- **4 · Precompose dialog (G1fuk)**: name field, hint, refused state with its reason, Enter and Esc (`motion/precompose.rs`).

---

### Motion · MOA9 + MOA12 (EOAAw): variant transitions, timing and easing variables

Scenarios not run (`docs/ROADMAP.md:99,102`). Nothing exists in core, MCP or app: no `variant`/`transition` code in `fc-core/src/motion`, and `fc-core/src/motion/variables.rs` handles only colour variables in fill keys.

| Screen (code + Pencil id) | Status | What is missing | Where it would live in code |
|:--|:--|:--|:--|
| Variant transition: `Props/VariantTransition` (w5kkL), its menus (He8Cv) | **Missing** | The right panel section on a main component: From (variant), Steps (target variant, length in ms, easing, remove), Add step, **Write keys**, the warning when a property can't be animated (for example a text colour), and the empty state. The composition menu's "**Transition to variant ›**" submenu (state = hover · 150 ms, …, "Several steps…"). | `motion/properties.rs` + `motion/component.rs`; core `fc-core/src/motion/instances.rs` / new `motion/apply/variant_transition.rs`; MCP `tools/motion.rs` |
| Timing and easing variables: `Modal/Variables/Motion` (iMA1p) | **Missing** | A **Motion** collection in the variables modal with **duration** (ms) and **easing** (cubic-bezier or a preset name) variables. It has modes **Standard / Reduced**, and Create variable gets a "Motion › Duration / Easing" submenu. `design/variables.rs` only knows colour, number, string and boolean. | `design/variables.rs`; `fc-core/src/variables.rs` (new kinds) |
| `Props/Keyframe/Timing` bound and unbound (tvyXv), key menus (sgF2v) | **Missing** | The keyframe panel's **Length** (time to the next key) and **Easing**, each bindable to a variable (var icon, detach). The key menu gets "Length ›" (segment length, variables, New duration variable…, Detach) and "Saved easings" with "Save as easing…" and "Detach (keep the curve)". This also needs M-03's keyframe panel, which doesn't exist. `Key` has `variable` only for fill colours (`composition.rs:238`). | `motion/properties.rs`, `motion/timeline/rows.rs` (key menu), `fc-core/src/motion/composition.rs` `Key` |

---

### Motion · MOA10 + MOA11 (msEt2): orient along path, track mattes, Parent & Link

Scenarios not run (`ROADMAP.md:100-101`). The only trace is the painted "Matte" and "Parent & Link" column titles, with static "None" text in each row (`motion/timeline/rows.rs:182,392-393`).

| Screen (code + Pencil id) | Status | What is missing | Where it would live in code |
|:--|:--|:--|:--|
| Layer switches and columns: OrientSwitch, MatteCell, ParentCell, menus (QrAWE) | **Missing** | Orient-along-path switch per layer. **Matte** dropdown: source (None or a layer), mode (Alpha, Alpha inverted, Luma, Luma inverted), "Show the matte source". **Parent** dropdown with the **pick whip** (a dashed line dragged to a row). Rows that would make a loop are disabled with the reason. The core has none of this: no orient, matte or parent on `TimeLayer` (`composition.rs:93`), no evaluation of it, no MCP ops. | `motion/timeline/rows.rs`; `fc-core/src/motion/{composition,evaluate}.rs`; render in `fc-render`; MCP `tools/motion.rs` |
| Properties Layer section: `Props/Layer` empty / set / refused (vFkl8) | **Missing** | A "Layer" section with Orient "Along path", Matte (source, mode, show source), Parent (pick whip, select) and the refusal line ("Ghost already follows Moon; parents can't make a loop."). | `motion/properties.rs` `layer_sections` |
| Viewer states (biuPV) | **Missing** | Matte preview with the matte drawn as a dashed outline; the matte source shown only as an outline with handles; a dashed line to the parent; an "Orient along path · -20°" readout with evenly spaced dots. Even spacing needs speed by arc length, which `motion/path.rs` doesn't do (it places dots at even time steps). | `motion/viewer.rs`, `motion/path.rs` |

---

### Motion · MOA13 (SKM9w): markers, work area, render range

Scenario not run (`ROADMAP.md:103`). Nothing exists: no `work_area` or `marker` anywhere in `fc-core/src/motion` or `fc-app/src/motion`. The ruler (`timeline/rows.rs` `paint_ruler`) only scrubs and shades the time past the end.

| Screen (code + Pencil id) | Status | What is missing | Where it would live in code |
|:--|:--|:--|:--|
| MOA13-A Time ruler: work area and composition markers (i9RRwL) | **Missing** | Work area bar over the ruler, with two handles and a draggable middle. B and N set its ends at the playhead. Playback and loop stay inside it. Shift+Home and Shift+End jump to its ends. A drag readout ("Work area end · 0:01.800 · 36 frames"). Composition markers on the ruler: * adds one, also while playing; drag moves it; a double-click opens it; J and K jump between markers; a marker with a duration draws its span. | `motion/timeline/rows.rs` (ruler), `motion/keys.rs`, `motion/mod.rs` (playback range); core `Composition` fields; MCP `marker_*` and work area ops |
| MOA13-B Layer markers, shading outside the work area (p84YF) | **Missing** | Markers on a layer's bar, stored in layer time, so they move with the bar. The time outside the work area shaded over every row. | `motion/timeline/rows.rs`; `TimeLayer` |
| MOA13-C Marker popover (dRuz8) | **Missing** | A dark popover with Name, Time, Duration (in the timeline's units), Note, Colour, Delete marker and Done. Each field sends `marker_update` on blur. | new `motion/timeline/marker.rs` |
| MOA13-D Ruler and marker menus (QkfGy) | **Missing** | Ruler menu: Add marker *, Work area start here B, end here N, Clear work area. Marker menu: Edit marker…, Work area to this span, from here B, to here N. | `motion/timeline/rows.rs` |
| MOA13-E Render range in the queue (GCOZh) | **Missing** | A range menu on each queue row's Render settings value: Whole composition, Work area, Between markers › From / To. A row whose marker was deleted fails in red ("Marker “Loop end” was deleted: pick another range."). Needs the Render settings line (M-06) and `RenderItem.range`, which doesn't exist (`output.rs:117`). | `motion/render.rs`; `fc-core/src/motion/output.rs`; `render_queue_update` |

---

### Summary of the biggest gaps

1. **MOA9–MOA13 are not built.** Variant transitions, Motion timing and easing variables, orient along path, track mattes, parenting, markers, work area and render range have no core model, no MCP op and no UI. The Matte and Parent columns in the timeline are painted "None" text.
2. **No keyframe panel (M-03).** Selecting a key never shows Time, Value, Interpolation, an editable easing curve or "copy as CSS". MOA12's Length and Easing bindings depend on this panel too.
3. **The render queue is thin (M-06, M-09).** Items have no render settings line, range, quality or choosable output path, so the "Not chosen" state and MOA13's range menu have nothing to hang on. There is no column header, Pause, time left, footer or "View log".
4. **Design Draw mode (G-10) is missing entirely**, and the tool flyouts lack Scale, Section, Arrow, Pencil and Text on path (G-13).
5. **The colour picker and effects are below the kit (G-07, G-08).** The app uses egui's stock picker with no fill-type row, gradient bar, format select or page colours. Angular, diamond, video and pattern fills are missing, and so are the Noise, Texture, Glass, 3D and Perspective effects. Background blur is not drawn.
6. **Design has no pages (G-02, G-01)**, no page panel (background, Local styles, page export) and no component Libraries (G-06).
7. **Vector edit mode has no bar and no Done (G-09)**, and nothing dims around the path.
8. **The Motion chrome lacks the anchor point** (no core property), the Anchor and Pen tools, the motion-path toggle, the browser list view and search (M-08), and Send to Draft from the viewer and tabs (M-07).
9. **MOA8 is done**, except for small items: no fold on the composition rows, no "n compositions" caption and no inline rename error.

## Part D · Settings, Account, Collaboration: Pencil kit vs app

Scope: Pencil frames `50 · Settings` (`x4w1M`), `51 · Account` (`tNvZS`), `52 · Collaboration` (`CrUcg`) in
`kiroween thing.pen`, checked against the code (read-only audit, nothing built). Row texts come from the frames'
text nodes and ref overrides. Design doc: `docs/design/settings-account-collab.md`.

What the app has today, for reference:
- `crates/fc-app/src/prefs.rs`: `Prefs` holds `theme` (Light/Dark only), `shows_undo_redo`, `uses_24_hour_clock`,
  `disabled_shortcuts`, `new_board_shows_grid`, `new_board_start_zoom`, `recent_fonts`. Saved in
  `~/.config/frankencanvas/prefs.json`. `FRANKENCANVAS_REDUCED_MOTION` is env only. MCP `prefs_set` covers the same keys
  (`fc_core::remote::PrefsSet`).
- `crates/fc-app/src/prefs_window.rs`: a plain `egui::Window` "Preferences" with four checkboxes and a start-zoom radio
  (100/50/200 %), opened from the canvas background menu (`canvas/view_menu.rs:46`). There is also a separate
  "Keyboard shortcuts" window (`?`) that lists keys with an on/off checkbox; descriptions come from a hand-written
  `DESCRIPTIONS` table.
- `crates/fc-app/src/topbar.rs`: logo menu = Home, New project, Import, Undo, Redo, Dark/Light theme toggle, Hide
  interface, "Keyboard shortcuts — Soon" (disabled, `topbar.rs:278-282`, though `?` opens the window). Bell is
  disabled "Soon" (`topbar.rs:427`). Avatar stack lists `ws.people` with names on hover (`topbar.rs:451`). No account
  avatar, no Settings entry, no `Ctrl+,`.
- `crates/fc-app/src/topbar/share.rs`: local Share modal (you as Owner, "Agents over MCP" Can edit, `fc://` board link
  + Copy link, MCP config + Copy config; invite row, public link and embed disabled with "Soon").
- Comments: `fc-core/src/kinds/comment.rs` (`CommentThread`, add/edit/delete/resolve, signed by stamp, MCP
  `comment_*`), drawn as a card (`canvas/cards/comment.rs`), toolbar Comment tool. No anchored pins, no panel.
- History window `crates/fc-app/src/versions/` (Changes tab with per-transaction Undo incl. agent turns; Versions
  tab save/compare/restore/delete; MCP `history_*`, `version_*`).
- `reminders.rs` (in-app notices bottom-right + Linux desktop notification), `trash.rs` (Empty trash with a
  second-click confirm, retention), `crash.rs` (crash.log), `media/mod.rs` (`MAX_PLAYING = 6`, constant),
  `fc-core/src/people.rs` (people add/rename only), `fc-core/src/author.rs` (`Author::User` / `Agent{client}`),
  `remote.rs` (live socket; `note()` says why live mode is off).
- No accounts, no server, no presence, no notifications list: `docs/TODO.md` DR10 is all unchecked.

Legend: **Local** = can be built now in the local app. **Server** = needs accounts and/or a sync server (DR10).

---

### 50 · Settings (`x4w1M`)

#### Window and navigation

| Item | Status | What is missing | Local / Server | Where in code |
|:--|:--|:--|:--|:--|
| `WbZus`… Settings window (880 × 620 modal, header "Settings" + Close, left nav, scrolling content) and `Settings/NavItem` `r3LCuu` (default/hover/selected), `Settings/SectionHeader` `eTE9l` (title/group "App", "Connections", "Help", "Account") | Missing | Today it is a small `egui::Window` "Preferences" with checkboxes. No themed modal, no nav list, no section headers, no groups. | Local | new `settings/` module (or rewrite `prefs_window.rs`); kit parts in `widgets/` |
| `Settings/Row` `h3zHt` (label + one-line description + control, default/disabled, divider) | Missing | No row component; rows are bare `ui.checkbox`. | Local | `widgets/` (new `settings_row`) |
| `S-01` `rfJ8A` / `X37RD7` Settings over a dimmed board; `Ctrl+,` opens, Esc closes | Missing | No `Ctrl+,` binding (no `Key::Comma` outside Motion), no scrim, no Settings entry in the app menu. | Local | `prefs_window::BINDINGS`, `topbar.rs` logo menu |
| `S3qiOV` App menu › Preferences submenu (`GIOVn`: Snap to grid, Snap to other items, Keep the tool after use, Double-click adds a note, Show undo and redo buttons, Reduce motion, Theme ›, Nudge amount ›, Keyboard shortcuts… `?`, Settings… `Ctrl+,`) and Theme submenu `iyM71` (Light/Dark/System); app menu `Zn6xX` (New, Open recent, Undo, Redo, View, Preferences, Help, Settings…, Quit `Ctrl+Q`) | Partial | Logo menu has Home/New project/Import/Undo/Redo/theme toggle/Hide interface. Missing: Open recent, View ›, Preferences › with its toggles, Theme › with System, Nudge amount ›, Help ›, Settings…, Quit. "Keyboard shortcuts" is shown disabled "Soon" although the window exists. | Local | `topbar.rs` `logo_menu` |
| `jQdaP` dark-theme versions of six sections | Missing | Follows from the window being missing (tokens exist in `theme.rs`). | Local | same |

#### Sections

| Item | Status | What is missing | Local / Server | Where in code |
|:--|:--|:--|:--|:--|
| General `WbZus`/`trOE6`: Open on start (The last board), Restore zoom and position, Projects folder (path, Show in folder, Change…), Autosave status (On), Check for updates automatically, Version 0.1.1 + "You have the latest version" + Check now | Missing (behaviour partly exists) | No rows. Resume to the last board exists (`resume.rs`), per-board view state exists (`view_state.rs`), autosave exists (`autosave.rs`), but none is a setting. No "change projects folder", no update check at all. | Local (update check needs a release feed, e.g. GitHub Releases) | settings General; `prefs.rs` new keys `open_on_start`, `restores_view`; `main.rs` for folder |
| Appearance `GC1vh`/`NGVB5`: Theme cards `Settings/ThemeCard` `cgCss` (Light/Dark/System), Interface scale 90/100/110/125 %, Reduce motion (Follow the system / on / off), Show undo and redo buttons | Partial | Only "Show undo and redo buttons" exists as a pref. Theme is Light/Dark (no System; `ThemeMode` has two values) and is a menu toggle, not cards. No interface scale (no `set_zoom_factor`). Reduce motion is env-only (`FRANKENCANVAS_REDUCED_MOTION`), not a pref. | Local | `prefs.rs`, `theme.rs` (`ThemeMode::System`), `prefs_set` |
| Canvas `uKJ4t`/`ZgXXz`: New boards (Show the dot grid, Start zoom "Fit the content", Show the minimap), Editing (Snap to grid, Snap to other items, Double-click adds a note, Keep the tool after use), Nudge (1 px / 10 px) | Partial | Present as prefs: dot grid, start zoom (but only 100/50/200 %, no "Fit the content"). Snap to grid is a per-board setting (`view_menu.rs:132`), not a default. Minimap and double-click-adds-a-note are session view prefs (`canvas/view.rs` `ViewPrefs`), not saved (TODO DR18 line 169). Snap to other items: smart guides always on, no switch. Keep the tool after use: no such option. Nudge is fixed constants `NUDGE_STEP = 4`, `NUDGE_BIG_STEP = 40` (`canvas/selection_keys.rs:19-21`), design shows 1/10 px. | Local | `prefs.rs`, `canvas/view.rs`, `canvas/snap.rs`, `canvas/selection_keys.rs`, `tool.rs` |
| Media `dEbRK`/`sSp1r`: Videos playing at once (6), Play GIFs (Always), Video sound (Muted until clicked), Tools on this computer (ffmpeg Found + Locate…, pdftoppm + How to install), Images on import (Keep the original) | Missing | Budget is a constant `MAX_PLAYING = 6` (`media/mod.rs:40`). No GIF play setting, no sound setting, no ffmpeg/pdftoppm detection shown to the user (only in tests), no import-size option. | Local | `media/mod.rs`, `media/video.rs`, `media/pdf.rs`, `import.rs`, `prefs.rs` |
| Keyboard shortcuts `QLbyW`/`ltLpz`: Search shortcuts, preset "After Effects (default)", Restore defaults, groups (Tools, Edit, View) with action names and key caps | Partial | A separate window lists tool keys and bindings with an on/off checkbox (keys first, many rows without a name). Missing: in-window search, presets, Restore defaults, groups, action names for every binding (`Binding` has no description), key caps. Motion's AE keys (`motion/keys.rs`) are not listed by name. | Local | `shortcuts.rs` (add `name`/`group` to `Binding`), `prefs_window.rs`, `motion/keys.rs` |
| `Settings/ShortcutRow` `E5iD0L`: default, hover (reset), **recording** "Press the new keys…", **conflict** "Ctrl+C is already used by Copy.", off | Partial | Only "off" exists (checkbox). No rebinding at all: bindings are `&'static` consts, prefs store only `disabled_shortcuts`. Recording, conflict + Replace, per-row reset missing. Owner asked for customizable shortcuts (2026-11-30). | Local | `shortcuts.rs` (overrides map in prefs), `prefs.rs`, `prefs_set` |
| States `RrppN` recording, `dhe5L` conflict, `EWiIu` search, `g5PgPL` "No shortcut matches “xyz”" | Missing | As above. | Local | same |
| `jwk3g` + `Settings/Confirm` `cizWU` "Restore every shortcut?" | Missing | No restore, no confirm dialog component. | Local | `widgets/` confirm modal |
| Notifications `xK3Sb`/`U7Z0u`: Task reminders, Agent finished, Comments and mentions, Play a sound, Desktop notifications + Send a test, Email me about mentions (disabled "Sign in to get email."), Daily summary | Missing | Reminders fire always (`reminders.rs`, Linux desktop notification), no switch. No "agent finished" notice, no sound, no test, no email. | Local (switches, sound, test, agent finished); Server (email, daily summary) | `reminders.rs`, `prefs.rs` |
| Language and region `O1xF8`/`xtkZK`: Interface language (English, "More languages later."), Date format (30 Nov 2026), Time format 24/12 h, First day of the week (Monday), Time zone (Follows this computer) | Partial | Only 24/12 h exists. Week starts on Monday hard-coded (`calendar.rs:3`); date format fixed; time zone is the computer's (`clock.rs`) with no row. Language row would be a read-only "English". | Local | `prefs.rs`, `calendar.rs`, `clock.rs` |
| Agent and MCP `m8tAC`/`xN53G`: MCP server running + Stop, Let agents edit ("Off: agents can read and suggest, not change."), Ask before an agent deletes, Show the agent's cursor, Connected clients (Kiro, T3 Code, Claude Desktop), Connect another agent + Copy config | Partial | Only "Copy config" exists, in the Share modal (`topbar/share.rs` `mcp_section`). The live socket starts on its own (`remote.rs`); no start/stop, no read-only mode for agents, no confirm-before-delete, no agent cursor, no list of connected clients (author names exist: `Author::Agent{client}`). | Local | `remote.rs` (client list, gate on edit/delete), `prefs.rs`, settings section |
| `Settings/StatusPill` `J29sA` (Running/Not found/Error/Stopped), `Settings/AgentClient` `GubKn` (connected/idle/error "fc-mcp is older than the app; update it"), state `yIWuV` "No agent connected" | Missing | No status pill, no client rows. Stale-binary detection exists only in `scripts/scenarios/mcp_session.py` and a Motion test message ("newer Frankencanvas"). | Local | `widgets/`, `remote.rs` |
| Storage `Gy3sM`/`l0G6Jm`: `Settings/StorageMeter` `D4U0ZB` (disk use by kind, free space; full state), Cache and thumbnails + Clear cache, Empty the trash after (30 days), Trash 12 items · 84 MB + Empty trash, Project folder + Open folder | Partial | Trash retention and Empty trash exist in the Trash panel (`trash.rs`, two-click confirm, MCP `trash_empty`). Missing: disk meter by kind, free disk, clear cache, open project folder, all in Settings. | Local | `media/` cache, `trash.rs`, settings Storage |
| `yRoJz` Empty trash confirm (`Settings/Confirm` danger "Empty the trash? … can't be undone.") | Partial | Confirm is a second click on the same button, not a dialog. | Local | `trash.rs`, `widgets/` |
| `LCZli` toast "Cache cleared · 620 MB freed" + Open folder | Missing | No cache clearing. | Local | `toast.rs` exists |
| About `FvXt8`/`TARmF`: logo, name, Version 0.1.1 · AGPL-3.0, Updates + Check now, What's new (Open), Help and documentation (Open), Report a problem (crash log + prefilled issue), Licences (View) | Missing | No About page anywhere. Crash log exists (`crash.rs`) but no "Report…" action. No in-app licences view. | Local (update check needs a release feed) | settings About; `crash.rs` |

Present in 50: the preference store and `prefs_set` for undo/redo buttons, 24 h clock, new-board grid and start
zoom, turning shortcuts off; trash retention and Empty trash (in the Trash panel); 6-video playback budget (as a
constant).

---

### 51 · Account (`tNvZS`)

Everything here needs accounts and a server, except where noted. The app has no sign-in, no account, no token, no
plan. `docs/design/settings-account-collab.md` says the app works without an account.

| Item | Status | What is missing | Local / Server | Where in code |
|:--|:--|:--|:--|:--|
| `Account/AvatarButton` `u2vgoE` (default/hover/open/signed-out), avatar states stage `kmPid` | Missing | Top bar shows the people avatar stack, not an account button. A signed-out avatar button that opens a menu could exist now. | Local (signed-out button and menu); Server (signed in) | `topbar.rs` `right_group` |
| Account menu signed out `qyy5U`/`TQrGT`: "Not signed in", "Your work stays on this computer.", Sign in…, Create an account…, Settings… `Ctrl+,`, Theme ›, Help ›, What's new | Missing | No menu. Settings…, Theme ›, Help ›, What's new can be built now; Sign in/Create need the server. | Local (most rows) / Server | `topbar.rs` |
| Account menu signed in `LVaHe`/`c0hrwm`: name, email · plan, Account settings…, Settings…, Theme ›, Switch account › (`HCDye`: two accounts, Add another account…), Upgrade to Cloud…, Help, What's new, Sign out | Missing | All. | Server | new `account/` module |
| Sign in `DfESX`/`E1Y0P` (welcome, Google/GitHub/email, "or", New here? Create an account), `ofd8e` email + password focused, `Nqb5s` wrong password, `Ub8f3` signing in, `D3AYUW` code by email (Send again in 0:42), `kaXNg` two-factor wrong, `lJDy8` create account, `iC1cP` reset password | Missing | All screens. Note: the doc says every sign-in screen offers "Continue without an account". | Server | new `account/sign_in.rs`; auth in a new crate (e.g. `fc-cloud`) |
| `Auth/Field` `tyzdk` (default/focus/error/disabled), `Auth/ProviderButton` `i1qZW` (Google/GitHub/email × default/hover), `Auth/CodeInput` `xkCmi` (empty/typing/error) | Missing | Kit widgets don't exist. Field and code input could be built now as kit parts. | Local (widgets) / Server (use) | `widgets/fields.rs` |
| Settings › Profile `m6I2AN`/`iavpp`: Profile photo (Upload…, Remove), Name, Email (Verified, Change…), Cursor colour, Sign-in methods (Google linked, GitHub Not connected), Delete account… | Missing | No profile. Local partial: the local user's name can be renamed (`people_rename`, `PersonId::LOCAL`), and avatar colour comes from `widgets::person_avatar`; no photo, no chosen colour. | Local (name, photo, colour for the local person) / Server (email, linked accounts, delete) | settings Profile; `fc-core/src/people.rs` (`Person` has no photo/colour) |
| `Account/LinkedRow` `G9LkDg` (linked/unlinked) | Missing | — | Server | — |
| Settings › Security `cfIsQ`/`ibEmg`: Password (Change password…), Two-factor (On, Manage…), Recovery codes (8 of 10 left, View codes), Signed-in devices (Sign out of the others) with `Account/SessionRow` `orDsy`, Access tokens for agents and scripts (New token…) with `Account/TokenRow` `Y477A` (active/expired) | Missing | All. | Server | — |
| Dialogs: `fOZdC` Set up two-factor (QR, key, Copy key, 6-digit code), `sjBFx` Token created (shown once), `ayqxI` Change email, `rHIOQ` Delete account (type DELETE) | Missing | All. | Server | — |
| Settings › Plan and billing `SV0mW`/`FF2IP`, `zuibU` Cloud plan (`tfveW`): `Account/PlanCard` `yDd9w` (Local current / Cloud offer / Cloud current, $8 per editor a month placeholder), Payment method, Billing email, Invoices with `Account/InvoiceRow` `iYeNP` (paid/due) | Missing | All. A read-only "Local · Free · current" card could be shown now. | Server (billing); Local (static Local plan card) | — |
| `v3G8Ww` Settings signed out (`WhBO0`): Account group with one "Sign in" item, "You are not signed in", Create an account / Sign in | Missing | The whole Settings window is missing; this page can be built now with the buttons disabled or opening a "coming" notice. | Local (page) / Server (buttons) | settings nav |
| Dark versions `f4KYXO` | Missing | — | — | — |

Present in 51: nothing. Closest pieces: the local person ("Me") with rename, and avatar initials/colour.

---

### 52 · Collaboration (`CrUcg`)

| Item | Status | What is missing | Local / Server | Where in code |
|:--|:--|:--|:--|:--|
| Share signed out `fLaWx`/`TwbP1` ("Share “Visual mood board”", "Sign in to invite people" banner + Sign in, "Who can edit" with On this computer, Link, Connect an agent + Copy config) | Partial | Today's modal matches the content (you as Owner, agents Can edit, `fc://` link + Copy link, MCP config + Copy config). Differences: no sign-in banner ("Your boards stay on this computer until you share them."); today shows a disabled invite row and "Public read-only link" / "Embed code" rows with "Soon", which the design drops; section is "People with access", design says "Who can edit"; title uses the project name, design uses the board name. | Local | `topbar/share.rs` |
| `Collab/LinkAccess/local` `zC7R0` ("Board link", `fc://board/b42/visual-mood-board · works on this computer and for agents`) | Present (look differs) | Today it is a row + read-only field + Copy link, not the LinkAccess component. | Local | `topbar/share.rs` `link_section` |
| Share signed in `C9k7H`/`UdbzK` (invite field "Add emails or names, separated by commas" + role "Can edit" + Invite, Who has access, Link, Connect an agent, Copy link) | Missing | Invite field is disabled "Soon". | Server | `topbar/share.rs` |
| `HWFu3` typing invites: `Collab/InviteChip` `A5kAQ` (valid/invalid "“ana@cliente” is not an email address."/person), Suggestions `bRT5t` ("People in this project") | Missing | No chips, no validation, no suggestions. Chip widget and email validation could be built now. | Server (sending); Local (widget) | `widgets/`, `topbar/share.rs` |
| `Collab/PersonRow` `AgS37` (you, editor, viewer, pending "Invite sent 2 hours ago · Resend", agent "Kiro (agent) · Over MCP on this computer", owner) | Partial | You and a single generic "Agents over MCP" row exist. Missing: one row per connected agent by client name, editor/viewer/pending/owner rows. | Local (per-agent rows from `Author::Agent{client}` / live connections); Server (others) | `topbar/share.rs`, `remote.rs` |
| Role menu `K16jf`/`j5RYcW` (Can edit, Can view, Can comment, Make owner, Remove access) | Missing | No roles in the model (TODO DR10.1). | Server (a local "agents read-only" switch is the only local part) | `fc-core` new roles; `topbar/share.rs` |
| Link access menu `ZW0na`/`nhzxF` (Only people invited / Anyone with the link, Link expires…, Require a password…) and `Collab/LinkAccess` restricted/view/edit | Missing | — | Server | — |
| `ACkiZ` toast "Invited ana@cliente.co and Lucas Toro" + Undo | Missing | — | Server | `toast.rs` |
| Presence avatars `Collab/PresenceAvatar` `esYKx` (active/idle/following/agent/+3) | Partial | Top bar has an `AvatarStack` of the workspace people list with a "+N" overflow and names on hover (`topbar.rs:451`, `widgets.rs:498`). It is not presence (no online/idle state), agents are not in it. | Local (agent avatar while an MCP client is live); Server (people) | `topbar.rs` `people`, `remote.rs` |
| `H0nyWI` hover card (`rncOS`: name, "Can edit · on this board now", Follow) | Missing | Hover shows names only. | Server (people); Local (agent card) | `topbar.rs` |
| `xrZ48` follow mode (pink frame, "Following María", Stop · Esc), `z53iu` spotlight ("María is presenting. Follow her?", Not now / Follow) | Missing | View state; needs other people's cameras. Following an agent's view would need the agent to have a view. | Server | `canvas/`, `topbar.rs` |
| `cc8X8` cursors and cursor chat (`/`): people cursors with names and chat bubbles, Kiro cursor "Arranging 14 cards…", "My chat" | Missing | No cursors drawn for anyone. An agent cursor (at the item it last touched, with its current tool/step) could be drawn now from live requests (TODO DR10.6.3). | Local (agent cursor); Server (people, chat) | `canvas/` overlay, `remote.rs` |
| Comments panel `TmqSg`/`h8qNrv` (Comments, All/Unread/Mine/Resolved, list of `Collab/CommentItem` `krNtG` unread/read/resolved/selected, "1 reply · Note “Cover ideas”", pins on the board, Thread `XGjjZ`) | Partial | Threads exist only as standalone comment cards (`kinds/comment.rs`: reply, edit, delete, resolve; MCP `comment_add/edit/delete/resolve`). Missing: pins anchored to items or points (DR10.5.1), the panel with filters, unread state, "reply count · anchor" line, `C` shortcut. | Local (all of it works on a local board; unread is per local user) | `fc-core/src/kinds/comment.rs` (anchor field, read state), `canvas/cards/comment.rs`, new `comments/` panel, MCP `comment.rs` |
| `NGqKb` writing a comment with @ (`rC5GT`: People with role, Agents "Kiro · Agent") | Partial | `@` mentions exist in rich text (`richtext/popup.rs`, people list only). Missing: agents in the list, roles beside names, comment composer at a pin. | Local | `richtext/popup.rs`, `fc-core/src/richtext/complete.rs` |
| Notifications panel `SJQjp`/`YXMmV` (bell; All/Mentions/Requests; `Collab/NotificationRow` `VsAu3` unread/read/request: access request, mention, "Kiro finished “Arrange the recipes” · 14 cards moved · Review", resolved comment, task due) | Missing | Bell is disabled "Soon" (`topbar.rs:427`); reminders show as transient notices only (`reminders.rs`). | Local (task due, agent finished, local mentions, resolved: a stored list behind the bell); Server (requests, others' mentions) | `reminders.rs` (keep a list), `topbar.rs` bell, new `notifications.rs` |
| Activity panel `v41ny`/`r5koK2` (Activity, Save a version…, Today/Yesterday, `Collab/ActivityRow` `dwVLV` person/agent "Asked by Sebastian · Undo"/version) + Version menu `sRGP7` (Show this version, Restore this version…, Duplicate as a new board, Rename, Copy link) | Partial | History window has Changes (per-transaction Undo, author, time) and Versions (save named, compare, restore project or item, delete). Missing: a side panel instead of a floating window, day grouping, plain-language rows ("arranged 14 cards in a grid" vs command names), "Asked by", Duplicate as a new board, Rename version, Copy link. | Local | `versions/` (`changes.rs`, `versions_tab.rs`), `fc-core/src/versions.rs` (rename, duplicate), MCP `versions.rs` |
| `j0nXg` No access card (`r7Hf8`: "You don't have access to this board", Add a note, Request access, Switch account) | Missing | — | Server | — |
| `PWs40` View only (toolbar hidden, banner "You can view this board" + Request to edit) | Missing | No read-only mode. A local read-only/locked view could reuse present-lock (`present::is_locked`) and `banner.rs`. | Server (roles); Local (banner pattern exists) | `banner.rs`, `toolbar.rs` |
| `wu3vk` Offline banner ("Offline · your changes are kept and sync when you reconnect", Retry) | Missing | No sync, so no offline state. | Server | `banner.rs` |
| Settings › Team `c6lfz`/`RYHRB` (Team name, Invite by email, Members · 4, Export list, member rows with Owner/Admin/Member/Guest, pending "Invited 2 hours ago · Resend · Revoke", Leave team) | Missing | People list has no roles, no removal (`people.rs` ponytail). | Server | settings Team; `fc-core/src/people.rs` |
| Dark versions `oLynu` | Missing | — | — | — |

Present in 52: the local Share modal (you, agents over MCP, board link, MCP config, copy toasts), comment threads as
cards with resolve, `@` people mentions, History window with per-agent-turn Undo and named versions.

---

### Visible strings that still say "Frankencanvas" (rename to Modde Design / Modde)

| Node id | Frame › screen | Text |
|:--|:--|:--|
| `BUBs5` | 50 › Settings · About (`FvXt8`) | `Frankencanvas` (app name under the logo) |
| `q78cC` | 50 › Settings · About | `Frankencanvas is AGPL-3.0. Phosphor icons are MIT.` |
| `CaGhQ` | 50 › Settings · About, logo | `F` (logo initial; becomes `M`) |
| `R9xqM` | 50 › Settings · General (`WbZus`) | `C:\Users\Sebastian\Documents\Frankencanvas` (projects folder) |
| `xE68i` | 50 › Dark › Settings · General (`ivAW3`) | same path |
| `AlTp2` | 50 › Settings · Storage (`Gy3sM`) | same path (project folder) |
| `LJpL5` | 50 › Dark 2 › Settings · Storage (`KULZs`) | same path |
| `zaXte` | 50 › S-01 light (`rfJ8A`) | same path |
| `S4Znw` | 50 › S-01 dark (`X37RD7`) | same path |
| `aCtx5` | 50 › Settings · Agent and MCP (`m8tAC`) | MCP config: `"frankencanvas"` server key and `…/Documents/Frankencanvas` |
| `p7WWsA` | 50 › Dark 2 › Settings · Agent and MCP (`p0w6Xw`) | same config |
| `a4XoE` | 50 › State "Agent stopped" (`rlRDZ`) | `Start the server, then add Frankencanvas to your agent.` |
| `k07ajA` | 51 › `Account/SessionRow/this` (`nvC8C`) | `Windows · Frankencanvas 0.1.1` |
| `yUskd` | 51 › `Account/SessionRow/other` (`LARBq`) | `macOS · Frankencanvas 0.1.0` |
| `hhNSH`, `VykXs` | 51 › Settings · Security (`cfIsQ`), session rows | `Windows · Frankencanvas 0.1.1`, `macOS · Frankencanvas 0.1.0` (text and layer name) |
| `IMvwF`, `Q4IuMJ` | 51 › Dark › Settings · Security (`vc8Wx`) | same two strings (text and layer name) |
| `Duc7g` | 51 › Sign in › Welcome (`DfESX`) | `Sign in to Frankencanvas` |
| `zpSQX` | 51 › Dark 2 › Welcome (`MBpB8`) | `Sign in to Frankencanvas` |
| `nuuGR`, `KcI2C`, `dDj0N`, `jRc7w`, `g1KdLG`, `Ml39G` | 51 › sign-in cards, logo | `F` (logo initial) |
| `B6leFu` | 52 › Share signed out (`fLaWx`) | MCP config with `"frankencanvas"` and `…/Documents/Frankencanvas` |

Code-name strings that follow the rename only if the binaries and scheme are renamed: `fc-mcp` (`zmqV9` "fc-mcp is
older than the app; update it", and inside every MCP config), `fc://board/…` (`zMvAG`), token prefix `fc_pat_…`
(`f5apTk`).

Same name in the app's visible strings (outside these frames, for the lead): `topbar/share.rs:199` "Opens this board
in Frankencanvas…", `main.rs:64,71` window title, `dashboard/bar.rs:17` `APP_NAME`, `reminders.rs:434` notification
app name, `crash.rs:45,81` "Frankencanvas crashed", `board_export.rs:440,453` "Frankencanvas project" file filter,
`clipboard/os.rs:26` "Frankencanvas items", and the MCP config key `"frankencanvas"` in `topbar/share.rs` `mcp_config`.

---

### Summary of the biggest gaps

1. There is no Settings window. Today's "Preferences" is a small egui window with four checkboxes, reachable only
   from the canvas background menu; no `Ctrl+,`, no nav, no rows, no About. The whole of frame 50 can be built
   locally now.
2. Shortcuts can only be turned off. Rebinding, recording, conflicts, search, presets and Restore defaults are
   missing, and many bindings have no name. The owner asked for customizable After Effects shortcuts (2026-11-30).
   The app menu still shows "Keyboard shortcuts — Soon" although the `?` window exists.
3. Several settings exist only as constants or session state and need a saved pref and a `prefs_set` key: System
   theme, reduce motion (env only), interface scale, minimap, double-click note, snap defaults, nudge (4/40 vs the
   design's 1/10), video budget (6), GIF play and sound.
4. Agent and MCP has no UI beyond Copy config: no server status or stop, no list of connected clients, no read-only
   agent mode, no confirm before an agent deletes, no agent cursor. All of this is local.
5. Comments are cards, not pins, and there is no comments panel with filters or unread state. The bell is disabled
   and there is no notifications list. Both can work on a local board (task due, agent finished, local mentions).
6. Activity exists as the History window, but as a floating window with command names. Day grouping, plain-language
   rows and version rename, duplicate and copy-link are missing.
7. Account (frame 51) is missing entirely, and so are invites, roles, link access, presence, follow, spotlight,
   cursor chat, no-access, view-only, offline and Team in frame 52. All of these need accounts and a server
   (DR10 is unchecked). The parts that work locally are a signed-out account menu and Settings page, a static Local
   plan card, the local person's name, photo and colour, and per-agent rows in Share.
8. Rename: 20 text nodes in these frames still say Frankencanvas (paths, MCP config, About, sign-in title, session
   rows), plus 7 "F" logo initials. The app has the same name in about 10 visible strings.
