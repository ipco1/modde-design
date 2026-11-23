## 2026-11-22 · R4 templates and guides (DR9, DR2.7, DR1.1.1), agent R4 `templates`

- **fc-core `templates/`** (new): `mod.rs` (the data: `TemplateLibrary` on `Workspace::templates` with the user's
  templates and the suggestion setting, `Template`, `TemplateContent` with boards, colours, fonts, labels and sample
  marks, `TemplateRef` = `{"system": ...}` or `{"user": id}`, `TemplateCategory`; the content is an `Arc` shared
  between undo snapshots), `capture.rs` (save a board, with or without its sub-boards; comment cards, reactions and
  stamps stay out; budget 5 000 cards and 200 boards), `place.rs` (apply like a paste: fresh board, item, link,
  colour, font, label, synced-group and guide ids; equal colours, fonts and labels are reused; references rewritten
  with `project_copy::rewrite_references`; sample cards, the cards of sample walls and the boards of sample board
  cards left out when asked; an empty board takes the template's layout and settings; `root_preview` for the
  preview and thumbnails), `command.rs` (`TemplateCommand`: save, apply, update, delete, suggestions_set),
  `query.rs` (`template_list` with search, category and origin, `template_read`, `guide_read`, and
  `TemplateQuery` for the live socket), `system.rs` + `system/` (8 invented templates built in code: mood board,
  creative brief, storyboard, project plan, character profile, weekly plan, "The Manor" (the v3 mood board, with a
  sub-board) and the three-act guide).
- **fc-core `kinds/guide.rs`** (new): `ItemKind::GuideStep` (front: title, subtitle, rich-text content, image; back:
  why, how, questions, weak and strong examples, exercise; done; flipped; guide id, name and number) and
  `Command::Guide` (`create`, `step_add`, `step_update`, `flip_all`), with progress and step order helpers.
- **fc-mcp**: `tools/template.rs`, `tools/guide.rs` (12 tools, below), `tests/template_tools.rs`, `ALL_TOOLS`,
  README rows.
- **fc-app `templates/`** (new): the library window (`library.rs`: categories, My templates, search, tiles with
  thumbnails, details with "Keep sample content" and "Use template", rename and delete), the live preview and its
  bar (`preview.rs`, painted by the new `canvas/template_preview.rs` through the real cards, faded, with its own
  one-project workspace for the template's colours), the suggestions on an empty board (`suggest.rs`), "Save as
  template" (`save.rs`), the step view (`step_view.rs`), `thumbnail.rs`, headless tests (`tests.rs`).
- **fc-app `canvas/cards/guide.rs`** (new): the step card (front, back cut to the card with "…", done check and
  flip button through `Card::interact`, progress on the hovered or selected card, title and subtitle edited in
  place, content as rich text, inspector with every field, image from the board, "Add a step", "Show every
  back/front", "Step view"; "New guide" in the add menu).
- **Shared files, additive**: `fc-core` `command.rs` (`Command::Template`, `Command::Guide`, `Outcome::templates`,
  arms, `default_size`), `ids.rs` (`TemplateId`, `GuideId`), `model.rs` (`ItemKind::GuideStep`, label, style),
  `kinds/mod.rs`, `workspace.rs` (`templates` field), `lib.rs`, `remote.rs` (`Request::Templates`),
  `items/mod.rs`, `items/sync.rs`, `items/clip.rs`, `board_info.rs`, `place.rs` (exhaustive arms),
  `project_copy.rs` (`IdMap` and `rewrite_references` made `pub(crate)`); `fc-mcp/src/tools/mod.rs`; `fc-app`
  `app.rs` (`templates_ui`, `templates::show`), `main.rs`, `remote.rs` (the `Templates` request),
  `canvas/mod.rs` (module + one paint call), `canvas/overlays.rs` (the empty hint steps aside for a preview),
  `canvas/cards/mod.rs`, `canvas/create.rs`, `canvas/view_menu.rs` ("Templates…"), `boards/settings.rs` ("Save as
  template…" enabled), `dashboard/dialog.rs` + `dashboard/mod.rs` ("Start from" template picker, applied in
  `create_project`).
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings in my files; the one
  left is `Drag`'s size in `canvas/drag.rs`), `cargo test --workspace` (all green). App run on `/tmp/fc-r4` (debug
  build) seeded over fc-mcp, on a headless Hyprland output, screenshots of the app window only: the applied sample
  board, the guide board (front, back, done check, progress), the suggestions bar on an empty board, the library
  window with the mood board previewed on the empty board, the step view. The windows were opened by a temporary
  start-up hook (not committed), since no input could be injected. Not verified by hand: clicking through the
  library, the bar, the card's buttons and the save dialog (their flows are covered by headless tests), a
  release-build measurement.
