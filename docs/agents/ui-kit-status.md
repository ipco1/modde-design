# Interface kit run: status (2026-11-23, updated after the run finished)

**Done.** Every area of `docs/agents/ui-kit-run.md` is built and merged into `main` (up to `22d343c`): kit, top bar,
toolbar, left panel, right panel, cards, Home and search, sweep of every other window, then two reviews
(`review-ui-design.md`, `review-ui-code.md`) and two fix agents for their findings. After the first run was
cancelled, the work continued with at most two agents at a time. What is still open is in `docs/TODO.md`, section
"Interface kit in the app". The sections below are the state at the cancellation, kept for the record.

## 1. Done by the lead (committed on `main`)

| Commit | What |
|:--|:--|
| `7e06551` | **Theme tokens** in `crates/fc-app/src/theme.rs`. Light and dark `Palette` structs with the pen variables (`bg/canvas`, `border/default`, `text/primary`, `accent/default` `#0070D6`...). Every token is a function (`theme::bg_canvas()`) because its value depends on the mode. Added `ThemeMode`, `theme::set_mode(ctx, mode)`, the pen sizes (top bar 44, panels 240, icon 16, tool button 32, field 24), radii, the UI and canvas type scale, and `shadow_sm/md/lg`. About 600 uses of the old constants in 92 files were renamed mechanically. `TEXT_3` and `TEXT_DIM` became `text_secondary`, because the pen limits tertiary to disabled text. Also committed: the PNG exports of every screen and component sheet in `docs/design/interfaz/pantallas/` and `componentes/`, `AGENTS.md` §1/§2 updated (visual source is now the kit, Phosphor **regular**, accent `#0070D6`, light and dark), and the code-style skill §5.5 updated to match. |
| `ff3012d` | **Icons:** the whole Phosphor regular set (1,512 SVGs) is vendored in `crates/fc-app/assets/icons/regular/`. The duotone icons and `assets/board-icons/` were removed, and `icons.rs` and `boards/library.rs` read the regular files. `Icon::Cursor` is now `navigation-arrow`, the tail-less select arrow the owner asked for. **`widgets.rs`:** shared kit components, namely Button (primary, secondary, ghost, danger; sm/md), IconButton 24/32, ToolButton, Switch, Badge (Soon, Beta, Count), StatusBadge, Avatar and AvatarStack, section header, property row, separators, menu row and header, and menu, modal and docked frames, with 2 tests. **Shell** in `app.rs`: a 44 px top bar panel (`topbar.rs`, which shows the breadcrumb for now) and docked 240 px side panels. `dashboard::covers_window` and `show_home` were added as stubs for Home taking the whole window. |

Verified on `ff3012d`: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (the one remaining warning
is older, in `image_viewer/mod.rs:458`), `cargo test --workspace` green, and the app opened and screenshotted
(window only) with the new top bar and panels.

Also prepared but not committed:
- 8 worktrees in `/home/longrun/.t3/worktrees/kiroween1/ui-<area>` (branches `ui/<area>`, based on `ff3012d`), each
  with a private build dir.
- The brief `docs/agents/ui-kit-run.md` (untracked).

## 2. What the agents left (cancelled before they finished)

None of the agents wrote a report (`docs/agents/history/ui-*.md`), so none of this work is verified. Build, clippy
and tests have to be run on each branch before it is merged.

