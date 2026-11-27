# Code review: interface-kit pass (`e6a0292..e0f0217`, branch `ui/integrate`, also on `main`)

Reviewer scope: code style, MCP parity, performance, behaviour kept, correctness. Commit `3eb0cc4` (autosave,
skill and docs edits) is excluded except where the merge touched it. Line numbers are at `e0f0217` unless marked
"old" (`e6a0292`).

**Verdict: no blockers, changes requested.** The pass builds, clippy is clean and every test passes except the
known `migrate` failure. MCP parity holds: the two new actions have a Command or view command, a tool and tests, and
no UI code writes the model directly. The pass does need fixes before more work lands on top:

- One per-frame cost regression, measured at 74× when every item is selected.
- Media decode thrash in the tray.
- Two dead ends in the UI: an invisible modal that keeps blocking keys, and inline rename on rows that aren't drawn.
- Import progress is lost at the default window size.
- Module-wide `dead_code` expects hide about 55 unused items.

---

## Major

### M1. The multi-selection panel does full-board work every frame (measured 18 µs → 1.34 ms)
- **Where:** `inspector/selection.rs:29-88`, which calls `arrange_menu::Targets::of` (`canvas/arrange_menu.rs:89-112`),
  `kinds_text` (`selection.rs:91-107`) and `image_menu::can_stack` (`canvas/image_menu.rs:83-99`).
- **What:** While two or more items are selected, every frame:
  - builds a `HashMap` of all `doc.items`;
  - builds three `HashSet`s and several `Vec`s of items;
  - scans every link;
  - builds about 18 `ArrangeCommand`s up front (`selection.rs:40,45,56,64,73,135`), each cloning the selected-id
    `Vec`, although nothing was clicked.

  At `e6a0292` the same work ran only while the context menu was open.
- **Why it matters:** Select all on a heavy board is the owner's own bug scenario (AGENTS.md, 2026-11-22). With
  videos playing or GIFs animating, egui repaints every frame, so this cost is paid continuously. Measured in a dev
  build on the bench board with all 1 380 items selected: `inspector::show` went from **18 µs to 1.34 ms**. With
  nothing selected it went from 25 µs to 73 µs (see "Measured").
- **Fix:**
  - Build a command only in the click branch: pass the choice value to `choice_button` and call
    `targets.align(..)` when it is clicked.
  - Compute `Targets`, the kinds subtitle and `can_stack` in one pass.
  - Cache them on `(doc_revision, selection)`, since the selection only changes on input.

### M2. The Share modal can stay open while it is invisible, and it keeps blocking canvas keys
- **Where:** `topbar.rs:161` (the modal is drawn only inside `topbar::show`), `app.rs:381` (the shell skips
  `topbar::show` while the interface is hidden), `shortcuts.rs:135` (`covers_canvas()`), `topbar.rs:33` (Ctrl+\ is
  `Scope::App`, so it fires while the modal is open).
- **What:** With Share open, Ctrl+\ hides the interface, and with it the modal. `share.is_open` stays true, so
  Delete, the arrows, Esc and the tool keys stay blocked with nothing on screen.
- **Why it matters:** The canvas looks frozen. The only way out is pressing Ctrl+\ again, which the user has no
  reason to try.
- **Fix:** Close the modal in `set_hidden(.., true)`, or draw `share::show` from the shell whether or not the
  interface is hidden.

### M3. Inline rename does nothing on a tree row that is scrolled out of view
- **Where:** `projects.rs:254-265` (`start_rename`), `projects.rs:475-484` (`ScrollArea::show_rows` now draws only
  the visible rows), `projects/row.rs:125-150` (the field requests focus only when drawn).
- **What:** "+", "New board inside", F2 and `add_child` all set `renaming` for the target row. If that row is
  outside the scroll viewport, the `TextEdit` is never created and never gets focus. Typed keys then go to canvas
  shortcuts, and nothing commits. At `e6a0292` every row was drawn (old `projects.rs:349-353`).
