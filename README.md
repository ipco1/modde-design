<img src="assets/icon.svg" width="64" height="64" alt="">

# Frankencanvas (kiroween1)

A Kiroween hackathon app: **Milanote + Storyflow + Pen + Figma, with a pinch of Motion**, stitched onto one
infinite canvas, written in Rust (egui/eframe).

The app is built around a **mood board**, with three modes from the start: Draft (the mood board), Design and
Motion. Story plugs into them later.

> **Status: work in progress.** Milestone 1 (mood board) is half built. The core model and the media back end are
> done and tested. The UI that uses them (canvas cards, projects sidebar, import, toolbar) is not wired up yet.
> Agents: read [`AGENTS.md`](AGENTS.md) first.

## Use it from your agent (MCP)

Every action you can do in the app is also an MCP tool. Point your harness at `fc-mcp`; see
[`crates/fc-mcp/README.md`](crates/fc-mcp/README.md). With the app open on the same project you'll see the agent work live.

```json
{ "mcpServers": { "frankencanvas": { "command": "/path/to/target/debug/fc-mcp", "args": ["--project", "~/Documents/Frankencanvas"] } } }
```

## Run

```bash
cargo run                            # opens ~/Documents/Frankencanvas (or $FRANKENCANVAS_HOME)
cargo run -- /tmp/fc-test            # a throwaway project folder
cargo build --workspace              # also builds fc-mcp, which your harness starts
cargo test --workspace
cargo clippy --workspace --all-targets
```

Release downloads include `ffmpeg`, `ffprobe` and `ffplay` next to the app (see `docs/FFMPEG-NOTICE.md`). When you
build from source, video and audio need them on `PATH`; without them, video cards show a poster placeholder.

A project folder looks like this:

```text
<root>/
  workspace.json      all projects, boards and folders
  assets/<hash>.ext   imported images, GIFs and videos (deduplicated by content hash)
```

## Progress

Milestone 1, mood board. Full checklist in [`docs/TODO.md`](docs/TODO.md), session log in [`docs/HISTORY.md`](docs/HISTORY.md).

| Part | State |
|:--|:--|
| Workspace: projects with nested boards and folders, move, rename, delete | Done, tested |
| Walls (Milanote columns): stacking, auto height, insert/detach | Done, tested |
| Assets: kind by magic bytes, hash-named copy, dedupe, size probe | Done, tested |
| Project folder: atomic save/load of `workspace.json`, migration from old `.frank.json` | Done, tested |
| Media cache: images and animated GIFs decoded off the UI thread | Done, tested, not used by the canvas yet |
| Video: muted looping playback through an `ffmpeg` child process | Done, not used by the canvas yet |
| Theme: v3 light tokens, Inter + Geist Mono fonts | Done, applied |
| Icons: official Phosphor duotone SVGs rasterized with resvg | Done, not used by the UI yet |
| Canvas: image/GIF/video/wall/board cards in v3 style | To do |
| Projects sidebar, breadcrumb, back navigation | Stub |
| Import: drag & drop, paste, file picker | Stub |
| Floating bottom toolbar | Stub |

Later, in order: story (scenes, choices), design tools (frames, auto layout), motion timeline
(parked in `crates/fc-app/parked/timeline.rs`, not compiled).

## Layout

```text
crates/
  fc-core/   document model, no UI dependencies
    model.rs       items, links, hit testing, paths
    workspace.rs   projects + nested boards/folders
    wall.rs        wall layout
    assets.rs      media import into the project folder
    project.rs     project folder load/save
    history.rs     undo/redo by snapshots
  fc-app/    desktop app (egui/eframe)
    app.rs         shell and state
    canvas.rs      camera, rendering, tools
    media/         decode/cache (mod.rs, still.rs) and video (video.rs)
    projects.rs, breadcrumb.rs, import.rs, toolbar.rs   mood board UI (stubs)
    theme.rs, icons.rs, assets/                          tokens, fonts, Phosphor icons
docs/
  research/   Milanote, StoryFlow Editor, storyflow.so, Pen
  design/     briefs and exports of the Pencil frames
kiroween thing.pen   Pencil design file (v1 bi8Au, v2 qRWlK / gdhY3 / Nufg1, v3 T0uGix, icon sheet x2tmo)
```

The visual reference for the mood board is the v3 frame `T0uGix` in `kiroween thing.pen`
(export: `docs/design/frankencanvas-v3.png`).

## Third-party assets

- Fonts (SIL Open Font License 1.1, licence files next to them in `crates/fc-app/assets/fonts/`):
  [Inter](https://github.com/rsms/inter) (`Inter-OFL.txt`) and [Geist and Geist Mono](https://github.com/vercel/geist-font)
  (`Geist-OFL.txt`, `GeistMono-OFL.txt`), each in Regular, Medium and SemiBold. They are compiled into the app and
  `fc-mcp`, so Design text measures and renders the same everywhere.
- Icons: [Phosphor](https://phosphoricons.com) regular SVGs (MIT).

## Known issues

- `cargo build` prints about 29 dead-code warnings because the new media and icon modules are not wired into the UI yet.
- Closed non-convex paths fill incorrectly (egui only fills convex polygons). `lyon` would fix it.
- The canvas still draws the old prototype items with some emoji glyphs (`▶`, `◆`). They go away with the v3 cards.
