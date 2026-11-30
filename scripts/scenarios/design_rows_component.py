"""DA4 · Repeated rows as a component: DA1's Customers screen with its nine table rows as instances of one `Row`
main (the status pill is a nested `Pill` instance), then one change to the mains that every row follows.

    cargo build -p fc-mcp && python3 scripts/scenarios/design_rows_component.py

Targets (docs/scenarios/DA4-rows-from-a-component.md): build ≤ 20 calls, change ≤ 3 calls, 0 hand coordinates,
9 instances of one main and no detached copies, every row follows the change and keeps its own text,
`design_check` 0 before and after, both renders saved under target/scenarios/DA4/ and looked at.
"""

import shutil
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from customers_screen import CUSTOMERS, build  # noqa: E402
from mcp_session import REPO, Session  # noqa: E402

PROJECT = Path("/tmp/fc-da4")
OUT = REPO / "target" / "scenarios" / "DA4"


def texts(tree, root):
    """Every text of the subtree under `root`, in tree order."""
    nodes = {node["id"]: node for node in tree["nodes"]}
    found, stack = [], [root]
    while stack:
        node = nodes[stack.pop()]
        if "text" in node:
            found.append(node["text"]["text"])
        stack.extend(reversed(node.get("children", [])))
    return found, nodes


def main():
    shutil.rmtree(PROJECT, ignore_errors=True)
    OUT.mkdir(parents=True, exist_ok=True)
    with Session(PROJECT) as session:
        project = session.call("project_create", {"name": "Northwind"})["boards"][0]
        board = session.call("board_create", {"parent": project, "name": "Screens", "kind": "Design"})["boards"][0]
        names = build(session, board, rows="instances")
        check = session.call("design_check", {"board": board})
        session.call("design_render", {"board": board, "items": [names["screen"]],
                                       "save_to": str(OUT / "1-before.png")})
        build_calls = len(session.calls)
        print(f"build: {build_calls} calls, {check['problem_count']} problems")
        for problem in check["problems"][:10]:
            print("  ", problem)

        # The change: taller rows, the name in semibold, the pill without its dot. Only the mains change.
        # Keys inside a component are named through it in the answer: `row/name`, `pill/dot`.
        change = session.call("design_apply", {"board": board, "ops": [
            {"op": "update", "node": names["row/cells"], "padding": [16, 18]},
            {"op": "update", "node": names["row/name"], "font_weight": 600},
            {"op": "update", "node": names["pill/dot"], "visible": False}]})
        after = session.call("design_check", {"board": board})
        session.call("design_render", {"board": board, "items": [names["screen"]],
                                       "save_to": str(OUT / "2-after.png")})
        change_calls = len(session.calls) - build_calls

        tree = session.call("design_read", {"board": board, "ids": [names["screen"]], "fields": ["text", "layout"]})
        session.calls.pop()
        print(f"change: {change_calls} calls, {after['problem_count']} problems")
        failures = []
        instances = [node for node in tree["nodes"] if node["type"] == "instance"]
        rows = [node for node in instances if node.get("component", {}).get("main") == names["row"]]
        pills = [node for node in instances if node.get("component", {}).get("main") == names["pill"]]
        if len(rows) != len(CUSTOMERS):
            failures.append(f"{len(rows)} row instances, expected {len(CUSTOMERS)}")
        if len(pills) != len(CUSTOMERS):
            failures.append(f"{len(pills)} nested pill instances, expected {len(CUSTOMERS)}")
        for row, customer in zip(rows, CUSTOMERS):
            row_texts, nodes = texts(tree, row["id"])
            if row_texts[1] != customer[0] or row_texts[-1] != customer[5]:
                failures.append(f"row {row['id']} lost its overrides: {row_texts}")
            cells = nodes[row["children"][1]]
            if cells["layout"]["padding"][0] != 16:
                failures.append(f"row {row['id']} padding {cells['layout']['padding']}")
            name = next(node for node in nodes.values() if node.get("text", {}).get("text") == customer[0])
            if name["text"]["font_weight"] != 600:
                failures.append(f"row {row['id']} name weight {name['text']['font_weight']}")
        for pill in pills:
            dot = next(node for node in tree["nodes"] if node["id"] == pill["children"][0])
            if not dot.get("hidden"):
                failures.append(f"pill {pill['id']} still shows its dot")
        if build_calls > 20:
            failures.append(f"build took {build_calls} calls (> 20)")
        if change_calls > 3:
            failures.append(f"change took {change_calls} calls (> 3)")
        if check["problem_count"] or after["problem_count"]:
            failures.append(f"design_check: {check['problem_count']} before, {after['problem_count']} after")
        print(f"rows {len(rows)}, pills {len(pills)}, change answered {len(change.get('items', []))} new items")
        print(session.report())
        print("renders:", OUT / "1-before.png", OUT / "2-after.png")
        if failures:
            print("FAILED:")
            for failure in failures:
                print("  ", failure)
            sys.exit(1)
        print("DA4 passed")


if __name__ == "__main__":
    main()
