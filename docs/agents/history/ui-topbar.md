# ui-topbar: top bar, breadcrumb, mode switcher, Share (branch `ui/topbar`)

Commits: `dfe1390` (WIP saved by the lead: the bar, breadcrumb, Share modal, view menu rows, D-13 state), `1dc15af`
and the next one (Share modal fitted to its width, MCP config order, avatar helper shared, long lines wrapped), plus
this report.

## What changed, per screen

**D-02 / D-07 top bar** (`topbar.rs`, `TopBar/draft/short` and `/truncated`): 44 px docked bar. Left: logo menu
(Home, New project…, Import files…, Undo, Redo, Dark/Light theme, Hide interface Ctrl+\, Keyboard shortcuts as Soon),
left-panel toggle, ModeSwitcher (Draft active; Design and Motion disabled with a Soon badge and a "coming soon"
tooltip, E-01), a hairline, then the breadcrumb. Right, laid out right to left: right-panel toggle (mirrored
`sidebar-simple`), zoom menu "100% ▾" (zoom in, out, 100 %, fit, selection, Show minimap), Present (disabled),
Share (primary), notifications bell (disabled), the people's avatar stack.

**Breadcrumb** (`breadcrumb.rs`): back and forward (session history), then project / board / sub-board, each with
the board's own icon and colour; the open board is semibold. A long path hides middle crumbs behind "…" (a menu of
them), then the last crumb truncates. Boards dragged from the projects panel can be dropped on a crumb
(`BoardMove`). Alt+↑ opens the parent.

**E-05 compact** (under 1100 px wide): the mode switcher is icon-only, zoom, notifications and present move into a
"⋮" menu, one avatar before "+N".

**D-11 Share** (`topbar/share.rs`): kit modal over a scrim. "Share “<project>”", invite by email with a role
(disabled, Soon), People with access (you: Owner; Agents over MCP: Can edit, with the live-mode state), Link to this
board (`fc://board/<id>/<slug>`, Copy link), Connect an agent (the MCP host config for this folder, Copy config),
Public read-only link and Embed code (Soon). Rows now fit the 552 px content width: a fixed trailing column, details
that wrap, a link field that fills the row (before, the link row and the "Connect an agent" line ran past the
modal's edge and under the Copy config button).

**D-13 hidden interface**: Ctrl+\ (binding in `topbar::BINDINGS`, listed in `shortcuts.rs`) and the logo menu hide
both panels and remember which were open; showing them again reopens those (a panel an agent opened meanwhile stays
open). The restore pill (logo menu + show button, top-left) and skipping the top bar are ready but need the shell
(requests below).

**Canvas background menu** (`canvas/view_menu.rs`): kit menu rows with icons and shortcuts, check rows for the
grid, snap, minimap and double-click toggles. Same `BoardUpdate`s as before.

No new user action: the bar calls the functions that already dispatch Commands (undo, redo, new project, import,
board moves); zoom, minimap and panel visibility are the live `view_set`'s fields; the hidden interface, open menus
and the Share modal are UI-only view state.

## Verified

- `cargo build --workspace`, `cargo clippy --workspace --all-targets` (only the older `image_viewer/mod.rs`
  warning), `cargo test --workspace` green (fc-app 380 passed). Topbar tests: hiding/showing panels (three rules),
  initials, person colours, zoom label, only Draft available, MCP config, opening Share.
- Ran the app on `/tmp/fc-tb` with a four-level path made through fc-mcp live (`board_create`, `board_open`),
  screenshots of my window only: the bar at 1440 px (light and dark), the compact bar at 1000 px (icon-only modes,
  "…" in the path, "⋮" menu), the logo menu, the zoom menu, the Share modal before and after the fitting fix. Menus
  and the modal were opened through a temporary, uncommitted hook (pointer input couldn't be injected); dark mode
  through a temporary `theme::set_mode` call.

## Not verified

- Clicking the controls by hand, the "…" crumb menu, dropping a board on a crumb, the compact "⋮" menu.
- D-13 end to end: the shell doesn't skip the top bar or draw the restore pill yet (requests 1–2).

## Differences from the pen, my call

- The pen (D-07) shows back/forward as a small floating pill at the canvas's top-left, not in the bar. The brief asks
  for them in the bar, so they stay there. Option: a `breadcrumb::show_history_pill` drawn over the canvas instead.
- The pen's Design mode is clickable (G screens); the brief keeps Design and Motion disabled with Soon.
- E-05's compact bar shows only "… / <board>"; ours keeps the project crumb when it fits.

## Ponytails

- `topbar.rs`: `COMPACT_BAR_WIDTH` 1100 px (switch to the kit's `is_compact`); the bar's state is a process-wide
  `static Mutex` (move to a `FrankApp` field); Design and Motion disabled; Keyboard shortcuts row is Soon (bindings
  have no names to list); the logo is a diamond in a square drawn from tokens; the mode switcher and the painted Soon
  badge are local copies (move to `widgets.rs` as `SegmentedControl` / `paint_badge`); the right-panel toggle paints a
  mirrored SVG (needs an icon button that takes an SVG); Present and the bell are disabled; person colours by list
  position in the palette's dark variant; `toggle_theme` is a local stub that switches the theme for the session.
- `topbar/share.rs`: invites and roles (DR10.1–10.2), the public link and embed (DR10.4) are Soon.

## Requests for the lead

1. `app.rs`, D-13: skip the top bar while the interface is hidden, and draw the restore pill over the window:
   ```rust
   if !topbar::is_interface_hidden() {
       egui::Panel::top("topbar")
           .exact_size(theme::TOPBAR_HEIGHT)
           .resizable(false)
           .frame(widgets::docked_frame())
           .show(ui, |ui| topbar::show(self, ui));
   }
   // ... panels and the central panel as now, then, with the window's root `ui`:
   topbar::show_restore_pill(self, ui);
   ```
   Then remove the two `#[expect(dead_code)]` on `show_restore_pill` and `is_interface_hidden` in `topbar.rs`.
2. `shortcuts.rs::is_canvas_covered`: add `|| crate::topbar::covers_canvas()` so Delete and the arrows don't act on
   the board under the Share modal; remove that function's `#[expect(dead_code)]`.
3. Theme toggle: when the kit's `toggle_theme(app, ctx)` lands, in `topbar.rs` make `Action::ToggleTheme` call it
   (`Action::ToggleTheme => crate::prefs::toggle_theme(app, ctx)`, or wherever the kit puts it) and delete the local
   `toggle_theme` stub.
4. `app.rs`: a `pub topbar_ui: topbar::TopBarState` field on `FrankApp` (default: `hidden: None`,
   `share: ShareState::CLOSED`), so `topbar.rs` can drop its `static STATE` and `with_state`.
5. Merge note: `icons.rs` on this branch adds `Diamond` and `GearSix` under `// topbar`; `ui/rightpanel` adds the same
   two under `// rightpanel`. Keep one of each when merging, or the enum has duplicate variants.
6. The floating toolbar (toolbar agent) should stay where it is while the interface is hidden; the pill sits at the
   window's top-left with a 16 px margin, so it doesn't overlap the toolbar or the zoom pill.
