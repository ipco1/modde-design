# Design mode as the kit: match `05 · Design components` (KELfE), 5 tracks (2026-12-04)

Owner: "Tiene que ser igual o mejor que lo que sale en Node ID: KELfE. Spawnea agents de sonnet y compila remote."
Source: the audit of 2026-12-04 (code reading against `modde ui.pen`, frame `KELfE`, light `q1Flq`, dark `aVltn`):
of 26 pieces, 2 match, 10 are close, 9 differ, 3 are missing in the app, 2 have more in the app.

**The rule, "the same or better":**
- Where the app differs from the kit, make it look and behave like the kit: rows and their order, labels, sizes,
  spacing, fonts and weights, colours (as theme tokens named after the pen variables), icons (the pen's Phosphor
  names), states and variants (default, hover, selected, component, instance, disabled).
- Where the app has more than the kit (extra rows, extra choices), keep it, and draw it in the kit's language: the
  same row heights, field widths, label style and icon buttons as the nearest kit component.
- Where the kit would break a rule we keep (text contrast ≥ 4.5:1, a known egui limit), keep the better choice,
  mark it `// ponytail: differs from the kit because …`, and say so in the report. "Better" must be argued, not
  assumed.
- Light and dark both. Check every colour in both themes against `q1Flq` and `aVltn`.

---

## Shared brief (paste first, then one track)

You are one of five parallel agents making Design mode in Frankencanvas (Modde, a Rust workspace) match the Pencil
kit frame `KELfE` ("05 · Design components"). Your checkout is a fresh git worktree of `main`. If your working
directory is `/home/longrun/.t3/projects/kiroween1` itself, stop and say so. Work only in your worktree.

Read first:
1. `AGENTS.md` and `.kiro/steering/*` in your checkout; the skills `.kiro/skills/code-style/SKILL.md` and
   `.kiro/skills/mcp-parity/SKILL.md` (a new user action still needs a Command and an MCP tool).
2. This file, by absolute path: `/home/longrun/.t3/projects/kiroween1/docs/agents/design-kit-match.md`, the rule
   above and your track.
3. The kit, through the pencil MCP only, READ ONLY: uri `file:///home/longrun/.t3/projects/kiroween1/modde%20ui.pen`.
   Load `tool::pencil::read_skill` with path `execute.md` for the API, then use `execute` with only `Get(...)`,
   `GetVariables()`, `Print(...)` and `TakeScreenshot([...])`. Never call `Insert`, `Update`, `Replace`, `Move`,
   `Delete`, `Copy` or `SetVariables`: other sessions use the file. Read your components with
   `Get(id, {depth: 4, resolveVariables: true})` and screenshot each one (light and dark) before you start, so
   you know exactly what it looks like. Kit PNG exports, if present: `docs/design/interfaz/componentes/`.
4. `crates/fc-app/src/theme.rs` (every colour is a token function named after its pen variable; add missing tokens
   there, light and dark) and `crates/fc-app/src/icons.rs` (Phosphor regular SVGs; add a missing icon from the
   official Phosphor set, never draw one).

Rules:
- **Remote builds only.** Never run `cargo` on this machine, not even `cargo check`. Every cargo command goes
  through `/home/longrun/.t3/projects/kiroween1/scripts/remote-cargo.sh` (absolute path; it is not tracked):
  `... check -p fc-app --tests`, `... test -p fc-app <filter>`, and once at the end `... clippy --workspace
  --all-targets` (no warnings) and `... test --workspace --no-fail-fast`. If the builders are busy it queues; if a
  run fails with "No space left on device", retry. Never fall back to local cargo.
- Other agents are working at the same time, five on this job and others on a QA list (`docs/agents/qa-0.1.5.md`:
  its track C owns Fill and Stroke rows in `inspector/design_paint.rs` and stacked strokes in `paint.rs`; don't
  touch those). Stay inside your track's files. When you must touch a shared file (`theme.rs`, `icons.rs`,
  `widgets*`, `inspector/design.rs`, `design/mod.rs`), keep the change small and additive. Don't reformat code you
  didn't change.
- UI only unless your track says otherwise; behaviour and saved files stay as they are. Every string English.
  4 px grid. Respect reduced motion.
- You can't run the app. Prove each piece with a headless test where the code allows it (sizes, colours chosen,
  which icon, which rows in which order), and list what a person must look at.
- When the final clippy and workspace tests pass, commit on your worktree's branch (plain message naming the
  track; never credit an AI). Don't merge into `main`, don't push. Don't edit `docs/HISTORY.md`,
  `docs/function-recount.md`, `docs/TODO.md`, `docs/MILESTONES.md`, `AGENTS.md` or the .pen file.

Final report (last message), in English:
1. Per component (pen id and name): Same / Better (and why) / Still differs (what and why), with the app file.
2. Branch, commit SHA, files changed, tokens and icons added.
3. Verification: the exact remote-cargo commands and results.
4. `// ponytail:` list (every place you chose to differ from the kit).
5. A `docs/HISTORY.md` entry.
6. Requests for the lead and likely merge conflicts.

