"""DA9 · A dashboard on a grid: a *Sales overview* screen with 12-column layout guides, its cards in a grid auto
layout (KPIs span 3, the chart 8, top products 4, recent orders 12), then resized from 1440 to 1024 wide.

    cargo build -p fc-mcp
    python3 scripts/scenarios/design_grid_dashboard.py

The project, the design space and DA1's tokens are set up first in a session that isn't counted.

Targets (docs/scenarios/DA9-grid-dashboard.md): ≤ 6 calls, 0 hand-computed coordinates, `design_check` 0 at both
widths, every card's edges on the layout guide's columns at both widths, renders looked at.
"""

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from design_customers import column, icon, new_design_space, row, rule, text, variables  # noqa: E402
from mcp_session import REPO, Session  # noqa: E402

OUT = REPO / "target" / "scenarios" / "DA9"
PROJECT = "/tmp/fc-da9"
MAX_CALLS = 6
MARGIN = 32
GUTTER = 20
COLUMNS = 12

KPIS = [("Revenue", "$48,210", "+12.4%"), ("Orders", "1,326", "+6.1%"), ("Average order", "$36.36", "+2.0%"),
        ("Returning customers", "38%", "+1.2%")]
MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
REVENUE = [21, 24, 22, 28, 31, 29, 34, 36, 33, 39, 42, 48]  # thousands of dollars
PRODUCTS = [("Linen shirt", "$12,400"), ("Canvas tote", "$8,930"), ("Wool beanie", "$6,210"),
            ("Ceramic mug", "$4,870"), ("Cotton socks", "$3,150")]
ORDERS = [("#1042", "Amelia Hart", "Nov 30", "Paid", "$184.00"), ("#1041", "Jonah Weiss", "Nov 30", "Paid", "$62.50"),
          ("#1040", "Priya Raman", "Nov 29", "Refunded", "$240.00"), ("#1039", "Kenji Sato", "Nov 29", "Paid", "$96.10")]
BAR_HEIGHT = 180  # the tallest bar, in pixels; the others are scaled to it


def card(title, children, span, **props):
    head = row([text(title, 14, 600)], name="Head", width="fill")
    node = column([head] + children, name=f"Card/{title}", width="fill", height="fill", gap=16, padding=[16, 18],
                  radius="$radius-card", fill="$surface", stroke="$border", column_span=span)
    node.update(props)
    return node


def kpi(label, value, delta):
    node = column([text(label, 12.5, 500, "$fg2"),
                   row([text(value, 24, 600, letter_spacing=-0.5), text(delta, 12.5, 500, "$accent-text")],
                       name="Value", gap=8, align="end")],
                  name=f"KPI/{label}", width="fill", height="fill", gap=8, padding=[16, 18],
                  radius="$radius-card", fill="$surface", stroke="$border", column_span=3)
    return node


def chart():
    top = max(REVENUE)
    bars = []
    for month, value in zip(MONTHS, REVENUE):
        is_current = month == MONTHS[-1]
        bar = {"type": "rect", "name": "Bar", "width": "fill", "height": round(BAR_HEIGHT * value / top),
               "radius": 4, "fill": "$accent" if is_current else "$border"}
        bars.append(column([bar, text(month, 11.5, 500 if is_current else 400, "$fg" if is_current else "$fg2")],
                           name=f"Month/{month}", width="fill", gap=6, align="center"))
    plot = row(bars, name="Bars", width="fill", gap=8, align="end")
    return card("Revenue by month", [text("$48,210 this month", 12.5, 400, "$fg2"), plot], 8)


def top_products():
    rows = []
    for index, (name, amount) in enumerate(PRODUCTS):
        if index:
            rows.append(rule(name="Divider", width="fill", height=1))
        rows.append(row([text(name, 13, 500), text(amount, 13, 400, "$fg2")], name=f"Product/{name}",
                        width="fill", justify="space_between", padding=[10, 0]))
    return card("Top products", [column(rows, name="List", width="fill")], 4)


def recent_orders():
    columns = [("Order", "fill"), ("Customer", "fill"), ("Date", "fill"), ("Status", "fill"), ("Total", 120)]

    def line(cells, weight, color, name):
        children = []
        for (title, width), value in zip(columns, cells):
            is_total = title == "Total"
            children.append(row([text(value, 13 if weight == 400 else 11.5, weight if not is_total else 500,
                                       color)], name=f"Col/{title}", width=width,
                                justify="end" if is_total else "start"))
        return row(children, name=name, width="fill", gap=16, padding=[10, 0])

    lines = [line([title for title, _ in columns], 600, "$fg2", "THead")]
    for order in ORDERS:
        lines.append(rule(name="Divider", width="fill", height=1))
        lines.append(line(order, 400, "$fg", f"Order/{order[0]}"))
    return card("Recent orders", [column(lines, name="Table", width="fill")], 12)


