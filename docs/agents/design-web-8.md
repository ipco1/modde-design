# Design for web pages: the last in-scope rows, 8 tracks (2026-12-03)

Owner: "spawnea con el provider Isaac modelos sonnet 5.5 high que hagan el To build in scope for web pages … primero
programa todo … al final haces 1 test compilando todo junto … después testamos a mano mañana."

Source list: `docs/design/design-left.md` §2 (recount at `7c64e5d`). 31 rows need code; 18 ◐ rows only have
web-cut-parked bits left and are closed in the docs by the lead, not built. I8.1 (a web or mobile client) is a
platform, not a Design function: left out, reported to the owner.

Rules for this run (they replace the usual verify step, owner's call):
- No cargo at all in the tracks: no build, check, test or clippy, local or remote. Write the code and its tests.
- Each track works in its own worktree, commits on its own branch at the end (no push, no merge into `main`).
- The lead merges the 8 branches and runs one `scripts/remote-cargo.sh clippy --workspace --all-targets` and one
  `test --workspace`, then fixes what breaks. People test by hand the next day.

| Track | Rows |
|:--|:--|
| 1 Slots and component docs | G9.1, G9.5, G3.4, G9.6, G10.3 |
| 2 Code export | K3.3, K2.3 (notes cases), K1.4 |
| 3 Canvas blend and blur | D9.2, D9.5, D7.4 |
| 4 Text, multi-edit, comments | E12.1, B5.1, I3.7, I3.12 |
| 5 Variables and web kit | H2.3, H2.9, H7.1 |
| 6 Import web and SVG | I7.4, C12.1, I7.3 |
| 7 Branches | I6.1, I6.3, I6.4, I6.6, I6.7, I6.8, I6.9, I6.10 |
| 8 Figma and Sketch files | I7.1, I7.2 |
