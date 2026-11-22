# History of work (newest first)

Every agent adds an entry after each session: date, what changed and where, verified / not verified.

## 2026-11-22 · Phase 2 seams (agent S1 `seams`)
- **Command sub-enums** (`fc-core`): `Command::Project(ProjectCommand)` in `project_info.rs` (update, colour create
  and update, font create, moved in), `Command::Board(BoardCommand)` in new `board.rs` (`BoardUpdate` moved in, new
  `BoardMoveItems`), `Command::Items(ItemsCommand)` in new `items.rs` (`ItemsLock` plus the locked rule
  `check_unlocked`: no move, resize, rotate, delete, wall insert/detach, move to board or arrange of a locked item),
  `Command::Arrange(ArrangeCommand)` in new `arrange.rs` (`ItemsAlign`). JSON is `{"type": "<area>", "op": ...}`.
  MCP: `tools/project.rs`, `board.rs`, `items.rs`, `arrange.rs`, each with an exhaustive `tool_name`. Moved tools
  keep their names; new tools `board_move_items`, `items_lock`, `arrange_align` (`<type>_<op>`, like the kinds).
  A moved item keeps its `created` stamp; the source board is stamped changed too.
- **Shortcuts:** `shortcuts.rs` joins each area's `pub const BINDINGS` (`app.rs`, `clipboard.rs`, `breadcrumb.rs`,
  `canvas/mod.rs`) plus the tool keys; a binding runs a `fn(&mut FrankApp)`; consumed combinations match modifiers
  exactly, so Ctrl+Z can't take Ctrl+Shift+Z.
- **Area stubs** with a `*State` field on `FrankApp` and one frame entry: `dashboard.rs`, `boards.rs`,
  `clipboard.rs`, `page_editor.rs` (draw nothing yet). `color_picker::pick` works (palette rows, project palette
  colours, HEX field); nothing calls it yet.
- **Canvas:** the toolbar's More menu ends with `cards::ADD_ENTRIES` (empty today, so no visible change);
  `AddEntry` has an icon. `Field::Part(Part)` + `Card::edit_part` let a card edit its own parts; `double_click` gets
  the local point and size. `canvas/snap.rs` hooks are called by the move and resize drags and return their input.
- **`crates/fc-net`:** `fetch(url, Limits)` over ureq 3 + rustls; http/https only; every hop resolves through
  `PublicOnly`, which refuses non-public addresses (IPv4 inside IPv6 too); env proxies ignored; time, size and
  redirect caps. fc-app and fc-mcp depend on it.
- **Migration to version 3:** note and text label text goes through `richtext::escape_plain` on load. Page content
  is left alone (it was Markdown in version 2). Until DR6 draws notes with `richtext`, a migrated note with markup
  characters shows its backslashes.
- Docs: `docs/agents/history/` for phase 2 entries, `canvas/README.md` (part editing, shortcuts, snap, area state),
  AGENTS.md code layout, fc-mcp README tool table.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (0 warnings), `cargo test
  --workspace` (302 tests: fc-app 87, fc-core 162 + 11 integration, fc-mcp 6 + 30 integration + stdio 1, fc-net 5).
  Not verified: the app window was not opened; no network fetch was made (the fc-net tests need no network).

## 2026-11-22 · Phase 1 review and trial merge (looker-1): F3, then F1, then F2
- **Merge:** `t3/fc-app-structure`, `t3/core-model` and `t3/rich-text-editing` merged in that order. F1's fc-app
  edits (made against the old `canvas.rs`) re-applied on F3's `canvas/`: new kinds map to their cards in
  `cards::card()`, `links::item_ends` resolves a link's two item ends (free-ended lines aren't drawn or hit yet),
  the media card reads `item.caption`, the story highlight compares `Endpoint::item_id`.
