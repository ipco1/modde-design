# Context menus and floating bars

Owner request (2026-11-30): the right-click menu is "gigantic"; collapse it like Figma and Pencil. Selecting a note
or a text shows a floating property bar above it, like FigJam. The Pencil file shows every menu, bar, popover and
state (`kiroween thing.pen`, frame `07c · Context menus and floating bars`, id `eGS4e`).

Owner feedback on the first version (2026-11-30): "it's wrong, it must look like Figma", with every button, state
and screen. The look below was measured from the FigJam desktop app (board "Pruebas"): screenshots of the sticky
note, text, shape and connector bars, every popover they open, and the canvas and object menus. The rejected first
version is parked in the Pencil file as `07c-old` (`i3UXht`) until the owner confirms it can go.

## Look (measured from Figma and FigJam)

- **Always dark**, in the light and the dark theme: background `#1E1E1E`, hover `#2C2C2C`, pressed and dividers
  `#383838`, text `#FFFFFF`, shortcuts and carets `#B3B3B3`, disabled `#7A7A7A`. Pen variables `overlay/*`; the
  same values in both themes, except `overlay/border` (a 10 % white edge in dark) and `overlay/shadow`.
- **Menus** (Figma): radius 12, padding 8, rows 24 px with 11 px medium text and an 8 px side padding, the
  shortcut right-aligned in the secondary colour, no icons. Hovered row: a filled accent row with radius 4 (Figma
  uses its purple `#9747FF`; *judgment:* the app accent `#0070D6`, one accent). Separators: 8 px space, a 1 px
  line, 8 px space. A submenu opens 4 px to the right of its row, its first row level with it; when there is no
  room on the right it opens to the left.
- **Floating bars** (FigJam): 40 px high, radius 12, groups split by full-height 1 px dividers, 8 px padding and
  gap inside a group, 24 px buttons with radius 4. A colour swatch is an 18 px circle with a caret; a text style is
  a wide (136 px) dropdown with a semibold label; open dropdowns keep the hover fill. FigJam's last button (purple,
  "show author") has no counterpart in the app and is left out.
- **Popovers**: the same dark surface, radius 12, 8 px from their button; colour palettes are 24 px dots on 28 px
  cells with a 2 px accent ring on the current one, plus a rainbow "custom colour" dot. Lists use 24 px rows with a
  check and an accent fill on the current value.
- **Tooltips**: dark, 24 px, radius 4, label plus shortcut in the secondary colour, a 5 px arrow toward the button.
- **Selection** (FigJam): 1.5 px `#0D99FF` box, 10 px white corner squares, and connector dots (`#7EC8FC`, 7 px)
  18 px outside the middle of each edge. While a popover is open only the box stays.

Sources: the owner's FigJam and Figma screenshots (2026-11-30), Figma's canvas and layer menus, Pencil's menus, and
the app's current entries (`crates/fc-app/src/canvas/menu.rs` and every `menu_section`). Anything not from those is
marked *judgment*.

## Rules

1. **At most ~12 top-level rows.** Everything else goes in a submenu named after what it holds.
2. **The menu depends on what was clicked**: empty canvas, one item, several items, a layer in Design, a layer or a
   keyframe in Motion. Entries that don't apply are hidden, not greyed out. Greyed out only when the entry applies
   but can't run now (Paste with an empty clipboard), with a tooltip that says why.
