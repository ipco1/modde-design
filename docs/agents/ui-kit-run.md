# Run brief: apply the interface kit (`kiroween thing.pen`) to the app

The owner asked to restyle the app and its behaviour after the interface kit Sebastian built in
`kiroween thing.pen` (light and dark), using parallel agents, then two reviewers. This file is the shared brief.
Every agent reads all of it, then its own section.

## Setup (every agent)

- You work in **your own git worktree** on your own branch (path and branch in your prompt). Edit and build only
  there. The main checkout `/home/longrun/.t3/projects/kiroween1` is read-only for you: another session works in
  it. Read docs from it by absolute path when they are gitignored (research, skills are tracked in your worktree too).
- The worktree already has `.cargo/config.toml` (private build dir with hard-linked dependencies). Build with plain
  `cargo build --workspace`; the first build compiles only our four crates (~40 s). **Never** `cargo clean`, never
  release builds (disk), never `cargo fmt` on the workspace (wrap at 120 columns by hand).
- **Commit on your branch** early and often with clear messages (`git add <your files>`; never `git add -A` blindly,
  never touch other branches, never push). The lead merges the branches.
- Don't edit `docs/HISTORY.md` or `docs/TODO.md`. Write your report to `docs/agents/history/ui-<your id>.md` in your
  worktree and commit it (what changed, where, verified / not verified, ponytails, requests for the lead).

## Sources, in priority order

1. `AGENTS.md` (read first): product, design rules, code layout, gotchas, owner feedback (Phosphor **regular**,
   tail-less select arrow, **one accent** for everything, fix anything badly fitted or overflowing).
2. Skills, **mandatory**, read in full: `.kiro/skills/code-style/SKILL.md` and `.kiro/skills/mcp-parity/SKILL.md`.
3. The design: PNG exports at 1:1 in `docs/design/interfaz/` (tracked):
   - `componentes/V2wCs5.png` base components (light), `kLotG.png` Draft components, `q1Flq.png` Design components,
     `rvlkR.png` bars and panels. These sheets are tall; crop the part you need with ImageMagick, e.g.
     `magick docs/design/interfaz/componentes/V2wCs5.png -crop 1769x900+0+0 /tmp/part.png`, then look at it.
   - Screens (1441×973, caption at the bottom says what the screen shows and which DR functions):
     `pantallas/inicio/{gKyMs,kRaFu,Y1lTgF,mPUlG,aqvkJ,rIxlh}.png` = H-01..H-06,
     `pantallas/draft/{IqJ5W,re0wU,qPWuU,JeAiI,HGG3D,gCuxq,oSgjE,xQR5r,MkWAv,fHic9,ePMaJ,f7FPoO,UNRup}.png` = D-01..D-13,
     `pantallas/design/*.png` = G-01..G-13 (Design mode; **out of scope** this run),
     `pantallas/estados/{P6y6y,G2q1lk,u7Qcl,Ll6f6,oEHPg}.png` = E-01..E-05.
   - Foundations and icons: `01-fundamentos-claro.png`, `01-fundamentos-oscuro.png`, `02-iconos-claro.png`.
   - Dark screens are not exported; the dark palette is in `theme.rs` (`DARK`). Check your UI in both modes.
   - You may read the pen with the Pencil MCP **read-only** if you have it (`file:///home/longrun/.t3/projects/kiroween1/kiroween thing.pen`).
     Never edit the pen. It is slow (8 MB) and calls can time out; the PNGs are enough.
4. The code: `crates/fc-app/src/canvas/README.md`, `app.rs` module docs, the files you own.

## What the lead already did (build on it, don't redo it)

