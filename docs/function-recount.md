# What is left in the function lists (recount of 2026-12-02)

Read-only recount of the three function lists against the code on `main` (`79974b1`), by five agents reading code
(nothing built or run, so "built" means the code exists, not that a person used it). The lists are reference, not
the plan (`docs/ROADMAP.md`); this file says what is still unbuilt in them.

**Recount at `ab77cc0` + `draft/local` (uncommitted merge) + `design/web-8` (branch, not in `main`), 2026-12-03,
two read-only agents, nothing built or run:** Motion unchanged (94 / 9 / 0 / 0 of 103, not re-read). Design 278 /
92 / 112 / 3 server / 8 n/a of 493 (A–E 159 / 48 / 59 / 3 / 2; F–K 119 / 44 / 53 / 0 / 6 n/a; 22 server inside
partial and missing): 18 rows Built (C12.1, D7.4, D9.2, D9.5, E12.1, H2.3, I3.7, K1.4, G9.1, G9.5, G9.6, H7.1,
I6.1, I6.3, I6.7, I6.8, I6.10, I7.2), 11 Missing → Partial (G3.4, G10.3, H2.9, I7.4, K3.3, I6.4, I6.6, I6.9, I7.1,
G9.8, G9.9); claims kept Partial: I3.12 (now server-bound), I7.3, B5.1, K2.3. Of the 49 in-scope web rows, 31 stay
Partial (18 of them ◐), 0 Missing. Judgment calls: D7.4, D9.2, K3.3, I6.4, I6.6, I6.9. Draft 377 / 10 / 1 / 52 of
440: DR2.3.5, DR15.2, DR14.3.4 Built; DR5.5.6, DR15.1 Partial; still open DR2.2.6, DR2.3.4, DR5.8.1, DR5.8.3,
DR5.17.2, DR12.3, DR13.3, DR18 (partial), DR4.1.3 (missing, owner decision). The `7c64e5d` Draft row list did not
exist, so its old column was rebuilt from older tables. Settings 57 / 2 / 0 / 1 (interface language Built). Account
and Collaboration unchanged.

**Recount at `7c64e5d` (2026-12-03, after the 16 Design tracks), two read-only agents, nothing built or run:**
Motion 94 / 9 / 0 / 0 of 103 (unchanged). Design 260 built, 89 partial, 133 missing, 3 server, 8 n/a of 493
(A–E 154 / 53 / 59 / 3 / 2 of 271; F–K 106 / 36 / 74 / 6 n/a of 222, 21 server inside partial and missing).
Draft unchanged (373 / ~10 / ~5 / 52). Settings and Account unchanged. Collaboration 11 / 5 / 1 / 19 of 36
(comments panel Missing → Built, `@` mentions Partial → Built, named versions Partial → server). J shortcuts
86 same / 15 other / 77 none of 178. Judgment calls that could stay Partial: D1.1, D2.1, D2.3, E3.3, B8.3, K2.3.

| Area | List | Built | Partial | Missing | Needs a server |
|:--|:--|--:|--:|--:|--:|
| Motion | P0 of `motion-funciones.md` (MO1–MO28) | 94 of 103 | 9 | 0 | 0 |
| Design | `design-funciones.md`, parts A–K (493 rows, 8 n/a) | 225 | 119 | 141 | 23 (inside partial and missing) |
| Draft | open lines of `TODO.md` §0.4, §1, DR1–DR18 (154; 286 more are ticked) | 87 built, not ticked | 10 | 5 local | 52 (+6 DR19) |
| Settings | `docs/design/settings-account-collab.md` part 1 (60 rows) | 55 | 4 | 0 | 1 |
| Account | same file, part 2 (39 rows) | 1 | 5 | 1 | 32 |
| Collaboration | same file, part 3 (36 rows) | 9 | 7 | 2 | 18 |

All rows recounted on 2026-12-03 against `82cb769` by read-only agents (nothing built or run; no person used it).
The part sections below are older (Motion `889d398`, Design and Draft `79974b1`) except "Motion P0 recount at
`82cb769`". Design: of the 260 rows still partial or missing, `docs/design/web-cut.md` parks 154 (A–E 98, F–K 56);
J shortcuts 72 same key, 19 other key, 87 none of 178. Draft: local missing P0 is only DR4.1.3 (owner decision);
merge `1c20353` dropped track I's second OS windows, Linux/macOS `fc://` registration and second-launch handoff
(DR2.2.6, DR2.3.4, DR2.3.5 back to partial). Settings has no earlier count.

Older notes (2026-12-02): Mood board: local missing P0 13, P1 14, P2 7. Design shortcuts: 61 of 178 bound like Figma, 17 under another key.
Motion shortcuts: 71 of 122 After Effects commands bound; 69 of those 71 can be rebound in Settings › Keyboard
shortcuts (`*` and the Space-hold hand are hard-wired).

## Motion P0 recount at `82cb769` (2026-12-03, after the six-track finish)

Two read-only agents, same rules as the parts below, nothing built or run, no person has used it (MOP1 pending).
MO1–MO13: 67 built, 2 partial, 0 missing of 69. MO14–MO28: 27 built, 7 partial, 0 missing of 34. Appendix A: 97 of
122 After Effects commands bound, 96 rebindable. The part tables below are the `889d398` count.

What is still partial:

| Id | What is missing |
|:--|:--|
| MO6.3 | No Stroke or Effects sections; `Property::Blur` has no panel row or diamond (`properties.rs`) |
| MO9.1 | Radius per corner (Design has one radius per rect or frame) |
| MO23.2 | The queue row has no per-item motion blur control (core and MCP have it); `{fps}` in a file name uses the composition's fps, not the item's (`fc-render/src/video/plan.rs:35`) |
| MO23.3 | No codec, alpha or colour per output module |
| MO26 | `view_set` can't maximise the panel |
| MO27.1.1 | 25 Appendix A commands still unbound (Viewer 9, Timeline 7, Keyframes 4, Markers 2, Time 2, Properties 1) |
| MO27.1.2 | Not every command is in the editor: playback speed, `layers_sequence`, reverse keys, duplicate composition, rotate/bounce/blur styles |
| MO27.1.3 | A panel key put on an app or mode key never fires: the app/mode binding matches first (`shortcuts.rs:188-189,368-404`); the Settings warning says the opposite |
| MO27.1.9 | Hard-coded key labels in the browser menu (`browser/compositions.rs:135-156`, names keys that do other things), the marker menus (`timeline/markers.rs:236-280`) and the time zoom tooltip (`timeline/mod.rs:368`) |

Likely runtime defect, also true at `889d398`: egui-winit turns Ctrl+C / Ctrl+V into `Event::Copy` / `Event::Paste`
without a key event, so `motion.copy_keys` and `motion.paste_keys` probably never fire in the real window (tests
inject key events, so they pass).


Motion was recounted on 2026-12-03 against `889d398` (two read-only agents, nothing built or run). Changed since
`79974b1`: MO1.5, MO6.2 and MO22.6 became Built (MO1.4 commits 3178ae8/4aa55ed, MO1.5 08ef4c9/0c3fa84);
MO27.1, MO27.1.2, MO27.1.4 and MO27.1.5 went from Missing to Partial (shortcut editor, 173cf4c and its tests
297c98f/daa4dac). MO1.4 stays Partial: the frame's pixel size can't be changed from Motion.

The five parts follow: Motion MO1–MO13, Motion MO14–MO28, Design A–E, Design F–K, mood board.

## Motion recount, part 1: MO1–MO13 (P0)

Read-only recount against `main` at `79974b1` (MOA8–MOA13 merged). Spec: `docs/motion-funciones.md` lines 103–561.

How to read the statuses:
- **Built**: the behaviour exists in core, the app's Motion screen and MCP (where it applies). If only a single
  secondary shortcut is missing, the row is still Built and the gap is written as "minor".
- **Partial**: the main behaviour exists, but a spec case, the app UI or the MCP tool is missing.
- **Missing**: nothing in core, app or MCP.
- Sub-functions with no priority of their own inherit P0 from their parent. They are judged inside the parent's
  row and not counted separately. The P0 rows in the MO8.2 and MO9.1 tables are judged inside MO8.2 and MO9.1.
- **No person has used the app side yet.** MOP1 is "ready for a person, nobody has run it" (`docs/ROADMAP.md:109`).
  So "app UI built" means code plus headless tests (`crates/fc-app/src/motion/*tests.rs`), not a human pass.
- Some hints in `docs/TODO.md` (around line 1139) are stale. Work area, markers and render range are built
  (MOA13). Label colours are fixed per layer number; choosing them is P1. A Keyframe section exists, but it only
  binds timing variables. Still true: no anchor point, no pen in Motion, no layer rename or delete from the rows,
  no Mode menu, no value or handle drags in the graph editor, no background field in the UI.

Main code locations:
- Core: `crates/fc-core/src/motion/composition.rs` (`TimeLayer` :121, `Property` :210, `snap` :606) and
  `motion/apply.rs` (`MotionOp` :88).
- App: `crates/fc-app/src/motion/`. Shortcuts are `keys.rs` `BINDINGS` :42–133, layer rows are
  `timeline/rows.rs`, the properties panel is `properties.rs`.
- MCP: `crates/fc-mcp/src/tools/motion.rs` :48–125, which exposes one tool per `MotionOp`.

### Table

