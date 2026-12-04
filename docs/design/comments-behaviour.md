# Comments: behaviour spec (owner, 2026-12-04)

Source: the owner's "Comportamiento de los comentarios" (QA v0.1.5, second list, item that only said "Debe"),
written out in full on 2026-12-04, with the screenshot `docs/design/comments/owner-popover.png` (Figma's open
thread). Kit: `52 · Collaboration` (`CrUcg`), section `4 · Comments, notifications and activity` (`gDakf`) and the
part `Collab/CommentItem` (`krNtG`). This file is the owner's text in English, what the app has today, the gaps,
and the decisions taken to close them. Decisions marked **(lead)** are the lead's judgment and are flagged to the
owner.

## 1. The owner's behaviour

### 1.1 Mode and global visibility
- **Comment mode:** `C`, or the balloon icon in the toolbar. The cursor becomes a pin ready to place.
- **Hide / show all:** `Shift+C` hides or shows every pin on the canvas at once.
- **Side panel:** in comment mode the right panel becomes the list of every thread of the page, with filters by
  state (Open / Resolved), search by text or person, and sorting (Newest / Unread).

### 1.2 States on the canvas
| State | Look | Behaviour |
|:--|:--|:--|
| Minimized (pin) | A drop/balloon with the author's avatar or initial. A highlighted ring means active or unread. | Fixed size on screen at any zoom. Pins close together when zoomed out group into a numbered cluster. |
| Hover (preview) | Over a closed pin, a compact card grows smoothly: name, date, the first lines of the message. | Read without clicking or taking focus. Pointer out: back to the pin. |
| Open (popover) | A floating card next to the pin (the screenshot), raised fill, shadow, above every canvas item. | Opens on a pin click or from the panel. One open thread at a time; opening another, clicking outside or Esc minimizes it. |

