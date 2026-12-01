"""MOA4 · Animated component: DA8's Button gets an animated hover (fill to its hover token, scale 1 → 1.03,
150 ms, ease out) that every instance plays, with no key copied onto an instance; then the main's timing goes from
150 to 250 ms and every instance follows.

    nice -n 19 cargo build -p fc-mcp -j 2
    python3 scripts/scenarios/motion_component.py

Targets (docs/scenarios/MOA4-animated-component.md): ≤ 4 calls for the turn (DA8's build not counted), 0 keys in
the top bar's composition, both Button instances listed as playing *Hover*, the colours and sizes the brief asks
for at 150 and 450 ms, and after the change at 150, 250 and 550 ms. Renders under `target/scenarios/MOA4/`.
"""

import base64
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from design_system import bar_ops, system_ops, tokens  # noqa: E402
from mcp_session import REPO, Session  # noqa: E402
from motion_customers import pixels  # noqa: E402

OUT = REPO / "target" / "scenarios" / "MOA4"
PROJECT = "/tmp/fc-moa4"
MAX_CALLS = 4
SCALE = 2
PRIMARY = "Button/state=default, type=primary"
SECONDARY = "Button/state=default, type=secondary"
# DA8's tokens, light mode: the colours the renders must show.
INK = (0x0C, 0x0A, 0x09)
INK_HOVER = (0x3F, 0x3B, 0x37)
SURFACE = (0xFF, 0xFF, 0xFF)
MUTED = (0xF4, 0xF4, 0xF2)
FIRST_TIMES = [0, 75, 150, 450]
SECOND_TIMES = [150, 250, 450, 550]


def hover(main, rest, hovered):
    """The hover as the agent writes it on one variant's main: its fill token, then a 3 % grow."""
    return [
        {"op": "composition_create", "frame": main, "name": "Hover", "duration_ms": 150},
        {"op": "keys_set", "nodes": [main], "property": "fill", "keys": [
            {"time_ms": 0, "value": rest, "easing": "ease_out"}, {"time_ms": 150, "value": hovered}]},
        {"op": "keys_set", "nodes": [main], "property": "scale", "keys": [
            {"time_ms": 0, "value": 1, "easing": "ease_out"}, {"time_ms": 150, "value": 1.03}]},
    ]


ANIMATE = hover(PRIMARY, "$ink", "$ink-hover") + hover(SECONDARY, "$surface", "$muted") + [
    {"op": "composition_create", "frame": "Top bar", "duration_ms": 600},
    {"op": "layer_timing_update", "nodes": ["@ask"], "shift_ms": 300},
]
LONGER = [op for main in (PRIMARY, SECONDARY) for op in (
    {"op": "keys_scale", "composition": main, "nodes": [main], "duration_ms": 250},
    {"op": "composition_update", "duration_ms": 250},
)]


def boxes(tree, root):
    """Each node's box in the root frame's coordinates, by id (design_read's x and y are from the parent)."""
    nodes = {node["id"]: node for node in tree["nodes"]}
    found = {}
    stack = [(root, 0.0, 0.0)]
    while stack:
        node_id, left, top = stack.pop()
        node = nodes.get(node_id)
        if node is None:
            continue
        x = left + (node.get("x", 0.0) if node_id != root else 0.0)
        y = top + (node.get("y", 0.0) if node_id != root else 0.0)
        found[node_id] = (x, y, node.get("width", 0.0), node.get("height", 0.0))
        stack.extend((child, x, y) for child in node.get("children", []))
    return found


def colour_at(png, point):
    width, _, channels, data = pixels(png)
    x, y = (round(value * SCALE) for value in point)
    start = (y * width + x) * channels
    return tuple(data[start:start + 3])


