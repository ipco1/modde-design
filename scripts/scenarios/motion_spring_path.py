"""MOA5 · Spring and a curved path: a ticket card bounces in along a curve. It starts 320 px left of and 220 px
below its place on a dark 800 × 500 stage, rises and swings right along an arc, overshoots its place with a spring
and settles there at 900 ms, fading in over the first 250 ms. The agent looks at twelve instants.

    nice -n 19 cargo build -p fc-mcp -j 4
    python3 scripts/scenarios/motion_spring_path.py

Targets (docs/scenarios/MOA5-spring-and-curved-path.md): ≤ 4 calls for the turn (the stage build not counted), 0
hand-computed coordinates (keys and handles are offsets from the design), frames looked at, the path is a curve
(mid-flight the card is far off the straight line), the spring overshoots, swings back and has settled on the
design at 900 ms, and `timeline_read` gives the spring and the handles back. Renders under `target/scenarios/MOA5/`.
"""

import base64
import json
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from mcp_session import REPO, Session  # noqa: E402
from motion_customers import pixels  # noqa: E402

OUT = REPO / "target" / "scenarios" / "MOA5"
PROJECT = "/tmp/fc-moa5"
MAX_CALLS = 4
SCALE = 0.5
# Dense at the start, where the bouncy spring covers most of the arc, so the trail shows the curve.
TIMES_MS = [0, 50, 100, 150, 200, 300, 400, 500, 600, 700, 900, 1200]
# Where the card starts, relative to its design (pixels), and where the path's handles point.
START = (-320, 220)
LEAVE = [0, -260]
ARRIVE = [-200, 0]

# The stage, laid out by auto layout: the ticket sits in the middle; no coordinate is computed.
STAGE = {"type": "frame", "key": "stage", "name": "Stage", "width": 800, "height": 500, "fill": "#14110F",
         "layout": "vertical", "align": "center", "justify": "center", "children": [
             {"type": "frame", "key": "ticket", "name": "Ticket", "width": 280, "height": "hug", "fill": "#F97316",
              "radius": 16, "padding": 24, "layout": "vertical", "gap": 8, "children": [
                  {"type": "text", "text": "Haunted House Tour", "font_size": 22, "font_weight": 600,
                   "fill": "#1C1917"},
                  {"type": "text", "text": "Tickets on sale Friday 31", "font_size": 14, "fill": "#1C1917"}]}]}

# The brief, as the agent writes it.
BOUNCE_IN = [
    {"op": "composition_create", "frame": "@stage", "duration_ms": 1500, "fps": 30},
    {"op": "keys_set", "nodes": ["@ticket"], "property": "x", "keys": [
        {"time_ms": 0, "value": START[0], "easing": "spring_bouncy"}, {"time_ms": 900, "value": 0}]},
    {"op": "keys_set", "nodes": ["@ticket"], "property": "y", "keys": [
        {"time_ms": 0, "value": START[1], "easing": "spring_bouncy"}, {"time_ms": 900, "value": 0}]},
    {"op": "keys_set", "nodes": ["@ticket"], "property": "opacity", "keys": [
        {"time_ms": 0, "value": 0, "easing": "ease_out"}, {"time_ms": 250, "value": 1}]},
    {"op": "motion_path_set", "nodes": ["@ticket"], "points": [
        {"time_ms": 0, "path_out": LEAVE}, {"time_ms": 900, "path_in": ARRIVE}]},
]


def card_center(png):
    """The centre of the orange card's box in a render (in design pixels), or None when it isn't there."""
    width, height, channels, data = pixels(png)
    xs = []
    ys = []
    for y in range(height):
        row = y * width * channels
        for x in range(width):
            red, green = data[row + x * channels], data[row + x * channels + 1]
            if red > 80 and red - green > 40:
                xs.append(x)
                ys.append(y)
    if not xs:
        return None
    return ((min(xs) + max(xs)) / 2 / SCALE, (min(ys) + max(ys)) / 2 / SCALE)


