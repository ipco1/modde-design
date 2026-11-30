"""DA8 · A small design system, then DA1's top bar built from it.

    cargo build -p fc-mcp && python3 scripts/scenarios/design_system.py

The system: colour and number tokens in two collections (`primitives` with one mode, `semantic` with light and
dark, aliasing the primitives), a text style scale, icon components, a `Button` set (type primary/secondary ×
state default/hover/disabled) with properties (label text, icon on/off, icon swap) and an `Input` set (state
default/focus) with properties (placeholder text, icon on/off). Then the Customers top bar: crumbs in the text
styles, a search Input and two Buttons, all instances.

Targets (docs/scenarios/DA8-design-system.md): ≤ 8 calls for the system, ≤ 3 for the bar, instances only (no
detached copies), `design_check` 0, renders saved under target/scenarios/DA8/ and looked at.
"""

import shutil
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from mcp_session import REPO, Session  # noqa: E402

PROJECT = Path("/tmp/fc-da8")
OUT = REPO / "target" / "scenarios" / "DA8"

PRIMITIVES = {
    "stone/0": "#FFFFFF", "stone/50": "#FAFAF9", "stone/100": "#F4F4F2", "stone/200": "#E7E5E4",
    "stone/500": "#736D68", "stone/600": "#57534E", "stone/400": "#A8A29E", "stone/450": "#8A847E",
    "stone/800": "#262626", "stone/850": "#1C1C1C", "stone/900": "#141414", "stone/950": "#0C0A09",
    "stone/990": "#0A0A0A", "stone/700": "#3F3B37",
    "green/600": "#16A34A", "green/500": "#22C55E",
}
SEMANTIC = {
    "bg": ("stone/50", "stone/990"), "surface": ("stone/0", "stone/900"), "muted": ("stone/100", "stone/850"),
    "border": ("stone/200", "stone/800"), "fg": ("stone/950", "stone/50"), "fg2": ("stone/600", "stone/400"),
    "fg3": ("stone/500", "stone/450"), "ink": ("stone/950", "stone/50"), "on-ink": ("stone/50", "stone/950"),
    "ink-hover": ("stone/700", "stone/200"), "accent": ("green/600", "green/500"),
}
NUMBERS = {"size/8": 8, "size/12": 12, "size/16": 16, "size/24": 24}
SPACING = {"radius-control": "size/8", "radius-card": "size/12", "pad-control": "size/12", "gap-bar": "size/16"}
TEXT_STYLES = [
    {"name": "display", "font_size": 24, "font_weight": 600, "letter_spacing": -0.5},
    {"name": "title", "font_size": 14, "font_weight": 600},
    {"name": "body", "font_size": 13, "font_weight": 400},
    {"name": "label", "font_size": 13, "font_weight": 600},
    {"name": "caption", "font_size": 12, "font_weight": 400},
]
ICONS = ["plus", "magnifying-glass", "sparkle", "bell"]

# Button looks per type and state: fill, text and icon colour, stroke.
BUTTON_LOOKS = {
    ("primary", "default"): ("$ink", "$on-ink", None),
    ("primary", "hover"): ("$ink-hover", "$on-ink", None),
    ("primary", "disabled"): ("$muted", "$fg3", None),
    ("secondary", "default"): ("$surface", "$fg", "$border"),
    ("secondary", "hover"): ("$muted", "$fg", "$border"),
    ("secondary", "disabled"): ("$muted", "$fg3", "$border"),
}


def tokens():
    variables = [{"name": name, "collection": "primitives", "value": value} for name, value in PRIMITIVES.items()]
    variables += [{"name": name, "collection": "primitives", "value": value} for name, value in NUMBERS.items()]
    variables += [{"name": name, "collection": "semantic", "values": {"light": f"${light}", "dark": f"${dark}"}}
                  for name, (light, dark) in SEMANTIC.items()]
    variables += [{"name": name, "collection": "semantic", "value": f"${target}"} for name, target in SPACING.items()]
    return {"collections": [{"name": "primitives", "modes": ["value"]},
                            {"name": "semantic", "modes": ["light", "dark"]}],
            "variables": variables, "text_styles": TEXT_STYLES}