| Id | Function | Status | What is missing | Where |
|:--|:--|:--|:--|:--|
| MO2.1.4 | Anchor point tool (Y), anchor property | **Missing** | No anchor in the model: `Property` has no anchor, and scale and rotation always pivot on the centre. No Y tool, no Alt+Shift+A shortcut, no MCP field. MO9.1's "punto de anclaje" (P0) is missing with it. | `composition.rs:210` (Property), `keys.rs:42` (no Y), `bars.rs:44` |
| MO8.3 | Switches and modes | **Missing** | Its only P0 content is motion blur (MO8.3.2). Shy is P1 and 3D is P2. The only switch in the switches column is Orient (MO14.3). | `timeline/rows.rs:30–38` (columns), `timeline/switches.rs` |
| MO8.3.2 | Motion blur per layer | **Missing** | Nothing in `TimeLayer`, the evaluator, the renders (`fc-render`), the row switches or `layer_update`. | `composition.rs:121`, `apply/switches.rs` |
| MO13.3 | Snapping in time | **Missing** | Keys, bars and the playhead snap only to whole frames (MO13.4). They never snap to the playhead, other keys, layer ends, markers or the work area ends, and no Shift toggle exists. | `composition.rs:606` (`snap` = frame grid), `rows.rs:689` (`snap_delta`), `rows.rs:204` (ruler scrub) |
| MO1.4 | Composition settings | Partial | Name (browser rename), duration, fps, repeat, background, speed (0.1–4×, negative plays backwards, preview only) and poster frame are in core, MCP and the panel (2026-12-03). Missing: changing the frame's pixel size from Motion (only a Resolution scale). Ctrl+K only clears the selection. | `properties.rs:130–255`, `apply.rs:193` (CompositionUpdate), `apply/layers.rs:75–120`, `composition.rs:80–87,660` |
| MO1.5 | Delete a composition | **Built** (2026-12-03, was Partial; not tried by a person) | Delete (browser, MCP `composition_delete`) moves the composition to the project trash; `trash_restore` puts it back with the same id and place, refused while its frame is gone. Deleting the frame trashes its compositions with it. A queued item shows "Composition missing" until restore. | `trash.rs` (`Trashed::Composition`), `apply/layers.rs` `composition_delete`, `motion/trash_tests.rs` |
| MO2.1 | Viewer manipulation tools | Partial | V, H (and holding Space), Z and W (P1) are built. Missing: the anchor tool (MO2.1.4) and the rule that holding a tool's key activates it only while held. | `bars.rs:44–80`, `viewer.rs:162–177`, `keys.rs` |
| MO2.2 | Creation tools | Partial | Rectangle and Ellipse (Q cycles them) and Text (Ctrl+T) are built, and a new layer starts at the playhead. Missing: polygon, star, line and the pen (G). | `bars.rs:62–72`, `viewer.rs:571` (`add_layer`), `keys.rs` `next_shape_tool` |
| MO2.4 | Quick animation | Partial | The menu offers Fade, Slide (below and left) and Scale, as "in" or "out". Missing: Rotate, Bounce, "More…", the "both" option (in and out), and choosing other slide sides from the UI. Core styles only have fade, slide and scale. | `bars.rs:115`, `fc-core/src/motion/styles.rs:20` |
| MO3.1 | Pages column | Partial | The design spaces are listed with a frame count, and clicking one opens it. The counter does not say how many frames are compositions (MO3.1.1). | `browser.rs:58–95` |
| MO3.2 | Frames column | Partial | Thumbnails with name, size, duration badge and "Animate" are built. The list view with duration, FPS and date columns and sorting (MO3.2.1) is missing. | `browser.rs:122–300` |
| MO4.2 | Edit in the viewer | Partial | Selecting, moving (drag) and rotating (W) write keys by MO10.2's rules, and viewer and timeline share one selection. Design's scale and resize handles are missing: the viewer only draws an outline. | `viewer.rs:473–628` |
| MO5.3 | Time code, go to a time | Partial | The time code is display only, in the transport and the timeline header. Missing: typing a time or a relative value (`+10`, `-0.5s`) and Alt+Shift+J. | `bars.rs:199,275`, `rows.rs:189` |
| MO5.6 | Scrub | Partial | Dragging the ruler scrubs live, on whole frames. Missing: Shift snapping to keys, markers and layer edges. | `rows.rs:204–242` |
| MO6.2 | Composition settings in the panel | **Built** (2026-12-03, was Partial) | Duration, FPS, repeat, background, speed, poster frame, format and resolution. Minor: the name is edited in the browser. Colour profile is P1. | `properties.rs:40–255` |
| MO6.3 | Design properties with key diamonds | Partial | Diamonds with the three states and interpolated values exist for X, Y, Scale, Rotation, Opacity, Radius and Fill, plus a Layer section. Missing: Width and Height rows (core can animate them), layout, stroke, effects, and blend mode. Non-animatable properties are not shown without a diamond (MO6.3.3). | `properties.rs:180–335` |
| MO7.4 | Time zoom and scroll | Partial | The footer slider, `=` and `-`, `;` and Shift+`;` work. Missing: Alt+wheel zoom, Shift+wheel horizontal scroll, and dragging with the right button or Space to pan the time area. Today the time area only scrolls through zoom or D. | `timeline/mod.rs:247–270`, `keys.rs` |
| MO7.5 | Panel footer | Partial | The frame render time (MO7.5.1) and the zoom slider (MO7.5.3) are built. The switches/modes toggle (MO7.5.2, F4) is missing; every column is always shown. | `timeline/mod.rs:271` |
| MO7.6 | Panel size | Partial | The panel's edge can be dragged to resize it. Missing: maximizing the panel and the `` ` `` key. | `motion/mod.rs:350–356` |
| MO8.1 | Layer rows | Partial | Rows nest as in Design, with a caret. Missing: reordering or re-nesting layers by dragging rows (the spec's rule). | `rows.rs:139–181` |
| MO8.2 | Layer list columns | Partial | Built: eye (Design `is_hidden`), solo (view state), lock (`items_lock`), # and label chip (P1, fixed colours), name, Matte and Parent (P1). Missing: renaming from the Name column, a Mode menu (the column is text only, Shift+`-`/`=` missing), the motion blur switch, Alt+click solo, Ctrl+Alt+Shift+V, and showing or hiding columns from the header (MO8.2.1). | `rows.rs:357–466` |
| MO8.4.3 | Stretch a layer | Partial | Core and MCP have `keys_scale` (factor or span, `each_layer`). The app has Alt+drag on the first or last selected key (MO10.5.1). Missing: Alt+drag on a bar end, and Ctrl+Shift+`,` / Ctrl+Alt+`,`. | `rows.rs:84–96` (BarPart: Move/In/Out only), `edit.rs:332` |
| MO8.5.2 | Stagger | Partial | Core and MCP `layers_stagger` take an interval and a start. The app uses a fixed `DEFAULT_STAGGER_MS` from menus. Missing: an options dialog, an order option (selection, top-down, viewer position) and an easing for the distribution. | `apply.rs:673`, `edit.rs:568`, `bars.rs:115` |
| MO8.6 | Select layers | Partial | Click, Shift or Ctrl+click to add, and Ctrl+A work. Missing: Shift+click selecting a range (it toggles instead), Ctrl+Up/Down, Ctrl+Shift+Up/Down and Ctrl+Shift+A. | `rows.rs:424–427`, `keys.rs:356` |
| MO8.11 | Duplicate, delete, rename layers | Partial | Ctrl+D duplicates with keys and timing. The app composes it from `items_duplicate` plus `keys_paste`, so an agent needs the same calls. Missing in Motion: deleting a layer (Delete only removes keys or a marker), renaming (Enter), Ctrl+L and Ctrl+Shift+L, stacking order (Ctrl+Alt+Up/Down), and pasting layers at the playhead (Ctrl+Alt+V). Time layers do not survive the trash (TODO). | `keys.rs:375–408`, `keys.rs` `delete_selected_keys` |
| MO9.1 | What can be animated | Partial | Core, MCP and app support X, Y, uniform scale, rotation, width and height, opacity, one radius, and fill colour. Missing: the anchor point, scale by axis (X and Y), and radius per corner. Width and Height have no panel rows and no reveal key, so they can only be reached through MCP or an existing track. | `composition.rs:210–242`, `properties.rs:180` |
| MO9.2 | Expand properties | Partial | Opening a layer shows only its animated properties and children. Missing: the property groups (Transform, Appearance…) with every property, so a property that is not animated can only be revealed with P, S, R or T. | `rows.rs:155–181`, `keys.rs` `reveal` |
| MO9.2.1 | Animated only (U) | Partial | U shows and hides the animated properties. UU (modified properties) and SS (selected) are missing. | `keys.rs` `reveal_animated` |
| MO9.3 | Summary rows | Partial | A closed layer's bar draws all its keys (MO9.3.1), but they can't be clicked, selected or dragged together. | `rows.rs:520–528` |
| MO9.5 | Remove a property's animation | Partial | MCP `keys_remove` handles a whole track. The app only has "Remove animation" for a whole layer, with no per-property action. The property goes back to its design value instead of the value at the playhead (spec rule). | `rows.rs:886–896`, `apply/keys.rs:167–182` |
| MO10.3 | Select keys | Partial | Click, Shift or Ctrl+click, Ctrl+Alt+A and Shift+F2 work. Missing: marquee selection in the time area, clicking a property name to select all its keys, and clicking the summary row. | `rows.rs:638–683`, `keys.rs` |
| MO10.4 | Move keys | Partial | Dragging on the frame grid and Alt or Alt+Shift+arrows work. Missing: Shift snapping to the playhead, keys and markers, and typing an exact time (MO10.4.1, through MO6.4, which only binds variables today). | `rows.rs:694–760`, `keys.rs` `nudge_keys` |
| MO10.7 | Delete keys | Partial | Delete works (app `keys.rs`, MCP `keys_remove`). Against the spec rule, a track left without keys is dropped and the property goes back to the design value, instead of keeping the last value. | `apply/keys.rs:167–182` |
| MO11.3 | Custom curve | Partial | A `cubic-bezier` window with four number fields and a curve preview (Ctrl+Alt+K, "Custom…"); MCP takes a curve. The two handles can't be dragged, there or in the graph editor. | `edit.rs:756–825` |
| MO12.1 | Value graph | Partial | Shows one property's curve with key points. Keys move in time only. Missing: dragging a key's value, bezier handles (MO12.1.1), one curve per dimension, and colour per axis. The code says so: `graph.rs:6`. | `timeline/graph.rs` |
| MO12.4 | Choose the curves shown | Partial | The list stays visible, but the graph shows one property: the selected key's, else the layer's first animated one. It can't show several selected properties or all animated ones. | `graph.rs:23–31` |
| MO12.5 | Graph framing | Partial | The height fits the visible values automatically. "Fit all" and "fit selection" are missing. | `graph.rs` |
| MO13.4 | Time grid | Partial | Keys always land on whole frames from the fps. Missing: turning it off (keys between frames) and choosing the step. | `composition.rs:606`, `edit.rs:297–307` |

**Built (31):** MO1.1, MO1.2 (browser "Animate", menu, Ctrl+N, MCP `composition_create`), MO2.3, MO2.3.1 (Record
is view state; MCP writes keys directly), MO2.3.2 (◆, Alt+Shift+P/S/R/T; the A key waits for the anchor), MO2.3.3
(J and K: keys, markers, work area), MO2.4.2, MO3.3, MO3.4, MO4.1, MO4.3, MO4.6 (minor: Ctrl+Shift+H), MO5.1 (with
the work area), MO5.2 (minor: Ctrl+Alt+Shift+arrows), MO5.4, MO6.1, MO6.1.1 (Ctrl+M), MO7.1 (minor: reordering
tabs, "close others"), MO7.1.3 (Ctrl+Alt+0), MO7.2 (minor: `\`), MO7.3 (minor: X), MO7.7 (button and Shift+F3),
MO8.4 (move with keys, trim), MO8.4.5 (minor: Alt+Home and Alt+End), MO8.5, MO8.5.3, MO10.1, MO10.2, MO10.6,
MO11.1 (minor: Ctrl+click toggles between linear and bezier), MO11.2 (F9, Shift+F9, Ctrl+Shift+F9, CSS presets,
hold).

### P1 functions in MO1–MO13 already built

- Built in core, app and MCP:
  - MO1.3, MO1.3.1, MO1.3.2: several compositions per frame, duplicate, default.
  - MO2.1.5: the Rotate tool (W).
  - MO3.2.2: a composition plays in its thumbnail on hover.
  - MO3.6: dragging a composition onto the timeline nests it.
  - MO4.2.2: an edit pauses playback.
  - MO6.1.2: Export now.
  - MO8.9: track matte.
  - MO8.10, MO8.10.1: parent with the pick whip.
  - MO8.12.1, MO8.12.2: nesting and precompose.
  - MO9.2.2: P, S, R, T reveal (A waits for the anchor).
  - MO10.5.1: Alt+drag stretches the selected keys.
  - MO10.6.1: paste onto several layers.
  - MO11.4: time-based spring.
  - MO11.6: saved easings.
  - MO13.1: composition and layer markers, `*`.
  - MO13.2, MO13.2.1: work area with B, N, Shift+Home and Shift+End.
- Built in core and MCP only:
  - MO1.4.3: `fit_to_content`.
  - MO8.5.1: `layers_sequence`.
  - MO10.9: `keys_quantize`.
- Partial:
  - MO6.4: the Keyframe section only binds Length and Easing variables.
  - MO8.2: the label and # columns exist, but labels can't be chosen.

### Counts

| | Count |
|:--|--:|
| P0 total (top-level P0 functions + P0 sub-functions marked as such) | 69 |
| Built | 33 (2026-12-03; was 31) |
| Partial | 32 (was 34) |
| Missing | 4 |

---

## Motion P0 recount, part 2: MO14–MO28, Appendix A, Appendix B

Source: `docs/motion-funciones.md` lines 562–993. Checked against the code on `main` (read only, nothing built or
run). Status means: **Built** = core + app UI + MCP tool where one applies; **Partial** = something named below is
missing; **Missing** = nothing usable.

Appendix B's bullets for this range map to the rows below: presets (MO15), output and queue (MO22–MO23), the motion
path (MO14.1), history (MO25), MCP (MO26) and shortcuts (MO27.1). The other Appendix B bullets (compositions, the
interface, free time, keyframes, properties, easing) belong to MO1–MO13 and are part 1's.

MO22.4.1 (compatibility notes) has no priority of its own. It only matters for Lottie and SVG (P1/P2), so it is
counted under P1. Section 28 ("Puntos de contacto") has no P0 items; its Draft card (28.2) is P1.

### P0 functions

| Id | Function | Status | What is missing | Where |
|:--|:--|:--|:--|:--|
| MO18.1 | Motion blur per layer and per composition | **Missing** | No field, switch, evaluator, renderer or MCP support. `motion_blur` appears nowhere in fc-core, fc-app, fc-render or fc-mcp | `fc-core/src/motion/composition.rs:62-157` (no field on `Composition` or `TimeLayer`) |
| MO23.4.1 | Render checkbox per queue item | **Missing** | `RenderItem` has no "render" flag. `render_all` renders every item that isn't done | `fc-core/src/motion/output.rs:115-129`, `fc-app/src/motion/render.rs:93-105` |
| MO27.1 | Customisable shortcuts | **Partial** (2026-12-03, was Missing) | Every Motion binding has an id, name and group; its keys can be changed, turned off and reset in Settings › Keyboard shortcuts and through `prefs_set` (`custom_shortcuts`, `shortcuts_on`, `restores_default_shortcuts`), saved in the user's preferences. Missing: `*` (marker, typed-text path with the stale id `is_shortcut_on("*")`) and the Space-hold hand are hard-wired; commands with no default key aren't in the catalog, so they can't be given one | `shortcuts.rs:193-224`, `shortcuts/catalog.rs:70-100`, `shortcuts/user_set.rs:29-58,192-236`, `motion/timeline/markers.rs:426-433`, `motion/viewer.rs:174` |
| MO27.1.2 | Shortcut editor (Ctrl+Alt+', list of every command, search, record, remove, several keys, reset) | **Partial** (2026-12-03, was Missing) | Built: search by name, group or keys; click to record (Esc cancels); per-row reset; Restore defaults with a confirm; opens from Settings and `?`. Missing: Ctrl+Alt+' unbound; commands without a default key aren't listed; no "remove" (only the on/off switch); recording sets one chord, several keys only through `prefs_set` (up to 4) | `settings/keyboard.rs:103-130,258-310`, `settings/keyboard_row.rs:61-70` |
| MO27.1.4 | Conflicts (reassign or cancel; a panel key shadowing an app key is a warning) | **Partial** (2026-12-03, was Missing) | Keys another enabled shortcut in the same map uses show a conflict with "Use for …" or Cancel; `prefs_set` refuses them naming the other shortcut. Missing: the panel-shadows-app warning (no panel scope, MO27.1.3) | `shortcuts/catalog.rs:28-40`, `shortcuts/user_set.rs:71-81,141-189`, `settings/keyboard.rs:276-310` |
| MO27.1.5 | Sets: save as, rename, delete, switch (P0 part) | **Partial** (2026-12-03, was Missing) | Switching between "After Effects (default)" and one "Custom" set works in Settings and with `prefs_set shortcut_set`. Save as, rename and delete don't exist (`// ponytail: one custom set`) | `settings/keyboard.rs:147-153`, `fc-core/src/remote.rs:904-911` |
| MO27.2 | Time units preference: time, frames or timecode | **Missing** | The UI always shows `bars::timecode`. No preference exists | `fc-app/src/motion/bars.rs:275`, `fc-app/src/prefs.rs` (no Motion fields) |
| MO27.2 | Default duration and FPS for new compositions | **Missing** | Hard-coded constants (2000 ms, 60 fps). No preference | `fc-core/src/motion/composition.rs:34-36` |
| MO15.1 | Style library: fade, slide, scale, rotate, bounce, blur, each with duration, easing and direction | **Partial** | Only fade, slide and scale exist (in and out). Rotate, bounce (as a style) and blur are missing. MCP takes duration, easing, side and distance, but the app menu has 6 fixed entries with no options | `fc-core/src/motion/styles.rs:19-33`, `fc-app/src/motion/bars.rs:115-140`, MCP `animation_style_apply` |
| MO15.2 | Apply a style from the playhead or from the layer's in/out point | **Partial** | The app applies from the playhead only (exits end at it). It can't apply from the layer's in or out point (MO2.4.1). Keys are relative to the design, as the spec asks | `fc-app/src/motion/edit.rs:583-603` |
| MO15.2.1 | Stack or chain a second style | **Partial** | Stacking works: styles on other properties play together. Chaining has no option in the app or MCP; the caller has to compute `start_ms` by hand. A second style on the same property replaces the first one's keys at the same instants | `fc-core/src/motion/apply.rs:283-313` |
| MO22.1 | Duration and range (whole, work area, custom) | **Partial** | Duration is in the app and MCP. The app's queue-row range menu offers the whole composition, the work area and between markers. A custom start/end time is MCP only (`range: {start_ms, end_ms}`). The Output section shows no range | `fc-app/src/motion/properties.rs:129-139`, `render.rs:383-440` |
| MO22.2 | FPS: 24, 25, 30, 50, 60, 120 or a free value | **Partial** | The app offers the six presets but no free value. MCP accepts 1–240. A queue item can't override the FPS (see MO23.2) | `properties.rs:26,140-147`, `fc-core/src/motion/apply/layers.rs:372` |
| MO22.3 | Resolution 0.5–4× or a fixed size with fit or crop | **Partial** | The app offers 0.5, 1, 2 and 3× but not 4× (the core allows 0.25–4). No fixed size with fit or crop exists anywhere | `properties.rs:28,100-104`, `output.rs:15-16` |
| MO22.6 | Background and transparency | **Built** (2026-12-03, was Partial) | The panel's Background row (colour field and "No background") sends `CompositionUpdate { background }`, the same path as MCP `composition_update`; alpha formats stay transparent with no background | `properties.rs:158-206`, `composition.rs:79`, `output.rs:79,204,213` |
| MO23.1 | Add to queue from the panel, Ctrl+M, the frame browser, or by dragging to the tab | **Partial** | The panel button, Ctrl+M and the browser menu work. Dragging compositions onto the queue tab doesn't exist | `render.rs:73-80`, `browser/compositions.rs:150`, `browser.rs:184-190` |
| MO23.1.1 | Several compositions at once, one item each | **Partial** | MCP works with one op per composition in one call. The app only queues the active composition or one browser row | `edit.rs` `queue_add` |
| MO23.2 | Item render settings: range, FPS, resolution, quality, motion blur | **Partial** | Range is per item in the app and MCP. Format and scale are per item in the core and MCP (`render_queue_update`), but the queue row can't change them. FPS, quality and motion blur per item don't exist ("Best quality" is a fixed label) | `output.rs:115-129`, `apply/markers.rs:105-114`, `render.rs:362-380` |
| MO23.3 | Output modules: format, codec, alpha, colour, path, name; one or more per item; overwrite rule | **Partial** | Each item has exactly one module (format + scale). `fc_render::video::Job` can encode several formats from one pass, but the queue doesn't use that. Path and name are fixed (`renders/<name>`), with no per-item path in the app or queue (only `composition_export save_to`). An existing file is overwritten silently: no ask, rename or skip | `output.rs:115-129,234-243`, `fc-render/src/video.rs:42-56`, `render.rs:138-146` |
| MO23.4 | States (queued, no output, rendering, done, failed, stopped, composition missing), progress, elapsed and estimated time | **Partial** | Queued, Rendering %, Done (elapsed), Failed and Stopped are shown. "Composition missing" shows as the row name plus Failed. Elapsed time shows only after the render; no estimate exists. States are app memory, and MCP returns only per-call results | `render.rs:37-46,474-487` |
| MO23.5 | Render, pause, stop; works on a snapshot; in the background | **Partial** | Render, Stop, the snapshot (`doc.clone()`) and the worker thread are built. Pause is missing. MCP `render_queue_render` is synchronous and has no stop tool | `render.rs:93-117,121-186`, `fc-mcp/src/tools/motion_output.rs:211-262` |
| MO23.6 | Manage the queue: reorder, duplicate, delete, re-render a done item | **Partial** | Only delete exists (row context menu, `render_queue_remove`). Reorder, duplicate and re-render are missing. Changing a done item's range re-queues it, but that is a side effect | `render.rs:283-297,351-358` |
| MO26 | MCP for every Motion action (spec table) | **Partial** | Present: `composition_*`, `timeline_read` (includes the queue), `layer_timing_update`, `layer_update`, `layers_sequence`, `layers_stagger`, `keys_*`, `keys_interpolation_set`, `animation_style_apply`, `marker_*`, `work_area_set`, `motion_path_set`, `render_queue_add/update/remove/render`, `composition_export`, `composition_frame_render`, `motion_apply`. Missing: `keys_reverse`, `render_queue_stop`, `playhead_set`, Motion fields in `view_set` (tabs, time zoom, maximise), and `shortcut_preset_save`. Shortcuts are listed, set, reset and switched through `prefs_set` (`lists_shortcuts`, `custom_shortcuts`, `restores_default_shortcuts`, `shortcut_set`; live only, 2026-12-03). `easing_create`, `animation_style_create`, output templates and property links are P1 | `fc-mcp/src/tools/motion.rs`, `motion_output.rs:29-50`, `fc-core/src/remote.rs:102-130` |
| MO27.1.1 | Default "After Effects" set; editing it makes a named copy | **Partial** | 71 of the 122 Appendix A commands are bound (see below). The default set can't be edited; any change moves to one "Custom" copy, which can't be named (2026-12-03) | `keys.rs:42-140` |
| MO27.1.3 | Scopes: app > mode > panel | **Partial** | The mode level works: in Motion, `shortcuts::handle` runs only app, top bar and Motion bindings, so P, R and T reveal properties. The panel level doesn't exist: every Motion binding is `Scope::App`, and no binding depends on which panel has focus (the `\` focus key is not bound either) | `shortcuts.rs:116-128`, `keys.rs:36-40` |
| MO27.1.7 | Reserved keys (Esc, OS keys; single letters don't fire while typing) | **Partial** | Typing in a text field blocks every Motion key (`Scope::App` + `egui_wants_keyboard_input`). Esc is refused as a key and cancels recording (2026-12-03). OS keys (Alt+F4) are not reserved | `shortcuts.rs:50-58,121` |
| MO27.1.9 | Menus and tooltips show the active set's key | **Partial** | Labels are hard-coded strings ("Ctrl+M", "Ctrl+Shift+C", "*"). They match the defaults only because nothing can change them. No lookup from the bindings exists | `properties.rs:73`, `browser/compositions.rs:150`, `timeline/rows.rs:447-451` |

**Built:** MO14.1, MO15.1.1, MO15.3 (A), MO22.4 (P0 formats), MO23.1.2, MO25, MO27.2 (auto-key off).

### Appendix A shortcut coverage

These counts cover every command row of Appendix A, splitting "A / B" pairs into separate commands. They exclude
the "no default shortcut" list, which only matters once keys can be assigned.

| Group | Commands | Bound | Not bound |
|:--|--:|--:|:--|
| Tools (Viewer) | 10 | 7 | Y anchor, G pen, hold-a-letter tools |
| Time and playback | 18 | 15 | Ctrl+Alt+Shift+←/→ (prev/next layer in/out point), Alt+Shift+J (go to time) |
| Viewer | 14 | 5 | Ctrl+J, Ctrl+Shift+J, ', Ctrl+', Ctrl+R, Ctrl+;, both snap keys, Ctrl+Shift+H |
| Timeline and layers | 38 | 16 | X, F4, Shift+F4, Ctrl+F, Ctrl+↑/↓, numpad layer select, Ctrl+Shift+A, Enter rename, Ctrl+Alt+↑/↓, Ctrl+L, Ctrl+Shift+L, Ctrl+Alt+Shift+V, Shift+-/=, Alt+Home/End, Ctrl+Shift+, and Ctrl+Alt+, (stretch), Ctrl+Shift+D split, Ctrl+Alt+V |
| Properties | 11 | 7 | A, UU, SS, Ctrl+` |
| Keyframes and graph | 16 | 11 | click property name, Ctrl+Shift+K, Ctrl+click and Ctrl+Alt+click on a key, Ctrl+Shift+V |
| Markers | 3 | 1 | Shift+0–9 numbered markers, 0–9 go to them |
| Composition, queue, panels | 12 | 9 | \ focus, ` maximise, Ctrl+Alt+' shortcut editor |
| **Total** | **122** | **71 (58 %)** | **51** |

Notes:

- Space+drag and middle-drag give the temporary hand (`viewer.rs:174-175`).
- Undo and redo come from `app::BINDINGS`.
- `*` is read as typed text (`timeline/markers.rs:429`).
- Ctrl+K only clears the selection, so the properties panel shows the composition settings. It doesn't open a dialog.
- Numpad 0 for play is not separate; Space covers it. egui can't tell numpad keys apart.
- Alt+Shift+A (anchor key) is not bound because the anchor property doesn't exist.

**Customisation (MO27.1):** none. The user can't reassign, add, remove or reset a key, and can't save, rename or
switch sets. DR18's per-shortcut on/off exists for Draft and Design. For Motion it exists in code
(`fired_bindings` checks `prefs::is_shortcut_on`), but the list UI doesn't show Motion's bindings. Settings ›
Keyboard shortcuts is a placeholder.

### P1 functions in this range that are already built

MO14.2 path handles and corner/curve (`motion_path_set`, `path.rs`). MO14.3 orient along path. MO16.1 animated
components: a main plays in its instances, and an instance has its own start and length. MO16.1.1 per-key overrides
are not built. MO16.3 timing and easing variables with modes (`motion/timing.rs`). MO22.4 WebM VP9 with alpha and
Lottie (MOA7). MO22.4.1 compatibility notes in the Output section and on queue rows. Section 28.2 Draft card
(`FramePreview`, `frame_send_to_draft`, `lightbox.rs`). The P2 item MO16.2 (variant transitions, `variant_transition`)
is also built. MOV, APNG/WebP, codec settings, colour profile, output templates, name templates, post-render
actions, timed comments, morph, trim path, gradients and video layers are not built.

### Counts

| | Count |
|:--|--:|
| P0 functions in MO14–MO28 (including P0 sub-functions and P0 items of MO27.2) | **34** |
| Built | **8** (2026-12-03; was 7) |
| Partial | **22** (was 19) |
| Missing | **4** (was 8) |

Built here means core plus app plus MCP. No app part has been used by a person yet: MOP1 is still "ready for a
person" in `docs/ROADMAP.md:109`.

---

## Design recount, parts A–E (2026-12-02)

The original recount of `docs/design-gap.md` parts A–E was read-only against `main` at `79974b1`
(fc-app `design/`, `inspector/design*`, `settings/`, `search/`,
`topbar/panels.rs`; fc-core `paint.rs`, `model.rs`, `kinds/{frame,group,polygon}.rs`, `vector/`, `typography.rs`,
`design_tree/`, `variables.rs`; fc-mcp `tools/{design,design_tree,vector,font}.rs`; `fc-fonts`).
Design A/B integration updates below name the evidence when a status changes. UI changes are built, not tried
by a person, unless a people scenario says otherwise.

Legend: `[x]` usable in Design mode (and an MCP tool where it is an action), `[~]` partial, `[ ]` missing,
`needs server` means the requested local slice exists and the remainder is server-bound, `n/a` means not applicable.
"Change" compares with the **summary table** of `design-gap.md` (A 13/28/15/1, B 22/19/17/0, C 11/15/21/0,
D 12/21/22/1, E 22/9/22/0). The row marks under each heading had already drifted from that table; the
"changed rows" lists compare with the row marks as they are in the file today.

"In Pencil?" says whether `kiroween thing.pen` already designs the missing part (`docs/design/pencil-vs-app.md`
parts A, C, D). "icon only" means the kit has a glyph for it but no screen or component.

| Part | Total | [x] | [~] | [ ] | n/a | Change vs summary table |
|:--|--:|--:|--:|--:|--:|:--|
| A File, interface, canvas | 57 | 42 | 9 | 5 | 1 | +29 / −19 / −10 / 0 |
| B Layers, selection, transform | 58 | 37 | 17 | 4 | 0 | +15 / −2 / −13 / 0 |
| C Shapes, vectors, drawing | 47 | 12 | 14 | 21 | 0 | +1 / −1 / 0 / 0 |
| D Fill, stroke, effects, images | 56 | 12 | 23 | 20 | 1 | 0 / +2 / −2 / 0 |
| E Text, typography | 53 | 26 | 9 | 18 | 0 | +4 / 0 / −4 / 0 |
| **A–E** | **271** | **129** | **72** | **68** | **2** | +49 / −20 / −29 / 0 |

---

### A. File, interface and canvas

57 · [x] 45 · [~] 6 · [ ] 3 · needs server 2 · n/a 1. Read-only baseline: 31 / 15 / 10 / 1.

Changed rows vs the file's row marks: A1.1, A1.3, A1.6, A1.7, A1.9, A1.13 `[~]/[ ]` → `[x]` (templates on new
project, Home search Ctrl+K, automatic versions in `versions/`, projects folder setting, trash window
`trash.rs`, `project_export`/`project_import`); A4.4, A4.5, A4.6, A4.7, A4.9, A4.10 → `[x]` (Design right panel,
top-bar panel toggles and Ctrl+\ hidden interface `topbar/panels.rs`, Light/Dark/System theme and interface scale
in `settings/appearance.rs`, `?` shortcuts window `prefs_window.rs`); A6.9 → `[x]` (moves and resizes snap to
ruler guides, `design/guides.rs`); A8.1 → `[x]` (Ctrl+K project search, Ctrl+F find in board, layer names
indexed, `search/`); A11.1, A11.6 → `[x]` (Settings window Ctrl+, `settings/`; Reduce motion preference).

| Id | Function | Status | What is missing | In Pencil? |
|:--|:--|:--|:--|:--|
| A1.2 | Drafts | [x] | Dedicated Home area and persistent draft flag (DA-T6) | `project_update`, `project_list` |
| A1.4 | Open files and document tabs | [x] | Live document tabs and Open Project in another native window (DA-T6) | `document_tabs` |
| A1.10 | File URL and links to nodes | [~] | Focuses exact board or item; opt-in Windows activation only routes to the startup workspace (DA-T6) | `link_open` |
| A1.11 | Load pages on demand | [~] | Media loads near the view; the per-board store is a decision gate | [options](design/ab-decisions.md) |
| A1.14 | Working with Git | [~] | Shared workspace manifest and board files proposed, not built | [options](design/ab-decisions.md) |
| A2.1 | Multiple pages | [x] | Create, rename, reorder and open pages; artwork and the separator survived reopening in DA11 | **yes** (`Layers/PageRow`, `HztDb`) |
| A3.1 | Sections | [x] | Free-placement Sections wrap layers without clipping; DA11 verified full child export | **yes** (G-13 Frame › Section) |
| A4.2 | Toolbar | [~] | Section, Arrow, Pencil, Scale, Slice and Comment added. Text on path and dedicated Zoom remain open | **yes** (G-13, `Toolbar/Design`) |
| A4.3 | Left sidebar | [~] | Pages and local library sources exist; no Variables tab or cross-page component insertion | **yes** (`LeftPanel/Design`) |
| A4.11 | Interface language | [ ] | English only; Settings › Language and region has only the clock row | **yes** (Settings `O1xF8`) |
| A4.12 | Read-only access | needs server | Local per-board editing lock works; shared roles and public viewers need a server | `view_set.editing_locked` |
| A4.13 | Keyboard use | [~] | F6 toolbar, Shift+F6 marquee and native Windows Layers selection verified; no end-to-end keyboard or screen-reader pass | **yes** (`KMYzh`) |
| A6.1 | Pixel grid | [x] | Ctrl+' and View toggle the grid visible at high zoom | **yes** (Design A/B View) |
| A6.2 | Snap to pixel grid | [x] | Configurable 1 px move and resize snapping | **yes** (Design A/B Preferences) |
| A6.3 | Snap to objects | [x] | Moves and resizes respect `Snap to other items`; rulers and tracks stay independent | **yes** (Settings › Canvas, Preferences submenu `GIOVn`) |
| A6.4 | Pixel preview | [x] | Bounded 1× artwork raster verified in T4 | **yes** (Design A/B View) |
| A6.6 | Multiplayer cursors | needs server | Local live agent cursor works; other users and cursor chat need a server | Live agent commands |
| A6.7 | Outlines view | [x] | Ctrl+Y in Design; text and media show bounds | **yes** (Design A/B View) |
| A8.2 | Replace text | [x] | Literal unlocked plain-text replace; DA-T4 passed with one undo | **yes** (Design A/B Find) |
| A9.1 | Spell checker | [ ] | No dictionary in the rich text editor | no |
| A10.1 | Document colour profiles | [ ] | sRGB only | no |
| A11.2 | Nudge amount | [x] | Configurable normal and large nudges also apply to Design path anchors | **yes** (Settings › Canvas, Nudge amount ›) |
| A11.3 | Highlight layers on hover | [x] | Toggle applies to the Design canvas and Layers panel | **yes** (Design A/B Preferences) |
| A11.4 | Ctrl+click opens the context menu | [x] | Opt-in canvas preference | **yes** (Design A/B Preferences) |
| A11.5 | Keyboard layout | [x] | System or physical US positions for app shortcuts | **yes** (Design A/B keyboard settings) |

### B. Layers, selection and transformation

58 · [x] 47 · [~] 10 · [ ] 0 · needs server 1 · n/a 0. Read-only baseline: 29 / 20 / 9 / 0.

Changed rows vs the file's row marks: B2.4 `[~]` → `[x]` (Ctrl+F finds layer names, `fc-core/src/search/extract.rs:100`;
`design_read` paths for agents); B4.6 `[ ]` → `[x]` (components and instances select in purple,
`design/components.rs:49`); B10.2 `[~]` → `[x]` (`layer_hide`, eye in the layers panel). B1.1's note is stale
(components exist, `Item::component`) but it stays `[~]`. B6.1 stays `[x]`: X/Y are now from the frame's corner
(`inspector/design.rs:246`).

| Id | Function | Status | What is missing | In Pencil? |
|:--|:--|:--|:--|:--|
| B1.1 | Layer types | [x] | Section and Slice roles added; both verified in DA11 | **yes** (Section and Slice in Design A/B) |
| B1.2 | Common layer properties | [~] | No flip flag on `Transform`; no per-property enable | **yes** (flip buttons in `Props/Position`) |
| B3.4 | Resize frames, fit to content | [x] | Frame selection, Resize to fit and Ungroup frame passed DA-T3 without moving the children | **yes** (Design A/B frame actions, `WUawj`) |
| B3.6 | Frame vs group vs section | [x] | Sections keep a free, non-clipping subtree separate from frames and groups; DA11 passed | **yes** |
| B4.4 | Invert and select by property | [x] | Invert and same fill / stroke / font passed DA-T2 among visible siblings | **yes** (Design A/B Select menu) |
| B4.5 | Matching objects | [x] | Equivalent siblings, variant counterparts and page-wide static subtree matches (DA-T2, three calls) | **yes** (`yCrM7`) |
| B4.7 | Read-only selection | needs server | Selection and inspection under the local board lock (DA-T6); shared permissions need a server | `selection_set`, `view_set` |
| B5.1 | Edit many layers at once | [~] | Mixed width, height, base fill and stroke; richer paint and per-kind controls remain single-layer | **yes** (Input `mixed` column, floating bar `mixed` state) |
| B5.2 | Multi-edit text | [~] | Plain single-line content and font size only; no rich or multiline editing | **yes** (Design A/B bulk inspector) |
| B5.3 | Multi-edit variants | [x] | Set a whole variant or one mixed axis for instances in one set; DA-T2 verified axis preservation and atomic rollback | **yes** (`VqZoX`, `yelXO`) |
| B6.4 | Scale tool | [x] | K, nine pivot positions, numeric factor and uniform drag; DA11 passed at 2× | **yes** (G-13 Move › Scale) |
| B6.6 | Flip | [~] | Shift+H/V mirror positions and path points; text, icons, images aren't drawn mirrored; no panel buttons, no rotate 90° | **yes** (`Props/Position`) |
| B6.7 | Equations and scrub | [~] | Single-layer X/Y/W/H and relative mixed size/font size accept expressions; other fields remain open | **yes** (Design A/B equation fields) |
| B7.3 | Tidy up | [x] | Auto rows and tracks inferred from current positions; DA-T2 passed | **yes** (Design A/B smart selection) |
| B7.4 | Snapping on move and resize | [x] | Geometry points and straight segments snap; curved paths use anchors only. Built, not tried by a person | no |
| B8.1 | Create a smart selection | [x] | Aligned free rows and columns are recognized automatically; DA-T2 passed | **yes** (Design A/B smart selection) |
| B8.2 | Adjust spacing between layers | [x] | Smart gap changed from 16 to 8 in one edit in DA-T2 | **yes** (Design A/B smart selection) |
| B8.3 | Reorder layers (smart selection) | [~] | Drag reorder and drop indicator in the inspector; no canvas reorder or smart grid | **yes** (Design A/B smart selection) |
| B8.4 | Duplicate, resize, delete inside | [~] | Walls reflow; free rows and grids don't | no |
| B9.2 | Auto placement on paste | [x] | Active parent or viewport, retaining the relative placement (DA-T5) | `items_design_paste` |
| B9.4 | Paste to replace | [x] | Atomic replacement preserves target ID and parent (DA-T5) | `items_design_paste` |
| B9.5 | Paste over, paste here, multi-paste | [x] | Paste over, at the pointer or into several containers (DA-T5) | `items_design_paste` |
| B9.7 | Copy as image | [x] | Copy selection as PNG via the shared renderer; SVG remains available (DA-T5) | `design_render` |
| B9.8 | Copy and paste properties | [~] | Paint, typography, tokens and effects with selective paste; copying a single section and inline run formatting are open | `items_copy_properties`, `items_paste_properties` |
| B11.2 | Masks | [~] | Canvas clips to the mask's box; no alpha or luminance masks | no |
| B12.4 | Combine guides and constraints | [~] | Move and resize snap to visible tracks of upright, unscaled frames; no persistent track-bound constraints | no |
| B13.1 | 3D transform | [x] | Beta X/Y rotation, Z and pivot in the canvas and PNG (DA-T7) | `design_apply.update.projection` |
| B13.2 | Perspective | [x] | Context camera distance and foreshortening (DA-T7) | `design_apply.update.projection.distance` |
| B13.3 | Keep nested layers 3D | [x] | Preserve 3D and Flatten share depth rules with PNG output; other output formats refuse it (DA-T7) | `design_apply.update.projection.nested` |

### C. Shapes, vectors, drawing and illustration

47 · [x] 12 · [~] 14 · [ ] 21 · n/a 0 (summary table: 11 / 15 / 21 / 0 → +1 / −1 / 0 / 0).

Changed rows vs the file's row marks: C1.3 `[~]` → `[x]`: Design's Line tool (L) makes a two-point pen path
(`design/mod.rs:299`, `path_create`). C2.1 now binds variables but stays `[~]`.

| Id | Function | Status | What is missing | In Pencil? |
|:--|:--|:--|:--|:--|
| C1.1 | Shape menu and modifiers | [~] | Shift squares; no Alt-from-centre while drawing (`update_create` reads Shift only); no Arrow | **yes** (G-13 Shape › Arrow) |
| C1.4 | Arrow | [~] | Arrowheads only on connectors; no Shift+L arrow and no arrow caps on paths | **yes** (G-13 Arrow; stroke arrow caps) |
| C1.6 | Arc, ring, sector | [ ] | Ellipse has no sweep, start or inner radius | no |
| C2.1 | Corner radius, whole shape | [~] | Rect and frame only (variable-bindable); no canvas radius handle, none on polygons or paths | no |
| C2.2 | Per-corner radius | [ ] | One `radius` value (`model.rs:127`, `kinds/frame.rs:52`) | **yes** (`Props/Appearance` corner-individual) |
| C2.3 | Radius on vector points | [ ] | Nothing | no |
| C2.4 | Corner smoothing | [ ] | Nothing | icon only (`shape/corner-*`) |
| C3.2 | Shape builder | [ ] | Nothing | icon only (`bool/shape-builder`) |
| C4.1 | Vector model | [~] | One mirrored handle per point; no networks, several contours or independent handles | no |
| C4.4 | Path fill rule | [ ] | No `fill_rule` | no |
| C5.3 | Curves and bezier handles | [~] | Handles always mirrored (model limit) | **yes** (VectorEdit mirror none / angle / angle+length) |
| C5.4 | Straighten a segment | [ ] | Nothing | partial (VectorEdit Bend tool) |
| C5.5 | Close paths, join points | [~] | No join | no |
| C5.6 | Delete points, segments, handles | [~] | Delete removes one point; no delete-and-heal, no segment delete | no |
| C5.7 | Cut | [ ] | Nothing | **yes** (VectorEdit Cut) |
| C5.8 | Lasso (points) | [~] | Lasso picks items, not points | **yes** (VectorEdit Lasso) |
| C5.9 | Bounding box for several points | [ ] | No multi-point selection at all | no |
| C5.10 | Eraser and split vector | [~] | Draft drawings only | no |
| C5.11 | Paint closed regions | [ ] | Nothing | **yes** (VectorEdit Paint bucket) |
| C5.12 | Edit several vector layers | [ ] | Nothing | no |
| C5.13 | Duplicate points | [ ] | Nothing | no |
| C6.1 | Switch Design / Draw | [~] | Draft has Draw mode; Design has none | **yes** (G-10 Draw, `Toolbar/Design-Draw`) |
| C7.1 | Pencil tool | [~] | Draft only; strokes aren't editable vectors | **yes** (G-10, G-13 Pen › Pencil) |
| C7.2 | Brush and brush styles | [~] | Draft highlighter only | **yes** (Brushes Ink / Marker / Points, "Stretch · Ink") |
| C7.3 | Custom brushes | [ ] | Nothing | no |
| C8.1 | Variable width tool | [~] | Pressure on Draft ink only | icon only (`vector/width-profile`) |
| C8.2 | Width profiles | [ ] | Nothing | icon only |
| C9.3 | Simplify vector | [ ] | Nothing | no |
| C9.4 | Offset vector | [ ] | Nothing | icon only (`vector/offset`) |
| C9.5 | Swap fill and stroke | [ ] | Nothing | no |
| C10.1 | Pattern fill or stroke | [ ] | No pattern `FillKind` | **yes** (picker fill-type row: pattern) |
| C10.2 | Radial and linear repeat | [ ] | Nothing | no |
| C11.1 | Text on a path | [ ] | Nothing | **yes** (G-13 Text › Text on path) |
| C12.1 | Import SVG as vectors | [~] | SVG stays one media image; not converted to layers | no |
| C12.2 | Vectorize image | [ ] | Nothing | no |

### D. Fill, stroke, effects and images

56 · [x] 12 · [~] 23 · [ ] 20 · n/a 1 (summary table: 12 / 21 / 22 / 1 → 0 / +2 / −2 / 0).

Changed rows vs the file's row marks: D3.2 `[ ]` → `[~]` (colour variables exist and bind from fill/stroke rows,
`inspector/design/tokens.rs`; no "sample and create" flow); D7.9 `[ ]` → `[~]` (effects now exist and paint in
list order; no reorder, no fixed Figma order). D1.2's note "no colour variables yet" is stale. `paint.rs` is
otherwise unchanged since the 2026-11-26 rows.

