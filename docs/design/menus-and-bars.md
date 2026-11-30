# Context menus and floating bars

Owner request (2026-11-30): the right-click menu is "gigantic"; collapse it like Figma and Pencil. Selecting a note
or a text shows a floating property bar above it, like FigJam. The Pencil file shows every menu, bar, popover and
state (`kiroween thing.pen`, frame `07c · Menús y barras flotantes`).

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

Each bar is built from the same buttons (`FloatingBar/Button`, `/Dropdown`, `/Color`, `/Size`). *Judgment:* the
bars follow the theme (`bg/elevated`: light in the light theme, dark in the dark one), like the existing
`TextFormatBar`. The owner's FigJam reference is always dark; option B is a dark bar in both themes.

| Selection | Bar |
|:--|:--|
| Note | Colour ▾ · Font ▾ · Size ▾ (Small, Medium, Large, Extra large) · Bold, Strike, Link · List ▾ · Align ▾ · ⋯ |
| Text / heading | Colour ▾ · Font ▾ · Size (number ▾) · Bold, Strike, Link · List ▾ · Align ▾ · ⋯ |
| Image | Crop · Replace · Caption · View large · Download · ⋯ (Stack, Extract palette) |
| Shape (rect, ellipse) | Fill ▾ · Stroke ▾ · Stroke width ▾ · Corner radius ▾ · Text colour ▾ · ⋯ |
| Line / connector | Colour ▾ · Width ▾ · Dash ▾ · Start ▾ · End ▾ · Route ▾ (straight, curved, elbow) · Label |
| Video / audio | Play/pause · Speed ▾ · Volume · Replace · ⋯ |
| Board card | Icon ▾ · Colour ▾ · Open · Settings |
| Several items | Align ▾ · Distribute ▾ · Layout ▾ · Wrap in wall · Colour ▾ (mixed) · ⋯ |
| Design text | Font ▾ · Weight ▾ · Size ▾ · Colour ▾ · Align ▾ · Line height *(judgment: Figma has no bar; the owner asked for Design too)* |
| Design frame | Fill ▾ · Auto layout · Component · Send to Draft · Add motion ▾ |

**Button states:** default, hover, pressed, on (a toggle like Bold is set), mixed (the selection disagrees),
disabled, open (its dropdown is showing). **Popovers:** colour palette, font list, size list, list styles, align,
line dash/ends/route, layout.