- **Why it matters:** On a project with many boards, creating a sub-board near the bottom looks broken. The new
  board keeps its default name, and the letters typed become tool switches.
- **Fix:** In `start_rename`, scroll so that `index * ROW_HEIGHT` is in view (`ScrollArea::vertical_scroll_offset`
  on the next frame), or always draw the renaming row.

### M4. Tray GIF thumbnails make the media cache recreate the entry for that asset every frame
- **Where:** `organise/tray.rs:391-393` and the drag ghost at `tray.rs:446`, with `media/mod.rs:550-553`.
- **What:** The tray asks for a GIF asset as `MediaKind::Image`, so its thumbnail never animates. The same asset
  (assets are content-addressed) can also be on the canvas as a GIF card, or in a board-card preview, which asks for
  it as `Gif` (`canvas/cards/board.rs:187-197`). `MediaCache::touch` removes and recreates the entry whenever the kind
  differs. With both on screen, the entry flips Image↔Gif every frame: decode jobs are resent every frame, neither
  view ever gets a frame, and a worker stays busy while the board is idle.
- **Why it matters:** This is unbounded media work on the UI and worker threads, which the code-style rules §6.3 and
  §6.5 forbid. The thumbnails are new in this pass.
- **Fix:** Ask for the item's real kind (as `boards/icon.rs:84` does). To get a still, don't repaint for it, or add
  a "first frame only" flag to `frame_sized`. The same flag fixes M5.

### M5. GIFs in search tiles and Home covers animate and repaint an idle screen
- **Where:** `search/results.rs:156-157` and `:305-307` (new), `dashboard/card.rs:275-276` (the cover path is older
  than this pass), and the GIF branch at `media/mod.rs:344-352`, which ignores `playing`.
- **What:** `frame_sized(.., MediaKind::Gif, playing = false, ..)` still steps through the frames and calls
  `request_repaint_after` on every frame delay.
- **Why it matters:**
  - One GIF result keeps the open search box repainting.
  - One GIF cover makes an idle Home repaint at the GIF's frame rate. Each repaint redraws every visible thumbnail,
    up to 200 blocks each.
  - Both contradict the module doc at `dashboard/card.rs:5-7` and the claim in `ui-home.md`.
- **Fix:** Use the still-frame mode from M4 for covers, search tiles and the cover picker (`dashboard/dialog.rs:324`).

### M6. The hint line, and with it the only import progress, is hidden at the default window size
- **Where:** `toolbar.rs:52` (`HINT_MIN_WIDTH` = 200, was 120) and `toolbar.rs:597-601`; old `toolbar.rs:204-206`.
- **What:** The bar grew from about 411 to 571 px. At the default 1440 px window with both 240 px panels open, the
  room left of the toolbar is about 125 px, so the line is not drawn. It is also skipped in draw mode
  (`toolbar.rs:155-158`). `import::progress` is read only there (`toolbar.rs:605`).
