# DA1 · Design a screen from a brief

- **Who:** an agent over MCP (Claude Code or Kiro, `fc-mcp` built from `main`).
- **Brief:** the *Customers* page of a Shopify-like store admin, 1440×1024, following the owner's guide
  `~/Documents/design-work/designv2.md` (system v5: tokens light/dark, Geist, three weights, Lucide-style icons; we use
  Phosphor regular). Sidebar, top bar with breadcrumb and actions, four summary cards, a customers table with 9 rows,
  status pills, a footer row. "One signal per row": no extra chips, counters or chevrons (study §5).
- **Why it matters:** the owner's first real Design session failed on this exact brief
  (`docs/agents/frankencanvas-mcp-estudio.md`). It is the regression test for the agent-first Design API and part of
  the video.

## Targets

| Measure | Target |
|:--|:--|
| Calls | ≤ 20 |
| Hand-computed coordinates | 0 (auto layout, fill / hug) |
| Inside the root frame | every node |
| Type | 3 weights of one family |
| Colour | tokens only, light and dark modes |
| `design_check` | 0 problems |
| Looked at | `design_render` PNG reviewed before delivery |

## How to run it

```bash
cargo build -p fc-mcp
python3 scripts/scenarios/design_customers.py
```

The script (on `mcp_session.py`) starts from an empty `/tmp/fc-da1`, builds the screen like an agent would (tokens,
then the shell, the content and the table in three `design_apply` calls), checks and renders it in light and dark,
and checks every target itself: calls, no `x`/`y` sent, `design_check` 0 in both modes, every node under the root,
one family in 400/500/600, icons, every fill and text colour bound to a variable. Renders:
`target/scenarios/DA1/customers.png`, `customers-dark.png`; numbers in `result.json`. DA3, DA5 and DA6 reuse its
`build_customers`.

Token deviations from designv2 v5 (the guide's own WCAG rule, §9.1): `fg3` is `#78716C` light / `#8A8580` dark
(v5's `#A8A29E` / `#57534E` are below 4.5:1 for words), and pill labels use the 700 shade of their colour
(`accent-text`, `amber-text`).

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|
| 2026-11-27 | stale binary | failing | ~340 calls, ~190 loose items, nothing in the frame, no render | the owner's session; the server was built before Design merged |
| 2026-11-27 | `92d729c` | passed | 9 calls, 228 nodes in the root frame, 0 problems | Inter instead of Geist (not installed); script lost |
| 2026-11-30 | `9ed93fe`+fonts (`-dirty`) | passed | 12 calls, 467 nodes, 0 problems light and dark, Geist 400/500/600, 20 icons, 0 coordinates | script back in the repo; Geist bundled; renders looked at |
| 2026-11-30 | `ba1fff3` | passed | 12 calls, 467 nodes, 0 problems light and dark, Geist 400/500/600, 20 icons, 0 coordinates | clean build of the branch's last commit; renders looked at |

## Friction log

From the failed session (study F1–F15): no frame or parent over MCP (stale binary), centre/world coordinates,
text without fixed width, no batch, style not on create, raw RGBA, no font control, no icons, no render, no layout
check, `board_read` too big, `Ellipse` as a string, default stroke on rects, align only to the group's box.