### 1.3 The open popover
- **Header:** "Comment" (or the thread's number/state). Check (✓) resolves the whole thread: the popover closes and
  the pin leaves the canvas (it moves to Resolved in the panel, where it can be reopened). Menu (•••): Copy link,
  Mark as unread, Delete thread (only the author of the first message or the file's admins). Close (✕): back to the
  pin, nothing resolved or deleted.
- **Body:** the first message and every reply, oldest first, scrolling inside when long. On hover over one's own
  message, its own menu (•••): Edit (shows "(edited)" once saved) and Delete (deleting the first message deletes the
  thread). Emoji reactions on every message.
- **Reply box:** "Reply", with `@` mentions (they notify the person), an emoji picker and a send button (↑ or Enter;
  Shift+Enter is a new line).

### 1.4 Placing and moving
- **Point or area:** a click pins an exact (x, y); click and drag draws a rectangle (a whole region).
- **Frames:** a comment placed inside a frame or component is tied to it in its coordinates, and moves with it. On
  empty canvas it stays at absolute canvas coordinates.
- **Moving:** any minimized pin can be dragged to another place.

## 2. What the app has today (main, 2026-12-04)

| Piece | Today | File |
|:--|:--|:--|
| Thread model | A thread is a comment **card** (`ItemKind::Comment(CommentThread)`): free on the board, or anchored to an item and stacked beside it (`ANCHOR_GAP`), optionally about words (`TextQuote`), a place (`Spot`, fraction of the item) or a moment (`TimeAnchor`) | `fc-core/src/kinds/comment.rs` + `comment/` |
| Messages | author stamp, edit (`edited_at_ms`), delete (own only), reactions (12 emoji max), images (4) | same |
| Read marks | local, per person (`view_state::CommentRead`) | `fc-core/src/view_state.rs`, `comment/inbox.rs` |
| Pins | count pin on an item's corner, small spot pin, clusters below `CLUSTER_BELOW_ZOOM`, accent when unread | `fc-app/src/canvas/comment_pins.rs`, `comment_marks.rs` |
| Panel | All / Unread / Mine / Resolved tabs, board or whole project, the selected thread under the list | `fc-app/src/canvas/comments_panel.rs` |
| Hide | View menu "Show comments" (`view_set comments_hidden`) | `canvas/view_menu.rs` |
| Tool | C arms the comment tool in Design only (C is Line in Draft) | `tool.rs`, `toolbar.rs` |
| MCP | `comment_start`, `_add`, `_edit`, `_delete`, `_resolve`, `_anchor`, `_react`, `_attach`, `_read`, `_list` | `fc-mcp/src/tools/comment.rs` |
| Motion | timed comments in the viewer and ruler | `fc-app/src/motion/comments.rs` |

## 3. Gaps and decisions

| # | Owner's behaviour | Gap | Decision |
|:--|:--|:--|:--|
| K1 | Pin with avatar, ring when unread/active | Pins are count circles on an item corner | New pin look: balloon with the author's avatar/initial (people colour), ring = unread or open. One pin per thread at its place; the corner count pin stays only for Draft comment cards (K14). |
| K2 | Fixed screen size, clusters | Done for count pins | Keep; apply to the new pins. |
| K3 | Hover preview | Tooltip only | Compact card (name, time, 2–3 lines), grown in place over 120 ms, none with reduced motion. |
| K4 | Popover, one at a time | Thread card or panel | Popover anchored to the pin (right of it, flipped to stay on screen), above canvas items, below app menus. Esc / click outside / opening another minimizes. |
| K5 | Header ✓ ••• ✕ | Resolve in the panel | As the owner's screenshot. Resolve closes it and hides the pin. ••• Copy link, Mark as unread, Delete thread. |
| K6 | Mark as unread | Read marks only go forward | New: `comment_read` gains "unread" (moves the person's mark before the last message). Local view state, as read. |
| K7 | Delete thread: first author or admins | Only per-message delete; deleting the first message keeps the rest | New `CommentCommand::DeleteThread` (and deleting the first message deletes the thread). Allowed for the first message's author; **(lead)** "admins" needs access roles, which come with `collab/v1` (not merged): until then the project owner (the local person of a local project) counts as admin. |
| K8 | Per-message ••• Edit / Delete, "(edited)" | Edit by double-click, no label | Menu on hover of one's own message; "(edited)" after the time. |
| K9 | Reactions | Done | Keep, in the popover. |
| K10 | Reply: @, emoji picker, ↑, Enter / Shift+Enter | Reply row on the card, @ works in rich text | Reply box as the screenshot with the emoji button and ↑. Mentions use the existing `@` completion; notification through the existing notifications (bell). |
| K11 | Point or area | Spot is a point on an item | New optional `area` on the thread: a rectangle. Free threads: in world units. Anchored threads: as fractions of the item (like `Spot`). The pin sits on the area's top-left corner; the area draws as a thin outline while the thread is hovered or open. |
| K12 | Tied to a frame, else absolute | Anchored threads stack beside their item | A thread placed with the comment tool inside a frame (Design frame, component, Draft board item that contains it: the topmost frame under the point) anchors to it with a `Spot` (and `area`), so it moves with it; on empty canvas it is free at world coordinates. These pin threads do **not** stack beside the item: `follow_anchors` leaves them where their spot says. |
| K13 | Drag a minimized pin | No | Drag a pin: one command (`comment_anchor` with the new target and spot, or a free position), one undo. Dropped inside a frame, it ties to that frame; outside, it frees itself. |
| K14 | (Draft's comment cards) | The Milanote-style comment card (DR5.18) | **(lead)** Kept: a comment card made from Draft's Add menu stays a card. A thread made with the comment tool is a **pin thread** (new field, `presentation: Pin`), drawn as a pin and a popover, never as a card. Old files load as cards. |
| K15 | C and the balloon icon | C arms the tool in Design; Draft's C is Line | **(lead)** Design and Motion: C. Draft keeps C for Line (owner's earlier binding) and gets the balloon icon in the toolbar; the shortcut is customizable. Flagged to the owner. |
| K16 | Shift+C hides/shows all | View menu only | Shift+C toggles `comments_hidden` (view state, `view_set` already covers MCP). |
| K17 | Panel in comment mode | Panel opened from the View menu, tabs All / Unread / Mine / Resolved | In comment mode the right panel (Design inspector, Draft inspector) shows the comments list in its place; leaving the mode gives the panel back. Filters Open / Resolved, a search field (text and person), sort Newest / Unread. **(lead)** The Mine tab stays as a person filter in search (`@me`). `comment_list` gains `query` and `sort`. |
| K18 | Motion | Timed comments in the viewer | Same pin and popover in Motion's viewer, tied to the frame and the moment (`TimeAnchor`). |

## 4. Model and MCP (core track)

All additive; old files load unchanged (serde defaults), saved meaning unchanged for old threads.

- `CommentThread::presentation: Presentation` (`Card` default, `Pin`). `comment_start` gains `presentation` and an
  optional free `at` (world point) when there is no `anchor`; a Pin thread has no card size of its own (its
  transform is the pin's place, size zero or a token size, decided by the core track and documented).
- `CommentThread::area: Option<Area>`: free (world rect) or on the anchor (fractions, as `Spot`). Checked: finite,
  positive size, inside the item for fractions.
- `follow_anchors`: Pin threads follow their anchor's spot (no stacking).
- `CommentCommand::DeleteThread { board, thread }`: first author only (K7). `CommentDelete` of the first message
  deletes the thread.
- `CommentCommand::Move { board, thread, to: Free(V2) | Anchored { item, spot } }` or `comment_anchor` extended, one
  undo step (K13). The core track picks one and says why.
- `comment_read` gains `unread: bool` (K6). `comment_list` gains `query` (text or person name, `@me`) and `sort`
  (`newest`, `unread`), and the `open` filter.
- Every new action: Command, `apply` arm, core test, MCP tool or field, tools/list budget kept (shorten docs first).

## 5. Kit (Pencil track)

In `modde ui.pen`, `52 · Collaboration` → `1 · Components` (`gFwQp`), next to `Collab/CommentItem`, build without
touching the owner's frames: `Collab/CommentPin` (default, unread ring, open, hover, resolved hidden, cluster with a
number), `Collab/CommentPreview` (hover card), `Collab/CommentPopover` (the screenshot: header ✓ ••• ✕, messages
with avatar, name, time, reaction and ••• on hover, "(edited)", reply box with emoji and ↑; menus for the thread
••• and the message •••), `Collab/CommentArea` (the area outline), and the comment-mode panel (Open / Resolved
segments, search, sort). Then one screen in section 4: Design with pins, a hover preview, an open popover and the
panel in comment mode, light and dark. Menus and popovers are dark in both themes (`docs/design/menus-and-bars.md`).
Every string English, Phosphor icons, 4 px grid, tokens from the existing variables.

## 6. Acceptance (headless tests and a person)

1. C (Design) / balloon (Draft) arms comment mode; the panel turns into the list; Esc leaves.
2. Click on empty canvas: a free pin at that world point; inside a frame: tied to the frame; moving the frame moves
   the pin; resizing keeps it at the same fraction.
3. Click and drag: an area thread; its outline shows on hover and open.
4. Hover a pin: preview with name, time, first lines; no focus taken.
5. Click: popover; a second pin's click swaps; Esc / outside closes; only one open.
6. ✓ resolves and hides the pin; Resolved in the panel reopens it.
7. ••• Copy link, Mark as unread (the pin's ring comes back), Delete thread (refused for someone else's thread).
8. Own message ••• Edit → "(edited)"; Delete; deleting the first message deletes the thread.
9. Reply with Enter, Shift+Enter new line, ↑ button, @ mention completes and notifies.
10. Shift+C hides and shows every pin.
11. Zoomed out, near pins cluster with a number; a cluster click zooms in.
12. Drag a pin from one frame to another and to empty canvas; one undo each.
13. 200 pin threads on a board of 1 000 items: pins and clusters cost no more than today's count pins (only the
    view's pins are visited; the pin list is rebuilt per board revision).
14. Every action above also works through MCP (`comment_*`), with a test in `fc-mcp/tests`.
15. Old files with comment cards open and look the same.

## 7. The kit, as built (2026-12-04)

In `modde ui.pen`, `52 · Collaboration` (`CrUcg`). New rows at the end of `1 · Components` (`gFwQp`):
`Parts 4` (`paaav`) pin, preview, area; `Parts 5` (`CSPSL`) icon button, reaction, message, reply, popover;
`Parts 6` (`NqKk7`) thread, message, sort and mention menus; `Parts 7` (`fZgWB`) row and panel; `Parts 8`
(`vdvKt`) popover examples. Screen `Design/Comment mode` in `gDakf` → `Panels 3` (`EeODA`): light `BJ73N`, dark
`ZEFQz`. All sample names and messages are invented.

| Component | Id | Variants |
|:--|:--|:--|
| `Collab/CommentPin` | `jGrBX` | `state`: default, unread, open, hover, cluster |
| `Collab/CommentPreview` | `kYDGE` | `replies`: none, some |
| `Collab/CommentArea` | `cIFFz` | `state`: hover, open |
| `Collab/CommentIconButton` | `uY6rE` | `state`: default, hover, pressed, disabled |
| `Collab/CommentReaction` | `y9Czi` | `state`: default, mine, add |
| `Collab/CommentMessage` | `Z1O1zY` | `state` rest/hover × `edited` no/yes |
| `Collab/CommentReply` | `OxO8A` | `state`: empty, typing, mention |
| `Collab/CommentPopover` | `FGK55` | `state`: single, thread, long, resolved |
| `Collab/CommentThreadMenu` | `c13eS` | `thread`: own, other (Delete thread disabled) |
| `Collab/CommentMessageMenu` | `LgqYz` | Edit, Delete |
| `Collab/CommentSortMenu` | `J1i5e` | Newest, Unread |
| `Collab/CommentMention` | `gYWJd` | — |
| `Collab/CommentRow` | `a511V` | `state`: hover, hover-unread (others reuse `Collab/CommentItem` `krNtG`) |
| `Collab/CommentsPanel` | `D5Ihqn` | `state`: open, resolved, empty |

Sizes the app copies:
- **Pin:** 32×32 at every zoom, radius `[16,16,16,0]`, its bottom-left corner is the anchor point; avatar 24,
  padding 4. Default 1 px `border/default`; unread 2 px accent ring and a 10 px accent dot at (24, −3) with a 2 px
  `bg/panel` edge; open accent fill; hover 2 px `border/strong` and the lg shadow; cluster a 32 circle in
  `overlay/bg`, 2 px `bg/panel` edge, count 12 semibold.
- **Preview:** 240 wide, radius 12, padding 12, gap 8; avatar 24, name 12 semibold, time 11, body 12 up to 3 lines,
  replies 11. Dark (`overlay/*`).
- **Area:** `accent/subtle` fill, 1 px accent outline on hover, 2 px open, radius 2; the pin's tail on its top-left.
- **Popover:** 320 wide, radius 12, 1 px `overlay/border`, shadow y5 blur 17 + y2 blur 7, dark in both themes.
  Header 40 high, padding `[0,8,0,16]`, title 13 semibold, three 24 px buttons (16 px icons `check`,
  `dots-three`, `x`), gap 2. Message padding `[8,16]`, gap 8, avatar 24, name 12 semibold, time and "(edited)" 11;
  react (`smiley`) and ••• show on hover, ••• only on one's own messages. Reaction chip 22 high, padding `[0,8]`.
  Reply footer padding 12, box padding `[8,12]`, radius 8, `overlay/field`, gap 8, tool row 24 (`smiley`, `at`);
  send a 24 circle, accent with a white `arrow-up` when there is text, a bare `overlay/text-disabled` arrow when
  empty. Body clipped at 232 px with a 4 px scrollbar. A resolved thread's popover says "Resolved" and its first
  button reopens (`arrow-counter-clockwise`).
- **Menus:** radius 12, padding 8, 1 px border, rows 24, text 11 medium (kit `MenuItem`); widths thread 200, message
  160, sort 140, mention 240.
- **Panel:** 320 wide (wider than the 240 Design inspector: in comment mode the panel takes 320), header 44 with
  `eye-slash` (Shift+C) and `x`, controls padding 12 gap 8, segments "Open · N" / "Resolved · N", search field and a
  96 px sort select, list padding `[0,8,8,8]` gap 2; empty state "No open comments" / "Press C, then click the
  canvas to start a thread."
- **Not in the kit:** a balloon button in `Toolbar/Design` and Draft's toolbar (use Phosphor `chat-circle` in the
  existing toolbar button style); the disabled Delete thread tooltip "Only the author can delete this thread";
  danger rows are white as the kit's `MenuItem/danger`.

## 8. The core API, as built (branch `comments/v2`, 712a1778)

`fc_core::kinds::comment`:
- `Presentation { Card (default, never written), Pin }` on `CommentThread::presentation`; `is_pin()`.
- A pin's item transform: `pos` is the pin's tip (world), `size` is `PIN_SIZE` (1×1). `follow_anchors` keeps an
  anchored pin on its spot and a free area pin on its area's corner; pins never stack. `adopt_by_geometry` skips
  pins, so a pin is never a frame's child.
- `CommentThread::area: Option<Area { x, y, width, height }>`: fractions of the anchor, or world units when free.
  `Area::corners(Option<&Transform>)` gives the outline, `top_left_spot()` the pin corner. An anchored thread's
  `spot` equals its area's top-left.
- `CommentStart`: `item: Option<Id>`, `presentation`, `at: Option<V2>`, `area`. Pin on an item: `spot` or `area`;
  free pin: `at` or `area`; no `quote` on pins.
- `CommentMove { board, item, to: PinTarget::Free { at } | PinTarget::Anchored { item, spot } }`: one undo step;
  an area keeps its size (refused if it doesn't fit the new item); cards refused.
- `CommentDeleteThread { board, item }`: first message's author only (no roles on main). Deleting a pin's first
  message deletes the thread. Deletion is not through the trash; undo restores it.
- `container_at(doc, BoardKind, point) -> Option<Id>`: the topmost visible frame under a point (Design: frames,
  sections, components, instances; Draft: also walls and free walls; never zones, hidden items, slices, instance
  parts), exact turned box.
- `inbox`: `ThreadQuery { text, sort, people, .. }` (`text` case-insensitive, `@name` people, `@me` yours or
  mentioning you), `ThreadSort { Board, Newest, Unread }`, `ThreadSummary { presentation, area, at, .. }`,
  `CommentsRead.unread`; `view_state::PersonView::mark_comment_unread`.
- Still counting pins too: `open_counts`, `pin_info`, `open_spots` (the corner count pins of K14 must filter on
  `presentation == Card`).

MCP: `comment_move`, `comment_delete_thread`; `comment_start` (`presentation`, `at`, `area`, optional `item`),
`comment_read` (`unread`), `comment_list` (`query`, `sort`).
