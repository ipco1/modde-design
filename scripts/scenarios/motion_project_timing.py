"""MOA12 · Project timing: the `fast` duration variable goes from 150 to 200 ms and every animation using it follows;
the saved easing `smooth` changes curve and every key using it follows too.

    CARGO_TARGET_DIR=… nice -n 10 cargo build -p fc-mcp -j 8
    FC_MCP=/tmp/fc-mcp-<branch> python3 scripts/scenarios/motion_project_timing.py

Setup (not counted): DA8's system and top bar (`design_system.py`), a `motion` collection with the modes `standard`
and `reduced` (`fast` 150 / 75 ms, `smooth` = cubic-bezier(0.2, 0, 0, 1)), and four animations: MOA4's hover on both
Button mains (fill and scale, bound to `$fast` and `$smooth`) that the top bar's instances play, a Toast whose three
rows fade in with `$fast` / `$smooth` and a 60 ms stagger in a 1200 ms composition, the same Toast in a frame set to
the `reduced` mode, and a Badge with a 150 ms fade typed by hand (not bound: it must not move).

The turn: one `variables_set` (fast 200 in `standard`, smooth = cubic-bezier(0.4, 0, 0.6, 1)), one `timeline_read`,
one `composition_frame_render` of the Toast halfway through its first row's fade.

Targets (docs/scenarios/MOA12-project-timing.md): ≤ 3 calls for the change; every bound composition follows (the
Buttons' hovers 200 ms, the top bar's instances play 0–200, the Toast's rows 200 ms each with their stagger, the
Toast keeps its 1200 ms), the reduced Toast keeps 75 ms, the hand-typed Badge keeps 150 ms; `timeline_read` names
the variables on every bound key; the Toast's first row at 100 ms has the new curve's opacity (±2 of 255). Renders
under `target/scenarios/MOA12/`.
"""

import base64
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from design_system import bar_ops, system_ops, tokens  # noqa: E402
from mcp_session import REPO, Session  # noqa: E402
from motion_customers import pixels  # noqa: E402

OUT = REPO / "target" / "scenarios" / "MOA12"
PROJECT = "/tmp/fc-moa12"
MAX_CALLS = 3
PRIMARY = "Button/state=default, type=primary"
SECONDARY = "Button/state=default, type=secondary"
FAST_BEFORE_MS = 150
FAST_AFTER_MS = 200
FAST_REDUCED_MS = 75
STAGGER_MS = 60
TOAST_MS = 1200
SMOOTH_BEFORE = (0.2, 0.0, 0.0, 1.0)
SMOOTH_AFTER = (0.4, 0.0, 0.6, 1.0)
# ponytail: the timing values, the Toast and the Badge are the scenario's own (Material's 150/200 ms and its
# standard curve, changed to a symmetric in-out so the halfway opacity moves from 0.88 to 0.5).
TIMING = {
    "collections": [{"name": "motion", "modes": ["standard", "reduced"]}],
    "variables": [
        {"name": "fast", "kind": "duration", "collection": "motion",
         "values": {"standard": FAST_BEFORE_MS, "reduced": FAST_REDUCED_MS}},
        {"name": "smooth", "kind": "easing", "collection": "motion",
         "value": "cubic-bezier({}, {}, {}, {})".format(*SMOOTH_BEFORE)},
    ],
}
TURN_VARIABLES = {"variables": [
    {"name": "fast", "values": {"standard": FAST_AFTER_MS}},
    {"name": "smooth", "value": "cubic-bezier({}, {}, {}, {})".format(*SMOOTH_AFTER)},
]}
ROW = {"x": 20, "width": 280, "height": 24, "fill": "#000000"}
ROW_TOPS = (20, 48, 76)


def toast(key, name, y):
    """A white card with three black rows (absolute positions, so a row's pixels are its opacity over white)."""
    rows = [{"type": "frame", "key": f"{key}-row-{index + 1}", "name": f"Row {index + 1}", "y": top, **ROW}
            for index, top in enumerate(ROW_TOPS)]
    return {"op": "insert", "node": {"type": "frame", "key": key, "name": name, "x": 1400, "y": y, "width": 320,
                                     "height": 120, "fill": "#FFFFFF", "children": rows}}


def badge():
    return {"op": "insert", "node": {"type": "frame", "key": "badge", "name": "Badge", "x": 1800, "width": 80,
                                     "height": 24, "fill": "#FFFFFF", "children": [
                                         {"type": "frame", "key": "dot", "name": "Dot", "x": 8, "y": 8, "width": 8,
                                          "height": 8, "fill": "#000000"}]}}


