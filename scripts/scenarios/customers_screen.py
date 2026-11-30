"""DA1's *Customers* screen (designv2.md v5: tokens light/dark, three weights, Phosphor icons), built over MCP so
other scenarios can start from it: DA4 (rows as instances of one component), DA2 (restyle), DA8 (top bar from a
design system).

    from customers_screen import TOKENS, build
    screen = build(session, board, rows="instances")   # or rows="subtrees" (DA1's way)

`build` makes 4 calls (variables_set, the shell, the components or nothing, the table) and returns the ids it
needs later. No coordinate is computed here: every node is placed by auto layout, fill and hug.
"""

# designv2.md §3, with `fg3` darkened to pass WCAG AA as text in both modes (the guide's `#A8A29E` light and
# `#57534E` dark are 2.4:1; DA2's finding). Light `#736D68` is 4.6:1 on `muted`, dark `#8A847E` 4.6:1 on `muted`.
TOKENS = {
    "bg": {"light": "#FAFAF9", "dark": "#0A0A0A"},
    "surface": {"light": "#FFFFFF", "dark": "#141414"},
    "muted": {"light": "#F4F4F2", "dark": "#1C1C1C"},
    "border": {"light": "#E7E5E4", "dark": "#262626"},
    "fg": {"light": "#0C0A09", "dark": "#FAFAF9"},
    "fg2": {"light": "#57534E", "dark": "#A8A29E"},
    "fg3": {"light": "#736D68", "dark": "#8A847E"},
    "ink": {"light": "#0C0A09", "dark": "#FAFAF9"},
    "on-ink": {"light": "#FAFAF9", "dark": "#0C0A09"},
    # The brand colour of the primary action and the logo: the guide's ink until a restyle (DA2) gives it a hue.
    "brand": {"light": "#0C0A09", "dark": "#FAFAF9"},
    "on-brand": {"light": "#FAFAF9", "dark": "#0C0A09"},
    "accent": {"light": "#16A34A", "dark": "#22C55E"},
    "accent-soft": {"light": "#DCFCE7", "dark": "#052E16"},
    "blue": {"light": "#2563EB", "dark": "#60A5FA"},
    "blue-soft": {"light": "#DBEAFE", "dark": "#172554"},
    "amber": {"light": "#D97706", "dark": "#FBBF24"},
    "amber-soft": {"light": "#FEF3C7", "dark": "#451A03"},
}
NUMBERS = {"radius-card": 12, "radius-control": 8, "gap-page": 24, "pad-page": 32}

# The guide's own dark `fg3`, to show DA2's finding.
GUIDE_FG3 = {"light": "#A8A29E", "dark": "#57534E"}

NAV = [("house", "Home"), ("receipt", "Orders"), ("package", "Products"), ("users", "Customers"),
       ("chart-bar", "Analytics"), ("tag", "Discounts"), ("gear", "Settings")]
ACTIVE_NAV = "Customers"

SUMMARY = [("Total customers", "2,384", "+312 this month"), ("Returning", "41.2%", "of orders last 30 days"),
           ("Average order", "$86.40", "up $4.10 from October"), ("Open carts", "57", "$4,920 waiting")]

COLUMNS = [("Customer", 240), ("Email", "fill"), ("Location", 170), ("Orders", 80), ("Spent", 100), ("Status", 110)]

# Name, email, location, orders, spent, status. Real-looking shop data (no lorem).
CUSTOMERS = [
    ("Ada Byron", "ada@analytical.io", "London, UK", "14", "$1,284.00", "Active"),
    ("Alan Turing", "alan@bletchley.dev", "Manchester, UK", "9", "$742.50", "Active"),
    ("Grace Hopper", "grace@cobol.org", "Arlington, US", "22", "$2,310.75", "Active"),
    ("Edsger Dijkstra", "edsger@shortest.nl", "Austin, US", "3", "$128.00", "New"),
    ("Barbara Liskov", "barbara@substitute.edu", "Boston, US", "11", "$964.20", "Active"),
    ("Donald Knuth", "don@taocp.net", "Stanford, US", "1", "$42.00", "New"),
    ("Margaret Hamilton", "margaret@apollo.space", "Paoli, US", "7", "$618.90", "Paused"),
    ("Linus Torvalds", "linus@kernel.fi", "Portland, US", "5", "$377.35", "Active"),
    ("Frances Allen", "fran@optimize.com", "Peru, US", "0", "$0.00", "Paused"),
]
STATUS_TONES = {"Active": ("$accent", "$accent-soft"), "New": ("$blue", "$blue-soft"), "Paused": ("$amber", "$amber-soft")}


