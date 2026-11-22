# Run brief: Draft spec §0 to DR6 (multi-agent)

The owner asked for agents to build the Draft spec from §0 (architecture) up to and including DR6 (rich text).
This file is the shared brief. Every agent reads all of it, then its own section.

## Sources, in priority order

1. The owner's spec: `/home/longrun/.t3/projects/kiroween1/docs/draft-funciones.md` (Spanish, gitignored, so it is
   only in the main checkout; read it by that absolute path). Sections §0.4, §1 and DR1–DR6 are in scope.
2. `docs/TODO.md`: the spec broken into one line per function and subfunction, with what already exists. Tick lines
   you finish (`[x]`) or partly finish (`[~]`), and say what is left on the line.
3. `AGENTS.md`: product, design rules, code layout, gotchas. Read it first.
4. Skills (gitignored, read by absolute path, **mandatory**):
   - `/home/longrun/.t3/projects/kiroween1/.kiro/skills/code-style/SKILL.md`: naming, functions, errors, comments,
     performance at the target load (100+ images, 20–30 videos, 40 GIFs, hundreds of text cards), tests.
   - `/home/longrun/.t3/projects/kiroween1/.kiro/skills/mcp-parity/SKILL.md`: every user action is a `Command`, the
     UI only emits Commands, every Command has an MCP tool, and both have tests. A feature is not done without this.
5. Design: `docs/design/frankencanvas-v3.md` and `docs/design/frankencanvas-v3.png` (the v3 mood board look).
   Research (gitignored): `/home/longrun/.t3/projects/kiroween1/docs/research/` (milanote.md, storyflow-so/).

## Decisions taken for this run (lead's judgment; flagged to the owner)

- **Rich text is stored as Markdown source** (a `String`) with a small documented extension syntax for what
  Markdown lacks (underline, text colour, highlight, callouts, toggles, mentions, internal links, alignment, small
  text). fc-core parses it into a typed tree. Agents over MCP read and write Markdown. Plain note text from older
  files stays valid.
- **Nothing that needs accounts or a server** (roles, permissions, invites, OAuth, web URLs, plans, quotas). Mark such
  lines "cloud / DR10" in TODO and move on.
- **Features that depend on sections after DR6** get the smallest hook that makes the DR1–DR6 function work, with a
  `// ponytail:` comment. Examples: dropping cards on a board card moves them into that board at a free spot until
  the Unsorted tray (DR7.3) exists; delete stays permanent until the trash (DR11.4); mentions use the project's local
  people list until DR10.
- **Names:** "link" stays the arrow between items (code-style §0). The URL card of DR5.4 is `ItemKind::Bookmark`.
  Our stacking `Wall` keeps its name (DR7 is out of scope).
- **Shortcuts:** existing one-key tools keep their keys. New kinds take free keys or the toolbar's add menu.
- **Web embeds** (YouTube, Vimeo, Google Maps) can't play inside egui: show the thumbnail or a static card, and open
  the URL in the browser. `// ponytail:`.
- New dependencies are allowed when a feature needs them (an HTTP client for link previews, a Markdown parser, audio
  output). Pure-Rust crates first. fc-core stays free of egui, threads, processes, sockets and I/O beyond what it has.

## How we work in parallel

- **You work in your own git worktree** (created for you). Commit your work on your worktree's branch, in small
  commits with clear messages. This overrides AGENTS.md's "don't commit" for this run: the lead merges branches.
  Never push. Never touch the main checkout at `/home/longrun/.t3/projects/kiroween1` except to read the gitignored
  files listed above.
- **First step, before any cargo command:** run
  `bash /home/longrun/.t3/projects/kiroween1/docs/agents/setup-worktree.sh` in your worktree root. It writes an
  untracked `.cargo/config.toml` and gives your worktree a private build dir (`target/build`) seeded with hard links
  to the already-built dependencies, so your first build compiles only our three crates and uses almost no disk.
  Never commit `.cargo/`. Never run `cargo clean`, never change the profile settings in that file (deps would
  rebuild and fill the disk), and never write under `/home/longrun/.t3/fc-dep-seed` or the main checkout's `target/`.
  Your binaries are in your worktree's `target/debug`.
- **Ownership.** Your section lists the files you own. You may add new files in your area. Edits to files you don't
  own must be small and additive (a registration line, a match arm, a menu entry) and listed in your report so the
  lead can merge them. Don't reformat, reorder or rename code you don't own. Don't run `cargo fmt`.
