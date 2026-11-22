## 2026-11-22 · Rich text in the app, notes and headings (DR6.1–DR6.10, DR5.1, DR5.2), agent A16 `richtext-notes`
- **Core** (`fc-core/src/richtext/command.rs`, `complete.rs`): `Command::RichText(RichTextCommand)` with
  `CheckToggle` and `FoldToggle` (tick a checklist box, open or close a toggle, by source line) and `rich_text_read`
  (source, plain text, words, each line's kind, tree); completions as pure functions (`trigger_at`, the `/` command
  table, `@` mention and link sources, dates). `ProjectInfo::uses_hashtags` + `ProjectUpdate::uses_hashtags`
  (DR6.10). MCP: `rich_text_check_toggle`, `rich_text_fold_toggle`, `rich_text_read`; `project_update` takes
  `uses_hashtags`.
- **Cards** (`canvas/rich_card.rs`, `cards/note.rs`, `cards/text.rs`): a new `Card::rich_text` seam says where a
  card's Markdown sits and which command stores it. Notes and headings draw through the shared layout cache
  (`richtext::cache::shared_layout`), measured at 100 % so zooming never sends resize commands; below readable size
  they draw grey bars per row (no glyphs, no layout at the zoom). Headings are semibold and hug their text
  (`RichLayout::natural_width`). Text colours are moved to ≥ 4.5:1 on the note's fill. Note colour from the palette
  and a Transparent switch in the inspector (`item_style`).
- **Clicks** (hook in `pointer.rs`): a checkbox or toggle arrow dispatches `Command::RichText`; a link to a board
  opens it, to an item opens its board, selects and centres it; http(s)/mailto open in the browser. A link whose
  target is gone is struck through in red and says so in the status line (DR6.8).
- **Typing on a selected note or heading** (hook in `shortcuts.rs`): a letter or digit starts editing with it
  appended, and the one-key tool shortcut doesn't fire (DR5.1.1).
- **Editor** (`canvas/editor.rs`, `richtext/editor.rs`, `richtext/popup.rs`, `richtext/emoji.rs`): `RichEditor` on
  the card, with the `@` people list, the `/` menu (blocks, divider, emoji, mention, link to a board or item, date;
  toggle and table only in documents) and `:` emoji search; arrows, Enter/Tab and Escape go to the popup while it is
  open. Emoji picker with categories, search and skin tone (`emojis` crate, pure Rust data). The editor keeps focus
  while the pointer is over its popup or toolbar (`SurrenderFocusOn::Never` around the `TextEdit`, as egui's
  `CompletionPopup` does).
- **Text toolbar** (`canvas/format_bar.rs`) above the edited card: bold, italic, underline, strike, code, H1, H2,
  bullets, checklist, quote (second click puts the line back to body), centre, text colour and highlight (6 + 6),
  link, emoji, and the project's `#` setting. Past 150 words a note suggests becoming a page (DR5.1.3).
- New Phosphor duotone icons (official SVGs): text-b, text-italic, text-underline, text-strikethrough, code,
  text-h-one, text-h-two, list-bullets, list-checks, quotes, text-align-center, smiley, hash, palette.
- Decisions / `ponytail:`: typing on a selected card appends at the end; Transparent is fill alpha 0 (no new field);
  a transparent card's text is checked against the default board colour; rotated text cards draw glyphs without
  decorations; only emoji egui's monochrome font draws as one glyph are offered; the inspector's note colour has no
  project colours (`Card::inspector` gets no workspace); mention access/invites and notifications are DR10; hashtag →
  label linking waits for label commands (DR7.4); the long-note hint points at Convert instead of converting
  (A6's `ItemsConvert` isn't merged); 150 words is my threshold.
- Measured (`canvas::rich_bench`, debug build, our crates unoptimised, headless `show`, no tessellation), 300 rich
  notes: 100 % (≈ 20 on screen) 0.20 ms median / 0.29 ms worst; 50 % (≈ 70) 0.64 / 0.73 ms; 18 % (all 300, bars)
  1.45 / 1.53 ms; zooming 50 → 115 % 0.36 ms median, 12.3 ms worst (a zoom-step change lays out the visible notes).
  Not measured in a release build (disk limit for this run).
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test
  --workspace` (all pass; new: 7 canvas tests in `rich_tests.rs`, 5 popup, 3 emoji, 2 note tests; core and MCP tests
  for the rich text commands). The app started on a throwaway project without errors; the window could not be
  captured, so the look is not verified by eye.
