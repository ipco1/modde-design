# Track 4: text, multi-edit, comments (E12.1, B5.1, I3.7, I3.12)

Written without cargo (owner's rule for this run). Nothing here was compiled or run: the lead's one clippy and one
`test --workspace` is the first check. All four rows are built end to end; what each row leaves open is listed.

## E12.1 Mixed styles in one layer: per-span font family and letter spacing

Two new span attributes in the rich-text dialect, next to `size` and `weight`:
`[word]{family="Playfair Display" spacing=-5}` (quotes when the name has spaces; spacing is whole percent of the span's
own size, −50 to 200, the same range as a label's). Agents set them through the existing `design_apply` `rich_text`
(no new tool: the markup is the contract; the `rich_text` docs in `design_tree.rs` and `spec.rs` now say so).

- Core model: `SpanStyle::font_family: Option<String>`, `letter_spacing: Option<i16>` (`richtext/tree.rs`,
  `clean_span_family` keeps a name writable: no `"`, `}`, backslash, control character, at most 64 bytes).
  `has_font_override` covers them, so code export, SVG, `design_tree::text::is_styled` and `trim_plain_edges` follow.
- Parse and write: `inline.rs` (`parse_attributes`, quote-aware `attribute_words`, `signed_in`), `serialize.rs`
  (`Attributes<'a>` is no longer owned data; order is `color highlight size weight family spacing`).
- Editing: `span_edit::set_font_family`, `set_letter_spacing`, `family_and_spacing_at`; `set_font` and the rewrite of an
  existing span now share `set_attribute`/`rewrite_exact_span`, so one `[x]{...}` span takes all four settings.
- Measuring: `text_metrics::Run` has `family` and `letter_spacing`; `design_tree/text.rs` `run_of`/`StyledPiece` carry
  them, so the label's box grows with them (width and wrapping use the span's family and spacing).
- SVG: `write_piece` writes `font-family` and `letter-spacing` on the span's `<tspan>`.
- Code export: `export/code/structure.rs` `span_html` adds `font-family:'…'` and `letter-spacing:…em` to the span's
  `style` (one small edit in track 2's area; the family is single-quoted inside the double-quoted attribute).
- Canvas: `richtext/look.rs` `apply_span_font` (spacing always; family through `Typesetting::span_faces`),
  `canvas/cards/text.rs` resolves the faces of the families a label's words use (`typefaces::resolve_family` /
  `cached_family`, the old `resolve`/`cached` call them), `design/missing_fonts.rs` and `fc-fonts` `usage.rs` count a
  span's family as a use of that family (missing-font list, embedding).
- Format bar (`canvas/format_bar.rs`): two more dropdown buttons, "Font" (bundled families, then the project's fonts,
  "Default" clears) and "Spacing" (−5 … 50 %, "Default" clears), same lists as size and weight.
- Tests written: `inline.rs` (attributes, bad values, quote-aware split), `serialize.rs` (round trip, fuzz now
  draws family and spacing), `span_edit.rs` (set, rewrite in place, clear, refuse bad names, read at the caret),
  `richtext/mod.rs` (`span_families`), `export/svg.rs`, `export/code/structure/tests.rs`,
  `design_tree/rich_text_tests.rs` (a Geist Mono word and a spaced word make the label wider and read back),
  `fc-fonts/usage.rs`, `format_bar.rs` (family list), MCP `design_rich_text.rs` (build, read back, `export_svg`).
- Left: a span can't change the family in a Geist Mono label (that label draws as the monospace line, as for size);
  a family in a Draft note or a heading with no typeface only draws once its faces are loaded by a Design label (the
  Draft card only resolves families for text labels).

## B5.1 Edit many layers at once: gradients, effects, per-side stroke

`inspector/design/bulk/style.rs` (new), wired in `bulk.rs`: three sections for a multi-selection.

- **Fills** (all layers take fill layers): the layers' own fill lists when they are all equal show with the same rows as
  one layer (`fill_list`: kind, opacity, eye, order, gradient bar, stops); a change replaces the list of every layer.
  When the lists differ the section says "Mixed" and offers "Remove all fills"; "+" adds a solid or a gradient on top of
  every layer's own list either way.
- **Effects** (all layers take effects): the same, with `effect_rows` (drop and inner shadow, layer and background blur).
- **Stroke width** (all layers are rectangles or frames): "All sides" and Top, Right, Bottom, Left, each showing the
  shared value or "Mixed", expressions (`Mixed+1`) as the other bulk fields. A side edit sends each layer its four
  widths, so the other sides keep what they have (also on a layer whose border had one width everywhere).
- Refactor for reuse (same behaviour): `design_paint/fills.rs` `fill_list` and `new_fill_choices` (the single-layer
  `extra_fills` calls them), `PaintVariables`, `NEW_BLUR` and `effect_rows` made visible to `inspector`.
- Every commit is one `design_apply` with an update per layer (`fills`, `effects`, `stroke_widths` of `NodeProps`), one
  undo step: that call is also the MCP route (it already existed), tested in `fc-mcp/tests/design_bulk_tools.rs`.
- Tests written: `bulk/style_tests.rs` (shared vs mixed, replace, append, per-side keeps the others, one undo step,
  refusals) and the MCP test above.
- Left: image fills are not offered for a selection (the single-layer list offers them from the board's images);
  per-kind fields beyond these (polygon corners, vector) stay single-layer.

## I3.7 Comment list across the project

- Core: `kinds/comment/inbox.rs` `ProjectThread` (a thread plus its board and board name, serialised flat),
  `project_boards`, `list_project_threads`, `list_threads_of_boards`.
- App: the comments panel has a "This board" / "Whole project" switch. A row shows its board ("Footer · On Hero shot");
  a click on a row of another board opens that board and centres the card; the details, Copy link, Resolve and
  reactions work on the thread's own board; "Mark all as read" covers every board that has a thread. The project list is
  read again every second while the panel is open (an agent can comment on a board that is not open).
  `PanelState::selected` and `Action::Open` now carry the board too (`comments_panel/tests.rs` updated).
- MCP: `comment_list` takes `scope: "board" | "project"` (default board). With `project`, `threads` hold `board` and
  `board_name`, the `filter` works across boards and `item` is refused (an item id is only unique inside its board).
  Live mode reads each board from the running app.
- Tests written: core `inbox/tests.rs` (two), `comments_panel/tests.rs` (project list, open on another board, mark all),
  MCP `page_comment.rs`.

## I3.12 Notifications bell

- `reminders/history.rs` (new): `History` keeps every notice of the run (100 newest), each unread until opened or
  dismissed on its corner card, opened from the list, or "Mark all as read". `bell` is the top bar's bell (now enabled,
  with a dot while anything is unread); its list is a dark popover (`overlay::menu_frame`/`menu_style`) with the rows
  icon, kind and time, title, detail; Escape or a click outside closes it. In a compact window the "⋮" menu's
  Notifications row (no longer "Soon", with the unread count) opens the same list under the window's top-right corner.
- Notices: agents' replies (`comment_add`) and resolved threads (`comment_resolve`, a quote of the thread's first
  message) are kinds of their own (`NoticeKind::Replied`, `Resolved`; replies used to show as "Comment"); mentions,
  new threads, assignments, finished turns and task reminders are in the list as they were. All still follow the
  Settings › Notifications switches. Refactor: `describe` gives a notice's kind label, detail and icon to the corner card
  and the list.