def icon_component(name):
    return {"type": "component", "key": f"icon-{name}", "name": f"icon/{name}", "width": 16, "height": 16,
            "fill": "none", "children": [{"type": "icon", "key": "glyph", "icon": name, "width": 16, "height": 16,
                                          "color": "$fg"}]}


def button(kind, state):
    fill, ink, stroke = BUTTON_LOOKS[(kind, state)]
    node = {"type": "component", "variant": {"type": kind, "state": state}, "layout": "horizontal", "gap": 6,
            "align": "center", "padding": [8, 12], "radius": "$radius-control",
            "fill": fill, "children": [
                {"type": "instance", "key": "icon", "component": "@icon-plus",
                 "overrides": {"glyph": {"color": ink}}},
                {"type": "text", "key": "label", "text": "Button", "text_style": "label", "color": ink}]}
    if stroke:
        node["stroke"] = stroke
    return node


BUTTON_PROPERTIES = [
    {"name": "label", "kind": "text", "target": "label", "default": "Button"},
    {"name": "has_icon", "kind": "boolean", "target": "icon", "default": True},
    {"name": "icon", "kind": "instance_swap", "target": "icon", "default": "@icon-plus"},
]


def input_field(state):
    stroke = "$fg2" if state == "focus" else "$border"
    return {"type": "component", "variant": {"state": state}, "layout": "horizontal", "gap": 8, "align": "center",
            "width": 240, "padding": [7, 10], "radius": "$radius-control", "fill": "$surface", "stroke": stroke,
            "children": [
                {"type": "instance", "key": "icon", "component": "@icon-magnifying-glass",
                 "overrides": {"glyph": {"color": "$fg3"}}},
                {"type": "text", "key": "placeholder", "text": "Search", "text_style": "body", "color": "$fg3",
                 "width": "fill"}]}


INPUT_PROPERTIES = [
    {"name": "placeholder", "kind": "text", "target": "placeholder", "default": "Search"},
    {"name": "has_icon", "kind": "boolean", "target": "icon", "default": True},
]


def system_ops():
    """One page frame holds the system: the icons, then the Button and Input sets, laid out top to bottom."""
    sets = [
        {"type": "frame", "key": "icons", "name": "Icons", "fill": "none", "layout": "horizontal", "gap": 16,
         "children": [icon_component(name) for name in ICONS]},
        {"type": "component_set", "key": "button", "name": "Button", "property_definitions": BUTTON_PROPERTIES,
         "children": [button(kind, state) for kind in ("primary", "secondary")
                      for state in ("default", "hover", "disabled")]},
        {"type": "component_set", "key": "input", "name": "Input", "property_definitions": INPUT_PROPERTIES,
         "children": [input_field(state) for state in ("default", "focus")]},
    ]
    return [{"op": "insert", "node": {"type": "frame", "key": "system", "name": "Design system", "fill": "$bg",
                                      "layout": "vertical", "gap": 32, "padding": 40, "children": sets}}]


def bar_ops(variant_ids):
    """The Customers top bar from the system: text styles for the crumbs, instances for the controls."""
    return [{"op": "insert", "node": {
        "type": "frame", "key": "bar", "name": "Top bar", "width": 1200, "height": 56, "layout": "horizontal",
        "align": "center", "justify": "space_between", "padding": [0, 24], "fill": "$surface", "stroke": "$border",
        "children": [
            {"type": "frame", "name": "Crumbs", "fill": "none", "layout": "horizontal", "gap": 8, "align": "center",
             "children": [
                 {"type": "text", "text": "Store", "text_style": "body", "color": "$fg2"},
                 {"type": "text", "text": "/", "text_style": "body", "color": "$fg3"},
                 {"type": "text", "text": "Customers", "text_style": "label", "color": "$fg"}]},
            {"type": "frame", "name": "Actions", "fill": "none", "layout": "horizontal", "gap": "$gap-bar",
             "align": "center", "children": [
                 {"type": "instance", "key": "search", "component": variant_ids["input"],
                  "properties": {"placeholder": "Search customers"}},
                 {"type": "instance", "key": "ask", "component": variant_ids["button"],
                  "variant": {"type": "secondary"}, "properties": {"label": "Ask", "icon": variant_ids["icon-sparkle"]}},
                 {"type": "instance", "key": "new", "component": variant_ids["button"],
                  "properties": {"label": "New customer"}}]}]}}]


