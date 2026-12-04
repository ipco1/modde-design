# Canvas module map

Where things live in `crates/fc-app/src/canvas/`, and the one place to touch for each common change.
Every model change still goes through `app.dispatch(Command)` (MCP parity skill): the canvas only emits commands.

| File | What it does |
|:--|:--|
| `mod.rs` | `CanvasState` (camera, drag, pen, editor buffer), `Field`, the frame order in `show`, `emit` |
| `camera.rs` | `Camera` (world ⇄ screen), scroll/pinch/zoom, middle-drag and Space+drag pan, fit board or selection |
| `view.rs` | `ViewState` (`app.canvas.view`): board index, view preferences, fit-selection request, keys held this frame |
| `index.rs` | `BoardIndex`: the open board's spatial grid, draw order and content bounds, rebuilt on `doc_revision` |
| `hit.rs` | Which item, link or wall slot is under a point (`hit_at` and `link_at` go through the index) |
| `grid.rs` | Board background (colour or image) and the dot grid |
| `minimap.rs` | The minimap, above the zoom pill bottom-right; click or drag moves the camera |
| `scrollbars.rs` | Scrollbars along the right and bottom edges |
| `view_menu.rs` | The context menu's background section (select all, placeholder, background, view toggles) |
| `pointer.rs` | Cursor per tool, clicks (Shift/Ctrl toggles), double-clicks, right-click, a tool dropped from the toolbar |
| `drag.rs` | `Drag` and its begin / update / end per kind of drag (move, marquee, lasso, resize, scale a selection, rotate, create, connect); drop on a wall, a board card, a kanban column (`cards::drop_ticket_cards`) or a table row (`cards::drop_page_on_table_row`) |
| `create.rs` | Creating items from tools and menus (`ItemCreate`, `BoardCreate`, `PathCreate`, `PlaceNext`): `place_with_tool` for a click, a key at the pointer or a toolbar drop, the ghost preview, the pen path |
| `select.rs` | Selection rules: toggle, the area rule (marquee and lasso touch), Ctrl+A or a wall's cards |
| `selection_keys.rs` | Keys on the selection: Ctrl+A, Shift/Ctrl+Enter (create next), arrow nudge |
| `selection_menu.rs` | Context-menu sections: Add next, Select ▸ (contents, kind, label), Same size ▸ |
| `arrange_menu.rs` | Context-menu section: Arrange ▸ (align, distribute, layouts, swap, wrap in a wall, avoid overlaps), Connect ▸, Convert to ▸; the make-room hooks after a content resize and a wall drop |
| `menu.rs` | Context menu: selection sections, then add sections |
| `links.rs` | Drawing links (routes from `fc_core::link::route`, styles, heads, labels), link hit test, link inspector |
| `connectors.rs` | Side handles on hover that drag into a line; a selected line's end, bend and add-bend handles |
| `draw_mode.rs` | The Draw tool: pens, erasers, the draw bar, the session (one undo step), where strokes go |
| `ink.rs` | Painting ink strokes (pressure, highlighter, point decimation) |
| `items.rs` | Paints items back to front through their cards, story marks, applies content sizes |
| `overlays.rs` | Selection outlines, drag previews, pen preview, empty-board hint |
| `handles.rs` | Resize / rotate / connect handles, and the box around a multi-selection (positions shared by drawing and grabbing) |
| `editor.rs` | Inline text editor placed where the card says: `RichEditor` for `Card::rich_text`, `Field::Part` to the card's `edit_part`, a `TextEdit` otherwise |
| `rich_card.rs` | Rich text on cards: look, paint with level of detail, checkbox/toggle/link clicks, broken links, typing on the selected card |
| `format_bar.rs` | The text toolbar above a card while its rich text is edited (marks, blocks, colours, link, emoji, hashtags, comment on the selected words) |
| `comment_marks.rs` | What the canvas knows of the open board's comment threads (open counts, quoted words, places), read again only when the board changes |
| `comment_pins.rs` | The count pin on an item with open threads and the pin on a place of an item; a click selects the thread |
| `comment_quotes.rs` | The words a thread quotes, tinted behind the text of a note or a heading (published once a frame, painted by `rich_card::paint`) |
| `media_controls.rs` | The bar under a selected video, audio or file card (speed, grab frame, play, seek, loop, PDF page, open, save a copy) and the same entries in the context menu |
| `snap.rs` | Grid snapping (`snap_item`, `snap_point`, `snap_size`) and smart guides (`guides`) |
| `paint.rs` | Canvas palette, radii, fonts, `Geo` (local box → screen; its lines and text blocks keep their cut and wraps at every zoom), card shadow |
| `cards/` | One file per item kind, implementing the `Card` trait; `cards/mod.rs` has the dispatch |
| `tests.rs`, `view_tests.rs`, `create_select_tests.rs`, `rich_tests.rs`, `comment_tests.rs` | Headless canvas tests: synthetic pointer and key events through `show` |
| `rich_bench.rs` | Ignored frame-time measurement on a board of 300 rich notes |
| `zoom_text_tests.rs` | Layouts per frame while 300 notes zoom: one per note per zoom step, one more when the zoom stops |
| `bench.rs` | Ignored frame-time measurement on a 1 380-item board (`-- --ignored --nocapture`) |

