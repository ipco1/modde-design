# Design partials: briefs for 16 parallel agents (2026-12-03)

Source: `docs/function-recount.md` (recount at `82cb769`) and `docs/design/web-cut.md` (owner 2026-12-03: Design
targets web pages; part I stays in scope). Each track finishes the **partial** (`[~]`) rows that are in scope. A
missing row is included only where a partial can't be finished without it (marked "needed").

Rows left out on purpose: everything `web-cut.md` parks, and the server-only rows (I1.1, I4.1, I4.9, I8.1).

How to use: give each agent the shared brief below plus **one** track, each in its own git worktree of `main`
(`82cb769` or later). The track briefs name the rows, the gap, the main files and what "done" means. When all
16 report, run the integration brief at the end with one agent.

## Run of 2026-12-03: 8 agents, two tracks each

The 16-agent run was stopped by the owner; it runs again as **8 agents, two tracks each** (owner: "max 8 agents,
compilar remoto only"). Read "15 other agents" in the shared brief as "7 other agents". Pairs, chosen so each agent
owns one area of files: A = 1 + 2 (export), B = 3 + 6 (paint), C = 5 + 7 (radius, stroke, multi-edit), D = 4 + 13
(colour and variables), E = 8 + 9 (text), F = 10 + 16 (layout and shortcuts), G = 11 + 12 (components), H = 14 + 15
(comments, versions, SVG paste). The integration order stays the track order of the integration brief.

**Remote builds only.** No `cargo`, `rustc` or `rust-analyzer` build on this machine, not even `cargo check` or
`cargo test`. Every build goes through `/home/longrun/.t3/projects/kiroween1/scripts/remote-cargo.sh`. `rustfmt` on a
single file is fine.

---

## Shared brief (paste this first, then one track)

You are one of 16 parallel agents finishing Design mode's partial functions in Frankencanvas (Modde), a Rust
workspace. Your checkout is a fresh git worktree of `main`. If you are in `/home/longrun/.t3/projects/kiroween1`
itself (the main checkout), stop and tell the lead. Work only in your worktree.

Read first, in this order:
1. `AGENTS.md` and `.kiro/steering/*` in your checkout. Load and follow `.kiro/skills/mcp-parity/SKILL.md` and
   `.kiro/skills/code-style/SKILL.md` before writing code.
2. By absolute path (newer than your checkout may be): `/home/longrun/.t3/projects/kiroween1/docs/function-recount.md`
   (Design sections: each row says what is missing and where) and
   `/home/longrun/.t3/projects/kiroween1/docs/design/web-cut.md` (section 3: the verdict and the smaller "simplify"
   version of each row; build the version it describes, not more).
3. The spec, by absolute path: `/home/longrun/.t3/projects/kiroween1/docs/design-funciones.md` (Spanish; the row
   ids). Research: `/home/longrun/.t3/projects/kiroween1/docs/research/pen.md`.
4. The Pencil kit `/home/longrun/.t3/projects/kiroween1/modde ui.pen` through the pencil MCP, read only (Design
   components `KELfE`, bars and panels `WEDZ9`, screens `b3W41`/`VWmoM`, menus and bars `eGS4e`). Do NOT edit the
   .pen file: 16 agents share it. Where the kit has no design, follow the nearest kit component and mark the code
   with `// ponytail:`.

Rules:
- MCP parity: every user action is a core `Command` (or a `design_apply` operation) applied in `fc-core`, the UI
  emits it through `app.dispatch`, `fc-mcp` exposes it, and tests cover core and MCP. `tool_name()` in fc-mcp is an
  exhaustive match. A new design property must also show in `design_read` and survive `design_apply` round trips.
- Web first: where a row touches the HTML/CSS export (`fc-core/src/export/code.rs`), say what CSS it should become,
  but only edit `code.rs` if your track owns it (tracks 1 and 2). Otherwise list it under "Requests for the lead".
- Target load: boards with 100+ images, 20–30 videos, 40 GIFs. No per-frame allocation or decode on the UI thread.
- All UI strings in English. Chrome is grey, one accent `#F25B02`, canvas selection blue, Phosphor icons, no
  emoji, 4 px grid, text contrast ≥ 4.5:1.
- 15 other agents edit Design at the same time. Stay inside your track's files. When you must touch a shared file
  (`fc-core/src/model.rs`, `paint.rs`, `design_tree/apply*.rs`, `design_tree/read*.rs`, `command.rs`,
  `fc-mcp/src/tools/design*.rs`, `inspector/design.rs`, `shortcuts.rs`), keep the change small and additive (new
  fields with serde defaults, new variants, new functions, new submodules). Don't reformat or reorder code you didn't
  change. Old files must load unchanged (serde defaults; no migration unless you must, then say so).
- BUILDS: never run cargo locally. `scripts/remote-cargo.sh` is not tracked, so call it by absolute path from your
  worktree: `/home/longrun/.t3/projects/kiroween1/scripts/remote-cargo.sh check -p fc-core`, `... test -p fc-core
  <filter>`, `... check -p fc-app --tests`. Once at the end: `... clippy --workspace --all-targets` (no warnings)
  and `... test --workspace --no-fail-fast`. It snapshots your working tree (untracked files included). If the
  builders are busy it queues: wait, don't fall back to local cargo.
- Commit your work on your worktree's branch when the final checks pass (plain message naming the track; never
  credit Claude or any AI). Don't merge into `main`, don't push.