def variables(fg3=None):
    """`variables_set` arguments' variable list for the screen's tokens."""
    tokens = dict(TOKENS)
    if fg3:
        tokens["fg3"] = fg3
    colours = [{"name": name, "values": values} for name, values in tokens.items()]
    numbers = [{"name": name, "value": value} for name, value in NUMBERS.items()]
    return colours + numbers


def clear(node):
    """A wrapper frame: new frames are white, so wrappers say `fill: none`."""
    node.setdefault("fill", "none")
    for child in node.get("children", []):
        if child.get("type") == "frame":
            clear(child)
    return node


def text(value, size=13, weight=400, color="$fg", **extra):
    return {"type": "text", "text": value, "font_size": size, "font_weight": weight, "color": color, **extra}


def icon(name, color="$fg2", size=16):
    return {"type": "icon", "icon": name, "width": size, "height": size, "color": color}


def nav_item(icon_name, label):
    is_active = label == ACTIVE_NAV
    return {"type": "frame", "name": f"Nav {label}", "layout": "horizontal", "gap": 10, "align": "center",
            "width": "fill", "padding": [8, 10], "radius": "$radius-control",
            "fill": "$muted" if is_active else "none", "children": [
                icon(icon_name, "$fg" if is_active else "$fg2"),
                text(label, 13.5, 600 if is_active else 500, "$fg" if is_active else "$fg2")]}


def sidebar():
    return clear({"type": "frame", "key": "sidebar", "name": "Sidebar", "width": 240, "height": "fill",
            "layout": "vertical", "gap": 4, "padding": [20, 16], "fill": "$bg", "stroke": "$border", "children": [
                {"type": "frame", "name": "Workspace", "layout": "horizontal", "gap": 10, "align": "center",
                 "width": "fill", "padding": [0, 6, 16, 6], "children": [
                    {"type": "frame", "name": "Logo", "width": 28, "height": 28, "radius": 7, "fill": "$brand",
                     "layout": "horizontal", "align": "center", "justify": "center",
                     "children": [icon("storefront", "$on-brand", 16)]},
                    {"type": "frame", "layout": "vertical", "gap": 1, "children": [
                        text("Northwind Goods", 13.5, 600), text("Store admin", 12, 400, "$fg2")]}]},
                {"type": "frame", "name": "Search", "layout": "horizontal", "gap": 8, "align": "center",
                 "width": "fill", "padding": [7, 10], "radius": "$radius-control", "fill": "$surface",
                 "stroke": "$border", "children": [icon("magnifying-glass", "$fg3", 14),
                                                   text("Search or jump to…", 12.5, 400, "$fg3")]},
                {"type": "frame", "name": "Gap", "width": "fill", "height": 12, "fill": "none"},
                *[nav_item(icon_name, label) for icon_name, label in NAV],
                {"type": "frame", "name": "Spacer", "width": "fill", "height": "fill", "fill": "none"},
                {"type": "frame", "name": "Me", "layout": "horizontal", "gap": 10, "align": "center",
                 "width": "fill", "padding": [8, 6], "children": [
                    {"type": "frame", "name": "Avatar", "width": 30, "height": 30, "radius": 15, "fill": "$muted",
                     "layout": "horizontal", "align": "center", "justify": "center",
                     "children": [text("MR", 11, 600, "$fg2")]},
                    {"type": "frame", "layout": "vertical", "gap": 1, "width": "fill", "children": [
                        text("Maya Ruiz", 13, 600), text("Owner", 12, 400, "$fg2")]},
                    icon("gear", "$fg2", 16)]}]})


