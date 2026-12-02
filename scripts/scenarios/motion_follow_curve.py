"""MOA10 · A paper plane follows a curve facing where it goes, at an even speed. On a 960 × 540 night sky the plane
(a `paper-plane-right` icon, drawn pointing right, centred by auto layout) flies an S from 360 px left of and 160
px below its place to 360 px right of and 160 px above it in 2 s, nose first, linear, then holds. The agent looks
at twelve instants.

    CARGO_TARGET_DIR=/home/longrun/.t3/projects/kiroween1/target nice -n 10 cargo build -j 8 -p fc-mcp
    FC_MCP=/tmp/fc-mcp-moa10-11 python3 scripts/scenarios/motion_follow_curve.py

Targets (docs/scenarios/MOA10-follow-the-curve.md): ≤ 3 calls for the turn (the sky build not counted), no
rotation computed by hand (no rotation key in the turn), the plane's rotation within 1° of the path's tangent at
every frame of the flight (the tangent of the bezier the keys describe, computed here from the keys sent, at the
point nearest the plane), the distance per frame within 5 % of the mean, frames looked at, and the renders turn too
(the nose, the white pixel farthest from the plane's centre, points within 10° of the heading). Renders under
`target/scenarios/MOA10/`.
"""

import base64
import json
import math
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from mcp_session import REPO, Session  # noqa: E402
from motion_customers import pixels  # noqa: E402

OUT = REPO / "target" / "scenarios" / "MOA10"
PROJECT = "/tmp/fc-moa10"
MAX_CALLS = 3
SCALE = 0.5
FPS = 30
FLIGHT_MS = 2000
TIMES_MS = [0, 200, 400, 600, 800, 1000, 1200, 1400, 1600, 1800, 2000, 2400]
# Where the plane starts and ends, relative to its design (pixels), and the path's handles.
START = (-360, 160)
END = (360, -160)
LEAVE = [320, -280]
ARRIVE = [-320, 280]

SKY = {"type": "frame", "key": "sky", "name": "Sky", "width": 960, "height": 540, "fill": "#0F172A",
       "layout": "vertical", "align": "center", "justify": "center", "children": [
           {"type": "ellipse", "name": "Moon", "absolute": True, "x": 780, "y": 60, "width": 96, "height": 96,
            "fill": "#F59E0B"},
           {"type": "text", "name": "Title", "absolute": True, "x": 48, "y": 40, "text": "Letters to the haunted house",
            "font_size": 28, "font_weight": 600, "color": "#E2E8F0"},
           {"type": "icon", "key": "plane", "name": "Plane", "icon": "paper-plane-right", "width": 72, "height": 72,
            "color": "#F8FAFC"}]}

# The brief, as the agent writes it.
FLY = [
    {"op": "composition_create", "frame": "@sky", "duration_ms": 2400, "fps": FPS},
    {"op": "keys_set", "nodes": ["@plane"], "property": "x", "keys": [
        {"time_ms": 0, "value": START[0], "easing": "linear"}, {"time_ms": FLIGHT_MS, "value": END[0]}]},
    {"op": "keys_set", "nodes": ["@plane"], "property": "y", "keys": [
        {"time_ms": 0, "value": START[1], "easing": "linear"}, {"time_ms": FLIGHT_MS, "value": END[1]}]},
    {"op": "motion_path_set", "nodes": ["@plane"], "points": [
        {"time_ms": 0, "path_out": LEAVE}, {"time_ms": FLIGHT_MS, "path_in": ARRIVE}]},
    {"op": "layer_update", "nodes": ["@plane"], "orient_along_path": True},
]


def bezier(design):
    """The path's control points in frame pixels."""
    p0 = (design[0] + START[0], design[1] + START[1])
    p3 = (design[0] + END[0], design[1] + END[1])
    p1 = (p0[0] + LEAVE[0], p0[1] + LEAVE[1])
    p2 = (p3[0] + ARRIVE[0], p3[1] + ARRIVE[1])
    return p0, p1, p2, p3


def point(points, s):
    p0, p1, p2, p3 = points
    rest = 1 - s
    return tuple(rest ** 3 * a + 3 * rest * rest * s * b + 3 * rest * s * s * c + s ** 3 * d
                 for a, b, c, d in zip(p0, p1, p2, p3))


def tangent_degrees(points, s):
    p0, p1, p2, p3 = points
    rest = 1 - s
    dx, dy = (3 * rest * rest * (b - a) + 6 * rest * s * (c - b) + 3 * s * s * (d - c)
              for a, b, c, d in zip(p0, p1, p2, p3))
    return math.degrees(math.atan2(dy, dx))


def nearest_parameter(points, target):
    """The curve parameter whose point is nearest `target` (a fine search, then a finer one around it)."""
    best = min(range(2001), key=lambda step: math.dist(point(points, step / 2000), target)) / 2000
    lo, hi = max(0.0, best - 0.001), min(1.0, best + 0.001)
    return min((lo + (hi - lo) * step / 200 for step in range(201)), key=lambda s: math.dist(point(points, s), target))


def angle_gap(a, b):
    gap = (a - b) % 360
    return min(gap, 360 - gap)


