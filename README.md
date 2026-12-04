<picture>
  <source media="(prefers-color-scheme: dark)" srcset="crates/fc-app/assets/brand/lockup-dark.png">
  <img src="crates/fc-app/assets/brand/lockup-light.png" height="36" alt="Modde">
</picture>

# Modde

**Mood board, design and motion in one place.** · [modde.design](https://modde.design)

Modde is a desktop app where a creative project lives from the first reference to the finished animation. You
collect what inspires you on a **Draft** board, lay out the screens in **Design**, animate them in **Motion**, and
send the result back to the board, where friends leave comments and your team works with you live. Your AI agent
works in the same project through MCP, as one more member of the team.

Nothing is exported from one tool and imported into the next. The colours you picked from a photo become the
design's variables, the frame you animate is the frame you designed, and the animation shows up on the mood board
next to the references it came from.

Built in Rust for **Kiroween 2026**, category Frankenstein: Milanote + Storyflow + Pen + Figma, with a pinch of
After Effects, stitched onto one infinite canvas.

> **Status:** v0.1.8, a hackathon build. The agent scenarios pass end to end; most screens have not yet been
> tested by people outside the team. See [Status](#status).

## One project, one flow

```text
  Inspire              Design                Animate               Share
  ┌──────────────┐     ┌──────────────┐      ┌──────────────┐      ┌───────────────────┐
  │ Draft board  │ ──► │ Design space │ ──►  │ Motion       │ ──►  │ back on the board │
  │ references,  │     │ frames, auto │      │ keys, curves,│      │ playing preview,  │
  │ palette,     │     │ layout,      │      │ timeline,    │      │ comments, live    │
  │ story, tasks │     │ components   │      │ export       │      │ session, present  │
  └──────────────┘     └──────────────┘      └──────────────┘      └───────────────────┘
          ▲                                                                  │
          └──────────── feedback from friends, teammates and your agent ─────┘
```

A project holds all three modes. A design space is a card on a Draft board: "Open in Design" (or a double-click)
takes you in. Right-click a frame › "Animate in Motion" opens it in Motion, and "Send to Draft" puts its playing
preview back on the board. The
breadcrumb always says where you are: Project / File / Page / Frame.

## Draft: collect and think

The mood board comes first. It is built to hold a real project: 100+ images, 20–30 videos, 40+ GIFs and hundreds
of notes on one board, decoded off the UI thread at the size shown, with a budget for playing videos.

- Drop, paste or pick images, GIFs, videos, audio, PDFs and files; they are copied into the project and
  deduplicated by content.
- Paste a link for a preview card; YouTube and Vimeo play in a mini player. Search Openverse's free images from
  the built-in image bank, with author and licence kept on every card.
- Notes and headings with rich text (written as Markdown, shown without the markers), columns, free walls, zones,
  labels, colour swatches, font cards and "Extract palette" from any image.
- Boards inside boards, each card with a thumbnail and a summary of what is inside.
- Story: scenes linked by choices (Storyflow style), walked through in a preview window.
- To-dos, a kanban and tables with formulas, with due dates, assignees, reminders, My tasks and a calendar.
- Masonry, align, make room, lock, search, trash, version history and present mode.

## Design: screens for the web

Design mode aims at web pages, as a peer of Figma, Pencil and paper.design.

- Frames with presets, auto layout (flex and grid, hug, fill, wrap), constraints, pages, layers, rulers and guides.
- Shapes, pen and vector edit, booleans, groups and masks, stacked fills and strokes, gradients, image fills, effects
  and blend modes.
- Text with any installed font or any Google Fonts family; a project carries the font files it uses, so it renders
  the same on another computer.
- Components with variants, properties and overrides; colour and number variables in collections with modes (light
  and dark) and aliases; text styles.
- Comment mode, as in Figma: pins with the author's avatar, threads, reactions, @mentions, resolve.
- Hand-off: SVG, HTML + CSS, HTML with Tailwind and React, with the assets and the fonts. Sketch files import as
  pages.

## Motion: animate what you designed

Motion is motion design (Figma Motion, Rive), with an After Effects timeline.

- The screen follows After Effects and DaVinci Resolve: a page and frame browser on the left, the viewer and its
  transport in the centre, Design's properties on the right with the output section on top, and the timeline at
  the bottom (composition tabs, layer bars, graph editor, render queue).
- Keys with the diamond or auto-key, easing presets, springs, curved motion paths, trim paths, staggered layers,
  nested compositions, and animated components (every instance plays the main's animation).
- After Effects shortcuts by default, every one of them customisable.
- Timed comments: a note pinned to an instant or a stretch of the composition.
- Export MP4, GIF, WebM with transparency, PNG sequences and Lottie; "Send to Draft" puts a linked, playing preview
  card on the board, which opens in a lightbox with "Edit in Motion".

## Feedback and teamwork

- **Comments** on any board, frame or area, and on an instant in Motion. Friends reply, react and resolve; the
  comment panel filters Open and Resolved and searches by person.
- **Live sessions.** Share › Live session starts a room and gives you an invite link
  (`https://<server>/join/<room>?invite=…`). Click it or paste it into the app to join. Everyone sees the others'
  cursors and edits; undo stays per person; images travel by content hash, never as a path on someone's disk.
  - *Host on this computer*: the app runs its own server (`modde-design serve`) and the bundled `cloudflared` opens a
    public link. Nothing to install.
  - *modde.design*: our hosted service, free until said otherwise. The Share window lists it when it is online.
  - A server of your own: run `fc-server` on a VPS (below) and set `collab_server` in the preferences file or the
    `FRANKENCANVAS_SERVER` environment variable. There is deliberately no screen for it.
- **Tasks with people**: assign a to-do or a kanban card, set a date, see it in My tasks and the calendar.
- **Present** a board to a client full screen, with arrows and Esc.
- **Every change has an author.** People and agents each undo their own work; an agent's whole turn undoes in one
  step. Deleted things go to the trash.

## Your agent on the team (MCP)

Every action you can do in the app is also an MCP tool (about 390 of them), so the agent in your harness (Kiro over
ACP, Claude Code, any MCP host) can build a mood board, lay out a screen or animate it next to you. With the app open
on the same project you watch it work live, and one Ctrl+Z takes its turn back.

The app is the MCP server: `modde-design mcp` serves MCP over stdio without opening a window. Settings › Agent and
MCP › Copy config gives the config with the app's full path:

```json
{ "mcpServers": { "frankencanvas": { "command": "/path/to/modde-design", "args": ["mcp", "--project", "~/Documents/Frankencanvas"] } } }
```

Tools, options (`--toolset draft`, `--offline`) and harness setup: [`crates/fc-mcp/README.md`](crates/fc-mcp/README.md).

## Get it

**Download:** [GitHub Releases](https://github.com/ipco1/kiroween1/releases). The archive holds `modde-design` (the
app, the MCP server and the room server in one executable), `ffmpeg`, `ffprobe`, `ffplay` and `cloudflared`.

**Build from source** (Rust 1.85 or newer, for the 2024 edition):

```bash
cargo run                            # opens ~/Documents/Frankencanvas (or $FRANKENCANVAS_HOME)
cargo run -- /tmp/fc-test            # a throwaway project folder
cargo build --workspace              # every crate, including fc-mcp and fc-server
cargo test --workspace
cargo clippy --workspace --all-targets
```

From source, video and audio need `ffmpeg`, `ffprobe` and `ffplay` on `PATH` (without them a video card shows its
poster), PDF pages need `pdftoppm`, and Host on this computer needs `cloudflared`.

Run the room server on a VPS:

```bash
modde-design serve --bind 0.0.0.0:7430 --data /srv/modde --admin-token "$(openssl rand -hex 24)"
cargo run -p fc-server -- --bind 0.0.0.0:7430 --data /srv/modde --admin-token "$(openssl rand -hex 24)"   # same flags
```

See [`crates/fc-server/README.md`](crates/fc-server/README.md).

A project folder:

```text
<root>/
  workspace.json      every project, board, design space and composition
  assets/<hash>.ext   imported images, GIFs, videos and fonts (deduplicated by content hash)
```

## Status

Progress is measured by scenarios: a real job with numbers set before building, run end to end
([`docs/ROADMAP.md`](docs/ROADMAP.md)).

| Area | Where it stands |
|:--|:--|
| Design, agent side | DA1–DA11 pass: a CRM screen from a brief, restyle to dark, edit by name, components, phone version, SVG/HTML hand-off, a screen from the mood board, a design system, grid layouts, fonts that travel, pages |
| Motion, agent side | MOA1–MOA7 pass: staggered intro, MP4/GIF export and Send to Draft, edit by name, animated components, springs and paths, scenes, Lottie and WebM |
| Mood board | Load check passes (110 images, 25 videos, 40 GIFs, 300 notes at 2.2 ms a frame, debug build); "build me a mood board" from Kiro (MA1) not run yet |
| People | The first-15-minutes checklists for Design (DP1) and Motion (MOP1) are ready; nobody outside the team has run them |
| Collaboration | Live sessions, invite links, presence, Host on this computer and comments are built and tested in code; not yet tried by two people on two machines |
| Sample project | *Hollow Pines*, a launch kit that uses all three modes, is being made ([brief](docs/agents/sample-project.md)) |

Session log: [`docs/HISTORY.md`](docs/HISTORY.md). Backlog: [`docs/TODO.md`](docs/TODO.md).

## Built with Kiro

The [`.kiro/`](.kiro) folder is how this project was built:

- **Steering** (`.kiro/steering/`): what Modde is and the flow it protects (`product.md`), the stack and what "done"
  means (`tech.md`), who owns which files (`structure.md`) and the interface rules (`ui.md`).
- **Specs** (`.kiro/specs/`): `kiroween-cut` (the first cut: mood board, operation log, MCP, SVG export, basic
  Design) and `one-place` (the flow between Draft, Design and Motion, feedback and teamwork).
- **Skills** (`.kiro/skills/`): `mcp-parity` (every user action is a Command and an MCP tool) and `code-style`
  (readable Rust, built for heavy boards, ready to sync).
- **Custom agent** (`.kiro/agents/frankencanvas.json`) with hooks: git state and the open scenarios on spawn, a
  `cargo check` after writes, clippy and a HISTORY reminder when a turn ends.
- **Parallel agents** in worktrees, each with a brief (`docs/agents/`) and a reviewer, and the app's own MCP server
  driven by Kiro in the scenario scripts (`scripts/scenarios/`).

## Repository layout

```text
crates/
  fc-core/    the document model and every Command; no UI dependencies
  fc-app/     the desktop app (egui/eframe): canvas, Draft cards, design/, motion/, collab/, comments, settings
  fc-mcp/     the MCP server: one tool per Command, live through the running app
  fc-sync/    live collaboration engine, no I/O: protocol, room (server side), replica (app side)
  fc-server/  the room server: WebSocket rooms, invite links, a folder per room
  fc-render/  SVG to pixels (resvg) and composition video through ffmpeg
  fc-fonts/   installed fonts, the Google Fonts catalogue, embedding
  fc-net/     SSRF-safe HTTP fetches: link previews, map tiles, the image bank
docs/         roadmap, history, scenarios, design notes and kit exports (docs/design/interfaz/)
scripts/      limited and remote builds, scenario runners
modde ui.pen  the interface kit (Pencil), light and dark
```

Contributors and agents: read [`AGENTS.md`](AGENTS.md) first. Code and crates still say Frankencanvas, the
project's code name, until the rename lands.

## Licence and third-party assets

Modde is licensed under [AGPL-3.0](LICENSE).

- Fonts (SIL Open Font License 1.1, licence files next to them in `crates/fc-app/assets/fonts/`):
  [Inter](https://github.com/rsms/inter) (`Inter-OFL.txt`) and [Geist and Geist Mono](https://github.com/vercel/geist-font)
  (`Geist-OFL.txt`, `GeistMono-OFL.txt`), each in Regular, Medium and SemiBold. They are compiled into the app and
  `fc-mcp`, so Design text measures and renders the same everywhere.
- [Google Fonts](https://fonts.google.com): the app and `fc-mcp` list every Google Fonts family (1 961 in the
  snapshot of 2026-11-30, `crates/fc-fonts/data/google-fonts.tsv`, whose last column is each family's licence) and
  download a family's files from Google on first use; nothing of them is in this repository. A project that uses
  one carries a copy of its files in `assets/`, which their licences allow. The families keep their own licences
  and their designers' copyright:
  - [SIL Open Font License 1.1](https://openfontlicense.org): every family not named below (1 921).
  - [Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0) (35): Aclonica, Calligraffitti, Cherry Cream
    Soda, Chewy, Coming Soon, Crafty Girls, Crushed, Fontdiner Swanky, Homemade Apple, Irish Grover, Just Another
    Hand, Kosugi, Kosugi Maru, Kranky, Luckiest Guy, Maiden Orange, Montez, Mountains of Christmas, Permanent
    Marker, Rancho, Redressed, Roboto Slab, Rochester, Rock Salt, Satisfy, Schoolbell, Slackey, Smokum, Special
    Elite, Sunshiney, Syncopate, Ultra, Unkempt, Walter Turncoat, Yellowtail.
  - [Ubuntu Font Licence 1.0](https://ubuntu.com/legal/font-licence) (5): Ubuntu, Ubuntu Condensed, Ubuntu Mono,
    Ubuntu Sans, Ubuntu Sans Mono.
- Fonts installed on the user's computer are read where they are. A project copies one only when the font's own
  licence bits (OpenType `fsType`) allow installing or editing it; otherwise the project only names it.
- Icons: [Phosphor](https://phosphoricons.com) regular SVGs (MIT).
- Bundled programs in releases: FFmpeg ([`docs/FFMPEG-NOTICE.md`](docs/FFMPEG-NOTICE.md)) and cloudflared, Apache-2.0
  ([`docs/CLOUDFLARED-NOTICE.md`](docs/CLOUDFLARED-NOTICE.md)).

## Known issues

- Links and images dragged in from a browser don't drop on Linux (winit ignores non-file URIs on X11); paste them
  instead. Files drag in fine.
- On Linux the app runs on XWayland so file drops work; `FRANKENCANVAS_WAYLAND=1` opts out.
- The MCP tool list is about 1 MB of schemas; hosts that cap it can start the server with `--toolset draft`.
