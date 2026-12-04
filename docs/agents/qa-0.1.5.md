# QA Modde v0.1.5: the open bugs, 5 tracks (2026-12-04)

Owner: "hay bugs de esa lista arreglados así que omite esos y procede los que no están arreglados. Usa kiro sonnet
5.5 high y compilador remoto." The QA document and its screenshots: `/tmp/qa-modde/QAModde.html`,
`/tmp/qa-modde/images/`.

Already fixed on `main` (39f73efb, not redone): Draft's "Open in Design", no new folders, Motion's properties panel
cut off at the bottom, Position/Anchor unified rows with "Separate dimensions". "Design mode · Problema 1" has no
description: skipped, asked to the owner.

Rules: one worktree per track, cargo only through `scripts/remote-cargo.sh`, commit on the track's branch at the end
(no push, no merge into `main`), the lead merges and runs the final `clippy --workspace --all-targets` and
`test --workspace`.

| Track | Bugs | Main files |
|:--|:--|:--|
| A Motion timeline values | one unified Scale row (no proportional row), Anchor never separates, scrubbing values in the timeline does nothing, opacity below 0 spams error toasts | `motion/timeline/{dimensions,rows}.rs`, core `motion/composition.rs` |
| B Motion layer tree | auto layout children get their own animatable properties, a path layer's properties expand | `motion/timeline/{rows,groups}.rs`, core `motion/read.rs` |
| C Fills and strokes (Design + Motion) | eye and minus per fill and stroke, several stacked strokes each with its own weight, stroke properties in Motion's timeline | core `paint.rs`, `export/svg`, canvas paint, `inspector/design_paint.rs`, MCP paint tools |
| D Motion panel and browser | Position and Scale link/unlink button (Figma's W/H), the page/frame browser lists pages, not the design file | `motion/properties/transform_rows.rs`, `motion/browser.rs` |
| E Breadcrumb | Project / File / Page / Selected frame in Design and Motion | `breadcrumb.rs` |
| F Motion pen | the Pen shows the path while drawing but creates no stroke or element (owner's item 11, screenshot in the thread) | `motion/create_tools.rs`, `motion/viewer.rs` |
