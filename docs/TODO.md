# TODO

Legend: `[ ]` open · `[x]` done · `(agent)` who owns it. Newest decisions on top of each section.

## Now: Mood board (milestone 1)

### Core
- [x] Workspace: projects + nested boards/folders, path, move, delete, rename (lead)
- [x] Item kinds `Media`, `Wall`, `BoardRef`; `Item.parent` for wall membership (lead)
- [ ] Wall layout: stack cards, auto height, insertion index, insert/detach, tests (core-wall)
- [ ] Assets: detect kind by magic bytes, hash-named copy into `assets/`, dedupe, image size probe, tests (core-assets)
- [ ] Project folder: load/save `workspace.json` atomically, migrate old `.frank.json`, tests (core-assets)

### App
- [x] Shell: Layers sidebar removed, Motion timeline parked, inspector hidden by default (lead)
- [ ] Projects sidebar: projects list, board/folder tree, new/rename/delete, open, drag a board into another (projects-nav)
- [ ] Breadcrumb + back (Alt+↑), double-click a board card to open it (projects-nav, canvas-moodboard)
- [ ] Media cache: images + animated GIFs on background threads, texture upload, eviction (media-image)
- [ ] Video: ffmpeg child process, muted autoplay, loop, play/pause, poster (media-video)
- [ ] Drag & drop one or many files, drop into a wall, Ctrl+V image paste, file picker (import-dnd)
- [ ] Canvas: render image/GIF/video/wall/board cards in v3 style; drag cards into/out of walls; Wall + Board tools (canvas-moodboard)
- [ ] Floating bottom toolbar with Phosphor icons, Upload button, zoom pill (toolbar)
- [ ] Theme: v3 light tokens, Inter font, Phosphor duotone icons rendered from official SVGs (theme-icons)
- [ ] Integration pass, run end to end, fix, commit (lead)

## Next
- [ ] Undo across board create/move/delete (history is per open board for now)
- [ ] Board card thumbnails (mini render of the child board)
- [ ] Image cropping, captions under cards, link cards with preview, swatches, to-dos
- [ ] Skeleton first paint for media cards (isaac-dsgn §16)

## Later
- [ ] Story (scenes, choices, variables, story check), bound screens
- [ ] Design tools (frames, auto layout, components)
- [ ] Motion timeline (parked in `crates/fc-app/parked/timeline.rs`): last, if it makes the cut
