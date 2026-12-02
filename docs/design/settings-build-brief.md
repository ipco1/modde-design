# Settings build: shared brief for the four tracks

The owner wants **the whole Settings window built as the Pencil kit designs it** (frame `50 · Settings`, `x4w1M`).
The plan: four agents at the same time, one track each (tracks at the end of this file), in separate worktrees on
branches cut from the foundation. The lead (not the agents) merges, commits, and updates the shared docs.

## Rules (from AGENTS.md; read it first, then load the skills `code-style` and `mcp-parity`)
- Work **only** in your worktree and **only** in the files your track owns (your prompt lists them). If you need a
  change elsewhere (`app.rs`, `main.rs`, any `Cargo.toml`, another track's file, a new dependency), don't make it:
  put it under "Requests for the lead" in your final report, with the exact code.
- **Don't commit.** Leave your changes in the worktree.
- Don't edit the shared docs (`docs/HISTORY.md`, `docs/TODO.md`, `docs/ROADMAP.md`, `docs/MILESTONES.md`,
  `AGENTS.md`, `.kiro/skills/mcp-parity/SKILL.md`, the fc-mcp README). Put what they need in your report.
- Don't edit `kiroween thing.pen`.
- Build with the shared target, low priority, half the cores (always, also for test and clippy). On the Linux
  machine: `CARGO_TARGET_DIR=/home/longrun/.t3/projects/kiroween1/target nice -n 10 cargo build -j 8 --workspace`.
  On another machine, point `CARGO_TARGET_DIR` at the main checkout's `target/` the same way (Windows has no
  `nice`; `-j 8` still applies). "Blocking waiting for file lock" means another agent builds: wait.
- Every visible string is English. The app's name is **Modde Design** (short **Modde**, domain modde.design) where
  a name shows. Code names (crate names, `fc-mcp`, `~/.config/frankencanvas`, `FRANKENCANVAS_*` env vars) stay.
