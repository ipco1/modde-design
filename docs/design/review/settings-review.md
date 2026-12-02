# Settings window review (Frankencanvas → Modde Design)

Date: 2026-12-02 · Build: `target\debug\frankencanvas.exe` (Version 0.1.2) on Windows 11, 1920 × 1080 at 100 % ·
Test project: a throwaway folder in `%TEMP%` (deleted afterwards) · Reference: `kiroween thing.pen`, frame
`50 · Settings` (`x4w1M`) and `docs/design/settings-account-collab.md` part 1.

Captures are in [`review/settings/`](settings/). Each app capture is `NN-<screen>-<state>.png`; the matching Pencil
render is `NN-<screen>-pen.png` (rendered at 1×; section renders include a 48 px shadow margin on the sides and 36 px
on top).

## 1. Summary

**Works:** the window opens maximized with its title bar. Settings opens from all three ways in (Ctrl+, · app menu ›
Settings… · canvas right-click › Preferences…) and closes with Esc and with a click on the dimmed board. The window is
880 × 620 with a 48 px header and a 216 px list. Light, Dark and System themes change the whole app, including the
native title bar, and System follows Windows (dark here). The colour tokens match the pen exactly: window #FFFFFF /
#383838, list #FFFFFF / #2C2C2C, selected item #E5E5E5 / #4A4A4A, scrim #939393 over #F5F5F5. Every switch and select
writes to `prefs.json` at once. Theme and interface scale survive a restart. The undo/redo switch shows and hides the
board's corner buttons. Help › About opens Settings on About.

**Broken:** the **X in the header does nothing** (no hover, no close). **Clicks fall through** menus and Settings
controls onto the board and select board items. **Interface scale also scales the board**, although the row says "The
board keeps its own zoom". At 110 %, part of the scale control can't be clicked.

**Off the pen:** the type is 13 px where the pen uses 12 px Medium, rows are 11 px taller, and the nav and content
rhythm drift by ~40–60 px by the bottom. Menus are light with a grey hover, where the pen has dark menus with a blue
hover. The Preferences submenu is missing five of its items.

**Not run:** About's What's new / Help and documentation / Licences / Report… were **not clicked**, because the default
browser (Edge) could not be checked or its tabs closed without access, which wasn't granted. The URLs they would open
are listed in §3.

| Severity | Count |
|:--|--:|
| bug | 6 |
| mismatch | 8 |
| polish | 6 |
| **total** | **20** |

## 2. Issues

Positions are px inside the 880 × 620 Settings window (origin at its top-left corner) unless the row says "screen".