def dashboard():
    topbar = row([text("Sales overview", 20, 600, letter_spacing=-0.4),
                  row([icon("calendar-blank", color="$fg2", size=14), text("Last 12 months", 13, 500)],
                      name="Range", gap=6, padding=[7, 12], radius="$radius-control", fill="$surface",
                      stroke="$border")],
                 name="Topbar", width="fill", padding=[16, MARGIN], justify="space_between", fill="$bg")
    cards = [kpi(*entry) for entry in KPIS] + [chart(), top_products(), recent_orders()]
    grid = column(cards, name="Grid", key="grid", width="fill", padding=[8, MARGIN, 32, MARGIN],
                  columns=COLUMNS, gap=GUTTER, row_gap=GUTTER, fill="$bg")
    guides = [{"kind": "columns", "count": COLUMNS, "gutter": GUTTER, "margin": MARGIN}]
    return {"type": "frame", "key": "dashboard", "name": "Sales overview", "width": 1440, "height": "hug",
            "layout": "vertical", "fill": "$bg", "clip": True, "guides": guides,
            "children": [topbar, rule(name="Topbar edge", width="fill", height=1), grid]}


def guide_columns(width):
    """The layout guide's columns at `width`: (start, end) from the root's left edge."""
    track = (width - 2 * MARGIN - GUTTER * (COLUMNS - 1)) / COLUMNS
    return [(MARGIN + index * (track + GUTTER), MARGIN + index * (track + GUTTER) + track) for index in range(COLUMNS)]


def off_guides(tree, grid_id, width):
    """Cards whose left or right edge isn't on a guide column edge (0.5 px slack)."""
    columns = guide_columns(width)
    starts = [start for start, _ in columns]
    ends = [end for _, end in columns]
    by_id = {node["id"]: node for node in tree["nodes"]}
    grid = by_id[grid_id]
    wrong = []
    for child in grid["children"]:
        node = by_id[child]
        left = grid["x"] + node["x"]
        right = left + node["width"]
        if min(abs(left - start) for start in starts) > 0.5 or min(abs(right - end) for end in ends) > 0.5:
            wrong.append(f'{node["name"]} {left:.1f}–{right:.1f}')
    return wrong


def look(session, board, root, grid, width, name):
    checked = session.call("design_check", {"board": board, "ids": [root]})
    png = OUT / name
    session.call("design_render", {"board": board, "items": [root], "scale": 1, "save_to": str(png)})
    return checked, str(png)


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    with Session(project=PROJECT, fresh=True) as setup:
        board = new_design_space(setup, "Store admin")
        setup.call("variables_set", {"board": board, "variables": variables()})
    with Session(project=PROJECT) as session:
        applied = session.call("design_apply", {"board": board, "ops": [{"op": "insert", "node": dashboard()}]})
        root = applied["names"]["dashboard"]
        grid = applied["names"]["grid"]
        wide, wide_png = look(session, board, root, grid, 1440, "dashboard-1440.png")
        wide_tree = session.call("design_read", {"board": board, "ids": [grid], "depth": 1, "problems": False})
        session.call("design_apply", {"board": board, "ops": [{"op": "update", "node": root, "width": 1024}]})
        narrow, narrow_png = look(session, board, root, grid, 1024, "dashboard-1024.png")
        counted = [name for name in session.calls if name != "design_read"]
        narrow_tree = session.call("design_read", {"board": board, "ids": [grid], "depth": 1, "problems": False})
        layout = session.call("design_read", {"board": board, "ids": [root], "depth": 0, "fields": ["layout"]})
        result = {
            "calls": len(counted),
            "problems_1440": wide["problem_count"],
            "problems_1024": narrow["problem_count"],
            "off_guides_1440": off_guides(wide_tree, grid, 1440),
            "off_guides_1024": off_guides(narrow_tree, grid, 1024),
            "guides": layout["nodes"][0]["layout"]["guides"],
            "renders": [wide_png, narrow_png],
            "server": session.version,
        }
        (OUT / "result.json").write_text(json.dumps(result, indent=2))
        print(json.dumps(result, indent=2))
        for problem in wide["problems"] + narrow["problems"]:
            print("problem:", problem)
        print(session.report())
        checks = {
            f"calls ≤ {MAX_CALLS} (the reads that measure the guides not counted)": len(counted) <= MAX_CALLS,
            "0 hand-computed coordinates (no x or y sent)": not session.uses_coordinates(),
            "12-column layout guides on the root": len(result["guides"]) == 1 and result["guides"][0]["count"] == 12,
            "design_check 0 at 1440": wide["problem_count"] == 0,
            "design_check 0 at 1024": narrow["problem_count"] == 0,
            "cards on the guides at 1440": not result["off_guides_1440"],
            "cards on the guides at 1024": not result["off_guides_1024"],
        }
        for name, is_met in checks.items():
            print(("PASS " if is_met else "FAIL ") + name)
        return 0 if all(checks.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
