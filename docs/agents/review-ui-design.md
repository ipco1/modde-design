# Design-fidelity review: `ui/integrate` against `kiroween thing.pen`

Reviewer: design-fidelity reviewer, 2026-11-26. Build: `ui/integrate` at `7ddc3eb`
(`/home/longrun/.t3/worktrees/kiroween1/ui-integrate`), `cargo build -p fc-app -p fc-mcp`, debug.

**Verdict: close to the kit, not ready to sign off. No blockers; 7 major findings (one overflowing panel, label
pills that hang off cards, two contrast failures, a hint line drawn over content, E-05 panels still docked, two
tooltip styles) and a list of minor gaps.**

## How this was checked

- Project `/tmp/fc-review`, seeded with fc-mcp offline: project "Recipe app" → board "Moodboard" (heading, notes,
  a butter note with a label, 4 images, 3 videos, 1 GIF, an image stack, a to-do with due dates and assignees, 3
  swatches, a wall with 2 cards, a Wikipedia link, a failing link, 2 connectors, one with a label, 2 sub-boards),
  a 4-level path (`Recipe app / Moodboard / References / Warm palette for the cover and the brand labels`), 2
  tray items, 2 people, 1 label. Two empty projects.
- The app ran at 1440×900 (and 1024×768 for E-05) in light and dark. Theme, selection, boards, zoom, panels and
  the search box were driven through live MCP (`view_set`, `selection_set`, `board_open`, `search_open`). Only the
  app window was captured (`hyprctl clients -j` by pid, workspace and focus checked). Screenshots are in
  `/tmp/review-design/` (`02-d02-light.png`, `03-d02-dark.png`, `07-d03-light.png`, `08-d03-dark.png`,
  `16-d04c-light.png`, `21-d04-again.png`, `17-d07-light.png`, `18-crop.png`, `19-panels-hidden.png`,
  `20-compact-light.png`, `search-cmp.png`, `23-failed.png` (Home, dark), `24-later.png`).
- Pixel measurements with ImageMagick on the screenshots and the pen PNGs at 1:1. Contrast computed with the WCAG
  formula on sampled pixels.
- Code read for every finding (files and functions are named below).

## Major

### M1 · D-04 multi-selection panel overflows and loses its padding

- **Pen (D-04 `JeAiI`):** the right panel is 240 px; "Align and distribute" wraps its 8 buttons into two rows
  (6 + 2) inside the 16 px padding; "Agrupar en un wall" and "Intercambiar posición" are full-width buttons inside
  the padding.
- **App:** with 4 items selected the panel shrinks to **227 px** (left edge at x = 1213 instead of 1200 at
  1440 wide; at 1693 instead of 1680 at 1920 wide). The content keeps its old x, so the text starts **4 px** from
  the panel edge, the 8 align buttons sit on one row and run to x = 1433, and "Wrap in a wall" ends 3 px from the
  window edge (`16-d04c-light.png`, crop `d04-rp2.png`; `21-d04-again.png`). With one item selected the same
  panel is 240 px (`22-single.png`), so the multi-selection content is what breaks it.
- **Where:** `inspector/selection.rs` `panel` (the align row is 8 × 24 px + 7 × `ICON_GAP`, wider than the 208 px
  content width; `horizontal_wrapped` does not wrap it) and `inspector.rs` `wide_button`; the shell's
  `Panel::right("inspector").exact_size(PANEL_RIGHT_WIDTH)` in `app.rs` `draft_shell`.
- **Fix:** cap the content at `PANEL_RIGHT_WIDTH - 2 × padding` (`ui.set_max_width`) and lay the align/distribute
  buttons out as the pen does (6 + 2, or two groups); make `wide_button` take `ui.available_width()` without
  adding margins. Add a layout test that the inspector content never exceeds 208 px for each selection shape.

### M2 · Label pills hang off the bottom of notes and don't scale with the card

