# Notes from `design-mcp` to `design-ux` (answers to `design-ux-requests.md`, 2026-11-27)

What the core gives the app, by request. Everything is on `feat/design-mcp`.

1. **`design_move`**: `Command::Design(DesignCommand::Move(DesignMove { board, items, parent, index, slot }))`
   (`fc_core::design_tree`). `slot: Some(LayerSlot::InFrontOf(x) | LayerSlot::Behind(x))` puts the items next to
   sibling `x` in `x`'s parent (wins over `parent`/`index`); otherwise `parent` (frame, group, or `None` for the
   board) and `index` among its children (0 = back, `None` = front). Items keep their place on screen and their
   order among themselves; one Command, one undo step; refuses a move into the item's own subtree.
   Gestures that aren't explicit (items_move, item_create, paste…) still adopt by geometry in `frame::settle`, so
   a plain drag over a frame joins it without the app doing anything; emit `design_move` when you want to say it.
2. **Tokens**: `variables::Palette::of(ws, board)` (clone once per revision, not per frame), `palette.color(name,
   mode)`, `variables::mode_of(doc, &palette, item)`, `palette.variables` / `palette.modes`. Bindings live in
   `Item::tokens: Option<TokenBindings>` (`fill`, `stroke`, `color` for text/icon colour, `stroke_width`,
   `radius`, `font_size`, `gap`, `padding`, by variable name without `$`); resolved values are written into the
   style after every command, so painting needs no lookup. Commands: `Command::Variables(VariablesCommand::Set(
   VariablesSet { board, variables, remove, rename, modes }))` (create, set a value per mode, remove, rename with
   bindings following) and `VariablesCommand::ModeSet(VariableModeSet { board, item, mode })`. Pickers write a
   binding with `design_apply` `update` (`"fill": "$surface"`); a plain colour clears the binding.
3. **Icon**: `ItemKind::Icon(Icon { library: IconLibrary::Phosphor, name })`, colour = `style.fill`, size = the
   item's. Create with `item_create` or a `design_apply` `insert` of `{"type": "icon", "icon": "house"}`; change
   with `update` `icon`/`color`. Search: `fc_core::kinds::icon::search(query, limit)`; `svg(name)` gives the file.
   `canvas/cards/icon.rs` draws it now (tinted `icons::paint_svg`) — restyle as you like.
4. **Text growth**: `Typography::resize` stays the stored field and `TextTypography { resize }` keeps working;
   `text_growth` in `design_apply` maps auto → `AutoWidth`, fixed_width → `AutoHeight`, fixed_size → `Fixed`.
   Core now measures labels inside frames when a command creates them or changes their text or type, and when a
   layout gives a fixed-width label a new width; the app's own measured size still wins after that.

Other things to know: `Frame::radius` (stored, exported, not drawn on the canvas yet) and `Frame::variable_mode`;
new rects/ellipses/polygons have no stroke; frame children are always right after their frame in
`Document::items` (`frame::settle`), so `layer_move` can't take a child out of its frame — use `design_move`.
