# ui-rightpanel: right panel, format bar, context menus (branch `ui/rightpanel`)

Commits: `71e0dae` (context menu on the kit's menu rows, arrange choices in shared tables), `bb22407` (WIP saved by
the lead, did not build), `91df586` (item panel finished, builds), `6e28b5f` (format bar, board settings modal,
outlined group buttons, minus icon dropped), plus this report.

## What changed, per screen

**D-02, `RightPanel/Draft/none`** (`inspector/board.rs`): header with the board's name, "Board · N items" and a "…"
menu (Board settings…, Copy link, Save as template…). Background colour field (chip + hex) that opens the palette
in a popover (Default, palette, "Use an image…" opens the settings window), an X to go back to the default. Grid:
Show grid and Snap to grid switches, Size field. View: Minimap and Double-click adds a note switches (view
preferences), Lock editing disabled with a Soon badge. Every change is one `BoardUpdate` (`board_update`).

**D-03, `RightPanel/Draft/note`** (`inspector/item.rs`, `inspector/organise.rs`): header with the kind ("Note"), the
item's name, a comment button (disabled, Soon) and a "…" menu (Duplicate, Synced copy, Lock/Unlock, Delete). Then
Content (the card's own `inspector` hook; for a note that is its colour swatches, Transparent and text), Labels
(pills plus a "+" picker: find, tick, create, Manage labels…), Reactions (chips with counts, click toggles yours;
smiley opens quick reactions + emoji search), Organise (Lock position switch; Bring forward, Send backward, Duplicate,
Synced copy, Move to another board). Folded sections the kit doesn't show: Style (fill, stroke, stroke width, text
colour, as colour fields with a picker popover), Position and size (W, H, X, Y, rotation, scale, opacity with the
keyframe diamond), Choices for a story scene, Details (name, caption, Break sync), then who made it.

**D-04, `RightPanel/Draft/multiple`** (`inspector/selection.rs`): "N items" and the kinds in the subtitle, "…" menu
(Duplicate, Lock/Unlock, Delete). Align and distribute, Auto layout (shapes, spacing, columns), Connect (chain,
star, cycle, disconnect), Group (Wrap in a wall, Swap positions, Stack images) as outlined full-width buttons. Same
`Command::Arrange` and the same tables as the context menu.

**D-03 format bar** (`canvas/format_bar.rs`): `TextFormatBar` on the kit: "Paragraph ▾" block-style dropdown
(Paragraph, Heading 1–3, Small text, Quote, Code block, Callout, with the shortcuts that exist), B I U S code link |
text colour ▾, highlight ▾ | bullets, numbered, checklist, centre | emoji, hashtags | comment (disabled, Soon). The
dropdown and colour lists are drawn inside the bar's own layer, under the button that opened it, so clicking them
never ends editing. Code block inserts a fence on its own lines with the caret inside (pure function, tested).

**Board settings window** (`boards/settings.rs`): kit modal (modal frame, title + close, section hairlines and
headers, switches instead of checkboxes, property rows, kit buttons), centred, above the floating toolbar. Same
`BoardUpdate`s.

**D-04 context menu** (`canvas/menu.rs`, `selection_menu.rs`, `arrange_menu.rs`, `image_menu.rs`): done in `71e0dae`
(kit menu frame, 28 px rows with shortcuts, dividers, caret submenus). Not changed in this session.

## Nothing lost from the old inspector

Every section and Command of the old `inspector.rs` is still there: name (`ItemUpdate.name`, with the board-card
buffer), content hook, fill/stroke/width/text colour (`ItemStyle`), W/H and the five props with keyframes
(`ItemTransform`, `KeySet`, `KeyRemove`), scene choices (`LinkUpdate`, `LinkDelete`), lock (`ItemsLock`), break sync
(`ItemsUnsync`), caption, bring forward/backward, duplicate, synced copy, delete (through `clipboard::*`), authorship.
Multi-selection Duplicate/Lock/Delete moved into the header's "…" menu. Dropped on purpose: the old board panel's
help text ("How the pieces fit" and a shortcut list); the board panel now shows the board's settings (D-02).
The board subtitle counts items only (the old one also counted links and animated tracks).