- **`theme.rs`**: tokens are functions named after the pen variables (`theme::bg_canvas()`, `bg_panel()`,
  `bg_elevated()`, `bg_hover()` (translucent overlay), `bg_pressed()`, `bg_input()`, `border()`, `border_subtle()`,
  `border_strong()`, `text_primary()`, `text_secondary()`, `text_tertiary()` (disabled only), `icon_default()`,
  `icon_secondary()`, `icon_disabled()`, `accent()`, `accent_hover()`, `accent_subtle()`, `accent_text()`,
  `danger()`, `warning()`, `success()`, `selection_box()`, ...), plus `theme::palette()` for the whole struct,
  `ThemeMode`, `theme::set_mode(ctx, mode)`, sizes (`TOPBAR_HEIGHT` 44, `PANEL_LEFT_WIDTH`/`PANEL_RIGHT_WIDTH` 240,
  `ICON_SIZE` 16, `ICON_BUTTON_SIZE` 24, `TOOL_BUTTON_SIZE` 32, `FIELD_HEIGHT` 24, `LAYER_ROW_HEIGHT` 28), radii
  (`RADIUS_SM` 4, `RADIUS_MD` 6, `RADIUS_LG` 8, `RADIUS_XL` 12), type scale (`UI_XS` 11, `UI_SM` 12, `UI_MD` 13,
  `UI_LG` 14; canvas `CANVAS_BODY` 14, `CANVAS_H2` 18, `CANVAS_H1` 24, `CANVAS_DISPLAY` 32), shadows
  `shadow_sm/md/lg()`. Every old constant (`TEXT_2`, `ISLAND`, `LINE`...) was renamed mechanically, so some calls
  now read oddly (two branches with the same colour, meta text that should be primary): fix them in your files.
- **No colour literals in widget code** (code-style §5.5). `Color32::WHITE`, `from_rgb`, `from_gray`,
  `from_black_alpha` in chrome break dark mode: switch them to tokens in your files. Content colours (a note's
  colour, a person's colour, image pixels) stay as they are.
- **Icons**: the whole Phosphor **regular** set is vendored in `crates/fc-app/assets/icons/regular/`. A new icon is
  one enum variant plus one `Variant => "slug"` line in `icon_table!` in `icons.rs` (slug = file name without
  `.svg`). Every agent may add icons there; add your lines **at the end** of the enum and of the table, under a
  `// <your area>` comment, so merges stay simple. `Icon::Cursor` is `navigation-arrow` (tail-less).
- **`widgets.rs`**: shared kit components. Use them instead of writing your own: `button(ui, ButtonKind, ButtonSize,
  icon, label)`, `icon_button(ui, icon, IconButtonSize::{Small 24, Large 32}, is_active, tooltip)`,
  `tool_button`/`paint_tool_button` (accent fill when active), `switch`, `badge(BadgeKind::{Soon, Beta, Count})`,
  `status_badge`, `AvatarPerson` + `paint_avatar` + `avatar_stack`, `section_header`, `property_row`, `separator`,
  `vertical_separator`, `menu_row(MenuRowKind::{Default, Checked, Submenu, Danger})`, `menu_header`, `menu_frame()`,
  `modal_frame()`, `docked_frame()`, `focus_ring`. The kit agent extends this file during the run; if you need a
  component it doesn't have yet, write a private helper in your file marked `// ponytail: move to widgets.rs` and
  list it under "Requests for the lead".
- **Shell** (`app.rs`, lead only): a 44 px top panel (`topbar::show`), docked left panel (`projects::show`) and right
  panel (`inspector::show`) at 240 px with `widgets::docked_frame()`, the canvas in the middle with the floating
  toolbar (`toolbar::show`), the tray and the drop overlay. The breadcrumb is now drawn by `topbar::show`.
  `dashboard::covers_window` / `dashboard::show_home` are stubs for Home taking the whole window.

## Rules for this run

- **Edit only the files you own** (your section). `icons.rs`'s two tables are shared append-only (see above).
  Anything else (a field on `FrankApp`, `app.rs`, `main.rs`, a Cargo dependency, a core API another agent owns):
  don't do it; write it under "Requests for the lead" in your report, with the exact change.
- **MCP parity:** a new user action (a new setting, a new menu entry that changes data) needs a `Command`, an MCP
  tool and tests. Most of this run is look and layout, which needs none. View state (an open menu, a panel toggle,
  a hover) is UI-only; say so. Restyling must not add a second mutation path: keep emitting the same Commands.
- **Copy:** UI strings are English (code-style §1.3); the pen is in Spanish, translate its labels
  ("Compartir" → "Share", "Sin ordenar" → "Unsorted", "Pronto" → "Soon", "Empieza tu idea" → "Start your idea").
- **Performance at the target load** (100+ images, 20–30 videos, 40 GIFs, hundreds of text cards): nothing you add
  may run per item per frame without culling, allocate per frame in hot paths, or repaint while idle.
- **Things the app can't do yet** (Design mode, Motion, sharing with roles and public links, comments by other
  people, notifications, accounts): don't fake them with UI that pretends to work. Show the control disabled with a
  "Soon" badge or tooltip, `// ponytail:`, and say so in your report.
