# TODO

Legend: `[ ]` open · `[x]` done · `(agent)` who owns it. Newest decisions on top of each section.

## Now: Mood board (milestone 1)

### Core
- [x] Workspace: projects + nested boards/folders, path, move, delete, rename (lead)
- [x] Item kinds `Media`, `Wall`, `BoardRef`; `Item.parent` for wall membership (lead)
- [x] Wall layout: stack cards, auto height, insertion index, insert/detach, tests (core-wall)
- [x] Assets: detect kind by magic bytes, hash-named copy into `assets/`, dedupe, image size probe, tests (core-assets)
- [x] Project folder: load/save `workspace.json` atomically, migrate old `.frank.json`, tests (core-assets)

### App
- [x] Shell: Layers sidebar removed, Motion timeline parked, inspector hidden by default (lead)
- [x] Projects sidebar: projects list, board/folder tree, new/rename/delete, open, drag a board into another (projects-nav)
- [x] Breadcrumb + back (Alt+↑), double-click a board card to open it (projects-nav, canvas-moodboard)
- [x] Media cache: images + animated GIFs on background threads, texture upload, eviction (media-image)
- [x] Video: ffmpeg child process, muted autoplay, loop, play/pause, poster (media-video)
- [x] Drag & drop one or many files, drop into a wall, Ctrl+V image paste, file picker (import-dnd)
- [x] Canvas: render image/GIF/video/wall/board cards in v3 style; drag cards into/out of walls; Wall + Board tools (canvas-moodboard)
- [x] Floating bottom toolbar with Phosphor icons, Upload button, zoom pill (toolbar)
- [x] Theme: v3 light tokens, Inter font, Phosphor duotone icons rendered from official SVGs (theme-icons)
- [ ] Wire media cache, video and icons into canvas/toolbar (about 29 dead-code warnings until then)
- [x] Integration pass, run end to end, fix, commit (lead)

## Next: MCP parity (see `.kiro/skills/mcp-parity/SKILL.md`)
- [x] `fc-core::command`: `Command` enum + `apply` + `Outcome`; move undo snapshots there
- [x] Route existing UI mutations through `app.dispatch(Command)` (sidebar, canvas, import, toolbar, inspector)
- [x] `crates/fc-mcp`: stdio MCP server (initialize, tools/list, tools/call), offline mode on the project folder with a lock
- [x] Live mode: local socket `<project>/.frankencanvas.sock`, app applies forwarded Commands each frame
- [x] First tools: workspace_tree, board_read, board_create, item_create, media_import, item_delete, history_undo
- [x] Docs: harness config snippet in README (Kiro / T3 / any MCP host)
- [ ] Try fc-mcp from a real host (Kiro / T3) and fix whatever the host trips on
- [ ] App respects/takes `<project>/.lock` while saving (offline fc-mcp + open app can race)
- [ ] Remove the socket on SIGTERM too (only Drop removes it now; the next start replaces a stale one)
- [ ] Move import `grid_centers`/`card_size` into fc-core (duplicated in fc-app/import.rs and fc-mcp/media.rs)
- [ ] Undo/redo reply `{changed: bool}` in live mode too; optional batch Apply so a live media import is one undo step
- [ ] `ItemTransform` optional `x`/`y` (inspector X edit writes a Y key when animated)
- [ ] Status line: say when a change came from an agent ("Agent: board_create")
- [ ] Inspector still uses emoji glyphs (🗑 ⬆ ⬇ ➡ ◆ ◇): switch to Phosphor icons

## Next
- [ ] Owner: re-test selecting ~50 videos; tune `MAX_PLAYING` (media/mod.rs) if needed
- [ ] Optional: "play all" mode that round-robins the budget across selected videos
- [ ] Test by hand: drag files from a file manager, paste an image, picker, drag cards into/out of walls (owner)
- [ ] Undo for board create/rename/move/delete (workspace ops bypass the per-board history; undoing a board card leaves an unreachable board)
- [ ] Import big videos on a worker thread (copy is synchronous now)
- [ ] Show media error messages (MediaFrame::Failed text) in a tooltip
- [ ] Phosphor `minus` + `corners-out` icons for the zoom pill
- [ ] Remember sidebar expand/collapse state between runs
- [ ] Checkbox/control borders below 3:1 (LINE_2 on white); decide darker border
- [ ] Wayland-native drag & drop (needs a winit with Wayland DnD, or a portal)
- [ ] Undo across board create/move/delete (history is per open board for now)
- [ ] Board card thumbnails (mini render of the child board)
- [ ] Image cropping, captions under cards, link cards with preview, swatches, to-dos
- [ ] Skeleton first paint for media cards (isaac-dsgn §16)

## Later
- [ ] Story (scenes, choices, variables, story check), bound screens
- [ ] Design tools (frames, auto layout, components)
- [ ] Motion timeline (parked in `crates/fc-app/parked/timeline.rs`): last, if it makes the cut