3. **Order, top to bottom** (Figma's): clipboard · create or insert · structure (order, group, move) · the kind's own
   actions · view · lock, delete. Lines separate groups; no group has one row unless it is Delete.
4. **Every row keeps its shortcut on the right.** Submenus open on hover after 150 ms, or with → and Enter.
5. **Nothing loses its action.** Every row below is an entry that exists today (or a Design/Motion spec function); the
   change is where it lives. MCP parity is unchanged: the rows emit the same Commands.
6. **Floating bar on selection** (FigJam): one item or a same-kind selection shows a bar 8 px above the selection's
   top edge, centred, flipped below when there is no room. It shows the most-used properties of that kind; the
   inspector keeps the full set. The bar hides while dragging, resizing or panning, and during text editing it turns
   into the text format bar (the one the app has today).

## Draft · empty canvas (today ~40 rows → 11)

| Row | Holds (today's entries) |
|:--|:--|
| Paste `Ctrl+V` | Paste |
| Paste special › | Paste synced copy, Paste style (only with something copied) |
| — | |
| Add › | New note `N`, New text `T`, New wall `W`, New board `B`, New folder · — · Page, Link, Image or file…, Upload placeholder, Image bank… · — · To-do list, Table, Kanban, Ticket · — · Sketch, Swatch, Font card, Comment, Zone frame, Free wall, Scene, Guide |
| Select all `Ctrl+A` | Select all |
| — | |
| View › | Show grid ✓, Snap to grid ✓, Show minimap ✓, Double-click adds a note ✓ |
| Board background › | Default, colour picker |
| Present › | Present board, Present zones as slides, Lock editing / Unlock editing |
| — | |
| Link a design space… | Link a design space (only when the board has none) |
| Board settings… | Board settings |
| Templates… | Templates |

Moved out of the canvas menu: Preferences (app menu). *Judgment:* FigJam keeps preferences out of the canvas menu.

## Draft · one item (today ~25 + 40 rows → 13)

| Row | Holds |
|:--|:--|
| Open / Edit text / Open page | the item's primary action (board card, note, page) |
| — | |
| Cut `Ctrl+X` · Copy `Ctrl+C` · Paste `Ctrl+V` · Duplicate `Ctrl+D` | same |
| Copy/paste as › | Synced copy, Break sync, Paste style, Copy link, Copy as SVG |
| — | |
| Bring to front `]` · Send to back `[` | Bring to front, Send to back |
| Order › | Bring forward `Ctrl+Shift+↑`, Send backward `Ctrl+Shift+↓` |
| Arrange › | Align ›, Layout ›, Same size, Swap, Wrap in wall, Avoid overlaps, Add next, Add next with arrow |
| Connect › · Convert to › | Connect, Disconnect · Convert to |
| Move to board › | Move to board, Send to Unsorted tray |
| Select › | Every {kind}, Label: {name}, Cards in the wall, Everything |
| *{Kind}* › | the kind's own section, named after it: **Image ›** (View large, Crop…, Add caption, Replace…, Download original…, Copy file path, Open gallery, Stack, Unstack, Extract palette) · **Video ›** (Pause, Speed, Replace file…, Save a copy…, Play in mini player) · **Link ›** (Refresh preview) · **Note ›** (Turn into a page) · **Board ›** (Change icon…, Board settings…, Copy link) · **Free wall ›** · **Table / Kanban** (their own menus stay on the cell or column) |
| — | |
| Search › · Export › · Present selection | Describe for search… · Export selection · Present selection |
| — | |
| Lock `Ctrl+Shift+L` · Delete `Del` | same |
| *(note)* | Created by / changed by |

## Draft · several items

Same as one item, without the primary action and the kind submenu (shown only when every item is the same kind),
plus **Group in a free wall** and **Wrap in wall** at the top level of Arrange.

## Design · empty canvas (Figma) → 7

Paste `Ctrl+V`, Paste here · — · Select all `Ctrl+A` · — · Show/hide UI `Ctrl+\`, Rulers `Shift+R`, Layout guides ›
· — · Variables… *(judgment)*.

## Design · layer (owner's Figma screenshot)

Copy `Ctrl+C`, Paste here, Paste to replace `Ctrl+Shift+R`, Copy/paste as › (Copy as SVG, Copy as PNG, Copy
properties, Paste properties) · **Send to Draft** (MO28.1), **Add motion ›** (Position, Scale, Rotation, Opacity,
More ›, Apply animation style…) · — · Move to page ›, Bring to front `]`, Send to back `[` · — · Group selection
`Ctrl+G`, Frame selection `Ctrl+Alt+G`, Ungroup `Ctrl+Shift+G`, Flatten, Outline stroke, Use as mask · — · Add auto
layout `Shift+A`, Create component `Ctrl+Alt+K` · — · Show/hide `Ctrl+Shift+H`, Lock/unlock `Ctrl+Shift+L` · — ·
Flip horizontal `Shift+H`, Flip vertical `Shift+V` · Delete.

Rows that don't apply hide (Ungroup without a group, Flatten on a frame).

## Motion

- **Layer bar or row** (MO8): Copy, Paste, Duplicate `Ctrl+D` · — · Trim in at playhead `Alt+[`, Trim out `Alt+]`,
  Split layer `Ctrl+Shift+D` · Sequence layers…, Stagger… · — · Precompose `Ctrl+Shift+C`, Parent ›, Track matte ›,
  Motion blur ✓ · — · Send to Draft · — · Delete.
- **Keyframe** (MO10, MO11): Easing › (Linear, Ease in `Shift+F9`, Ease out `Ctrl+Shift+F9`, Easy ease `F9`, Hold
  `Ctrl+Alt+H`, Custom…), Interpolation…, Velocity… · — · Copy, Paste, Reverse · Select keys at this time · — ·
  Delete.
- **Composition in the browser**: Open, Duplicate, Rename · Add to render queue `Ctrl+M`, Send to Draft · Delete.

## Floating bars on selection

Each bar is built from the same parts: `BarButton`, `BarMenuButton` (icon + caret), `BarColor`, `BarTextMenu`
("Aa" + caret), `BarSelect` (wide dropdown), `BarField` (number) and `BarDivider`. Groups are split by dividers
(`|` below). The text style list replaces FigJam's Small/Medium/Large with the app's own blocks (Small, Body,
Heading 3/2/1, from `richtext::tree`); the font list is FigJam's four styles (*judgment:* Sans, Serif, Mono, Hand).

| Selection | Bar |
|:--|:--|
| Note | Colour ▾ \| Aa ▾ \| Text style ▾ \| Bold, Strike, Link, List ▾ \| Align ▾ \| ⋯ (Turn into a page, Copy link, Convert to ›, Lock, Delete) |
| Text / heading | same as the note; the colour popover is text colour + highlight |
| Shape (empty) | Shape ▾ \| Fill ▾, Stroke ▾ (FigJam) |
| Shape with text | Shape ▾ \| Fill ▾, Stroke ▾ \| Aa ▾ \| Text style ▾ \| Bold, Strike, Link, List ▾ \| Align ▾ |
| Image | Crop, Replace, Caption, View large, Download \| ⋯ (Open gallery, Stack, Extract palette, Copy file path, Lock, Delete) |
| Line / connector | Colour ▾ \| Width ▾, Dash ▾ \| Start ▾, End ▾ \| Route ▾ \| Add label |
| Video / audio | Play/pause \| Speed ▾ \| Volume \| Replace \| ⋯ |
| Board card | Icon ▾, Colour ▾ \| Open, Settings |
| Several items | Colour ▾ (mixed) \| Align and distribute ▾, Layout ▾ \| Wrap in wall \| ⋯ |
| Design text | Family ▾, Weight ▾, Size field \| Colour ▾ \| Align ▾, Line height ▾ *(judgment: Figma has no bar; the owner asked for Design too)* |
| Design frame | Fill ▾ \| Auto layout, Create component \| Send to Draft, Add motion ▾ |
| Locked item | Unlock only |

**Button states:** rest, hover, pressed, on (a toggle like Bold is set), mixed (the selection disagrees; *judgment:*
the accent at 30 %, FigJam shows nothing), disabled, open (its popover is showing). **Popovers:** note colour,
text colour + highlight, fill, stroke, shape, font style, text style, list, align, line width, dash, line ends,
route, speed, align and distribute, layout, board icon, font weight.

## Screens (Pencil `07c` section 9, light and dark)

X-01 empty-canvas menu with Add open · X-02 image menu with Image open · X-03 note bar with the colour palette ·
X-04 image bar with a tooltip · X-05 several items with Align and distribute · X-06 Design layer menu with Add
motion · X-07 Motion keyframe menu with Easing opening to the left · X-08 Design text bar · X-09 heading bar
flipped below with the text style list. Sections 6 to 8 show every bar state and every menu with its submenus.
