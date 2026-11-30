"""DA1 · Design a screen from a brief: the *Customers* page of a Shopify-like store admin, 1440 × 1024, after
`~/Documents/design-work/designv2.md` v5 (tokens light/dark, Geist in three weights, icons, one signal per row).

    cargo build -p fc-mcp
    python3 scripts/scenarios/design_customers.py

Targets (docs/scenarios/DA1-screen-from-a-brief.md): ≤ 20 calls, 0 hand-computed coordinates (only auto layout,
fill and hug), every node inside the root frame, 3 weights of one family, icons, tokens only with light and dark
modes, `design_check` 0 problems in both modes, renders saved under `target/scenarios/DA1/` and looked at.

Other scenarios reuse `build_customers` (DA3 edits it, DA5 makes its phone version, DA6 exports it).
"""

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from mcp_session import REPO, Session  # noqa: E402

OUT = REPO / "target" / "scenarios" / "DA1"
PROJECT = "/tmp/fc-da1"
MAX_CALLS = 20
FONT = "Geist"

# designv2 §3 (v5 tokens). Deviations, judged by the guide's own WCAG rule (§9.1): `fg3` is the lightest grey
# allowed for words (#78716C light; #8A8580 dark instead of #57534E, which is 2.6:1 on the dark surface), and the
# pill labels use the 700 shade of their colour so they reach 4.5:1 on the soft fill.
TOKENS = {
    "bg": ("#FAFAF9", "#0A0A0A"),
    "surface": ("#FFFFFF", "#141414"),
    "muted": ("#F4F4F2", "#1C1C1C"),
    "border": ("#E7E5E4", "#262626"),
    "fg": ("#0C0A09", "#FAFAF9"),
    "fg2": ("#57534E", "#A8A29E"),
    "fg3": ("#78716C", "#8A8580"),
    "ink": ("#0C0A09", "#FAFAF9"),
    "on-ink": ("#FAFAF9", "#0C0A09"),
    "accent": ("#16A34A", "#22C55E"),
    "accent-soft": ("#DCFCE7", "#052E16"),
    "accent-text": ("#15803D", "#4ADE80"),
    "amber": ("#D97706", "#FBBF24"),
    "amber-soft": ("#FEF3C7", "#451A03"),
    "amber-text": ("#B45309", "#FBBF24"),
}
NUMBERS = {"radius-card": 12, "radius-control": 8, "gap-page": 20}

NAV = [
    ("house", "Home"),
    ("receipt", "Orders"),
    ("tag", "Products"),
    ("users", "Customers"),
    ("chart-bar", "Analytics"),
    ("megaphone", "Marketing"),
    ("percent", "Discounts"),
]
CHANNELS = [("storefront", "Online Store"), ("cash-register", "Point of Sale")]

# Name, email, location, orders, amount spent, status. Statuses: one signal per row (study §5).
CUSTOMERS = [
    ("Amelia Hart", "amelia.hart@fastmail.com", "Portland, US", "14", "$1,284.50", "Active"),
    ("Jonah Weiss", "jonah@weiss.studio", "Berlin, DE", "9", "$812.00", "Active"),
    ("Priya Raman", "priya.raman@gmail.com", "Toronto, CA", "22", "$2,406.75", "Active"),
    ("Lucas Moreau", "l.moreau@orange.fr", "Lyon, FR", "3", "$146.20", "Invited"),
    ("Sofia Alvarez", "sofia.alvarez@outlook.com", "Madrid, ES", "11", "$968.40", "Active"),
    ("Kenji Sato", "kenji.sato@icloud.com", "Osaka, JP", "6", "$503.10", "Active"),
    ("Grace Okafor", "grace@okafor.co", "Lagos, NG", "1", "$42.00", "Disabled"),
    ("Mateo Rossi", "mateo.rossi@libero.it", "Milan, IT", "17", "$1,730.90", "Active"),
    ("Hannah Lee", "hannah.lee@proton.me", "Seattle, US", "5", "$389.60", "Invited"),
]
COLUMNS = [("Customer", "fill", "left"), ("Email", 260, "left"), ("Location", 150, "left"),
           ("Orders", 80, "right"), ("Amount spent", 130, "right"), ("Status", 130, "left")]
