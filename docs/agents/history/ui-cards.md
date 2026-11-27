# ui-cards: everything drawn on the canvas

Branch `ui/cards` (from `92f0ab4`). Commits: `1fc338d` (theme-aware palette and the restyle), then two follow-ups
(hover, shadows, lasso, tickets, editor ink; colour tests, chip contrast, kanban wells, video length) and this
report. Sources: `04 · Componentes Draft` (`componentes/kLotG.png`), D-02 (`re0wU.png`), E-02 (`G2q1lk.png`),
E-03 (`u7Qcl.png`), `01-fundamentos-oscuro.png`.

## How dark mode works on the canvas (`canvas/paint.rs`)

- Colours people chose are stored as their light value (that doesn't change). `paint::surface(fill)` paints a
  palette colour's dark variant in dark mode (a white note becomes `bg/panel` #2C2C2C, butter becomes its dark
  butter); custom colours and transparency stay as stored.
- `paint::ink(text, background)`: the default inks new items get (`24,20,32`, `24,24,27`) become the theme's
  `text/primary` for that background; any other text colour is moved to 4.5:1 (`palette::readable`).
  `paint::ink_secondary` gives meta text on coloured cards.
- `CardView::fill/stroke/text_color` and `rich_card::look` go through these, so every card that uses them follows
  the theme. Rich text gets `theme: content_theme()` (highlights, text colours, callouts resolve per theme), and
  its bullets, numbers, checkboxes, quote bars and muted lines take the look's colours, so a teal note's bullets
  are white and a dark note's checkbox is visible (`richtext/look.rs` `muted`, `richtext/layout.rs`).
- Chrome on cards reads tokens: `card_surface()` (`bg/panel`), `skeleton()` (flat `bg/pressed` on the surface),
  `scrim()`/`on_scrim()` (badges and play discs over pictures, same in both themes), `knob_fill()` (white handles),
  state chips `success_fill/text`, `overdue_fill/text`, `chip_fill`.
- `card()` = two-layer shadow scaled from the theme's `shadow/sm` (stronger in dark) + fill + 1 px
  `border/subtle` hairline. Card and wall radius are `radius/lg` (8, was 10 and 14).
- `fc-core/src/color/palette.rs`: the dark fills of white, paper and mist are now the pen's dark greys
  (`#2C2C2C` bg/panel, `#333333` card/pastel-1, `#383838` bg/elevated) instead of zinc (`#27272A`...), and
  `DARK_BACKGROUND`/`DARK_TEXT` are the pen's dark `bg/canvas` / `text/primary`. Why: a white note in dark mode must
  be the same card colour as every other card, and readable text is worked out against the board the app paints.
  Light values (what is stored) are untouched.

## Per card (D-02, `04 · Componentes Draft`)

- **Note**: theme surface, hairline, pen shadow; text, bullets and checkboxes in the note's ink; hover hairline
  (`border/strong`); selected 2 pt `selection/box` with corner handles. Transparent notes hover dashed.
- **Heading** (Text): ink follows the theme; hover dashed outline like the pen.
- **Page (Document)**: header = icon on a 32 pt `accent/subtle` tile (accent icon or initials), title 14
  semibold, word count 12 under it; preview text (13) below the header; no bottom meta row.
- **Link**: order is site row (globe/favicon + domain) → title 14 semibold → description 13 secondary.
  Loading with nothing known: three skeleton bars (E-02). Empty preview: warning icon + "Couldn't load the preview"
  + the URL in `accent/text` (E-03). Play disc on web videos uses the scrim.
- **Image / GIF / video (media)**: caption 12 medium primary; GIF, playing and new duration tags ("2:45",
  bottom-right, only while the player knows the length) on the scrim with `radius/sm`. Failed (E-03): the picture
  area keeps its place with a danger hairline, `warning-circle` in danger and "Can't load this image" in primary.
- **Image stack**: sheets on the card surface, count tag on the scrim, `radius/sm`.
- **File**: 12 pad, 32 pt type tile on `bg/input` (PDF: danger tint with a red icon), name 13 semibold, meta 12;
  page badge on the scrim.