- **Design rules:** 4 px grid, equal things equal, text contrast ≥ 4.5:1 (never `text_tertiary` for readable text),
  no emoji as icons, nothing slides in sideways, first paint is a skeleton, respect reduced motion
  (`ctx.options(|o| o.reduce_motion)` or the existing helper, grep `reduced`).
- **Done means:** `cargo build --workspace`, `cargo clippy --workspace --all-targets` with no warnings in your files,
  `cargo test --workspace` green, and the app run and looked at when you changed something visible:
  `cargo run -p fc-app -- /tmp/fc-<your id>` (throwaway project; seed it with the demo or with fc-mcp offline).
  Screenshots: **only the app window**. Get its geometry with `hyprctl clients -j` (match its pid or title, check
  its workspace is the active one with `hyprctl activeworkspace -j`), then `grim -g "x,y wxh" /tmp/shot.png`. Never
  capture the whole desktop. Try dark mode too (the kit agent adds the toggle; until it lands you can call
  `theme::set_mode` temporarily in a local, uncommitted edit, or set `FRANKENCANVAS_THEME=dark` if the kit agent's
  branch has it). Kill only the app process you started (by its pid).
- **Report** (final message and `docs/agents/history/ui-<id>.md`): what you changed per screen (D-xx, H-xx, E-xx),
  what you verified and how, what you could not, every `ponytail:`, and "Requests for the lead".

## Areas and ownership

### kit · theme, widgets, theme toggle, states
Owns `theme.rs`, `widgets.rs`, `icons.rs` (all of it; others only append icons), `color_picker.rs`, new `prefs.rs`,
`fc-core/src/remote.rs` and the view tool in `fc-mcp` (only the theme part), `fc-app/src/remote.rs` (only the theme
part), new `toast.rs` / `banner.rs` if you add them. May edit `main.rs` for the startup preference only.
- egui's default visuals per kit (Button, Input, Select, Checkbox, Radio, Slider, Tabs, Tooltip, Menu, Modal,
  Popover) in light and dark, so every default egui widget in the app already looks like the kit.
- Extend `widgets.rs` with the missing kit components: `Input` (text, prefix, unit, search; 24 tall, `bg_input`),
  `Select`, `SegmentedControl` (text and icon), `Tabs`, checkbox/radio if egui's can't be styled to match,
  `Tooltip` with shortcut key (`ShortcutKey`), `Toast` (info, success, error, with an action), `EmptyState`,
  `Popover`, `ColorChip`/`ColorField`. Keep the existing signatures (other agents use them now).