PILLS = {"Active": ("$accent-soft", "$accent", "$accent-text"),
         "Invited": ("$amber-soft", "$amber", "$amber-text"),
         "Disabled": ("$muted", "$fg3", "$fg2")}


def text(words, size=13, weight=400, color="$fg", **props):
    node = {"type": "text", "text": words, "font_family": FONT, "font_size": size, "font_weight": weight,
            "color": color}
    node.update(props)
    return node


def icon(slug, color="$fg2", size=16, **props):
    node = {"type": "icon", "icon": slug, "width": size, "height": size, "color": color}
    node.update(props)
    return node


def row(children, **props):
    node = {"type": "frame", "layout": "horizontal", "align": "center", "fill": "none", "children": children}
    node.update(props)
    return node


def column(children, **props):
    node = {"type": "frame", "layout": "vertical", "fill": "none", "children": children}
    node.update(props)
    return node


def rule(**props):
    """A 1 px hairline that fills the parent's cross axis."""
    node = {"type": "rect", "fill": "$border"}
    node.update(props)
    return node


def nav_item(icon_name, label, is_active=False):
    weight = 600 if is_active else 500
    color = "$fg" if is_active else "$fg2"
    return row([icon(icon_name, color=color), text(label, 13, weight, color)],
               name=f"Nav/{label}", key=f"nav-{label.lower().replace(' ', '-')}", width="fill",
               gap=10, padding=[7, 10], radius="$radius-control", fill="$muted" if is_active else "none")


def sidebar():
    workspace = row([
        row([text("N", 13, 600, "$on-ink")], name="Logo", width=28, height=28, justify="center",
            radius="$radius-control", fill="$ink"),
        column([text("Northwind Goods", 13, 600), text("Online store", 12, 400, "$fg2")], name="Store", gap=1),
    ], name="Workspace", width="fill", gap=10, padding=[4, 6])
    search = row([icon("magnifying-glass", color="$fg3", size=14), text("Search", 13, 400, "$fg3")],
                 name="Search", width="fill", gap=8, padding=[7, 10], radius="$radius-control",
                 fill="$surface", stroke="$border")
    nav = column([nav_item(name, label, label == "Customers") for name, label in NAV],
                 name="Nav", key="nav", width="fill", gap=2)
    channels = column([text("SALES CHANNELS", 11, 600, "$fg3", letter_spacing=0.8, name="Group label")]
                      + [nav_item(name, label) for name, label in CHANNELS],
                      name="Channels", width="fill", gap=2)
    spacer = column([], name="Spacer", width="fill", height="fill")
    me = row([
        row([text("MC", 11, 600, "$fg2")], name="Avatar", width=28, height=28, justify="center", radius=14,
            fill="$muted"),
        column([text("Maya Chen", 13, 500), text("Owner", 12, 400, "$fg2")], name="Who", width="fill", gap=1),
        icon("gear", name="Settings"),
    ], name="Me", width="fill", gap=10, padding=[6, 6])
    return column([workspace, search, nav, channels, spacer, me], name="Sidebar", key="sidebar", width=240,
                  height="fill", gap=16, padding=[16, 12], fill="$bg")


def button(label, icon_name, is_primary=False, is_icon_after=False, **props):
    fill = "$ink" if is_primary else "$surface"
    color = "$on-ink" if is_primary else "$fg"
    parts = [icon(icon_name, color=color, size=14), text(label, 13, 500, color)]
    if is_icon_after:
        parts.reverse()
    node = row(parts,
               name=f"Button/{label}", gap=6, padding=[7, 12], radius="$radius-control", fill=fill)
    if not is_primary:
        node["stroke"] = "$border"
    node.update(props)
    return node


def topbar():
    crumbs = row([text("Store", 13, 400, "$fg2"), icon("caret-right", color="$fg3", size=12),
                  text("Customers", 13, 600)], name="Crumbs", gap=6)
    actions = row([button("Export", "download-simple"), button("Add customer", "plus", is_primary=True)],
                  name="Actions", gap=8)
    return row([crumbs, actions], name="Topbar", key="topbar", width="fill", height=56, padding=[0, 32],
               justify="space_between", fill="$bg")


