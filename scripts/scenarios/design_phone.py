"""DA5 · The phone version of DA1's *Customers* screen: 390 wide, the same tokens, data and type, rebuilt for a
narrow screen (a top bar with the menu, search, the summary in two rows, the customers as a list).

    cargo build -p fc-mcp
    python3 scripts/scenarios/design_phone.py

DA1's desktop screen is built first in a session that isn't counted; the phone screen goes next to it on the same
board, placed by the board (no coordinates).

Targets (docs/scenarios/DA5-phone-version.md): ≤ 10 calls, fill/hug only (no fixed width on a frame or a text but
the root's 390; avatars and icons keep their own size), `design_check` 0 in light and dark, render looked at.
"""

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from design_customers import (  # noqa: E402
    CUSTOMERS, build_customers, column, icon, new_design_space, row, rule, status_pill, text)
from mcp_session import REPO, Session  # noqa: E402

OUT = REPO / "target" / "scenarios" / "DA5"
PROJECT = "/tmp/fc-da5"
MAX_CALLS = 10
PHONE_WIDTH = 390
# Frames that keep a size of their own, like an icon: avatars and the round add button.
OWN_SIZE_NAMES = {"Avatar", "Add"}


def avatar(name):
    initials = "".join(part[0] for part in name.split())
    return row([text(initials, 11, 600, "$fg2")], name="Avatar", width=32, height=32, justify="center", radius=16,
               fill="$muted")


def topbar():
    add = row([icon("plus", color="$on-ink", size=16)], name="Add", width=32, height=32, justify="center",
              radius=16, fill="$ink")
    return row([icon("list", color="$fg", size=20, name="Menu"), text("Customers", 17, 600), add],
               name="Topbar", width="fill", padding=[10, 16], justify="space_between", fill="$bg")


def search():
    return row([icon("magnifying-glass", color="$fg3", size=16), text("Search customers", 14, 400, "$fg3")],
               name="Search", width="fill", gap=8, padding=[10, 12], radius="$radius-control", fill="$surface",
               stroke="$border")


def summary():
    def cell(label, value):
        return column([text(label, 12, 500, "$fg2"), text(value, 20, 600, letter_spacing=-0.3)],
                      name=f"Cell/{label}", width="fill", gap=4, padding=[12, 14])

    first = row([cell("Customers", "1,284"), rule(name="Divider", width=1, height="fill"),
                 cell("New this month", "86")], name="Pair", width="fill", align="start")
    second = row([cell("Returning", "38%"), rule(name="Divider", width=1, height="fill"),
                  cell("Average order", "$72.40")], name="Pair", width="fill", align="start")
    return column([first, rule(name="Divider", width="fill", height=1), second], name="Summary", width="fill",
                  radius="$radius-card", fill="$surface", stroke="$border", clip=True)


def customer(entry):
    name, email, _location, _orders, spent, status = entry
    who = column([text(name, 14, 500), text(email, 12.5, 400, "$fg2")], name="Who", width="fill", gap=2)
    money = column([text(spent, 13, 500), status_pill(status)], name="Spent", gap=4, align="end")
    return row([avatar(name), who, money], name=f"Row/{name}", width="fill", gap=12, padding=[12, 14],
               fill="$surface")


def phone_shell():
    content = column([search(), summary()], name="Content", key="phone-content", width="fill", gap=16,
                     padding=[16, 16, 24, 16], fill="$bg")
    return {"type": "frame", "key": "phone", "name": "Customers · Phone", "width": PHONE_WIDTH, "height": "hug",
            "layout": "vertical", "fill": "$bg", "clip": True,
            "children": [topbar(), rule(name="Topbar edge", width="fill", height=1), content]}


def customer_list():
    head = row([text("All customers", 14, 600), text("1,284", 13, 400, "$fg3")], name="Head", width="fill",
               padding=[12, 14], justify="space_between", fill="$surface")
    foot = row([text("Show all customers", 13, 500), icon("caret-right", color="$fg3", size=14)], name="Foot",
               width="fill", padding=[12, 14], justify="space_between", fill="$surface")
    rows = [customer(entry) for entry in CUSTOMERS]
    return column([head] + rows + [foot], name="List", width="fill", gap=1, radius="$radius-card",
                  fill="$border", stroke="$border", clip=True)


def fixed_widths(tree, root):
    """Frames and texts with a fixed width, other than the root and frames that keep their own size."""
    found = []
    for node in tree["nodes"]:
        if node["id"] == root or node["type"] not in ("frame", "text") or node["name"] in OWN_SIZE_NAMES:
            continue
        width = (node.get("sizing") or {}).get("width")
        if width not in ("fill", "hug"):
            found.append(f'{node["id"]} {node["name"]}')
    return found


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    with Session(project=PROJECT, fresh=True) as setup:
        board = new_design_space(setup, "Store admin")
        build_customers(setup, board)
    with Session(project=PROJECT) as session:
        applied = session.call("design_apply", {"board": board, "ops": [{"op": "insert", "node": phone_shell()}]})
        phone = applied["names"]["phone"]
        session.call("design_apply", {"board": board, "ops": [
            {"op": "insert", "parent": applied["names"]["phone-content"], "node": customer_list()}]})
        light = session.call("design_check", {"board": board, "ids": [phone]})
        light_png = OUT / "customers-phone.png"
        session.call("design_render", {"board": board, "items": [phone], "scale": 2, "save_to": str(light_png)})
        session.call("variables_mode_set", {"board": board, "item": phone, "mode": "dark"})
        dark = session.call("design_check", {"board": board, "ids": [phone]})
        dark_png = OUT / "customers-phone-dark.png"
        session.call("design_render", {"board": board, "items": [phone], "scale": 2, "save_to": str(dark_png)})
        session.call("variables_mode_set", {"board": board, "item": phone, "mode": "light"})
        calls = len(session.calls)
        tree = session.call("design_read", {"board": board, "ids": [phone], "problems": False})
        fixed = fixed_widths(tree, phone)
        root_node = next(node for node in tree["nodes"] if node["id"] == phone)
        result = {"calls": calls, "problems_light": light["problem_count"], "problems_dark": dark["problem_count"],
                  "nodes": len(tree["nodes"]), "size": [root_node["width"], root_node["height"]],
                  "fixed_widths": fixed, "renders": [str(light_png), str(dark_png)], "server": session.version}
        (OUT / "result.json").write_text(json.dumps(result, indent=2))
        print(json.dumps(result, indent=2))
        for problem in light["problems"] + dark["problems"]:
            print("problem:", problem)
        print(session.report())
        checks = {
            f"calls ≤ {MAX_CALLS}": calls <= MAX_CALLS,
            "0 hand-computed coordinates (no x or y sent)": not session.uses_coordinates(),
            "fill/hug only": not fixed,
            "design_check 0 (light)": light["problem_count"] == 0,
            "design_check 0 (dark)": dark["problem_count"] == 0,
        }
        for name, is_met in checks.items():
            print(("PASS " if is_met else "FAIL ") + name)
        return 0 if all(checks.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