- **Pen (`kLotG` Card/Note "footer", D-03 panel):** labels are small rectangular chips (`radius/sm`, tinted fill,
  coloured text: "Ideas", "Referencia") **inside** the note's footer row, 12 px from the edges, with reactions at
  the right of the same row.
- **App:** a fully round, saturated green pill ("Approved") centred on the card's bottom edge, half outside the
  card (`06-left-light.png`, `07-d03-light.png`). It is sized in screen points, so at 62 % zoom it is as tall as
  two lines of the note's text and covers the selection outline (`21-d04-again.png`). This is the "badly fitted"
  case the owner asked to fix.
- **Where:** `organise/badges.rs` `label_pills` (`pill = … card.bottom() - PILL_HEIGHT * 0.5`, radius
  `PILL_HEIGHT * 0.5`, fixed `PILL_HEIGHT` 20 screen points) and `reaction_chips`. The cards report lists the
  note footer badges as "not my files"; no agent restyled them.
- **Fix:** draw labels and reactions as the kit's footer row inside the card (world units through `Geo`, so they
  scale and cull with the card), reserve the row in the note's measured height so the text never runs under it,
  use `Label` chip colours from the pen (tint fill + readable text) and `radius/sm`.

### M3 · "Soon" badges are under 4.5:1

- **Pen:** the "Pronto" badge is grey text on a grey pill (the pen itself is low contrast here).
- **App:** `text_secondary` on `bg_pressed`: light #6B6B6B on #DCDCDC in the mode switcher = **3.89:1**, on
  #E5E5E5 in the right panel ("Lock editing · Soon") = **4.23:1**; dark #B3B3B3 on #545454 = **3.61:1**. Sampled
  from `01-start-light.png`, `02-d02-light.png`, `03-d02-dark.png`. The badge is the only place that tells the
  user why Design, Motion, Lock editing, Shared with me, Settings and Help do nothing, so it is readable text.
- **Where:** `widgets.rs` `paint_badge` (`BadgeKind::Soon => (palette.bg_pressed, palette.text_secondary)`). The
  contrast test in `theme.rs` (`tests`, `contrast`) only checks opaque surfaces, not the translucent
  `bg_pressed` / `bg_hover` / `accent_subtle` overlays.