def subtree(tree, root):
    nodes = {node["id"]: node for node in tree["nodes"]}
    found, stack = [], [root]
    while stack:
        node = nodes[stack.pop()]
        found.append(node)
        if node["type"] != "instance":
            stack.extend(reversed(node.get("children", [])))
    return found


def main():
    shutil.rmtree(PROJECT, ignore_errors=True)
    OUT.mkdir(parents=True, exist_ok=True)
    failures = []
    with Session(PROJECT) as session:
        project = session.call("project_create", {"name": "Northwind"})["boards"][0]
        board = session.call("board_create", {"parent": project, "name": "System", "kind": "Design"})["boards"][0]
        session.call("variables_set", {"board": board, **tokens()})
        system = session.call("design_apply", {"board": board, "ops": system_ops()})
        names = system["names"]
        check = session.call("design_check", {"board": board})
        session.call("design_render", {"board": board, "items": [names["system"]],
                                       "save_to": str(OUT / "1-system.png")})
        system_calls = len(session.calls)
        print(f"system: {system_calls} calls, {len(system['items'])} nodes, {check['problem_count']} problems")
        for problem in check["problems"][:10]:
            print("  ", problem)

        # An instance of a set shows its first variant; `variant` picks another.
        bar = session.call("design_apply", {"board": board, "ops": bar_ops(names)})
        bar_check = session.call("design_check", {"board": board})
        session.call("design_render", {"board": board, "items": [bar["names"]["bar"]], "save_to": str(OUT / "2-bar.png"),
                                       "scale": 2})
        bar_calls = len(session.calls) - system_calls
        print(f"bar: {bar_calls} calls, {bar_check['problem_count']} problems")
        for problem in bar_check["problems"][:10]:
            print("  ", problem)

        tree = session.call("design_read", {"board": board, "ids": [bar["names"]["bar"]], "fields": ["text"]})
        session.calls.pop()
        top = subtree(tree, bar["names"]["bar"])
        instances = [node for node in top if node["type"] == "instance"]
        controls = [node for node in top if node["name"] in ("Button", "Input") or "type=" in node["name"]]
        if len(instances) != 3:
            failures.append(f"{len(instances)} instances in the bar, expected 3")
        if any(node["type"] != "instance" for node in controls):
            failures.append("a control in the bar is not an instance")
        by_key = {node.get("key"): node for node in tree["nodes"]}
        ask = next(node for node in instances if node["id"] == bar["names"]["ask"])
        if ask["component"]["variant"].get("type") != "secondary":
            failures.append(f"Ask is {ask['component']['variant']}")
        texts = [node["text"]["text"] for node in tree["nodes"] if "text" in node]
        for expected in ("Search customers", "Ask", "New customer", "Customers"):
            if expected not in texts:
                failures.append(f"`{expected}` missing from the bar: {texts}")
        glyphs = [node for node in tree["nodes"] if node["type"] == "icon"]
        print("bar icons:", [node.get("key") for node in glyphs], "texts:", texts, "keys:", sorted(k for k in by_key if k))
        if system_calls > 8:
            failures.append(f"system took {system_calls} calls (> 8)")
        if bar_calls > 3:
            failures.append(f"bar took {bar_calls} calls (> 3)")
        if check["problem_count"] or bar_check["problem_count"]:
            failures.append(f"design_check: {check['problem_count']} system, {bar_check['problem_count']} bar")
        print(session.report())
        print("renders:", OUT / "1-system.png", OUT / "2-bar.png")
    if failures:
        print("FAILED:")
        for failure in failures:
            print("  ", failure)
        sys.exit(1)
    print("DA8 passed")


if __name__ == "__main__":
    main()
