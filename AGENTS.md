# AGENTS.md: instructions for every agent working on Frankencanvas

Read this file before you touch the repo. It holds the owner's standing instructions and feedback.
New feedback from the owner gets added **here, the moment it is given** (section 3), with the date.

## 1. Product

Frankencanvas is a Kiroween hackathon app: **Milanote + Storyflow + Pen + Figma, with a pinch of Motion**,
on one infinite canvas, written in Rust.

- **The program is built around a mood board.** Story, design and motion plug into it.
- **Three modes from the first release: Draft, Design and Motion** (owner, 2026-11-30). Motion is a launch mode, not
  a "later, if it makes the cut" feature: it is never shown disabled or "coming soon". Spec: `docs/motion-funciones.md`
  (local only, like the other specs; MO1-MO28, P0 cut in its Appendix B).
- Current priority, in order: (1) mood board, (2) story, (3) design tools, (4) motion. The order says what gets
  attention first; all three modes ship.
- Research (read before designing a feature; local only, gitignored): `docs/research/milanote.md`, `storyflow.md` (StoryFlow Editor),
  `storyflow-so/storyflow-so.md` (storyflow.so, includes video frames), `pen.md`.
- Visual direction: Pencil file `modde ui.pen` (the interface kit, light and dark). Foundations `kyKL4`, icons
  `VxxJu`, base components `EtTVv`, Draft components `hqWmw`, Design components `KELfE`, bars and panels `WEDZ9`,
  screens Inicio `brMHZ`/`ftQbq`, Draft `zZiQ3`/`XDzPi`, Design `b3W41`/`VWmoM`, extra states `B0kVK`/`F0fk3`
  (light/dark). The page is laid out in labelled rows, top to bottom: kit (cover, foundations, icons), components
  (base, Draft, Design, bars), components (Motion, menus and bars), screens Home + Draft, screens Design + extra
  states, screens Motion, settings · account · collaboration (`50 · Settings` `x4w1M`, `51 · Account` `tNvZS`,
  `52 · Collaboration` `CrUcg`, `53 · Collaboration servers` `nMwIp`; rows in `docs/design/settings-account-collab.md`). New frames go in the
  row of their kind. Every layer name is English too. Motion: components `kXscc`, bars and panels `MbAyr`, screens `smUKp`/`lABwq` (M-01 to M-09); its
  layout is the owner's (After Effects timeline, DaVinci-style page/frame browser, output section at the top of the
  properties panel). Context menus and floating bars: `eGS4e` (rules in `docs/design/menus-and-bars.md`; screens
  X-01 to X-09; built after Figma/FigJam, always dark). Every string in the kit is English. PNG exports: `docs/design/interfaz/` (`pantallas/<area>/<frame id>.png`, `componentes/`). The old v3
  frame survives in `docs/design/backup/` and `docs/design/frankencanvas-v3.png`.

## 2. How we work

- **Chat with the owner in Spanish**, short and direct. **Write files in English.**
- **Plan by scenarios (`docs/ROADMAP.md`).** Work is chosen and judged by scenarios: a real job, numbers decided
  before building, run end to end (agents through `scripts/scenarios/mcp_session.py`, which refuses a stale
  `fc-mcp`; people in the app). For a new area, first run the job for real and write a study, then the targets,
  then one API/UI shape after the tools that do it well (Pencil, Figma, Milanote), then code. Function lists
  (`docs/TODO.md`, `docs/design-gap.md`) are reference only: never report a share of them as progress, and tick a
  line only when a passing scenario uses it. "Done" for a UI change needs a person to have used it.
- Every decision has a source: the owner's words → owner's references → research docs → code → your judgment.
  When it is your judgment, say so and offer options.
- Flag anything invented (sample data, new UI, colours) in your report and with a `// ponytail:` comment in code.
- Don't overwrite or delete the owner's work without asking (Pencil frames, files). Build next to it.
- Verify before saying "done": `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings in your files), tests,
  and run the app when the change is visible. Say what you verified and what you could not.
- **Update `docs/HISTORY.md`** (newest first) after every work session: what changed, where, verified/not verified.
- Keep `docs/TODO.md` current: tick what you finished, add what you found.
- Keep `docs/MILESTONES.md` current: when a function you tick belongs to a milestone, update that milestone's row
  and counts. It holds the Kiroween order (M1–M5) and the submission checklist.
- **`.kiro/` is part of the repo.** Kiroween disqualifies a project without it, so never gitignore it and commit the
  skills there like code.
- **MCP parity (skill `.kiro/skills/mcp-parity/SKILL.md`):** every action a user can do must also
  exist as an MCP tool, usable over ACP/MCP from the user's harness. A feature is done only when it has a core
  `Command`, the UI emits that Command, there is an MCP tool for it and a test covers it. Load the skill before
  touching any user-facing feature.
- **Code style (skill `.kiro/skills/code-style/SKILL.md`):** readable code for someone who arrives
  without the project's history, and every feature built for the target load: 100+ images, 20–30+ videos, 40+ GIFs
  and lots of text on one board. Load the skill before writing or reviewing code.
- Design rules come from `~/Documents/design-work/isaac-dsgn.md`. The parts that apply here:
  - Chrome is grey. Colour only means something: content, people, state, plus **one** accent, Modde orange
    `#F25B02` (`brand/orange`; it was blue `#0070D6` until 2026-12-02). Canvas selection stays blue.
    Light and dark themes; every colour is a token function in `theme.rs` named after its pen variable.
  - Icons: **Phosphor regular**, official SVGs, one weight. Never use emoji as icons.
  - Text contrast ≥ 4.5:1. Never use `#A1A1AA` for text on white.
  - 4 px grid. Equal things are equal.
  - Motion explains a change. Nothing slides in sideways on load. First paint is a skeleton, revealed in place.
  - Respect reduced motion.

