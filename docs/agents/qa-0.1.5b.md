# QA Modde v0.1.5, second list: the open bugs, 2 tracks (2026-12-04)

Owner: "Este es el nuevo QA file. Revisa lo que ya está hecho ("fixed") y solo procede con arreglar lo que falta."
The QA document and its screenshots: `/tmp/qa-modde/QAModde.html`, `/tmp/qa-modde/images/` (the new list replaced
the old copy at the same path).

## Already done, not redone

| QA item | Where |
|:--|:--|
| Draft "Open in Design", no new folders, panel cut off, unified Position/Scale/Anchor | `main` 39f73efb |
| Timeline scrubbing, one Scale row, Anchor never separates | `main` 4a6b062b (QA track A) |
| Opacity / trim below 0 spams toasts | `main` a4553bcc |
| Auto layout children animate, path properties expand | `main` 38639b93 (track B) |
| Stroke in Motion's timeline and sidebar, eye and minus, several stacked strokes | `main` 0ebabb83 (track C); the sidebar's Stroke section shows when the layer has a stroke |
| Link/unlink on Position and Scale, browser lists pages | `main` 43b538aa (track D) |
| Breadcrumb Project / File / Page / Frame | `main` b009cb3a (track E) |
| Motion Pen makes the path | `main` 36e802d2, 2ca12ec2 (track F) |
| Error 1 (workspace.json "invalid type: string "2"") | `main` 51132251 |
| Colour picker: switch fill type inside the picker | branch `t3/design-popovers-colour-effects` a17732ce (design-kit-match track 4), not merged yet |

Skipped: "Comportamiento de los comentarios · Debe" has no description; asked to the owner.

## Open bugs

Rules: one worktree per track (made by the harness), cargo only through
`/home/longrun/.t3/projects/kiroween1/scripts/remote-cargo.sh`, commit on the track's branch at the end (no push, no
merge into `main`). The lead merges and runs the final `clippy --workspace --all-targets` and `test --workspace`.
Other unmerged branches touch nearby files (`t3/canvas-marks`: `design/handles.rs`, `canvas/handles.rs`,
`design/overlay.rs`; `t3/design-left-panel`: `design/layers.rs`; `t3/floating-bars-vector-points`:
`design/vector_edit.rs`, `canvas/draw_mode.rs`; `t3/design-right-panel-match`: `inspector/design*` (in progress);
`t3/design-components-rebuild`: components core). Keep changes in those files small and additive.

| Track | Bugs | Likely files |
|:--|:--|:--|
| G Design canvas and panel | G1 Selection colors section (image23, image46). G2 resize a Hug auto layout by its corners and edges (image44, image16). G3 right-click a layer row opens the layer menu (image8, image45). G4 rotate cursor near corners; rotating an auto layout frame turns its children with it (image4, image27, image41) | new `inspector/design/selection_colors.rs`, core `paint.rs` or a new command, `design/handles.rs`, `design/layers.rs`, the Design canvas menu, `auto_layout/`, MCP `tools/design.rs` |
| H Motion and Design text | H1 a layer's bar draws left of 0 s (image28). H2 key icons as After Effects' (image13, image43). H3 trim paths keeps the fill (image26, image31). H4 right-click a layer in the viewer opens the layer menu, with Comment here in it (image6). H5 the new text's placeholder is stacked one letter per line, and the floating text bar shows while creating (image10, image12). H6 corner resize of a text changes its box by default; K (scale tool) scales the text (image17, image9) | `motion/timeline/rows.rs`, `motion/viewer.rs`, `motion/comments.rs`, core `motion/looks.rs` and the Motion paint path, `design/text_tool.rs`, `canvas/format_bar.rs`, `design/handles.rs`, `design/scale.rs` |
