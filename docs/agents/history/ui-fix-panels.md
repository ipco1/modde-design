# ui-fix-panels: fixes from the code and design reviews (right panel, tree, tray, media stills, card footer)

Branch `ui/fix-panels` (from `main` `9b0c236`). Commits: `e60b43e` (right panel, card footer, Layout submenu),
`78831fb` (inspector tooltips, Delete, colour edits, board panel), `6848301` (GIF stills, Home budget, tray, tree
rename, search, draw bar, loading poll), `bac65fb` (tests), and this report. Sources: `docs/agents/review-ui-code.md`
(M1, M3, M4, M5, m5, m6, m7, m9, m12, m15, m16, m17), `docs/agents/review-ui-design.md` (M1, M2, minors in these
files), pen D-04 (`pantallas/draft/JeAiI.png`), `componentes/kLotG.png` (Card/Note footer, footer chips).

Commands are unchanged: every control emits the Commands it emitted before. No new user action, so no new MCP tool.

## Code review

| Finding | Status | What changed |
|:--|:--|:--|
| M1 multi-selection panel | Fixed | `inspector/selection.rs`: a `Summary` (title, kinds subtitle, `Targets`, can-stack) is worked out in one place and cached in egui memory on `(board, doc_revision, selection)`. Buttons return what was clicked (`Clicked`) and the `ArrangeCommand` is built only then (`act`). |
| M3 rename on a scrolled-out row | Fixed | `projects.rs` `scroll_to_renaming_row`: while `rename_focus` is pending and the row is outside the drawn range, the tree jumps (no scroll animation, so the keyboard isn't lost) to the row; the next frame draws it and its field takes the focus. |
| M4 tray GIF thumbnails thrash the cache | Fixed | `media/mod.rs` `still_sized`: a still of any kind (image, GIF first frame, video poster) that never requests a repaint for motion. The tray asks with the item's real kind, so a GIF on the canvas and in the tray share one entry. `frame_sized` is unchanged for callers (it goes through the same `frame_for` with `Motion::Animated`). |
| M5 GIFs animate search tiles and Home covers | Fixed | `still_sized` in `search/results.rs`, `dashboard/card.rs` (covers and board images), `dashboard/dialog.rs` (cover picker). |
| m5 Delete greyed with no reason | Fixed in the inspector | `inspector.rs` `delete_entry`: tooltip "Locked items can't be deleted. Unlock them first (Ctrl+Shift+L)." in the item and selection "…" menus. The context menu's `menu::danger_entry` (not my file) still has no tooltip: request below. |
| m6 panel spacing silently changes menu layouts | Fixed | `canvas/arrange_menu.rs` `layout_fields`: the Layout submenu shows Spacing next to Columns, both editing the same session settings. |
| m7 colour picker premultiplied round trip | Fixed | `inspector/item.rs` `color_row` edits an unmultiplied `Hsva` built from the stored `Rgba`. |
| m9 draw mode lost purple, white and its hint | Fixed | `canvas/draw_mode.rs`: 8 inks again (kit five + yellow, purple, white; ponytail). Each draw tool's tooltip carries a hint under its name ("Draw freehand; Shift draws a straight line."), with the kit tooltip. |
| m12 Notes tab vs Notes group | Fixed | `search/results.rs` `NOTE_KINDS` has "Scene"; a test checks that each type tab keeps exactly the kinds of its group. |
| m15 loading cards poll 4 Hz forever | Fixed (bounded) | `canvas/items.rs` `poll_while_loading`: the 250 ms poll stops after 10 s of loading without a break or input. Checked the loaders: media, PDF (missing `pdftoppm` → `Unavailable`), fonts and link fetches all reach a final state and wake the UI; the bound covers a hung `pdftoppm` or a dead fetch worker. |
| m16 per-frame allocations | Fixed in my files | Board panel: no `ProjectInfo` clone per frame (chip and text read once; the picker copies the project only while open). Labels section: no label clone or `project_info` per label (the picker copies only while open). Tree rows: tooltip strings only while hovered. `tray::count`: cached on `(doc_revision, board)`. Tray ghost: painted once per pass. Search: board tiles resolved once per search run (`BoardTile`, both themes' accent). Draw mode: one points buffer for the whole pass. Not mine: `recent_projects` ×3 on Home, the shelf's template names and cache key (`dashboard/views.rs`, `sidebar.rs`, `listing.rs`, `shelf.rs`). |
| m17 Home image budget per card | Fixed (budget) | `dashboard/card.rs` `HOME_MAX_IMAGES` = 48 per pass (covers included), counted in egui memory per `cumulative_pass_nr`. Box caching on `doc_revision` not done: `CardPaint` has no revision and is built in `views.rs` (request below). |

## Design review

- **M1 · D-04 panel shrinks to 227 px and overflows: fixed.** Cause: `add_enabled_ui` wraps each icon button in
  its own child `Ui`, so `horizontal_wrapped` never wrapped; the 8-button row was 220 px in a 208 px column, and
  egui's right panel keeps its right edge and clamps the width, so the panel's left edge moved to 1213. Now:
  align is 6 + 2 rows as the pen (`icon_row`), `inspector::show` caps the content at `PANEL_RIGHT_WIDTH`, the
  Spacing and Columns fields span to the padding. Test `the_panel_stays_240_wide_for_every_selection_shape` (none,
  one note, two, four kinds; it reproduces 1213 with the old `selection.rs`). `app.rs` needed no change.
- **M2 · label pills hang off notes: fixed.** `organise/badges.rs`: the footer row is laid out in world units
  inside the card (12 from the sides and bottom, 20 tall, scaled by the zoom, clipped to the card, not drawn
  under 5 px text). Labels are `radius/sm` chips with the label's colour tinted 25 % onto `bg/panel` and the
  label's colour moved to 4.5:1 for the text (`label_chip_colors`, test over every palette colour in both
  themes). The first chip is cut with "…", later ones that don't fit become "+N". Reactions are round outlined
  chips from the right. Notes reserve the row: `canvas/cards/note.rs` adds `badges::footer_height` to the
  measured height (one line; not in my list, see requests). The inspector's Labels and Reactions sections use the
  same chip look (`inspector/organise.rs`).
- **Minors in my files:** D-02 grid Size field spans to the padding (value and unit still centred together: the
  kit `NumberInput` has no drag, so I kept `drag_value`); D-03 header subtitle is the note's title; the Caption
  hint fits ("Under the card"); every `on_hover_text`/`on_disabled_hover_text` in `inspector*`, `projects*`,
  `organise/tray.rs`, `canvas/draw_mode.rs` and the arrange submenu now uses the kit tooltip (design M7, the part in
  my files). Not done: D-03 swatches 24 px in rows of 6 (`color_picker.rs`), the raw Markdown box (note card's
  `inspector` hook; removing it would lose a behaviour), search dimming and highlight colour (`search/panel.rs`).

## Numbers

`inspector::show` alone in a 240 px window, 120 frames, dev build (new ignored bench `inspector/bench.rs`, same
1 380-item board as `canvas::bench`; run `cargo test -p fc-app inspector::bench -- --ignored --nocapture`):

| Scenario | Before (`9b0c236`) | After |
|:--|--:|--:|
| Nothing selected (board panel) | 60 µs | 62 µs |
| Two items selected | — | 102 µs |
| All 1 380 items selected | 1.31 ms | 104 µs |

All-selected now costs the same as two selected (what is left is drawing the widgets). The reviewer measured
18 µs → 1.34 ms with a scratch bench; mine matches its "after" number.

Running app (`/tmp/fc-fixp`, 1440 × 900): idle board with nothing animating, 0 CPU ticks in 10 s; with the GIF
card on screen, 24 ticks in 10 s (2.4 %). Draw bar with 8 inks: 874 px wide (was ~830), fits the 960 px canvas at
1440 with both panels; at 1024 with both panels it overflowed before and still does.

## Verified

- `cargo build --workspace`, `cargo clippy --workspace --all-targets`: no warnings.
- `cargo test --workspace --no-fail-fast`: all green except the known
  `migrate::tests::the_version_1_sample_project_loads_with_every_item_and_link`.
- New tests: panel width per selection shape; summary kinds and cache; GIF still is frame 0, shares the card's
  entry and asks for no repaint; Home image budget per pass; tray rename scroll-and-focus on row 63 of 65 (fails
  without the fix); footer height rule; label chip contrast; loading poll limit; search tabs vs groups.
  `organise::tests::clicking_your_reaction_chip_takes_it_off` now clicks the chip in the footer.
- The app, seeded with fc-mcp offline (`/tmp/fixp-agent/seed.py`: notes with labels and reactions, 4 images, a
  GIF, 41 boards, 2 tray entries) and driven over live MCP. Only the app window was captured: it ran on a
  temporary Hyprland headless output (`hyprctl output create headless FIXP`, removed afterwards) so the user's
  screen was never touched; the script checks the window's workspace is the one shown on its monitor and that
  its geometry is stable. Screenshots in `/tmp/fixp-agent/`: `02-d04-4kinds-light.png` (panel edge at x = 1200,
  6 + 2 align rows, buttons 16 px from both edges), `04-d04-dark.png`, `03-d03-note-light.png` (footer chips at
  160 %), `05-d03-dark.png` (four labels: three chips and "+1"), `06-d02-light.png`.

## Not verified

- Clicks and keys in the running app (no input reaches the window): the tree rename scroll (test only), the
  context menu's Layout submenu fields, the draw bar (width measured headless), the Unsorted tab with a GIF in it,
  tooltips.
- Home and the search box in the running app (no MCP to open Home): GIF covers and the image budget are covered by
  tests only.
- A release build (disk).

## Ponytails

- `canvas/draw_mode.rs` `INKS`: yellow, purple and white are not in the kit's bar.
- `organise/badges.rs`: `MIN_CHIP_TEXT_PX` 5; the label tint 25 % is my reading of the pen's pastel chips.
- `dashboard/card.rs` `HOME_MAX_IMAGES` 48 (~12 MB at ≤256 px).
- `canvas/items.rs` `LOADING_POLL_LIMIT_SECS` 10.
- `inspector.rs` `delete_entry`: belongs in `menu::danger_entry`.
- `canvas/arrange_menu.rs` `layout_fields`: the spacing field in the submenu is my call (it was Columns only).

## Files outside my list I touched

- `canvas/cards/note.rs` (one line: the note's height adds `badges::footer_height`), required by design M2.
- `search/panel.rs` (one line: `ListPaint` no longer takes `ws`, since board tiles are resolved in `arrange`).
- `organise/tests.rs` (the reaction chip test clicks the chip's new place).

## Requests for the lead

1. `canvas/menu.rs` `danger_entry`: add a `why_disabled: &str` argument (as `entry_if` has) and give the context
   menu's Delete "Locked items can't be deleted. Unlock them first (Ctrl+Shift+L)."; then replace
   `inspector::delete_entry` with it (m5).
2. `dashboard/card.rs` `CardPaint`: add `doc_revision: u64` (set in `dashboard/views.rs:52` from
   `app.doc_revision`) so the thumbnail boxes can be cached per board and revision instead of re-boxed every frame
   (m17, second half).
3. m16 on Home: `recent_projects` is built three times per frame (`dashboard/views.rs:49-50`, `sidebar.rs:71`,
   `listing.rs:184-192`), and `dashboard/shelf.rs:302-306` clones template names per frame with a cache key that
   misses description and category.
4. The kit `NumberInput` (`widgets/fields.rs`) would match the pen's fields (value left, unit right) if it
   accepted dragging; then the inspector's Size, Spacing and Columns fields can switch to it.
5. D-03 swatches (24 px, rows of 6) live in `color_picker.rs`.