- **Keep the build green** on your branch: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no
  warnings in your files), `cargo test --workspace`. The app needs a display to run; if you can, run it on a throwaway
  project (`cargo run -- /tmp/fc-<your-name>`) for visible changes, and say whether you did.
- **Docs:** tick your lines in `docs/TODO.md` (only your lines), and add one entry at the top of `docs/HISTORY.md`
  (what changed, where, verified / not verified). Don't edit the mcp-parity skill's inventory (it is gitignored and
  lives only in the main checkout); list your new tools in your report and the lead updates it.

## Final report (your last message)

1. What you built, by spec id (DRx.y.z), and what you left open and why.
2. Files you changed outside your ownership, with a one-line reason each.
3. New Commands and MCP tools.
4. Decisions you took (and `// ponytail:` shortcuts), so the lead can flag them to the owner.
5. Verification: build, clippy, tests (counts), app run or not.
6. Your branch name and last commit hash.

## Phases

- **Phase 1, foundation** (3 agents in parallel, then a looker reviews, then the lead merges): F1 core model,
  F2 rich text engine, F3 app structure. They create the seams that let phase 2 work in separate files.
- **Phase 2, features** (about 16 agents in parallel, one per area of DR1–DR6, then a looker, then the merge). Their
  sections are added here after phase 1 merges.
- **Phase 3, integration**: the lead and a looker run everything together and fix what the merge broke.

## F1 · core-model (§0.4, §1, and the data for every DR5 kind)

Owns: `crates/fc-core/src/**` except `richtext*`, and `crates/fc-mcp/**`. In fc-app, only the smallest edits that
keep it compiling (new match arms that draw a placeholder card, field renames); list every one in your report,
because F3 is restructuring `canvas.rs` at the same time and the lead re-applies your fc-app edits on top of it.

1. **§0.4 operations and transactions.** Every applied Command is recorded as an operation: id, transaction id,
   author (`User` or `Agent { client }`), timestamp, the command. One transaction undoes at once: a UI gesture (a
   drag, a typing session) or one agent turn. Design how fc-mcp marks a turn (MCP has no turn signal: an explicit
   optional `transaction` argument, a `history_checkpoint` tool, an idle gap, or a mix) and document it in the
   fc-mcp README. Undo stays workspace-wide and snapshot-based unless you find a better fit; it must undo per
   transaction. Keep the operation log bounded (budget + memory math, code-style §6.4). Per-person undo is DR11.1
   (out of scope) but don't make it impossible: keep the author on each step.
2. **§1.1 entities, the parts DR1–DR6 need:** project fields (description, cover asset, status for DR1.3, created
   and changed dates), board fields (icon, colour, background colour or image, grid shown, grid size, snap, start
   zoom, order), asset kinds beyond media (generic file, colour, font) with stable ids, project colours (DR5.11.4),
   labels (data only, project scope, DR7.4.4), a local people list for mentions and assignment (one local user by
   default), a minimal comment thread (for the comment card DR5.18). Skip templates, guides, notifications and agent
   connections.
3. **§1.2 common item fields:** `locked`, `hidden`, `labels`, `reactions` (data only), a caption on every item (move
   the media caption up, migrating old files), created by/at and edited by/at (set by `apply` from the operation's
   author and time), `synced` group (DR4.6). Old `workspace.json` files must load (serde defaults, a migration test).
4. **New item kinds**, one struct per kind in its own file `crates/fc-core/src/kinds/<kind>.rs`, wrapped by a tuple
   variant (`ItemKind::Todo(TodoList)`), so phase 2 agents edit their kind's file without touching `model.rs`. Use
   the spec's fields: Document (DR5.3), Bookmark (DR5.4, the URL card, with video and map embeds of DR5.4.4/5.8.1/
   5.10 or separate kinds: your call), File (5.7), ImageStack (5.6), Swatch (5.11), Font (5.12), Todo (5.13),
   Table (5.14), Kanban (5.15), Drawing (5.17), CommentCard (5.18), Audio (5.9), Map (5.10 if separate). Heading
   (5.2) may be a style of `Text`. Connector fields of DR5.16 go on the existing `Link` struct (free endpoints,
   anchors, style, routing, width, colour, arrowheads), with defaults so old files load.
5. **Per-kind command seam.** Each kind with its own edits gets one variant in `Command` wrapping an enum that lives
   in the kind's file (`Command::Todo(TodoCommand)`), applied by a function in that file. In fc-mcp, split
   `tools.rs` into a module directory with one file per kind family that lists that kind's tools and has its own
   exhaustive `tool_name`. Give every new kind at least the commands its spec lines obviously need, or leave the
   inner enum with one real variant and a doc that says phase 2 extends it. `item_create` must accept every new
   kind with full data, so an agent can create any kind on day one.
