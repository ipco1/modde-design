# DA4 · Repeated rows as a component: change the main, every row follows

- **Who:** an agent over MCP (Claude Code or Kiro, `fc-mcp` built from the branch under test).
- **Brief:** build DA1's *Customers* screen (1440×1024, `designv2.md` v5 tokens, Inter for Geist), but make the
  customers table's rows **instances of one `Row` component** with the cells as overrides (name, email, location,
  orders, spent, status pill). Then the designer asks for a change to every row at once: taller rows, the name in
  semibold and the status pill without its dot. Make it on the main component only.
- **Why it matters:** a real table is the same row many times. Without components the agent repeats nine subtrees
  and a change means nine edits (or nine copies to delete and rebuild). Figma's main/instance model and Pencil's
  `ref` nodes with `descendants` overrides are the tools that do this well.

## Targets

| Measure | Target |
|:--|:--|
| Calls to build the screen | DA1's budget: ≤ 20 |
| Calls for the change | ≤ 3 |
| Hand-computed coordinates | 0 |
| Rows | 9 instances of one main, 0 detached copies |
| After the change | every row has the main's new height, weight and pill; each row keeps its own text (overrides) |
| Nested instances | the status pill is itself an instance (of `Pill`) inside the row; its label override reaches through |
| `design_check` | 0 problems, before and after the change |
| Looked at | `design_render` PNG before and after, under `target/scenarios/DA4/` |

## How to run it

```bash
cargo build -p fc-mcp
python3 scripts/scenarios/design_rows_component.py
```

The script builds a fresh project under `/tmp/fc-da4`, prints the call counts, asserts the targets and saves the
renders as `target/scenarios/DA4/1-before.png` and `2-after.png`.

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|

## Friction log

## Study

The DA1 run (2026-11-27) built the nine rows as nine `insert` subtrees from a Python loop: fine for the first
build, but the screen had no memory that the rows were the same thing. Figma: a main component, instances that
follow it, overrides per instance on any layer (text, fills, visibility), nested instances, "Reset all changes",
"Detach instance", "Go to main component". Pencil: a `ref` node pointing at a reusable node, with `descendants`
overrides keyed by the descendant's id. Frankencanvas takes Figma's model and Pencil's way of writing overrides:
`{"type": "instance", "component": "@row", "overrides": {"name": {"text": "Ada Byron"}}}`, keyed by the
descendant's `key` (or layer name).

## Inventory rows it touches (reference only)

`docs/design-gap.md` G1 (components), G2 (instances, overrides), G3 (nested instances, reset, detach, go to main).
