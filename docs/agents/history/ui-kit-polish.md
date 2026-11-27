# ui-kit-polish: follow-ups the area reports asked of the kit and of shared code

Branch `ui/kit-polish` (from `11dc3ae`). Commits: `3d9c083` (the polish), `59fc86e` (dark selected segment), plus
this report. No Command, MCP tool or model change: everything here is look, layout and shared helpers.

## What changed

1. **`widgets::segmented` in right-to-left rows** (`widgets/choices.rs`). The control is allocated once and each
   segment senses its part with `ui.interact(rect, control.id.with(index), ..)`, so the next widget starts after
   the whole control. The child-ui workaround in `dashboard/home.rs` `header` is gone (H-02 view toggle). Test:
   `in_a_right_to_left_row_the_next_widget_starts_after_the_whole_control`.
   The kit also gained what the top bar's mode switcher needed: `SegmentContent::IconText`, `Segment::new(..)`
   + `.unavailable(reason)` (disabled, "Soon" badge after the word, the reason as tooltip), and
   `segmented_as(ui, SegmentedKind::ModeSwitcher, ..)` (28 px track, 13 px text, accent icon on the chosen mode).
   Dark mode: the chosen segment is `bg/elevated` lifted by `bg/pressed` where the track is the same grey.
2. **`widgets::empty_state`** lays its text out as a centred job wrapped at 240 px (H-01, "Nothing opened lately"),
   test `an_empty_states_text_wraps_at_its_own_width_in_a_wide_row`. **`Input`** has
   `.size(FieldSize::Large)` (32 px, 13 px text, `theme::FIELD_HEIGHT_LG`), used by H-05's Name and the rename
   modal (`dashboard/dialog.rs`). Test `a_large_field_is_32_tall_for_modals`.
3. **Dark mode.** New token `bg_button_secondary` (light `#FFFFFF`, as the pen's white Secondary; dark a 4 % white
   lift). Kit `ButtonKind::Secondary` paints it under its hover/pressed overlay, and egui's `ui.button` uses it as
   its idle fill, so "Change…", "Copy", "Choose file…", "Save as template…" show on the dark settings modal. Test
   `a_dark_secondary_button_shows_on_a_modal`. `widgets::drag_value(ui, DragValue, width)` gives egui
   `DragValue`s the input fill (hover darker, accent edge while dragged, the dark-on-elevated edge); used in
   `inspector/board.rs` (Size), `inspector/item.rs` (stroke width, W, H, X, Y, rotation, scale, opacity),
   `inspector/selection.rs` (Spacing, Columns), `boards/settings.rs` (Cell size, Zoom).