6. Tests for every rule (code-style §7): migration of an old file, transaction undo, authorship stamping, each new
   kind round-trips through JSON and `item_create`, MCP lists and calls the new tools.

## F2 · rich-text (DR6 engine)

Owns: new `crates/fc-core/src/richtext/**` (or `richtext.rs`) and new `crates/fc-app/src/richtext/**`. You may add
dependencies to `crates/fc-core/Cargo.toml` and `crates/fc-app/Cargo.toml` and one `mod`/`pub mod` line in each
crate root. Don't touch `canvas.rs` (F3 is splitting it) or the model (F1). Phase 2 wires your engine into notes,
documents and the other kinds.

1. **Model (fc-core):** Markdown source string ⇄ typed document tree. Parse and serialize (round trip stable).
   Cover DR6.2 blocks (large heading, heading, heading 3, body, small, quote, code block, callout info/warning/
   success/error, bullets with `*` and `-`, numbered list, checklist, divider, toggle, table), DR6.3 inline (bold,
   italic, underline, strikethrough, inline code, link, text colour from 6, highlight from 6), DR6.4 (indent levels,
   left or centred), and the tokens later work needs: mention `@person`, internal link to a board or item, hashtag.
   Define and document the extension syntax for what Markdown lacks. Plain text must parse to itself. Also plain-text
   extraction (for search and word counts).
2. **DR6.1 palette** as data: about 12 solid colours, 7 pastels or neutrals, custom HEX, plus a slot for project
   colours; each with a light and a dark variant, with text contrast ≥ 4.5:1 (AGENTS.md design rules).
3. **Rendering (fc-app):** tree → egui `LayoutJob` at a given world-unit font size and zoom (AGENTS.md card-text
   gotcha), with block spacing, bullets, numbers, checkboxes, callout boxes, quote bars, code background, dividers.
   It runs every frame for hundreds of cards: cache layouts by (source hash, width, zoom bucket) with a budget.
