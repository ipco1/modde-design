# Roadmap: scenarios, not function lists

This file is **the plan**. It replaces the function-by-function roadmap (`docs/MILESTONES.md` percentages, the
`DRx.y` and `Xn.m` checklists). Those lists stay as a reference of what a feature could include; they no longer say
what to build next or how far along we are.

## Why it changed (2026-11-27)

The old plan counted functions from the owner's inventories (Draft spec, Figma + Pencil inventory) and ticked them
by reading the code. Design reached "about 70 %" that way, and the first real session with it was a failure: the same
*Customers* screen took ~340 MCP calls in Frankencanvas and ~19 in Pencil, nothing ended up inside its frame, the
agent computed every coordinate by hand and could never see the result (`docs/agents/frankencanvas-mcp-estudio.md`).
The owner's verdict: "the product is bad, the experience is bad". It took an extra rework to fix.

What fixed it, in one pass, was a different way of working:

1. A **real session** (an agent doing a real job in a real harness) written up as a study: calls, errors, friction,
   what the better tool did.
2. An **acceptance test with numbers**, written before any code: ≤ 20 calls, 0 hand-computed coordinates, everything
   inside the frame, `design_check` clean, a render looked at before delivery.
3. **One API shape designed up front** after the tools that do it well (Pencil's batch design and screenshots,
   Figma's node tree, auto layout and variables), instead of one small tool per function.
4. **Build only what the test needs**, then **run the test end to end** with a fresh binary. Result: 9 calls.

Two more lessons from that night: the session used a **stale `fc-mcp` binary**, which hid half of what existed; and
the acceptance script lived in `/tmp` and was lost on a reboot. Scenarios now live in the repo and check the binary.

## The rules

- **Progress is scenarios passed, not functions ticked.** A function counts only when a scenario uses it and passes.
  Never report a percentage of an inventory as progress.
- **Every scenario has a job, a brief, numbers and a script** (agent scenarios) or a checklist (people scenarios), in
  `docs/scenarios/` and `scripts/scenarios/`. Its status says when it last passed, on which commit, with the
  measured numbers.
- **Nothing is done until it is used.** Agents: the scenario script runs against a freshly built `fc-mcp`
  (`scripts/scenarios/mcp_session.py` refuses a binary whose `serverInfo.version` is not the current commit) and
  the result is looked at (`design_render`, or a screenshot of the app window). People: the owner or Sebastian uses
  it in the app and their friction log is in the scenario file. Code reading, unit tests and clippy are necessary,
  not sufficient.
- **Start from the job.** For a new area, first run the job for real and write the study (what the agent or the person
  tried, the calls, the errors, where it got stuck, what Pencil / Figma / Milanote / Storyflow do). Then the targets.
  Then the API and UI shape. Then code.
- **Few strong tools over many small ones.** Prefer a batch tool with a tree (`design_apply`), a compact read with
  filters, a check and a render over one tool per property. Each still maps onto `Command`s (MCP parity is
  unchanged: the UI emits the same Commands).
- **People scenarios go first when the UI changed.** Agents can't click in the app; a person must, before we call a UI
  done. If nobody can test it this week, the scenario stays open.
- **Cut by scenario.** For the Kiroween deadline, a scenario that doesn't make the demo or the judges' first ten
  minutes waits, whatever its inventory priority says.

## Status

Kiroween deadline: **2026-12-04, 14:00 Pacific**. Statuses: `passed` (date, commit, numbers) · `failing` · `not run`.

### Design · agents (MCP)

| Id | Job | Targets | Status | Needs |
|:--|:--|:--|:--|:--|
| DA1 | Screen from a brief: the *Customers* CRM page, 1440×1024, after `designv2.md` v5 | ≤ 20 calls · 0 hand coordinates · all inside the root frame · 3 weights · icons · tokens light/dark · `design_check` 0 · render looked at | **passed** 2026-11-30 (`ba1fff3`, branch `feat/design-output`): 12 calls, 467 nodes, 0 problems light and dark, Geist 400/500/600; `scripts/scenarios/design_customers.py` | — |
| DA2 | Restyle: the same screen in dark mode, then a new brand accent | ≤ 3 calls · `design_check` 0 (contrast) · render looked at | **passed** 2026-11-30 (`8e91eee`): 3 calls, 0 problems dark and after the accent; the guide's `fg3` fails AA (7 problems), scenario tokens fixed. `scripts/scenarios/design_restyle.py` | — |
| DA3 | Edit a screen someone else made: rename, move a column, add a filter, by node names | ≤ 6 calls · layout unbroken · `design_check` 0 | **passed** 2026-11-30 (`ba1fff3`, branch `feat/design-output`): 5 calls, 0 ids sent, 0 problems; `scripts/scenarios/design_edit_by_name.py` | — |
| DA4 | Repeated rows as a component: table rows from one component; change the main, every row follows | DA1's budget + ≤ 3 calls for the change | **passed** 2026-11-30 (`8e91eee`): build 8 calls, change 3; 9 instances + 9 nested, 0 problems. `scripts/scenarios/design_rows_component.py` | app side needs a person (DP) |
| DA5 | The phone version of DA1 | ≤ 10 calls · fill/hug only · `design_check` 0 | **passed** 2026-11-30 (`ba1fff3`, branch `feat/design-output`): 8 calls, 135 nodes, 0 fixed widths, 0 problems light and dark; `scripts/scenarios/design_phone.py` | — |
| DA6 | Hand-off: export DA1 to SVG and to HTML + CSS that look like the render | SVG = render (pixel diff below a threshold) · HTML opens and matches | **passed** 2026-11-30 (`ba1fff3`, branch `feat/design-output`): 3 calls; in Chromium vs the render, SVG 0.64 % and HTML 1.14 % of pixels differ; `scripts/scenarios/design_hand_off.py` | — |
| DA7 | Design from the mood board: colours, images and fonts of a Draft board become variables and assets of a screen | ≤ 6 calls · every image by asset reference | **passed** 2026-11-30 (`8e91eee`): 5 calls, 4 images by asset, 0 problems. `scripts/scenarios/design_from_moodboard.py` | — |

| DA8 | A small design system: Button (primary/secondary × default/hover/disabled) and Input as components with variants and properties (label text, icon on/off), a text style scale and colour/number tokens in collections with aliases; then build DA1's top bar from them | ≤ 8 calls for the system, ≤ 3 for the bar · instances only, no detached copies · `design_check` 0 | **passed** 2026-11-30 (`8e91eee`): system 6 calls, bar 3 calls, 3 instances, 0 problems. `scripts/scenarios/design_system.py` | app side needs a person (DP) |
| DA9 | A dashboard on a grid: 12-column layout guides, cards in an auto-layout grid (spans), resized from 1440 to 1024 without breaking | ≤ 6 calls · 0 hand coordinates · `design_check` 0 at both widths | **passed** 2026-11-30 (`ba1fff3`, branch `feat/design-output`): 6 calls, 0 problems at both widths, every card on the guides; `scripts/scenarios/design_grid_dashboard.py` | — |
| DA10 | Fonts travel with the project: a card in Playfair Display (Google Fonts) and an installed font renders the same after copying the project folder | ≤ 6 calls · the agent only names families · both carried in `assets/` · renders identical · `design_check` 0 | **passed** 2026-11-30 (`4f40c0d`, branch `feat/fonts`): 5 calls, Playfair downloaded in 1.2 s, renders byte-identical offline with an empty font cache; `scripts/scenarios/design_fonts.py` | app side (font picker sections, previews) needs a person (DP) |
| DA-T3 | Wrap, refit and ungroup two independently placed Design layers | ≤ 5 frame calls + 2 ungroup calls after setup · world positions and stack preserved · fitted bounds within 0.01 units | **passed** 2026-12-03: 5 + 2 calls with fresh Windows MCP, frame 130 × 46 → 82 × 42, both roots kept their bounds and stack, PNG inspected; `scripts/scenarios/design_transform_geometry.py` | people pass not run |
| DA-T2 | Find matching product cards, space a swatch row and edit layers and variant axes in batches | ≤ 19 layout calls + 5 variant calls · smart gap 16 → 8 · one undo restores both labels · preserve other variant axes | **passed** 2026-12-03: 19 + 5 calls with fresh Windows MCP, exact selection counts, both labels restored, both Size axes preserved and missing State rejected atomically; 480 × 112 PNG inspected; `scripts/scenarios/design_selection_bulk.py` | people pass not run |
| DA-T2 page matching | Find duplicated artboards without selecting altered or hidden copies | 3 calls after setup · 2 matching artboards · 3 matching leaf layers | **passed** 2026-12-03 with fresh Windows MCP; changed offset and hidden ancestor excluded from the artboard matches | people pass not run |
| DA11 | Keep screens and local components on separate pages; scale and crop a section's artboard | ≤ 12 page calls · no hand coordinates · both pages and one separator survive reopening · ≤ 5 geometry calls | **passed** 2026-12-03: 12 + 5 calls with fresh Windows MCP; zero page coordinates, fixed-pivot 2× scale, unclipped export, 20 × 15 slice, reviewed 320 × 180 screen PNG; `scripts/scenarios/design_pages.py` | people pass not run |
| DA-T4 | Replace repeated text while preserving locked and differently cased copy | One edit · three replacements in two layers · one undo · inspect a render | **passed** 2026-12-02 (`a2faae8`): 10 total MCP calls, one edit, two unchanged controls, one undo and a reviewed 320 × 180 PNG; `scripts/scenarios/design_view_preferences.py` | people pass not run |
| DA-T4 native Layers selection | Select a named child layer without the pointer in the Windows app | 2 named rows · 1 disclosure · live `app_status` reports exactly that child | **passed** 2026-12-03 using `scripts/scenarios/design_layers_accessibility.ps1` and fresh Windows MCP | no full screen-reader or people pass |
| DA-T5 | Transfer a badge to two artboards, replace a placeholder and reuse its properties | ≤ 16 calls · four fresh IDs · two correct parents · one atomic refusal · preserve target ID and text · inspect PNG | **passed** 2026-12-02 (`9597f02`): 15 calls, one token and effect copied, 184 × 64 PNG reviewed; `scripts/scenarios/design_clipboard.py` | people pass not run |
| DA-T6 | File a draft, inspect a locked design and jump to a layer without replacing the open workspace | ≤ 8 filing calls · 2 lease calls · ≤ 12 review calls · 3 tab calls · 2 independent windows | **passed** 2026-12-02 (`8ada9d8`): 8 / 2 / 11 / 3 calls, exact native link focus and two isolated writers; `scripts/scenarios/design_files_presence.py` | people pass and operating system registration not run |
| DA-T7 | Set perspective on an intersecting cover and compare Preserve 3D and Flatten | ≤ 8 calls after setup · 8 depth samples · projected corners within 1 px · restore 2D bytes | **passed** 2026-12-02 (`a338be5`): 8 calls, 8 depth samples, 12 corners at ≤ 0.549 px, 3 reviewed PNGs and a shared-raster test; `scripts/scenarios/design_ab_projected_cover.py` | people pass and live-window pixel comparison not run |

**Design 1.0 reached 2026-11-30 (`ea0eda7`): DA1–DA9 re-run on the merged main, all pass.** DP1 (by hand) is still open.

**Design 1.0 (the module is complete enough to refine) = DA1–DA9 pass with their scripts in the repo, and DP1 passes
by hand.** Not in 1.0: collaboration (I), libraries across projects (H6), shaders and 3D (D8, B13), importing .fig or
Sketch, right-to-left text.

### Design · people (app)

| Id | Job | Targets | Status |
|:--|:--|:--|:--|
| DP1 | **First 15 minutes**: open a design space and build a card (frame with auto layout, text, icon, a token colour) with no help | no blocker · at most 3 "how do I…?" · friction log written | **not run: top priority** |
| DP2 | Rebuild DA1 by hand from its PNG (a Figma user) | ≤ 45 min · friction log | not run |
| DP3 | A heavy space: 500 nodes, pan, zoom, drag, select all | ≤ 16 ms a frame in a release build, no hitch | partly: 1 ms hover, 6 ms drag with 500 nodes (debug bench); never by hand |

### Motion · agents (MCP)

Spec: `docs/motion-funciones.md` (MO1–MO28, local only; P0 cut in its Appendix B). Missing features: `docs/last-feats.md`.

| Id | Job | Targets | Status | Needs |
|:--|:--|:--|:--|:--|
| MOA1 | Animate DA1's sidebar and cards in: a composition on the frame, staggered fade and slide in, ease out, 2 s at 30 fps; look at three instants | ≤ 8 calls · 0 hand coordinates · `composition_frame_render` at 0, 1 and 2 s looked at · 2 s frame = the design · one undo step | **passed** 2026-12-01 (`bc1cf15`, branch `feat/motion-core`): 4 calls, 0 `x`/`y` sent, cards 0.1 s apart, 2 s frame 0 pixels off `design_render`, undo one step; `scripts/scenarios/motion_customers.py` | app side is MOP1 |
| MOA2 | Export it: MP4 and GIF of the composition, and send it to Draft as a playing card | ≤ 3 calls · files play · the Draft card loops | **passed** 2026-12-01 (`3028e04`, branch `feat/motion-app`): 3 calls; MP4 H.264 1440 × 1024, 60 frames, 2.0 s; GIF 60 frames, loops forever; card `FramePreview` on the project board, animated; render 31.7 s (dev build); `scripts/scenarios/motion_export.py` | — |
| MOA3 | Edit someone else's animation by name: slow the cards down, change the easing, add a hold at the end | ≤ 5 calls · `timeline_read` before and after | **passed** 2026-12-01 (`78647a5`, branch `feat/motion-34`): 5 calls, 0 ids and 0 times sent, cards 500 → 750 ms (stagger 100 → 150 ms), all `ease_in_out`, sidebar unchanged, 2000 → 2500 ms, last frame 0 pixels off the design, one undo step; `scripts/scenarios/motion_edit_by_name.py`; re-run on `84f536c` with the app's Alt+drag stretch | app side needs a person (MOP1) |
| MOA4 | Animated component: DA8's Button gets an animated hover (fill and scale, 150 ms, ease out); every instance plays it, and changing the main's timing changes them all | ≤ 4 calls · instances only, no copied keys · `composition_frame_render` of two instances looked at | **passed** 2026-12-01 (`78647a5`, branch `feat/motion-34`): 4 calls, 0 keys on the top bar, both instances play *Hover* (Ask 300 ms later), fills sampled at the tokens' colours at 150/450 ms, 150 → 250 ms on the mains moves both; `scripts/scenarios/motion_component.py`; re-run on `84f536c` with instances in another mode playing its colours and the instance's start and length in the app | app side needs a person (MOP1) |
| MOA5 | Spring and a curved path: a card that bounces in along a curve | ≤ 4 calls · frames looked at | **passed** 2026-12-01 (`2d2e4df`, branch `feat/motion-moa5-6`; re-run on merged `main` `43f9c54`): 3 calls, 0 `x`/`y` sent, 12 frames looked at; 44–118 px off the straight line at 50–400 ms, past its place at 300–500 ms, back by 700 ms, exactly the design at 900 ms; `timeline_read` gives `spring_bouncy` and the handles; `scripts/scenarios/motion_spring_path.py` | app side needs a person (MOP1) |
| MOA6 | Several scenes: intro, screen and outro as nested compositions in one timeline | ≤ 6 calls · one export plays all three | **passed** 2026-12-01 (`2d2e4df`, branch `feat/motion-moa5-6`; re-run on merged `main` `43f9c54`): 5 calls, 0 ids, film fitted to 4000 ms (bars 0–1500, 1500–3000, 3000–4000), film frame = scene frame at 4 instants (0 px off), one MP4 H.264 800 × 500, 120 frames, 4.0 s, sampled frames show intro, screen, outro in order; `scripts/scenarios/motion_scenes.py` | precompose (MO8.12.2) and several compositions per frame (MO1.3) not needed; app side needs a person (MOP1) |
| MOA7 | Export for the web: Lottie and WebM with transparency | ≤ 3 calls · both play in a browser | **passed** 2026-12-01 (`f4a499b`, branch `feat/motion-moa7`; re-run on merged `main` `43f9c54`): 3 calls; WebM VP9 with alpha 1440 × 1024, 60 frames; Lottie 1.15 MB plays in lottie-web in Chromium, ≤ 0.16 % of pixels off at three instants, clear pixels stay clear; the WebM in a `<video>` keeps its alpha; `scripts/scenarios/motion_web_export.py` | Lottie text and icons are pictures, not vectors; app side needs a person (MOP1) |
| MOA8 | One button, three animations: Intro, Hover and Outro as named compositions on the same frame; then precompose the label and icon into their own scene | ≤ 5 calls · 0 ids · each composition renders on its own · the precomposed frame looks the same (0 px off at 3 instants) · one undo step | not run | several compositions per frame (MO1.3), precompose (MO8.12.2) |
| MOA9 | Variant transition: DA8's Button goes default → hover → pressed, its keys computed from the variants' own values | ≤ 3 calls · 0 hand-typed values · the last frame of each step = that variant's render (0 px off) | not run | variant transitions (MO16.2) |
| MOA10 | A paper plane follows a curve facing where it goes, at an even speed | ≤ 3 calls · rotation within 1° of the path's tangent · distance per frame within 5 % of the mean · frames looked at | not run | orient along path (MO14.3), speed by arc length |
| MOA11 | Logo reveal: a shape mattes the wordmark, and the mark's pieces follow their parent | ≤ 5 calls · pixels outside the matte clear · moving the parent moves every child · frames looked at | not run | track mattes (MO8.9), parenting (MO8.10) |
| MOA12 | Project timing: change the `fast` duration variable from 150 to 200 ms and every animation using it follows; a saved easing changes everywhere too | ≤ 3 calls for the change · every bound composition follows · `timeline_read` names the variable | not run | timing variables and saved easings (MO11.6, MO16.3) |
| MOA13 | Markers and work area: mark the intro's end and the loop, play only the work area, render just the range between two markers | ≤ 4 calls · markers by name · the render has exactly the frames between them | not run | markers (MO13.1), work area (MO13.2), render range (MO23) |

### Motion · people (app)

| Id | Job | Targets | Status |
|:--|:--|:--|:--|
| MOP1 | **First 15 minutes in Motion**: open a Design frame in Motion, add keyframes with the diamond and auto-key, drag bars in time, change an easing, play, export a GIF, send it to Draft | no blocker · ≤ 3 "how do I…?" · After Effects keys work · friction log | **ready for a person** 2026-12-01 (branch `feat/motion-app`): checklist in `docs/scenarios/MOP1-first-15-minutes-in-motion.md`, every step covered by a headless test (`motion/tests.rs`); nobody has run it |
| MOP2 | An After Effects user rebuilds MOA1's animation by hand from its MP4 | ≤ 30 min · friction log | not run |
| MOP3 | A heavy composition: 500 animated nodes, scrub and play | ≤ 16 ms a frame in a release build, no hitch | partly: 3.0 ms a frame headless (dev, 233 animated layers) |
| MOP4 | Customise shortcuts: change three, save the set, go back to the After Effects set | no blocker | not run |

### Mood board · agents (MCP)

| Id | Job | Targets | Status | Needs |
|:--|:--|:--|:--|:--|
| MA1 | "Build me a mood board about *X*" from Kiro (`--agent frankencanvas`) on a fresh project | ≤ 15 calls · images credited · palette · masonry · one undo step · render looked at | **not run: run it for real first and write the study**, as for DA1 | a render of Draft boards for agents (today `design_render` skips most cards); batch create on Draft boards |
| MA2 | Tidy a messy board: group by theme into walls, align, move duplicates to the trash | ≤ 8 calls · nothing lost · one undo step | not run | — |
| MA3 | Board from an idea: walls, notes and tasks from a paragraph | ≤ 6 calls | not run | — |
| MA4 | Palette from the board's images into project colours (and Design variables) | ≤ 3 calls | not run | — |

### Mood board · people (app)

| Id | Job | Targets | Status |
|:--|:--|:--|:--|
| MP1 | Collect references: drop 30 files, paste 5 links and 3 YouTube videos, sort them into walls, label them | no lag · nothing lost · friction log | partly: load bench (110 images, 25 videos, 40 GIFs, 300 notes: 2.2 ms a frame, debug); never by hand |
| MP2 | Find it later: search by text, label and kind; open the result | ≤ 3 actions | not run |
| MP3 | Present the board to a client | full screen, arrows, Esc | not run |

### Platform and submission

| Id | Job | Targets | Status |
|:--|:--|:--|:--|
| PL1 | A stale `fc-mcp` can't fool a scenario | the runner refuses a binary whose version isn't `HEAD` | passed 2026-11-27 (`mcp_session.py` + `serverInfo.version`) |
| PL2 | A judge installs from the README and a release binary on a clean machine | ≤ 10 min, no step missing | not run |
| SU1 | The video: MA1, DA1 and a minute of DP1, under 3 minutes | recorded, public, no copyrighted music | not run |

## Order until the deadline (lead's proposal)

Updated 2026-12-01: Motion is a launch mode (owner, 2026-11-30). MOA1, MOA2 and MOP1 join the order after MA1.


1. **DP1 and MP1 by hand** (owner or Sebastian, 15 minutes each): their friction logs decide the next fixes.
2. **MA1 for real** from Kiro, written up as a study; then fix until it passes. It is the demo.
3. **DA1 script back in the repo** and DA2 passing (both small).
4. DA3, then DA4 (components) if there is time; DA6 only for the SVG half.
5. PL2 and SU1 from 2026-12-02.

## How to add a scenario

Copy `docs/scenarios/TEMPLATE.md`: job, who, brief, targets with numbers, how to run it (script or checklist),
status history, friction log, the inventory rows it touches (for reference only). Agent scenarios get a script under
`scripts/scenarios/` built on `mcp_session.py`.
