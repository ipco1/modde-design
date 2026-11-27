# ui-sweep: every other screen and modal, in both themes

Branch `ui/sweep` (from `11dc3ae`). Commits `a8d2841` … `209ab63` (11), plus this report. No new user action, so no
new Command or MCP tool: every control emits the Commands it emitted before. Open tabs, scopes, filters, the
retry targets and window positions are UI-only view state.

## What changed, per window

- **E-03 upload error** (`import.rs`): a file that can't be copied (unreadable, too large) raises
  `Toast::error("Could not upload photo.png").with_action("Retry", "import-retry")` ("Could not upload 3 files" for
  several); `poll` answers `toast::take_clicked(ctx, "import-retry")` by copying the failed files again to the same
  board, point or wall (`Target`, `RetryImport`, `retry_failed`). A crashed copy thread raises an error toast
  without Retry. The status line keeps each file's reason. Test:
  `a_file_that_fails_to_copy_raises_a_retry_toast_and_retry_lands_it_at_the_drop_point`.
- **E-03 failed link** (`web.rs`): a link or map preview that fails raises an error toast "No preview for
  example.com" with Retry (`web-retry`, fetches the preview again). A failed picked preview image gets no Retry
  (picking again is the retry); a failed image download says it was added as a link. Test:
  `a_failed_link_preview_keeps_its_card_for_retry_but_a_failed_picked_image_does_not`.
- **Drop overlay** (`import.rs`): named constants, `bg_elevated` pill with `shadow_md`, a long wall title is cut
  with "…" so the pill stays in the canvas.
- **Add link / Add map** (`web.rs`): kit modal (title bar, URL `Input`, hint line, Cancel + primary Add). The context
  menu's Open link / Refresh preview are kit menu rows.
- **My tasks** (`my_tasks.rs`): title row with the 32 px back button, count badge and a `segmented` List/Month/Week;
  filter row is `segmented` (Assigned to me | Everyone, By date | By project) + `switch` Show done; chips on
  `bg_hover` with `radius/sm`; overdue chips use `canvas::overdue_fill()/overdue_text()` (follow dark mode); due-date
  menu is kit menu rows with a "Due date" header; empty states are `widgets::empty_state`; the left panel's
  "My tasks" row matches the tree's place rows (tooltip with shortcut).
- **Calendar** (`calendar.rs`): kit icon buttons (Previous/Next month or week), Secondary "Today", day numbers
  primary in the month (secondary outside it; both were the same grey), today's number in `text_on_accent`,
  overdue pills theme-aware, kit tooltips.
- **Reminder notices** (`reminders.rs`): `popover_frame`, kind icon (clock / user), title cut after 2 lines,
  Primary Open + Secondary Dismiss (small); "N more" row with Ghost "Dismiss all". They now stack from the
  **canvas's top-right** (they covered the zoom pill and minimap at the bottom-right).
- **Trash** (`trash.rs`): kit modal over a scrim (was a free window over the top bar): `tabs` (All, Deleted by me,
  Deleted by others), `segmented` This project | Every project, retention `select` (a custom MCP value shows too),
  two-line rows with name and detail cut with "…" (they overlapped the Restore/Delete buttons), icon buttons
  Restore / Delete forever, empty state, footer Empty trash → "Delete N things for good?" Danger + Cancel.
