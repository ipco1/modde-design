"""MOA9 · Variant transition: DA8's Button goes default → hover → pressed, its keys computed from the variants' own
values.

    CARGO_TARGET_DIR=… nice -n 10 cargo build -p fc-mcp -j 8
    FC_MCP=/tmp/fc-mcp-<branch> python3 scripts/scenarios/motion_variant_transition.py

Setup (not counted): DA8's system and top bar (`design_system.py`), plus a `pressed` variant for each Button type
(DA8 has none): a darker fill (`$ink-pressed`, `$border`) and its content 1 px lower (padding 9/7 instead of 8/8).

Targets (docs/scenarios/MOA9-variant-transition.md): ≤ 3 calls for the turn, 0 hand-typed values (no key value,
colour or variable in the turn's arguments), and the last frame of each step is that variant's render, 0 pixels
off: each default main at 150 and 250 ms against `design_render` of its hover and pressed variants, and the top bar
at 150 and 250 ms against the bar with both instances switched to those variants. Renders under
`target/scenarios/MOA9/`.
"""

import base64
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from design_system import bar_ops, button, system_ops, tokens  # noqa: E402
from mcp_session import REPO, Session  # noqa: E402
from motion_customers import pixels  # noqa: E402

OUT = REPO / "target" / "scenarios" / "MOA9"
PROJECT = "/tmp/fc-moa9"
MAX_CALLS = 3
SCALE = 2
HOVER_MS = 150
PRESSED_MS = 250
KINDS = ("primary", "secondary")
# ponytail: DA8 has no pressed state; these values are the scenario's own (a darker token, content 1 px lower).
PRESSED_TOKEN = {"name": "ink-pressed", "collection": "semantic", "values": {"light": "$stone/800", "dark": "$stone/400"}}
PRESSED_FILL = {"primary": "$ink-pressed", "secondary": "$border"}
PRESSED_PADDING = [9, 12, 7, 12]

TURN = [
    {"op": "variant_transition", "component": "Button", "from": {"state": "default"}, "steps": [
        {"to": {"state": "hover"}, "duration_ms": HOVER_MS, "easing": "ease_out"},
        {"to": {"state": "pressed"}, "duration_ms": PRESSED_MS - HOVER_MS, "easing": "ease_out"}]},
    {"op": "composition_create", "frame": "Top bar", "duration_ms": 400},
]


def variant_name(kind, state):
    return f"Button/state={state}, type={kind}"


def pressed_ops(names):
    """The pressed variants, inserted into DA8's Button set."""
    ops = []
    for kind in KINDS:
        node = button(kind, "default")
        node["variant"] = {"type": kind, "state": "pressed"}
        node["fill"] = PRESSED_FILL[kind]
        node["padding"] = PRESSED_PADDING
        node["children"][0]["component"] = names["icon-plus"]
        ops.append({"op": "insert", "parent": names["button"], "node": node})
    return ops


def has_hand_values(arguments):
    """Whether the turn typed a value: a key value, a colour or a variable anywhere in its arguments."""
    def walk(value):
        if isinstance(value, dict):
            return any(key in ("value", "keys", "fill") or walk(inner) for key, inner in value.items())
        if isinstance(value, list):
            return any(walk(inner) for inner in value)
        if isinstance(value, str):
            return value.startswith("#") or value.startswith("$")
        return False
    return any(walk(argument) for argument in arguments)


def pixels_off(posed, design):
    """How many pixels of `posed` (a composition frame, cut at the frame's box) differ from the same box of `design`
    (`design_render`, which also shows the outer half of a stroke around the box); -1 when the boxes can't match."""
    width, height, channels, data = pixels(posed)
    design_width, design_height, design_channels, other = pixels(design)
    margin_x, odd_x = divmod(design_width - width, 2)
    margin_y, odd_y = divmod(design_height - height, 2)
    if margin_x < 0 or margin_y < 0 or odd_x or odd_y:
        return -1
    count = 0
    for y in range(height):
        for x in range(width):
            start = (y * width + x) * channels
            other_start = ((y + margin_y) * design_width + x + margin_x) * design_channels
            if data[start:start + 4] != other[other_start:other_start + 4]:
                count += 1
    return count