4. **Shared helpers moved into `widgets.rs`** and the callers switched:
   - toolbar: `paint_flyout_tool_button` (More ▾) and the kit tooltip with a hint line,
     `TooltipExt::tooltip_with_hint(title, shortcut, hint)`. The toolbar's private tooltip, `TipState`,
     `TIP_DELAY`, `TIP_GRACE` are gone; a thin `tooltip` wrapper only hides it while the More flyout is open.
   - right panel (`inspector.rs`): `collapsible_section` is the kit's inside the panel inset,
     `color_field` is `widgets::color_field` (the item Style rows now show the opacity in the field's own slot),
     `wide_button` is the new `widgets::wide_button(ui, ButtonKind, label)`.
   - Home: sidebar rows are `widgets::nav_row` (`NavRow`, `NavTrailing`, `nav_row_icon_rect` for the board icon),
     the header menu buttons are `widgets::menu_button`, the filter checkbox is `widgets::paint_checkbox`
     (16 px, was 14).
   - top bar: the mode switcher is `widgets::segmented_as`; the painted Soon badge is `widgets::paint_badge`
     (with `badge_width`; `widgets::badge` uses both).
   - one logo painter `widgets::paint_logo` and one `widgets::person_color(position)` + `widgets::initials` for
     `topbar.rs` and `dashboard/bar.rs` (Home's avatar and the list view's owner now take the person's place in
     the people list, as the top bar's stack does). The initials and person-colour tests moved to `widgets.rs`.
   - left panel (`projects.rs`): its private `tab` is `widgets::tabs` (`Tab` gained a `tooltip`).
5. **Theme**: `highlight_green`, `highlight_pink`, `text_color_green`, `text_color_red` (pen `highlight/*`,
   `text-color/*`), used by `paint::success_*` / `overdue_*`; `paint.rs`'s four hardcoded pairs are gone.
   `theme::content_surface` holds the "stored light colour → what it paints as" rule; `paint::surface` re-exports
   it.
6. **Skeleton pulse dropped** with `CardPaint::skeleton` (`canvas/items.rs`, `canvas/template_preview.rs`,
   `canvas/cards/mod.rs`). `SKELETON`, `SKELETON_HI`, `START_BG` are deleted (nothing else used them). The story's
   "Start" pill uses `paint::success_fill()` / `success_text()`. While a card loads, the board now checks back
   every 250 ms (`items::LOADING_POLL`) instead of repainting every frame; workers already wake the UI when they
   finish (`media/mod.rs`, `net.rs`, `media/pdf.rs`).
7. **`color_picker.rs`**: swatches paint through `theme::content_surface`, so in dark mode they show the dark
   variants the cards show. The HEX field still shows the stored value.
8. **Lint expectations**: `CardPaint::skeleton`'s `#[expect(dead_code)]` went with the field. The module-level
   `#![expect(dead_code)]` in `widgets.rs` and `theme.rs` still fire (unadopted kit parts: `checkbox`, `radio`,
   `slider`, `NumberInput`, `status_badge`, `icon_menu_button`, `select`'s prefix/unit/search, tokens such as
   `accent_hover`, `selection_component`, `CANVAS_*`, `is_compact`), so they stay: item-level ones would turn
   into warnings as soon as sweep adopts a component on its branch. `banner.rs` and `toast.rs` still fire until
   the lead wires them. No other expectation in my files.

## Verified

- `cargo build --workspace`; `cargo clippy --workspace --all-targets`: the only warning is the older
  `needless_range_loop` in `image_viewer/mod.rs` (not mine); `cargo test --workspace --no-fail-fast`: all green
  except the known `migrate::tests::the_version_1_sample_project_loads_with_every_item_and_link`. New tests: the
  six named above plus `an_unavailable_segment_is_wider_by_its_soon_badge`,
  `over_keeps_the_bottom_under_a_clear_top_and_the_top_when_it_is_opaque`.
- Ran `frankencanvas /tmp/fc-polish` (seeded with fc-mcp offline: three projects, notes, a wall, a to-do), light and
  dark through `FRANKENCANVAS_THEME` (prefs under a throwaway `XDG_CONFIG_HOME`), states opened with a temporary,
  uncommitted hook in `topbar::show` and live MCP (`view_set` inspector, `selection_set`). Screenshots of the app
  window only (pid matched in `hyprctl clients -j`, workspace checked against the active one, `grim -g`), each app
  killed by its own pid: `/tmp/polish-agent/{board-light, home-light, home-dark, new-light, new-dark,
  settings-light, settings-dark, panel-board-light, panel-note-dark, panel-multi-light, unsorted-dark}.png`.
  Seen: H-02 view toggle whole and not overlapped, the Recent empty state wrapped at 240, 32 px fields in H-05,
  Secondary buttons and the Cell size field visible on the dark settings modal, dark swatch variants in the note
  panel, the compact mode switcher (icons, lifted active segment), sidebar rows and Soon badges, left panel tabs.

## Not verified

- Hovering (toolbar tooltips with hints, segment tooltips, hover fills), clicking a segment, opening the Home
  menus: no pointer input was injected.
- The wide (non-compact) mode switcher with "Soon" badges: the tiled window is 949 px wide, under the bar's
  1100 px compact width.
- The Unsorted tab's count badge (the seeded tray was empty) and H-01 (the app always keeps one project).
- The window was never focused, so Hyprland dims it 5 % in every capture.

## Behaviour changes (said by the fixes, or a side effect of them)

- Toolbar tooltips use egui's delay (0.5 s, 0.2 s grace) instead of the toolbar's own 0.15 s.
- egui `ui.button` and combo boxes have a white idle fill in light (was transparent), a faint lift in dark.
- A loading card polls at 4 Hz in both motion modes; before it repainted every frame unless reduced motion was on.

## Files outside my list that I touched

`canvas/cards/mod.rs` (the `skeleton` field, item 6), `dashboard/menu.rs`, `dashboard/views.rs`,
`dashboard/dialog.rs` (callers of items 2 and 4), `search/panel.rs` (`Segment::new`, five lines). None is sweep's.

## Ponytails

- `theme.rs`: dark `bg_button_secondary` (`#FFFFFF0A`) is my call; the pen has no dark Secondary fill.
- `widgets.rs`: `person_color` by list position until people get a colour of their own (DR10); `paint_logo` is the
  pen's placeholder mark.
- `widgets/choices.rs`: the dark lift of the chosen segment is my call (the pen's dark `bg/input` equals
  `bg/elevated`).

## Requests for the lead

1. `my_tasks.rs`, `calendar.rs` (sweep): use `paint::overdue_fill()` / `paint::overdue_text()`, then delete
   `OVERDUE_BG` / `OVERDUE_TEXT` in `canvas/cards/todo/chips.rs` and their re-exports in `cards/todo.rs` and
   `cards/mod.rs`. They are the only light-only constants left from this list.
2. Other `DragValue`s that still lack the input fill: `canvas/arrange_menu.rs`, `canvas/cards/{audio,map,file}.rs`
   inspector hooks. Wrap them: `widgets::drag_value(ui, field, width)`.
3. `app.rs`: give the right panel a fixed width (`.resizable(false).exact_size(theme::PANEL_RIGHT_WIDTH)`), as the
   rightpanel report asked. In `panel-multi-light.png` the panel is 227 px on screen while its content is laid
   out for 240, so the full-width "Wrap in a wall" runs to the window edge.
4. `canvas/draw_mode.rs` (toolbar): switch its `on_hover_text` calls to `TooltipExt::tooltip` /
   `tooltip_with_hint`.
5. `topbar.rs` still uses its own `COMPACT_BAR_WIDTH` (1100 px) rather than `theme::is_compact` (1024 px); pick one
   width for every area.
