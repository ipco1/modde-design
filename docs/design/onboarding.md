# Onboarding (first run)

Owner request (2026-12-04): "Haz un diseño de un onboarding de la app en Pencildev". Pencil: frame
`54 · Onboarding` (`mzJBQ`) in `modde ui.pen`, in the settings · account · collaboration row, after `53`. PNG
exports: `docs/design/interfaz/pantallas/onboarding/` (one per screen id), components in
`docs/design/interfaz/componentes/BkrZQ.png`.

Everything here is the lead's judgment (steps, copy, order). Sources: the Account principle in
`settings-account-collab.md` (the app works without an account), the sample project (`docs/agents/sample-project.md`,
Hollow Pines, opened on a first run), the three launch modes and MCP parity (AGENTS).

## Flow

One full window (1440 × 900), the top bar with the isotipo, step dots in the centre and **Skip setup** on the
right. Left column: the step; right: a live preview of what the step changes. Every step has Back and Continue,
and Skip setup goes straight to O-05's default (the sample project).

| Screen | Light / dark | What it does |
|:--|:--|:--|
| O-01 Welcome | `h3hwR` / `Se0do` | What Modde is in four lines (Draft, Design, Motion, agent). "No account needed. Projects stay on this computer." Preview: a mood board with a story and a Motion frame card |
| O-02 Make it yours | `nh8kn` / `REhy6` | Name, cursor colour (8 swatches), theme (`Settings/ThemeCard`). Preview: your cursor and name on a note, next to the agent's cursor |
| O-03 Three modes | `D7yZx` / `WuW8a` | Draft, Design, Motion in their brand colours, with a tile each (board, landing page, timeline) |
| O-04 Connect your agent | `i7HvY` / `Y11ex` | Kiro (writes `.kiro/settings/mcp.json`) or another MCP host (copy the config, `modde-design mcp`), status "Waiting for Kiro to connect…", Skip for now. Preview: the agent's cursor placing images, its note and the "Undo turn" toast |
| O-05 Start | `OkkTq` / `voJhE` | Open the sample project (default), an empty board, or import files. Preview: the Hollow Pines cover and its four spaces |
| O-06 First board tips | `lhnLD` / `yuojs` | The sample opens; three coach marks in turn (toolbar, mode switch, Share › Connect an agent). Shown: 1 of 3 on the toolbar |

The dots count the four steps after Welcome (O-01 has none).

## Components (in `54`)

`Onboarding/StepDot` (todo, current, done), `Onboarding/ChoiceCard` (default, hover, selected), `Onboarding/ColorSwatch`
(default, selected), `Onboarding/CoachMark` (always dark, like the 07c tooltips; step, title, body, Skip tips, Next).

## Invented, to confirm

- The cursor colours, the name "Ana Ruiz" and every line of copy.
- O-04 writing `.kiro/settings/mcp.json` for the user is a new behaviour.
- Pictures are stock placeholders, not the sample project's real content.

## MCP parity, when built

Name and cursor colour are `people` (rename, colour); theme is a preference (`prefs_set`); opening the sample is
`project_import_sample` (sample-project track S1). Coach marks and "onboarding done" are view state, not model.

## Built (2026-12-04, branch `onboarding`)

Code: `crates/fc-app/src/onboarding.rs` and `onboarding/` (steps, preview, coach, tests). Differences from the pen,
each flagged with `ponytail:` in the code:

- The previews draw flat colour blocks where the pen has stock photos (the app ships no pictures).
- The step column pads its sides 40 px, not 48, so the three Settings theme cards fit.
- Make it yours's copy says what the name and colour do today: the name is on tasks and comments, the colour on
  your cursor in a live session. There is no "Added by" on cards yet.
- Connect your agent doesn't write `.kiro/settings/mcp.json`; both choices say where to paste the config, with Copy.
- The tips (O-06) are three: the toolbar, the mode switcher, Share. Escape or Skip tips ends them.
- Help › Welcome tour (not in the kit's Help menu) opens it again.