| # | Screen | Pen id | Capture file | What the pen shows | What the app shows | Severity | Suggested fix |
|--:|:--|:--|:--|:--|:--|:--|:--|
| 1 | Header · Close | `WbZus` (Header › Close, 32 × 32 at x 840, y 8) | `03-way-out-x-hover-does-not-close.png` | The X closes the window and has a hover background | Clicking the X (tried 3 times, dead centre at x 856, y 25) does nothing: there's no hover fill and the window stays open. Esc and a click on the board do close it | bug | `settings/mod.rs:198–209`: the icon button lives in a `new_child` over a header that was allocated with `Sense::hover()`, and something drawn later probably wins the hit test. Give the close button a fixed `Id`, check `ui.ctx().debug_on_hover`, and add a `shell_tests` case that clicks the close rect and expects `is_open == false` |
| 2 | App menu, Settings controls | `S3qiOV` (state), `GC1vh` | `15-app-menu-theme-dark-clickthrough.png`, `05-appearance-scale-125-clickthrough-selects-card.png` | A click on a menu item or a Settings control acts only on that item | (a) Preferences › Theme › Dark (and later › Light) switched the theme **and** selected the Mood card under the menu (handles visible). (b) In Settings at 110 %, a click on "125 %" did nothing and selected the "Act II · The cellar" card behind the modal | bug | Gate the canvas's pointer handling on the topmost layer: skip it while `ctx.is_pointer_over_area()` / `ctx.layer_id_at(pos)` isn't the canvas layer, and skip it entirely while `settings::is_open` |
| 3 | Settings over the board | `rfJ8A` | `05-appearance-reduce-motion-open.png`, `04-general-open-on-start-open.png`, `18-persistence-before-quit-dark-110.png` | Nothing of the board shows above the scrim | The selected card's handles (blue rings; green in dark) are painted **above** the scrim and next to open selects | bug | Paint canvas selection handles in the canvas layer (below the modal backdrop), or hide them while a modal is open |
| 4 | Appearance › Interface scale | `GC1vh` ("The board keeps its own zoom.") | `05-appearance-scale-90.png`, `05-appearance-scale-110.png` | Only panels, menus and text change size; the board keeps its zoom | The board scales with the UI: Mood card left edge to "The cellar" right edge is 983 px at 100 %, 886 px at 90 % (×0.90) and the card tiles are ×1.10 at 110 %. The zoom field still reads 176 % | bug | Divide the canvas transform by `pixels_per_point` (or keep the canvas in physical pixels) so its on-screen size depends only on board zoom, or change the description if scaling the board is intended |
| 5 | Appearance › Interface scale | `GC1vh` (segmented 214 × 28) | `05-appearance-scale-125-click-missed-still-110.png` | Each segment is clickable over its full width | At 110 %, the right half of "125 %" (screen x ≈ 1378) has no hover and doesn't respond; its left edge (screen x ≈ 1362) works. At 100 % all four work | bug | Build each segment's hit rect from the same scaled rect it's painted in (don't cache it from the previous `pixels_per_point`); add a test that clicks each segment's centre at 0.9/1.1/1.25 |
| 6 | Board at 125 % | — | `05-appearance-scale-125-clickthrough-selects-card.png` | No scrollbars on the board | At 125 % a vertical scrollbar shows on the right screen edge (x ≈ 1912) and a horizontal one at the bottom (y ≈ 1024); the minimap panel is clipped at the bottom right | bug | The board's root `ScrollArea`/panel overflows when the side panels grow. Disable scrolling there, or size the canvas to the remaining rect after scaling |
| 7 | All sections · type | `WbZus`, `GC1vh`, `FvXt8` | `01-settings-ctrlcomma-general.png` vs `04-general-pen.png` | Row titles and list labels: Inter **12 px Medium (500)**; selected list label 600 | 13 px and visually Regular. "Open on start" is 85 px wide vs 79 px; "Keyboard shortcuts" is 122 px vs 113 px | mismatch | `settings/rows.rs:51` and `:77`: `medium(13.0)` → `medium(theme::UI_SM)` (12) and `semibold(12.0)` when selected. Also check that the Medium face is loaded: the glyphs render at Regular weight |
| 8 | General (and every row list) | `WbZus` | `01-settings-ctrlcomma-general.png` | Row 57 px (12 + title 16 + 2 + description 14 + 12 + 1 divider), section header 42 px (20 top, 4 bottom). The last divider sits at y 508 | Rows are 68 px (title y 129 → next title y 197) and section headers ~44 px. The last divider sits at y 570 (+62 px). On General everything still fits, but the longer pen pages (Canvas 9 rows, Agent 720 px) will scroll sooner | mismatch | `rows.rs` `ROW_PADDING_Y` is 12, so the extra height is egui `item_spacing` between title and description (set it to 2 px inside the row) plus the 13 px line height. Measure again after fixing #7 |
| 9 | Section list | `WbZus` (Nav) | `01-settings-ctrlcomma-general.png` | Group label 30 px (12 top, 4 bottom), items 28 px with a 2 px gap. "Account" at y 69 (−49 header = 20), "About" at y 491 | "Account" at y 83, "Sign in" at y 114 (pen 95), "About" at y 539 (pen 491): each group label block is ~6 px taller (41 vs 35 px from item to item) | mismatch | Group label: padding 12/8/4/8 and 11 px Medium, with no extra `add_space` before the group. Item pitch of 30 is already right |
| 10 | General › Open on start | `WbZus`, spec §1 table | `04-general-open-on-start-open.png` | Spec: "the last board, Home, a new board" | Only **The last board** and **Home** | mismatch | Add "A new board" (`opens_on_start: "new_board"`) |
| 11 | App menu (all levels) | `Zn6xX`, `GIOVn`, `iyM71`, `S3qiOV` | `15-app-menu-open.png`, `15-app-menu-theme.png` vs `15-app-menu-preferences-state-pen.png` | Dark menus (#1F1F1F-ish) with white text in the light theme too; the hovered/open row is **blue #0070D6** with white text; rows 24 px; labels 16 px from the menu edge | Menus follow the theme (white in light); the hovered row is light grey; rows are 28 px; labels start at x 49 (8 px further in, the check column is reserved even in the main menu, where nothing is checked) | mismatch | Use a fixed dark menu style (Adobe-like, as in the pen) with the accent hover. Reserve the check column only in menus that have checkable items. Row height 24 |
| 12 | App menu › Quit | `Zn6xX` | `15-app-menu-open.png` | "Quit  Ctrl+Q" | "Quit" with no shortcut (and Ctrl+Q wasn't tested) | mismatch | Bind Ctrl+Q to Quit and show it |
| 13 | App menu › Preferences | `GIOVn`, spec §1 "Two ways in" | `15-app-menu-preferences.png` vs `15-app-menu-preferences-pen.png` | Snap to grid ✓ · Snap to other items ✓ · Keep the tool after use · Double-click adds a note ✓ · — · Show undo and redo buttons ✓ · Reduce motion · — · Theme › · Nudge amount › · — · Keyboard shortcuts… ? · Settings… Ctrl+, | Only Show undo and redo buttons · Reduce motion · Theme › · Keyboard shortcuts… · Settings…. The four canvas toggles and Nudge amount › are missing (they come with the Canvas section, see §4) | mismatch | Add them with the Canvas prefs. Also decide how the menu's "Reduce motion" checkbox maps onto the 3-way select (Follow the system / On / Off); today the check only shows On |
| 14 | About › header | `FvXt8` | `13-about.png` vs `13-about-pen.png` | "Frankencanvas", a blue (#0070D6) 56 px tile with a white "F"; Licences: "Frankencanvas is AGPL-3.0…" | "Modde Design", a black tile with a white diamond outline (white tile in dark); Licences: "Modde Design is AGPL-3.0…" | mismatch (pen is out of date) | The app follows the planned rename. Update `FvXt8` and the dark frames to the new name and logo (or confirm the black logo tile is wanted: the pen's tile uses the accent colour) |
| 15 | Account · tooltips | `v3G8Ww` | `14-account-tooltip-signin.png` | — | The "Sign in" tooltip ("Accounts need a Modde Design server, which isn't available yet.") runs past the Settings window's right edge onto the board. It also uses a straight apostrophe | polish | Clamp tooltips to the modal's rect (or anchor them right-aligned). Use the typographic ’ to match the pen's copy |
| 16 | General › Projects folder › Change… | — | `04-general-change-folder-dialog.png` | — | The "Projects folder" picker opens at the screen's top-left (0, 0, 960 × 540), not over the app | polish | Pass the main window as the parent (`rfd::FileDialog::set_parent`) so Windows centres it on the app |
| 17 | Account | `v3G8Ww` | `14-account.png` vs `14-account-pen.png` | "Create an account" secondary and "Sign in" primary (blue), 32 px tall | Both disabled (expected without a server), with very light grey labels (darkest label pixel #D0D0D0 on #FFFFFF, about 1.5:1). The block sits 6 px higher than the pen | polish | Disabled controls are exempt from 4.5:1, but the reason only shows on hover. Add a one-line note under the buttons ("Accounts need a Modde Design server…") so keyboard and touch users see it too |
| 18 | Appearance (dark) | `G7o8PW` | `16-dark-appearance.png` vs `16-dark-appearance-pen.png` | Dark: the segmented track and the Reduce-motion select have no visible fill or border. The segmented control is 214 px wide | Dark: both get a lighter #444 fill and a border. The segmented control is 202 px wide in both themes; its labels are 13 px | polish | Pick one: either the pen's flat dark controls or the app's filled ones. Update the loser. Width 214 (4 × 53.5) |
| 19 | Canvas right-click menu | — | `02-way-in-canvas-context-menu.png` | — | "Preferences…" is item ~38 of a menu taller than the screen. The menu is pushed to y ≈ 20 and its last items touch the screen's bottom edge | polish | Group the "New …" items into a submenu, or move Background / Board settings / Templates / Preferences to the top |
| 20 | Theme cards · System | `GC1vh` (ThemeCard system) | `05-appearance-light.png` | The accent chip is cut by the light/dark seam (same in the pen) | Same; there's also a 2 px sliver of a third tile at the card's right edge (x ≈ 783) | polish | Clip the preview contents to the card's rect minus its 1 px border; consider moving the chip so the seam doesn't cut it |

## 3. Behaviour checks

| Step | Check | Result | What happened |
|:--|:--|:--|:--|
| 0 | Opens maximized with the title bar | pass | 1920 × 1032 client, `IsZoomed`, native title bar kept (`00-launch-maximized.png`) |
| 1 | Ctrl+, | pass | Opens on General over the dimmed board (`01-settings-ctrlcomma-general.png`). Scrim #939393 = pen S-01 |
| 1 | App menu › Settings… | pass | `02-way-in-app-menu-settings.png` (opened on the last section used, About) |
| 1 | Right-click canvas › Preferences… | pass | `02-way-in-context-preferences-opens-about.png`, see #19 for the menu's length |
| 2 | Esc closes | pass | |
| 2 | X closes | **fail** | #1 |
| 2 | Click on the dimmed board closes | pass | It didn't reach the board (no selection) |
| 3 | Every section opens | pass | 11 pages captured, `04`–`14` |
| 3 | Hover / selected look in the list | pass | Hover #F2F2F2, selected #E5E5E5 + semibold (`04-general-nav-hover-canvas.png`). Phosphor regular icons, no emoji |
| 3 | Group titles | pass (text) / mismatch (spacing) | Account · App · Connections · Help, in the pen's order; spacing #9 |
| 4 | Open on start select | pass | Opens (`04-general-open-on-start-open.png`); Home saved `"home"`, back to `"last_board"`. Missing option: #10 |
| 4 | Restore zoom and position | pass | Writes `restores_board_view` false/true |
| 4 | Show in folder | pass | Explorer opened on the project folder (`04-general-show-in-folder-explorer.png`) and was closed |
| 4 | Change… then Cancel | pass | Folder unchanged; dialog position #16 |
| 4 | Autosave pill | pass | Status only, nothing happens on click (as designed) |
| 4 | Check for updates automatically | pass | Writes `checks_for_updates` |
| 4 | Check now | pass | "Checking…" with the button disabled for <0.5 s (`04-general-check-now-checking.jpg`), then "You have the latest version." |
| 5 | Dark / Light / System | pass | The whole app and title bar change. System followed Windows (dark) and saved `theme_follows_system: true` |
| 5 | Scale 90 / 110 / 125 / 100 | partial | Window scales exactly (792, 968, 1100 px wide) with no clipping or overflow inside it. Fails: board scales too (#4), segment hit area (#5), click-through (#2), scrollbars at 125 % (#6) |
| 5 | Reduce motion select | pass | Opens (`05-appearance-reduce-motion-open.png`); On, Off, Follow the system each saved |
| 5 | Show undo and redo buttons | pass | Off hides both corner buttons (`05-undo-redo-off-board.png`); on brings them back (`05-undo-redo-on-board.png`) |
| 6 | About page | pass (layout) | `13-about.png`; branding #14 |
| 6 | What's new / Help and documentation / Licences / Report… | **not run** | No access to Edge, the default browser, so I couldn't verify the opened page or close the tab. From `settings/about.rs` they open `…/kiroween1/releases`, `…/kiroween1#readme`, `…/kiroween1/blob/main/LICENSE`, and Report… shows the project folder and opens `…/kiroween1/issues/new?title=Problem%3A%20&body=…` (body: what happened / what you expected / version, OS / attach crash.log) |
| 7 | Account page and tooltips | pass | Both disabled buttons show "Accounts need a Modde Design server, which isn't available yet." (`14-account-tooltip-create.png`, `14-account-tooltip-signin.png`); overflow #15 |
| 8 | App menu hovers | pass | New, Open recent, View, Preferences, Preferences › Theme, Help (`15-app-menu-*.png`); look #11–#13 |
| 8 | Preferences › Theme › Dark, › Light | pass / **bug** | Theme changes, but the click also selects the card under it (#2) |
| 8 | Help › About Modde Design | pass | Opens Settings on About (`15-app-menu-help-about-opens-settings.png`) |
| 9 | Dark General / Appearance / About | pass (colours) | Same tokens as `jQdaP` (#383838 / #2C2C2C / #4A4A4A); type and spacing as #7–#9 (`16-dark-*.png`) |
| 10 | Dark + 110 % survive Quit and relaunch | pass | `18-persistence-after-relaunch*.png`; prefs had `"theme": "dark"`, `"interface_scale": 1.1`. Settings reopens on General after a restart |
| end | Reset to Light, 100 %, Follow the system, undo/redo on, Quit | pass | `prefs.json` restored (there was none before the test, so it was deleted) and the test project removed |

## 4. Not built yet

These pages are placeholders today; the pen has full designs for them.

| Section | Pen id | App today | Pen has |
|:--|:--|:--|:--|
| Canvas | `uKJ4t` | `06-canvas.png`: **New boards** › Show the dot grid (switch, **off**; pen: on) · Start zoom as **radios 100 % / 50 % / 200 %** (pen: a select, "Fit the content") | New boards: dot grid, Start zoom (select), Show the minimap · **Editing**: Snap to grid, Snap to other items, Double-click adds a note, Keep the tool after use, Nudge (two fields: 1 px / 10 px) |
| Media | `dEbRK` | `07-media.png`: empty | Playback: Videos playing at once (6), Play GIFs (Always), Video sound (Muted until clicked) · Tools on this computer: ffmpeg (Found · Locate…), pdftoppm (Not found · How to install) · Import: Images on import (Keep the original) |
| Keyboard shortcuts | `QLbyW` | `08-keyboard-shortcuts.png`: one row, "Every shortcut · Turn a shortcut off in the list" with "Open the list" | Search, preset "After Effects (default)", Restore defaults; grouped Tools / Edit / View with key caps; states in `U99RDL`: recording, conflict, search, no match, restore confirmation |
| Notifications | `xK3Sb` | `09-notifications.png`: empty | In the app (Task reminders, Agent finished, Comments and mentions, Play a sound) · On this computer (Desktop notifications, Send a test) · Email (disabled until signed in, Daily summary) |
| Language and region | `O1xF8` | `10-language-region.png`: only "24 hour clock · 21:30 instead of 9:30 PM" (switch) | Interface language (English), Date format, Time format as a 24 hour / 12 hour segmented control, First day of the week, Time zone (follows this computer) |
| Agent and MCP | `m8tAC` (880 × 720) | `11-agent-mcp.png`: empty | Server for agents (Running · Stop), Access (Let agents edit, Ask before an agent deletes, Show the agent's cursor), connected clients (Connected / Idle / Error with Disconnect, Forget, Retry), Copy config with the JSON. State: server stopped |
| Storage | `Gy3sM` | `12-storage.png`: empty | Usage meter by kind (Media, Cache and thumbnails, Fonts, Other), Clear cache, Empty the trash after (30 days), Empty trash (confirm), Project folder (Open folder). States: empty-trash confirm, disk almost full and toast |
| App menu › Preferences | `GIOVn` | see #13 | The four canvas toggles and Nudge amount › |

Also noted: the empty pages show no "Coming soon" line. A short note (e.g. "These settings are on the way.") would read
less like a bug than a blank pane.

## 5. Ideas not in the pen (my own suggestions)

- **Keyboard use** (not tested in this pass): Tab / Shift+Tab through the list and rows, arrow keys in the list, and
  Space/Enter on switches would make the window usable without a mouse. Esc should close an open select first and
  the window second.
- **A search field** at the top of the list ("Search settings"). There will be ~60 rows once every section exists.
- **Remember the last section across restarts.** Today it's remembered only within a session.
- **Live scale preview:** a 1 s "Keep this size? 10 s" revert banner after picking 125 %, so a scale that hides the
  control (at small screens) can't lock people out.
- **Disabled-reason text inline** instead of only in tooltips (Account, and later Email notifications).
- **"Reset this section"** link at the bottom of each section, mirroring Restore defaults in Keyboard shortcuts.
- **Path display:** the Projects folder path could middle-truncate (`C:\Users\…\fc-review`) with the full path in a
  tooltip, so long paths don't push the buttons.
- **Check now feedback:** the "Checking…" state lasts under half a second. Hold it for ~600 ms so people see that
  something happened.

## 5. Fixes (2026-12-02, Linux)

What changed for each issue in §2. "Not reproduced" means a headless test drives the same clicks through a whole app
frame (`settings/app_tests.rs`) and they work on Linux; the fix makes the path sturdier, and the issue needs a new
look on Windows with a real mouse.

| # | Status | What changed |
|--:|:--|:--|
| 1 | not reproduced; hardened | The X is drawn last in the window (`settings/mod.rs` `close_button`), so nothing in the window can sit over it in egui's hit test. Tests click it at 90, 100, 110 and 125 %. |
| 2 | not reproduced; hardened | The board ignores any press that starts over something on top of it (a menu, a window, a modal's backdrop), also when that thing closes during the press or egui runs the frame twice (`canvas/pointer.rs` `note_press`). Drops from the tray and the toolbar still land. Tests: Preferences › Theme › Dark over a card, scale segments over a card. |
| 3 | not a bug | Pixel check of `05-appearance-reduce-motion-open.png`: the rings are `#004380`, the accent `#0070D6` under the 40 % scrim, so they are under it. They show because #2 had selected the card. |
| 4 | text changed; owner's call | egui scales the whole window, the board too. The row now says so ("Size of panels, menus, text and the board."). Keeping the board's size needs the canvas to divide its zoom by the scale: say if you want that. |
| 5 | not reproduced; tested | A click on the right part of every segment changes the scale at 90, 100, 110 and 125 %. |
| 6 | explained | The bars are the board's own scrollbars (`canvas/scrollbars.rs`): at 125 % the board scales (#4) and runs past the view. |
| 7 | fixed | Row labels and list labels are 12 px Medium, the selected list label 12 px SemiBold (`settings/rows.rs`). |
| 8 | fixed | Rows are laid out by hand: 12 + 16 + 2 + 14 + 12 + 1 = 57 px with a description, 41 without (test `a_row_is_as_tall_as_the_pen_draws_it`). |
| 9 | fixed | A group title is one 30 px block (12 above, 4 below an 11 px label); items 28 px, 2 px apart. |
| 10 | fixed | Open on start offers "A new board": an empty board in the project opened last, made with the canvas's `board_create` (`resume.rs`, test). `prefs_set` `opens_on_start: "new_board"`. |
| 11 | fixed for the app menu and the canvas menu | Dark menus in both themes (pen `overlay/*` tokens in `theme.rs`, `widgets/overlay.rs`): radius 12, 8 px padding, 24 px rows, 11 px Medium, accent hover, no icons, a check column only in menus with checkable rows. Submenus follow. Other menus (Home, breadcrumb, Motion, popovers) keep the old look until 07c reaches them. |
| 12 | fixed | Ctrl+Q quits (the window closes and saves) and the menu row shows it. |
| 13 | partly | Preferences › now has Snap to grid (the open board's setting) and Double-click adds a note. Snap to other items, Keep the tool after use and Nudge amount › wait for the Canvas preferences. The Reduce motion check shows whether motion is reduced now; picking it sets On or Off. |
| 14 | pen out of date | The pen's About still says Frankencanvas with an "F" tile. Not changed in the pen (owner's frames). |
| 15 | fixed | The Account tooltips are gone; the reason is a line under the buttons, with a typographic ’. |
| 16 | open | The folder picker still opens at the screen's corner on Windows: the click handler has no window handle to pass to `rfd`. |
| 17 | fixed | Same line as #15, readable without hovering. |
| 18 | open; owner's call | The app keeps its filled dark controls; the pen's flat ones and the 214 px width are not applied. |
| 19 | fixed | The empty-canvas menu follows `menus-and-bars.md`: Paste, Paste special ›, Add › (every New … entry and the upload placeholder), Select all, View ›, Board background ›, Present ›, Link a design space…, Board settings…, Templates…, then export. Preferences moved to the app menu. |
| 20 | fixed | The System card is one miniature, light on the left of the seam and dark on the right, so no third tile peeks out. |
