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

`python3 scripts/scenarios/design_customers.py` (to re-create: the 2026-11-27 script was in `/tmp` and was lost).
It must use `mcp_session.py`, save the render to `target/scenarios/DA1/customers.png` and print the call count.

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|
| 2026-11-27 | stale binary | failing | ~340 calls, ~190 loose items, nothing in the frame, no render | the owner's session; the server was built before Design merged |
| 2026-11-27 | `92d729c` | passed | 9 calls, 228 nodes in the root frame, 0 problems | Inter instead of Geist (not installed); script lost |

## Friction log

From the failed session (study F1–F15): no frame or parent over MCP (stale binary), centre/world coordinates,
text without fixed width, no batch, style not on create, raw RGBA, no font control, no icons, no render, no layout
check, `board_read` too big, `Ellipse` as a string, default stroke on rects, align only to the group's box.