| Agent | Branch | Committed | Uncommitted in the worktree |
|:--|:--|:--|:--|
| **kit** | `ui/kit` | `f141987`: theme preference saved outside the project (`prefs.rs`). `FRANKENCANVAS_THEME` and `FRANKENCANVAS_REDUCED_MOTION` env vars. `view_set` gets a `theme` field over MCP (fc-core `remote.rs`, the fc-mcp tool, the app's `remote.rs`), and `app_status` reports it, with MCP tests. egui's default widgets dressed as the kit (theme.rs +160 lines). | `widgets.rs` (+171/−56) and a new `widgets/` folder (`choices.rs`, `hints.rs`): probably the segmented control, select, tooltips and shortcut hints. |
| **topbar** | `ui/topbar` | nothing | `topbar.rs`, the new `topbar/share.rs`, `breadcrumb.rs`, `canvas/view_menu.rs`, `shortcuts.rs`, `icons.rs` (~1,000 lines changed): top bar, mode switcher, Share modal, zoom menu. |
| **toolbar** | `ui/toolbar` | nothing | `toolbar.rs`, `tool.rs`, `canvas/create.rs`, `canvas/draw_mode.rs`, `icons.rs` (~965 lines changed): toolbar, flyouts, ghost preview, draw bar. |
| **leftpanel** | `ui/leftpanel` | `bfa45e3`: Boards and Unsorted tabs, 28 px tree rows with hover actions, places at the bottom, tray entries with thumbnails in the tab and the floating island. New `projects/row.rs`. | small edits in `projects.rs` and `projects/row.rs` (+5/−3). |
| **rightpanel** | `ui/rightpanel` | `5afddac`: context menus on the kit's menu rows (menu frame, 28 px rows with shortcuts, dividers, caret submenus), and the arrange choices moved into shared tables for the inspector. | `inspector.rs` split into new `inspector/board.rs` and `inspector/selection.rs`, plus `canvas/mod.rs` and `icons.rs` (+205/−312). |
| **home** | `ui/home` | nothing | nothing (it never started editing) |
| **cards** | `ui/cards` | nothing | nothing |
| **sweep** | `ui/sweep` | nothing | nothing |

## 3. What is missing

### Finish the agents' work
1. In each of the 5 worktrees with changes: check it builds, commit the work in progress (or finish it), and run
   clippy and the tests.
2. Run the 3 agents that never started:
   - **home**: Home screen H-01..H-06 and Ctrl+K search H-06/D-12.
   - **cards**: every canvas card, connector and the selection overlay after `componentes/kLotG.png`, skeleton and
     failed states E-02/E-03, and dark mode on the canvas.
   - **sweep**: the remaining modals and windows in light and dark: page editor, image viewer, My tasks, reminders,
     trash, versions, templates, import overlay and others.
3. Topbar and toolbar have no commits. Either relaunch them on their worktrees, telling them to continue from the
   uncommitted diff, or finish their work by hand.

### Integration (lead)
4. Merge the 8 branches into `main`. Expect conflicts in `icons.rs`: several agents appended variants, so keep all
   of them and drop duplicates. Expect smaller ones in `shortcuts.rs` and `canvas/mod.rs`.
5. Apply the agents' "Requests for the lead" once they report: fields on `FrankApp`, `app.rs`, `main.rs`, Cargo
   dependencies. Also wire:
   - `dashboard::covers_window` and `show_home`
   - the theme toggle in the top bar and on Home
   - D-13 "panels hidden" (Ctrl+\)
6. After the merge: build, clippy, tests, and run the app in **light and dark**. Take window-only screenshots and
   compare them with D-02, D-03, D-04, D-05, D-07, D-08, D-13, H-01..H-06 and E-01..E-05.
7. Run the **2 review agents**:
   - design fidelity against the PNGs, in both themes
   - code, MCP parity and performance at the target load (100+ images, 20–30 videos, 40 GIFs)

### Docs and housekeeping
8. Add an entry to `docs/HISTORY.md` for this run, and add an "Interface kit" section to `docs/TODO.md` with ticks.
9. Commit `docs/agents/ui-kit-run.md` and this file.
10. Pending in the main checkout from another session: `LICENSE` (MIT, untracked) and a HISTORY entry (uncommitted)
    about the `.kiro/steering`, `.kiro/specs/kiroween-cut` and `.kiro/agents` files. Note that `.kiro/specs/` doesn't
    exist in this checkout, although the steering files mention it.
11. Questions for the owner:
    - The licence: that session added MIT, and earlier I had suggested AGPL-3.0.
    - Whether to ignore `app/workspace.json`.
    - Whether Home or the last board should open at startup. Today the app resumes the last board.

### Out of scope for this run (shown as "Soon" in the UI)
- Design mode G-01..G-13
- Motion (E-01)
- Real sharing with roles and a public link (D-11)
- Comments from other people and presence (D-10)
- Notifications
- The read-only public view (E-04)