def top_bar():
    return clear({"type": "frame", "key": "topbar", "name": "Top bar", "width": "fill", "height": 56,
            "layout": "horizontal", "align": "center", "justify": "space_between", "padding": [0, 32],
            "fill": "$surface", "stroke": "$border", "children": [
                {"type": "frame", "name": "Crumbs", "layout": "horizontal", "gap": 8, "align": "center", "children": [
                    text("Store", 13, 500, "$fg2"), text("/", 13, 400, "$fg3"), text("Customers", 13, 600)]},
                {"type": "frame", "name": "Actions", "layout": "horizontal", "gap": 8, "align": "center",
                 "children": [
                    {"type": "frame", "name": "Ask", "layout": "horizontal", "padding": 8,
                     "radius": "$radius-control", "children": [icon("sparkle", "$fg2", 18)]},
                    {"type": "frame", "name": "Alerts", "layout": "horizontal", "padding": 8,
                     "radius": "$radius-control", "children": [icon("bell", "$fg2", 18)]},
                    {"type": "frame", "key": "primary", "name": "New customer", "layout": "horizontal", "gap": 6,
                     "align": "center", "padding": [8, 14], "radius": "$radius-control", "fill": "$brand",
                     "children": [icon("plus", "$on-brand", 14), text("New customer", 13, 600, "$on-brand")]}]}]})


def summary_card(label, value, detail):
    return {"type": "frame", "name": label, "width": "fill", "layout": "vertical", "gap": 6, "padding": [16, 18],
            "radius": "$radius-card", "fill": "$surface", "stroke": "$border", "children": [
                text(label, 12.5, 500, "$fg2"), text(value, 22, 600, letter_spacing=-0.4),
                text(detail, 12, 400, "$fg3")]}


def page():
    """The content column: page head, summary strip and the table card without rows (`@rows`)."""
    head_cells = [cell_frame(text(label, 11.5, 600, "$fg2"), width, label) for label, width in COLUMNS]
    return clear({"type": "frame", "key": "content", "name": "Content", "width": "fill", "height": "fill",
            "layout": "vertical", "gap": "$gap-page", "padding": "$pad-page", "children": [
                {"type": "frame", "name": "Page head", "layout": "vertical", "gap": 4, "width": "fill", "children": [
                    text("Customers", 24, 600, letter_spacing=-0.5),
                    text("Everyone who bought from the store, newest first.", 13.5, 400, "$fg2")]},
                {"type": "frame", "name": "Summary", "layout": "horizontal", "gap": 16, "width": "fill",
                 "children": [summary_card(*cell) for cell in SUMMARY]},
                {"type": "frame", "key": "table", "name": "Customers table", "layout": "vertical", "width": "fill",
                 "radius": "$radius-card", "fill": "$surface", "stroke": "$border", "children": [
                    {"type": "frame", "name": "Head", "layout": "horizontal", "align": "center",
                     "justify": "space_between", "width": "fill", "padding": [16, 18], "children": [
                        text("All customers", 14, 600), text("Export", 13, 600, "$fg2")]},
                    {"type": "frame", "name": "Columns", "layout": "horizontal", "gap": 16, "align": "center",
                     "width": "fill", "padding": [8, 18], "fill": "$muted", "children": head_cells},
                    {"type": "frame", "key": "rows", "name": "Rows", "layout": "vertical", "width": "fill"},
                    {"type": "frame", "name": "Foot", "layout": "horizontal", "align": "center",
                     "justify": "space_between", "width": "fill", "padding": [12, 18], "stroke": "$border",
                     "children": [text("Showing 9 of 2,384", 12.5, 400, "$fg3"),
                                  text("View all customers", 13, 600)]}]}]})


def cell_frame(child, width, name):
    is_number = name in ("Orders", "Spent")
    return clear({"type": "frame", "name": name, "layout": "horizontal", "width": width, "align": "center",
                  "justify": "end" if is_number else "start", "children": [child]})


def pill_component():
    return {"type": "component", "key": "pill", "name": "Pill", "layout": "horizontal", "gap": 6, "align": "center",
            "padding": [3, 9], "radius": 99, "fill": "$accent-soft", "children": [
                {"type": "ellipse", "key": "dot", "width": 6, "height": 6, "fill": "$accent"},
                text("Active", 12, 500, key="label")]}