def summary():
    cells = [("Customers", "1,284"), ("New this month", "86"), ("Returning", "38%"), ("Average order", "$72.40")]
    children = []
    for index, (label, value) in enumerate(cells):
        if index:
            children.append(rule(name="Divider", width=1, height="fill"))
        children.append(column([text(label, 12.5, 500, "$fg2"), text(value, 22, 600, letter_spacing=-0.4)],
                               name=f"Cell/{label}", width="fill", gap=6, padding=[16, 18]))
    return row(children, name="Summary", key="summary", width="fill", radius="$radius-card", fill="$surface",
               stroke="$border", align="start", clip=True)


def cell(column_spec, content):
    title, width, side = column_spec
    return row([content], name=f"Col/{title}", width=width, justify="end" if side == "right" else "start")


def table_head():
    cells = [cell(spec, text(spec[0], 11.5, 600, "$fg2")) for spec in COLUMNS]
    return row(cells, name="THead", key="thead", width="fill", gap=16, padding=[8, 18], fill="$muted")


def status_pill(status):
    fill, dot, color = PILLS[status]
    return row([{"type": "ellipse", "name": "Dot", "width": 6, "height": 6, "fill": dot},
                text(status, 12, 500, color)], name="Pill", gap=6, padding=[2, 8], radius=999, fill=fill)


def customer_row(customer):
    name, email, location, orders, spent, status = customer
    initials = "".join(part[0] for part in name.split())
    who = row([row([text(initials, 11, 600, "$fg2")], name="Avatar", width=28, height=28, justify="center",
                   radius=14, fill="$muted"),
               text(name, 13, 500)], name="Who", gap=10)
    contents = [who, text(email, 13, 400, "$fg2"), text(location, 13, 400, "$fg2"), text(orders, 13),
                text(spent, 13, 500), status_pill(status)]
    cells = [cell(spec, content) for spec, content in zip(COLUMNS, contents)]
    return row(cells, name=f"Row/{name}", width="fill", gap=16, padding=[11, 18], fill="$surface")


def table():
    head = row([text("All customers", 14, 600),
                row([icon("magnifying-glass", color="$fg3", size=14), text("Search customers", 13, 400, "$fg3")],
                    name="Search", key="table-search", width=280, gap=8, padding=[7, 10],
                    radius="$radius-control", fill="$surface", stroke="$border")],
               name="Head", key="table-head", width="fill", padding=[12, 18], justify="space_between",
               fill="$surface")
    body = column([customer_row(customer) for customer in CUSTOMERS], name="Rows", key="rows", width="fill",
                  gap=1, fill="$border")
    foot = row([text(f"Showing {len(CUSTOMERS)} of 1,284", 13, 400, "$fg3"),
                row([button("Previous", "caret-left"), button("Next", "caret-right", is_icon_after=True)], name="Pages", gap=8)],
               name="Foot", width="fill", padding=[10, 18], justify="space_between", fill="$surface")
    return column([head, table_head(), body, foot], name="Table", key="table", width="fill", gap=1,
                  radius="$radius-card", fill="$border", stroke="$border", clip=True)


def content():
    head = row([column([text("Customers", 24, 600, letter_spacing=-0.5),
                        text("Everyone who has bought from the store or has an account.", 13, 400, "$fg2")],
                       name="Title", gap=4)],
               name="Page head", width="fill")
    return column([head, summary()], name="Content", key="content", width="fill", height="fill",
                  gap="$gap-page", padding=[28, 32], fill="$bg")


def variables():
    listed = [{"name": name, "values": {"light": light, "dark": dark}} for name, (light, dark) in TOKENS.items()]
    listed += [{"name": name, "value": value} for name, value in NUMBERS.items()]
    return listed


