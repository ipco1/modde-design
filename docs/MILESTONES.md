# Milestones

Where Frankencanvas stands against each goal, and what is left. Kiroween deadline: **2026-12-04, 14:00 Pacific**
(22:00 UTC). No extensions.

> **Retired on 2026-11-27.** These percentages counted functions ticked by reading the code; Design reached "about
> 70 %" this way and the first real session with it failed (`docs/agents/frankencanvas-mcp-estudio.md`). Progress is
> now the scenarios in `docs/ROADMAP.md`. This file is kept for history and for the submission checklist (M5), which
> still applies; don't update the percentages.

## Summary

| # | Milestone | Progress | Done | Partly | Not started | Total | Target |
|:--|:--|--:|--:|--:|--:|--:|:--|
| M1 | Mood board, functional | **99 %** | 39 | 1 | 0 | 40 | 11-26 |
| M2 | Interface kit applied (light and dark) | **done** (open items in TODO) | — | — | — | 8 branches | 11-27 |
| M3 | Agents for the demo (MCP + use cases) | **13 %** | 1 | 3 | 15 | 19 | 11-30 |
| M4 | SVG export (K1) | **87 %** | 3 | 1 | 0 | 4 | 12-01 |
| M5 | Kiroween submission | see checklist | — | — | — | — | **12-03** (a day of margin) |
| M6 | Draft P0, local (no server, no Design) | 92 % | 45 | 6 | 1 | 52 | after Kiroween |
| M7 | Draft P0, full spec | 81 % | 45 | 6 | 8 | 59 | needs a server |
| M8 | Draft complete (DR1–DR16) | 81 % | 91 | 13 | 16 | 120 | later |
| M9 | Collaboration (DR10) | 0 % | 0 | 0 | 8 | 8 | later |
| M10 | Design mode, basic (design one screen) | 60 % | 68 | 55 | 37 | 160 | later |
| M10 | Design mode, basic (design one screen) | 55 % | 51 | 74 | 35 | 160 | later |
| M11 | Design system (components, styles, variables) | 15 % | 4 | 19 | 70 | 93 | later |
| M12 | Code export (K2–K4) | 0 % | 0 | 0 | 11 | 11 | after M10 |
| — | Design complete (parts A–I) | 30 % | 72 | 140 | 258 | 470 | — |
| — | Story | not specified | | | | | waits for a decision |
| — | Motion | specified (`docs/motion-funciones.md`, MO1-MO28) | | | | | launch mode (owner, 2026-11-30); MOA1–MOA7 pass, the app screen is built and MOP1 waits for a person (2026-12-01) |

M1–M5 are the Kiroween cut, in that order. Everything from M6 on is after the deadline unless the owner pulls it in.

---

## M1. Mood board, functional (99 %)

The board someone uses to collect a project's references.

**Functions (40):** boards and navigation DR2.1–DR2.3; canvas DR3.1–DR3.3, DR3.7; items DR4.1–DR4.5, DR4.7–DR4.9,
DR4.11 (masonry); kinds DR5.1 note, DR5.2 heading, DR5.4 link, DR5.5 image, DR5.6 image stack, DR5.7 file, DR5.8 video,
DR5.11 swatch, DR5.12 font, DR5.16 line; text DR6.1–DR6.5; organisation DR7.2 column, DR7.3 Unsorted, DR7.4 labels;
DR11.1 undo, DR11.4 trash, DR12.1 search, DR13.5 themes, DR15.2 drag in, DR15.4 image bank.

**Left:**
- [x] DR13.5 Light and dark themes (theme preference, `view_set` theme), merged with M2
- [x] DR15.4 Built-in image bank: Openverse (no API key), with author, source and licence; `image_bank_search`,
  `image_bank_add`
- [~] DR15.2 Drag in from outside: files work; links and images dragged from a browser are blocked by winit (it
  drops non-`file://` URIs on X11), so they come in by paste. Needs a winit patch or a newer winit
