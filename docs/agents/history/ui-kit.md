# ui-kit: theme, widgets, theme toggle, states

Branch `ui/kit`. Commits: `59db3e8` (theme preference, egui defaults as the kit), `12fcf8b` (WIP saved by the lead),
then the commits of this session (kit components, dark-mode field edge, this report).

## What changed

### Theme and preference (`theme.rs`, `prefs.rs`, `main.rs`, `remote.rs`, fc-core `remote.rs`, fc-mcp view tool)
- Light/dark tokens as functions, egui's default widgets dressed as the kit (from `59db3e8`, unchanged).
- Theme preference in `$XDG_CONFIG_HOME/frankencanvas/prefs.json`, applied before the first frame;
  `FRANKENCANVAS_THEME=light|dark` forces it, `FRANKENCANVAS_REDUCED_MOTION=1` turns decorative motion off.
- `prefs::toggle_theme(app, ctx)` is the entry for the top bar's logo menu and Home's moon/sun button.
- MCP parity: live `view_set` has `theme`; `app_status` reports it (tests in `fc-mcp/tests/view.rs`).
- `theme::is_compact(ctx)` (window ≤ 1024 px wide, E-05) and `theme::prefers_reduced_motion(ctx)`.
- The contrast test now also checks `text_secondary` on `bg_input` (hints and "Mixed" in fields).

### Components (`widgets.rs` + `widgets/{fields,choices,hints,surfaces}.rs`), all `widgets::<name>`
Every public signature that existed at `9729383` still works.
- `fields`: `Input` (text, `.prefix("X")`, `.unit("%")`, `Input::search`, `.mixed(true)`, `.hint`, `.width`,
  `.id_salt`), `NumberInput` (typed values clamp to `.range`, ↑/↓ step 1, Shift 10, half-typed text survives while
  focused), `select` (options with a check on the current one) and `select_menu` (caller fills the menu),
  `color_chip` / `paint_color_chip` (edge when close to the surface, checkerboard when translucent),
  `color_field` (`ColorFieldValue`: chip, hex or variable pill, opacity).
- `choices` (from the WIP, fixed): `checkbox`, `checkbox_state` (`CheckState::Mixed`), `radio`, `radio_value`,
  `segmented` (text or icon segments), `tabs` (with count badge), `slider` (with an optional value field).
- `hints` (from the WIP): kit tooltips `.tooltip(..)` / `.tooltip_with_shortcut(..)` (`TooltipExt`, dark in both
  themes, also on disabled widgets) and `shortcut_keys` (`ShortcutKey`).
- `surfaces`: `popover_frame` + `popover_heading`, `empty_state`, `modal_title_bar`, `modal_footer`,
  `collapsible_section` (`PanelSection` expanded/collapsed), `paint_skeleton` / `skeleton_block` / `skeleton_color`.
- `widgets.rs`: secondary buttons with a hairline, small buttons 8 px padding, `icon_menu_button`, `menu_separator`,
  `menu_frame` at `radius/md` + `shadow/sm`, disabled states for switch and menu rows, initials and switch knob
  through tokens.
- `icons::icon_button` (35 call sites) now uses the kit sizes: 24 px square for icons up to 16 px, 32 for 20–24 px,
  `radius/sm`, `icon/default` idle (was `text_secondary`), `icon/disabled`, outside focus ring. Signature unchanged.
- `color_picker.rs`: the HEX field is a kit `Input`, swatch names show in the kit tooltip.
- Icons added at the end of `icons.rs` under `// kit`: `Minus`, `CaretUp`, `Moon`, `Sun`, `Info`, `WarningCircle`,
  `Warning`, `WifiSlash`. The icon raster test now checks solid strokes at 32 px (at 20 px `minus` is a single
  line straddling two pixel rows and failed it).

### States
- **E-02** skeleton first paint: `widgets::paint_skeleton` (flat `bg/pressed` blocks, no shimmer, so nothing moves
  sideways and reduced motion needs no special case and no repaint). The cards agent paints card skeletons with it.
- **E-03**: `toast.rs` (`Toast::info/success/error`, `.with_action("Retry", "import-retry")`, `toast::push`,
  `toast::take_clicked`, `toast::show(ctx, canvas_rect)`; at most 3, info/success leave after 5 s, errors stay
  until closed or acted on; one repaint scheduled at the next expiry, none while idle). `banner.rs`
  (`Banner::offline("Retry now")`, `banner::show(ui, &banner) -> bool`, a 36 px top panel under the top bar).