No new user action, so no new Command or MCP tool. Open sections, popovers, the bar's dropdown and the layout
spacing are view state.

## Verified

- `cargo build --workspace`, `cargo clippy --workspace --all-targets` (only the older `image_viewer/mod.rs` warning,
  not mine), `cargo test --workspace` green (fc-app 376 passed, fc-core 598 passed, fc-mcp all passed).
- New tests: `a_code_block_lands_on_its_own_lines_with_the_caret_inside`, `a_code_block_in_the_middle_of_a_line_splits_it`,
  `the_block_button_names_the_caret_lines_style` (format_bar).
- `icons::tests::every_icon_rasterizes_white_with_solid_strokes` was failing on this branch since `71e0dae` because of
  `minus` (a 1 px line between two pixel rows, blurry at 16 px too). Removed the `Minus` icon; the board background
  reset uses `X`.
- Ran the app on `/tmp/fc-rp` (demo project, labels and a reaction seeded with fc-mcp live), screenshots of my
  window only: D-02 board panel, D-03 note panel, D-04 multiple panel, the format bar with the block dropdown and the
  text colour list, the settings modal, in light and dark (dark through a temporary, uncommitted `theme::set_mode`
  call; editing was started through a temporary hook because synthetic pointer input didn't reach the window).

## Not verified

- Clicking through the panel by hand (popovers, label picker, reaction picker, Move to board, colour pickers): input
  could not be injected into the window. The commands they send are the ones the menu already sends.
- The context menu wasn't opened this session (right-click needs input).
- Performance: the panels show one item or one selection; the multi panel's kind count is one pass over the items
  with a `HashSet`. Not measured on a heavy board.

## Ponytails

- `inspector.rs`: `collapsible_section`, `color_field`, `wide_button` are private helpers to move to `widgets.rs`
  (kit `PanelSection` collapsed state, `ColorField`, an outlined button kind).
- `inspector.rs`: authorship dates in UTC (no time zone database).
- `inspector/board.rs`: Lock editing is disabled with Soon (needs a board-level lock Command every edit checks).
- `inspector/item.rs`: the header's comment button is disabled (anchored comments, DR10.5).
- `inspector/organise.rs`: the six quick reactions are my choice.
- `canvas/format_bar.rs`: the bar's comment button is disabled (DR10.5). The kit's "Toggle" block isn't in the
  dropdown: toggles only render in documents and the bar can't tell a page from a note (`BarFrame` has no such flag).
- `canvas/menu.rs`: Move to board is a submenu of the project's boards. `canvas/arrange_menu.rs`: the columns field.
- Organise row icons (forward, backward, duplicate, synced copy, move to board) are my reading of the kit's five icons.

## Requests for the lead

1. `canvas/mod.rs` (not mine; changed in the WIP commit `bb22407`): `mod arrange_menu;`, `mod image_menu;`,
   `mod menu;` became `pub(crate) mod ...` so the right panel can reuse the menu rows, the arrange tables and the
   image stack action. Keep that when merging.
2. `color_picker.rs` (kit): `swatch_row` uses `ui.horizontal`, so the 12 solid swatches are 12 × 24 px wide and push
   the 240 px right panel to ~316 px as soon as a note is selected (egui remembers the wider panel). Change it to
   `ui.horizontal_wrapped` (the kit shows 6 per row).
3. `app.rs`: give the right panel a fixed width so content can't widen it:
   `egui::Panel::right("inspector").resizable(false).exact_size(theme::PANEL_RIGHT_WIDTH)` (same for the left
   panel if the leftpanel agent agrees).
4. Kit (`widgets.rs`/visuals): in dark mode `ButtonKind::Secondary` (`bg_input`) has the same fill as the modal
   (`bg_elevated`), so "Change…", "Copy" in the settings modal have no visible shape; egui `DragValue`s still have no
   input fill in light mode (Size, Spacing, Columns read as plain text).
5. The floating tray button (`organise/tray.rs`, leftpanel) draws above Middle-order windows; the settings modal now
   uses `Order::Foreground` so it is above it, other windows may need the same.