def bound_hover(main, rest, hovered):
    """MOA4's hover, its length and curve bound to the project's `fast` and `smooth`."""
    first = {"time_ms": 0, "easing": "$smooth", "length_ms": "$fast"}
    return [
        {"op": "composition_create", "frame": main, "name": "Hover", "duration_ms": FAST_BEFORE_MS},
        {"op": "keys_set", "nodes": [main], "property": "fill", "keys": [
            {**first, "value": rest}, {"time_ms": FAST_BEFORE_MS, "value": hovered}]},
        {"op": "keys_set", "nodes": [main], "property": "scale", "keys": [
            {**first, "value": 1}, {"time_ms": FAST_BEFORE_MS, "value": 1.03}]},
    ]


def toast_animation(frame):
    return [
        {"op": "composition_create", "frame": frame, "duration_ms": TOAST_MS},
        {"op": "animate", "nodes": [f"{frame}/*"], "style": "fade_in", "duration_ms": "$fast", "easing": "$smooth",
         "stagger_ms": STAGGER_MS},
    ]


def setup_animations():
    return bound_hover(PRIMARY, "$ink", "$ink-hover") + bound_hover(SECONDARY, "$surface", "$muted") + [
        {"op": "composition_create", "frame": "Top bar", "duration_ms": 600},
    ] + toast_animation("Toast") + toast_animation("Toast reduced") + [
        {"op": "composition_create", "frame": "Badge", "duration_ms": 600},
        {"op": "animate", "nodes": ["Badge/*"], "style": "fade_in", "duration_ms": FAST_BEFORE_MS,
         "easing": "ease_out"},
    ]


def setup(session):
    """DA8's system and bar, the timing variables, the Toasts and the Badge; returns the board and the names."""
    project = session.call("project_create", {"name": "Northwind"})["boards"][0]
    board = session.call("board_create", {"parent": project, "name": "System", "kind": "Design"})["boards"][0]
    system_tokens = tokens()
    system_tokens.setdefault("collections", []).extend(TIMING["collections"])
    system_tokens["variables"].extend(TIMING["variables"])
    session.call("variables_set", {"board": board, **system_tokens})
    names = session.call("design_apply", {"board": board, "ops": system_ops()})["names"]
    names.update(session.call("design_apply", {"board": board, "ops": bar_ops(names)})["names"])
    extra = [toast("toast", "Toast", 0), toast("toast-reduced", "Toast reduced", 200), badge()]
    names.update(session.call("design_apply", {"board": board, "ops": extra})["names"])
    session.call("variables_mode_set", {"board": board, "item": names["toast-reduced"], "mode": "reduced"})
    return board, names


def bezier(curve, progress):
    """A CSS cubic-bezier's output at time `progress` (0..1), solved by bisection on x."""
    x1, y1, x2, y2 = curve

    def at(t, a, b):
        return 3 * (1 - t) ** 2 * t * a + 3 * (1 - t) * t ** 2 * b + t ** 3

    low, high = 0.0, 1.0
    for _ in range(60):
        middle = (low + high) / 2
        if at(middle, x1, x2) < progress:
            low = middle
        else:
            high = middle
    return at((low + high) / 2, y1, y2)


def row_value(png, top):
    """The grey of a row's middle pixel (0 black .. 255 white) in a scale-1 render of a Toast."""
    width, _, channels, data = pixels(png)
    x = ROW["x"] + ROW["width"] // 2
    y = top + ROW["height"] // 2
    return data[(y * width + x) * channels]


def compositions_by_name(timeline):
    return {composition["name"]: composition for composition in timeline["compositions"]}


def spans(composition):
    return [(layer["start_ms"], layer["end_ms"]) for layer in composition.get("layers", [])]