def build_customers(session, board):
    """Builds the screen on `board` in 4 calls (tokens, then shell, content and table). Returns the root's id."""
    session.call("variables_set", {"board": board, "variables": variables()})
    shell = {"type": "frame", "key": "screen", "name": "Customers", "width": 1440, "height": 1024,
             "layout": "horizontal", "fill": "$bg", "clip": True, "children": [
                 sidebar(), rule(name="Sidebar edge", width=1, height="fill"),
                 column([topbar(), rule(name="Topbar edge", width="fill", height=1)], name="Main", key="main",
                        width="fill", height="fill", fill="$bg")]}
    applied = session.call("design_apply", {"board": board, "ops": [{"op": "insert", "node": shell}]})
    root = applied["names"]["screen"]
    main = applied["names"]["main"]
    applied = session.call("design_apply", {"board": board, "ops": [
        {"op": "insert", "parent": main, "node": content()}]})
    content_id = applied["names"]["content"]
    session.call("design_apply", {"board": board, "ops": [{"op": "insert", "parent": content_id, "node": table()}]})
    return root


def new_design_space(session, name):
    """A fresh project with one design space; returns the board id."""
    project = session.call("project_create", {"name": name})["boards"][0]
    return session.call("board_create", {"parent": project, "name": name, "kind": "Design"})["boards"][0]


def tree_facts(tree, root):
    """What the targets need from a `design_read` of the root with `fields: all`."""
    nodes = {node["id"]: node for node in tree["nodes"]}
    weights = {node["text"]["font_weight"] for node in nodes.values() if node.get("text")}
    families = {node["text"]["font_family"] for node in nodes.values() if node.get("text")}
    icons = sum(1 for node in nodes.values() if node["type"] == "icon")
    outside = [node["id"] for node in nodes.values() if node["id"] != root and node.get("parent") not in nodes]
    untokened = []
    for node in nodes.values():
        style = node.get("style") or {}
        tokens = node.get("tokens") or {}
        is_text = node["type"] == "text"
        has_fill = style.get("fill", "none") != "none" and not is_text and node["type"] != "icon"
        if has_fill and not tokens.get("fill"):
            untokened.append(node["id"])
        if (is_text or node["type"] == "icon") and not tokens.get("color"):
            untokened.append(node["id"])
    return {"nodes": len(nodes), "weights": sorted(weights), "families": sorted(families), "icons": icons,
            "outside_root": outside, "untokened": untokened}


def render(session, board, root, name):
    path = OUT / name
    session.call("design_render", {"board": board, "items": [root], "scale": 1, "save_to": str(path)})
    return str(path)


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    with Session(project=PROJECT, fresh=True) as session:
        board = new_design_space(session, "Store admin")
        root = build_customers(session, board)
        light = session.call("design_check", {"board": board, "ids": [root]})
        light_png = render(session, board, root, "customers.png")
        session.call("variables_mode_set", {"board": board, "item": root, "mode": "dark"})
        dark = session.call("design_check", {"board": board, "ids": [root]})
        dark_png = render(session, board, root, "customers-dark.png")
        session.call("variables_mode_set", {"board": board, "item": root, "mode": "light"})
        calls = len(session.calls)
        tree = session.call("design_read", {"board": board, "ids": [root], "fields": ["all"], "problems": False})
        facts = tree_facts(tree, root)
        result = {
            "calls": calls,
            "problems_light": light["problem_count"],
            "problems_dark": dark["problem_count"],
            "problems": light["problems"] + dark["problems"],
            **facts,
            "renders": [light_png, dark_png],
            "server": session.version,
        }
        (OUT / "result.json").write_text(json.dumps(result, indent=2))
        print(json.dumps({key: value for key, value in result.items() if key != "problems"}, indent=2))
        for problem in result["problems"][:20]:
            print("problem:", problem)
        print(session.report())
        checks = {
            f"calls ≤ {MAX_CALLS} (design_read for the report not counted)": calls <= MAX_CALLS,
            "0 hand-computed coordinates (no x or y sent)": not session.uses_coordinates(),
            "design_check 0 (light)": light["problem_count"] == 0,
            "design_check 0 (dark)": dark["problem_count"] == 0,
            "every node inside the root": not facts["outside_root"],
            "one family, 3 weights": facts["families"] == [FONT] and facts["weights"] == [400, 500, 600],
            "icons": facts["icons"] >= 10,
            "colours only from tokens": not facts["untokened"],
        }
        for name, is_met in checks.items():
            print(("PASS " if is_met else "FAIL ") + name)
        return 0 if all(checks.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