- Don't edit `docs/HISTORY.md`, `docs/function-recount.md`, `docs/TODO.md`, `docs/MILESTONES.md`, `AGENTS.md` or the
  .pen file. Put your HISTORY entry text in your final report.
- Nobody can use the app for you. Headless app tests and `design_render` (fc-mcp) renders are how you check UI; say
  plainly what a person still has to try.

Final report (your last message), in English:
1. Each row you worked on: new status (Built / Partial) by the recount's rules, and what is still missing.
2. Branch, commit SHA, files changed, new Commands / `design_apply` operations / MCP tools or fields.
3. Verification: the exact remote-cargo commands and results (pass counts, clippy warnings).
4. Invented UI or values (`// ponytail:` list).
5. A `docs/HISTORY.md` entry (newest-first format, like the existing ones).
6. Requests for the lead (changes outside your track, export CSS you couldn't write, likely merge conflicts).

YOUR TRACK:

---

## The 16 tracks

### Track 1 · Export: paint and effects as CSS
Rows: K2.3 (paint part), D7.4 (layer blur → `filter: blur()`), D9.2 and D9.5 (blend → `mix-blend-mode`), D10.6
(brightness, contrast, saturation → `filter`), D10.8 (video card → `<video autoplay muted loop>`).
Gap: the code export writes one solid colour per box and sends gradients, image fills, extra fills, shadows, blur
and blend to `notes` (`export/code.rs`). Write CSS for every paint the model already has: linear and radial
gradients, stacked fills as multiple backgrounds, image fills (`background-image` with size and position), drop
and inner shadows as `box-shadow`, layer blur, background blur (`backdrop-filter`), blend modes, opacity, image
adjustments. Also the HTML/Tailwind variants of each.
Files: `fc-core/src/export/code.rs` (+ new `export/code/` submodules), its tests; fc-mcp export tool docs.
Done: DA6-style screen with a gradient, shadow, image fill and a blurred nav bar exports with 0 paint `notes`; the
tests compare the CSS strings; a Chromium check through `scripts/scenarios/` if one exists for the export (say if
not). Leave per-corner radius, per-side border, conic gradients and links to tracks 5, 3 and 2: write their CSS
only if those fields already exist when you rebase, otherwise list the CSS in your report.

### Track 2 · Export: structure, links and the "Copy as" menu
Rows: K2.3 (structure part: semantic tags `header`/`nav`/`h1`–`h6`/`p`/`a`/`button`/`img alt`, from layer names
and roles), K3.1 (`prefers-color-scheme` next to `data-mode`, no JS), K4.3 ("Copy as HTML", "Copy as Tailwind" in
the Design context menu with a shortcut; "Copy as React" waits for K3.3), K1.4 (a format and scale export preset
per frame, the kit's G-02 Export page), E9.3 (export part: `<a href>` from links).
Files: `fc-core/src/export/code.rs` structure parts (coordinate with track 1: you own the tag/attribute writer,
track 1 owns style writing; put your code in a new `export/code/structure.rs`), `fc-app/src/clipboard/design.rs`
(the "Copy as" entries), `fc-app/src/design/export.rs`, kit G-02.
Done: exported HTML of a page with a header, nav links, a heading and an image has the tags, `href` and `alt`;
context menu entries copy HTML/Tailwind; the preset survives save and `design_read`; tests in core, MCP, app.

### Track 3 · Fills and gradients
Rows: D1.1 (reorder fills with up and down buttons), D1.3 (a gradient bar with draggable stops in the panel, and an
angular gradient = CSS `conic-gradient`, drawn on the canvas, in SVG and `design_render`), H4.2 (bind gradient
stops and shadow colours to colour variables, exported as `var()`).
Files: `fc-core/src/paint.rs` (add the angular kind), `export/svg/` paint, `fc-app/src/inspector/design_paint.rs`,
`canvas/vector_paint.rs` (angular drawing), `design_tree` read/apply for the new fields.
Done: an angular gradient renders the same on canvas, SVG and `design_render`; stops drag in the panel; a stop bound
to a variable follows a mode switch; tests in core, MCP and app.

### Track 4 · Colour picker, eyedropper, contrast, variable from colour
Rows: D2.1 (a real picker in Design colour fields after the kit's G-07: square + hue + alpha, fill-type tabs,
Custom/Variables tab, page colours), D2.2 (Hex, RGB, HSL fields, and paste any CSS colour string), D2.3 (show the
contrast ratio `design_check` already computes, when picking a text colour), D3.1 (eyedropper in Design colour
fields and the `I` key, reusing Draft's `color_picker.rs`), D3.2 ("Create a variable from this colour").
Files: a new picker widget under `fc-app/src/design/color/` (or extend `fc-app/src/color_picker.rs` additively),
`inspector/design/tokens.rs`, `swatch_font/` eyedropper (reuse, don't fork), core `color/convert.rs` (CSS colour
parsing), `variables.rs` for the new-variable command.
Done: every Design colour field opens the new picker; typing `rgb(…)`, `hsl(…)`, `#rrggbbaa` or a CSS name works;
eyedropper picks from the canvas; "Create variable" makes a variable bound to the field (Command + MCP); tests.

### Track 5 · Corner radius and stroke per side
Rows: C2.1 (radius on images too, a canvas radius handle on rects, frames and images), C2.2 and D6.2 (needed:
four corner radii, CSS `border-radius` with four values; Shift-click links/unlinks in the panel), D5.3 (stroke
weight per side, CSS `border-top` and friends).
Files: `fc-core/src/model.rs` / `kinds/frame.rs` (add per-corner and per-side fields with serde defaults; keep the
single `radius`/`stroke_width` as the uniform case so old files and Motion's `Property::Radius` keep working),
`paint.rs`, `export/svg/`, `canvas/vector_paint.rs`, `inspector/design*.rs`, `design_tree` read/apply, variables
binding where `radius` binds today. Write the CSS in `code.rs` only as a request for tracks 1/2 (list it).
Done: four different corners and a bottom-only border render the same on canvas, SVG and `design_render`; old files
load the same; Motion's radius animation still works on uniform radius (test it); tests in core, MCP, app.

### Track 6 · Background blur on the canvas, gradient text
Rows: D7.5 (draw background blur on the canvas, with an SVG form or a clear raster fallback in `design_render`; the
panel stops saying "Soon"), E1.5 (a gradient fill on text, CSS `background-clip: text`; text takes fills where the
kind allows it, `paint::takes_fills`).
Files: `fc-app/src/canvas/vector_paint.rs` / `design_paint` drawing, `fc-render` raster for `design_render`,
`paint.rs` (`takes_fills`), text drawing in `canvas/cards/` for Design text, `export/svg/`.
Done: a frame with background blur over an image shows the blur in the app (bounded cost: blur at the shown size,
cached per revision, no per-frame decode) and in `design_render`; a heading with a gradient fill renders in the
app, SVG and `design_render`; tests; give a frame-time number for 20 blurred frames on a heavy board if you can.

### Track 7 · Editing many layers at once
Rows: B5.1 (add mixed radius, opacity and the text fields to the multi-selection panel; stop there), B5.2 and E1.3
(family, size, weight and colour across a multi-selection of texts; plain content stays as today).
Files: `fc-app/src/inspector/design/bulk.rs` (+ submodules), the core command(s) the bulk panel uses.
Done: selecting 3 rects and 2 texts shows mixed values and edits all in one undo step; MCP does the same edit in one
call (say which tool); tests in core and app.

### Track 8 · Rich text: per-span size and weight, links
Rows: E12.1 and E3.3 (per-span font size and weight on top of bold, italic, colour, link; exported as `<span>`
with style), E9.3 (edit a link's URL in the app: a small link popover on the selected span, plus a hover preview of
the URL only if cheap).
Files: `fc-core/src/richtext/` (dialect and edits), `fc-app/src/richtext/` (layout, editor, popup), the Design text
card, `design_tree` text read/apply (`design_tree/text*`), `text_metrics.rs`. Export of spans: request to track 2.
Done: a heading with one bigger, bolder word lays out, saves, reads back through `design_read` and renders in
`design_render`; a link URL edits in the app; tests in core, MCP and app.

### Track 9 · Text styles in the app, missing fonts
Rows: E12.2, H1.2, H1.5 (create a text style from the selection with "+", edit it, and every text using it
follows), H1.7 (delete a style in the app; texts keep their values), E7.5 (a missing-fonts list in the app with
"replace one"; `design_check` already finds them).
Files: `fc-app/src/design/styles.rs`, `design/assets.rs` (styles list), `inspector/design/` typography section,
core `typography.rs` / `variables.rs` (text styles), `design/font_picker.rs` for replace.
Done: create, edit, apply and delete a text style without an agent; the commands are the same ones
`variables_set` uses (or new ones with MCP tools); missing fonts list replaces a font across the board in one undo
step; tests.

### Track 10 · Auto layout and grid
Rows: F3.2 (space-around and space-evenly in `Distribution`, CSS `justify-content`), F5.2 (needed, small: baseline
alignment, CSS `align-items: baseline`), F8.1 (arrow keys reorder a child in the flow), F8.2 (drop at the slot under
the pointer with an insertion line, not at the end), F8.3 (Ctrl+D inside a flow puts the copy right after the
original, like `design_apply` `copy`), F9.9 (column and row start fields in the panel; MCP already has them).
Files: `fc-core/src/auto_layout.rs` + `auto_layout/`, `fc-app/src/canvas/drag.rs` (drop slot), `clipboard/mod.rs`
(Ctrl+D path, keep the change small), `inspector/design/` layout section. Export CSS of the new values: request.
Done: each behaviour in headless app tests and MCP; space-evenly and baseline in `design_render`; tests in core.

### Track 11 · Variants, swapping the main, components from other pages
Rows: G7.1, G7.5 (combine selected mains as variants from the app, over `component_combine`), G7.2 (set a
variant's property values in the app), G7.4 (needed: "+ Add variant" duplicates the selected variant), G7.9
(needed, small: rename a variant property or value), G4.1 (swap an instance's own main from the panel; MCP
`instance_set` already does it), A4.3 (insert a component that lives on another page from Assets).
Files: `fc-app/src/design/components.rs`, `design/assets.rs`, `inspector/design/component.rs`, core
`components*` (cross-page insertion likely needs a new command: say so and add it).
Done: a person could make a Button set with 2 variants and swap an instance to it without an agent (headless test
does it); cross-page insert works and updates when the main changes; tests in core, MCP and app.

### Track 12 · Component properties
Rows: G8.2 (boolean property) and G8.3 (text property): define them in the app and after the component exists
(today not even MCP can: `component_create` refuses an existing main; add a command and tool to add, rename and
delete properties on a main), G8.7 (needed: change a property's default where it is defined), G8.8 (needed:
rename and delete; park reorder).
Files: core `components*` (property definitions), `fc-mcp/src/tools/` component tools, `inspector/design/
component.rs` (a properties section on the main). Coordinate with track 11: you own property definitions, it owns
variants; put your code in new submodules.
Done: add a boolean "Has icon" and a text "Label" to an existing Button main, instances get the controls, rename
and delete work, old files load; tests in core, MCP and app.

### Track 13 · Variables and tokens, design check in the app
Rows: H2.3 ("Copy as CSS" for the selected variables in the Variables window), H2.10 (pasting into another project
brings the variables it uses, by name; no conflict dialog), H8.1 (show `design_check`'s list in the app: a panel or
section that lists contrast, overflow, clipping, missing fonts and icons, and selects the layer on click).
Files: `fc-app/src/design/variables.rs` (window), `fc-app/src/clipboard/` design paste (small, additive),
`fc-core/src/variables.rs`, `design_tree/check.rs` (reuse), a new `fc-app/src/design/check_panel.rs`.
Done: copy 5 variables as CSS custom properties with modes; paste a component into a second project and its
colours stay bound; the check list shows the same results as MCP `design_check`; tests.

### Track 14 · Comments in Design
Rows: I3.1 (the Comment tool and `C` in Design), I3.2 (anchor to a layer and follow it; no text range or region),
I3.3 (image attachments), I3.5 (reactions per message, not per card), I3.6 (hide all comments, clusters of
nearby pins at low zoom), I3.7 (a comment list panel with All, Unread, Mine, Resolved, kit `52 · Collaboration`
`CrUcg`), I3.11 ("the anchored layer was deleted" note), I3.12 (local part: unread state and copy link to a
comment), I3.4 (local part: agents in the `@` list).
Files: `fc-app/src/canvas/comment_pins.rs`, comment cards, a new comments panel module, core comment model
(`kinds/comment*` or wherever comments live), `fc-mcp/src/tools/comment.rs`.
Done: each row in headless app tests and MCP; unread survives a restart; tests in core and MCP.

### Track 15 · Versions and paste/import of SVG
Rows: I5.4 (view an earlier version on the canvas, read only, with "Restore" and "Back"), I5.6 (needed, small:
duplicate a version; also rename, which the Settings recount lists as missing), I7.3 (pasted SVG markup becomes the
same SVG node a file import makes), C12.1 (an SVG node goes inline into the HTML export instead of an `<img>`:
write the request for track 1/2 if they own the line; the node side is yours).
Files: `fc-app/src/versions/`, core version/history code (`history.rs`, version store), `fc-mcp` `version_*`
tools, `fc-app/src/clipboard/` paste of text that is SVG markup (small, additive), `fc-core/src/svg.rs`.
Done: open version N, look around, restore or go back without changing the board; pasted `<svg>` text becomes a
sanitised SVG node; tests in core, MCP and app.

### Track 16 · Shortcut fixes and Design keyboard gaps
Rows and bugs: the Ctrl+Y clash (on the Design canvas Ctrl+Y opens Outlines before Redo, `shortcuts.rs:167-168`;
redo must win, give Outlines Figma's key), A4.13 (an end-to-end keyboard path: the remaining gaps the recount names),
and the partial rows of the shortcut table J that only lack a key binding to an existing action (pick from the
recount's J notes: same-key gaps first). Every new binding goes in the shortcut catalog so it is rebindable.
Files: `fc-app/src/shortcuts.rs` + `shortcuts/`, `fc-app/src/design/overlay.rs`, `design/mod.rs` bindings,
`tool.rs`. Keep each change to a binding line plus its action wiring.
Done: Ctrl+Y redoes on the Design canvas (test); J same-key count goes up by what you bind (report the new count of
178); no two Design bindings share a key in the same scope (catalog conflict test); tests.

---

## Integration brief (one agent, after the 16 report)

You merge 16 finished Design branches into one branch `design/partials-finish` in a fresh worktree of `main`,
for Frankencanvas (read `AGENTS.md`, `.kiro/steering/*`, and the skills `mcp-parity` and `code-style` first).
Merge them one at a time in this order, so the model changes land before the UI that uses them: 5, 3, 6, 8, 1, 2,
4, 7, 9, 10, 11, 12, 13, 14, 15, 16. After each merge, resolve every conflict so both sides' behaviour survives
(never drop a feature to make it compile), commit the merge, and run
`/home/longrun/.t3/projects/kiroween1/scripts/remote-cargo.sh check -p fc-core -p fc-mcp --tests` and
`... check -p fc-app --tests` before the next. Then apply every "Requests for the lead" that is a CSS line in
`export/code.rs` (per-corner radius, per-side border, conic gradient, spans, links, inline SVG), each with a test.
Check that no two Design bindings share a key in one scope. End with `... clippy --workspace --all-targets` (no
warnings) and `... test --workspace --no-fail-fast` (all pass). Commit on the branch, no merge into `main`, no push,
never credit an AI. Report: branch and SHA, conflicts per merge and how you resolved them, the CSS requests you
applied, verification results, anything you could not reconcile.
