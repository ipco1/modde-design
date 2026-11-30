# DA3 · Edit a screen someone else made, by node names

- **Who:** an agent over MCP (any harness), `fc-mcp` built from the branch under test.
- **Brief:** the *Customers* screen of DA1 already exists, made by someone else. The request: "rename the Amount
  spent column to Total spent, move Location right after Customer, and add a Status filter next to the table's
  search". The agent knows the board, not the ids.
- **Why it matters:** most design work is editing, not building. Figma's plugin API finds nodes by name
  (`findAll`), Pencil's batch tools by path; before this the agent had to read the whole tree and copy numeric ids.

## Targets

| Measure | Target |
|:--|:--|
| Calls | ≤ 6 |
| Ids typed by hand | 0: every edit names its node by a path of layer names |
| Layout | unbroken: every row's cells start where the header's cell of the same name starts |
| `design_check` | 0 problems |
| Looked at | `design_render` PNG reviewed |

## API shape (after Figma's `findAll` and Pencil's paths)

- `design_read` takes `path` (`"Sidebar/Nav/Customers"`, may start at any level; `*` inside one name, `**` across
  names) or `name` (`"Row/*"`), inside `ids` when given. Each match comes back with its full `path`.
- `design_apply` takes such a path wherever it takes a node id (`"node": "Table/THead/Col/Location"`, `"parent":
  "Table/Head"`). A path that names no node or several is an error that says how many and which.
- Text layers are named after their words, and follow them until renamed (Figma's rule), so paths read like the
  screen (`Nav/Customers/Customers`).

Code: `crates/fc-core/src/design_tree/find.rs`; `DesignRead::path`/`name` and `Node::path` in `design_tree/mod.rs`;
the path branch of `Run::resolve` in `design_tree/apply.rs`.

## How to run it

```bash
cargo build -p fc-mcp
python3 scripts/scenarios/design_edit_by_name.py
```

The script builds DA1 in a first session (not counted), then, in a counted session: reads the top two levels,
reads the table by path, applies every edit in one `design_apply` by paths, checks and renders to
`target/scenarios/DA3/customers-edited.png`. It checks the targets itself (`result.json`).

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|
| 2026-11-30 | `11f76c8`+find (`-dirty`) | passed | 5 calls, 0 ids sent, 0 problems, columns line up | 22 edit ops in one `design_apply`; render looked at |
| 2026-11-30 | `ba1fff3` | passed | 5 calls, 0 ids sent, 0 problems, columns line up | clean build of the branch's last commit |

## Friction log

- `Row/*` first matched the rows' cells too (`*` crossed `/`); now `*` stays inside one name and `**` crosses.
- A text layer kept the name "Text 41": paths were unreadable. Text layers are now named after their words.
- Moving a column is one `move` per row (10 ops). A selector that applies one op to every match (`"all": true`)
  would make it one op; not needed for the target.

## Inventory rows it touches (reference only)

`design-gap.md`: layer search / select by name (A-row of the layers panel), rename.