- **Audio**: cover tile, title, time; the play/pause button is a 24 pt accent disc at the start of the progress
  row (was a dark disc over the cover).
- **Map**: pin is white on a red disc; the OSM credit keeps light colours on the map in both themes; no picture =
  map icon + "Map picture unavailable" (E-03).
- **Font**: surface follows the theme (layout unchanged, see "not done").
- **Swatch**: classic and spec on the card surface; chip is now a rounded card with a 24 pt square, the name and the
  value under it (two lines), as the pen.
- **To-do and task rows**: title 18 semibold (`type/canvas-h2`), 12 pad; checkbox edge `icon/secondary`, tick on
  accent. Date chip: calendar icon, `radius/sm`; done = `highlight/green` + green text, overdue = `highlight/pink`
  + red text (both moved to ≥ 4.5:1, tested), neutral = `bg/hover`. Assignee chip: initial on the person's colour +
  name on a neutral pill (initial only when it doesn't fit).
- **Table**: cells, chips and the header take the card surface instead of white; palette colours per theme; tick
  on accent.
- **Kanban and ticket**: columns are a `bg/canvas` well inside the card; default tickets are `bg/elevated` (white in
  light, a step up in dark) with a hairline; colours per theme.
- **Board card**: no card behind (pen `Card/Board`). An empty board is its icon on a 72 pt square of its colour
  (neutral = card surface + hairline), centred; a board with content keeps the DR2.2.8 thumbnail (spec
  requirement 1.7) on a `radius/xl` tile with the icon as a chip in its corner. Name 14 semibold and summary 12,
  centred under the tile. Hover is dashed. Shortcut badge on the surface.
- **Comment**: hairline under the header, reply row is a `bg/input` field, Resolved chip in the green chip tones.
- **Wall = Column**: no accent bar; title 14 semibold at 12, count 12 secondary at the right; body `bg/wall`,
  edge `border/default`, a user colour keeps its dark variant with readable title. Empty wall: dashed "Drag cards
  here" slot; dragging cards over it fills the slot with the accent tint and "Drop here" (`overlays.rs`).
- **Connectors**: default line `icon/secondary` (#757575 / #A6A6A6), arrowheads are open chevrons at the line's
  width, label on a `bg/panel` pill with `border/default` and secondary text; palette line colours per theme;
  handles white with accent edges.
- **Selection overlay**: one item 2 pt `selection/box`, 8 pt white corner squares, rotate knob and connect port in
  the same blue; several items: 1 pt outline each, the box with a 6 % blue fill and an "N items" tag above it
  (accent fill, because white on `#0D99FF` is under 4.5:1). Marquee and lasso in `selection/box`.
- **Hover** (new, `overlays::paint_hover`): one hit test per frame, only with the Select tool, idle, and the pointer
  on the canvas layer; solid hairline, dashed for surfaceless items.
- **Dot grid**: the pen's `bg/canvas-dot` on the default board; coloured boards keep the mixed dot. Board colours
  per theme.
- **Inline editor**: text colour goes through `ink` (it was the raw stored colour, black on dark cards).

## Verified

- `cargo build --workspace`; `cargo clippy --workspace --all-targets`: no warnings in my files (the one left is
  `image_viewer/mod.rs:458`, not mine); `cargo test --workspace --no-fail-fast`: all green except
  `migrate::tests::the_version_1_sample_project_loads_with_every_item_and_link` (known, fails on main).
- New tests (`canvas/paint.rs`): a white note paints as `bg/panel` in dark and custom/transparent colours stay;
  the default ink becomes the theme text for the card; a chosen text colour is kept or made readable; state chip
  text reads at 4.5:1 on its chip in both themes. Fixed tests: todo `text_width` derives from the constants; swatch
  missing colour reads the skeleton grey.
- Performance: `canvas::bench` (dev build, 1 380 items) before / after: all on screen 3.35 / 3.38 ms avg, zoomed
  in 0.105 / 0.105 ms. No new per-card allocation in the paint loop; the new strings are the multi-selection tag
  (one per frame) and the video length (only for videos whose player is open). Culling and LOD unchanged.
- Ran the app on `/tmp/fc-cards`, seeded offline with fc-mcp with every card kind (notes default/pastel/solid/empty,
  heading, two images + caption, video, stack, file, audio, page, link, map, three swatch styles, font, to-do with
  done/overdue/indented tasks and assignees, table, kanban, two walls, board + folder, comment, drawing, links with
  label, dashed curve and a free line), then drove it over live MCP (`view_set` theme/camera, `selection_set`) and
  screenshotted only the app window (geometry from `hyprctl clients -j` by pid, workspace checked against the
  active one, `grim -g`): `/tmp/cards-agent/final-{notes,media,row3,row4,walls}-{light,dark}.png`. Single and
  multiple selection checked in both themes.

## Not verified / not done

- Hover outlines and the wall/board drop targets in the running app (no pointer automation here); the code paths
  build and the hover check is cheap.
- Video length tag (needs a playing video); the E-03 failed image (no broken asset in the seed).
- Eight handles: the pen shows corner and edge handles; edge handles would need resize on one axis in `drag.rs`
  (not mine), so only the four working corners are drawn.
- Font card keeps its per-weight rows (its tests make "one row per weight" a rule); the pen's "Aa" + sample + name
  footer is a layout change to decide with the owner.
- Comment pin, note footer badges (labels, reactions; `organise/badges.rs`), Wall (free container, collapsed) and
  ZoneFrame: no model or not my files.
- Table layout (header row style, column letters) kept; only colours changed.
- Window was the tiled 949×1028 (resizing a window needs the Lua `hyprctl dispatch` syntax; I didn't touch the
  desktop layout).

## Ponytails

- `paint.rs`: `HIGHLIGHT_GREEN/PINK`, `TEXT_GREEN/RED` are pen variables theme.rs doesn't have; move them there.
- `paint.rs`: `SKELETON`, `SKELETON_HI`, `START_BG` stay as light constants for `items.rs` and
  `template_preview.rs`; `CardPaint::skeleton` is unused by cards (`#[expect(dead_code)]`).
- `todo/chips.rs`: `OVERDUE_BG/TEXT` stay light-only for `my_tasks.rs` and `calendar.rs`.
- `wall.rs`, `file.rs`: dashed slots have square corners (egui has no dashed rounded rect).
- `handles.rs`: one `format!` per frame for the "N items" tag while 2+ items are selected.
- `audio.rs`: progress bar where the pen draws a waveform (no waveform data). `file.rs`: no download icon until it
  acts on click.
- `palette.rs`: the other dark fills and the soft tones are still my call until a dark-theme design pass.

## Requests for the lead

1. `theme.rs`: `LIGHT.bg_wall` → `#F5F5F5` (the pen's Column body is `bg/canvas`); consider adding the pen's
   `highlight/*` and `text-color/*` variables so `paint.rs` can drop its four pairs.
2. `canvas/items.rs` line 56: `skeleton: lerp_color(SKELETON, SKELETON_HI, phase)` and
   `canvas/template_preview.rs` line 48 can go with the `CardPaint::skeleton` field (cards paint the flat
   `paint::skeleton()`); `items.rs`'s story "Start" pill should use `paint::success_fill()` /
   `paint::success_text()` instead of `START_BG` / `theme::success()`.
3. `canvas/drag.rs` `paint_board_drop`: add the pen's drop-target fill before the outline,
   `painter.rect_filled(geo.full(), outline, theme::accent_subtle());`.
4. `my_tasks.rs`, `calendar.rs`: use `paint::overdue_fill()` / `paint::overdue_text()` (they follow dark mode),
   then delete `OVERDUE_BG/OVERDUE_TEXT` in `todo/chips.rs`.
5. Edge handles (pen `SelectionOverlay`): one-axis resize in `drag.rs` + four more positions in
   `handles::Handles`; I can paint them once the drag exists.
6. `color_picker.rs` (kit): swatches can now show their dark variant in dark mode (`paint::surface`), matching
   the cards.
