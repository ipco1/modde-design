# Recommendations (2026-11-23)

Judgment calls from a review session with the owner. None of this is decided: each point is a recommendation, and the
owner's choice goes into AGENTS.md (feedback log) and `docs/TODO.md` when it is made. Facts behind them are in
`docs/draft-funciones-v1.01.md` § Fuentes → Verificación and in `docs/design-gap.md`.

## 1. YouTube and Vimeo inside the app (DR5.8.1)

Today the card shows the thumbnail, title and channel (oEmbed) and plays the video in the browser, because egui can't
embed a web player.

| Option | What it is | Cost and limits |
|:--|:--|:--|
| **A. Floating mini player** (recommended for Kiroween) | Play opens a small window in a corner with the official YouTube or Vimeo player, in a webview (`wry`, Tauri's crate) | Simplest. Legal: it is the official player. No sync with the canvas |
| B. Webview over the card | The player sits on the selected card and follows pan and zoom, one at a time (fits the video playback budget) | Looks best, much more work. The native window always draws above egui, so menus and popups go under it. On Linux `wry` embeds as a child only under X11 (the app already runs on XWayland) |
| C. Keep the browser | Polish the card instead, e.g. open at a saved minute | No new work |

Not an option: playing YouTube through our ffmpeg player, because it needs a download, which YouTube doesn't allow.

## 2. Frames from YouTube and Vimeo (DR5.8.3)

Grabbing a frame from an uploaded video already works. For YouTube and Vimeo nothing can be downloaded, so:

| Option | What it is | Notes |
|:--|:--|:--|
| **A. Screen-region capture** (recommended) | The user pauses the video, clicks "Capture" in the app and picks a region. Saved as an image linked to the video and the minute | Linux: the desktop screenshot portal (`ashpd`). Works for anything on screen, not only video, so it is a mood board feature too. Pairs with the mini player (capture that window) |
| B. Public thumbnails | The few fixed images YouTube publishes per video | Instant, but the user can't pick the frame. Good as a quick menu option next to A |

## 3. Design mode export (part K of `docs/design-funciones.md`)

- **SVG first** (K1, in the Kiroween cut, spec `.kiro/specs/kiroween-cut/` Requirement 5): it works on the rectangles,
  ellipses and bezier paths that exist today, so logos drawn in Draft can export now.
- **Code export later** (K2–K3): HTML + CSS + JS, HTML + Tailwind and React + CSS need frames and auto layout (part F,
  0 of 43 done). Without them only absolute positioning comes out, which isn't usable code.
- **One intermediate tree, four small writers** (SVG, HTML + CSS, Tailwind, React), all in `fc-core/src/export/`,
  each also an `fc-mcp` read-only tool, so Kiro can export too.
- Until frames exist, "design to code" can be shown in the demo as Kiro reading the board over MCP and writing the
  code itself.

## 4. What to spend the time on before 2026-12-04

Worth it for the judges:
- The mood board (DR3–DR5): the core, mostly done.
- MCP and agents (DR16, DR17): the differentiator and the "Technological Implementation" score. "Kiro, build me a mood
  board about X" end to end. DR17 is at 0 of 12.
- Undo an agent turn and watching it work live (DR11.2, DR16.7): done, and they show well on video.
- Light and dark theme (DR13.5): in progress in the UI kit run.
- Drag images in from the browser (DR15.2, P0, half done).
- Demo ideas that reuse the agent: "upload your material and Kiro sorts it" (DR14.3.5) and "find references on
  Unsplash with attribution" (DR15.4).

Not worth it now:
- Full collaboration (DR10): roles, invites, comments, real time. Hard to show in 3 minutes. At most a share link.
- MCP authorisation and connection screens (DR16.2, DR16.3) and quotas (DR19): only make sense with a server.
- Export to PDF or Word, importing from Milanote, Miro or Notion (DR14), web clipper and phone capture (DR15.1,
  DR15.3), the rest of the preferences (DR18), Spanish UI (DR18, P0, but the judges read English).
- More work on what was built outside the cut (kanban, tables with formulas, templates, calendar, reminders): keep
  it, add nothing.
- Design mode as a whole (477 functions, about 10 % there): not ready by the deadline, except SVG export.

## 5. Kiro usage for the submission

- Launch Kiro with the custom agent (`kiro-cli chat --agent frankencanvas`, or `kiro-cli acp --agent frankencanvas` for
  ACP clients such as T3 Code; or set it as default with `kiro-cli agent set-default`) so the steering, the hooks and the fc-mcp
  server are really used, and tick `.kiro/specs/kiroween-cut/tasks.md` as work lands.
- Write down in the writeup how the parallel UI-kit agents ran (worktrees, briefs, reviewers) and that Kiro ran over
  ACP from T3 Code: that is what the judges ask about.
- About 142 local Kiro sessions mention kiroween1 (`~/.kiro/sessions`): evidence for the writeup.
- Licence: MIT and AGPL-3.0 both meet the rules. AGPL only if a hosted version or a startup is planned; then change
  `Cargo.toml` too.
- Before making the repo public: check `app/workspace.json` (tracked) for personal test data.