- **History** (`versions/`): kit window (no modal: the board stays usable while you undo an agent's turn) opened
  under the top bar at the canvas's top-right and kept there (`constrain_to`), Esc closes; `tabs`; Changes rows are
  two-line rows with a Secondary "Undo" or "Undone"; Versions: `Input` + primary "Save version", skeleton rows while
  the folder is read (E-02), empty state, selectable two-line rows with a delete icon, details box with "Restore the
  project" and per-item Restore rows cut with "…".
- **Templates** (`templates/`): library is a kit window over the canvas (sidebar of tree-like shelf rows,
  `Input::search`, tiles with skeleton/`radius/lg` and names cut to one line, details with kit checkbox and primary
  "Use template", Rename/Delete as Secondary/Danger); Save as template is a kit modal (`Input`, `select`, kit
  checkboxes, footer); step view is a kit window with an accent progress rail and Previous/Next/Done/Show on the
  board; the preview bar and the suggestions bar are popovers with kit buttons; thumbnails use the card surface
  (`bg_panel`) instead of white, so they follow dark mode.
- **Page editor** (`page_editor.rs`): `radius/xl` + `shadow_lg` frame (no literal shadow), 24 px kit icon buttons,
  Export and Page options menus in `menu_frame` with menu rows ("PDF and Word" disabled with "Soon"), side tabs are
  `tabs`, cover skeleton while it decodes, analysis text in the type scale.
- **Image viewer** (`image_viewer/`): backdrop and crop overlay from the dark palette (content lightbox, same in both
  themes, no literals), bars are popovers with 24 px icon buttons, the name is cut to the room the actions leave,
  Fit is a Ghost "100 %", stack Take out / Put on top Secondary, stack arrows are elevated discs, crop ratios are a
  `segmented`, Reset/Cancel/Apply kit buttons. Project gallery: kit window over the canvas, empty state, skeletons.
  Fixed the old `needless_range_loop` clippy warning in the stack grid.
- **Eyedropper / palette** (`swatch_font/`): kit icon button, loupe on `bg_elevated` with `shadow_md`, white pixel
  ring from the light palette; "Extract palette" is a menu row.
- **Board menus and icon picker** (`boards/mod.rs`, `boards/picker.rs`): menu rows with icons; the picker is a kit
  modal with `Input::search`, Automatic (checked when on) and Upload image… buttons, section headings.
- **Labels** (`organise/`): picker is a kit submenu (`canvas::menu::submenu`) with `Input::search`, names cut with
  "…", "Create “name”" and "Manage labels…" rows; the manager is a kit window over the canvas (label rows with
  `Input` names sized to the row, icon buttons, Add button, packs and #tags as kit buttons, filter list as rows);
  React submenu with 32 px quick reactions, search `Input`, Danger "Remove my reaction".
- **Find bar** (`search/find.rs`): popover at the canvas's top-right (was anchored to the window, under the right
  panel), `Input::search`, kit icon buttons. **Describe for search** (`search/describe.rs`): kit modal.
- **Story preview** (`story.rs`): kit window; no emoji arrows (▶ ➡ ⬅ ⟲) any more, choices are Secondary buttons
  with Phosphor arrows, Back/Restart Ghost; `#[allow]` → `#[expect(..., reason)]`.
- **Rich text popups** (`richtext/popup.rs`, `emoji.rs`): `@ / :` list rows look like the kit's menu rows (label and
  detail cut with "…") in the kit menu frame; emoji picker category tabs as small kit tabs. Both keep to `theme`
  only, because `examples/richtext.rs` builds the module without `widgets` (so the menu frame is copied there).
- **Task fields** (`task_fields.rs`): `Input` for Assign someone new, kit radios for the reminder, kanban states as
  Secondary buttons with a check, "Share with …" names cut at 24 characters (test).
- Not changed: `richtext/editor.rs`, `search/mark.rs`, `clipboard/**`, `demo.rs` have no chrome to restyle
  (demo colours are content).

## Verified

- `cargo build --workspace`; `cargo clippy --workspace --all-targets`: no warnings in my files. Three warnings are
  left, all from the lead's request to stop using `OVERDUE_BG/OVERDUE_TEXT` (see request 1).
- `cargo test --workspace --no-fail-fast`: all green except the known
  `migrate::tests::the_version_1_sample_project_loads_with_every_item_and_link`. New tests above (import retry,
  web retry, `cut_chars`).
