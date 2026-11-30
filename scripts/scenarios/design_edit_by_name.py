"""DA3 · Edit a screen someone else made, by node names: in DA1's *Customers* screen, rename the "Amount spent"
column to "Total spent", move the Location column right after Customer, and add a Status filter next to the
table's search.

    cargo build -p fc-mcp
    python3 scripts/scenarios/design_edit_by_name.py

The screen is built first in a session that isn't counted (someone else made it). The counted session knows only
the board and the request: it reads the tree by name, edits by paths of layer names, checks and renders.

Targets (docs/scenarios/DA3-edit-by-name.md): ≤ 6 calls, no ids typed by hand (every edit names its node by a
path), layout unbroken (every row's cells line up with the header's), `design_check` 0, render looked at.
"""

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from design_customers import build_customers, new_design_space  # noqa: E402
from mcp_session import REPO, Session  # noqa: E402

OUT = REPO / "target" / "scenarios" / "DA3"
PROJECT = "/tmp/fc-da3"
MAX_CALLS = 6


def made_by_someone_else():
    """Builds DA1's screen in its own session and returns the board id."""
    with Session(project=PROJECT, fresh=True) as session:
        board = new_design_space(session, "Store admin")
        build_customers(session, board)
        return board


def filter_button():
    return {"type": "frame", "key": "filter", "name": "Filter/Status", "layout": "horizontal", "align": "center",
            "gap": 6, "padding": [7, 10], "radius": "$radius-control", "fill": "$surface", "stroke": "$border",
            "children": [
                {"type": "icon", "icon": "funnel", "width": 14, "height": 14, "color": "$fg2"},
                {"type": "text", "text": "Status", "font_family": "Geist", "font_size": 13, "font_weight": 500,
                 "color": "$fg"},
                {"type": "icon", "icon": "caret-down", "width": 12, "height": 12, "color": "$fg3"}]}


def edits(table):
    """The `design_apply` ops for the request, from a read of the table (paths, never ids)."""
    by_id = {node["id"]: node for node in table["nodes"]}
    lines = [node for node in table["nodes"] if node["name"] == "THead" or node["name"].startswith("Row/")]
    ops = []
    for line in lines:
        cells = [by_id[child]["name"] for child in line["children"]]
        line_path = "Rows/" + line["name"] if line["name"].startswith("Row/") else "Table/THead"
        ops.append({"op": "move", "node": f"{line_path}/Col/Location", "index": cells.index("Col/Customer") + 1})
        ops.append({"op": "update", "node": f"{line_path}/Col/Amount spent", "name": "Col/Total spent"})
    ops.append({"op": "update", "node": "Table/THead/Col/Total spent/Amount spent", "text": "Total spent",
                "name": "Total spent"})
    ops.append({"op": "insert", "parent": "Table/Head", "node": {
        "type": "frame", "key": "tools", "name": "Tools", "layout": "horizontal", "align": "center", "gap": 8,
        "fill": "none", "children": [filter_button()]}})
    ops.append({"op": "move", "node": "Table/Head/Search", "parent": "@tools"})
    return ops


def column_lines_up(tree):
    """Every row's cells start where the header's cell of the same name starts."""
    by_id = {node["id"]: node for node in tree["nodes"]}
    lines = [node for node in tree["nodes"] if node["name"] == "THead" or node["name"].startswith("Row/")]
    header = next(line for line in lines if line["name"] == "THead")
    header_x = {by_id[child]["name"]: by_id[child]["x"] for child in header["children"]}
    for line in lines:
        for child in line["children"]:
            cell = by_id[child]
            if abs(header_x.get(cell["name"], -1) - cell["x"]) > 0.5:
                return False
    return True


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    board = made_by_someone_else()
    with Session(project=PROJECT) as session:
        outline = session.call("design_read", {"board": board, "depth": 2, "problems": False})
        root = next(node for node in outline["nodes"] if node["name"] == "Customers" and "parent" not in node)
        table = session.call("design_read", {"board": board, "path": "Table", "depth": 3, "problems": False})
        session.call("design_apply", {"board": board, "ops": edits(table)})
        checked = session.call("design_check", {"board": board, "ids": [root["id"]]})
        png = OUT / "customers-edited.png"
        session.call("design_render", {"board": board, "items": [root["id"]], "scale": 1, "save_to": str(png)})
        calls = len(session.calls)
        after = session.call("design_read", {"board": board, "path": "Table", "fields": ["text"], "problems": False})
        header = next(node for node in after["nodes"] if node["name"] == "THead")
        by_id = {node["id"]: node for node in after["nodes"]}
        header_names = [by_id[child]["name"] for child in header["children"]]
        has_filter = any(node["name"] == "Filter/Status" for node in after["nodes"])
        result = {"calls": calls, "problems": checked["problem_count"], "header": header_names,
                  "has_filter": has_filter, "render": str(png), "server": session.version}
        (OUT / "result.json").write_text(json.dumps(result, indent=2))
        print(json.dumps(result, indent=2))
        for problem in checked["problems"][:20]:
            print("problem:", problem)
        print(session.report())
        sent_ids = any(isinstance(op.get("node"), int) for args in session.arguments for op in args.get("ops", []))
        checks = {
            f"calls ≤ {MAX_CALLS} (the read after, for the report, not counted)": calls <= MAX_CALLS,
            "edits name nodes by path, not ids": not sent_ids,
            "renamed": "Col/Total spent" in header_names and "Col/Amount spent" not in header_names,
            "moved": header_names[:2] == ["Col/Customer", "Col/Location"],
            "filter added": has_filter,
            "layout unbroken (cells line up)": column_lines_up(after),
            "design_check 0": checked["problem_count"] == 0,
        }
        for name, is_met in checks.items():
            print(("PASS " if is_met else "FAIL ") + name)
        return 0 if all(checks.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