def row_component():
    """One table row: a hairline above, then the cells. Each cell's node has a key the instances override."""
    cells = [
        cell_frame({"type": "frame", "fill": "none", "layout": "horizontal", "gap": 10, "align": "center", "children": [
            {"type": "frame", "name": "Avatar", "width": 28, "height": 28, "radius": 14, "fill": "$muted",
             "layout": "horizontal", "align": "center", "justify": "center",
             "children": [text("AB", 11, 600, "$fg2", key="initials")]},
            text("Customer name", 13.5, 500, key="name")]}, 240, "Customer"),
        cell_frame(text("email@example.com", 13, 400, "$fg2", key="email", width="fill"), "fill", "Email"),
        cell_frame(text("City, Country", 13, 400, "$fg2", key="location"), 170, "Location"),
        cell_frame(text("0", 13, 400, key="orders"), 80, "Orders"),
        cell_frame(text("$0.00", 13, 500, key="spent"), 100, "Spent"),
        cell_frame({"type": "instance", "key": "status", "component": "@pill"}, 110, "Status"),
    ]
    return {"type": "component", "key": "row", "name": "Customer row", "layout": "vertical", "width": 1136,
            "fill": "$surface", "children": [
                {"type": "rect", "key": "rule", "name": "Rule", "width": "fill", "height": 1, "fill": "$border"},
                {"type": "frame", "key": "cells", "name": "Cells", "fill": "none", "layout": "horizontal", "gap": 16,
                 "align": "center", "width": "fill", "padding": [11, 18], "children": cells}]}


def row_overrides(customer):
    name, email, location, orders, spent, status = customer
    tone, soft = STATUS_TONES[status]
    initials = "".join(part[0] for part in name.split()[:2])
    return {"initials": {"text": initials}, "name": {"text": name}, "email": {"text": email},
            "location": {"text": location}, "orders": {"text": orders}, "spent": {"text": spent},
            "status": {"fill": soft}, "status/dot": {"fill": tone}, "status/label": {"text": status}}


def row_subtree(customer):
    """DA1's way: the row as a plain subtree, the same nodes as the component's."""
    row = row_component()
    row = {**row, "type": "frame", "key": None, "width": "fill"}
    overrides = row_overrides(customer)

    def fill_in(node):
        node = dict(node)
        key = node.pop("key", None)
        if key in overrides and "text" in overrides[key]:
            node["text"] = overrides[key]["text"]
        if node.get("type") == "instance":
            tone, soft = STATUS_TONES[customer[5]]
            pill = pill_component()
            pill = {**pill, "type": "frame", "fill": soft}
            pill["children"] = [{**pill["children"][0], "fill": tone}, {**pill["children"][1], "text": customer[5]}]
            pill.pop("key")
            return fill_in(pill)
        if "children" in node:
            node["children"] = [fill_in(child) for child in node["children"]]
        return node

    built = fill_in(row)
    built.pop("key", None)
    return built


def build(session, board, rows="instances", fg3=None):
    """Builds the screen on `board`; returns `{"screen", "table", "rows", "row", "pill", "instances"}` ids."""
    session.call("variables_set", {"board": board, "variables": variables(fg3)})
    shell = session.call("design_apply", {"board": board, "ops": [
        {"op": "insert", "node": {"type": "frame", "key": "screen", "name": "Customers", "width": 1440,
                                  "height": 1024, "layout": "horizontal", "fill": "$bg",
                                  "children": [sidebar(), {"type": "frame", "key": "main", "name": "Main",
                                                           "fill": "$bg", "width": "fill", "height": "fill", "layout": "vertical",
                                                           "children": [top_bar(), page()]}]}}]})
    names = dict(shell["names"])
    if rows == "instances":
        components = session.call("design_apply", {"board": board, "ops": [
            {"op": "insert", "node": pill_component()}, {"op": "insert", "node": row_component()}]})
        names.update(components["names"])
        ops = [{"op": "insert", "parent": names["rows"],
                "node": {"type": "instance", "key": f"row{index}", "component": names["row"], "width": "fill",
                         "overrides": row_overrides(customer)}}
               for index, customer in enumerate(CUSTOMERS)]
    else:
        ops = [{"op": "insert", "parent": names["rows"], "node": row_subtree(customer)} for customer in CUSTOMERS]
    table = session.call("design_apply", {"board": board, "ops": ops})
    names.update(table["names"])
    names["instances"] = [names[f"row{index}"] for index in range(len(CUSTOMERS))] if rows == "instances" else []
    return names
