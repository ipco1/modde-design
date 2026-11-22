## A7 · page and comment card (DR5.3, DR5.18), 2026-11-22

Two runs: the first stopped on a rate limit (its work is on `t3/page-comment`); the second merged it into the newer
`main` and finished it.

**What changed**

- Page (the spec's Document), core: `fc-core/src/kinds/page.rs` gains `shows_preview`, `side_notes`, the outline
  from headings (`outline`), the page's own link (`page_link`, `fc://item/<board>/<item>`) and `PageOpen` (live
  view command). `kinds/page/analysis.rs`: writing analysis (words, sentences, paragraphs, readability score and
  band, reading time, hard sentences with their byte offset). `kinds/page/export.rs`: Markdown and plain text
  export with a safe file name; side notes stay out.
- Page card (`canvas/cards/page.rs`): compact card with icon, title and word count, cover across the top, or the
  title over the start of the text (preview, drawn through the shared rich text cache with the note's readable
  look). Double-click, the menu's "Open page" and the inspector open the editor. "New page" in the add menu.
- Large page editor (`page_editor.rs`): docked on the right of the canvas or full screen, title, cover from the
  board's images, `RichEditor` with the `/ @ :` popup (document blocks: toggles, tables) and the text toolbar,
  Outline / Notes / Analysis tabs (click a heading or a hard sentence to jump), export (save off the UI thread, or
  copy), copy link, side panel toggle, Escape closes. A followed `fc://item` link to a page opens it. Drawn above the
  board's islands, with its toolbar and popups above it.
- Comment card (`canvas/cards/comment.rs`): header with message count and Resolved chip, messages with author
  (people list) and relative time, reply row; double-click your own message to edit it (emptied = deleted), else
  reply (Enter posts, Shift+Enter new line, Escape drops). Resolve / reopen from the menu and the inspector; a
  resolved thread folds to its first message, dimmed. Heights measured at 100 % so zooming doesn't resize it.
- MCP: `page_read` (outline, analysis, side notes, link), `page_export`, `page_open` (live only).
- Small edits outside A7's files: `menu.rs` (two section lines), `canvas/mod.rs` (re-exports), `cards/mod.rs`
  (module and re-exports), `icons.rs` (six icons), `remote.rs` ×2 (`PageOpen` view arm), `app.rs` (dropped a
  `dead_code` expect), `richtext/editor.rs` (dropped two fulfilled expects), `editor.rs` (`ProjectChoices` public),
  `format_bar.rs` (`BAR_GAP` public), `rich_card.rs` (one line: a followed link opens a page),
  `fc-mcp/tests/handler.rs` (tool list).

**Verified:** `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test
--workspace` (all pass). Ran the app on a project filled over MCP offline (`/tmp/fc-a7`): cards drawn, `page_open`
live opened the docked editor in place above the toolbar. **Not verified:** typing and the toolbar by hand (a
headless test types into the editor), full screen by hand, a release-build measurement on a heavy board.
