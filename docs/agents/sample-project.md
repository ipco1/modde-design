# The sample project: what a new user opens, and what the video shows (2026-12-04)

Owner: "Veo que siempre viene y abre el mismo proyecto de siempre. Cuando se manda, la idea es que venga con un
proyecto de ejemplo que esté bien hecho, que sea para el video también."

Today a first run with no project shows `fc-app/src/demo.rs` (a hand-coded v0.1 board: three notes, four scenes, a
pumpkin made of ellipses), and the repo tracks `app/` (163 MB, "The Manor" and that demo, personal test data per
`docs/MILESTONES.md` M5). Neither shows Draft, Design and Motion working together.

## The concept (lead's judgment, flagged to the owner)

**Hollow Pines: launch kit.** A small invented studio prepares the launch of its invented game, *Hollow Pines*, a
cozy-spooky lantern adventure in a foggy pine forest. One project, the three modes stitched together, the way the
product is pitched (Milanote + Storyflow + Pen + Figma, with a pinch of Motion). Halloween lives in the content.

| Space | Boards / pages | What it shows |
|:--|:--|:--|
| Draft | **Mood board** | ~24 pictures (night forest, lanterns, fog, pumpkins, public-domain horror posters and engravings), 2–3 short videos, 3–4 GIFs, a palette from the pictures, two font cards, notes and headings, walls, a todo list, a kanban "Launch" with people and dates, a sticky from the agent, a pin comment thread |
| Draft | **Trailer story** | 8–10 branching scenes (Storyflow), each with a picture, links with labels, one ending per branch, a heading per act |
| Draft | the Motion preview card | the hero animation sent to Draft (MO28), next to the mood board's palette |
| Design | **Website** (pages Landing, Press kit) | Landing at 1440 and 390 wide, all auto layout: nav, hero, three feature cards, trailer block, newsletter, footer. Components: Button (primary/secondary × default/hover), Feature card, Nav link. Colour and type variables from the palette; pictures from the mood board. Press kit: logo sheet, screenshots grid, fact sheet |
| Motion | **Hero** composition | 5–6 s, 60 fps: lantern glow, title rise and fade, a trim-path line drawing the pine skyline, eased keys; rendered once to check |
| People | 3 invented people + the agent | assignees, comment authors (invented names, no real person) |

Rules for the content: every picture, video and GIF is CC0 or public domain (Openverse `license=cc0,pdm`, the
app's image bank), with its credit kept in the item's origin. Fonts from the Google Fonts catalogue (OFL). No
trademark, logo, brand or real person. English everywhere. The archive stays under **30 MB** (it ships inside the
app). It must look good on camera at 1920×1080 in the dark theme and the light one.

## Two tracks

| Track | What | Files |
|:--|:--|:--|
| S1 Shipping it (code) | The app carries one sample archive (`crates/fc-app/assets/sample/hollow-pines.fcproject`, `include_bytes!`). A first run with no project imports it (`project_archive::read` → `project_import`) instead of `demo::workspace()`; `demo.rs` stays only as the fallback if the archive fails. Home and the app menu get "Open sample project", which imports a fresh copy as a new project (works for people who already have projects). MCP parity: `project_import_sample` (or a `sample: true` on `project_import`). Tests: the bundled archive reads, every board opens, every asset it names is inside, a first run in an empty folder shows it. Until S2 lands, a placeholder archive exported from the current demo. | `fc-app/src/app.rs` (first run), `demo.rs`, `dashboard/`, the app menu, `fc-core/src/project_archive.rs` (reading from bytes), `fc-mcp/src/tools/project*.rs` |
| S2 Making it (content) | Build the whole project through `fc-mcp`, as an agent user would, in a throwaway project folder; export it with the app's archive export into the path above; write `docs/sample-project.md` (what is where, the credits list, and a shot list for the video under 3 minutes: the mood board, Kiro building a board live, undo of the agent turn, Design, Motion, SVG export). Every tool problem met is written down (it is a real scenario run), not worked around by editing JSON. | `crates/fc-app/assets/sample/`, `docs/sample-project.md` |

Remote builds only (`scripts/remote-cargo.sh`; `--out target/remote-linux-<name> build -p fc-mcp` brings a binary
back for S2). No push, no merge into `main`. The lead merges, removes the tracked `app/` folder from the repo only
with the owner's OK, and updates `docs/MILESTONES.md`.