| Id | Function | Status | What is missing | In Pencil? |
|:--|:--|:--|:--|:--|
| D1.1 | Manage and stack fills | [~] | No drag to reorder fills | no |
| D1.3 | Gradients | [~] | Linear and radial only; no angular; stops edited as rows, no gradient bar | **yes** (G-07 gradient bar, angular) |
| D1.4 | Diamond gradient | [ ] | No `FillKind` | **yes** |
| D1.5 | Mesh gradient | [ ] | No `FillKind` | no |
| D1.6 | Pattern fill | [ ] | No `FillKind` | **yes** |
| D2.1 | Colour picker | [~] | egui's stock HSVA picker (`tokens.rs:94`); no fill-type tabs, Custom/Libraries, page colours | **yes** (G-07 `Popover/ColorPicker`) |
| D2.2 | Colour models | [~] | No format select (Hex/RGB/HSL), no HSB input, no P3 | **yes** (format select in G-07) |
| D2.3 | Contrast check | [~] | `design_check` reports text under 4.5:1 for agents; no checker in the app | no |
| D3.1 | Eyedropper | [~] | Only in Draft's `color_picker.rs`; not in Design colour fields, no `I` key | **yes** (G-07 eyedropper) |
| D3.2 | Sample and create styles or variables | [~] | Variables exist; no "create variable from this colour", no colour styles | **yes** (Local styles "+") |
| D4.1 | Selection colors | [ ] | Multi-selection shows no colours | no |
| D5.1 | Stroke paints | [~] | One solid stroke; no multiple, hidden or gradient strokes | no |
| D5.3 | Per-side weight | [~] | One width | **yes** (`stroke/per-side`) |
| D5.5 | Arrowheads | [~] | Connectors only, not paths | **yes** (arrow/triangle/circle/diamond caps) |
| D5.6 | Joins, miter angle | [~] | Canvas draws round joins (bevel as miter); no miter angle | no |
| D5.8 | Width profile | [~] | Draft ink pressure only | icon only |
| D5.9 | Brush stroke | [~] | Draft pencil and highlighter only | **yes** (G-10 brushes) |
| D5.10 | Dynamic stroke | [ ] | Nothing | no |
| D5.12 | Scale vs resize strokes | [~] | Multi-selection scale box keeps widths | no |
| D6.2 | Per-corner radius | [ ] | One radius | **yes** |
| D6.3 | Corner smoothing | [ ] | Nothing | icon only |
| D7.4 | Layer blur | [~] | Canvas approximates with copies; SVG exact | no |
| D7.5 | Background blur | [~] | Stored, not drawn on canvas ("Soon", `design_paint.rs:518`), no SVG form | **yes** (EffectMenu) |
| D7.6 | Glass | [ ] | No `EffectKind` | **yes** (EffectMenu) |
| D7.7 | Noise | [ ] | No `EffectKind` | **yes** (EffectMenu) |
| D7.8 | Texture | [ ] | No `EffectKind` | **yes** (EffectMenu) |
| D7.9 | Effect render order | [~] | List order only, no reorder | no |
| D8.1 | Shader fill | [ ] | None | icon only (`shader`) |
| D8.2 | Shader effect | [ ] | None | icon only |
| D8.3 | Shader catalogue | [ ] | None | no |
| D8.4 | Shader parameters | [ ] | None | no |
| D8.5 | Animated shaders | [ ] | None | no |
| D9.2 | Layer blend mode | [~] | 16 modes stored and in SVG; canvas doesn't blend ("Soon", `design_paint.rs:546`) | **yes** (shown working in `Props/Appearance`) |
| D9.3 | Fill and stroke blend mode | [ ] | None | no |
| D9.4 | Effect blend mode | [ ] | None | no |
| D9.5 | Blend mode catalogue | [~] | Same as D9.2: not drawn on canvas | no |
| D10.1 | Add images | [~] | In Design an image is a media card, not a rectangle with an image fill; SVG stays one image | no |
| D10.2 | Place in batch | [~] | Grid on drop; no place-by-click cursor with counter | no |
| D10.5 | Rotate image fill 90° | [ ] | Only the item rotates | no |
| D10.6 | Image adjustments | [~] | Brightness, contrast, saturation only; not on image fills | no |
| D10.8 | Video and GIF fill | [~] | Media cards only, not a fill | **yes** (picker fill-type row: video) |
| D10.9 | Remove background | [ ] | Skipped (no local model) | no |
| D10.10 | Vectorize image | [ ] | None | no |