- Mark anything invented (a value, a row, a colour the pen doesn't give) with `// ponytail:` and list it in your
  report.
- Design rules: grey chrome, one blue accent, Phosphor regular icons (no emoji), 4 px grid, text contrast ≥ 4.5:1,
  light and dark, reduced motion respected. Colours come from `theme.rs` token functions, never `Color32::from_rgb` in a
  section file.

## The design
- Pencil file: `kiroween thing.pen` in the repo root, **plain JSON** (read it with python's `json`; every node has
  `id`, `name`, `type`, `children`; `type: "ref"` is an instance of the component in `ref`, with overrides in
  `descendants`; text nodes have `content`; `$tokens` are theme variables). If Pencil MCP tools are available to
  you, `get_screenshot` of a node id shows it; otherwise read the JSON and the PNG exports.
- Frame `x4w1M` holds: `XYIJm` 1 · Components, `SEXgi` 2 · Settings window (every section), `U99RDL` 3 · States,
  `jQdaP` 4 · Dark theme, `Tsc3t` 5 · In the app. PNG exports: `docs/design/interfaz/pantallas/settings/<id>.png`
  (very wide; crop with python PIL if you need to look at one part).
- Section screens (light): General `WbZus`, Appearance `GC1vh`, Canvas `uKJ4t`, Media `dEbRK`, Keyboard shortcuts
  `QLbyW`, Notifications `xK3Sb`, Language and region `O1xF8`, Agent and MCP `m8tAC`, Storage `Gy3sM`, About
  `FvXt8`; Account signed out `v3G8Ww` (in frame `51 · Account`, `tNvZS`).
- Components: `Settings/NavItem` `r3LCuu`, `Settings/Row` `h3zHt`, `Settings/SectionHeader` `eTE9l`,
  `Settings/ThemeCard` `cgCss`, `Settings/ShortcutRow` `E5iD0L`, `Settings/StatusPill` `J29sA`,
  `Settings/AgentClient` `GubKn`, `Settings/StorageMeter` `D4U0ZB`, `Settings/Confirm` `cizWU`.
- States: shortcut recording `RrppN`, conflict `dhe5L`, search `EWiIu`, no match `g5PgPL`, restore shortcuts
  confirm `jwk3g`, agent server stopped `rlRDZ`, no agent connected `yIWuV`, empty trash confirm `yRoJz`, cache
  cleared toast `LCZli`, app menu with Preferences › Theme › open `S3qiOV` (Preferences submenu `GIOVn`, Theme
  submenu `iyM71`, app menu `Zn6xX`), Settings over the board `S-01` `rfJ8A`.
- Written spec: `docs/design/settings-account-collab.md` part 1 (every row and its source; *judgment* marks the
  designer's own calls). Gap audit of today's code against the pen: `docs/design/pencil-vs-app.md`, Part D, table
  "50 · Settings" (what exists, what is missing, where it lives).

## What exists (the foundation, commits `85da1b4`–`c263074`)
- `crates/fc-app/src/settings/mod.rs`: `SettingsState { is_open, section, keyboard }`, `Section` enum with
  `label()`/`icon()`, `GROUPS`, `open`, `open_at(app, Section)`, `is_open`, `show` (the modal: nav on the left,
  scrolling page on the right), `apply(app, &PrefsSet)` (runs `prefs::apply_set`, shows a refusal in the status
  line). `Ctrl+,` opens it (`BINDINGS`); the canvas menu's "Preferences…" opens it. While it is open the canvas is
  covered (`shortcuts::is_canvas_covered`).
- `settings/rows.rs`: `group_header`, `nav_item`, `page_title`, `section_title`, `row(ui, label, description,
  |ui| control)`, `divider`, `status_pill(ui, PillStatus, label)`, `Confirm` + `confirm(ctx, id_salt, &Confirm)
  -> Option<ConfirmAnswer>`. Remove the `#[expect(dead_code, …)]` on the parts you start using (the lead fixes the
  rest at merge).
- One file per section with `pub fn show(app: &mut FrankApp, ui: &mut Ui)`: `general`, `appearance`, `canvas`,
  `media`, `keyboard` (+ `KeyboardState`), `notifications`, `region`, `agent`, `storage`, `about`, `account`.
  Today's four preferences already sit in `appearance` (undo/redo buttons), `canvas` (grid, start zoom), `region`
  (24 h clock); `keyboard` has a button that opens the old `?` window.
- Existing kit widgets to reuse (search before writing a new one): `widgets::switch`, `widgets::radio`,
  `widgets::checkbox`, `widgets::select` / `select_menu` (`widgets/fields.rs`), `widgets::segmented`,
  `widgets::button` (`ButtonKind::{Primary, Secondary, Ghost, Danger}`, `ButtonSize::{Small, Medium}`),
  `widgets::shortcut_keys` (key caps, `widgets/hints.rs`), `widgets::menu_row`, `widgets::modal_frame`,
  `toast::push(ctx, Toast::success(..))`.
- `settings/tests.rs`: a headless harness, `Harness::open_at(name, Section)` and `frame(events) -> Vec<String>`
  (every text painted). Put your tests in your own section file's `#[cfg(test)] mod tests`, or in a new file you
  own, declared at the bottom of your section file: `#[cfg(test)] #[path = "<section>_tests.rs"] mod tests;`.

## Preferences: how to add one (MCP parity)
Every row is a preference, saved in `~/.config/frankencanvas/prefs.json`, and `prefs_set` (MCP, live) can set it:
1. `crates/fc-app/src/prefs.rs`: a field on `Prefs` with `#[serde(default…)]` (old files must load), its value in
   `impl Default`, its range check in `check()`, and its write in `patch()`. **Add each only under your track's
   heading comment** (`// -- General, Appearance, About --`, `// -- Keyboard shortcuts --`,
   `// -- Canvas, Media, Storage --`, `// -- Agent and MCP, Notifications, Language and region --`), right below
   the heading line, so the four branches merge without conflicts.
2. `crates/fc-core/src/remote.rs`, `PrefsSet`: the same field as an `Option<…>` (`#[serde(default)]`), under the
   same heading. Its `///` doc comment is the MCP description: say what the user does in Settings to get it, and the
   range. New enums for a preference live in `remote.rs` too (serde `snake_case`, `JsonSchema`), next to your
   fields; the app's `Prefs` uses the same type.
3. The row reads `crate::prefs::get()`, builds a `PrefsSet` with only the changed field, and calls
   `super::apply(app, &set)`.
4. Test `prefs::patch` on a local `Prefs` value (the shared preferences are global and tests run in parallel, so
   never assert on `prefs::get()` after changing it), and `check` for refusals (out of range, `NaN`).
5. The behaviour reads the preference where it happens (e.g. the nudge step in `canvas/selection_keys.rs` reads
   `prefs::get().nudge_small_px`). `prefs::get()` clones the struct and takes a lock: call it once per frame or per
   event, not per item in a loop.
An action that is not a preference (empty the trash, clear the cache, stop the agent server) is either an existing
or new `Command` + MCP tool (if it changes shared data), or **UI-only with a reason** (machine-local action). Say
which in your report, one inventory row per action, in the mcp-parity table format.

## Done means
- `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings in your files),
  `cargo test -p fc-app` and the tests of any other crate you touched, all with the shared target command.
- The section matches the pen: rows, texts, order, controls, states. Look at the pen JSON for exact strings.
- Final report (in English): what you built (per section, per row), files changed, preferences added (name, type,
  default, range), MCP parity rows, what you invented (`ponytail:`), what you couldn't build and why, requests for
  the lead (exact code), and what you verified / didn't. Keep it concrete.

## Cross-track hooks
- The app menu's Preferences › submenu (track A, `topbar.rs`) shows the canvas rows through
  `settings::preferences_menu_canvas_rows(app, ui)`, which calls `settings/canvas.rs` `preferences_menu_rows`
  (track C fills it). Track A calls it; track C implements it.
- "Keyboard shortcuts…" anywhere (app menu, `?`) opens `settings::open_at(app, Section::Keyboard)` once track B
  replaces the old window.
- `StatusPill` (Media's tools, Agent's server and clients) and `Confirm` (restore shortcuts, empty the trash) are in
  `rows.rs`. Track A may restyle them to the pen but keeps their signatures.
- Tests for `prefs.rs` go in your own files, not in `prefs.rs`'s test module.

## The four tracks (file ownership)

**A · Shell, General, Appearance, About, Account, app menu** (branch `feat/settings-shell`)
- Owns `settings/mod.rs`, `rows.rs`, `general.rs`, `appearance.rs`, `about.rs`, `account.rs`, the app menu in
  `topbar.rs` (`logo_menu` only), `theme.rs`, and in `prefs.rs` the theme, startup and reduced-motion functions plus
  its own heading.
- Window and parts to the pen: nav icons from the pen, header with Close, sizes, dark theme (`jQdaP`), S-01 over a
  dimmed board.
- App menu as `Zn6xX`: New, Open recent, Undo, Redo, View, Preferences › (`GIOVn`; the canvas rows come from
  `settings::preferences_menu_canvas_rows`), Theme › Light / Dark / System (`iyM71`), Help, Settings… `Ctrl+,`,
  Quit. Remove the stale "Keyboard shortcuts · Soon" row.
- General: open on start, restore zoom and position, projects folder (show; change takes effect on restart, a
  request for `main.rs`), autosave status, updates (version, check now).
- Appearance: theme cards Light / Dark / System (`ThemeCard`), interface scale 90–125 %, reduce motion (follow the
  system, on, off), undo and redo buttons.
- About: "Modde Design", version, AGPL-3.0, updates, what's new, help, report a problem (the crash log), licences.
- Account signed out (`v3G8Ww`): "You are not signed in", buttons disabled with a reason (no server yet).

**B · Keyboard shortcuts** (branch `feat/settings-shortcuts`)
- Owns `settings/keyboard.rs` (+ its tests), `shortcuts.rs`, `prefs_window.rs`, and the `BINDINGS` constants in any
  file (names and groups only; in `app.rs` only its `BINDINGS`; in `motion/keys.rs` only naming fields, since Motion
  work is in flight on other branches). Not `tool.rs`: tools already have names.
- Every binding gets an id, a name and a group. Rebinding: click the keys to record new ones, a conflict names the
  other action and offers Replace, per-row reset, a switch to turn one off. Search by action or keys (with the
  no-match state), preset select ("After Effects (default)"), Restore defaults with `Confirm`.
- Overrides saved in prefs and set by `prefs_set`. `disabled_shortcuts` (keyed by keys today) keeps loading.
- `?` and "Keyboard shortcuts…" open `Section::Keyboard`; the old window goes.

**C · Canvas, Media, Storage** (branch `feat/settings-canvas-media`)
- Owns `settings/canvas.rs`, `media.rs`, `storage.rs`, and their behaviour in `canvas/` (`view.rs`, `snap.rs`,
  `selection_keys.rs`, `create.rs`), `media/`, `import.rs`, `trash.rs`.
- Canvas: new boards (dot grid, start zoom incl. "Fit the content", minimap), editing (snap to grid, snap to other
  items, double-click adds a note, keep the tool after use), nudge small and big step (pen: 1 and 10 px; today the
  constants are 4 and 40). Fill `preferences_menu_rows`.
- Media: videos playing at once (the `MAX_PLAYING` budget, default 6), play GIFs, video sound, ffmpeg and pdftoppm
  found or missing (`StatusPill`, detected on a worker), images on import.
- Storage: disk use by kind (`StorageMeter`), clear cache (toast `LCZli`), empty the trash after N days, empty
  trash with `Confirm` (danger), project folder.

**D · Agent and MCP, Notifications, Language and region** (branch `feat/settings-agent-region`)
- Owns `settings/agent.rs`, `notifications.rs`, `region.rs`, the app's `remote.rs`, `reminders.rs`, `calendar.rs`,
  `clock.rs`, a new `canvas/agent_cursor.rs` (plus one call line in `canvas/mod.rs`), and additive live-protocol
  changes in `fc-core/src/remote.rs` and `fc-mcp/src/lib.rs` if client names are needed.
- Agent and MCP: server status (`StatusPill`), start and stop; let agents edit (off: reads only); ask before an
  agent deletes; show the agent's cursor; connected clients (`AgentClient`: connected, idle, error, "fc-mcp is
  older than the app"); no agent connected state (`yIWuV`); server stopped state (`rlRDZ`); the MCP config to copy.
- Notifications: task reminders, agent finished, comments and mentions, sound, desktop notifications with "Send a
  test", email disabled ("Sign in to get email.").
- Language and region: language (English, "More languages later."), date format, 24 / 12 h, first day of the week
  (`calendar.rs` starts on Monday today), time zone (follows this computer).
