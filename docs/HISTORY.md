# History of work (newest first)

Every agent adds an entry after each session: date, what changed and where, verified / not verified.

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