- Restyle `icons::icon_button` (35 call sites, today 36 px) to the kit's 24/32 sizes without breaking callers.
- **Theme toggle** (light/dark, the moon/sun icon in Home's top bar and the app menu): a user preference saved
  outside the project (e.g. `~/.config/frankencanvas/prefs.json` via `prefs.rs`), applied at startup, and
  `FRANKENCANVAS_THEME=light|dark` to force it. MCP parity: the live `view_set` gets a `theme` field (fc-core
  `remote.rs` + fc-mcp tool + app `remote.rs`) with tests. Expose `pub fn toggle_theme(app, ctx)` for the top bar
  and Home agents to call (they will wire the button; until then they call a stub).
- E-02 skeleton first paint and reduced motion, E-03 states (offline banner, error toast with Retry, upload error),
  E-05 compact window rules (≤1024 px wide: mode switcher icon-only, panels as sheets): build the shared pieces
  (toast, banner, a `is_compact(ctx)` helper) and wire what lives in your files; list the rest as requests.

### topbar · top bar, breadcrumb, mode switcher, share
Owns `topbar.rs`, `breadcrumb.rs`, new `share.rs`, `canvas/view_menu.rs`, and may add your `BINDINGS` to
`shortcuts.rs` (one line).
- `TopBar/draft/short` and `/truncated` (`rvlkR.png`, D-02, D-07): app logo menu (Home, New project, Import,
  Undo/Redo, theme toggle, keyboard shortcuts), left-panel toggle, ModeSwitcher (Draft active; Design and Motion
  disabled with a "Soon" badge per E-01, tooltip says why), breadcrumb (project / board / sub-board, truncated with
  "…" per D-07, back/forward), AvatarStack of the project's people, notifications bell (opens the reminders list if
  that exists, else disabled), primary **Share** button (D-11: the modal shows what works locally, e.g. copy the
  board's deep link and the MCP config snippet; roles and public links are "Soon"), present (disabled, Soon), zoom
  menu (100 % ▾: zoom in/out/fit/100 %, minimap toggle, through the existing view commands), right-panel toggle.
- D-13 panels hidden: Ctrl+\ hides both panels and the top bar's panel chrome; a small "show UI" button brings them
  back (coordinate the floating toolbar with the toolbar agent through `app.show_projects`/`show_inspector`, which
  exist). Panel visibility is already in `view_set` (live).
- E-05 compact: the mode switcher goes icon-only under ~1100 px.

### toolbar · canvas toolbar, flyouts, ghost placement, zoom, minimap, draw bar
Owns `toolbar.rs`, `tool.rs`, `canvas/minimap.rs`, `canvas/create.rs` (ghost preview only), `canvas/draw_mode.rs`
(its bar), `canvas/scrollbars.rs`.
- `Toolbar/Draft/closed` and `/open` (`rvlkR.png`, D-02, D-05): 32 px tool buttons (`widgets::tool_button`), groups
  as in the pen (select, hand | note, heading, to-do, link, image, column/wall, board, line, comment, ... | More ▾
  flyout with every other kind, as in D-05), the active tool in accent. Keep `tool::TOOLS` as the one table; map
  the pen's buttons onto existing tools and `cards::ADD_ENTRIES`; a pen button whose kind doesn't exist (design
  space) is shown disabled with "Soon" or left out, your call, say which.
- D-05 click-to-place: the ghost preview follows the pointer with the hint pill "Click to place · Esc to cancel".
- `CanvasZoom` + `Minimap` bottom-right (D-02): zoom pill `− 100% +`, fit, minimap toggle; minimap card above it.
- D-08 draw mode: the canvas dims and `Toolbar/DraftDrawing` replaces the toolbar (pencil, highlighter, erasers,
  colour, width, magnet, undo, Discard, Save), wired to what draw mode already does.
- D-13: when panels are hidden the toolbar and zoom stay; check they don't overlap anything.

### leftpanel · boards tree and Unsorted tray
Owns `projects.rs`, `organise/tray.rs`, `organise/favourites.rs` (UI only).
- `LeftPanel/Draft/boards` and `/unsorted` (`rvlkR.png`, D-07): header with the project name and tabs (Boards,
  Unsorted with a count), `TreeRow` levels 0–4 (28 px rows, indent, caret, board/folder icon, hover actions, selected
  in `accent_subtle`, renaming inline, hidden/locked states if they apply), search, "+" new board, Templates and
  Trash entries at the bottom if the pen has them. Keep every existing behaviour (drag to nest, drop cards on rows,
  context menu, rename, delete to trash) and its Commands.
- The Unsorted tray (DR7.3) moves into the left panel's Unsorted tab (`UnsortedItem` rows, drag out to the canvas),
  replacing the floating tray island if the pen has no floating version. Say what you did with the floating one.

### rightpanel · inspector, format bar, context menus
Owns `inspector.rs`, `boards/settings.rs` (UI), `canvas/format_bar.rs`, `canvas/menu.rs`, `canvas/selection_menu.rs`,
`canvas/arrange_menu.rs`, `canvas/image_menu.rs`.
- `RightPanel/Draft/none` (D-02: the board's name, kind and item count; Background colour field; Grid: show grid,
  snap to grid, size; View: minimap, lock editing), `/note` (D-03: note colour swatches, labels, reactions),
  `/multiple` (D-04: align, distribute, layout, connect, through the existing arrange Commands), `/design-space`
  (D-06: out of scope unless the item exists). Every control emits the Commands the inspector already uses; a
  control the pen has but the model doesn't (lock editing?) is a new Command + tool + test, or "Soon", your call.
  Per-kind Content still comes from each card's `inspector` hook.
- D-03 floating format bar (`TextFormatBar/closed`/`open`) and the block-style dropdown, D-04 context menu
  (`ContextMenu` in `V2wCs5.png`), with `widgets::menu_row`.

### home · Home screen and Ctrl+K search
Owns `dashboard/` (all files), `resume.rs`, `search/panel.rs`, `search/mod.rs` (UI parts), `templates/library.rs`
UI if the new-project modal needs it.
- Home takes the whole window (`dashboard::covers_window` returns true while Home is open; `show_home` draws it): 
  `HomeTopBar` (logo, search field "Search projects (Ctrl+K)", **New project**, theme toggle, bell, avatar),
  `HomeSidebar` (Recent, All projects, Shared with me (Soon), Templates, Trash, Favourites, Settings, Help),
  H-01 empty state with 3 templates, H-02 recents grid (`ProjectCard`: thumbnail of the root board, status,
  collaborators, "Edited …", hover "…" menu), H-03 list view with status filter, H-04 project menu (Open, Rename,
  Duplicate, Change status, Favourite, Remove from recents, Move to trash; Open in Design and Share are Soon),
  H-05 new project modal (name, description, empty or from a template; Create opens D-01).
- D-01 new project: empty root board "Start your idea" with template suggestions (the canvas empty state: coordinate
  through `templates`/`canvas` hooks you own or list as a request).
- H-06 and D-12 Ctrl+K search: grouped results (projects, boards, items), type filters, scope, highlighted matches,
  per the PNGs, on top of the existing search index.
- Should the app start on Home or on the last board? Today it resumes the last board; keep that, Home is one click
  (logo menu / Ctrl+Shift+H).

### cards · everything drawn on the canvas
Owns `canvas/cards/**`, `canvas/paint.rs`, `canvas/grid.rs`, `canvas/links.rs`, `canvas/connectors.rs`,
`canvas/overlays.rs`, `canvas/handles.rs`, `canvas/select.rs`, `canvas/rich_card.rs`, `canvas/lock_badge.rs`,
`canvas/media_controls.rs`, `canvas/editor.rs`, `richtext/look.rs`, `richtext/layout.rs` (colours only),
`fc-core/src/color/palette.rs` (only if a card colour must change for dark mode; say why).
- Restyle every card after `kLotG.png` (04 · Componentes Draft) and D-02: Note (default, pastel, solid, footer;
  hover/selected/editing), Heading, Document (page), Link (image, no image, loading, failed per E-03), Image (plain,
  caption), ImageStack (count badge), File, Video, Audio, Map, Font, Swatch (classic, spec, chip), To-do and
  TaskRow, chips (Label, Reaction, Due default/soon/overdue/done, Assignee), Table, Kanban and Ticket, Board card
  (default, hover, selected, drop target), Comment and CommentPin, Wall (default, themed, collapsed, selected),
  Column (drop target "Drag cards here"), ZoneFrame, Connector (straight/curve, arrow/plain/both, label, dashed),
  SelectionOverlay (single, multiple), the dot grid.
- Skeleton first paint for media (E-02, no shimmer under reduced motion) and the failed states (E-03).
- Dark mode on the canvas: chrome-coloured cards (white notes, card borders, shadows) follow the theme; user
  content colours stay. Check the dark draft screens' intent in `01-fundamentos-oscuro.png`.
- Performance: cards are the hot path (hundreds per frame). No new per-card allocation or text layout outside the
  existing caches; keep culling and LOD. Check a heavy board in a dev build at least (bench in `canvas/bench.rs`).

### sweep · every other screen and modal, in both themes
Owns `reminders.rs`, `my_tasks.rs`, `calendar.rs`, `task_fields.rs`, `trash.rs`, `versions/**`, `templates/` (except
what home uses: coordinate in your report), `page_editor.rs`, `image_viewer/**`, `swatch_font/**`, `boards/` (except
`settings.rs`), `organise/` (except `tray.rs`, `favourites.rs`), `clipboard/**`, `web.rs`, `import.rs` (drop overlay
and upload UI), `story.rs`, `search/find.rs`, `search/describe.rs`, `search/mark.rs`, `richtext/popup.rs`,
`richtext/editor.rs`, `richtext/emoji.rs`, `demo.rs`.
- Make every window, modal, popover and list in these files use the kit: `widgets::modal_frame`/`menu_frame`,
  kit buttons (one Primary per view), inputs, menu rows, section headers, 4 px spacing, tokens instead of colour
  literals, and check each one in light **and** dark. Fix text that overflows or is badly fitted (owner feedback).
- E-03: the upload error with Retry and the failed link state where they live in your files (`import.rs`, `web.rs`).
- Look at each screen you change in the running app; list the ones you could not open.