### E. Text and typography

53 · [x] 26 · [~] 9 · [ ] 18 · n/a 0 (summary table: 22 / 9 / 22 / 0 → +4 / 0 / −4 / 0).

Changed rows vs the file's row marks: E3.2 `[~]` → `[x]` (italic labels load the italic faces,
`design/typefaces.rs:10`); E7.2 `[~]` → `[x]` (Google Fonts catalogue, download on first use,
`fc-fonts/src/obtain.rs`); E7.4 `[ ]` → `[~]` (installed first, then Google Fonts; licence bits decide copying);
E8.3 `[ ]` → `[~]`; E8.4 `[ ]` → `[x]` (`Icon` item, `icon_search`, `design/icon_picker.rs`); E12.2 stays `[~]`
with a new reason (project text styles, `design/styles.rs`); E12.3 `[ ]` → `[x]` (font size, font family `"$name"`,
text colour and text style bind to variables, `inspector/design/bindings.rs`).

Caveat on E5.1–E5.3 (kept `[x]`): lists draw on the canvas through the rich text layout, but Design's measuring,
`design_check` and SVG export read the label as plain text (`design_tree/text.rs:16`), and `design_apply` `text`
is plain. A list in a Design label may measure and export differently from what the canvas shows. Not verified.

| Id | Function | Status | What is missing | In Pencil? |
|:--|:--|:--|:--|:--|
| E1.3 | Multi-edit text | [ ] | One text at a time | no |
| E1.4 | Text on a path | [ ] | Nothing | **yes** (G-13 Text on path) |
| E1.5 | Non-typographic properties | [~] | Text takes effects and blend, not fills (`paint::takes_fills`): no stroke, gradient or image on glyphs | no |
| E2.4 | Vertical trim | [ ] | Nothing | no |
| E3.3 | Font size | [~] | Per label and variable-bindable; no per-span size | no |
| E3.8 | Wrap style (balance, pretty) | [ ] | Nothing | no |
| E3.9 | Type settings panel and preview | [ ] | Nothing | **yes** (`Props/Typography` OpenType button) |
| E4.2 | Paragraph indent | [ ] | Nothing | no |
| E4.3 | Hanging quotes | [ ] | Nothing | no |
| E5.4 | List spacing | [ ] | Nothing | no |
| E5.5 | Hanging lists | [ ] | Nothing | no |
| E5.6 | Bullet and counter style | [ ] | Numbers only | no |
| E6.1 | Number options | [ ] | egui can't pick OpenType features | **yes** (OpenType panel) |
| E6.2 | OpenType features | [ ] | Same | **yes** |
| E6.3 | Variable fonts | [ ] | Faces per weight; no axes | no |
| E7.4 | Source priority and version conflicts | [~] | Order and licence handled; no version conflict notice | no |
| E7.5 | Missing fonts | [~] | `design_check` reports them (agents); no list or bulk replace in the app | no |
| E7.6 | Fallback font | [~] | No Noto CJK or RTL fallback | no |
| E8.2 | Smart quotes and symbols | [ ] | Nothing | no |
| E8.3 | Icon fonts | [~] | Uploaded and installed fonts now draw on labels; icon-font ligatures and private-use glyphs not checked | no |
| E9.3 | Preview, follow, edit links | [~] | No hover URL preview; edit only in source | no |
| E10.1 | RTL and bidi | [ ] | egui has no bidi | icon only (`rtl`) |
| E10.2 | CJK text | [ ] | No CJK font or fallback | no |
| E11.1 | Flatten text | [ ] | `vector_flatten` takes shapes, not text | icon only (`to-vector`) |
| E11.2 | Outline text | [ ] | Same | icon only |
| E12.1 | Mixed styles in one layer | [~] | Per-span bold, italic, colour, link; no per-span font, size or spacing | no |
| E12.2 | Apply text styles | [~] | Styles apply from Assets and the Variables section; the app can't create or edit one (only `variables_set` `text_styles` over MCP); no colour or effect styles | **yes** (Local styles: Colours, Text, Effects, "+") |