- Ran `frankencanvas /tmp/fc-sweep` (seeded with fc-mcp offline: every card kind, a deleted board and note, labels,
  a version, a template, a project colour, tasks across this week, two linked scenes) in light and
  `FRANKENCANVAS_THEME=dark`, each window opened through a temporary, uncommitted hook (`FC_SWEEP_OPEN`, removed;
  `git status` clean). Screenshots of the app window only (pid matched in `hyprctl clients -j`, workspace checked,
  `grim -g`, only my pid killed): `/tmp/sweep-agent/shots/` — My tasks (list, everyone, month, week), reminder
  notice, trash, history, templates library, save as template, Add link, page editor, image viewer, crop, stack
  grid, project gallery, icon picker, label manager, find bar, story preview, upload and link error toasts, each in
  light and dark.
- Found and fixed while looking: trash rows overlapping their buttons; windows opening over the top bar; the find
  bar under the right panel; reminders over the minimap; the story window's footer gap (see request 4); the
  calendar's in-month day numbers in the same grey as other months; My tasks' state chip invisible in dark.

## Not verified

- Context menus (board, labels, React, Describe, Open page, Open link, Extract palette, My tasks' due-date menu):
  built, not opened in the running app (no input automation).
- The drop overlay (needs files hovering the window), the eyedropper loupe, the guide step view (no guide in the
  seed), the template detail panel with a chosen template, the Versions tab with a selected version, the
  `@ / :` popups and the emoji picker in a note.
- Clicking Retry on the toasts in the app (the retry paths are unit-tested).
- E-05 compact layout of these windows below 1024 px (the test window was 949 px wide; windows fitted).

## Ponytails

- `story.rs` `window_footer`: one-row footer for kit windows; move to `widgets.rs` or make `modal_footer`
  allocate one row (request 4). Also used by `templates/step_view.rs`.
- `richtext/popup.rs` `menu_frame`, `choice_row`: copies of the kit menu look, because the rich-text module builds
  alone in the example; `emoji.rs` keeps egui's `on_hover_text` for the same reason.
- `image_viewer/mod.rs`: backdrop opacity 0.94 and the crop overlay from the dark palette are my call (no pen
  frame for the viewer).
- `web.rs`: the Add link modal layout is mine (no pen frame); `search/describe.rs` likewise.
- `trash.rs`: retention steps (unchanged); `task_fields.rs`: 24-character cut for kanban names.
- `page_editor.rs`: "PDF and Word" disabled with "Soon" (export system later).
- `reminders.rs`: notices at the canvas's top-right is my placement (the pen has no notice).

## Requests for the lead

1. **Overdue constants** (lead request done): `my_tasks.rs` and `calendar.rs` now use
   `crate::canvas::{overdue_fill, overdue_text}`. Delete `OVERDUE_BG`, `OVERDUE_TEXT` in
   `canvas/cards/todo/chips.rs` (lines 30–31) and their re-exports in `canvas/cards/todo.rs` line 40 and
   `canvas/cards/mod.rs` line 40; that clears the three warnings left.
2. **Files outside my list I touched** (small): `canvas/mod.rs` line 68 `pub use paint::{cover_uv, overdue_fill,
   overdue_text};` (needed for request 1; `paint` is private); `dashboard/mod.rs` deleted `chip` and
   `primary_button` and their constants (only My tasks, calendar, reminders and templates used them);
   `projects.rs` deleted `icon_button` (only the find bar used it); `icons.rs` `// sweep` lines `User`,
   `ArrowBendUpRight` at the end of both tables.
3. **`toast.rs`**: `with_action` and `take_clicked` are used now; check whether its
   `#![expect(dead_code, ...)]` is still fulfilled after the merge (it was in my build) and drop it when not.
4. **`widgets::modal_footer`** (kit): inside an auto-sized `egui::Window` its right-to-left layout takes the
   height the window offers, leaving a gap above the buttons. Allocate one row:
   `ui.allocate_ui_with_layout(vec2(ui.available_width(), BUTTON_HEIGHT_MD), Layout::right_to_left(Center), add)`;
   then `story::window_footer` can go.
5. **Toasts** are drawn over the minimap card at the bottom-right when the canvas is narrow (seen at 949 px);
   `toast::show` could centre in the space left of the zoom/minimap column.