- **Why it matters:** Dropping 30 videos gives no feedback until the cards appear. The tool hints ("Shift draws a
  straight line") are gone at that size too.
- **Fix:** Show import progress in a timed toast or a pill above the toolbar, or fall back to a progress-only line
  when the room is under 200 px.

### M7. Module-wide `#![expect(dead_code)]` hides about 55 unused items behind stale reasons
- **Where:** `theme.rs:15`, `widgets.rs:18`, `toast.rs:13`, `banner.rs:8`, plus the older `#![allow(dead_code)]` at
  `icons.rs:8`.
- **What:** An expect on a whole module stays fulfilled while any one item in it is dead, so it never warns. I
  removed the five attributes in a scratch copy and built: 57 dead-code warnings. Among them:
  - the whole `NumberInput`;
  - `slider`, `radio_value`, `status_badge`, `icon_menu_button`, `color_chip` and `popover_heading`;
  - `Input::prefix/unit/mixed`, and `CheckState::Mixed`;
  - `theme::is_compact` and `theme::prefers_reduced_motion` (see m14);
  - `card_shadow`, `accent_hover` and `accent_pressed`;
  - `Toast::info/success`, and the whole `banner.rs`;
  - `icons::tree`, and the new `Icon::Swap`;
  - `widgets::button_colors`, which is test-only (m22).

  The reasons ("the interface pass is switching the UI modules to these components") describe a pass that is now
  merged.
- **Why it matters:** It breaks code-style §2.6 ("no unused functions kept for later") and §5.4. New dead code in
  these four files will never be reported.
- **Fix:**
  - Remove the module attributes.
  - Delete what nobody uses, or wire it: `is_compact` (m14), `drag_value`/`NumberInput` (the ui-kit-polish
    request 2).
  - Put item-level `#[expect]` on the few things kept on purpose, such as the banner until there is an offline
    signal.

---

## Minor

### Parity and view state
- **m1. The theme toggle is missing from the parity inventory.** `.kiro/skills/mcp-parity/SKILL.md` ("View and app")
  has no row for it. `view_set.theme` and `app_status.theme` exist and are tested (`fc-mcp/tests/view.rs`,
  `fc-app/src/remote.rs:527`). Add the row.
- **m2. Hide interface (Ctrl+\, D-13) has no `view_set` field.** `topbar.rs:207` documents `set_interface_hidden` as
  "for a live `view_set` field", but no such field exists. An agent can close both panels but can't hide the top bar.
  Add `interface_hidden: Option<bool>` to `ViewSet`, or fix the doc and list the action as UI-only in the inventory.
- **m3. `prefs::set_theme` saves on every `view_set` that has a theme, even an unchanged one** (`prefs.rs:58-64`).
  Each save spawns a new thread (`prefs.rs:114-127`), so an agent looping on `view_set` spawns that many threads.
  Fix: save only when the mode changed, and use one saver thread fed through a channel. Also,
  `toggle_theme(_app: &mut FrankApp, ..)` (`prefs.rs:49`) takes an argument it ignores.

### Behaviour lost or changed in the restyles
- **m4. The breadcrumb's "Up to parent board" button is gone.** It was at old `breadcrumb.rs:148` and called
  `app.go_up()` (old line 212). Alt+↑ and clicking the parent crumb still work, but no report mentions the removal.
  Add an `ArrowUp` icon button in `nav_buttons` (`breadcrumb.rs:162-176`).
- **m5. Delete is greyed out with no explanation when every selected item is locked** (`inspector/selection.rs:122`,
  `canvas/menu.rs:378-380`). Before, it stayed enabled and the status said why (old `menu.rs:273`). `danger_entry`
  has no disabled tooltip; give it a `why_disabled` text, as `entry_if` has.
- **m6. A spacing set in the panel silently changes context-menu layouts.** The panel's Auto layout writes
  `LayoutSettings.spacing` (`selection.rs:142-147`). The context menu's Layout submenu reads the same settings but
  shows no spacing (`arrange_menu.rs:266-300`), and before it always used `gap: None`.
- **m7. The colour picker round-trips through premultiplied 8-bit colour** (`inspector/item.rs:186-209`). At low
  alpha the RGB drifts a little on every edit. The old code used `color_edit_button_srgba_unmultiplied`. Edit an
  `Rgba`/`Hsva` built from the unmultiplied values.
- **m8. Small things gone from the tree and from Home, none reported:**
  - the tree rows' card counts (now only in a tooltip, `projects/row.rs:102-108`);
  - the "Projects" count badge;
  - the accent text on the open row;
  - Home's Recent row of boards and documents (old `dashboard/mod.rs:358-396`; now reachable only through an empty
    Ctrl+K);
  - the list view's Boards column, whose counts are still computed (`dashboard/listing.rs:86-87`);
  - the search box's Close button (old `search/panel.rs:210`);
  - "N labels" in the label filter (`panel.rs:505-509`).

  Decide each with the owner, or mark it `// ponytail:`.
