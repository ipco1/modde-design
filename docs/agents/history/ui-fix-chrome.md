# ui-fix-chrome: fixes from the two interface-kit reviews (chrome side)

Branch `ui/fix-chrome`, based on `main` `e342641`. Sources: `docs/agents/review-ui-code.md` (M*, m*) and
`docs/agents/review-ui-design.md` (finding 1–7, minors). Files of `fix-panels` were not touched.

## What changed, per finding

### Code review, major
- **M2 Share modal invisible while hidden — fixed.** Hiding the interface closes the modal
  (`topbar/panels.rs` `set_interface_hidden`), and the shell draws the modal every frame from `app.rs`
  (`topbar::show_share`), whether the bar is shown or not. Test:
  `hiding_the_interface_closes_the_share_modal_so_it_cannot_block_keys_unseen`.
- **M6 import progress and tool hints — fixed** (with design finding 5). The hint line over the canvas is gone.
  The import progress is a toast without buttons at the foot of the toast stack ("Importing · 3 of 30 files",
  `toast::show(ctx, area, progress)`), so it shows at any window width, in draw mode and on Home. Each tool's hint
  is in its toolbar tooltip (already there); an armed card's hint is the pill by its ghost (`canvas/create.rs`).
- **M7 module-wide dead-code expects — fixed.** Removed from `theme.rs`, `widgets.rs`, `toast.rs`, `banner.rs`,
  `icons.rs`. Deleted what nobody used: `NumberInput` (+ its parser and tests), `slider`, `radio_value`,
  `status_badge`, `icon_menu_button`, `color_chip`, `popover_heading`, `Input::prefix/unit/mixed`,
  `CheckState::Mixed`, `BadgeKind::Beta`, `button_colors` (the test now checks `button_look`), `card_shadow`,
  `CANVAS_BODY/H1/DISPLAY`, the `selection_component` colour, and token functions nobody called (the palette
  fields stay). Wired: `theme::is_compact` (top bar, toolbar, minimap, shell), `theme::prefers_reduced_motion`
  (`search/mark.rs`), `Toast::info/success` (status toasts, Share's "Copied"). Kept on purpose with item-level
  `#[expect(dead_code)]`: the offline banner (`banner.rs`), until there is an offline signal. `icons::tree` is
  test-only. The `richtext` example now expects dead code on its `#[path]` copy of `theme.rs`.

### Code review, minor
- **m1 — fixed.** Parity inventory rows for the theme, hide interface and the Share modal (UI-only).
- **m2 — fixed.** `view_set.interface_hidden: Option<bool>` and `app_status.interface_hidden` (fc-core
  `remote.rs`, app `remote.rs`, fc-mcp schema and description). Tests: fc-core
  `view_set_takes_interface_hidden_as_a_bool_and_leaves_it_alone_when_absent`, app
  `view_set_hides_the_interface_and_brings_back_the_panels_that_were_open`, fc-mcp
  `view_set_sends_interface_hidden_to_the_running_app` and the schema test.
- **m3 — fixed.** `prefs::set_theme` does nothing when the mode is already shown; one saver thread fed by a channel
  writes only the newest prefs. `toggle_theme(ctx)` lost its unused `app`.
- **m4 — fixed.** The breadcrumb has an Up button (`ArrowUp`, "Up to the parent board (Alt+↑)") after back and
  forward, disabled on a project root.
- **m8 (my parts) — decided with ponytails.** Home's Recent row of boards and documents stays out (pen; empty
  Ctrl+K lists them), `dashboard/mod.rs`. The list view's Boards column stays out (pen H-03), and Home no longer
  counts boards and cards it never shows (`dashboard/listing.rs`). The search box's Close button stays out (pen
  shows Esc; a click outside closes), ponytail in `search/panel.rs`. "N labels" is back in the search label filter.
  Tree counts, the Projects badge and the open row's accent text are `fix-panels`' files.
