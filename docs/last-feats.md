# Last features: what is still missing (2026-12-01)

One table per area, from the code on `main`, `docs/TODO.md` (Draft), `docs/design-gap.md` (Design) and
`docs/motion-funciones.md` (Motion, local only like the other specs). "Kiroween" says whether it goes in before the
deadline (**2026-12-04, 14:00 Pacific**). How each one is judged done is a scenario in `docs/ROADMAP.md`.

Status: **missing** · **partly** (exists but incomplete) · **untested** (built, never used by a person).

## New in the Pencil file, not in the app yet (checked 2026-12-01)

Sebastian's Pencil work of 2026-11-30 (`0c066ab`, `3877c0b`, `5560f4f`, `38bae01`), compared with the code on `main`.

| What the pen has | Frames / exports | In the app today | Kiroween |
|:--|:--|:--|:--|
| The whole Motion mode: browser of pages and frames on the left, viewer with transport, After Effects timeline (tabs, layer list with Mode / Matte / Parent & Link, flat bars in the label colour, keyframe rows), graph editor, render queue, output section at the top of the properties panel, recording state (red border "Recording") | `40/41 · Motion` (M-01 to M-09), components `U85jN`, bars `wuTNS`, `pantallas/motion/` | nothing; the switcher still says "Soon" | **yes**, the P0 cut |
| Motion errors and extra states: navigator list view, failed render with reason, missing output path, error toast "See log" | M-08, M-09 | nothing | with Motion |
| Send to Draft: right-click a frame (Design) or a composition (Motion), a linked preview card on the board (static or animated), double-click opens a lightbox over a darkened board with "Edit in Design/Motion", fullscreen, prev/next, "1 of 6" | D-14, D-15, D-16, G-14, M-07; `Card/FramePreview`, `Draft/FrameLightbox`, `ContextMenu/Frame` | nothing (design space cards exist, but not per frame) | **yes** |
| Context menus rebuilt after Figma: always dark (`overlay/*` tokens, same in both themes), rows 24 px with 11 px text, no icons, accent hover row, ≤ ~12 top-level rows with submenus per context (empty canvas, one item, several, Design layer, Motion layer, keyframe) | `07c · Context menus and floating bars` (`eGS4e`), X-01 to X-09, `pantallas/menus/`, spec `docs/design/menus-and-bars.md` | light kit menus (`widgets::menu_frame`), long flat lists | **yes**: the owner called the current one "gigantic" |
| Floating property bars on selection (FigJam): 40 px dark bar above the selection for note, text, shape, shape with text, image, line, video, board, several, Design text, Design frame, with 18 popovers (colour dots, text style, width, arrowheads…) and dark tooltips with an arrow | `07c` (11 bars, 18 popovers), X-01 to X-09 | only the text format bar while editing a note | **yes** |
| FigJam selection look: 1.5 px `#0D99FF` box, 10 px white corner squares, connector dots outside each edge | `07c` | blue box with smaller handles | with the bars |
| New icons: send to Draft, fullscreen, exit fullscreen, previous, next | `02 · Icons` section O | not in `icons.rs` | with Send to Draft |
| Kit translated to English | all frames | the app is already in English | done |
| Motion enabled in the mode switcher on every screen | every re-exported screen | "Soon" | with Motion |

## Motion (spec `docs/motion-funciones.md`, MO1–MO28)

The core and MCP half is built (2026-12-01, branch `feat/motion-core`, MOA1 passed): `fc-core/src/motion/`
(compositions on Design frames, time layers, keys relative to the design, per-side easing, styles, `frame_at`) and
the Motion tools in `fc-mcp/src/tools/motion.rs`. The app has no Motion screen yet (MOP1); the old timeline is
parked and not compiled (`crates/fc-app/parked/timeline.rs`). The top bar still shows Motion as "Soon", which the
owner's rule (2026-11-30) forbids once Motion ships.