- **m9. Draw mode lost two things.** Purple `#9333EA` and white were dropped from the inks (`draw_mode.rs:81-88`, 8
  inks down to 6), and the Draw tool's hint is no longer shown anywhere (`toolbar.rs:155-158`).
- **m10. Toolbar tooltips use egui's 0.5 s delay instead of the old 0.15 s** (`toolbar.rs:633-638`), while
  `ui-toolbar.md` still says they are "quick". Plain `on_hover_text` remains at `toolbar.rs:555`,
  `draw_mode.rs:599,645,651,701` and `topbar.rs:267,385,392`.
- **m11. While an entry is armed for click-to-place, a click on a card control, the minimap or a scrollbar also
  places the card** (`toolbar.rs:520-531`). `place_on_click` acts on any primary click over the canvas layer. Require
  that the canvas response itself was clicked.
- **m12. The Notes tab and the Notes group disagree about scenes** (`search/results.rs:65` vs `:75`). A scene shows
  under Notes on the All tab and disappears on the Notes tab.
- **m13. Toasts are drawn only in the Draft shell** (`app.rs:413`, never on Home). Feedback that goes to `app.status`
  is drawn nowhere at all: save failures (`app.rs:316`), refused commands (`app.rs:199`) and the Share modal's
  "Copied" (`topbar/share.rs:105-112`). That was already true at `e6a0292`, but toasts now exist to show it. Call
  `toast::show` on Home too, and raise an error toast for "Save failed".

### Performance (smaller)
- **m14. Three compact widths:** the top bar's `COMPACT_BAR_WIDTH` = 1100 (`topbar.rs:42`), the unused
  `theme::is_compact` at 1024 (`theme.rs:554-559`), and the toolbar's own fit test (a canvas of about 819).
  `theme::prefers_reduced_motion` is unused too: only `search/mark.rs:72` checks reduced motion. Pick one helper of
  each and use it everywhere.
- **m15. Loading cards now poll at 4 Hz in both motion modes** (`canvas/items.rs:15-17,80-82`). That is better than
  every frame, but under reduced motion it used to be no polling at all. A loader that never ends keeps an idle board
  at 4 Hz forever; the candidates are `bookmark.rs:202` (`is_fetching` stuck), `PdfPage::Loading` without
  `pdftoppm`, and `ShownFace::Loading`. Check that each of these reaches a final state.