YOUR TRACK:

---

## Track 1 · Canvas marks
Components (light frame `q1Flq`): `DOizQ` Canvas/FrameLabel (variants), `QrfAc` Canvas/Selection (variants),
`iq7FQ` Canvas/Measure, `U8Lbd` Canvas/SmartGuide, `A3mR7` Canvas/AutoLayoutOverlay, `ITDyF` Canvas/Ruler.
What differs today:
- FrameLabel: selected title is orange `accent` (pen: `selection/box` blue), regular weight (pen: medium), no
  `component` state (diamonds-four icon, violet).
- Selection: 4 corner squares of 8 px (pen: 8 handles of 6 px, corners and edge midpoints), size label orange (pen
  blue; check the contrast of its text and argue any change), label radius 4 (pen 2), component kind keeps blue
  handles and an orange label (pen: violet). Keep the corner-radius dots (app has more) in the kit's style.
- Measure and SmartGuide: use `danger` #DC2626 (pen `measure/red` #F24822 light, #FF6A4D dark: add the token), no
  end bars on measure lines, label medium radius 3 (pen semibold radius 2), smart guides lack X ticks at matched
  points.
- AutoLayoutOverlay: labels "padding 16" / "gap 16" stacked outside the frame and an orange "Hug × Fixed" label (pen:
  small value badges inside the padding and gap bands), band alpha 16 % (pen 12 % padding, 20 % gap), colour
  `danger` (pen: its own token, read it).
- Ruler: labels 11 px (pen 9 px), ticks `text_secondary` (pen `border/strong`).
Files: `canvas/cards/frame.rs` (frame title), `design/handles.rs`, `canvas/handles.rs`, `canvas/overlays.rs`,
`design/overlay.rs`, `design/guides.rs`, `design/rulers.rs`, `theme.rs` (new tokens). Not `design/vector_edit.rs`
(track 3). Also check the dark theme's `selection/component` (app #9747FF, pen #A866FF).
Done: every mark above drawn as the kit in light and dark; headless tests on the chosen colours, sizes and handle
count.

## Track 2 · Left panel: layers, pages, assets
Components: `vnPzk` Layers/Row (7 kinds × 3 states), Layers/PageRow (`a3I3a`, inside section `nfSC4`),
Assets/ComponentTile (`ZGDd2`, same section). Read the section `nfSC4` whole.
What differs today:
- Layers/Row: selected name regular (pen medium); a selected component or instance uses orange subtle fill (pen
  `selection/component-subtle`: add the token); component text #7C3AED (pen #9747FF: check contrast and argue);
  kind icons `icon_secondary` (pen `icon/default`); lock and eye show only on hover or when on (read the pen's
  states and match them); icons: lock `Lock` (pen lock-simple), vector pen-nib (pen bezier-curve), caret 12 px (pen
  16).
- Layers/PageRow: current page filled orange `accent/subtle` (pen `bg/hover` with a check icon and semibold text),
  no check slot, regular weight, radius 4 (pen 6).
- Assets/ComponentTile: the app lists 28 px rows; the pen has 108×92 tiles with a 108×72 thumbnail and a violet
  outline on hover. Build the tile grid; the thumbnail is the component drawn small (cache it per board revision,
  off the UI thread or reuse an existing board/frame thumbnail path; no per-frame raster). Keep search and the
  "Components on other pages" list, in tiles too.
- The Check tab, page separators and rename menu are app-only: draw them in the same row language.
Files: `design/layers.rs`, `design/components.rs` (the Assets list), `design/assets.rs`, `theme.rs`, `icons.rs`.
Done: rows, page rows and tiles as the kit in both themes; headless tests for row heights, tile size, chosen fills.

## Track 3 · Floating bars and vector points
Components: `na7Ky` Toolbar/VectorEdit, `uUwpd` Toolbar/Draw (section `cgEzX`), `Mtj4P` Canvas/VectorPoints.
Menus and bars rules: `docs/design/menus-and-bars.md` (bars are dark in both themes, like Figma).
What differs today:
- Toolbar/VectorEdit is missing: vector edit mode works by mouse and keys but has no bar. Build the pen's bar
  (bend, paint bucket, cut, lasso, mirror options, Done, whatever the pen shows) over the edited path. Each button
  runs the action that exists; an action the app doesn't have yet gets its Command and MCP tool (mcp-parity) or, if
  too large, shows disabled with a tooltip and is listed in the report.
- Toolbar/Draw is missing: Design's Pencil opens Draft's draw bar. Build the pen's Design draw bar (brush, brush
  picker Ink/Marker/Points, weight, colour chip, what else it shows) for Design boards; Draft keeps its own bar.
- VectorPoints: points and path are orange `accent` (pen blue `selection/box`); shapes swapped (app square points,
  round handles; pen round 8 px points, square 6 px handles); check path width.
