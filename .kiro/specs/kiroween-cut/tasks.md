# Tasks: the Kiroween cut

> Reference backlog since 2026-11-27. What to build next and when something counts as done come from the scenarios
> in `docs/ROADMAP.md`; a task is ticked only when a passing scenario uses it.

Ticked tasks were built before this spec was written (2026-11-23); see `docs/HISTORY.md` for when and where.
"Built" notes (2026-12-04) mark code that exists with its tests while its scenario waits. The flow between modes,
feedback and teamwork continue in `.kiro/specs/one-place/tasks.md`.

- [x] 1. Mood board v3
  - [x] 1.1 Import images, GIFs and videos by drop, paste and picker; dedupe by hash
    - _Requirements: 1.1_
  - [x] 1.2 Off-thread media cache, video playback budget
    - _Requirements: 1.2_
  - [x] 1.3 Link card with preview through `fc-net`
    - _Requirements: 1.3_
  - [x] 1.4 Extract palette from an image
    - _Requirements: 1.4_
  - [x] 1.5 Masonry layout
    - _Requirements: 1.5_
  - [x] 1.6 Labels, file, to-do, captions, heading, lock, copy/paste, assignment (inviting a real member is DR10)
    - _Requirements: 1.6_
  - [x] 1.7 Board card summary and thumbnail
    - _Requirements: 1.7_
  - [x] 1.8 Load check at the target size; record frame times in `docs/HISTORY.md`
    - _Requirements: 1.2_

- [x] 2. Operation log
  - [x] 2.1 Author and transaction on every Command (`journal.rs`)
    - _Requirements: 2.1_
  - [x] 2.2 Undo per author, agent turn as one step
    - _Requirements: 2.2, 2.3_
  - [x] 2.3 Trash instead of permanent delete
    - _Requirements: 2.4_

- [ ] 3. MCP for the demo
  - [x] 3.1 One tool per Command, live mode
    - _Requirements: 3.1, 3.2_
  - [ ] 3.2 `image_view` tool returning a thumbnail for vision agents (DR16.4.5)
    - Built (`fc-mcp/src/tools/vision/`); waits for MA1
    - _Requirements: 3.3_
  - [ ] 3.3 Images from a URL with attribution (DR16.5.10)
    - _Requirements: 3.4_
  - [ ] 3.4 Batch create a wall with N cards, partial success (DR16.5.2)
    - Built (`fc-mcp/tests/batch_create.rs`); waits for MA1
    - _Requirements: 3.5_
  - [ ] 3.5 Per-call limits and the remaining safety rules (DR16.6)
    - _Requirements: 3.6_
  - [ ] 3.6 Run "build me a mood board about <theme>" from Kiro end to end; fix what the host trips on
    - _Requirements: 3.1–3.5_

- [ ] 4. Collaboration, self-hosted
  - [ ] 4.1 `fc-server` crate: WebSocket, one Command order, broadcast
    - Built (`fc-sync`, `fc-server`, merged 2026-12-04); waits for CO1 (one-place spec)
    - _Requirements: 4.2_
  - [ ] 4.2 Share link with token over `cloudflared`
    - Built: Host on this computer, invite links, `cloudflared` bundled in the release; waits for CO1
    - _Requirements: 4.1_
  - [ ] 4.3 Assets by hash, no local paths from guests
    - Built (`collab/assets.rs`); waits for CO1
    - _Requirements: 4.3_
  - [ ] 4.4 Presence for people and agents, undo per person
    - Built (`collab/presence.rs`); waits for CO1
    - _Requirements: 4.4_

- [ ] 5. Property-based tests
  - [ ] 5.1 `proptest`: apply then undo restores the workspace
    - _Requirements: 2.2_
  - [ ] 5.2 `proptest`: same Command order gives the same workspace
    - _Requirements: 4.2_
  - [ ] 5.3 `proptest`: masonry never overlaps cards
    - _Requirements: 1.5_
  - [ ] 5.4 `proptest`: exported SVG passes `svg::sanitize` and keeps its size on import
    - _Requirements: 5.8_

- [x] 6. Export to SVG (part K1 of `docs/design-funciones.md`)
  - [x] 6.1 `fc-core/src/export/svg.rs`: rectangles, ellipses and bezier paths with fill, stroke and opacity;
    `viewBox` fitted to the selection
    - _Requirements: 5.1, 5.2_
  - [x] 6.2 Text as `<text>` with font, size, weight and colour
    - _Requirements: 5.3_
  - [x] 6.3 Images and imported SVGs embedded as `data:` URIs
    - _Requirements: 5.4_
  - [x] 6.4 Skip unsupported cards and return them as warnings
    - _Requirements: 5.6_
  - [x] 6.5 App: "Export as SVG…" (save dialog) and "Copy as → SVG" in the selection menu, with the warning list
    - _Requirements: 5.1, 5.5, 5.6_
  - [x] 6.6 `fc-mcp` `export_svg` tool (read-only) and its MCP test
    - _Requirements: 5.7_
  - [x] 6.7 Core tests: one per item kind, plus a round trip through `svg::sanitize` and `svg::size`
    - _Requirements: 5.8_

- [x] 7. Design mode, basic
  - [x] 7.1 `BoardKind::Design` and the design space card with its thumbnail and "Open in Design"; the toolbar's
    design space button
    - _Requirements: 6.1_
  - [x] 7.2 Design mode: mode switcher, "Back to Draft", the Design toolbar (Frame and Line tools)
    - _Requirements: 6.2_
  - [x] 7.3 `ItemKind::Frame` (`kinds/frame.rs`): presets, title, fill, clip, containment by geometry, content follows
    its frame; `frame_update`
    - _Requirements: 6.3_
  - [x] 7.4 Layers panel; `layer_hide` and `layer_move` (`layers.rs`)
    - _Requirements: 6.4_
  - [x] 7.5 Design properties panel; font family and weight on `item_style`
    - _Requirements: 6.5_
  - [x] 7.6 MCP tools and tests for every new Command; mcp-parity inventory
    - _Requirements: 6.6_

- [x] 8. Design shapes and paint (`design-shapes` run; the lead may renumber when merging with the layout run)
  - [x] 8.1 Bugs: text colour on light frames in the dark theme, hidden frames' content picked, frame titles,
    concave fills (rotated frame clipping documented)
  - [x] 8.2 Groups and mask groups (`kinds/group.rs`): Ctrl+G, Ctrl+Shift+G, Ctrl+Alt+M, picking, entering, layers
  - [x] 8.3 Paint (`paint.rs`): fills, gradients, image fills, stroke position, dashes, caps, joins, effects, blend
  - [x] 8.4 Polygons and stars, vector edit mode, booleans, flatten, outline stroke (`kinds/polygon.rs`, `vector/`)
  - [x] 8.5 MCP tools and tests (`tools/vector.rs`, `tests/vector_tools.rs`), SVG export, mcp-parity inventory