4. **Editor widget (fc-app):** edits the Markdown source but looks formatted while typing (DR6.5): line-start
   shortcuts convert as you type (`# `, `## `, `### `, `* `, `- `, `1. `, `[] `, `> `, ```` ``` ````, `! `, `---`),
   inline marks convert while typing (`**b**`, `*i*`, `~~s~~`, `` `c` ``, `[t](url)`), pasted Markdown keeps its
   format (DR6.5.3), shortcuts Ctrl+B / I / U, Ctrl+Shift+X, Ctrl+K (link), block styles Ctrl+Shift+1 / 2 / 0 / 9,
   Tab and Shift+Tab indent, Enter continues lists and Enter on an empty item ends the list, alignment. One approach
   that works with egui's `TextEdit`: a custom layouter that styles the source and shrinks the markers to near-zero
   width when the cursor isn't in them. Pick what works and explain it in the module doc.
5. A small standalone demo is welcome (a test window or an example), but no canvas integration.
6. Tests: parse/serialize round trips, every block and inline style, the typing conversions as pure functions on
   (text, cursor) → (text, cursor), the layout cache budget.

## F3 · app-structure (fc-app seams, no behaviour change)

Owns: `crates/fc-app/src/canvas.rs` (to be split), `toolbar.rs`, `inspector.rs`, and `app.rs` for the extraction of
input and shortcut handling only. Pure restructuring: the app must behave exactly the same, and every existing test
must pass. F1 changes fc-core at the same time; don't change fc-core.

1. Split `canvas.rs` (1 851 lines) by topic into `crates/fc-app/src/canvas/`: camera and navigation, hit testing,
   pointer input and drags, tool creation, context menu, link drawing, item drawing dispatch, overlays (selection,
   handles, marquee), inline editor, and `cards/` with one file per existing kind (note, text, scene, shapes, path,
   media, wall, board card). Adding a kind must mean: one new card file plus one match arm in one dispatch place.
2. Make the toolbar's tool table and the "add" entries data-driven in one place (a `ToolInfo` struct, code-style
   §3.1), so phase 2 agents each add one entry. Plan room for many new kinds (an add menu or overflow).
3. Move keyboard shortcuts out of `app.rs` into `shortcuts.rs` as a table of (shortcut, action), so phase 2 agents
   add lines instead of editing a long `ctx.input_mut` block.
4. Context menus (canvas background and item) as small functions per section, so agents add sections without
   touching each other's lines.
5. Fix the code-style issues you touch on the way (names, numbers, `#[expect]`), but nothing that changes behaviour.
6. Leave a short `crates/fc-app/src/canvas/README.md` or module doc: where to add a kind, a tool, a shortcut, a menu
   entry, an overlay.

## S1 · seams (between phase 1 and phase 2)

Read `docs/agents/phase2-conflict-map.md` first: it is looker-1's map of the hot spots. You land the seams it asks
for, so that 16 phase 2 agents can each work in their own files. No user-visible behaviour change except the
migration in item 9. Keep every test green; add tests for each seam's rule. Owns everything listed here.

1. **Command sub-enums** like the kind ones (`Command::Todo(TodoCommand)`), each in its own file with its own
   `apply`, plus an MCP tools file with its own exhaustive `tool_name`. Move the existing variants in; tool names
   don't change.
   - `Command::Project(ProjectCommand)` in `fc-core/src/project_info.rs`: move `ProjectUpdate`, `ProjectColorCreate`,
     `ProjectColorUpdate`, `ProjectFontCreate`. Tools in `fc-mcp/src/tools/project.rs`.
   - `Command::Board(BoardCommand)` in a new `fc-core/src/board.rs` (or `board_settings.rs`): move `BoardUpdate`,
     and add a new `MoveItems { from, items, to, at }` that moves items (with their wall children and the links
     between moved items) to another board at a free spot. It is DR2.2.7 and DR4.3.5; both phase 2 agents call it.
     Tool `items_move_to_board` in a new `fc-mcp/src/tools/board.rs`.
   - `Command::Items(ItemsCommand)` in a new `fc-core/src/items.rs`, with one real variant `SetLocked { board,
     items, is_locked }` (DR4.8; `apply` refuses to move, resize or delete locked items: add that rule). Tools in
     `fc-mcp/src/tools/items.rs` (`items_lock`).
   - `Command::Arrange(ArrangeCommand)` in a new `fc-core/src/arrange.rs`, one real variant `Align { board, items,
     edge }` (DR4.10.1). Tools in `fc-mcp/src/tools/arrange.rs` (`items_align`).
2. **Shortcuts without a central enum:** a binding's action is a `fn(&mut FrankApp)`, and each area keeps its own
   `pub const BINDINGS: &[Binding]` in its own module; `shortcuts.rs` only concatenates the lists and matches
   modifiers exactly, so list order stops mattering (keep a test that Ctrl+Shift+Z isn't taken by Ctrl+Z).
3. **Per-area modules and state**, each a stub file with a `*State` struct (derived `Default`), one field on
   `FrankApp`, and a `show(app, ctx)` (or `ui`) entry called once from the frame loop that does nothing yet:
   `dashboard.rs` (DR1 projects dashboard), `boards.rs` (DR2 board settings and icon picker), `clipboard.rs` (DR4.5),
   `page_editor.rs` (DR5.3 large editor), `color_picker.rs` (a small working palette picker widget over
   `fc_core::color::palette` and project colours: `fn pick(ui, &mut ColorRef, &ProjectInfo) -> bool`).
4. **Toolbar add menu:** the toolbar's More menu lists the entries collected from the cards' `ADD` slices
   (`cards::ADD_ENTRIES`), so a kind agent adds its creation entry in its own card file only.
5. **Card-owned editing:** an `EditTarget::Card { item, part }` (or similar) that `canvas/editor.rs` routes to a new
   `Card` method, so a kind edits its own parts (a task, a cell, a ticket) inside its card file, with
   `fc_app::richtext::RichEditor` where the part is rich text.
6. **`canvas/snap.rs`** with `snap_point(app, world) -> V2` and `snap_size(app, size) -> V2` that return their input
   for now, called from the move and resize drags. DR3 fills them in.
7. **`crates/fc-net`**, a new workspace crate for HTTP fetches (used by fc-app and fc-mcp): `ureq` with rustls, a
   `fetch(url, limits) -> Result<Fetched, FetchError>` that refuses private, loopback and link-local addresses at
   every redirect (SSRF), caps time and bytes. Small tests that don't need the network.
8. **Docs:** `docs/agents/history/` (each phase 2 agent writes its HISTORY entry there as `<agent>.md`, the lead
   folds them in), and update `canvas/README.md` with the new seams.
9. **Migration:** files before this version store notes as plain text. On load, run `richtext::escape_plain` on
   note text (and any other field that becomes rich text: `Text` labels, page content written before), bump the
   file version, and test it with a note like `5*3*2 and a==b`.