def images_of(session, start):
    return [base64.b64decode(data) for _, data, _ in session.images[start:]]


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    with Session(PROJECT, fresh=True) as session:
        # Setup, not counted: DA8's system with pressed variants, and the top bar from its instances.
        project = session.call("project_create", {"name": "Northwind"})["boards"][0]
        board = session.call("board_create", {"parent": project, "name": "System", "kind": "Design"})["boards"][0]
        system_tokens = tokens()
        system_tokens["variables"].append(PRESSED_TOKEN)
        session.call("variables_set", {"board": board, **system_tokens})
        names = session.call("design_apply", {"board": board, "ops": system_ops()})["names"]
        session.call("design_apply", {"board": board, "ops": pressed_ops(names)})
        bar_names = session.call("design_apply", {"board": board, "ops": bar_ops(names)})["names"]
        setup_calls = len(session.calls)

        # The agent's turn.
        applied = session.call("motion_apply", {"board": board, "ops": TURN})
        bar_images = len(session.images)
        session.call("composition_frame_render", {
            "board": board, "composition": "Top bar", "time_ms": [0, HOVER_MS, PRESSED_MS], "scale": SCALE,
            "save_to": str(OUT / "bar.png")})
        session.call("composition_frame_render", {
            "board": board, "composition": variant_name("primary", "default"), "time_ms": [HOVER_MS, PRESSED_MS],
            "scale": SCALE, "save_to": str(OUT / "primary.png")})
        turn_calls = len(session.calls) - setup_calls
        turn_arguments = session.arguments[setup_calls:]

        # Checks (not part of the turn): each step's last frame against the variant itself.
        set_tree = session.call("design_read", {"board": board, "ids": [names["button"]], "depth": 1})
        variant_ids = {node["name"]: node["id"] for node in set_tree["nodes"]}
        offsets = {}
        framing = {}
        # The variants through the composition renderer too (an empty composition is the static design), so both
        # sides are cut at the frame's box the same way.
        targets = {(kind, state): variant_ids[variant_name(kind, state).removeprefix("Button/")]
                   for kind in KINDS for state in ("default", "hover", "pressed")}
        session.call("motion_apply", {"board": board, "ops": [
            {"op": "composition_create", "frame": targets[(kind, state)], "duration_ms": 100}
            for kind in KINDS for state in ("hover", "pressed")]})
        for kind in KINDS:
            start = len(session.images)
            session.call("composition_frame_render", {
                "board": board, "composition": targets[(kind, "default")], "time_ms": [0, HOVER_MS, PRESSED_MS],
                "scale": SCALE, "save_to": str(OUT / f"{kind}-check.png")})
            for state in ("hover", "pressed"):
                session.call("composition_frame_render", {
                    "board": board, "composition": targets[(kind, state)], "time_ms": 0, "scale": SCALE,
                    "save_to": str(OUT / f"{kind}-{state}-variant.png")})
            for state in ("default", "hover", "pressed"):
                session.call("design_render", {"board": board, "items": [targets[(kind, state)]], "scale": SCALE,
                                               "save_to": str(OUT / f"{kind}-{state}-design.png")})
            rest, at_hover, at_pressed, hover, pressed, design_rest, design_hover, design_pressed = \
                images_of(session, start)
            offsets[f"{kind} {HOVER_MS} ms = hover"] = pixels_off(at_hover, hover)
            offsets[f"{kind} {PRESSED_MS} ms = pressed"] = pixels_off(at_pressed, pressed)
            # design_render draws a stroke's outer half past the box; the cut changes the same pixels at rest.
            framing[f"{kind} default at 0 ms vs design_render"] = pixels_off(rest, design_rest)
            framing[f"{kind} {HOVER_MS} ms vs design_render of hover"] = pixels_off(at_hover, design_hover)
            framing[f"{kind} {PRESSED_MS} ms vs design_render of pressed"] = pixels_off(at_pressed, design_pressed)
        bar_posed = images_of(session, bar_images)[:3]
        timeline = session.call("timeline_read", {"board": board, "composition": "Top bar", "include_keys": False})
        for state, posed in (("hover", bar_posed[1]), ("pressed", bar_posed[2])):
            switch = [{"op": "instance_set", "node": bar_names[key], "variant": {"state": state}}
                      for key in ("ask", "new")]
            session.call("design_apply", {"board": board, "ops": switch})
            start = len(session.images)
            session.call("design_render", {"board": board, "items": [bar_names["bar"]], "scale": SCALE,
                                           "save_to": str(OUT / f"bar-{state}-design.png")})
            offsets[f"top bar at {HOVER_MS if state == 'hover' else PRESSED_MS} ms = instances on {state}"] = \
                pixels_off(posed, images_of(session, start)[0])

        compositions = {composition["name"]: composition for composition in applied["compositions"]}
        mains = [composition for composition in applied["compositions"] if composition["name"] != "Top bar"]
        plays = timeline["compositions"][0]["instances"]
        result = {
            "setup_calls": setup_calls,
            "turn_calls": turn_calls,
            "turn": session.calls[setup_calls:setup_calls + turn_calls],
            "mains": [(composition["name"], composition["duration_ms"], composition["layer_count"],
                       composition["key_count"], composition["instance_count"]) for composition in mains],
            "notes": applied.get("notes", []),
            "bar_instances": [(play["name"], play["animation"], play["start_ms"], play["end_ms"]) for play in plays],
            "pixels_off": offsets,
            "design_render_framing": framing,
            "server": session.version,
        }
        (OUT / "result.json").write_text(json.dumps(result, indent=2, ensure_ascii=False))
        print(json.dumps(result, indent=2, ensure_ascii=False))
        print(session.report())
        checks = {
            f"turn ≤ {MAX_CALLS} calls (setup not counted)": turn_calls <= MAX_CALLS,
            "0 hand-typed values in the turn": not has_hand_values(turn_arguments),
            "both default variants got the transition": len(mains) == 2 and all(
                composition["duration_ms"] == PRESSED_MS for composition in mains),
            "nothing left undone (no notes)": not result["notes"],
            "both top bar instances play it": len(plays) == 2 and "Top bar" in compositions,
        }
        for name, count in offsets.items():
            checks[f"{name}: 0 px off (got {count})"] = count == 0
        for kind in KINDS:
            at_rest = framing[f"{kind} default at 0 ms vs design_render"]
            for state, time_ms in (("hover", HOVER_MS), ("pressed", PRESSED_MS)):
                against = framing[f"{kind} {time_ms} ms vs design_render of {state}"]
                checks[f"{kind} {state} vs design_render: only the cut's {at_rest} px, as at rest (got {against})"] = \
                    against == at_rest
        for name, is_met in checks.items():
            print(("PASS " if is_met else "FAIL ") + name)
        return 0 if all(checks.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