- Tests written: `reminders/history.rs` (unread, matching, cap, closed and open without a click), `reminders.rs`
  (a reply and a resolved thread, dismissing reads, a task reminder is in the list). The old test of a reply now expects
  `Replied`.
- MCP parity: the list is the app's own view of what agents just did, so it is **UI-only** (no tool). Agents read the same
  facts with `comment_list` (`scope: "project"`, `filter: "unread"`) and the operation log. Inventory row for
  `mcp-parity/SKILL.md`: "Notifications list (bell) | UI-only: view of this run's notices | UI-only".
- Left: other people's notices need a server (out, as agreed); the list is not saved between runs (`ponytail:` in
  `history.rs`).

## ponytails (invented or cut corners)

- `format_bar.rs`: the font and spacing choices of the bar are my pick (the kit's bar has neither).
- `look.rs`/`text.rs`: span families load at the label's weight; a bold span uses the family's bolder face.
- `history.rs`: session-only list; `comments_panel.rs`: one-second poll for the project list.
- `bulk/style.rs`: "Mixed" fill or effect lists can only be cleared or added to, not edited in place.

## Requests for the lead

- `mcp-parity/SKILL.md` inventory rows: `comment_list` scope `project` (done), per-span family and spacing through
  `design_apply` `rich_text` (done), bulk fills/effects/sides through `design_apply` (done), notifications list UI-only.
- Compile watch-list (never compiled): `Attributes<'a>` in `serialize.rs` (the `run_end` closures compare two
  lifetimes); `look.rs` `own_faces` closure with `typesetting?`; `style.rs` imports from `design_paint`
  (`pub(super)` re-exports); `comments_panel.rs` `refresh` (`is_stale` closure then `state.list = …`); `history.rs`
  `show_list` borrows; `reminders.rs` `rescan` partial moves of `AgentComment`.