def distance_to_line(point, start, end):
    """How far `point` is from the straight line through `start` and `end`."""
    (px, py), (ax, ay), (bx, by) = point, start, end
    length = ((bx - ax) ** 2 + (by - ay) ** 2) ** 0.5
    return abs((bx - ax) * (ay - py) - (ax - px) * (by - ay)) / length


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    with Session(PROJECT, fresh=True) as session:
        # Setup, not counted: the stage with its card.
        project = session.call("project_create", {"name": "Haunt"})["boards"][0]
        board = session.call("board_create", {"parent": project, "name": "Promo", "kind": "Design"})["boards"][0]
        names = session.call("design_apply", {"board": board, "ops": [{"op": "insert", "node": STAGE}]})["names"]
        session.call("history_checkpoint", {})
        setup_calls = len(session.calls)
        arguments_before = len(session.arguments)

        # The agent's turn.
        session.call("motion_apply", {"board": board, "ops": BOUNCE_IN})
        looked = session.call("composition_frame_render", {
            "board": board, "time_ms": TIMES_MS, "scale": SCALE, "save_to": str(OUT / "ticket.png")})
        session.call("history_checkpoint", {})
        turn_calls = len(session.calls) - setup_calls
        turn_arguments = session.arguments[arguments_before:]

        # Checks (not part of the turn).
        timeline = session.call("timeline_read", {"board": board, "nodes": ["@ticket"]})
        session.call("design_render", {"board": board, "items": [names["stage"]], "scale": SCALE})
        images = [base64.b64decode(data) for tool, data, _ in session.images if tool == "composition_frame_render"]
        design_png = next(base64.b64decode(data) for tool, data, _ in session.images if tool == "design_render")
        centers = {time: card_center(png) for time, png in zip(TIMES_MS, images)}
        design_center = card_center(design_png)
        start = (design_center[0] + START[0], design_center[1] + START[1])
        off_line = {time: round(distance_to_line(point, start, design_center), 1)
                    for time, point in centers.items() if point is not None}
        flight = [time for time in TIMES_MS if 0 < time < 900 and centers[time] is not None]
        past = [time for time in flight if centers[time][0] > design_center[0] + 5]
        peak = max(past, key=lambda time: centers[time][0]) if past else None
        swings_back = peak is not None and any(centers[time][0] < centers[peak][0] - 3 for time in flight
                                               if time > peak)
        tracks = {track["property"]: track["keys"] for track in timeline["compositions"][0]["layers"][0]["tracks"]}

        def walk(value):
            if isinstance(value, dict):
                return any(key in ("x", "y") or walk(inner) for key, inner in value.items())
            if isinstance(value, list):
                return any(walk(inner) for inner in value)
            return False

        result = {
            "setup_calls": setup_calls,
            "turn_calls": turn_calls,
            "turn": session.calls[setup_calls:setup_calls + turn_calls],
            "design_center": design_center,
            "centers": centers,
            "off_straight_line_px": off_line,
            "past_the_design_at_ms": past,
            "static_frames": [frame["time_ms"] for frame in looked["frames"] if frame["is_static_design"]],
            "x_keys": tracks.get("x"),
            "y_keys": tracks.get("y"),
            "renders": [frame["saved_to"] for frame in looked["frames"]],
            "server": session.version,
        }
        if shutil.which("magick"):
            trail = OUT / "ticket-trail.png"
            in_flight = [path for time, path in zip(TIMES_MS, result["renders"]) if 0 < time < 900]
            subprocess.run(["magick", *in_flight, "-evaluate-sequence", "max", str(trail)], check=False)
            result["trail"] = str(trail)
        (OUT / "result.json").write_text(json.dumps(result, indent=2))
        print(json.dumps(result, indent=2))
        print(session.report())
        checks = {
            f"turn ≤ {MAX_CALLS} calls (stage build not counted)": turn_calls <= MAX_CALLS,
            "0 hand-computed coordinates (no x/y field in the turn)": not any(walk(args) for args in turn_arguments),
            f"{len(TIMES_MS)} frames looked at": len(images) == len(TIMES_MS),
            "the path is a curve: mid-flight the card is ≥ 40 px off the straight line":
                max(off_line.get(time, 0) for time in (200, 300, 400)) >= 40,
            "the spring carries the card past its place": bool(past),
            "and it swings back before the key": swings_back,
            "settled on the design at 900 and 1200 ms": {900.0, 1200.0} <= set(result["static_frames"])
            and centers[900] == design_center,
            "timeline_read gives the spring and the handles back": tracks["x"][0].get("easing") == "spring_bouncy"
            and tracks["y"][0].get("path_out") == LEAVE[1] and tracks["x"][1].get("path_in") == ARRIVE[0],
        }
        for name, is_met in checks.items():
            print(("PASS " if is_met else "FAIL ") + name)
        return 0 if all(checks.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