- **One `ColorRef`:** F1 and F2 each defined one, with different JSON, palette names and project-colour addressing.
  Now `fc_core::color::ColorRef` (F1's tagged JSON, the typed `PaletteColor`, project colours by `ColorId`), with
  F2's Markdown spelling as `ColorRef::parse` / `Display`. F2's palette moved to `fc_core::color::palette`; its
  `Swatch` is `PaletteEntry` (Swatch is the DR5.11 item kind). `Rgba` derives `Hash`.
- **Rich text fixes:** a backslash escapes only markup characters mid-line, so `¯\_(ツ)_/¯` and `C:\repo\.git` keep
  their backslashes; `richtext::escape_plain` for notes written before rich text; the layout cache never evicts a
  layout drawn in the same frame (it re-laid out every card every frame once the screen held more text than the
  budget).
- **MCP parity:** `fc-mcp/tests/kind_tools.rs` calls the 37 F1 tools that no test called; the test session moved to
  `tests/common`. Migration test on the repo's version-1 sample `app/workspace.json` (every item, link, caption).
- **Phase 2 seams:** a card file per new kind (`cards/<kind>.rs`, placeholder look), a per-kind `ADD` slice of
  context-menu entries collected into a last section (empty, no visible change), `SELECTION_SECTIONS` one per line,
  a canvas test that draws, selects and drags every new kind. `docs/agents/phase2-conflict-map.md`: hot spots and a
  proposed ownership split. AGENTS.md code layout lists the new modules. Review follow-ups in `docs/TODO.md`.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (0 warnings), `cargo test --workspace`
  (269 tests: fc-app 76, fc-core 148 + 11 integration, fc-mcp 6 + 28 integration + stdio 1). A throwaway project
  (the sample plus six new kinds and a free-ended line, seeded over offline fc-mcp) migrated to version 2. Not
  verified: the app window was not opened (no virtual display, and launching on a hidden Hyprland workspace failed
  with its Lua config), so the placeholder cards were only checked headless. No measurements at the target load.

## 2026-11-22 · Rich text engine (DR6), agent F2 `rich-text`
- **Format:** rich text is a Markdown source string (lead's decision for this run). The dialect is documented in
  `crates/fc-core/src/richtext/mod.rs`: one block per source line, plus extensions for what Markdown lacks: `-# `
  small text, `! `/`!warning ` callouts, `++underline++`, `[t]{color=red highlight=mint}`, `==highlight==`,
  ` {.center}`, `::: summary` toggles, `@handle`/`@{Full Name}`, `#tag`, `fc://board/<id>` and
  `fc://item/<board>/<item>` links. Plain notes from older files read and write back unchanged.
- **fc-core `richtext/`** (new, no new dependencies): `lines.rs` (block reading with byte ranges), `inline.rs`
  (CommonMark-style delimiter matching with byte ranges), `parse.rs` and `serialize.rs` (tree ⇄ Markdown,
  `parse(to_markdown(t)) == t.normalized()`), `tree.rs` (typed tree, normal form), `palette.rs` (DR6.1: 12 solid +
  7 soft colours, light and dark fills, contrast helpers), `edit.rs` (Enter, Tab, Backspace, marks, link, block
  style, centre, `[] `, paste, caret snapping, checkbox and toggle clicks as pure functions).
- **fc-app `richtext/`** (new): `layout.rs` (source → one galley with markup at a near-zero size, rows moved for
  indents and centring, decorations for bullets, numbers, checkboxes, quote bars, callout and code panels, dividers,
  toggles, table rules; click targets), `cache.rs` (layout cache keyed by source, width, zoom step and look; 300 000
  byte / 2 048 entry budget, LRU and idle eviction), `editor.rs` (`RichEditor` over egui's `TextEdit`), `look.rs`
  (type scale and spacing, ponytail). Demo: `cargo run -p fc-app --example richtext`.
- Outside the new modules: `pub mod richtext;` in `fc-core/src/lib.rs`, `mod richtext;` in `fc-app/src/main.rs`.
  No canvas, model or MCP change: phase 2 wires the engine into cards.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings),
  `cargo test --workspace` (fc-core 101, fc-app 65, fc-mcp 21). The serializer was fuzzed with 150 000 random trees
  and 150 000 random sources (4 000 each in the committed tests). Ran the demo and checked the editor and card
  rendering on screen; editor keys tested headlessly. Not verified: a heavy board (nothing on the canvas uses the
  engine yet), a release-build timing, the dark theme on screen.

## 2026-11-22 · F1 core model: operations, transactions, project and board fields, 13 new item kinds
- **Operations and transactions (§0.4):** new `fc_core::journal::Journal` records every applied command (id,
  transaction, author, time, command) in a log bounded to 5 000 operations / 4 MB, and undoes per transaction on
  top of the snapshot `History`. User commands join one gesture until the app is at rest; an agent's join its turn.
  `command::apply` now takes a `Stamp` (author + time) and writes `created` / `edited` on items and `created` /
  `changed` on boards and their project.
- **Agent turns (fc-mcp):** changes are signed `Author::Agent { client }` from `clientInfo.name`; a turn ends on the
  new `history_checkpoint` tool, after 60 s idle, on undo/redo, or on a user edit (live). Live protocol:
  `Request::Apply { command, agent }` and `Request::Checkpoint`. Offline store runs on the journal. README updated.
- **Data model (§1.1, §1.2):** `ProjectInfo` (description, cover, status, colours, fonts, labels), the workspace
  people list (local user), `BoardSettings` (icon, colour, background, grid, snap, start zoom), common item fields
  (caption on every kind, locked, hidden, labels, reactions, stamps, synced group), `Link` ends as an item or a free
  point plus style, routing, width, colour, arrowheads, waypoints. New id newtypes in `ids.rs`, `ColorRef` and
  16-bit `Color16` in `color.rs`.
- **Item kinds (DR5):** `crates/fc-core/src/kinds/<kind>.rs` for page (spec's Document), bookmark (link card and web
  video embed), map, file, image stack, swatch, font card, to-do, table, kanban, drawing, comment card, audio. Each
  has its struct, a `<Kind>Command` enum wrapped by `Command::<Kind>`, and its `apply`. `item_create` takes every
  kind with full data (part ids, comment authors and bookmark domains are filled in; colour, font, person and label
  references are checked).
- **Migration:** files become version 2; `migrate.rs` moves media captions to the item and wraps link ends. Old
  files load (test with a real version-1 `workspace.json`).
- **fc-mcp:** `tools.rs` split into `tools/` by family; 48 new tools (79 in total).
- **fc-app (minimal, to compile):** `app.rs` uses the `Journal` (`dispatch_as`, `end_agent_turn`), `remote.rs`
  handles agent turns and `Checkpoint`, link drawing takes item ends only, the media caption reads `item.caption`,
  new kinds draw a placeholder card and an inspector label.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test
  --workspace` (fc-app 46, fc-core 71 + 11 integration, fc-mcp 6 + 20 integration + stdio 1, all pass). A project
  seeded over stdio fc-mcp (to-do, page, note, a line) opened in the app for 10 s without a panic; no screenshot,
  because the window opened on a workspace that wasn't active. Not verified: how the placeholder cards look, and no
  measurements at the target load.

## 2026-11-22 · fc-app seams for parallel work (F3 app-structure, no behaviour change)
- `canvas.rs` (1 851 lines) is now `crates/fc-app/src/canvas/`: camera, hit testing, pointer input, drags, item
  creation, context menu, links, item drawing, overlays, handles, inline editor, paint helpers, tests, and
  `cards/` with one file per item kind (note, scene, text, shapes, path, media, wall, board, plus a placeholder).
  `canvas/README.md` says where to add a kind, a tool, a shortcut, a menu entry or an overlay.
- Item kinds go through one `Card` trait and one exhaustive dispatch (`cards::card`): painting, selection outline,
  double-click, inline editor, connect branching, aspect lock, and the inspector's Content section. A new kind is one
  card file plus one match arm.
- `tool.rs`: one `ToolInfo` table (`TOOLS`) replaces `Tool::ALL` tuples; the toolbar builds its buttons from it plus
  `toolbar::ACTIONS` (Upload). `shortcuts.rs`: keyboard shortcuts moved out of `app.rs` into an ordered binding list.
  The context menu is a list of selection sections and add sections.
- Code style on the moved code: names, named constants, no `#[allow]`, `PathEnd` instead of a bool, `canvas::emit`
  for commands whose outcome isn't needed (the error is on the status line), canvas colours switched to theme tokens
  where the value was the same, link drawing builds an id map once per frame instead of two scans per link.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test --workspace`
  (fc-app 46 → 55 tests: tool table, shortcuts, double-click on a board card and on empty space, connect branching,
  the resize test split in two). Behaviour check: a temporary test (not committed) scripted a session (every board of
  the demo workspace: select, hover, edit each field, move, marquee, context menus, every tool, wall drop, branch, pen,
  resize, double-click) and dumped every painted shape and the model at 224 points; the old and new builds gave
  byte-identical dumps. The same on the 138-file media sample (`app/`) matched except texture ids, which follow decode
  order. The app window itself was not opened (no free workspace to show it without covering the owner's screen).

## 2026-11-22 · Target load: media decodes at the size on screen, import off the UI thread, idle frames skip the undo compare
- Media (`media/mod.rs`, `media/still.rs`): images and GIFs decode near the size their card covers on screen, in the
  same 128/256/512… buckets as video (`decode_side`), and decode again sharper when the card reaches twice the decoded
  side. Big reductions use `thumbnail` (one averaging pass); the Triangle filter made decoding slower than before.
  GIF frames share `GIF_TEXTURE_BUDGET` (512 MiB, a ponytail guess): each new GIF gets an equal share among the GIFs on
  screen and keeps every n-th frame if it needs more (`still::thin_frames`, loop length kept). Off-screen GIFs are
  dropped first when the total is over.
- Import (`import.rs`, `toolbar.rs`, `app.rs`): a worker thread hashes and copies the files, and `import::poll` places
  the cards when the copy ends, as one undo step like before. While files copy, the hint line reads
  "Importing · 3 of 30 files" (new UI, marked ponytail).
- Undo commit (`app.rs`): `at_rest` compares the workspace with the last snapshot only after a change
  (`has_uncommitted_changes`, set by `after_ws_change`, by wall normalisation and at load).
- Tests: decode buckets, sharper decode on zoom, GIF budget and eviction, frame thinning, import on a worker, the
  at-rest commit. `cargo test --workspace` (100 tests) and `cargo clippy --workspace --all-targets` pass, no warnings.
- Measured on a stress board: 100 JPG (1080p), 40 GIF (480×270, 60 frames), 30 MP4 (720p) and 300 notes, built with
  fc-mcp offline. Each build opened the board on a hidden Hyprland workspace (no focus stolen), driven over MCP live.

  | Scene | Before | After |
  |:--|:--|:--|
  | GPU memory, whole board on screen (debug builds, `nvidia-smi` per process) | 2 859 MiB | 491 MiB |
  | RSS, same scene (debug builds) | 893 MiB | 485 MiB |
  | Decode work after "fit" (release builds) | ~2 s, 3.4 CPU-s | ~2 s, 3.3 CPU-s |
  | CPU at idle with GIFs playing (release builds) | ~1 % | ~1 % |
  | All 30 videos selected | 6 ffmpeg (budget) | 6 ffmpeg |

  In release builds `nvidia-smi`'s per-process number stayed at 555 MiB for both versions, so the memory rows use the
  debug builds; texture sizes don't depend on the build. In debug builds the new code still decodes slower (~10 s vs
  ~7 s after fit), see TODO about the dev profile. The undo compare was cheap at 470 items; the fix keeps it O(1) as
  projects grow.
- Not verified: the hint-line progress and the end of the import freeze by hand (an OS drop can't be scripted here;
  the unit test shows the drop returns before the copy), and GIF/image sharpness by eye (the window was hidden).
- Found while measuring (TODO): a live socket path over 107 bytes fails to bind; `app.status` is drawn nowhere;
  nothing saves on exit; dev builds decode several times slower than release.

## 2026-11-22 · Code style skill (Rust now, web view later), performance at the target load
- New local skill `.kiro/skills/code-style/SKILL.md` (gitignored, like the other skills): the owner's style guide for
  a Go + React app, adapted to this repo. Sections: data names and a glossary, names, functions and flow, data, types
  and errors, comments, egui UI code, performance at the target load (100+ images, 20–30+ videos, 40+ GIFs, lots of
  text), tests, the future web view, enforcement, and a checklist. Every "Before" example is real code from the repo.
- AGENTS.md: pointer to the skill in §2, and the owner's two new instructions in §3.
- Found while writing it, added to `docs/TODO.md`: the idle-frame workspace compare, GIF decode size and VRAM, autosave
  and import on the UI thread, id lookups in the link loop, id aliases, colours outside theme.rs, no formatter config,
  and "project" meaning two things. No code changed.
- Verified: the "Before" snippets match the current code, and the new "After" code compiles (rustc 1.99, edition 2024,
  scratch file). Not built or run, since no code changed.

## 2026-11-22 · Draft mode spec brought in, TODO rebuilt from it
- Copied `~/Downloads/draft-funciones.md` to `docs/draft-funciones.md` (owner's spec for Draft mode, in Spanish) and
  gitignored it.
- `docs/TODO.md` rewritten around the spec: open decisions for the owner, a proposed Kiroween cut (lead's judgment,
  not confirmed), the backlog by spec system (DR1–DR19, §20, appendix A) with what the code already does, the old
  engineering backlog, and the earlier done items.
- Status ticks come from reading the code (commands, tools, canvas input, save path), not from running the app.
  Two stale items are closed: board undo (History is workspace-wide now) and wiring the media cache.
- Second pass (owner: "le falta mucho del draft"): the first version folded most subfunctions into one-liners, and
  186 of 227 had no line. Now every function and subfunction (346 ids) has its own line, plus §0.4, §1, the DR17
  flows, DR18 preferences, DR19 quotas, §20, appendix A shortcuts and appendix B. A script checks that every spec id
  starts a line. Found while checking: search only matches board names, and the zoom pill already resets to 100 %.

## 2026-11-22 · `cargo run` opens the canvas
- Root `Cargo.toml`: `default-members = ["crates/fc-app"]`, so plain `cargo run` starts the app instead of failing with
  "could not determine which binary to run". fc-mcp stays a separate binary because the harness spawns it over stdio;
  it reaches the running app through `<project>/.frankencanvas.sock`.
- Side effect: plain `cargo build/test/clippy` now cover only fc-app. README and AGENTS.md commands use `--workspace`.
- Verified: `cargo run` picks `frankencanvas`; `cargo build --workspace` and `cargo clippy --workspace --all-targets` pass.

## 2026-11-22 · MCP parity: code review, command layer, fc-mcp server (lead + 4 agents)
- Code review first. Findings:
  - UI mutations happened in about 60 places across canvas, inspector, import, sidebar and app.
  - Undo was per board, so board create/move/delete couldn't be undone.
  - Duplicating a board card made a second card pointing at the same board; deleting either one then deleted the board.
  - The inline editor and the inspector were bound to model fields directly.
- Core (lead):
  - `fc-core::command` has 21 `Command`s. Each is plain serde/JsonSchema data and goes through `apply`, the single mutation path.
  - `query` holds the read-only views: tree, board, search.
  - `remote` is the live socket protocol.
  - Undo is now workspace-wide (`History<Workspace>`). Duplicate skips board cards.
- App: `FrankApp::dispatch(Command)` replaces `ws_op`. Every UI change goes through it:
  - lead: sidebar, board creation, delete, duplicate
  - `canvas-commands`: all gestures, plus an edit buffer for the inline editor
  - `panels-commands`: inspector and import
- `live-server`: the running app listens on `<project>/.frankencanvas.sock` and applies commands on the next frame. Each agent command is its own undo step and is saved.
- `mcp-server`: `crates/fc-mcp` is a stdio MCP server with 31 tools, built from the same Command structs.
  - Offline mode works on the project folder, using `.lock` and its own in-process undo.
  - Live mode works through the socket.
  - The README has harness config for Kiro, T3/ACP and Claude.
- Verified:
  - `cargo clippy --all-targets` is clean. `cargo test` passes: 46 app, 27 core and 21 mcp tests.
  - A grep finds no direct model mutations left in fc-app. The only one is wall normalisation when a board opens.
  - End to end, with the real app running on a temp project and `fc-mcp` over stdio: `app_status`, `board_create` (folder), wall, a note into the wall, `media_import` of a PNG into the wall, `view_set fit`, `board_read`, and an error on a bad board. All worked live.
- Not verified:
  - a real MCP host (Kiro / T3)
  - a screenshot, because the window wasn't on the visible workspace
  - a normal window close (killing the app leaves a stale socket, which the next start replaces)

## 2026-11-22 · Research out of git (lead)
- Owner request: `docs/research/` removed from the repo (`git rm --cached`) and gitignored. The files stay on disk locally.
- AGENTS.md marks the research as local only.

## 2026-11-22 · MCP parity rule (lead)
- New local skill `.kiro/skills/mcp-parity/SKILL.md` (gitignored, as the owner asked). It sets the rule, the target
  architecture and a checklist, and holds an inventory of every current user action with its planned tool name.
  - Architecture: a `Command` layer in fc-core, and an `fc-mcp` stdio server with a live mode (over a socket to the running app) and an offline mode (on the project folder).
- AGENTS.md points to the skill and logs the owner's instruction. TODO.md has the MCP parity backlog.
- Nothing is implemented yet. No code changed.

## 2026-11-22 · Video performance with many selected videos (lead)
- Owner report: with every video selected they all start playing, and the viewport stutters and lags.
- Cause: each selected video started its own ffmpeg process (about 50 in the report), decoded at 1024 px and converted every frame on the UI thread.
- Fixes, all in `media/mod.rs` and `media/video.rs`, plus 4 lines in `canvas.rs`:
  - Playback budget: at most 6 videos decode at once (`MAX_PLAYING`). The hovered card always plays on top of that.
    Videos over the budget keep their last frame or poster, and their ▶ badge only shows while actually decoding.
  - Decode size follows the card's size on screen, in steps of 128/256/512/1024. A player reopens sharper after zooming in 2×.
  - Frames are converted to `ColorImage` on the reader thread, so the UI thread only uploads them.
  - ffmpeg runs with `-threads 2`, so the processes don't fight over every core.
  - Posters are decoded at 512 px instead of 1024 px.
  - A paused video keeps its last frame instead of jumping back to the poster.
- Verified:
  - `cargo clippy --all-targets` is clean and `cargo test` passes: 37 app and 19 core tests.
  - New tests cover the budget (12 playing → 6 + the hovered one) and the size buckets.
- Not verified: the owner's 50-video board by hand.

## 2026-11-22 · Mood board milestone 1: parallel build + integration (lead + 9 agents)
- Agents, one file set each:
  - `core-wall`: `wall.rs` (stacking, auto height, insert/detach, drop target), 7 tests.
  - `core-assets`: `assets.rs` + `project.rs` (magic-byte detection, blake3 dedupe, atomic save, loads old `Document` files), 11 tests.
  - `media-image`: `media/mod.rs` + `still.rs` (4-thread decoder pool, images ≤2048 px, animated GIFs ≤300 frames, video poster/player, 10 s eviction).
  - `media-video`: `media/video.rs` (ffmpeg/ffprobe child process, muted loop, paced by fps, backpressure pause).
  - `theme-icons`: v3 light tokens, Inter 4.1 + Geist Mono (OFL), 32 official Phosphor duotone SVGs rasterized with resvg, `icon_button`.
  - `projects-nav`: Projects sidebar (search, tree with guide lines, counts, inline rename, context menu, drag a board into another) + breadcrumb (back, clickable crumbs, "…" overflow).
  - `canvas-moodboard`: image/GIF/video/wall/board cards in v3 style, skeleton while loading, drag in/out of walls with an insertion line, Wall and Board tools, double-click a board card to open it.
  - `import-dnd`: OS drop of one or many files (grid placement, into walls), image/path paste, file picker, drop overlay.
  - `toolbar`: floating toolbar (Select Hand | Note Wall Board Upload | Connect Text | More), zoom pill, hint line.
- Lead integration:
  - `media.end_frame()` is now called every frame. Duplicate re-runs the wall layout.
  - `ws_op` resets history and camera when the current board is deleted.
  - Text items default to dark ink. The canvas colour is painted behind the islands.
  - Card text now scales with zoom (titles and captions were drawn at a fixed screen size).
  - Uses the theme's Inter SemiBold. Intentional dead code is marked.
  - **Linux:** the app starts on X11/XWayland, because winit 0.30 has no file drag & drop on Wayland. `FRANKENCANVAS_WAYLAND=1` opts out.
- Verified:
  - `cargo clippy --all-targets` is clean. `cargo test` passes: 35 app tests and 19 core tests.
  - The app runs on a seeded project. I took a screenshot of its window only. Sidebar, breadcrumb, walls, images, an animated GIF, a video poster with a play disc, board cards, toolbar and zoom pill all render.
- Not verified by hand:
  - a real OS drag from a file manager
  - the clipboard paste and the file-picker dialog
  - mouse drags into walls, and hover-to-play on video
- Note: commits `7447b99` and `caeef2e` appeared during the agent run under the owner's git identity. Agents were told not to commit.

## 2026-11-22 · Mood board milestone: core + media back end (agents, committed by lead)
- Core: `wall.rs` (stacking, auto height, insert/detach), `assets.rs` (magic-byte kind detection, hash-named copy,
  dedupe, size probe), `project.rs` (atomic `workspace.json` save/load, old `.frank.json` migration). All tested.
- App: `media/mod.rs` + `media/still.rs` (worker-pool image/GIF decoding, texture cache), `media/video.rs`
  (muted looping playback via `ffmpeg`), `theme.rs` (v3 light tokens, Inter + Geist Mono), `icons.rs`
  (official Phosphor duotone SVGs rasterized with resvg). Fonts and icon SVGs added under `crates/fc-app/assets/`.
- README rewritten in English with a progress table.
- Verified: `cargo build`, `cargo test -p fc-core` (19 pass), `cargo test -p fc-app` (18 pass); the app starts on a
  fresh folder and writes `workspace.json` (ran 8 s, not inspected visually). `kiroween thing.pen` on disk matches the
  document open in Pencil (2463 nodes, same frames) and is unchanged since the last commit.
- Not verified: media, video and icons are not wired into the canvas yet, so ~29 dead-code warnings remain.
  Projects sidebar, breadcrumb, import and toolbar are still stubs.

## 2026-11-22 · Mood board milestone: scaffold for parallel agents (lead)
- New core: `workspace.rs` holds projects + nested boards/folders, implemented and tested (path, move with cycle guard,
  rename keeps card labels in sync, delete removes the subtree). `history.rs` is now generic.
- New item kinds `Media { asset, media, caption }`, `Wall { title }`, `BoardRef { board }`, plus `Item.parent` for wall membership.
- Contract stubs, to be filled by agents: `wall.rs`, `assets.rs`, `project.rs` (core); `media/`, `projects.rs`,
  `breadcrumb.rs`, `import.rs`, `toolbar.rs`, `icons.rs` (app).
- App: FrankApp now holds a `Workspace` and the current board. Navigation keeps one camera per board. Autosave runs at rest.
  The Layers sidebar was replaced by a Projects panel (stub). The Motion timeline is parked in `crates/fc-app/parked/` and the inspector is hidden.
- Shared deps pre-added: image, rfd, resvg, arboard, blake3, imagesize, tempfile.
- Docs: `AGENTS.md`, `docs/TODO.md`, this file.
- Verified: `cargo check` and `cargo test -p fc-core` pass. Not verified: the app does not run yet (the `wall::layout` stub panics).

## 2026-11-21 · Design and research
- Pencil `kiroween thing.pen`: v1 copy of the egui app (`bi8Au`), v2 light shell (`qRWlK`, collapsed `gdhY3`),
  v3 full workspace 4320×2700 (`T0uGix`). Briefs in `docs/design/`.
- Research: Milanote, StoryFlow Editor, Pen (3 agents), storyflow.so from its 27 videos (`docs/research/`).

## 2026-11-21 · First build
- Rust workspace `fc-core` + `fc-app` (egui/eframe 0.37): notes, scenes + links + story preview, shapes/pen/text,
  keyframes + timeline, undo, JSON save. The owner's verdict on the look: "horripilante".