def is_between(colour, first, second):
    return colour not in (first, second) and all(min(a, b) <= c <= max(a, b) for c, a, b in zip(colour, first, second))


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    with Session(PROJECT, fresh=True) as session:
        # Setup, not counted: DA8's system and the top bar from its instances.
        project = session.call("project_create", {"name": "Northwind"})["boards"][0]
        board = session.call("board_create", {"parent": project, "name": "System", "kind": "Design"})["boards"][0]
        session.call("variables_set", {"board": board, **tokens()})
        names = session.call("design_apply", {"board": board, "ops": system_ops()})["names"]
        bar_names = session.call("design_apply", {"board": board, "ops": bar_ops(names)})["names"]
        setup_calls = len(session.calls)

        # The agent's turn.
        animated = session.call("motion_apply", {"board": board, "ops": ANIMATE})
        first = session.call("composition_frame_render", {
            "board": board, "composition": "Top bar", "time_ms": FIRST_TIMES, "scale": SCALE,
            "save_to": str(OUT / "bar-150ms-main.png")})
        longer = session.call("motion_apply", {"board": board, "ops": LONGER})
        second = session.call("composition_frame_render", {
            "board": board, "composition": "Top bar", "time_ms": SECOND_TIMES, "scale": SCALE,
            "save_to": str(OUT / "bar-250ms-main.png")})
        turn_calls = len(session.calls) - setup_calls

        # Checks (not part of the turn).
        tree = session.call("design_read", {"board": board, "ids": [bar_names["bar"]], "depth": 3})
        box = boxes(tree, bar_names["bar"])
        images = [base64.b64decode(data) for tool, data, _ in session.images if tool == "composition_frame_render"]
        shots = dict(zip([f"first {time}" for time in FIRST_TIMES] + [f"second {time}" for time in SECOND_TIMES],
                         images))

        def inside(key):
            x, y, _, height = box[bar_names[key]]
            return (x + 4, y + height / 2)

        def just_outside(key):
            x, y, _, height = box[bar_names[key]]
            return (x - 1, y + height / 2)

        seen = {name: {"new": colour_at(png, inside("new")), "ask": colour_at(png, inside("ask")),
                       "left of new": colour_at(png, just_outside("new"))} for name, png in shots.items()}
        bar = next(composition for composition in animated["compositions"] if composition["name"] == "Top bar")
        bar_after = next(composition for composition in longer["compositions"] if composition["name"] == "Top bar")
        mains = [composition for composition in longer["compositions"] if composition["name"] == "Hover"]
        result = {
            "setup_calls": setup_calls,
            "turn_calls": turn_calls,
            "turn": session.calls[setup_calls:setup_calls + turn_calls],
            "bar_key_count": bar["key_count"],
            "bar_layers": [(layer["name"], layer.get("offset_ms", 0), layer.get("properties", []))
                           for layer in bar.get("layers", [])],
            "instances_first": [(play["name"], play["animation"], play["start_ms"], play["end_ms"])
                                for play in bar["instances"]],
            "instances_after": [(play["name"], play["start_ms"], play["end_ms"]) for play in bar_after["instances"]],
            "mains_after": [(composition["frame"], composition["duration_ms"], composition["instance_count"])
                            for composition in mains],
            "colours": {name: {key: "#%02X%02X%02X" % colour for key, colour in values.items()}
                        for name, values in seen.items()},
            "renders": [frame["saved_to"] for frame in first["frames"] + second["frames"]],
            "server": session.version,
        }
        (OUT / "result.json").write_text(json.dumps(result, indent=2))
        print(json.dumps(result, indent=2))
        print(session.report())
        checks = {
            f"turn ≤ {MAX_CALLS} calls (DA8 build not counted)": turn_calls <= MAX_CALLS,
            "0 copied keys: the top bar holds none": bar["key_count"] == 0 and bar_after["key_count"] == 0,
            "both Button instances play Hover": sorted(play[1] for play in result["instances_first"]) == ["Hover"] * 2,
            "at 0 ms both at rest": seen["first 0"]["new"] == INK and seen["first 0"]["ask"] == SURFACE
            and seen["first 0"]["left of new"] == SURFACE,
            "at 150 ms New customer is $ink-hover and ~3 % bigger": seen["first 150"]["new"] == INK_HOVER
            and seen["first 150"]["left of new"] == INK_HOVER,
            "at 150 ms Ask (offset 300 ms) is still at rest": seen["first 150"]["ask"] == SURFACE,
            "at 450 ms Ask is $muted": seen["first 450"]["ask"] == MUTED,
            "after 150 → 250 ms, New customer is halfway at 150 ms": is_between(seen["second 150"]["new"], INK,
                                                                               INK_HOVER),
            "and $ink-hover at 250 ms": seen["second 250"]["new"] == INK_HOVER,
            "Ask follows too: halfway at 450, $muted at 550": is_between(seen["second 450"]["ask"], SURFACE, MUTED)
            and seen["second 550"]["ask"] == MUTED,
            "every instance follows the main's 250 ms": sorted(play[2] - play[1] for play in result["instances_after"])
            == [250.0, 250.0],
        }
        for name, is_met in checks.items():
            print(("PASS " if is_met else "FAIL ") + name)
        return 0 if all(checks.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