| Feature | Spec | Status | Kiroween |
|:--|:--|:--|:--|
| Enter Motion; turn a frame into a composition; duration, FPS, background, loop | MO1.1, MO1.2, MO1.4, MO1.5 | core + MCP (`composition_create/update/delete`); entering the mode in the app missing | **yes** |
| Motion toolbar: move/scale/rotate in the viewer, keyframe tools, quick animate | MO2.1–MO2.4 | missing | **yes** (no quick animate) |
| Page/frame browser on the left (DaVinci Media Pool style) | MO3.1–MO3.4 | missing | **yes**, simple list |
| Viewer: draws the composition at the playhead, edit in place, zoom | MO4.1–MO4.3 | missing | **yes** |
| Motion path drawn in the viewer | MO4.6, MO14.1 | missing | yes if time |
| Transport: play/pause, step frames, timecode, loop, scrub | MO5.1–MO5.4, MO5.6 | missing | **yes** |
| Properties panel: output section at the top, composition settings, Design properties with keyframe state | MO6.1–MO6.3 | missing | **yes** |
| Timeline panel (After Effects): tabs, layer list + time area, ruler and playhead, time zoom, footer, layers ⇄ graph editor | MO7.1–MO7.7 | missing | **yes**, without the graph editor toggle polish |
| Layer rows: columns, switches (visible, solo, lock), flat bars in the label colour, in/out, free timing, select, duplicate/delete/rename | MO8.1–MO8.6, MO8.11 | in/out, shift, stagger, sequence in core + MCP (`layer_timing_update`, `layers_stagger`, `layers_sequence`); rows, switches and stretch missing | **yes** |
| Animatable properties: transform, size, opacity, radius, fill colour; expand rows, summary rows, remove animation | MO9.1–MO9.3, MO9.5 | the P0 properties and remove animation in core + MCP (relative to the design); rows in the app missing | **yes** |
| Keyframes: create (diamond, auto-key), edit at playhead, select, move, copy/paste, delete, snap to frames | MO10.1–MO10.4, MO10.6, MO10.7 | core + MCP (`keys_set`, `keys_move`, `keys_copy`/`keys_paste`, `keys_remove`, `keys_quantize`); the diamond, auto-key and selection in the app missing | **yes** |
| Easing: linear, bezier, hold, presets, custom curve | MO11.1–MO11.3 | core + MCP: per-side linear / hold / bezier, CSS presets + `ease_out_back`, custom curve (`keys_interpolation_set`); the panel missing | **yes** (presets + hold) |
| Graph editor: value graph, which curves show, fit | MO12.1, MO12.4, MO12.5 | missing | if time |
| Snap and time grid | MO13.3, MO13.4 | missing | yes |
| Animation styles library: apply as in/out, stack, chain | MO15.1, MO15.2 | core + MCP: fade, slide, scale in and out, together, with a stagger (`animation_style_apply`); chaining after another style and the menu missing | if time (3–5 presets) |
| Motion blur per layer and composition | MO18.1 | missing | no |
| Output: duration/range, FPS, resolution, MP4, GIF, PNG sequence, background/transparency | MO22.1–MO22.4, MO22.6 | missing | **yes** (MP4 + GIF through the bundled ffmpeg) |
| Render queue: add, item settings, output module, states, render in the background, manage | MO23.1–MO23.6 | missing | minimal: one render at a time with progress |
| History: one undo step per transaction | MO25 | exists for the app | **yes** |
| MCP: `composition_*`, `timeline_read`, `keys_*`, `layer_timing_update`, `output_settings_update`, `render_queue_*`, `composition_frame_render` (PNG of an instant) | MO26 | done except output and render queue: `motion_apply` + 13 operation tools, `timeline_read`, `composition_list`, `keys_copy`, `composition_frame_render`, `motion_guide` (MOA1) | **yes** (create, keys, read, frame render, export) |
| After Effects shortcuts by default and the shortcut editor | MO27.1, App. A | missing (Draft has on/off only) | AE defaults yes, editor later |
| Send to Draft: a linked card that plays the animation; double-click opens it over a darkened board | MO28 (§28) | missing | **yes** |
| P1 later: several compositions per frame, work area, markers, speed graph, spring, editable paths, mattes, parenting, nested compositions, animated components, timing variables, morph and trim path, WebM/MOV/APNG/Lottie, colour profile, output templates, preview cache, onion skin, timed comments | MO1.3, MO5.5, MO8.7–MO8.12, MO10.5, MO10.9, MO11.4, MO11.6, MO12.2–MO12.6, MO13.1, MO13.2, MO14.2, MO14.3, MO16, MO17.1–MO17.2, MO22.5, MO22.7, MO24, MO4.4, MO4.5, MO4.7 | missing | no |
| P2 later: expressions, state machine, audio, text animators, follow a path, roving keys, 3D, shaders, AVI, animated SVG | MO19.2, MO20, MO5.7, MO17.3, MO14.4, MO10.8, MO21 | missing | no |