- [x] DR5.8 Video: YouTube/Vimeo play in a mini player window (a Chromium-family browser's app window), else the
  browser
- [x] DR2.3 Navigate between boards (a second window and pages in the tree moved out: multi-viewport, `projects.rs`)
- [x] DR4.7 Delete (stuck drawings test added)
- [x] Load check at the target size (110 images, 25 videos, 40 GIFs, 300 notes), frame times in `docs/HISTORY.md`
  (spec task 1.8)

**Done when:** all of the above, and a fresh project can be turned into a v3-style mood board by hand without a crash
or a visible lag at the target load.

## M2. Interface kit applied (light and dark)

The app looks like the kit in `kiroween thing.pen`, in both themes. Detail: `docs/agents/ui-kit-status.md`.

Done: every branch merged into `main` (up to `6fd2078`), both reviews run and their majors fixed. What is still
open is in `docs/TODO.md`, "Interface kit in the app" (owner decisions, small kit follow-ups, nothing tested by
hand).

**Done when:** the 8 branches are merged, build, clippy and tests pass, the app runs in light and dark, window-only
screenshots match the kit PNGs (D-02…D-13, H-01…H-06, E-01…E-05), and the 2 review agents have run.

## M3. Agents for the demo (13 %)

"Kiro, build me a mood board about X" works end to end, and the agent's work shows live and undoes in one step.
This is the differentiator and most of the "Technological Implementation" score.

**Functions (19):** DR16.1–DR16.7 and the 12 DR17 use cases.
- Done: DR16.7 live client. Partly: DR16.1 transport, DR16.4 read tools, DR16.5 write tools.
- Not started, and needed for the demo (spec `.kiro/specs/kiroween-cut/` task 3):
  - [ ] DR16.4.5 see images (an `image_view` tool with a thumbnail)
  - [ ] DR16.5.10 images from a URL, with attribution
  - [ ] DR16.5.2 batch: a wall or column with N cards in one call, partial success
  - [ ] DR16.6 safety rules: per-call limits (the rest needs a server)
  - [ ] Run the DR17 cases from Kiro and tick the ones that work: at least board from an idea, mood board, colour
    palette, tidy a messy board
- Not for Kiroween: DR16.2 authorisation screen and DR16.3 connection management (they need a server).

**Done when:** the four DR17 cases above run from Kiro (with `--agent frankencanvas`) on a fresh project, and each
one undoes as one agent turn.

## M4. SVG export (87 %)

Logos, icons and drawings export as SVG. Spec `.kiro/specs/kiroween-cut/` Requirement 5, task 6; part K1 of
`docs/design-funciones.md`.

- [x] K1.1 Export to an SVG file (`fc-core/src/export/svg.rs`): rectangles, ellipses, bezier paths, text, images,
  frames
- [x] K1.2 Copy as SVG
- [x] K1.3 Warnings for what can't be exported (toast and `skipped`)
- [~] K1.4 Export a logo or icon in one click: select its frame, Export as SVG…; no list of export assets yet
- [~] `fc-mcp` `export_svg` tool [x]; PBT 5.4 [ ] (a unit round trip through `svg::sanitize` and `svg::size`
  exists, not the proptest)

**Done when:** K1.1–K1.3 and the MCP tool work, and an exported SVG reimports at the same size.

## M5. Kiroween submission

From the official rules (2026-11-16 version). Target 2026-12-03 to keep a day of margin.

**Repository**
- [x] `/.kiro/` at the root and not in `.gitignore` (steering, specs, hooks in the custom agent, skills)
- [x] `LICENSE` (AGPL-3.0, every commit since the first) at the root
- [ ] Repository public on GitHub, and the licence shows in the About box
- [ ] Check `app/workspace.json` (tracked) for personal test data before going public
- [x] Credit third-party assets in the README (Phosphor icons, Inter and Geist Mono fonts)
- [x] README: what it is, how to build and run, ffmpeg requirement, how to connect the MCP server

**Running app for the judges**
- [ ] A URL to a working build: GitHub Releases with binaries (Linux at least; Windows and macOS if they build),
  plus build steps for the rest. The judges may only watch the video, but the link is required
- [ ] Test it on a clean machine or container from the README alone

**Submission form**
- [ ] Category: **Frankenstein**
- [ ] Text description: features and functionality
- [ ] Kiro writeup: CLI over ACP (T3 Code), custom agent, hooks, spec-driven work (`kiroween-cut`), steering, MCP
  (`fc-mcp` and the agent building boards), PBT (spec task 5), parallel agents in worktrees with briefs and reviewers.
  Evidence: `.kiro/`, `docs/HISTORY.md`, about 142 local Kiro sessions on this project
- [ ] Video under 3 minutes, public on YouTube, no copyrighted music or third-party trademarks: problem, who it is
  for, the mood board, Kiro building a board live, undo of the agent turn, SVG export
- [ ] Team members on Devpost (Sebastian, if he is on the team; 3 at most)

**Optional bonuses**
- [ ] Blog post about the build that says it is for Kiroween 2026 (Bonus Blog Prize)
- [ ] Social post that starts with `#KiroweenHackathon26` (Social Blitz)
- [ ] Kiro credits: the request form closes **2026-12-01, 12:00 Pacific**

## M6–M12. After Kiroween

| # | Milestone | What is missing, biggest first |
|:--|:--|:--|
| M6 | Draft P0, local | Not started: DR16.6 MCP safety rules. Partly done: DR1.6, DR6.7, DR15.2, DR16.1, DR16.4, DR16.5. Leaves out what needs a server and DR5.21 (needs Design) |
| M7 | Draft P0, full | M6 plus roles, invites, comments and real time (DR10.1, DR10.2, DR10.5, DR10.6), MCP authorisation and connections (DR16.2, DR16.3), the design space card (DR5.21) |
| M8 | Draft complete | M7 plus the rest of export and import (DR14.1.3, DR14.1.4, DR14.2, DR14.3), slide transitions (DR13.3), web clipper and phone capture (DR15). Done in the moodboard run: presentation (DR13.1, 13.2, 13.4), free walls and zone frames (DR7.1, DR7.6), board PNG/PDF (DR14.1.1–2), one-file projects (DR14.4) |
| M9 | Collaboration | `fc-server`, share link with a token, assets by hash, presence with the agent as a collaborator, undo per person (spec task 4) |
| M10 | Design mode, basic | Built (2026-11-26, spec task 7 and the design-layout run): the mode (switcher, Back to Draft, DR5.21 card), frames (B3: 3 of 6 done), the layers panel (B2.1), the properties panel; typography (E: 22 of 53 done: any installed or project font, line height, spacing, alignment, resizing, case, truncation), auto layout (F: 17 of 41 done, 7 partly) and constraints (B12.1), tool groups (G-13), rulers, guides and measuring (A6.8, A6.9, A7.1), the Assets tab. Missing: groups (B3.5), effects (D7), grid auto layout (F9), real italic faces, draggable padding handles |
| M10 | Design mode, basic | Built (2026-11-26, spec task 7): the mode (switcher, Back to Draft, DR5.21 card), frames (B3: 4 of 6 done), the layers panel (B2.1), the properties panel, font family and weight; then (`design-shapes` run) groups and mask groups (B3.5, B11), polygons and stars (C1.7–C1.8), vector edit (C5.1–C5.3), booleans, flatten and outline stroke (C3.1, C9.1–C9.2), stacked fills, gradients and image fills (D1, D10.3), stroke position, dashes, caps and joins (D5), effects (D7.1–D7.5) and blend modes (D9, canvas Soon). Missing: auto layout (F: 0 of 41 done), most of text properties (E3), tool flyouts (G-13), background blur and blend modes on the canvas |
| M11 | Design system | Components (G: 1 of 63), styles and variables (H1–H4), modes and themes |
| M12 | Code export | K2–K4 (HTML + CSS + JS, HTML + Tailwind, React + CSS) on one intermediate tree; needs M10, then M11 for variables and components |
| — | Story | Waits for the owner's decision: inside Draft, its own mode, or later |
| — | Motion | A launch mode (owner, 2026-11-30). Spec `docs/motion-funciones.md` (local); interface in Pencil (`kXscc`, `MbAyr`, `smUKp`/`lABwq`). Old timeline parked in `crates/fc-app/parked/timeline.rs`; keyframe code in `fc-core/src/motion.rs` |

## Changelog
- 2026-12-03: M10 scenario evidence: DA11 reopened two isolated pages and a separator; DA-T3 wrapped, fitted and
  ungrouped free layers without changing their placement. M11: DA-T2 applied one variant axis across different
  instances and rejected a missing combination atomically. Both still need the people pass; historical counts unchanged.
- 2026-12-02: DA-T7 exercised beta depth, perspective and nested flattening on Windows for M10. M4 remains SVG;
  projected designs export to PNG, not SVG. People pass pending; historical counts unchanged.
- 2026-11-27: design-ux run: B2.2, B4.1, B6.3 done (M10 to 60 %); H2.2, H4.1, H4.8 done, H4.1 from partly (M11 to
  15 %); "Design complete" moved by the same rows. Statuses from the code and headless tests, not from a look.
- 2026-11-27: `design-mcp` run (MCP side of Design v2): explicit parents, `design_apply`/`read`/`check`/`render`,
  variables with modes (H1, H3 partly), Phosphor icons; the study's acceptance screen in 9 calls. Rows of M10, M11
  and M3 not recounted yet (counts unchanged); the lead recounts after the design-ux merge.
- 2026-11-26: M6–M8 recounted after the moodboard run: DR13.5 ticked (stale), DR7.1, DR7.6, DR13.1, DR13.2,
  DR13.4, DR14.4, DR6.8, DR5.20 done; DR13.3 and DR14.1 partly.
- 2026-11-26: M10 to 59 % (design-layout run): 33 rows of A, B12, E and F moved (31 to done, 2 to partly; the lead's
  judgment that all of them belong to M10).
- 2026-11-26: M10 to 55 % after the `design-shapes` run (B, C, D recounted: 17 rows to done, 3 to partly);
  "Design complete" moved by the same rows.
- 2026-11-26: M1 to 99 % (m1 run): DR15.4, DR5.8, DR2.3, DR4.7 done, load check done; M6–M8 recounted for DR2.3,
  DR4.7, DR8.3 (and DR5.8, DR15.4 in M8).
- 2026-11-26: M4 (K1.1–K1.3 done, K1.4 partly) and M10 (B2.1, B3.1–B3.3 done) after the Design basic run; M10's
  other counts are as they were.
- 2026-11-23: first version.
