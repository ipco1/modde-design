# Canvas module map

Where things live in `crates/fc-app/src/canvas/`, and the one place to touch for each common change.
Every model change still goes through `app.dispatch(Command)` (MCP parity skill): the canvas only emits commands.

| File | What it does |
|:--|:--|
| `mod.rs` | `CanvasState` (camera, drag, pen, editor buffer), `Field`, the frame order in `show`, `emit` |
| `camera.rs` | `Camera` (world ⇄ screen), scroll/zoom/middle-drag navigation, fit to board |
| `hit.rs` | Which item, link or wall slot is under a point |
| `pointer.rs` | Cursor per tool, clicks, double-clicks, right-click |
| `drag.rs` | `Drag` and its begin / update / end per kind of drag (move, marquee, resize, rotate, create, connect) |
| `create.rs` | Creating items from tools and menus (`ItemCreate`, `BoardCreate`, `PathCreate`), the pen path |
| `menu.rs` | Context menu: selection sections, then add sections |
| `links.rs` | Link geometry and drawing |
| `items.rs` | Paints items back to front through their cards, story marks, applies content sizes |
| `overlays.rs` | Selection outlines, drag previews, pen preview, empty-board hint |
| `handles.rs` | Resize / rotate / connect handles (positions shared by drawing and grabbing) |
| `editor.rs` | Inline text editor placed where the card says |
| `paint.rs` | Canvas palette, radii, fonts, `Geo` (local box → screen), card shadow |
| `cards/` | One file per item kind, implementing the `Card` trait; `cards/mod.rs` has the dispatch |
| `tests.rs` | Headless canvas tests: synthetic pointer and key events through `show` |

## Add an item kind

1. Write `cards/<kind>.rs` with a unit struct that implements `Card`. Only `paint` is required. The defaults cover
   everything else: outline radius, double-click, inline editor, connect branching, aspect lock on resize, and the
   inspector's Content section plus its text-colour and W/H rows.
2. Add `mod <kind>;` in `cards/mod.rs` and one arm in `cards::card`. The match is exhaustive, so a new `ItemKind`
   doesn't compile until it has an arm. Until the card is built, its methods call the `placeholder` helpers (every
   DR5 kind already has such a file: `page.rs`, `todo.rs`, ...; build the kind's card there).
3. If the user creates it from the canvas, add a tool or a menu entry (below), with a create function in `create.rs`
   that dispatches `ItemCreate` or the kind's own command.

## Add a tool

1. Add the variant to `Tool` and one `ToolInfo` line to `TOOLS` in `src/tool.rs` (icon, name, key, hint, group).
   The toolbar, the "More" menu (`ToolGroup::More`), the hint line and the one-key shortcut all read this table.
2. Handle it in the exhaustive `match app.tool` in `pointer.rs` (`click`, `cursor`) and `drag.rs` (`begin`).

A toolbar button that runs an action instead of picking a tool is a line in `toolbar::ACTIONS`.

## Add a keyboard shortcut

Add an `Action` variant, its arm in `run`, and a `Binding` line in `bindings()` in `src/shortcuts.rs`. Bindings
fire in list order. A `Keys::Consume` combination is hidden from text fields. `Scope::Canvas` bindings don't fire
while a text field has the keyboard.

## Add a context-menu entry

In `menu.rs`, add an `AddEntry { label, add }` to a section of `ADD_SECTIONS` to create something at the clicked
point, or a new inner slice for a new section (a line separates sections). An item kind's entries go in its card
file's `ADD` slice instead; `cards::ADD_ENTRIES` collects them into the last section. For the selection, write a
`SelectionSection` function and list it in `SELECTION_SECTIONS`.

## Add an overlay

Write a `paint_*` function in `overlays.rs` and call it from `overlays::draw`, in the order it should stack. A drag
preview goes in `paint_drag`, whose match on `Drag` is exhaustive.