### Code layout (who owns what)

| Area | Files |
|:--|:--|
| Core model (no UI deps) | `crates/fc-core/src/` (`model.rs`, `workspace.rs`, `wall.rs`, `assets.rs`, `project.rs`, `history.rs`, `link.rs` + `link/route.rs`, `ids.rs`, `project_info.rs`, `board_settings.rs`, `origin.rs` (one credit for every item), `people.rs`, `migrate.rs` (file versions 1–4), `svg.rs`, `video.rs`) |
| Area commands | `Command::Project` in `project_info.rs` (+ `project_copy.rs`, `project_dashboard.rs`, `view_state.rs`), `Command::Board` in `board.rs` (+ `board_icon.rs`, `board_info.rs`), `Command::Items` in `items/` (locked rule, `clip.rs`, `paste_text.rs`, `sync.rs`), `Command::Arrange` in `arrange/`, `Command::Place` in `place.rs` + `place/`, `Command::People` in `people.rs`, `Command::Task` in `tasks/` (task list, shared tasks), `Command::RichText` in `richtext/command.rs`, `Command::Link` in `link.rs`, `Command::Image` in `kinds/image.rs`; tools in `crates/fc-mcp/src/tools/<area>.rs` |
| HTTP fetches (SSRF-safe) | `crates/fc-net/` (`fetch(url, Limits)`, `page.rs` previews, `tiles.rs` map pictures, `cards.rs` shared by app and MCP); app worker `net.rs`, web cards UI `web.rs` |
| Item kinds (DR5) | `crates/fc-core/src/kinds/<kind>.rs` (data + `<Kind>Command`; `kinds::asset_ids` and `prepare_new` list every kind), `crates/fc-mcp/src/tools/<kind>.rs`, `crates/fc-app/src/canvas/cards/<kind>.rs` (+ `cards/<kind>/` for big ones: kanban, table, todo). Table formulas: `fc-core/src/formula.rs` |
| Operations, undo, authorship | `crates/fc-core/src/journal.rs`, `author.rs`, `history.rs` |
| Colours and palette (DR6.1) | `crates/fc-core/src/color/` (`ColorRef`, `Color16`, `palette.rs`, `convert.rs`, `names.rs`, `extract.rs`) |
| Rich text (DR6) | `crates/fc-core/src/richtext/` (Markdown dialect, edits, completions), `crates/fc-app/src/richtext/` (layout, cache, editor, popup, emoji); cards use it through `canvas/rich_card.rs` |
| App shell & state (lead only) | `crates/fc-app/src/app.rs`, `main.rs`, `crash.rs` (crash log), `build.rs` (Windows stack), both `Cargo.toml`s |
| Canvas | `canvas/` (map and how-tos in `canvas/README.md`): view (`index.rs`, `camera.rs`, `grid.rs`, `minimap.rs`, `scrollbars.rs`, `snap.rs`), input (`pointer.rs`, `drag.rs`, `create.rs`, `select.rs`, `selection_keys.rs`), lines and ink (`links.rs`, `connectors.rs`, `draw_mode.rs`, `ink.rs`), menus (`menu.rs`, `selection_menu.rs`, `arrange_menu.rs`, `image_menu.rs`, `view_menu.rs`), text (`editor.rs`, `format_bar.rs`), item kinds in `canvas/cards/`, one file each |
| Tools and shortcuts | `tool.rs` (the `TOOLS` table), `shortcuts.rs` (joins each area's `BINDINGS`; scopes `Always`, `App`, `Canvas`) |
| Areas | `dashboard/` (DR1), `resume.rs` (reopen where you left off), `boards/` (DR2 settings, icons, back/forward; `deep_link.rs` opens `fc://` links, `instance.rs` hands a second launch's link to the running app, `scheme.rs` registers `fc://` with the OS, `window.rs` boards and pages in their own windows over `app/view_swap.rs`), `clipboard/` (DR4.5), `page_editor.rs` (DR5.3), `image_viewer/` (DR5.5 viewer, crop, gallery), `swatch_font/` (DR5.11–5.12 palette, fonts, eyedropper), `my_tasks.rs` + `calendar.rs` (DR8.4–8.5 My tasks, calendar), `reminders.rs` (DR8.2 notices), `task_fields.rs` (assign someone new, shared task), `clock.rs` (local time), `color_picker.rs` (shared widget) |
| Inspector | `inspector.rs` (per-kind Content comes from the kind's card; `inspector/design.rs` in design spaces) |
| Design mode | `design/` (`mod.rs` mode and navigation, `layers.rs` left panel, `frames.rs` containment cache, `empty.rs` G-01, `export.rs` SVG actions); core `kinds/frame.rs`, `layers.rs`, `typeface.rs`, `export/svg.rs`; tools `fc-mcp/src/tools/design.rs` |
| Projects sidebar + breadcrumb | `projects.rs`, `breadcrumb.rs` |
| Top bar | `topbar.rs` (+ `topbar/share.rs` Share modal, `topbar/panels.rs` hidden interface and compact window) |
| Media decode/cache | `media/mod.rs`, `media/still.rs` (images, SVG), `media/video.rs`, `media/audio.rs` (ffplay), `media/pdf.rs` (pdftoppm) |
| Import (drag & drop, paste, picker) | `import.rs` (one upload picker, `open_upload_dialog`) |
| Toolbar | `toolbar.rs` (the bar is `toolbar::BAR` / `BAR_COMPACT`, tools come from `tool::TOOLS`) |
| Theme & icons | `theme.rs`, `icons.rs`, `crates/fc-app/assets/` (+ `assets/board-icons/`); kit components in `widgets.rs` + `widgets/`, `toast.rs`, `banner.rs`; user preferences `prefs.rs` |
| Commands / queries / live protocol | `crates/fc-core/src/command.rs`, `query.rs`, `remote.rs` |
| App live socket | `crates/fc-app/src/remote.rs` |
| MCP server | `crates/fc-mcp/` (see its README) |
| Design mode | `crates/fc-app/src/design/` (mode, frames, layers, assets, font picker, typefaces, flyouts, rulers, overlay, groups, vector edit, export), `inspector/design.rs` + `inspector/design/` + `inspector/design_paint.rs`, `canvas/vector_paint.rs`; core `kinds/{frame,group,polygon}.rs`, `paint.rs`, `vector/`, `typography.rs`, `auto_layout.rs` + `auto_layout/`, `ruler_guides.rs`, `export/svg.rs` + `export/svg/`; tools `fc-mcp/src/tools/{design,layout,vector}.rs`; the agent node tree core `design_tree/` (read, apply, check, text), `variables.rs`, `text_metrics.rs`, `kinds/icon.rs`, tools `fc-mcp/src/tools/design_tree.rs`, render `fc-mcp/src/render.rs` |
| Free walls, zones, present, export | core `kinds/{free_wall,zone}.rs`, `project_archive.rs`, `space_card.rs`; app `canvas/cards/free_wall.rs`, `present.rs`, `board_export.rs`, `prefs_window.rs`, `boards/space_card.rs`; tools `fc-mcp/src/tools/{free_wall,output}.rs` |
| Image bank, web player | `fc-net/src/image_bank.rs`, app `web/image_bank.rs`, `web/player.rs`, tool `fc-mcp/src/tools/image_bank.rs` |
| Fonts (installed, Google Fonts, embedding) | `crates/fc-fonts/` (`installed.rs`, `catalogue.rs` + `data/google-fonts.tsv`, `google.rs`, `obtain.rs`, `usage.rs`, `search.rs`); app `swatch_font/{fonts,carry,previews}.rs`, `design/font_picker.rs`; tools `fc-mcp/src/tools/font.rs` |
| Motion mode | `crates/fc-app/src/motion/` (`mod.rs` mode, layout, playback; `browser.rs` pages and frames; `viewer.rs` posed draw and in-place editing; `bars.rs` toolbar and transport; `properties.rs` Output at the top and key diamonds; `timeline/` tabs, layer rows, graph editor; `render.rs` render queue worker; `keys.rs` After Effects shortcuts, scoped to Motion; `edit.rs` every `Command::Motion` the screen sends; `lightbox.rs` Draft lightbox; `tests.rs` MOP1 steps), Draft card `canvas/cards/frame_preview.rs` + `media/frame_preview.rs`; core `motion/` (`composition.rs`, `easing.rs`, `evaluate.rs`, `pose_cache.rs`, `output.rs`, `apply/`, `read.rs`), `kinds/frame_preview.rs`; tools `fc-mcp/src/tools/{motion,motion_output}.rs` |
| Renders (rasters, composition video) | `crates/fc-render/` (`raster.rs` SVG → pixels with resvg and the shared fonts, `video.rs` MP4/GIF/PNG sequence through ffmpeg), used by fc-app and fc-mcp |
| Parked (not compiled) | `crates/fc-app/parked/` (Draft's old item-key timeline) |

Rules for parallel agents:
- At most **two** sub-agents run at the same time (owner, 2026-12-02, lowered from five).
- **One build at a time, 5 cores, 8 GB** (owner, 2026-12-02). On the Linux machine every cargo command goes through
  `scripts/cargo-limited.sh` (`scripts/cargo-limited.sh build --workspace`, the same for `test`, `clippy` and `run`):
  a lock lets one build run while the others wait, and a systemd scope caps it at cores 0–4 and 8 GB. It builds into
  the main checkout's `target/`; a worktree never gets its own (that recompiles every dependency, ~12 GB). On
  Windows the twin is `scripts/cargo-limited.ps1`. Because `target/debug/fc-mcp` is
  shared, a scenario run copies it right after building and passes the copy: `FC_MCP=/tmp/fc-mcp-<branch>`
  (`mcp_session.py` reads it), so the other worktree's build can't swap it mid-run. `/tmp` lives in RAM on this
  machine: delete the copy (and any browser profile a check made) when the run ends.
- **Build fewer times** (each `test --workspace` is ~90 s and queues on the lock). While working: `check -p <crate>`
  and `test -p <crate> <filter>`. Once at the end: `clippy --workspace --all-targets` and `test --workspace`; a
  separate `build --workspace` adds nothing (`test` builds everything). The dev profile lives in `Cargo.toml`: never
  override it in a local `.cargo/config.toml`, or that checkout and the worktrees rebuild each other's cache.
- **Specs are local files in the main checkout**, not in worktrees: read them by absolute path
  (`/home/longrun/.t3/projects/kiroween1/docs/motion-funciones.md`, `design-funciones.md`, `draft-funciones.md`,
  `docs/research/`).
- **A brief names** the tracker row, the files, what to test, and what "done" means (`docs/HISTORY.md` entry,
  build limits, no merge into `main`).
- **Few worktrees.** Make one only when two agents work at the same time, remove it (`git worktree remove`) as soon
  as its branch is merged, and delete merged branches. The disk filled up once with 45 of them.
- Edit **only** the files you were assigned.
- If you need a change elsewhere (a new field on `FrankApp`, a new dependency, a core API), don't make it. Put it under
  "Requests for the lead" in your final report.
- Don't commit. The lead reviews and commits.
- Shared `target/`: if cargo says "Blocking waiting for file lock", wait.
- **Every model change goes through `app.dispatch(Command)`** (MCP parity). `ws_op` no longer exists.
  Navigation goes through `app.open_board(id)` / `app.go_up()` (see `app.rs` module docs).

### Gotchas
- `app.ws.boards[app.current].doc` is stale while that board is open; read `app.doc` for the current board.
- Commands run `wall::layout` themselves when wall contents change. Don't call it from UI code.
- New user action = new `Command` variant + its `apply` arm + core test + an fc-mcp tool. `tool_name()` in fc-mcp is an
  exhaustive match, so a new variant won't compile until it has a tool.
- Card text: pass world-unit font sizes to `Geo::galley`/`line_mid`, which scale them by the zoom.
- Linux: the app runs on XWayland so OS file drops work (winit has no Wayland DnD). `FRANKENCANVAS_WAYLAND=1` opts out.
- Screenshots: capture **only the app window** (`hyprctl clients -j` for its geometry, and check it's on the active
  workspace and focused). Never capture the whole desktop.

### Commands

```bash
cargo run                           # the canvas; opens ~/Documents/Frankencanvas (or $FRANKENCANVAS_HOME)
cargo run -- /tmp/fc-test           # a throwaway project folder
cargo run -p fc-mcp -- --project /tmp/fc-test   # MCP server (stdio); live if the app has that project open
cargo test --workspace              # plain cargo build/test/clippy only cover fc-app (default-members)
cargo clippy --workspace --all-targets
```

## 3. Owner feedback log (newest first)

- **2026-12-04 (onboarding, and no "Frankencanvas" on screen)**
  - "Haz un diseño de un onboarding de la app en Pencildev" → "construye el onboarding": the first run shows the
    onboarding of `54 · Onboarding` (`mzJBQ`, notes in `docs/design/onboarding.md`) and then opens the sample project.
  - "Revisa en donde muestra la app frankencanvas y cámbialo por modde": no visible string, message, export header
    or MCP text a person or an agent reads says Frankencanvas. Internal names (crates, data folders, env vars,
    socket and prefs paths) keep it until the code rename.

- **2026-12-04 (a sample project that ships)**
  - "Cuando se manda, la idea es que venga con un proyecto de ejemplo que esté bien hecho, que sea para el video
    también." The app ships one polished sample project, opened on a first run and from "Open sample project", and
    the demo video uses it. Concept and tracks: `docs/agents/sample-project.md` (Hollow Pines, the lead's choice).

- **2026-12-04 (one executable, modde-design)**
  - "El compilado se sigue llamando fc-x, que sea el principal modde-design" → "modde-design sí": the app's
    executable is `modde-design` (`modde-design.exe` on Windows; this replaces "modde.exe" from earlier the same
    day), and it is the only program in the release besides ffmpeg and cloudflared: `modde-design mcp` is the MCP
    server and `modde-design serve` the room server. `fc-mcp` and `fc-server` still build for development and VPSs.
  - Share shows only what works: no public read-only link, embed code, board link or disabled invite ("que tenga
    coherencia"). `cloudflared` ships with the app; nothing asks the user to install it.
- **2026-12-04 (comments, Figma's way)**
  - "Haz una rama en la cual miras esto y mejoras el sistema de collabing, concretamente el de comments" (kit
    `CrUcg`), with the full comment behaviour: C mode and balloon icon, Shift+C hides all, the right panel becomes
    the thread list (Open / Resolved, search, sort), pins with the author's avatar at a fixed screen size and
    clusters, hover preview, one popover at a time (✓ resolve, ••• Copy link / Mark as unread / Delete thread, ✕),
    per-message ••• Edit "(edited)" / Delete, reactions, reply with @, emoji and ↑, point or area, tied to the frame
    it is placed in, pins dragged to move. Spec and decisions: `docs/design/comments-behaviour.md`; branch
    `comments/v2`.

- **2026-12-04 (QA Modde v0.1.5, second list)**
  - "Este es el nuevo QA file. Revisa lo que ya está hecho y solo procede con arreglar lo que falta." Done items
    and the open bugs: `docs/agents/qa-0.1.5b.md`. Two Sonnet 5.5 (high) agents on Kiro SEIS (the standing limit
    of two), remote builds only.
  - Trim paths: the fill stays whole and the trim cuts the stroke, as in Rive (lead's reading of "the fill
    disappears"; flagged for the owner).
  - Text in Design: dragging a corner resizes the text box; the scale tool (K) scales the text. Rotating an auto
    layout frame turns its children with it. A Hug auto layout can be resized from its corners.

- **2026-12-04 (Design as the kit, five agents)**
  - "Tiene que ser igual o mejor que lo que sale en Node ID: KELfE. Spawnea agents de sonnet y compila remote."
    Design mode must match `05 · Design components` (`KELfE`) or improve on it, and an improvement must be argued
    and flagged. Five Sonnet 5.5 (high) agents on provider Kiro SEIS, one track each from
    `docs/agents/design-kit-match.md`, remote builds only. This replaces "at most two" for this job.

- **2026-12-04 (Design components)**
  - "Nuestro sistema de components en design nos están dando feedback que carece demasiado y es muy malo, hasta el
    punto de borrarlo." Not deleted: its core (overrides, sync) is rebuilt from our own behaviour spec,
    `docs/design/components-spec.md`. No outside code, tests or file structure are copied, and no reference project
    is named in any file.
  - "Empieza a armarlo así mismo porque el actual está malo, spawnea sonnet 5.5 high": one Sonnet 5.5 (high) agent
    on provider Kiro SEIS builds the spec's core (C1–C7, C9), remote builds only (`docs/agents/components-rebuild.md`).
    The UI (section 8) follows once it lands.

- **2026-12-04 (collaboration up to cloudflared, two agents)**
  - "Spawnea 2 agentes de sonnet 5.5 high para que hagan hasta el nivel de cloudflared p2p y ya después hacemos lo
    de modde.design service en unas horas." Two Sonnet 5.5 (high) agents on provider Isaac, from `collab/v1`: one
    builds the server (`fc-server`) and the slice 1 review fixes, the other the app side (Share live, Join, presence,
    Host on this computer with `cloudflared`, `collab_*` tools). New dependencies for this (tokio, axum, tungstenite)
    are approved. The modde.design service comes after.

- **2026-12-04 (QA Modde v0.1.5, six Kiro agents)**
  - QA list "QA Modde v0.1.5" (brief `docs/agents/qa-0.1.5.md`). "Hay bugs de esa lista arreglados, omite esos y
    procede los que no están arreglados. Usa kiro sonnet 5.5 high y compilador remoto." Six Sonnet 5.5 (high)
    agents on provider Kiro SEIS, one track each (the sixth for the Motion pen), remote builds only. This replaces "at most two" for this job.
  - Motion: only the unified Scale row (X and Y together); separated, just Scale X and Scale Y. No proportional
    Scale row beside them (answers "one or two Scale rows", 2026-12-04). Anchor Point never separates.
  - Motion's properties panel: Position and Scale unified with a link/unlink button, like Figma's W/H in Layout.
  - Design and Motion: several strokes per shape, like Figma, stacked (the top one covers the one below; a wider
    lower stroke shows its excess), each with its own weight. Fills and strokes have an eye and a minus per row.
  - Breadcrumb in Design and Motion: Project / File / Page / Selected frame.

- **2026-12-04 (Motion P1, seven agents)**
  - "Haz esto [the Motion P1 list: curves, viewer, timeline, what can be animated, output, shortcuts, timed
    comments], 1 agente para cada uno … compila remoto también." Seven Sonnet 5.5 (high) agents on provider Isaac,
    one per area, at the same time as the three bug agents; remote builds only. This replaces "at most two" for
    this job. Agents don't edit `modde ui.pen` (seven at once would collide); missing UI follows the nearest kit
    component and is flagged.

- **2026-12-04 (bug list: Draft and Motion, Sonnet agents)**
  - "Eliminar la opción de crear nuevas carpetas, ya que tiene la misma función que los boards": no way to create
    a folder anywhere (menus, project tree, MCP). Folders in existing files still open and work.
  - Draft's design space card: "Open in Design" must take you into Design mode.
  - Motion: Position, Scale and Anchor show as one row each with X and Y together; "Separate dimensions" (right
    click) splits a row into X and Y, as in After Effects. Unified is the default.
  - Motion's right properties panel must not get cut off when scrolled to the bottom.
  - "Spawnea agentes sonnet 5.5 high para que las hagan": three Sonnet 5.5 (high) agents on provider Isaac, one
    per track. This replaces "at most two" for this job.

- **2026-12-03 (no Markdown while editing)**
  - "Esto no tiene que pasar, o sea no se tiene que ver que es **" (a note showing `****Text**` while edited). Text
    editing is WYSIWYG: no Markdown marker shows, around the caret either (`**`, backticks, link addresses, `# `,
    `- `). The source stays Markdown; the editor hides it and steps over it.

- **2026-12-03 (Design web rows, eight Isaac agents, compile once)**
  - "Spawnea con el provider Isaac modelos sonnet 5.5 high que hagan el To build in scope for web pages … primero
    programa todo … al final haces 1 test compilando todo junto … después testamos a mano mañana." Eight tracks
    (`docs/agents/design-web-8.md`) write code with no cargo at all; the lead merges and compiles once. This
    replaces "verify before done" for this run only.

- **2026-12-03 (menus and floating bars, four agents)**
  - "Spawnea 4 agentes, primero haz todo el código, non stop y al final testea si compila. 4 agentes opus 5.5
    medium." Four sub-agents (Opus, medium effort) at the same time for the `eGS4e` menus and floating bars and
    the Design space card; they write all the code first and compile once at the end, through
    `scripts/remote-cargo.sh`. This replaces "at most two" for this job.

- **2026-12-03 (app name, logo and icon)**
  - "El nombre de la app es Modde o Modde.design." Visible strings say **Modde** (window title, Home, About,
    dialogs); modde.design is the domain and the private service. This replaces "Modde Design" (2026-12-01).
  - The app's logo and icon come from the kit: the isotipo `brand/logo` (gradient D) in bars, the app menu, About
    and as the window icon; the logotipo `brand/lockup` on Home. PNG exports in `crates/fc-app/assets/brand/`.
    Colours come next (the app still has the blue accent).

- **2026-12-03 (collaboration: self-hosted and modde.design)**
  - The public repo ships a self-hosted collaboration mode (it may do less, but it works), and the app can also
    connect to **modde.design**, our private service, free "hasta que se diga lo contrario". "Diseña el self-host
    con en mente el modo modde.design": one client and one open server; modde.design only adds private plug-ins
    (accounts, storage, scale, billing). Design: `docs/design/collab-server.md`.
  - "Lo de my server que no se vea en la UI, que sea algo full escondido para que la gente sí desee registrarse":
    no UI to add a self-hosted server. It is reached only through its invite link or a config key (documented in
    the READMEs). The Share modal offers modde.design and Host on this computer.

- **2026-12-03 (finish Design's partials, sixteen agents)**
  - "Dame un prompt para 16 agentes de sonnet que terminen design, lo que está en parcial" → "sí" (launch them).
    Sixteen sub-agents (Kiro, Sonnet, high effort) at the same time, one track each from
    `docs/agents/design-partials-16.md`, remote builds through `scripts/remote-cargo.sh`. This replaces "at most
    two" for this job. The same day: "Detén todo", then "spawnea max 8 agents entonces, recuerda compilar remoto
    only": eight agents, two tracks each, and no cargo on this machine at all (only `scripts/remote-cargo.sh`).

- **2026-12-03 (finish Motion, six agents, remote builds)**
  - "Spawnea 6 agents de sonnet en high con kiro para terminar motion. Usa el remote compiler." Six sub-agents
    (Kiro, Sonnet, high effort) at the same time for the rest of Motion's P0. This replaces "at most two" for
    this job. Every cargo command goes through `scripts/remote-cargo.sh` (EC2 builders, `scripts/builder/README.md`),
    not the local `cargo-limited.sh`.

- **2026-12-03 (Design targets web pages)**
  - Design mode's goal is web pages, as a peer of paper.design and pen.dev. Rows not needed for that can be
    parked (review in `docs/design/web-cut.md`).
  - "Lo de collab, history regrésalo al scope": part I of the Design list (collaboration, history and import)
    stays in scope; none of it is parked.

- **2026-12-02 (fewer agents)**
  - "Baja los agentes a 2." At most two sub-agents run at the same time; the rest of the work waits for one to
    finish. This replaces "max 5 agentes" from earlier the same day.

- **2026-12-02 (Modde brand in the Pencil kit)**
  - "Implementa el logotipo y la paleta de marca en el archivo de diseño de Pen": the Modde logos
    (`assets/` next to the repo) and the brand palette go into `modde ui.pen`.
  - "Cambia el nombre del .pen como yo lo tengo, modde ui": the kit file is `modde ui.pen` (was
    `kiroween thing.pen`; older HISTORY entries and backups keep the old name).
  - Name: every "App name" and "Frankencanvas" string in the kit says **Modde**. Small places (bars, Sign in,
    Settings · About) use the isotipo `brand/logo` (the gradient D, redrawn as a vector); the full logotipo
    `brand/lockup` goes on the cover (black letters in light, white in dark, D in the gradient).
  - Brand palette: amber `#FFA300`, orange `#F25B02`, wine `#B71A43`. Buttons and the accent use orange with
    white text; the gradient stays in the logo and the cover, never on buttons. Inter stays the font for now.
  - Modes get brand variations that stay easy to tell apart: Draft amber, Design orange, Motion wine (lighter in
    dark). This replaces "The `mode/*` colours stay unused" (2026-11-22).
  - Canvas selection stays blue. Error moves to a pure red `#DC2626` so it is not confused with the orange.
  - "Cambia el color de aviso amarillo por uno más diferente al amarillo de la marca": `status/warning` is lemon
    `#D4B106` (dark `#FFE14D`) instead of `#F2A60C`, everywhere. Foundations must not overflow.

- **2026-12-02 (agents and builds)**
  - "Max 5 agentes, max 5 núcleos y 8 GB de RAM para compilar al tiempo, o sea solo 1 compilando." Up to five
    sub-agents at once; only one of them builds at a time, within 5 cores and 8 GB (`scripts/cargo-limited.sh`).
    This replaces "four sub-agents" and the shared `nice -j 8` build of 2026-12-01.

- **2026-12-01 (window)**
  - The app always opens maximized ("fullscreen like Adobe's", not F11): the window fills the screen and keeps its
    title bar (`main.rs`, `with_maximized`).

- **2026-12-01 (Windows builds)**
  - "Al compilar usa máx 4 núcleos y 7 GB de RAM." On the Windows machine every cargo command runs through
    `scripts/cargo-limited.ps1` (a job object: 4 CPUs, 7 GB of committed memory for cargo and everything it starts;
    the workspace crates build with line tables only so the test binaries fit). 1 GB and 2 GB were tried first and
    don't build `fc-core` or the `fc-app` tests.

- **2026-12-01 (name)**
  - The app is called **Modde Design**; the short name is **Modde**; the domain is **modde.design**. This is the
    rename planned on 2026-11-26. Code, crates, data folders and docs still say Frankencanvas until the rename is
    done; new visible strings use the new name.
  - "Revisa el pencil por diseños que no tenemos en la app ahora": audit of the Pencil kit against the app in
    `docs/design/pencil-vs-app.md`.

- **2026-12-01 (MOA8–MOA13)**
  - "Empieza MOA8 hasta MOA13, máx 4 agents. Usa Pencil, recuerda que ahí tenemos la UI que seguir." Up to four
    sub-agents at the same time now (this replaces "two at most"). New Motion UI follows the Pencil kit and is
    designed there first, next to the owner's frames.

- **2026-12-01 (sub-agents)**
  - "¿Por qué 3 agentes? Que sean 2 máx siempre." Never run more than two sub-agents at the same time. Work that
    needs more is split into two tracks, or done in sequence. (Raised to four the same day, entry above.)
  - The CPU sat at 100 % and the disk filled up: each new worktree compiled every dependency into its own
    `target/`, and old worktrees piled up. Builds now share one `target/` with `nice` and `-j 8`, and worktrees are
    removed once merged (section 2, rules for parallel agents).

- **2026-11-30 (one frame component)**
  - Don't split or duplicate frame components by mode (Motion or Design). One component, `Card/Frame`: if the
    frame has motion it plays (play icon, duration); if it is static it shows without motion parts, keeping its
    static data (size, context). The header says just "Frame". States (default, hover with "Double-click to
    expand", selected) and actions (Send to Draft, Open in Motion…) live in that same component and follow the
    content.

- **2026-11-30 (settings, account, collaboration; icons; order)**
  - Still missing: the settings menu, the account and the collaboration panel. Design every icon, component and
    screen for all their options, after Figma or Pencil.
  - Some icons repeat across the kit: the pen shows up twice in Draft, and "add text / heading" is an H; it must be
    the classic T.
  - Work in parts; the owner approves each part before the next. First, organize the frames on the Pencil page.

- **2026-11-30 (menus and bars must look like Figma)**
  - "The one you made is wrong, it must look like Figma." Every button, every state and every working screen,
    built after Figma and FigJam (the owner left the Figma app open as the reference). Menus, floating bars,
    popovers and tooltips are dark in both themes, like Figma. This replaces the theme-following bar of the first
    `07c` version.

- **2026-11-30 (language and autonomy)**
  - "The whole interface must be in English. Everything." Every visible string in the Pencil kit and the app is
    English; chat with the owner stays in Spanish.
  - Don't ask for status checks or permission along the way: do all the work alone, and the owner reviews and
    corrects at the end.

- **2026-11-30 (menus and floating bars)**
  - The right-click menu is "gigantic". Collapse it like Figma and Pencil: short groups, the rest in submenus
    (owner's references: FigJam's empty-canvas menu, Figma's layer menu with "Add motion ›").
  - Selecting a note or a text must show a floating property bar above it (colour, font, size, bold, strike, link,
    list, align), like FigJam. Draft has nothing like it today; Design needs it too.
  - Design every missing component, button and icon in the Pencil file, with every state shown on screen. The
    earlier "limit yourself" no longer applies.

- **2026-11-30 (CI cost)**
  - "Quitemos los gh, que solo se ejecuten para un release que compile": GitHub Actions run only on `v*` tags (and
    by hand). No CI on pushes or PRs; lint and tests are local. This replaces "CI builds on every push" (2026-11-26).

- **2026-11-30 (Motion)**
  - "Motion enters the program from the start." It is a launch mode next to Draft and Design. This replaces "Remove
    the Motion timeline for now. It is built last, if it makes the cut" (2026-11-22) and the disabled "Pronto" button.
  - Motion is motion design, not video editing, with Figma Motion and Rive functions. The timeline must work like
    After Effects (free timing; layer bars flat, full row height, in the layer's label colour), because Figma's and
    Lottielab's way of handling layers in time is more awkward.
  - Shortcuts are After Effects' by default, and every shortcut can be customized.
  - Layout: Motion toolbar on top; left, a page/frame browser like DaVinci Resolve's Media Pool; centre, the viewer
    with transport controls right below; right, Design's properties plus an output section (duration, FPS, format,
    colour) with export / add to render queue at the **top**; bottom, a full-width After Effects style panel (open
    composition tabs, layer view, graph editor that replaces the layer area, render queue).
  - Send to Draft: right-click a frame (Design) or composition (Motion) → "Send to Draft" creates a linked preview
    card in Draft that shows whether it is static or animated. Double-click opens a centred window over a darkened
    board (Motion plays, Design is static), with a bottom bar: "Edit in Design/Motion" and fullscreen. Spec MO28.

- **2026-11-27 (roadmap)**
  - "The route/roadmap we had was very, very bad. It gave a bad result and we had to rework for 1h+." The
    function-by-function plan is replaced by scenarios (`docs/ROADMAP.md`), following what fixed Design: a real
    session written up as a study, an acceptance test with numbers, the API designed once after Pencil and Figma, and
    the test run end to end with a fresh binary.
  - After a real Design session: "the product is bad, the experience is bad" (`docs/agents/frankencanvas-mcp-estudio.md`).
    Improve the whole Design experience, and make the MCP structure like Pencil's or Figma's.

- **2026-11-26 (licence, releases, company)**
  - Licence: **AGPL-3.0 from commit 0**, no version may stay under MIT. History is rewritten for it; never add
    another licence. Third-party licences (Phosphor icons, MIT) stay as they are.
  - Versions: SemVer tags `vMAJOR.MINOR.PATCH` matching `Cargo.toml`; first release `v0.1.0`. CI builds Linux,
    Windows and macOS (only on `v*` tags since 2026-11-30) and publishes a GitHub Release on `v*` tags (`.github/workflows/ci.yml`).
  - Plan: rename the app and repo, move the repo under the owner's company and offer a paid service later. Kiroween
    needs the repo public and open source until judging ends (2027-01-29).
  - Never credit Claude in commits or PRs (no co-author, "generated with" or similar).

- **2026-11-22 (app interface in Pencil, brief `interfaz-kit/instrucciones-interfaz.md`)**
  - Icon library: **Phosphor regular** for every icon. The select/cursor icon must have no tail (like Lucide's
    `mouse-pointer-2`); use Phosphor `navigation-arrow`.
  - Accent: **one accent for everything** (option A). The `mode/*` colours stay unused (replaced on 2026-12-02:
    each mode has its brand colour).
  - Before moving on, fix anything that is not well fitted (overflowing rows) and look for similar problems.

- **2026-11-22**
  - "`.kiro` has to go in the repo; if it doesn't, we get disqualified." The skills are tracked from now on. This
    replaces "gitignored" in the two entries below.
  - Code style: the owner's style guide (written for a Go + React app) adapted to Rust and to the future web view of
    a project, kept as a local skill (`.kiro/skills/code-style/`). Good coding practices and readable code.
  - "When making or developing something, think about optimization": target users have 100+ images, 20 or 30 or more
    videos, 40 or more GIFs, a lot of text and more.
  - "Every function, ability or action the user can do also has to be added to MCP, to use it in ACP or MCP from the user's harness. We start building around that." Keep it as a skill, gitignored.
  - Bug report: selecting all videos made them all play, and the viewport crumbled and lagged. Keep media work bounded: a playback budget, decoding at the size shown on screen, and no per-frame work on the UI thread. Improve things without breaking what works.
  - "Our program would be built around a mood board." The mood board comes first.
  - The mood board must accept dragging in one or many images, and placing GIFs and videos, in the v3 style.
  - Remove the Layers sidebar. In its place, show the user's projects. Like Milanote + Storyflow, boards and folders
    go inside existing ones, and the user can go back and forth between them.
  - Remove the Motion timeline for now. It is built last, if it makes the cut.
  - Work quick and functional; we come back to polish later.
  - Keep a history `.md` and always update it. Keep this AGENTS.md with instructions and feedback.
- **2026-11-21**
  - The first egui build looked "horripilante": emoji icons, default widgets, a cheap Halloween palette. Halloween
    goes in the content, not the chrome.
  - The owner asked for formal research on each product before designing. That research is in `docs/research/`.
  - Use the `isaac-dsgn` skill. Design in Pencil before code.