## Add an item kind

1. Write `cards/<kind>.rs` with a unit struct that implements `Card`. Only `paint` is required. The defaults cover
   everything else: outline radius, double-click, inline editor, part editor, connect branching, aspect lock on
   resize, and the inspector's Content section plus its text-colour and W/H rows.
2. Add `mod <kind>;` in `cards/mod.rs` and one arm in `cards::card`. The match is exhaustive, so a new `ItemKind`
   doesn't compile until it has an arm.
3. If the user creates it from the canvas, give its card file's `ADD` slice an `AddEntry { label, icon, add }`. It
   shows in the canvas context menu (at the clicked point) and at the end of the toolbar's More menu (in the middle
   of the view). `add` dispatches `ItemCreate` or the kind's own command. A drawing kind may need a tool (below).

## Rich text on a card

Implement `Card::rich_text(item, field, size, context)`: return a `rich_card::CardText` with the Markdown source,
where the text sits (world units from the card's top-left corner), its width, its look (`rich_card::look` from the
card's style) and the command that stores a new source. Then:

- paint it with `rich_card::measure` (for the card's size; measured at 100 % so zooming never resizes) and
  `rich_card::paint` (level of detail, cached layout, broken internal links struck through). Every zoom keeps the
  rows of the 100 % layout, and text is drawn scaled between zoom steps while the zoom moves and sharp at the exact
  zoom once it stops (`richtext/rows.rs`, `richtext/zoom.rs`). Text a card draws itself goes through
  `cache::shared_display_now` + `Shown::place` + `Shown::paint`, or `Geo::galley`, `Geo::line_mid`,
  `Geo::text_block` and `Geo::zoomed_plain` for plain text, never through a galley laid out at `font × zoom`;
- a click on a checkbox, toggle arrow or link already works (`rich_card::click`, from `pointer.rs`), as do typing on
  the selected card (`rich_card::start_typing_on_selection`, from `shortcuts.rs`) and the inline editor with the
  text toolbar (`format_bar.rs`) and the `@` `/` `:` popup (`editor.rs` → `richtext::editor::RichEditor`).

## Edit a part of a card (a task, a cell, a ticket)

1. In `Card::double_click(item, local, size)`, find the part under `local` (world units from the card's top-left
   corner) and return `DoubleClick::Edit(Field::Part(Part { id, aspect }))`. The numbers mean what your card says:
   usually the part's id, and which of its texts.
2. Implement `Card::edit_part(ui, edit)`: fill `edit.buffer` from the part when `edit.is_loaded` is false, show your
   widget inside `edit.card` (`richtext::editor::RichEditor` for rich text, scaled by `edit.scale`), and push a
   command per change into `edit.commands`. Return the widget's response; the editor focuses it and ends editing
   when it loses focus. Leave the part out of `paint` while `view.editing == Some(Field::Part(..))` for it.

A double-click that should open another item (a table row's page) returns `DoubleClick::OpenItem(id)`: the
canvas selects that item and runs its card's double-click (edit or `act`).

## A card's own double-click action

When a double-click needs the app (pick a file, play a sound), return `DoubleClick::Act` from `Card::double_click`
and do the work in `Card::act(app, item)`. `cards::card_act` runs the same action from a menu or a button.

## Add a tool

1. Add the variant to `Tool` and one `ToolInfo` line to `TOOLS` in `src/tool.rs` (icon, name, key, hint). The
   toolbar, its tooltips, the More flyout and the one-key shortcut all read this table. If the tool gets a toolbar
   button, add a line to `toolbar::BAR` (and `BAR_COMPACT`); otherwise it is a tile in More.
2. Handle it in the exhaustive `match app.tool` in `pointer.rs` (`click`, `cursor`) and `drag.rs` (`begin`).
3. A tool that puts a card down with one click gets its size in `create::placed_size` and its arm in
   `create::place_with_tool`: that gives it the ghost, the drop from the toolbar and (with `Tool::creates_on_key`)
   its key at the pointer.

A toolbar button that runs an action instead of picking a tool is a `BarSlot::Action` line in `toolbar::BAR`, and
one that arms an item kind's add entry for click to place is a `BarSlot::Add` line.

## Add a keyboard shortcut

Add a `Binding { keys, scope, run }` line to your area's `pub const BINDINGS` (the canvas's is in `canvas/mod.rs`;
app-wide ones in `app.rs`, `clipboard.rs`, `breadcrumb.rs`). `run` is a `fn(&mut FrankApp)`. A new area's list goes
once into `AREAS` in `src/shortcuts.rs`. A `Keys::Consume` combination matches its modifiers exactly and is taken from
the input only when its binding may fire, so Ctrl+Z never takes Ctrl+Shift+Z and a focused text field keeps its own
Ctrl+Z. Scopes: `Always` (also while typing, Ctrl+S), `App` (not while typing, but over the page editor and the
dashboard: undo, the dashboard toggle) and `Canvas` (not while typing, and not while the page editor, dashboard, image
viewer, URL prompt or eyedropper covers the canvas or a card is open for editing, so Delete or the arrows never act on
the board under them). The
tool keys follow `Canvas`. Free single keys: everything except the tools' V H N W B C D T S R O P.

## Add a context-menu entry

In `menu.rs`, add an `AddEntry { label, icon, add }` to a section of `ADD_SECTIONS` to create something at the clicked
point, or a new inner slice for a new section (a line separates sections). An item kind's entries go in its card
file's `ADD` slice instead; `cards::ADD_ENTRIES` collects them into the last section. For one item or a selection, add
the entry to `item_menu` (Draft) or `design_layer_menu` (Design) in `menu.rs`, inside the submenu named after what
it holds (rules in `docs/design/menus-and-bars.md`).

## Snap

The move drag snaps the first dragged item with `snap::snap_item(app, item, center)` and moves the rest of the
selection by the same amount; the resize drag snaps the new size with `snap_size`. With the board's grid snapping on
(inverted by Ctrl/⌘ while dragging), the item's top-left corner lands on the grid; otherwise its edges and centre
snap to the items on screen and `overlays.rs` draws the guides. `snap_point` snaps a bare point to the grid. A
resize that keeps its aspect ratio (images, text labels, any card with Shift) tries the pulled edge of each axis
against the guides, takes the nearer snap and lets the other side follow (`drag::snap_size_keeping_aspect`).

## Search marks on cards

While the find bar or an opened result marks words (`search/highlight.rs`), the paint loop sets `Geo::marked_item` on
the cards that matched. A card marks its own words, never its chrome: `Geo::content_line_mid` for a title, a name or a
caption, and `search::paint_card_words` before painting a rich text layout (a note, a page preview, a task, a table
cell, a comment message). Lines drawn with `line_mid` (counts, times, hints) are never marked.

## Per-frame work and the board index

Anything that runs every frame over the board's items reads `app.canvas.view.index` instead of scanning
`app.doc.items`: `items_in(area)` for what is near the view, `hit` for the item under a point, `draw_order`,
`item_bounds`, `content_bounds`, `link_bounds`. The canvas refreshes it at the start of the frame and after pointer
input. A command dispatched later in the frame makes it stale: check `index.is_fresh(..)` (as `items.rs` and
`hit_at` do) before trusting indices into `doc.items`.

## Area state outside the canvas

Each app area keeps its UI state in its own `*State` struct, one field on `FrankApp` (`dashboard_ui`, `boards_ui`,
`clipboard_ui`, `page_editor_ui`, `projects_ui`, `import_ui`), and one entry the frame loop calls
(`dashboard::show`, `boards::show`, `page_editor::show`, `clipboard::handle`). Add fields to your area's struct, not
to `FrankApp`. Pick colours with `color_picker::pick(ui, &mut ColorRef, &ProjectInfo)`.

## Add an overlay

Write a `paint_*` function in `overlays.rs` and call it from `overlays::draw`, in the order it should stack. A drag
preview goes in `paint_drag`, whose match on `Drag` is exhaustive.