---

### Original priority list for a usable Design mode

My judgment, ranked by how often a Figma user hits the gap in a normal screen-design session:

1. **Page separators** (A2.1): built and exercised in DA11; people pass pending.
2. **A real colour picker** (D2.1, D2.2, D3.1, D1.3, `[~]`): fill-type tabs, a gradient bar with stops, hex/alpha
   and format fields, the eyedropper. Design uses egui's stock picker today. Pencil G-07.
3. **Editing a multi-selection** (B5.1 `[~]`, D4.1 `[ ]`): shared fill, stroke and size fields with a "mixed"
   state, and Selection colors. Today several layers can only be aligned, grouped, combined or exported. Pencil
   has the mixed state.
4. **Local styles made in the app** (E12.2 `[~]`, D3.2 `[~]`): creating and editing text styles, plus colour and
   effect styles. Text styles exist, but only an agent can create one. Pencil: Local styles panel.
5. **Per-corner radius** (C2.2, D6.2, `[ ]`), and radius on polygons. Pencil `Props/Appearance`.
6. **Complete vector editing** (C5.3, C5.6, C5.9, C5.7, C5.8): select several points, independent handles
   (mirror modes), delete and heal, cut, and the VectorEdit bar with Done. Today you can move, add and delete one
   point at a time. Pencil G-09.
7. **Background blur and blend modes drawn on the canvas** (D7.5, D9.2, `[~]`): both are saved and exported but
   not drawn, so what you see differs from the export. No Pencil work is needed; the kit already shows them.
8. **Frame selection, Resize to fit and Ungroup frame** (B3.4): built and exercised in DA-T3; people pass pending.

Close behind: flip as a real property with rotate 90° (B6.6), 1/10 nudge (A11.2; it is 4/40 today), Alt to draw
from the centre (C1.1), arrowheads on paths (C1.4, D5.5), and number fields that take equations (B6.7).

---

## Design recount, part 2: F, G, H, I, K and the shortcut table J

Read-only recount of `docs/design-gap.md` rows against the code on disk (2026-12-02). Nothing was built, run or
edited; every status comes from reading the code (fc-core, fc-app, fc-mcp). The J table was recounted by a
sub-agent the same way.

Rule used for `[x]`: usable in the app's Design mode and, where it is an action, also an MCP tool. A function
that only an agent can do (for example defining component properties through `design_apply`) is `[~]`. Rows the
old doc held at `[~]` only because "no passing scenario uses it yet" are `[x]` here when both sides exist.

"Old" in each count line is the part's row in design-gap.md's **Summary table** (lines 29-41). Several rows below
that table had already been edited after Design v2 while the table was not, so the change shown is against the
table.

### Totals

| Part | Functions | [x] | [~] | [ ] | n/a | Needs server | Old table (x/~/ /n/a) | Change in [x] |
|:--|--:|--:|--:|--:|--:|--:|:--|--:|
| F Auto layout and layout | 43 | 28 | 7 | 6 | 2 | 0 | 17 / 7 / 17 / 2 | +11 |
| G Components | 63 | 20 | 13 | 29 | 1 | 0 | 1 / 7 / 54 / 1 | +19 |
| H Styles, variables, libraries | 46 | 15 | 11 | 18 | 2 | 0 (libraries are local-first) | 3 / 12 / 29 / 2 | +12 |
| I Collaboration, history, import | 54 | 10 | 12 | 32 | 0 | 20 (+2 mixed) | 5 / 9 / 40 / 0 | +5 |
| K Export to SVG and code | 16 | 8 | 6 | 1 | 1 | 0 | 2 / 2 / 11 / 1 | +6 |
| **F-K** | **222** | **81** | **49** | **86** | **6** | **20** | 28 / 37 / 151 / 6 | +53 |

Shortcuts (J): same key **61**, other key **17**, none **100** of 178 (old summary 34 / 16 / 128).

---

### F. Auto layout and layout

43 functions · [x] 28 · [~] 7 · [ ] 6 · n/a 2 · needs server 0. Old table: 17 / 7 / 17 / 2 → [x] +11, [~] 0,
[ ] −11.