Files: `design/vector_edit.rs`, new `design/vector_bar.rs` and `design/draw_bar.rs`, `design/flyouts.rs`,
`canvas/draw_mode.rs` only where Design must branch off, `widgets/` bar pieces if they exist (reuse the floating
bar code the X-screens use: look for it before writing new).
Done: both bars appear in their modes, every button wired or honestly disabled; points drawn as the kit; headless
tests for which bar shows, button actions, point shapes.

## Track 4 · Popovers: colour picker and effect menu
Components: `Q1s3ak` Popover/ColorPicker, `M6oHd` Popover/EffectMenu (section `MUMk8`).
What differs today:
- ColorPicker (`design/color/`): no fill-type row and no gradient bar inside the popover (a ponytail moved them to
  Fill: bring them back into the popover as the pen has them, sharing the gradient bar code with the Fill section,
  `inspector/design_paint/gradient_bar.rs`, without editing the Fill rows themselves); tabs Custom/Variables shown
  only with variables (pen Custom/Libraries: read what Libraries holds and decide; "Variables" may be the better
  name, argue it); no close X; format is a Hex/RGB/HSL switch (pen a select: the ponytail says a select closed the
  picker; fix that properly or keep the switch and argue). Keep contrast and "Create variable" in the kit's style.
- EffectMenu: light menu (pen dark `overlay/bg`, like every menu since 2026-11-30); 4 of 9 effect types (no Noise,
  Texture, Glass: add the ones the model can draw, with Commands and MCP fields if new; otherwise list them as
  missing); 3D transform and Perspective are plain "· Beta" buttons (pen: icons, checked state, badge).
- The Effects section rows (`design_paint.rs` effects part, around 355–431): no Styles (sun-dim) button on the
  title, row icons Copy/Square/DropHalf/DotsNine instead of the kit's effect icons. This part only; Fill and Stroke
  rows belong to QA track C.
Files: `design/color/`, the effects part of `inspector/design_paint.rs`, `inspector.rs` and `widgets.rs` menu
frame only if needed (prefer a dark menu frame that already exists for floating menus), `projection.rs` buttons.
Done: picker and menu as the kit in both themes; headless tests for tabs, rows, menu entries and theme.

## Track 5 · Right panel: Component, Layout, Typography, Position, constraints
Components: `Vtl1Q` Props/Component, `G0qPG` Props/Layout (fixed and auto variants), `Apr4k` Props/Typography,
`KysxX` Position actions (top level of KELfE), `M22tI` Track constraints · B12.4 (top level). Also re-check
`k7wSJ` Props/Position and `j3gGYf` Props/Appearance, which the audit found the same; keep them so.
What differs today:
- Component: the pen's title is the main's name in violet with Go to main (target) and Detach (link-break) icon
  buttons; the app's title is "Instance", the name a label under it, and three full-width text buttons at the
  bottom. Match the pen; keep swap, variants, properties and slots in the kit's row style.
- Layout: Fixed/Fit selects show only with auto layout or on its children (pen always); direction icons ArrowRight,
  ArrowDown, ArrowUDownLeft, GridFour (pen: the kit's direction icons, find their Phosphor names); padding fields
  "Pad X"/"Pad Y" (pen ↦/↧ glyphs); independent padding uses BoundingBox (read the pen's icon). Keep the baseline
  button in the kit's style.
- Typography: no Styles (text-aa) or OpenType buttons on the title; resize is 3 segments plus a separate "…" (pen 4
  segments); segments 28 px (pen 32). Keep Justify and "More type settings".
- Position actions: the pen has rotate clockwise, rotate counterclockwise, flip H, flip V; the app lacks
  counterclockwise (add it: it is a user action, so Command or the existing rotate command with -90, and MCP).
- Track constraints B12.4 is missing: the app has only H/V constraint selects in a folded Constraints section; the
  pen has Horizontal/Vertical reference fields (guide and track) and an unbound hint. This needs a model field: a
  constraint can be bound to a layout-guide track or a ruler guide (read `docs/design-funciones.md` B12.4 by
  absolute path `/home/longrun/.t3/projects/kiroween1/docs/design-funciones.md`), with a Command, MCP field and
  tests; old files load unchanged.
Files: `inspector/design.rs` (the Position part), `inspector/design/component.rs` (+ `component/`),
`inspector/design/layout.rs`, `inspector/design/text.rs`, the constraints part of `layout.rs` / `inspector/design.rs`,
core constraint code for B12.4 (`fc-core`, look for `Constraint`), `fc-mcp` design tools for the new field. Not
`design_paint.rs`.
Done: each panel section as the kit in both themes; B12.4 bound constraints move with their track in tests (core,
MCP, app).

---

## Integration (the lead, after the five report)
Merge in order 1, 3, 2, 4, 5 on one branch from `main`; resolve `theme.rs` and `icons.rs` as unions; check that no
two tracks added the same token or icon under different names; run `clippy --workspace --all-targets` and
`test --workspace --no-fail-fast` through `remote-cargo.sh`; then a person opens Design next to `KELfE`.