- **E-05**: `theme::is_compact(ctx)`. The mode switcher and panels-as-sheets live in other areas (requests below).

## Verified
- `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings in my files; the one left is the
  older `needless_range_loop` in `image_viewer/mod.rs`), `cargo test --workspace` green (35 suites).
- New tests: number formatting and parsing, typing into a `NumberInput` clamps to its range, chip edge rule, toast
  expiry / queue budget / replace-equal / take-once, icon button sizes.
- Ran the app (`/tmp/fc-kit`) in light and dark (`FRANKENCANVAS_THEME`) with a temporary, uncommitted gallery
  window holding every component plus the banner and the toasts; screenshots of the app window only. Found and fixed:
  the text edit inside `Input` advanced the layout cursor (`ui.put` → `ui.place`), so fields overlapped; in dark,
  fields, selects, colour fields and segmented tracks vanished inside windows (`bg/input` = `bg/elevated`).

## Not verified
- Opening a `select` menu and hovering tooltips in the running app (no input automation here); the menu uses the
  existing `menu_frame` + `menu_row`.
- Keyboard focus rings by Tab in the running app.
- The banner and toasts in the real shell: they need the lead's wiring (below). Seen only in the gallery run.

## Ponytails
- `widgets/fields.rs` `field_outline`: dark fields inside windows/menus/popups get a `border/default` edge; the pen
  has none there. Drop it if the pen gets a darker dark `bg/input`.
- `banner.rs` `OFFLINE_MESSAGE`: the pen says changes "sync when the network is back"; the app has no sync, so the
  text says changes are saved on this computer and link previews and maps load when the network is back.
- `toast.rs`: success and error icons use the dark palette's `success`/`danger` (the toast is dark in both
  themes); the action's hover doubles `bg_tooltip_action`. Both read off the kit, not pen variables.
- `theme.rs` (from `59db3e8`): `bg_section`/`bg_wall`, tooltip greys and shadow alphas are not pen variables.
- `color_picker.rs` still shows swatches in their light variant (`Theme::Light`), as every card draws them today;
  switch both together when the cards follow the theme.

## Requests for the lead
1. **`main.rs`**: I added `mod banner;` and `mod toast;` (beyond the startup-preference allowance) so the files
   compile and their tests run. Keep them.
2. **`app.rs`, `draft_shell`**, toasts above the toolbar: inside the `CentralPanel` closure, after
   `import::paint_drop_overlay(self, ui, rect);`, add `crate::toast::show(ui.ctx(), rect);`. Then remove the
   `#![expect(dead_code, ...)]` at the top of `toast.rs` once something pushes a toast.
3. **`app.rs`, `draft_shell`**, offline banner: right after the `topbar` panel,
   `if is_offline { if crate::banner::show(ui, &crate::banner::Banner::offline("Retry now")) { /* retry fetches */ } }`.
   There is no offline signal yet: `net.rs` would need to expose "the last fetch failed for a network reason".
   Until then leave it out; remove the `#![expect(dead_code, ...)]` in `banner.rs` when wired.
4. **Merge of `icons.rs`**: `Minus` and `Info` are also added by `ui/rightpanel`, `Moon` and `Sun` by `ui/topbar`
   (and `Diamond`, `GearSix`, `Layout`, `CornersOut` appear in two other branches). Keep one line each.
5. **After merging**: delete the two `#[expect(unused_imports, ...)]` lines in `widgets.rs` (they become
   unfulfilled as soon as any module uses a `choices` or `surfaces` component), and the `expect(dead_code)` on
   `prefs::toggle_theme` once the top bar calls it.
6. **Other areas** (their files): top bar replaces its `toggle_theme(ctx)` stub with
   `crate::prefs::toggle_theme(app, ctx)` (it saves the preference) and its private mode switcher with
   `widgets::segmented`; left panel's private `tab` → `widgets::tabs`; right panel's private `color_field` →
   `widgets::color_field`, `collapsible_section` → `widgets::collapsible_section`; sweep's `import.rs` raises
   `toast::push(ctx, Toast::error(format!("Could not upload {name}")).with_action("Retry", "import-retry"))` and
   checks `toast::take_clicked(ctx, "import-retry")`; cards paint media skeletons with `widgets::paint_skeleton`.