- **Fix:** keep the fill and use `text_primary` (light #1E1E1E on #DCDCDC ≈ 12:1), or a lighter fill (`bg_hover`)
  with a darker grey (#545454 on #DCDCDC = 5.52:1; dark #D1D1D1 on #545454 = 4.96:1). Extend the contrast test to
  text on overlays composited over each surface.

### M4 · White text on the danger fill is under 4.5:1

- **Pen:** `Button/danger` "Borrar" and "Mover a la papelera" are white on `danger` #F24822 (the pen's own colour).
- **App:** same colours: white on #F24822 = **3.67:1**; dark mode white on #FF6A4D = **2.83:1**. Used by every
  Danger button (Move to trash, Delete, Empty trash) at 12–13 px, regular weight.
- **Where:** `widgets.rs` `button_look` (`ButtonKind::Danger … palette.text_on_accent`), `theme.rs` `danger`.
- **Fix:** a darker danger fill for buttons (for example #C9381A gives 5.17:1 with white) or a `danger_fill` token
  separate from the `danger` text/icon colour; ask the owner since it changes a pen variable. Add white on the
  danger fill to the contrast test.

### M5 · The tool hint line is drawn over canvas content without a surface

- **Pen (D-01, D-02, D-05):** no text at the bottom-left; the only hint is the dark "Click to place · Esc to
  cancel" pill while placing.
- **App:** "Select · Click to select, Shift or Ctrl adds. Drag to move, Alt+dra…" is painted on the Foreground
  layer in `text_secondary` with no background, so it sits on top of videos and images (`19-panels-hidden.png`,
  `24-later.png`: grey text over a colour-bar video) and is cut with "…" at most widths
  (`01-start-light.png`: "…Shift or Ctrl adds. Dr…"). On content its contrast is uncontrolled; on the plain
  canvas it is truncated mid-word.
- **Where:** `toolbar.rs` `hint_line`.
- **Fix:** drop the permanent hint (the kit tooltips already carry each tool's hint), or show it only while
  something is armed or importing, on the kit's dark pill (`bg_tooltip`), never truncated.

### M6 · E-05 compact window: panels stay docked

- **Pen (E-05 `oEHPg`, 1024 × 720):** the panels are hidden and open as floating sheets over the canvas (shadow,
  `radius/xl`); the path shows "… / Moodboard"; one avatar; the zoom control is the compact "75 % | map".
- **App at 1024 × 768 (`20-compact-light.png`):** the top bar does go compact (icon-only modes, "M +2", "⋮"),
  but both panels stay docked at 240 px, leaving a 544 px canvas; the zoom pill and minimap stack above the
  toolbar. `theme::is_compact(ctx)` exists but nothing calls it outside its test; `topbar.rs` uses its own
  `COMPACT_BAR_WIDTH` 1100 (ponytail).
- **Where:** `app.rs` `draft_shell` (lead), `theme.rs` `is_compact`, `topbar.rs` `COMPACT_BAR_WIDTH`.
- **Fix:** under `is_compact`, start with the panels closed and show them as overlay sheets (an `egui::Area` with
  `widgets::popover_frame`/`docked_frame` + `shadow_md`) instead of docked `Panel`s; use one threshold
  (`is_compact`) for the bar, the panels and the toolbar.

### M7 · Two tooltip styles side by side

- **Pen (`V2wCs5` Tooltip, E-01):** one tooltip: dark `bg/tooltip` in both themes, optional shortcut key.
- **App:** the kit tooltip (`widgets::TooltipExt`) is used by the toolbar, segments and `widgets::icon_button`,
  but **68** `on_hover_text` calls still show egui's white bordered tooltip: in the top bar itself the logo
  ("Menu"), the right-panel toggle and the zoom button (`topbar.rs` lines 267, 385, 392) differ from the
  left-panel toggle next to them; tree rows ("Tasks · 0 cards", `projects/row.rs`, seen white in
  `17-d07-light.png`); `canvas/media_controls.rs` (11), `topbar/share.rs` (6), `boards/settings.rs` (5),
  `inspector/*` (11), `canvas/format_bar.rs` (4), `canvas/draw_mode.rs` (4, a known request in
  `ui-kit-polish.md`).
- **Fix:** replace `on_hover_text` with `.tooltip(..)` / `.tooltip_with_shortcut(..)` everywhere in chrome, or
  style egui's tooltip frame as the kit (dark fill, `text_on_tooltip`) in `theme.rs` so the leftovers match.

## Minor

- **Type renders larger than the pen at the same size (all screens).** At 13 px the app's cap height is 11 px and
  x-height 8 px; the pen's is ~9.5 and ~6–7 (measured on "Draft", the tree row "App de recetas"/"Recipe app" and
  the search placeholder). Text runs ~11 % wider ("Draft": 29 px vs 26 px). 12 px semibold tabs match (9 px both).
  Sizes in code are right (`theme::UI_MD` 13), so this is most likely egui 0.37's default autohinting
  (`FontTweak::hinting`, Smooth target) snapping Inter's x-height up. Rows, labels and switches look heavier and
  more crowded than the kit. Try `FontTweak { hinting: Some(false), .. }` on the Inter faces in `theme.rs` `fonts`
  and compare against the PNGs before changing any size.
- **D-02 right panel fields (`inspector/board.rs`).** Pen: the grid "Size" field spans to the panel's right
  padding with the value left-aligned and "px" at the right; switch rows are on a 24 px pitch. App: the field is
  ~96 px, ends ~50 px short of the padding, value and unit centred together ("24 px"); switch rows are 28 px.
  The Background field shows "Default" with no hex/opacity/visibility (pen: "F5F5F5 100 %", an eye toggle and a remove button; acceptable while
  the board has no custom colour, but the pen's layout with a hex should appear once one is set).
- **D-03 note panel (`inspector/item.rs`, the note card's `inspector` hook).** Pen swatches are 24 px in rows of
  6; app swatches are 18 px in rows of 8. The app adds a raw Markdown text box ("## Cover ideas …") under
  Content that the pen doesn't have. The header subtitle is the item name "Note 1"; the pen shows the note's
  title ("Ideas para la portada"). The Details "Caption" placeholder is cut ("Text under the c…").
- **IconButton active state.** Pen `IconButton` active = accent fill, white icon; app active = `bg_pressed` grey
  (`widgets.rs` `paint_icon_button`, `icons.rs` `icon_button`). The panel toggles show that grey fill whenever a
  panel is open; the pen's D-02 shows them unfilled. Decide which one is right and make both helpers agree.
- **Toolbar icons (`tool.rs`, `toolbar.rs` `BAR`).** Pen to-do = `check-square`, app `list-checks`; pen comment
  = `chat-centered-text`, app `chat-circle`; pen draw = a looped scribble, app `scribble`. The pen's rectangle
  (zone frame) is left out and the design-space button is disabled, both stated in `ui-toolbar.md`.
- **To-do card header (`canvas/cards/todo.rs` `paint_title`).** Pen shows the "1/4" progress at the top right;
  the app shows a bin icon whenever any task is done, and no count.
- **Minimap (`canvas/minimap.rs` `box_color`).** Pen paints items in their own colours (butter, grey, green,
  orange). App paints every item in `border_strong`; in dark that is a bright grey that dominates the map
  (`03-d02-dark.png`).
- **Search (D-12 / H-06, `search/panel.rs`, `search/results.rs`).** Pen dims the whole window (top bar and panels
  too); app dims only the canvas (`11-search-light.png`). Pen marks matches in the yellow highlight; app uses
  `accent_subtle` blue. The field uses `FIELD_TEXT_SIZE` 15, off the UI scale (11/12/13/14). A note match starts
  mid-word ("…lenty of colour.").
- **Home (H-02, `dashboard/card.rs`, `dashboard/mod.rs` `status_color`).** Seen once in dark in the integrated
  build (`23-failed.png`): "Recipe app"'s thumbnail is three empty dark boxes (its sub-board cards), not a
  picture of the board; pen cards show the root board's picture and the collaborators' avatar stack, which the
  app's cards don't have. Backlog and To-do share the same grey dot and In progress is accent blue; the pen uses
  grey / blue / orange / green (ponytailed by the home agent; colour is state here, so `warning` for In progress
  would not be a second accent).
- **Off-scale sizes in chrome.** `search/panel.rs` `FIELD_TEXT_SIZE` 15, `calendar.rs` `HEADER_TITLE_SIZE` 16,
  `widgets.rs` `MENU_SEPARATOR_HEIGHT` 9 and `toolbar.rs` `DIVIDER_SLOT` 9 (not on the 4 px grid),
  `widgets/hints.rs` `KEY_PADDING_X` 5.
- **E-02 skeleton.** Only media cards paint a skeleton while decoding (`widgets::paint_skeleton`,
  `canvas/paint.rs`); the pen's E-02 also shows skeleton rows in the tree and the right panel and skeleton cards
  for every card. Boards load synchronously today, so this is cosmetic until loading is async.
- **E-03.** The offline banner (`banner.rs`) is still dead code (no offline signal, request 3 in `ui-kit.md`). A
  failed upload raises the error toast with Retry, but the pen's in-place failed upload card ("No se pudo subir",
  Retry) doesn't exist. The failed link card matches the pen's content (warning icon, text, URL in
  `accent_text`).
- **Reduced motion.** Only `FRANKENCANVAS_REDUCED_MOTION=1` turns it on (egui can't read the OS setting, stated in
  `prefs.rs`). `theme::prefers_reduced_motion` has no caller outside its test; `search/mark.rs` reads
  `animation_time` directly. The app has almost no motion of its own, so this is fine today; route new animations
  through the helper.
- **D-07.** Matches well: breadcrumb "Recipe app / … / Warm palette for the cover and the brand labels", tree
  levels at 16 px indent and 28 px rows (pen pitch is 30), Unsorted tab with an accent count, tray island. The
  back/forward pair is in the bar, not the pen's floating pill (stated in `ui-topbar.md`).

## Checked and fine

- Colour literals: no `Color32::from_rgb`, `from_gray`, `WHITE`, `from_black_alpha` left in chrome; the remaining
  ones are texture tints (`WHITE.gamma_multiply(opacity)`), content colours (emoji skin tones), colour maths in
  `canvas/paint.rs` and tests.
- Icons: only `assets/icons/regular/` is vendored (1 513 Phosphor regular SVGs, no duotone or fill); the select
  tool is `navigation-arrow` (tail-less).
- One accent: `#0070D6` for the primary button, active tool, switches, selection, counts; no `mode/*` colours.
- Sizes: top bar 44 px, left panel 240 px (border at x = 239), right panel 240 px except M1, tree rows 28 px,
  toolbar buttons 32 px, icon buttons 24 px.
- Dark mode: no white boxes or invisible controls on the boards, panels, search box and Home screens seen; white
  notes become `bg/panel`, swatches and chips switch to dark variants, the user's custom butter fill stays as
  chosen.
- Readable text tokens: `text_tertiary` is used only for disabled states (16 uses, all behind `is_enabled`);
  `text_secondary` reaches 4.89:1 on `bg/canvas` and 5.33:1 on white, 6.66:1 on dark `bg/panel`.
- Nothing slides in sideways; the toolbar, minimap and pill don't overlap at 1440 and 1024 wide; the minimap sits
  above the zoom pill at the pill's width, as `ui-toolbar.md` says.

## Claims in the reports that don't hold

- `ui-kit.md`: "kit tooltips … dark in both themes". True for `TooltipExt`, but 68 chrome call sites still use
  egui's white tooltip (M7).
- `ui-kit.md`: "`theme::is_compact(ctx)` (E-05)" is presented as the shared helper; nothing uses it (M6).
- `ui-rightpanel.md` D-04: "Align and distribute … as outlined full-width buttons", "inside the panel": the
  panel overflows (M1). The agent's screenshots were taken at 949 px wide with a different selection; the bug
  shows with a 4-kind selection.
- `ui-cards.md`: lists note footer badges as not its files; `ui-sweep.md` owns `organise/` but only restyled the
  labels picker and manager. The pills on cards were restyled by nobody (M2).

## What I could not check

- **Anything that needs pointer or keyboard input:** hover and pressed states, menus (logo, zoom, context menu
  D-04, block-style dropdown D-03, More flyout and ghost placement D-05), draw mode (D-08), Ctrl+\ hidden
  interface (D-13, only "panels hidden" through `view_set` was seen), the Share modal (D-11), the H-04 project
  menu, the H-05 new project modal, H-01, H-03 list view, E-01's tooltip, focus rings. `wtype` and `ydotool`
  keystrokes did not reach the XWayland window, and I did not move the user's pointer.
- **Home in light mode** and H-01/H-03..H-06. Home was seen once, in dark, after the window was put full screen
  and switched to dark by someone else (not my calls); I stopped driving the app at that point.
- **E-02 first paint:** the first frames after start were too fast to catch; the skeleton is checked in code only.
- **The failed-image card (E-03):** I imported a broken PNG (`media/broken2.png`, item 26 at x = −300); the view
  changed hands before I could look at it.
- **Performance at the target load** (out of scope for this review).

## Incident

- One start-up capture (`e02-start-1.png`) was taken while Hyprland was still animating my window to its new
  size, so the region included part of another window (T3 Code) behind it. I deleted it and the derived
  `e02-pair.png` at once and made the script wait for stable geometry and require my window to be focused.