- **m10 — fixed.** One tooltip delay for the app, 0.15 s (`theme::TOOLTIP_DELAY_SECS`, the toolbar's old one); the
  zoom pill's percentage and the top bar's logo, zoom and right toggle use kit tooltips.
- **m11 — fixed.** Click to place places only when the board itself was clicked
  (`CanvasState::was_board_clicked`), not a card control, the minimap or a scrollbar.
- **m13 — fixed.** Toasts are drawn last, over every window, on Home and on a board. Every new `app.status`
  message shows once as an info toast (`FrankApp::show_status`); a failed save is an error toast that stays (and
  comes back while saving keeps failing).
- **m14 — fixed.** One compact width, `theme::COMPACT_MAX_WIDTH` 1024 via `theme::is_compact`, for the top bar, the
  toolbar and pill, the minimap and the panels. The toolbar still falls back to its compact bar when the whole bar
  doesn't fit beside the pill.
- **m16 (my parts) — fixed.** Home's recent projects are cached on (revision, recents) and read twice per frame
  without rebuilding; the template shelf keys on a hash of id, name, description and category (no per-frame
  clone, no stale shelf when a description or category changes).
- **m18 — fixed.** `TopBarState` is `FrankApp::topbar_ui`; no static Mutex. The hidden-interface and compact logic
  moved to `topbar/panels.rs`.
- **m19 — fixed.** The theme mode is per thread under `cfg(test)` (one atomic in the app), so tests never see
  another test's palette; `lock_mode_for_test` is gone.
- **m20 — fixed.** One `widgets::person_avatar` for the top bar, Share and Home; the top bar's Import uses
  `import::open_file_dialog`; the wall's default colours are `fc_core::WALL_DEFAULT_FILL/STROKE`.
- **m21** — the one in my files (`dashboard/mod.rs` favourite) already had its comment, now true (status toasts).
- **m22, m24 — fixed.** `button_colors` gone; `canvas/README.md` (Add a tool, toolbar actions, minimap row) and
  the AGENTS.md toolbar row no longer name `ToolGroup` or `toolbar::ACTIONS`; AGENTS.md lists `topbar/` and the
  kit files.
- **m23 and long lines — fixed** in every file this pass changed plus the m23 list in my files (dashboard, cards,
  canvas, rich text, search tests, fc-core and fc-app `remote.rs`, fc-mcp). Left: `dashboard/card.rs`,
  `dashboard/dialog.rs`, `organise/badges.rs`, `search/results.rs` (fix-panels) and the Markdown tables in
  `canvas/README.md`.
- **m25 — partly.** The More flyout moved to `toolbar/flyout.rs` (toolbar.rs 789 → 666); the hidden-interface code
  moved out of `topbar.rs` (625 → 532). `widgets.rs` (~900) and `theme.rs` (~715) are still over 400.

### Design review
- **Finding 3 "Soon" contrast — fixed.** `text_primary` on the pressed overlay (≥ 6.9:1 in both themes on every
  surface). New test `text_on_the_translucent_fills_keeps_4_5_to_1_on_every_surface_it_is_painted_over`
  (Soon badge, hovered labels, selected rows on panels, a hovered row's count). The same math found two more
  failures, fixed: a hovered menu row's shortcut in dark (4.36:1, now primary while hovered) and the active
  flyout tile's label in dark (3.94:1, now primary text with the accent icon).
- **Finding 4 white on danger — not changed (owner's call).** White on `#F24822` is 3.67:1, on dark `#FF6A4D`
  2.83:1. Options: a darker `danger_fill` for buttons (e.g. `#C9381A`, 5.17:1) separate from the danger text colour.
- **Finding 5 hint line over content — fixed** (see M6).
- **Finding 6 E-05 compact window — fixed.** At ≤ 1024 px the panels aren't docked: entering compact puts them away
  (widening brings back the ones that were docked), and the top bar's toggles open them as sheets over the
  canvas corners (`app.rs` `panel_sheets`: panel fill, `radius/xl`, hairline, `shadow/lg`, above the toolbar's row).
  The mode switcher is icon-only, one avatar, the "⋮" menu, the compact toolbar and the compact zoom pill
  `[75%] | [map]` (zoom in/out/fit are in "⋮"); the minimap sits right-aligned above, and hides while the
  properties sheet covers its corner.
- **Finding 7 one tooltip style — fixed in my files.** egui's tooltip can't be restyled globally without changing
  every popup and menu (it uses `Frame::popup`, the same as menus), so the calls moved to the kit tooltip:
  top bar, Share, breadcrumb, toolbar, boards settings, format bar, canvas menu, view menu, media controls,
  favourites and the cards. New `TooltipExt::tooltip_ui` (custom content) and `tooltip_when_disabled`.
- **Minors done:** status dots as the pen (grey, blue, orange, green); IconButton active is the accent with a white
  icon in both helpers, and panel toggles aren't drawn active (D-02); toolbar icons as the pen (to-do
  `check-square`, comment `chat-centered-text`, draw `scribble-loop`); the to-do card shows "1/4" at the top right;
  the minimap paints cards in their own colours (grey for plain cards, quieter in dark) and rebuilds on a theme
  change; off-scale sizes: search field 15 → 14, calendar title 16 → 14, shortcut key padding 5 → 4.
- **Minors not done:** type hinting (`FontTweak::hinting`) — needs a side-by-side with the PNGs I could not take;
  `MENU_SEPARATOR_HEIGHT`/`DIVIDER_SLOT` 9 stay (4 + 1 px hairline + 4, as the kit); D-02/D-03 panel fields,
  search highlight colour and Home thumbnails are fix-panels' files; E-02 skeleton rows (cosmetic while boards
  load synchronously); E-03 failed upload card.

## Ponytails added
- `theme.rs` `TOOLTIP_DELAY_SECS` 0.15 s for every tooltip.
- `dashboard/mod.rs` Recent shows projects only; `dashboard/listing.rs` no Boards column.
- `search/panel.rs` Esc key instead of a Close button.

## Verified
- `cargo build --workspace`, `cargo clippy --workspace --all-targets`: no warnings.
- `cargo test --workspace --no-fail-fast`: all green except the known
  `migrate::tests::the_version_1_sample_project_loads_with_every_item_and_link`.
- The app on `/tmp/fc-fixc` (seeded with fc-mcp offline: a project, a board with 8 images, 2 videos and notes,
  two sub-boards, a second project), driven through live MCP (`view_set` theme, `interface_hidden`, panels,
  `board_open`, a refused command for the toast). Only the app window was captured (`hyprctl clients -j` by pid,
  its workspace active and the window focused, geometry stable, `grim -g`); the window was floated and resized
  only while it was the active one, and tiled again after. Shots (local, `/tmp/fixc-agent/shots/`):
  - `01-wide-light`, `03-wide-dark` (1440×900): docked panels, Up button, readable "Soon" badges, the toolbar's
    pen icons, the minimap in card colours, no hint line.
  - `02-wide-toast-light`: a refused agent command as an info toast above the toolbar.
  - `04-wide-hidden-dark`: `view_set interface_hidden` hides the bar and panels; restore pill top-left.
  - `05-wide-subboard-dark`: a sub-board, breadcrumb with three crumbs.
  - `06-compact-light`, `07-compact-sheet-light`, `08-compact-sheets-dark`, `09-compact-dark` (1024×720): E-05
    with icon-only modes, one avatar, "⋮", compact toolbar and `[35%] | [map]` pill, panels as sheets.
  - An earlier run at the tiled 949 px width showed the minimap's edge peeking under the properties sheet; fixed
    (the map waits while the sheet covers it) and checked again in `08`.

## Not verified
- Anything that needs pointer or keyboard input: the Share modal, tooltips, menus, click to place on a scrollbar,
  Ctrl+\ by key, the import progress toast during a real drop.
- A release-build frame time.

## Requests for the lead
1. **Kit tooltips in fix-panels' files** (finding 7): `on_hover_text`/`on_disabled_hover_text` remain in
   `inspector/item.rs` (4), `inspector/board.rs` (3), `inspector/selection.rs` (2), `inspector/organise.rs` (2),
   `canvas/draw_mode.rs` (4), `projects.rs`, `projects/row.rs`, `organise/tray.rs`, `canvas/arrange_menu.rs`.
   Switch them to `.tooltip(..)` / `.tooltip_when_disabled(..)` / `.tooltip_ui(..)` (`widgets::TooltipExt`).
   `richtext/emoji.rs` keeps egui's: the `richtext` example builds that module without `widgets`.
2. **Merge of `app.rs`**: `draft_shell` now skips the docked panels when compact and returns the canvas rect;
   fix-panels changes the right panel's width in the same block. Keep both; the sheets use
   `theme::PANEL_RIGHT_WIDTH`.
3. **Deleted kit items** (M7): if fix-panels started using `NumberInput`, `status_badge`, `slider`,
   `Input::unit` or `CheckState::Mixed`, the merge won't compile; bring the item back from `e342641` with its user.
4. `organise/tray.rs` passes `is_open` as the tray toggle's `is_active`, which is now the accent fill; per D-02 a
   panel toggle isn't drawn active.
5. Finding 4 (danger fill) and the m8 decisions above go to the owner.
6. m9 (draw hint): the hint line is gone for every tool; the Draw tool's hint is in its toolbar tooltip, but the
   draw bar replaces the toolbar, so `canvas/draw_mode.rs` should show it in its own tooltips.