def nose_degrees(png, center):
    """The direction from the plane's centre to its farthest white pixel in a render (design pixels)."""
    width, height, channels, data = pixels(png)
    cx, cy = center[0] * SCALE, center[1] * SCALE
    best = None
    for y in range(max(0, int(cy) - 40), min(height, int(cy) + 40)):
        row = y * width * channels
        for x in range(max(0, int(cx) - 40), min(width, int(cx) + 40)):
            red, green, blue = data[row + x * channels: row + x * channels + 3]
            if red > 200 and green > 200 and blue > 200:
                distance = (x + 0.5 - cx) ** 2 + (y + 0.5 - cy) ** 2
                if best is None or distance > best[0]:
                    best = (distance, x + 0.5, y + 0.5)
    if best is None:
        return None
    return math.degrees(math.atan2(best[2] - cy, best[1] - cx))


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    with Session(PROJECT, fresh=True) as session:
        # Setup, not counted: the sky with its plane.
        project = session.call("project_create", {"name": "Haunt"})["boards"][0]
        board = session.call("board_create", {"parent": project, "name": "Mail", "kind": "Design"})["boards"][0]
        session.call("design_apply", {"board": board, "ops": [{"op": "insert", "node": SKY}]})
        session.call("history_checkpoint", {})
        setup_calls = len(session.calls)
        arguments_before = len(session.arguments)

        # The agent's turn.
        session.call("motion_apply", {"board": board, "ops": FLY})
        looked = session.call("composition_frame_render", {
            "board": board, "time_ms": TIMES_MS, "scale": SCALE, "save_to": str(OUT / "plane.png")})
        session.call("history_checkpoint", {})
        turn_calls = len(session.calls) - setup_calls
        turn_arguments = session.arguments[arguments_before:]

        # Checks (not part of the turn).
        frame_times = [frame * 1000 / FPS for frame in range(FLIGHT_MS * FPS // 1000 + 1)]
        read = session.call("composition_pose_read", {"board": board, "nodes": ["@plane"], "time_ms": frame_times})
        design = session.call("design_read", {"board": board, "path": "Sky/Plane", "depth": 0})["nodes"][0]
        design_center = (design["x"] + design["width"] / 2, design["y"] + design["height"] / 2)
        curve = bezier(design_center)
        placements = [frame["nodes"][0] for frame in read["frames"]]
        gaps = []
        for placement in placements:
            s = nearest_parameter(curve, (placement["x"], placement["y"]))
            gaps.append(angle_gap(placement["rotation"], tangent_degrees(curve, s)))
        steps = [math.dist((a["x"], a["y"]), (b["x"], b["y"])) for a, b in zip(placements, placements[1:])]
        mean = sum(steps) / len(steps)
        spread = max(abs(step - mean) / mean for step in steps)
        images = [base64.b64decode(data) for tool, data, _ in session.images if tool == "composition_frame_render"]
        rendered = session.call("composition_pose_read", {"board": board, "nodes": ["@plane"], "time_ms": TIMES_MS})
        noses = []
        for png, frame in zip(images, rendered["frames"]):
            placement = frame["nodes"][0]
            nose = nose_degrees(png, (placement["x"], placement["y"]))
            noses.append((frame["time_ms"], placement["rotation"], nose))
        # The icon's tip sits a little off its centre line at rest; the design render says where.
        session.call("design_render", {"board": board, "items": [design["parent"]], "scale": SCALE})
        rest_nose = nose_degrees(base64.b64decode(session.images[-1][1]), design_center)
        nose_gaps = [angle_gap(nose - rest_nose, rotation) for _, rotation, nose in noses if nose is not None]
        timeline = session.call("timeline_read", {"board": board, "nodes": ["@plane"], "include_keys": False})

        def has_rotation_key(value):
            if isinstance(value, dict):
                return value.get("property") == "rotation" or any(has_rotation_key(inner) for inner in value.values())
            if isinstance(value, list):
                return any(has_rotation_key(inner) for inner in value)
            return False

        result = {
            "setup_calls": setup_calls,
            "turn_calls": turn_calls,
            "turn": session.calls[setup_calls:setup_calls + turn_calls],
            "design_center": design_center,
            "max_rotation_gap_degrees": round(max(gaps), 3),
            "rotation_gaps_degrees": [round(gap, 3) for gap in gaps],
            "rotations": [placement["rotation"] for placement in placements],
            "step_px": {"mean": round(mean, 3), "min": round(min(steps), 3), "max": round(max(steps), 3),
                        "max_off_mean": round(spread, 4)},
            "rest_nose_degrees": rest_nose,
            "render_noses": noses,
            "max_render_nose_gap_degrees": round(max(nose_gaps), 2) if nose_gaps else None,
            "orient_read_back": timeline["compositions"][0]["layers"][0].get("orient_along_path"),
            "renders": [frame["saved_to"] for frame in looked["frames"]],
            "server": session.version,
        }
        if shutil.which("magick"):
            trail = OUT / "plane-trail.png"
            subprocess.run(["magick", *result["renders"], "-evaluate-sequence", "max", str(trail)], check=False)
            result["trail"] = str(trail)
        (OUT / "result.json").write_text(json.dumps(result, indent=2))
        print(json.dumps({key: value for key, value in result.items() if key != "rotation_gaps_degrees"}, indent=2))
        print(session.report())
        checks = {
            f"turn ≤ {MAX_CALLS} calls (sky build not counted)": turn_calls <= MAX_CALLS,
            "no rotation computed by hand (no rotation key in the turn)":
                not any(has_rotation_key(args) for args in turn_arguments),
            "rotation within 1° of the path's tangent at every frame of the flight": max(gaps) <= 1.0,
            "distance per frame within 5 % of the mean": spread <= 0.05,
            f"{len(TIMES_MS)} frames looked at": len(images) == len(TIMES_MS),
            "the renders turn too (nose within 10° of the heading)": bool(nose_gaps) and max(nose_gaps) <= 10.0,
            "timeline_read gives orient_along_path back": result["orient_read_back"] is True,
        }
        for name, is_met in checks.items():
            print(("PASS " if is_met else "FAIL ") + name)
        return 0 if all(checks.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