## Agents (MCP)

| Feature | Status | Kiroween |
|:--|:--|:--|
| The agent sees a Draft board (render of every card kind, as `design_render` does for Design) | missing: `design_render` skips most Draft cards | **yes, the demo** |
| Batch create on Draft boards (a wall with N cards, partial success) | missing | **yes** |
| Per-call limits and the remaining safety rules | missing | yes |
| Use cases run for real: mood board, tidy a board, board from an idea, palette | untested | **yes** (MA1–MA4) |
| Other use cases: work plan, mind map, summarise, review, guide, rebuild from a screenshot, read sources | untested | no |
| Authorisation screen and connection management | missing (needs a server) | no |

## Mood board (Draft)

| Feature | Status | Kiroween |
|:--|:--|:--|
| Drag links and images in from a browser | partly: winit drops non-file URIs; paste works | no |
| Open a board in another window | missing | no |
| Documents outside a board, in the project tree | missing | no |
| Grab a frame from a YouTube/Vimeo video | missing | no |
| Draw on a cropped image | partly | no |
| A document per table row | partly | no |
| Export documents to PDF and Word | missing | no |
| Remove an image's background | missing | no |
| Present a wall step by step; slide transitions | missing | no |
| Export: multi-page PDF, print; import from Milanote, Trello, Notion | missing | no |
| Web clipper (browser extension); phone capture | missing | no |
| Interface language ES/EN; date, number and currency formats | missing | maybe ES/EN |
| Semantic image search | partly (descriptions, no model) | no |
| Reminders by email or push; notifications | missing (needs a server) | no |

## Design

| Feature | Status | Kiroween |
|:--|:--|:--|
| Per-corner radius, corner smoothing (squircle), arc / ring / sector | missing | maybe |
| Real flip (text, icons and images drawn mirrored) | partly: they move but don't mirror | maybe |
| Real italic faces | partly: synthetic italic | maybe |
| Background blur and blend modes drawn on the canvas | partly: only in SVG export | no |
| Shape builder, simplify, offset, cut, straighten, edit several vector layers | missing | no |
| Diamond and mesh gradients, pattern fill, noise, texture, glass, shaders | missing | no |
| Lists in text (indent, bullets), OpenType features, variable fonts, right-to-left and CJK text, outline text | missing | no |
| Swap an instance from Assets or the menu, slots, instances on another board than their main | missing | no |
| Tokens as DTCG JSON; libraries shared across projects; multi-brand collections | missing | no |
| Outlines view, pixel preview, find and replace text, spell checker | missing | no |
| Code export to React | missing (HTML + CSS and Tailwind exist) | no |
| 3D transform and perspective | missing | no |
| Lower-case family names in renders (`"playfair display"` draws in Inter) | bug | yes, small |

## Needs a server (after Kiroween)

| Area | Functions |
|:--|:--|
| Collaboration: invites, roles, cursors, presence, comments by other people, share links, notifications | Draft DR10 (33) + Design I (40) |
| Accounts, quotas and limits | DR19 (21) |
| Version history shared with others, branches and review | Design I5–I6 |

## Testing and submission

| Item | Status | Kiroween |
|:--|:--|:--|
| A person uses Design for 15 minutes (DP1) and the mood board (MP1) | not done | **yes, urgent** |
| Kiro credits request form | closes **2026-12-01, 12:00 Pacific** | **today** |
| README: what it is, build and run, MCP setup, credits | partly | **yes** |
| Repository public; check `app/workspace.json` for personal data | not done | **yes** |
| Install from the README and a release on a clean machine (PL2) | not done | **yes** |
| Devpost: category Frankenstein, description, Kiro write-up, team | not done | **yes** |
| Video under 3 minutes (SU1) | not done | **yes** |
| Optional: blog post, `#KiroweenHackathon26` social post | not done | optional |