Changed from the doc's rows: F2.4 `[ ]`→`[x]` (frames nest, with fill and hug, so Pencil's table pattern works),
F13.1 `[ ]`→`[x]` (an instance overrides gap, padding and any layout prop; it refuses added, moved or deleted
layers, which is Figma's rule: `design_tree/apply/components.rs:316-331`, `apply.rs:633-641`), F9.4 and F9.9
`[ ]`→`[~]`.

| Id | Function | Status | What is missing | Local or server |
|:--|:--|:--|:--|:--|
| F1.2 | Suggest auto layout | [ ] | Nothing infers a layout. Shift+A (`layout_wrap`) guesses flow and gap for a selection, but not nested containers (Figma's Suggest) | Local |
| F3.2 | Auto gap and distribution | [~] | `Distribution` is Packed or SpaceBetween only (`auto_layout.rs:80-86`); no space-around or evenly | Local |
| F4.2 | On-canvas padding and gap handles | [~] | Bands with values are drawn (`design/overlay.rs`); they can't be clicked or dragged | Local |
| F5.2 | Text baseline alignment | [ ] | No baseline option in the layout model | Local |
| F6.5 | Fallback size for dynamic sizes | [ ] | No `fit_content(100)` style fallback | Local |
| F8.1 | Reorder children | [~] | Layers panel and `design_move` reorder; arrow keys don't move a child in the flow, no drag inside the flow on the canvas | Local |
| F8.2 | Add children by dragging | [~] | A drop inside an auto layout frame joins at the end of the flow; no insertion slot under the pointer | Local |
| F8.3 | Duplicate inside the flow | [~] | `design_apply` `copy` places the copy right after the original (`apply.rs:368-372`); the app's Ctrl+D (`ItemsDuplicate`) appends it at the end | Local |
| F8.5 | Canvas stacking (first/last on top) | [ ] | No stacking option on a frame | Local |
| F9.3 | Reorder tracks | [ ] | Tracks can be rewritten through MCP, but content doesn't move with a track; no UI | Local |
| F9.4 | Delete tracks | [~] | Lowering Cols/Rows drops the last track; MCP can rewrite the list. No per-track delete, spanning children aren't re-fitted | Local |
| F9.9 | Add, move and swap grid objects | [~] | `grid_column` / `grid_row` move a child to a cell (MCP, `spec.rs:335-337`); the panel only has spans (`inspector/design/grid.rs:66`); no drawing into a cell, drag to a cell or swap gesture | Local |
| F10.1 | Include stroke in layout | [ ] | Layout uses item boxes; stroke width never counts (`auto_layout*` has no stroke) | Local |

---

### G. Components

63 functions · [x] 20 · [~] 13 · [ ] 29 · n/a 1 · needs server 0. Old table: 1 / 7 / 54 / 1 → [x] +19,
[~] +6, [ ] −25.

What exists (`fc-core/src/components.rs`, `design_tree/apply/components.rs` + `components/spec.rs`, app
`design/components.rs`, `inspector/design/component.rs`): mains, sets, instances and parts; overrides by key path;
boolean, text and instance-swap properties; variants; detach; reset; Assets "Components" list with search; purple
marks; Ctrl+Alt+K and Ctrl+Alt+B.

The main gap: **the app can use components but not author most of them.** Properties are defined only in
`component_create` / `component_combine` (`property_definitions`), and `component_create` refuses a frame that is
already a main (`apply/components.rs:40-41`), so a property can't be added or changed later, even by MCP.
Combine as variants has no app entry. The main section in the panel lists properties read-only
(`inspector/design/component.rs:113-135`).

Changed from the doc's rows: G2.5, G3.5, G3.6, G5.1, G11.3 → `[x]`; G7.1, G7.2, G8.2, G8.3, G8.4 `[x]`→`[~]`
(app can't create them); G1.3, G1.4, G8.9, G10.1, G11.2 → `[~]`; G3.7 `[~]`→`[ ]` (synced copies are not
components).

| Id | Function | Status | What is missing | Local or server |
|:--|:--|:--|:--|:--|
| G1.2 | Create several components at once | [~] | MCP: several `component_create` ops in one call. App: Ctrl+Alt+K with several items wraps them into one component (`design/components.rs` `wrap_ops`) | Local |
| G1.3 | Turn a component back into a layer | [~] | Undo, or Figma's route (instance → detach → delete). No direct toggle like Pencil's Ctrl+Alt+K | Local |
| G1.4 | Delete and restore a main | [~] | Deleting a main leaves instances as they were ("Missing main component" in the panel); no Restore main component | Local |
| G1.6 | Component derived from an instance | [ ] | Nothing | Local |
| G2.3 | Component details modal and playground | [ ] | Nothing | Local |
| G2.4 | Quick insert from the keyboard | [ ] | The actions menu (Ctrl+/) lists actions and tools, not components | Local |
| G3.4 | Replace nodes inside an instance | [ ] | `replace`, `move`, `delete` inside an instance are refused (`apply.rs:381-387`, `633-641`) | Local |
| G3.7 | Push overrides to the main | [ ] | No "Push changes to main". Draft's synced copies (DR4.6) are a separate mechanism | Local |
| G4.1 | Instance menu | [~] | Panel has variant selects and instance-swap property selects; no swap of the instance's own main in the app (MCP `instance_set` `component` does it) | Local |
| G4.2 | Replace by dragging from Assets | [ ] | Assets drag always drops a new instance | Local |
| G4.3 | Replace with quick insert | [ ] | No quick insert | Local |
| G4.4 | Swap from the context menu | [ ] | No component entries in the context menu | Local |
| G4.5 | Bulk library swap | [ ] | No libraries (H6) | Local |
| G7.1 | Component set | [~] | Sets are drawn, listed and laid out (wrap auto layout, `apply/components.rs:104-121`); creating one is MCP only (`component_combine`) | Local |
| G7.2 | Variant properties and values | [~] | Shown read-only in the app; set only through MCP (`variant` on `component_create`) | Local |
| G7.4 | Create variants | [ ] | No "+ Add variant" on a set | Local |
| G7.5 | Combine as variants | [~] | MCP `component_combine` only; no app entry | Local |
| G7.9 | Manage variant properties and values | [ ] | No rename or reorder of variant properties or values | Local |
| G7.10 | Multi-edit variants | [ ] | Nothing | Local |
| G8.2 | Boolean property | [~] | App switches values on instances; defining the property is MCP only, at creation | Local |
| G8.3 | Text property | [~] | Same as G8.2 | Local |
| G8.4 | Instance swap property | [~] | Same as G8.2 | Local |
| G8.5 | Preferred instances | [ ] | Swap select lists every main | Local |
| G8.6 | Change a layer's linked property | [ ] | Nothing | Local |
| G8.7 | Change a property's default | [ ] | Nothing (`component_create` refuses an existing main) | Local |
| G8.8 | Unlink, rename, reorder, delete properties | [ ] | Nothing | Local |
| G8.9 | Expose nested instances | [~] | Overrides reach a nested instance's `properties` by key path (MCP); the app panel doesn't show nested properties | Local |
| G9.1-G9.11 | Slots (create, settings, preferred, limits, content, layer rules, hide, reset, remove, properties, migrate) | [ ] ×11 | No slot concept in `components.rs` | Local |
| G10.1 | Name components | [~] | Assets list searches by name; no `/` grouping | Local |
| G10.2 | Organise by file structure | [ ] | Assets list is flat (no pages exist, kit G-02) | Local |
| G10.3 | Description and documentation link | [ ] | No description field on a main | Local |
| G11.2 | Breaking and non-breaking changes | [~] | Overrides follow key/name matching, so the rules apply; no deprecation note (needs G10.3) | Local |

---

### H. Styles, variables and libraries

46 functions · [x] 15 · [~] 11 · [ ] 18 · n/a 2 · needs server 0. Old table: 3 / 12 / 29 / 2 → [x] +12,
[~] −1, [ ] −11.

What exists: variables (colour, number, string, boolean) with collections, modes, groups, aliases, rename and
remove (`fc-core/src/variables.rs`), the Variables window (`design/variables.rs`: create, remove, rename, modes,
search, alias for colours), bindings (fill, stroke, colour, stroke width, radius, font size, gap, padding,
visible, font family, text style: `variables.rs:120-150`), text styles (`variables/text_styles.rs`), the
Assets tab's text styles (`design/styles.rs`).

App gaps that set several rows to `[~]`: text styles are applied in the app (Assets click, "Text style" select
in `inspector/design/bindings.rs:116`) but created, edited and removed only through MCP (`variables_set`
`text_styles`, `remove_text_styles`). The app's number bindings are radius, gap, padding, font size and
visibility; stroke width and font family bind only through MCP.

Changed from the doc's rows: H1.4, H3.2, H4.5 → `[x]`; H1.1, H1.2, H4.4 `[x]`→`[~]`; H1.6, H8.1 `[ ]`→`[~]`;
H2.5 `[~]`→`[ ]` (design variables have no scope; the old note was about project colours).

| Id | Function | Status | What is missing | Local or server |
|:--|:--|:--|:--|:--|
| H1.1 | Style types and model | [~] | Text styles only; no colour, effect or layout-grid styles | Local |
| H1.2 | Create styles | [~] | MCP only (`variables_set` `text_styles`); no "+ add style" in the app | Local |
| H1.5 | Edit a style | [~] | Edits reach every text (core); no edit UI in the app | Local |
| H1.6 | Organise styles | [~] | Assets lists text styles with search; no folders, reorder or Local styles panel | Local |
| H1.7 | Copy, duplicate, delete, move styles | [~] | Remove by MCP (`remove_text_styles`); no duplicate or move; nothing in the app | Local |
| H2.3 | Create, duplicate, copy, delete variables | [~] | Create, rename, remove in the window and MCP; no duplicate or copy | Local |
| H2.4 | Edit variables (panel, bulk) | [~] | Values edit in the window; no description, no bulk edit of several rows | Local |
| H2.5 | Variable scoping | [ ] | Every colour variable shows in every colour picker; no per-property scopes | Local |
| H2.9 | Import and export tokens (DTCG JSON) | [ ] | Nothing (code export writes CSS custom properties only) | Local |
| H2.10 | Variables when copying between files | [~] | `project_duplicate` copies all variables (project info is cloned); a paste into another project keeps resolved values but loses bindings, no conflict dialog | Local |
| H2.11 | Extended collections (multi-brand) | [ ] | Nothing | Local |
| H3.4 | Mode conflicts | [ ] | Needs libraries | Local |
| H3.5 | Variables in variant properties | [ ] | Variants exist; a variant value can't be a variable | Local |
| H4.2 | Colour variables | [~] | Bind fill, stroke, text and icon colour; not gradient stops, image or shadow colours | Local |
| H4.4 | String variables | [~] | Only a text's font family, MCP only; no text content binding | Local |
| H4.6 | Variables inside styles | [ ] | Text style fields are plain numbers and names | Local |
| H6.1-H6.5, H6.7-H6.12 | Libraries (publish, updates, hide, unpublish, add/remove, review updates, swap, move, paste across, descriptions, analytics) | [ ] ×11 | Nothing. Projects in one workspace share only `assets/` by hash. Local-first: a library can be another project of the workspace; sharing with other people later needs a server | Local (sharing: server) |
| H7.1 | UI kits and bundled systems | [ ] | Templates exist (DR9, `templates/system/`) but are Draft boards; no Design kit | Local |
| H8.1 | Check designs | [~] | `design_check` (MCP only) finds contrast, overflow, clipping, missing fonts and icons (`design_tree/check.rs`); no check against variables (raw values that match a token), nothing in the app | Local |

---

### I. Collaboration, history and import

54 functions · [x] 10 · [~] 12 · [ ] 32 · n/a 0 · **needs server 20** (+2 mixed) · local 22. Old table:
5 / 9 / 40 / 0 → [x] +5, [~] +3, [ ] −8.

What changed since the doc: version history (`fc-core/src/versions.rs`, app `versions/`, MCP `version_list`,
`_save`, `_compare`, `_restore`, `_delete`, `history_list`, `history_transaction_undo`) with hourly and pre-agent
automatic versions and rename; a local Share modal (`topbar/share.rs`); a one-file project archive
(`project_export` / `project_import`, `project_archive.rs`); item reactions (`reaction_set`). Comments are still
Draft cards (`kinds/comment.rs`); the Design toolbar offers no Comment tool (`design/mod.rs:211-228`).

Changed from the doc's rows: I5.2, I5.3, I5.5, I5.8, I5.9 → `[x]`; I4.1, I4.9, I5.4 `[ ]`→`[~]`.

| Id | Function | Status | What is missing | Local or server |
|:--|:--|:--|:--|:--|
| I1.1 | Real-time co-editing | [~] | Agents edit live over the socket (`remote.rs`); no second person | Server |
| I1.2 | Avatars, cursors, multiplayer tools | [ ] | Top bar shows the people list, not presence (`topbar.rs:451`). An agent cursor could be drawn locally | Server (agent cursor: local) |
| I1.3 | Follow someone | [ ] | Nothing | Server |
| I1.4 | Spotlight | [ ] | Nothing | Server |
| I1.5 | People limits per file | [ ] | Nothing | Server |
| I2.1 | Cursor chat | [ ] | Nothing | Server |
| I2.2 | Audio | [ ] | Nothing | Server |
| I2.3 | Stamps, emotes, high five | [ ] | Item reactions exist (`reactions.rs`), not on-canvas stamps | Server |
| I3.1 | Comment mode | [~] | Draft toolbar has a Comment tool; Design doesn't offer it; no `C` key | Local |
| I3.2 | Create and anchor a comment | [~] | Comment card at a point; no pin anchored to a layer, text range or region | Local |
| I3.3 | Content: formatting, emoji, images | [~] | Markdown and `:` emoji; no image attachments | Local |
| I3.4 | Mentions | [~] | `@` over the people list; no agents in the list, no notifications | Mixed (list: local; notify others: server) |
| I3.5 | Threads: reply and react | [~] | Replies work; reactions are per item (the card), not per message | Local |
| I3.6 | Show and hide comments | [~] | Resolved fold and dim; no hide-all, no clusters | Local |
| I3.7 | Comment list | [ ] | No comments panel (kit 52 designs it) | Local |
| I3.11 | Comments when the anchored layer changes | [ ] | No anchoring | Local |
| I3.12 | Unread, link, notifications | [ ] | No unread state, no Copy link on a comment, bell disabled | Mixed (unread, link, local notices: local; others: server) |
| I4.1 | Share dialog and model | [~] | Local modal: you, agents over MCP, `fc://` link, MCP config; invite and public link "Soon" | Server |
| I4.2 | Permission levels | [ ] | No roles | Server |
| I4.3 | Link access | [ ] | Nothing | Server |
| I4.4 | Invite people | [ ] | Invite row disabled | Server |
| I4.5 | Permissions inherited from folders | [ ] | Nothing | Server |
| I4.6 | Request edit access | [ ] | Nothing | Server |
| I4.7 | Update the shared snapshot | [ ] | Nothing | Server |
| I4.8 | Revoke the link | [ ] | Nothing | Server |
| I4.9 | Open and download a shared design | [~] | One-file archive export/import exists; no shared link to open | Server |
| I5.4 | View an earlier version | [~] | `version_compare` lists differences; no view of the old state on the canvas | Local |
| I5.6 | Duplicate a version | [ ] | No "Duplicate as a new board/project" from a version | Local |
| I5.7 | Share a link to a version | [ ] | No version link | Server |
| I6.1 | Create a branch | [ ] | Nothing (`project_duplicate` is an independent copy) | Local |
| I6.2 | Share a branch | [ ] | Nothing | Server |
| I6.3 | Update from main | [ ] | Nothing | Local |
| I6.4 | Resolve conflicts | [ ] | Nothing | Local |
| I6.5 | Request a review | [ ] | Nothing | Server |
| I6.6 | Review a branch's changes | [ ] | Nothing (`version_compare` is the nearest) | Local |
| I6.7 | Merge a branch | [ ] | Nothing | Local |
| I6.8 | View and manage branches | [ ] | Nothing | Local |
| I6.9 | Branches and comments | [ ] | Nothing | Local |
| I6.10 | Incomplete merges or updates | [ ] | Nothing | Local |
| I7.1 | Import a Figma file (.fig) | [ ] | Nothing | Local |
| I7.2 | Import Sketch files | [ ] | Nothing | Local |
| I7.3 | Paste from other tools | [~] | SVG files import as one sanitised vector image (`svg.rs`); pasted SVG markup or Figma clipboard doesn't become layers | Local |
| I7.4 | Import web pages as layers | [ ] | A URL becomes a link card (`url_add`) | Local |
| I8.1 | Where each tool runs | [~] | Desktop app + `fc-mcp`; no web or mobile client | Local (web view planned) |

Server count: I1.1-I1.5, I2.1-I2.3, I4.1-I4.9, I5.7, I6.2, I6.5 = 20. Mixed: I3.4, I3.12.

---

### K. Export to SVG and code

16 functions · [x] 8 · [~] 6 · [ ] 1 · n/a 1 · needs server 0. Old table: 2 / 2 / 11 / 1 → [x] +6, [~] +4,
[ ] −10. (The part's own "Counts" line at the end, 0 / 0 / 15 / 1, is older still.)

Changed from the doc's rows: K4.3 `[ ]`→`[~]` (the actions menu has "Export as code…" and "Export as SVG…",
`design/actions.rs:83-84`). K1.3's note is out of date: image crops are now exported
(`export/svg/paint.rs:165`), and gradients, shadows, blur and blend modes are too (`export/svg/paint.rs:1-8`).

| Id | Function | Status | What is missing | Local or server |
|:--|:--|:--|:--|:--|
| K1.3 | Fidelity and limits | [~] | Background blur is left out (no SVG form); text stays `<text>`, no outline option | Local |
| K1.4 | Export a logo or icon | [~] | A frame's box is the `viewBox`; no export settings or "export assets" list (kit G-02 page Export designs one) | Local |
| K2.3 | Code quality | [~] | Code export still lists multi-fill paint and effects in `notes` instead of writing CSS gradients and shadows (`export/code.rs:20-23`) | Local |
| K3.1 | HTML + CSS + JS | [~] | No JS | Local |
| K3.3 | React + CSS | [ ] | Nothing. Components and variants (G) now exist, so props and variants could map to React props | Local |
| K4.3 | Menu and shortcut | [~] | Actions menu entries; no shortcut; context menu "Copy as" has SVG only | Local |
| K4.4 | Destination | [~] | A folder; no zip | Local |

---

### J. Keyboard shortcuts

178 shortcuts in Design mode: **same 61 · other 17 · none 100** (old summary 34 / 16 / 128; the old rows summed to
36 / 16 / 126 because the Transform header miscounted the two flips). 41 rows changed.

| Table | Old same/other/none (rows) | New |
|:--|:--|:--|
| Tools (20) | 7 / 2 / 11 | 10 / 1 / 9 |
| Selection (13) | 3 / 2 / 8 | 7 / 2 / 4 |
| Transform (18) | 5 / 3 / 10 | 6 / 3 / 9 |
| Layers (27) | 4 / 3 / 20 | 9 / 4 / 14 |
| View and zoom (23) | 5 / 1 / 17 | 8 / 0 / 15 |
| Text (12) | 3 / 3 / 6 | 4 / 2 / 6 |
| Components (10) | 0 / 0 / 10 | 3 / 0 / 7 |
| Vector editing (29) | 1 / 1 / 27 | 5 / 4 / 20 |
| Drawing (11) | 4 / 0 / 7 | 2 / 0 / 9 |
| Other (15) | 4 / 1 / 10 | 7 / 1 / 7 |

New bindings: F, L frame and line (`tool.rs:142-155`); Y, J polygon and star; Ctrl+Shift+K place image
(`design/mod.rs:72`); Ctrl+/ actions (`design/actions.rs:21`); Ctrl+click deep select (`canvas/pointer.rs:180`);
Enter / Shift+Enter children / parent (`design/pick.rs:114-150`, `canvas/selection_keys.rs:33`); Tab / Shift+Tab
siblings (`design/keys.rs:27`); Alt resize from centre (`canvas/drag.rs:445`); Ctrl+G, Ctrl+Shift+G,
Ctrl+Alt+M, Ctrl+E, Ctrl+Shift+O (`design/groups.rs:24-32`); Shift+A (`design/mod.rs:67`); Ctrl+R
(`design/keys.rs:47`); Ctrl+= / Ctrl+- canvas zoom (`canvas/mod.rs:102`, egui interface zoom off at
`theme.rs:610`); Ctrl+Shift+4 layout guides; Ctrl+\ hide interface (`topbar.rs:35`); Enter edits a text;
Ctrl+Alt+K, Ctrl+Alt+B (`design/components.rs:26-35`); point editing Enter/Esc/double-click/Delete
(`design/vector_edit.rs`); `?` shortcut reference; Ctrl+F find; Alt measure (`design/overlay.rs:41`).

Lost in Design: N (note), Arrow via C, freehand pencil and its two modifiers (Design has no Draw mode, kit G-10),
Ctrl+= interface scale (now in Settings).

Clashes still left in Design: Ctrl+Shift+H opens the dashboard (Figma: hide layer); Ctrl+Shift+↑/↓ reorder
layers while Ctrl+] / Ctrl+[ stay free; Ctrl+\ centres text while editing; Ctrl+Shift+O is Outline stroke
(Figma: Outlines view); Ctrl+Alt+P is Present (Figma: Pixel preview); Ctrl+K is search outside text. Unbound
gaps worth noting: Ctrl+0 (zoom 100 % in Pencil), Ctrl+] / Ctrl+[, Alt+W/A/S/D align, Shift+R rulers, Shift+I
quick insert, Ctrl+Alt+Shift+K go to main. Nudge is still 4 / 40 units (`canvas/selection_keys.rs:17-21`).

---

### Missing rows the Pencil kit already designs

From `docs/design/pencil-vs-app.md` Part C (screen G-02, G-06, G-07) and Part D (frame 52 Collaboration):

| Kit screen | Rows it designs |
|:--|:--|
| G-02 page panel: **Local styles** (Colours · n, Text · n, Effects · n, "+" add style) | H1.1 (colour and effect styles), H1.2, H1.5, H1.6 |
| G-02 page panel: page **Export** | K1.4 (export settings), part of K4.3 |
| G-02 **Pages** list (Page 1, Components) | G10.2 (organise components by page) |
| G-06 Assets: **Libraries** section and button ("Recipe app system · 24 components", "Icons · 377 icons"); component tiles with thumbnails | H6.1, H6.5, H6.7 (library list, add, updates), G4.2 (tiles to drag), G10.1 |
| G-07 colour picker: **Libraries** tab | H6.10 (library colours in another document) |
| 52 Comments panel with filters, pins, thread | I3.1 (`C`), I3.2, I3.6, I3.7, I3.12 (unread) |
| 52 Activity panel + Version menu (Show this version, Duplicate as a new board, Copy link) | I5.4, I5.6, I5.7 |
| 52 Share signed in, role menu, link access menu, no-access and view-only states | I4.1-I4.4, I4.6 (server) |
| 52 Presence avatars, hover card, follow, spotlight, cursors and cursor chat | I1.2, I1.3, I1.4, I2.1 (server; agent cursor local) |
| 52 Notifications panel | I3.12, I3.4 notifications (mixed) |

Nothing in the kit designs slots (G9), variant authoring (G7.4, G7.9), component property editing (G8.5-G8.8),
branching (I6), DTCG tokens (H2.9) or React export (K3.3).

---

### The 8 most important missing functions (my judgment, by Design weight)

1. **Author component properties in the app** (G8.2-G8.4 definitions, G8.7, G8.8). Today only an agent can
   define them, and only when the component is created.
2. **Create and combine variants in the app** (G7.4, G7.5, G7.9). Sets can't be made or extended without MCP.
3. **Instance swap in the app** (G4.1-G4.4): the instance's own main, from the panel, the context menu and the
   Assets drag. MCP `instance_set` can already do it.
4. **Local styles**: create and edit text styles in the app, plus colour and effect styles (H1.1, H1.2, H1.5,
   H1.6). The kit's page panel designs it.
5. **Libraries across projects** (H6.1, H6.5, H6.7, H6.10). The kit's Assets and colour picker design it; local
   first, sharing with people later.
6. **Slots** (G9.1-G9.11). Missing entirely, not in the kit.
7. **Anchored comments and a comments panel usable in Design** (I3.1, I3.2, I3.7). All local; the kit designs it.
8. **React + CSS export** (K3.3), now that components and variants exist to map to props.

Runners-up: DTCG token import/export (H2.9), stroke in layout (F10.1), view and duplicate a version (I5.4, I5.6),
paste from Figma as layers (I7.3).

### Limits of this recount

- Read the code only. The app was not run, so "usable in the app" means the UI code exists and emits the command.
- Spot checks only for `[x]` rows the doc had already updated (F2.3, F9.x, G2.x, H2.x); they were not re-read line by
  line.
- G2.5 (a duplicated instance stays an instance) and G2.7 in the app were taken from `items/mod.rs:249-260` and the
  sync code, not from a test run.

---

## Draft (mood board) recount against today's code

Read-only recount, `main` at `79974b1` (2026-12-02), working tree clean. Source list: every `[ ]` and `[~]` in
`docs/TODO.md` §0.4, §1 and DR1–DR18 (lines 56–816), checked against the code. Nothing was built or run, so
"Built" means "the code exists", not "a scenario passed".

How items are counted: one item per open function. A `[~]` line with an inline `[ ]` for the same gap counts once.
Header lines whose sub-lines are listed (DR10.2, DR10.4, DR16.4 …) are not counted. Markers in the file: 199
(`[ ]` 154, `[~]` 45, DR19 included).

- **Built**: the code does it, the line is still open (stale tick).
- **Partial**: some of it is there; the table says what is missing.
- **Missing**: not there, and can be built locally now.
- **Server**: needs accounts, members, sync or a hosted service (DR10 roles, invites, real time; DR16.1–16.3 remote
  transport, authorisation and connection management; DR19 quotas).

Some ticked lines carry a "Left:" note or a ponytail. Those are listed after each table under "Also left in ticked
lines" and are **not** in the counts.

### Totals

| | Open in TODO | Built, unticked | Partial | Missing (local) | Server only |
|:--|--:|--:|--:|--:|--:|
| §0.4, §1, DR1–DR18 | 154 | 27 | 40 | 36 | 51 |
| DR19 (cloud quotas) | 6 | 0 | 0 | 0 | 6 |

Local missing by priority: **P0 13** (12 plus the §0.4 principle, counted as P0; DR4.1.3 is an owner decision),
**P1 14**, **P2 7**, no priority 2 (DR17).

---

### §0.4 Architecture principles
Open 3 · built 0 · partial 0 · missing 1 · server 2

| Id | Function | Priority | Status | What is missing | Where |
|:--|:--|:--|:--|:--|:--|
| §0.4.1 | Operation record saved with the project | P0 (principle) | Missing | `Journal` is memory only and is lost on restart. It feeds DR10.8 activity and DR16.4.6 | `fc-core/src/journal.rs`; not referenced by `project.rs` or `autosave.rs` |

Server: permissions per agent (DR16.2), continuous sync between users (DR10.6).

### §1 Data model
Open 4 · built 3 · partial 0 · missing 0 · server 1

- Built: 1.2 commands to hide, label, react and sync (`layer_hide` works on any item, `fc-core/src/layers.rs:46–89`;
  `label_assign`, `reaction_set`, `items_synced_copy`); 1.3 board shortcuts and synced copies (DR2.4, DR4.6); 1.3
  free positions inside a free wall (`kinds/free_wall.rs`).
- Server: 1.1 entities. The local ones it lists as missing (template, guide) now exist (`templates/`,
  `GuideStep`). What is left is owner, members, roles, notifications and agent connections.

### DR1 Projects and entering Draft
Open 4 · built 0 · partial 0 · missing 1 · server 3

| Id | Function | Priority | Status | What is missing | Where |
|:--|:--|:--|:--|:--|:--|
| DR1.4.1 | Dashboard thumbnail from a cached board thumbnail | P1 | Missing | The board card and the dashboard card each walk up to 200 child items every frame. Neither is cached | `canvas/cards/board.rs:168` `paint_thumbnail`, `dashboard/card.rs` |

Server: DR1.1.2 project creation behind a permission, DR1.2 view state per real user, DR1.6 delete is owner only.

### DR2 Boards and hierarchy
Open 4 · built 0 · partial 0 · missing 3 · server 1

| Id | Function | Priority | Status | What is missing | Where |
|:--|:--|:--|:--|:--|:--|
| DR2.2.6 | Open a board in a new window | P0 | Missing | Needs a second egui viewport with its own `CanvasState` and media cache over one `ws` | `main.rs` has one viewport |
| DR2.3.4 | Project tree: documents in the tree, open in another window | P0 | Missing | Pages are not listed in the tree (depends on DR5.3.8); no second window (DR2.2.6) | `projects.rs`, `projects/` |
| DR2.3.5 | OS registration of the `fc://` scheme | P0 | Missing | No `.desktop`/`x-scheme-handler` and no Windows/macOS registration. Only `fc://board/` links parse on the command line | `boards/mod.rs:332` `board_from_args` |

Server: DR2.5 permission check on both sides of a move.

### DR3 Canvas
Open 4 · built 1 · partial 1 · missing 1 · server 1

- Built: DR3.3.4 fit the selection from the zoom menu ("Zoom to selection", Shift+2; `topbar.rs:521`, `:671`).

| Id | Function | Priority | Status | What is missing | Where |
|:--|:--|:--|:--|:--|:--|
| DR3.5.3 | Smart guides while resizing | P1 | Partial | Resize snapping to guides only runs on Design boards. Draft has guides only while moving | `design/guides.rs:105–116` (`is_design_board` check), called from `canvas/drag.rs:488` |
| DR3.7 | Double-click note setting persisted | P1 (DR18) | Missing | `ViewPrefs` (double-click, avoid overlaps, minimap) live in the session only. Settings › Canvas has no row for them | `canvas/view.rs:37–45`, `settings/canvas.rs:14` ponytail |

Server: DR3.1 "sync only near the view".

### DR4 Item operations
Open 1 · built 0 · partial 0 · missing 1 · server 0

| Id | Function | Priority | Status | What is missing | Where |
|:--|:--|:--|:--|:--|:--|
| DR4.1.3 | Settle the one-key tool keys (appendix A) | P0 | Missing (owner decision) | Spec keys T/R/H/D/L clash with ours (T Text, R Rectangle, H Hand) | `tool.rs` `TOOLS`, `shortcuts.rs` |

### DR5 Item kinds
Open 22 · built 4 · partial 10 · missing 5 · server 3

- Built: DR5.5.4 draw on an image (a drawing's `attached_to`; the leftovers are DR5.17.6). DR5.14.6 a page per row:
  create, attach, detach, title sync and open all exist (`table_row_page_create`, `table_row_page_attach`). DR5.15 /
  5.15.3 ticket labels from the project list: the ticket panel has a labels row (`cards/kanban/detail.rs:144`) and
  labels have a manager (DR7.4). DR5.17.5 copy/paste carries stuck drawings (`fc-core/src/items/clip.rs:4`, `:120`),
  and so does a move to another board (`board_move_items`, DR2.2.7).
- Server: DR5.13.5 email/push and real invites, DR5.21.11 presence inside a space, DR5.21.14 space permissions.

| Id | Function | Priority | Status | What is missing | Where |
|:--|:--|:--|:--|:--|:--|
| DR5.3.3 | Large page editor | P0 | Partial | No video block in the rich text dialect. No deep link to a page from outside the app (the CLI only parses `fc://board/`) | `page_editor.rs`, `boards/mod.rs:332` |
| DR5.3.7 | Export a page | P0 | Partial | Markdown and text only; no PDF or Word | `page_export` (`fc-mcp/src/tools/page.rs:74`) |
| DR5.3.8 | Document outside any board, in the project tree | P1 | Missing | The plan (`BoardKind::Pages`, `project_page_create`) is not started | — |
| DR5.5.6 | Remove an image's background | P2 | Missing | No local model | — |
| DR5.7.1 | Large page-by-page PDF viewer | P1 | Missing | The card shows one page with arrows; there is no viewer | `media/pdf.rs` |
| DR5.8.1 | YouTube/Vimeo player inside the board | P1 (owner P0) | Missing | Plays in a mini browser window. A `wry` webview over the card is the owner's open decision | `web/player.rs` |
| DR5.8.3 | Grab a frame from a web video | P1 (owner P0) | Partial | Works for uploaded video. YouTube/Vimeo waits for the owner's decision (thumbnails or a screen capture) | `video_frame_grab` |
| DR5.17.2 | Pen pressure | P1 | Missing | egui reports no pressure on most platforms | `canvas/draw_mode.rs`, `ink.rs` |
| DR5.17.6 | Drawing on an image follows crop and download | P1 | Partial | Strokes are not cropped with the image and are not baked into "Download original" | `kinds/image.rs` and `image_viewer/` have no `attached_to` handling |
| DR5.21.3 | Design space card: empty state | P0 | Partial | Uses the board card's empty tile; no empty marker of its own | `boards/space_card.rs` |
| DR5.21.4 | Design space card: live preview | P0 (cover P1) | Partial | Thumbnail is the board-card block drawing. No Design renderer, no stored versioned preview, no cover frame | `canvas/cards/board.rs` |
| DR5.21.5 | Enter the space | P0 | Partial | Does not frame everything on the first visit; no straight-to-cover-frame | `design/mod.rs` |
| DR5.21.9 | Delete a space card | P0 | Partial | A deleted space's cards say "deleted" but have no restore button | `boards/space_card.rs` |
| DR5.21.15 | Mode switch without a card | P0 | Partial | Opens the first design space; no list of spaces, no "no card in Draft" mark | `design/mod.rs` |
| DR5.21.16 | Agent tools for spaces | P0 | Partial | No tool reads the preview | `fc-mcp/src/tools/design*.rs` |

Also left in ticked lines: DR5.1 per-note font size (P2, missing; `Note` has no size). DR5.12's "no download for
library fonts" is stale: `fc-fonts` downloads Google Fonts (DA10).

### DR6 Rich text
Open 3 · built 0 · partial 1 · missing 1 · server 1

| Id | Function | Priority | Status | What is missing | Where |
|:--|:--|:--|:--|:--|:--|
| DR6 | One engine for every text kind | P0 | Partial | Notes, headings, pages, cells, tickets, guides and comments use it. Line labels are plain text. To-do tasks have their own layout cache without project colours or the hashtag setting | `canvas/links.rs` (no richtext), `cards/todo/measure.rs` |
| DR6.8 | Broken internal links in the large page editor | P1 | Missing | Only canvas cards strike broken links | `canvas/rich_card.rs:185` `mark_broken_links`; nothing in `page_editor.rs` |

Server: DR6.7 mentions (access, invites, notifications); the token and the `@` popup exist.
Also left in ticked lines: DR6.6 "/image" slash command (P1, missing); DR6.10 tags drawn in their label's colour
(P2, missing).

### DR7 Organisation
Open 1 · built 0 · partial 0 · missing 1 · server 0

| Id | Function | Priority | Status | What is missing | Where |
|:--|:--|:--|:--|:--|:--|
| DR7.1.7 | Present a free wall step by step | P2 | Missing | — | `present.rs` |

Also left in ticked lines: DR7.3 delete straight from the Unsorted tray (P0, missing; `TrayCommand` has only Send
and Place, `fc-core/src/tray.rs:78`); synced copies in a tray don't follow their group (P1); clipper and phone
capture (DR15). DR7.7 reorder favourites (P2, missing; `FavouriteCommand` has no Move). DR7.5 other people's
reactions is server.

### DR8 Tasks and planning
Open 4 · built 0 · partial 0 · missing 3 · server 1

| Id | Function | Priority | Status | What is missing | Where |
|:--|:--|:--|:--|:--|:--|
| DR8.2 | Reminders remembered across restarts | P1 | Missing | Shown reminders are kept per run only. Missed ones up to 12 h back show again after every restart | `reminders.rs:15`, `:59` |
| DR8.5 | Drag a calendar pill to another day | P2 | Missing | Right-click moves the date; no drag | `calendar.rs` |
| DR8.6 | State chip on a shared to-do card | P2 | Missing | The state shows in the popup and My tasks only | `cards/todo/chips.rs` |

Server: DR8.2 email/push reminders.

### DR9 Templates and guides
Open 4 · built 0 · partial 2 · missing 0 · server 2

| Id | Function | Priority | Status | What is missing | Where |
|:--|:--|:--|:--|:--|:--|
| DR9.1 | Template library | P1 | Partial | 8 system templates with invented copy; no lean canvas or more of Milanote's catalogue; no real copy | `fc-core/src/templates/system/` |
| DR9.1.4 | Suggest templates on an empty board | P1 | Partial | A fixed list of four, not chosen from the board's name or the user's templates. Turning it off is only the bar's "Don't suggest"; there is no Settings row | `templates/suggest.rs:15` ponytail |

Server: DR9.3 team templates, DR9.4.6 sharing guides with other people.

### DR10 Collaboration
Open 29 · built 2 · partial 2 · missing 4 · server 21

The comment card (DR5.18) already gives a local single-user comment system, so DR10.5 is mostly local work.

- Built: DR10.5.2 thread with reply, edit, delete, author and date; DR10.5.3 resolve and reopen (both through the
  comment card, `kinds/comment.rs`, `comment_*` tools).
- Server: `fc-server`, assets by hash, DR10.1 roles, DR10.2.1–.3 invites, DR10.3 share by scope, DR10.4.1–.8 public
  link, DR10.6.1–.5 real time and presence (agent presence included, by the brief's rule), DR10.7 notifications.

| Id | Function | Priority | Status | What is missing | Where |
|:--|:--|:--|:--|:--|:--|
| DR10.5.1 | Comments anchored to an item, a text range or a point | P0 | Missing | Only the free comment card exists. `CommentAdd` has `board, item, text` and the item is the comment card itself | `kinds/comment.rs:90` |
| DR10.5.4 | Mentions in comments | P0 | Partial | Comment text is rich text with `@` tokens; no notification (DR10.7) | `cards/comment.rs` |
| DR10.5.5 | Open-comment count on each item | P0 | Missing | Needs anchoring first | — |
| DR10.5.6 | Hide all comments (view setting) | P0 | Missing | — | `canvas/view.rs` |
| DR10.5.7 | Comment colour | P2 | Missing | — | — |
| DR10.8 | Board activity | P1 | Partial | The History window's Changes tab lists this session's transactions with authors (agents marked). No filters, and nothing survives a restart (§0.4.1) | `versions/changes.rs`, `journal.rs` |

### DR11 History and recovery
Open 4 · built 0 · partial 0 · missing 1 · server 3

| Id | Function | Priority | Status | What is missing | Where |
|:--|:--|:--|:--|:--|:--|
| DR11.3 | Versions per board | P1 | Missing | Versions are whole project folders | `fc-core/src/versions.rs` |

Server: DR11.1 one undo stack per person, DR11.4.2 "deleted by others", DR11.4.5 owner empties others' trash.

### DR12 Search
Open 3 · built 0 · partial 1 · missing 2 · server 0

| Id | Function | Priority | Status | What is missing | Where |
|:--|:--|:--|:--|:--|:--|
| DR12.1.4 | Mark the matching words inside the card | P0 | Missing | Needs per-range backgrounds in the card painters | `fc-app/src/search/`, `canvas/rich_card.rs` |
| DR12.1.5 | Command-line deep link for `fc://search?q=` | P0 | Missing | The CLI only parses `--board` and `fc://board/` | `boards/mod.rs:332` |
| DR12.3 | Semantic image search | P2 | Partial | Descriptions and the `is_described` filter work; no embeddings (no local model) | `search/describe.rs` |

### DR13 View and presentation
Open 1 · built 0 · partial 1 · missing 0 · server 0

| Id | Function | Priority | Status | What is missing | Where |
|:--|:--|:--|:--|:--|:--|
| DR13.3 | Zone frames as slides | P2 | Partial | Order only through `zone_move`: no UI to drag slides, no transitions, no recording | `present.rs`, `kinds/zone.rs` |

Also left in ticked lines: DR13.4 "lock editing" is not remembered across restarts (P1, ponytail).

### DR14 Import and export
Open 8 · built 2 · partial 3 · missing 3 · server 0

- Built: DR14.3.3 CSV → table (`table_csv_import`, table inspector; a dropped `.csv` file still becomes a file
  card). DR14.3.5 upload material and let an agent organise it (`media_import` plus the arrange tools; scenario MA2
  not run).

| Id | Function | Priority | Status | What is missing | Where |
|:--|:--|:--|:--|:--|:--|
| DR14.1.3 | Board as a linear document (Word, Markdown, text) | P1 | Missing | `ExportFormat` is Png, Jpeg, Pdf | `fc-core/src/remote.rs:290` |
| DR14.1.4 | Every file of a board in a zip | P1 | Missing | — | `board_export.rs` |
| DR14.2 | Export documents | P1 | Partial | Markdown and text per page; no PDF, Word or several pages in a zip | `page_export` |
| DR14.3.1 | Import PDF and documents | P2 | Partial | A PDF becomes a file card with a page preview; no text or page import; Word becomes a file card | `import.rs`, `media/pdf.rs` |
| DR14.3.2 | Markdown or Word → document or cards | P2 | Partial | Pasted Markdown makes a formatted note, and `arrange_convert` splits by headings. A dropped `.md`/`.docx` file is a file card; no Word reader | `items/paste_text.rs`, `import.rs` |
| DR14.3.4 | Import from other tools (Notion, Milanote) | P2 | Missing | — | — |

### DR15 Capturing outside content
Open 4 · built 0 · partial 1 · missing 2 · server 1

| Id | Function | Priority | Status | What is missing | Where |
|:--|:--|:--|:--|:--|:--|
| DR15.1 | Browser extension (web clipper) into the tray | P2 | Missing | Could talk to the local socket; `tray::add_clip` is ready | `fc-core/src/tray.rs` |
| DR15.2 | Drag links and images in from a browser | P0 | Partial | Files drop; winit 0.30 drops `https://` URIs before egui sees them. Paste is the workaround. Needs a `text/uri-list` handler (winit patch or a newer winit) | `import.rs` ponytail |
| DR15.4 | Image bank filters (licence for commercial use, orientation) | P1 | Missing | Licence is stored per result; no filter is sent or offered | `fc-net/src/image_bank.rs:51`, `web/image_bank.rs` |

Server: DR15.3 phone capture (needs a service the phone can reach).

### DR16 MCP server (Draft)
Open 30 · built 9 · partial 8 · missing 4 · server 9

- Built: DR16.4.1 search inside content (`search`). DR16.4.2 board read with labels, summary and detail: `board_read`
  takes `compact`, `ids`, `kinds`, `within`, and switches to compact past 60 000 characters (`fc-core/src/query.rs:18–36`).
  DR16.4.3 read items by id (`ids`). DR16.4.7 people (`query.rs:196`). DR16.4.8 guides and templates (`guide_read`,
  `template_list`, `template_read`). DR16.5.6 tables (`table_*`). DR16.5.7 tasks (`todo_task_*`, `task_update`,
  `task_assign_new`). DR16.5.9 apply a template or guide (`template_apply`, `guide_create`, `guide_step_add`).
  DR16.5.10 images from a URL with attribution (`url_add`, `media_import {url}`, `image_bank_add`).
- Server: DR16.1.1 Streamable HTTP, DR16.1.2 OAuth, DR16.1.3 personal keys, DR16.2 authorisation screen, DR16.3
  connection management, DR16.5.11 per-permission create, DR16.5.13 upload link, DR16.6 "can't touch sharing", DR16.6
  quota per plan.

| Id | Function | Priority | Status | What is missing | Where |
|:--|:--|:--|:--|:--|:--|
| DR16.1.4 | Setup steps per client | P0 | Partial | README covers Kiro, T3/ACP, Claude Code and Claude Desktop; no ChatGPT, Cursor, VS Code or Gemini CLI | `crates/fc-mcp/README.md:47–78` |
| DR16.4.4 | Read files: text from PDF, Word, Excel, CSV, text, in chunks | P0 | Missing | `file_*` tools have no text read (only `table_csv_export` for tables) | `fc-mcp/src/tools/file.rs` |
| DR16.4.5 | See images for vision agents | P0 | Partial | The server can return image content (`fc-mcp/src/lib.rs:443`, used by `design_render`), but no tool returns a Draft image or a board picture. `image_info` gives a path; `board_export` is live only and writes a file. MA1 lists "a render of Draft boards for agents" as missing | `tools/image.rs:40`, `tools/output.rs:48` |
| DR16.4.6 | What changed in a period | P0 | Partial | `history_list` covers this session's journal only | `tools/versions.rs`, `journal.rs` |
| DR16.5.1 | Create with automatic placement | P0 | Partial | `item_create` defaults to "right of the existing content" or stacks in a wall; `place_next` adds beside an item. No "near item X without overlaps" option | `fc-core/src/command.rs:194–211` |
| DR16.5.2 | Batch create (a wall with N cards in one call, partial success) | P0 | Partial | Only `media_import` takes many files. `item_create` makes one item. MA1 lists "batch create on Draft boards" | `command.rs:194` |
| DR16.5.3 | Edit content, labels, one section of a document | P0 | Partial | Labels work (`label_assign`); no "replace one section", `page_update` rewrites the whole content | `tools/page.rs` |
| DR16.5.8 | Structures: mind map, flow chart with layout, kanban, palette | P0 | Partial | Kanban and palette exist. Mind map and flow chart have no graph layout (only row/grid/masonry/orbit plus `arrange_connect`) | `fc-core/src/arrange/layout.rs` |
| DR16.5.12 | Review comments anchored to items, marked as the agent's | P0 | Partial | Comment cards are signed by the agent; not anchored (DR10.5.1) | `kinds/comment.rs` |
| DR16.6 | Limits per call and per minute | P0 | Missing | — | `fc-mcp/src/` |
| DR16.6 | Idempotency key per call | P0 | Missing | — | `fc-mcp/src/` |
| DR16.7 | A board view inside the agent's chat | P1 | Missing | Same gap as DR16.4.5 (no Draft render tool) | — |

### DR17 AI through agents
Open 12 · built 5 · partial 5 · missing 2 · server 0

No suggested prompts are written for any capability, and none of MA1–MA4 has been run (`docs/ROADMAP.md:118–121`).
Built here means the tools exist.

- Built: colour palette (`swatch_palette_from_image`, `project_color_create`); work plan (to-do, kanban, task
  tools); tidy a board (`arrange_wrap`, `arrange_align`, `items_delete` to trash); summarise or draft
  (`arrange_convert`, `page_update`); guide with a framework (`guide_read`).

| Id | Function | Priority | Status | What is missing | Where |
|:--|:--|:--|:--|:--|:--|
| DR17 | Board from an idea | — | Partial | No batch create (DR16.5.2) | — |
| DR17 | Mood board: references, credit, masonry | — | Partial | `image_bank_add` and the masonry layout exist; no Draft render to check the result (DR16.4.5) | — |
| DR17 | Mind map or diagram | — | Partial | No graph layout (DR16.5.8) | — |
| DR17 | Review with comments | — | Partial | No anchored comments (DR10.5.1) | — |
| DR17 | Rebuild a board from a screenshot | — | Partial | No image view through MCP (DR16.4.5) | — |
| DR17 | Read sources (PDF, Word, web) into notes | — | Missing | No file text read (DR16.4.4); `bookmark_preview_fetch` gives metadata only | — |
| DR17 | Recommended agent behaviour in tool descriptions | — | Missing | Nothing in `fc-mcp` about rounds of questions, an assumptions card or no invented URLs | `fc-mcp/src/` |

### DR18 User preferences
Open 9 · built 1 · partial 5 · missing 1 · server 2

- Built: theme light, dark or system, and interface size (90–125 %): `prefs.rs` `theme_follows_system`,
  `interface_scale`; Settings › Appearance.
- Server: notifications per event and channel (Settings › Notifications is an empty section,
  `settings/notifications.rs`); privacy of public-board visits.

| Id | Function | Priority | Status | What is missing | Where |
|:--|:--|:--|:--|:--|:--|
| DR18 | Double-click creates a note: a setting | P0 | Partial | The switch exists (canvas menu, Preferences submenu, `view_set`) but is not saved | `settings/canvas.rs:51`, `canvas/view.rs:37` |
| DR18 | Avoid overlaps saved with the preferences | P1 | Partial | Session only | `canvas/view.rs` |
| DR18 | Suggest templates when creating a board | P1 | Partial | A workspace flag set by "Don't suggest"; no Settings row | `templates/suggest.rs` |
| DR18 | Helpers on or off | P1 | Partial | The helpers exist: suggest a page past 150 words, suggest a to-do title, bin for done tasks. No switches, and no "offer synced copy on duplicate" | `settings/canvas.rs` |
| DR18 | Ink effect and drawing magnet by default | P1 | Missing | — | `prefs.rs` |
| DR18 | Language ES/EN, number and date formats, currency | P0 (language) | Partial | Only the 12/24 h clock. No translation layer | `settings/region.rs:12` ponytail |

### DR19 Limits and quotas
Open 6 · all server (cloud only): items, uploads and storage, projects, MCP actions per week, retention, usage panel.

---

### Other sections that touch the mood board

#### MCP parity follow-ups (`docs/TODO.md:876–890`)
- Local, open: try `fc-mcp` from a real host; app honours `<project>/.lock` while saving; remove the socket on
  SIGTERM; move `grid_centers` into fc-core (still two copies: `fc-app/src/import.rs:791`, `fc-mcp/src/media.rs:155`);
  undo/redo `{changed}` reply in live mode and a batched live import as one undo step; `ItemTransform` optional x/y
  (still one `pos`, `command.rs:261`); status line names agent changes; shared build-dir issue (tooling).
- Stale: `history_read` exists as `history_list`. "Undo keeps the whole workspace" was fixed by R5's per-unit diffs
  (DR11.1). Inspector emoji glyphs: none are left in `inspector*`.

#### Bugs, performance and polish (`docs/TODO.md:892–946`, `965–1011`)
Still open, local, mood-board relevant:
- Toolbar-tool drop takes any drag payload (`canvas/pointer.rs:76`, no type check).
- Label and reaction chips hang off non-note cards. Notes reserve a footer (`organise/badges.rs:7`); other cards
  don't.
- Board-card and dashboard thumbnails are not cached (DR1.4.1).
- Every command bumps `doc_revision`, so a move drag rebuilds the board index each frame.
- Pasting an image encodes the PNG on the UI thread (`import.rs:681`).
- Import progress shows only in a hint line; no placeholder card at the drop point.
- GIFs keep their larger texture budget share after zoom-out.
- Live socket path over 107 bytes fails to bind (`fc-core/src/remote.rs:17`, no fallback).
- SIGTERM skips the final save and the socket cleanup.
- One thread per request, no I/O pool, unbounded live connections.
- `board_read` of 1 500 cards is ~3 MB (compact mode helps, there is no pagination). New text is laid out all at
  once after a big agent create.
- `autosave.rs` and `resume::spawn_writer` are two copies of one writer; the view state can lose its last write at
  quit.
- Synced copies don't share crop, adjustments or origin (owner decision).
- To-do text has its own layout cache (DR6).
- Popups let the canvas Escape clear the selection.
- One-key tools versus typing on a selected note (owner decision).
- Alt+drag is taken by GNOME, KDE and Xfce.
- People can't be removed.
- The More menu repeats Upload.
- Colours outside `theme.rs`.
- `check_references` ends in `_ => Ok(())`.
- Stamp gaps on `BoardDelete`, `BoardMove` and `ProjectColorUpdate`.
- `Journal::apply` leaves an empty step when a command fails.
- Rich-text re-layout on zoom steps.
- `shortcuts::bindings()` builds a `Vec` per frame (`shortcuts.rs:164`).
- Media error text has no tooltip.
- Skeleton first paint for media.
- Remember the sidebar state.
- Control borders below 3:1.
- Wayland-native drag and drop.
- Owner re-test with ~50 videos; manual drag-and-drop tests.
- `Id`/`BoardId` newtypes; README status out of date.

Stale (fixed in code, line still open): `app.status` is drawn as a toast (`app.rs:76–80`). Save on exit exists
(`app.rs:560` `on_exit`). `draw_order` is cached in the index (`canvas/index.rs:217`). Dev builds optimise
dependencies (`Cargo.toml:31`, `opt-level = 2`). A stress board bench is in the repo (`canvas/bench.rs`,
`rich_bench.rs`). The inspector's invented shortcut list is gone.

All the items above are Local.

#### Interface kit in the app (`docs/TODO.md:1211–1230`)
All Local, open:
- Context-menu Delete doesn't say why it is disabled (`menu::danger_entry` has no `why_disabled`; `entry_if`
  does, `canvas/menu.rs:194–205`).
- Home thumbnails are not cached (same as DR1.4.1).
- Draggable `NumberInput`.
- D-03 swatches 24 px in rows of 6.
- Kit tooltips in place of `on_hover_text`.
- The tray toggle is drawn active.
- No offline signal for the E-03 banner (`banner.rs:32`, dead code).
- Edge resize handles: there are 4 corners, the pen has 8.
- `widgets.rs` and `theme.rs` are over 400 lines.
- UI text renders 1–2 px larger than the pen.
- The draw bar overflows a 1024 px window.
- `migrate` test depends on `app/workspace.json`.
- Owner decisions: danger-button contrast, the Home rows.
- Not verified by hand: menus, click to place, draw mode, Share, Ctrl+\, hover states, Home menus.