def bound_keys(composition):
    """(easing, length_ms) of every key that starts a segment."""
    keys = [key for layer in composition.get("layers", []) for track in layer["tracks"] for key in track["keys"]]
    return [(key.get("easing"), key.get("length_ms")) for key in keys if "easing" in key]


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    with Session(PROJECT, fresh=True) as session:
        board, names = setup(session)
        session.call("motion_apply", {"board": board, "ops": setup_animations()})
        before_timeline = session.call("timeline_read", {"board": board})
        before = compositions_by_name(before_timeline)
        before_hovers = [composition for composition in before_timeline["compositions"]
                         if composition["name"] == "Hover"]
        setup_calls = len(session.calls)

        # The agent's turn.
        session.call("variables_set", {"board": board, **TURN_VARIABLES})
        timeline = session.call("timeline_read", {"board": board})
        start = len(session.images)
        half_ms = FAST_AFTER_MS / 2
        session.call("composition_frame_render", {"board": board, "composition": "Toast",
                                                  "time_ms": [0, half_ms, FAST_AFTER_MS + 2 * STAGGER_MS],
                                                  "scale": 1, "save_to": str(OUT / "toast.png")})
        turn_calls = len(session.calls) - setup_calls
        toast_images = [base64.b64decode(data) for _, data, _ in session.images[start:]]

        # Checks, not part of the turn: the Buttons at the end of the new length, the reduced Toast.
        session.call("composition_frame_render", {"board": board, "composition": PRIMARY,
                                                  "time_ms": [0, FAST_AFTER_MS], "scale": 2,
                                                  "save_to": str(OUT / "primary.png")})
        session.call("composition_frame_render", {"board": board, "composition": "Toast reduced",
                                                  "time_ms": [FAST_REDUCED_MS / 2], "scale": 1,
                                                  "save_to": str(OUT / "toast-reduced.png")})

        after = compositions_by_name(timeline)
        hovers = [composition for composition in timeline["compositions"] if composition["name"] == "Hover"]
        bar = after["Top bar"]
        plays = [(play["name"], play["start_ms"], play["end_ms"]) for play in bar.get("instances", [])]
        expected_rows = [(index * STAGGER_MS, index * STAGGER_MS + FAST_AFTER_MS) for index in range(3)]
        reduced_rows = [(index * STAGGER_MS, index * STAGGER_MS + FAST_REDUCED_MS) for index in range(3)]
        bound = [key for composition in hovers + [after["Toast"], after["Toast reduced"]]
                 for key in bound_keys(composition)]
        expected_opacity = bezier(SMOOTH_AFTER, 0.5)
        old_opacity = bezier(SMOOTH_BEFORE, 0.5)
        first_row = row_value(toast_images[1], ROW_TOPS[0])
        expected_grey = round(255 * (1 - expected_opacity))
        result = {
            "setup_calls": setup_calls,
            "turn_calls": turn_calls,
            "turn": session.calls[setup_calls:setup_calls + turn_calls],
            "before": {name: (composition["duration_ms"], spans(composition)) for name, composition in before.items()},
            "after": {name: (composition["duration_ms"], spans(composition)) for name, composition in after.items()},
            "hovers": [(composition["duration_ms"], spans(composition)) for composition in hovers],
            "top_bar_plays": plays,
            "bound_keys": bound,
            "toast_row_1_at_100ms": {"grey": first_row, "expected": expected_grey,
                                     "old_curve_would_be": round(255 * (1 - old_opacity))},
            "server": session.version,
        }
        (OUT / "result.json").write_text(json.dumps(result, indent=2, ensure_ascii=False))
        print(json.dumps(result, indent=2, ensure_ascii=False))
        print(session.report())
        checks = {
            f"the change ≤ {MAX_CALLS} calls (setup not counted)": turn_calls <= MAX_CALLS,
            "both Button hovers follow: 200 ms long, keys 0–200": len(hovers) == 2 and all(
                composition["duration_ms"] == FAST_AFTER_MS and spans(composition) == [(0, FAST_AFTER_MS)]
                for composition in hovers),
            "the top bar's instances play 0–200": len(plays) == 2 and all(
                (start_ms, end_ms) == (0, FAST_AFTER_MS) for _, start_ms, end_ms in plays),
            "the Toast's rows last 200 ms with their stagger": spans(after["Toast"]) == expected_rows,
            "the Toast keeps its 1200 ms": after["Toast"]["duration_ms"] == TOAST_MS,
            "the reduced Toast keeps 75 ms": spans(after["Toast reduced"]) == reduced_rows,
            "the hand-typed Badge keeps 150 ms": spans(after["Badge"]) == [(0, FAST_BEFORE_MS)],
            "timeline_read names $smooth and $fast on every bound key": len(bound) == 2 * 2 + 3 * 2 and all(
                key == ("$smooth", "$fast") for key in bound),
            f"the Toast's first row at 100 ms has the new curve (grey {expected_grey} ± 2, got {first_row})":
                abs(first_row - expected_grey) <= 2,
            "the old curve would show another grey (the check can fail)":
                abs(result["toast_row_1_at_100ms"]["old_curve_would_be"] - expected_grey) > 10,
            "before the change the hovers were 150 ms": [spans(composition) for composition in
                                                          before_hovers] == [[(0, FAST_BEFORE_MS)]] * 2,
        }
        for name, is_met in checks.items():
            print(("PASS " if is_met else "FAIL ") + name)
        return 0 if all(checks.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