- **m16. Allocations every frame that a cached value would avoid:**
  - the board panel clones the whole `ProjectInfo` (`inspector/board.rs:57`);
  - the Labels section clones the labels and calls `project_info` once per label, each call building a path `Vec`
    (`inspector/organise.rs:44,57`);
  - two `String`s per visible tree row (`projects/row.rs:102-108`);
  - `tray::count` runs three times per frame, each building a `HashSet` (`projects.rs:372`, `tray.rs:203,220`);
  - the tray drag ghost is painted twice when the Unsorted tab is open (`tray.rs:141,180`);
  - `recent_projects` is rebuilt three times per frame on Home (`dashboard/views.rs:49-50`, `sidebar.rs:71`,
    `listing.rs:184-192`);
  - template names are cloned per frame (`dashboard/shelf.rs:303-304`). The shelf's cache key `(id, name)` also
    misses description and category changes, so it can go stale (`shelf.rs:302-306`);
  - `board_icon::resolve` runs per search row per frame (`search/results.rs:317-325`);
  - draw mode builds a `Vec<InkPoint>` per stroke and tessellates every drawing a second time, above every card
    (`draw_mode.rs:517-550`, a copy of `cards/drawing.rs`'s loop).
- **m17. The Home thumbnail budget is per card, not per screen** (`dashboard/card.rs:28,341-347`). Six images times
  the number of visible cards (more than 60 on a 4K window) is about 390 decodes. Also, the root board's first 200
  items are re-boxed every frame (older than this pass). Add a per-frame image counter in `CardPaint` and cache the
  boxes on `doc_revision`.

### Code style
- **m18. The topbar keeps its state in a process-wide `static Mutex`** (`topbar.rs:89`). `with_state` holds the lock
  across all of `share::show(app, ..)` (`topbar.rs:161`), so any future call to `covers_canvas()` or
  `is_interface_hidden()` from inside it deadlocks. It is also shared by every `FrankApp` in the parallel tests. Move
  it to the `FrankApp` field the topbar report requested (`topbar_ui: TopBarState`).
- **m19. The theme mode is a global `AtomicBool`** (`theme.rs:207-232`). The tests that switch modes take
  `lock_mode_for_test`, but tests that read tokens without it can see the other palette mid-test. Examples:
  `cards/swatch.rs:355-358` compares `skeleton()` twice, and `widgets.rs:845-864` only passes because the accent is
  the same in both palettes. Either take the lock in every test that reads mode-dependent tokens, or keep the mode
  per `egui::Context` (`ctx.data`).
- **m20. Duplicated code:**
  - `topbar.rs:481` `avatar_of` and `dashboard/bar.rs:142` `person_avatar`;
  - the top bar's import entry (`topbar.rs:530-534`) next to `import::open_file_dialog` (`import.rs:220`);
  - `cards/wall.rs:31-32` `DEFAULT_FILL`/`DEFAULT_STROKE` repeat the literal values of `fc-core/src/model.rs:269-270`
    (`default_style`). Expose them from fc-core so the two copies can't drift.
- **m21. `let _ = app.dispatch(..)` with no comment** at `dashboard/dialog.rs:434,486` and `dashboard/mod.rs:285`
  (code-style §2.3). The error goes to the invisible status line (m13).
- **m22. `widgets::button_colors` (`widgets.rs:107`) is used only by a test**, so
  `a_primary_button_is_the_accent_until_disabled` tests a wrapper the real button doesn't call. Test `button_look`
  directly and delete the wrapper.
- **m23. 43 new lines over 120 columns** (counted in characters; added lines only, excluding `3eb0cc4`):
  - `dashboard/views.rs:48,69,209,211,286,288`
  - `dashboard/card.rs:98,156`
  - `dashboard/start.rs:165`
  - `canvas/cards/board.rs:248,303,305,323`
  - `canvas/cards/comment.rs:459,470,524`
  - `canvas/cards/guide.rs:354,415,462`
  - `richtext/layout.rs:17,115,697`
  - `canvas/cards/file.rs:161,184`
  - `canvas/cards/swatch.rs:89,177`
  - `canvas/cards/wall.rs:50,64`
  - `organise/badges.rs:112,154`
  - `canvas/cards/{bookmark.rs:249, drawing.rs:85, kanban.rs:162, kanban/detail.rs:287, map.rs:155, media.rs:290,
    table/cell_editor.rs:268}`
  - `canvas/{connectors.rs:348, links.rs:239, paint.rs:335}`
  - `richtext/emoji.rs:236`
  - `fc-mcp/src/tools/core.rs:167`
  - `fc-mcp/tests/view.rs:19`
- **m24. Stale docs after the `ToolGroup` removal:** `canvas/README.md:87` still mentions `ToolGroup::More`,
  `canvas/README.md:93` still mentions `toolbar::ACTIONS`, and the toolbar row in AGENTS.md's layout table still says
  "buttons from `tool::TOOLS` and `toolbar::ACTIONS`". The toolbar report's request 1 has the text to use.
- **m25. Files over the ~400-line ceiling** that grew in this pass: `widgets.rs` (916), `projects.rs` (824),
  `toolbar.rs` (785, was 506), `canvas/draw_mode.rs` (756), `widgets/fields.rs` (705), `theme.rs` (693), `topbar.rs`
  (625), `search/panel.rs` (622). Split them by topic when next touched; for example, the More flyout out of
  `toolbar.rs`, and the D-13 hidden-interface logic out of `topbar.rs`.

### Checked and fine
- **MCP parity:**
  - `recent_remove` has a core rule and test (`view_state.rs:176`, `:303`), a live view command
    (`fc-app/src/remote.rs:226`), an offline edit (`fc-mcp/src/tools/project.rs:51-75`), an MCP test
    (`fc-mcp/tests/project_tools.rs:56`) and an `ALL_TOOLS` entry.
  - `view_set.theme` is typed (`ThemeMode`, snake_case), and a bad value is a tool error (`fc-mcp/tests/view.rs`).
  - Favourites reuse `Command::Favourite`.
  - Search type tabs and scope map onto `SearchArgs.kinds/board/project`, which the search tool already takes.
- **No direct model writes:** no new UI code changes `app.doc` or `app.ws` directly. The direct writes are to view
  state only: `app.sel`, `show_*`, `canvas.view.prefs`, `projects_ui`, `organise_ui`.
- **Behaviour kept:** the inspector keeps every old control and Command (the `ui-rightpanel.md` claim holds, apart
  from m5 and m6). The context menu keeps every entry. The toolbar keeps every tool, either on the bar or in More,
  and every key. The draw bar sends the same drawing Commands.
- **Icons:** no duplicate variant or slug in `icons.rs` after the merges.
- **`Segment::new`:** being a `const fn` is right, since `my_tasks.rs:101` builds a `const` array with it.
- **Leftovers and threads:** no merge markers. No new `app.save()` per command after the autosave merge.
  `view-state.json` writes happen on a worker (`resume.rs`). Prefs are written on a worker; they are read once at
  startup on the UI thread, which is acceptable for one small file before the first frame.

---

## Measured

All in a dev build (our crates unoptimized, dependencies at `opt-level = 2`), on this machine, back to back. The base
build was a temporary worktree at `e6a0292` with dependencies hard-linked; it has since been removed.

| Scenario | `e6a0292` | `e0f0217` |
|:--|--:|--:|
| `canvas::bench`: 1 380 items, all on screen (zoom 0.09), avg of 4 runs | 3.14 ms | 3.43 ms (+9 %) |
| `canvas::bench`: zoomed in at 100 % | 97 µs | 102 µs |
| `inspector::show`, nothing selected (board panel) | 25 µs | 72 µs |
| `inspector::show`, all 1 380 items selected | **18 µs** | **1.34 ms** |
| `projects::show` (left panel) | 64 µs | 74 µs |
| `toolbar::show` | 40 µs | 70 µs |

The panel rows come from a scratch bench that was never committed: the bench board, each panel drawn alone in
`ctx.run_ui` for 120 frames. The canvas change (+9 % with everything on screen) matches the cards restyle: theme
lookups, the two-layer shadow, and one hover hit test per frame. It is acceptable. The inspector row is M1.

Builds and tests:
- `cargo build --workspace` and `cargo clippy --workspace --all-targets`: no warnings at all.
- `cargo test --workspace --no-fail-fast`: all green except
  `migrate::tests::the_version_1_sample_project_loads_with_every_item_and_link` (known, unrelated).

## Not checked
- **The running app:** I never opened a window. Everything here comes from reading code, plus headless benches.
  That leaves unchecked:
  - idle CPU (M5, m15);
  - the GIF thrash in M4 with real assets;
  - the invisible-modal path in M2 by hand.
- **A release-build frame time** (disk is at 97 %). The dev numbers are relative only.
- **The top bar, Home and the search box under load:** they are not in any bench. Their per-frame costs (m16, m17)
  come from reading the code, not from timing.
- **VRAM and memory of the Home thumbnail budget.**
- **Light/dark contrast of the new chrome:** only `theme.rs`'s contrast test covers it.
