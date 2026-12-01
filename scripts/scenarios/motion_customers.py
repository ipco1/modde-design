"""MOA1 · Animate a screen: DA1's *Customers* screen gets a 2 s, 30 fps entrance over MCP only. The sidebar comes
in first (opacity 0 → 100 %, x −24 px → 0), then the four summary cards, 0.1 s apart, with a fade and a small rise,
ease out. Then the agent looks at 0, 1 and 2 s with `composition_frame_render`.

    cargo build -p fc-mcp
    python3 scripts/scenarios/motion_customers.py

Targets (docs/scenarios/MOA1-animate-a-screen.md): ≤ 8 calls for the turn (the DA1 build not counted), 0
hand-computed coordinates (keys relative to each layer's own position: no `x`/`y` key anywhere in the arguments),
the 2 s frame equals the static design (pixel for pixel against `design_render`), one undo step for the turn.
Renders under `target/scenarios/MOA1/`.
"""

import base64
import json
import struct
import sys
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from customers_screen import build  # noqa: E402
from mcp_session import REPO, Session  # noqa: E402

OUT = REPO / "target" / "scenarios" / "MOA1"
PROJECT = "/tmp/fc-moa1"
MAX_CALLS = 8
TIMES_MS = [0, 1000, 2000]

# The brief, as the agent writes it: no coordinate, only distances relative to each node's design.
ENTRANCE = [
    {"op": "composition_create", "frame": "@screen", "duration_ms": 2000, "fps": 30},
    {"op": "animate", "nodes": ["@sidebar"], "style": ["fade_in", "slide_in"], "side": "left", "distance": 24,
     "duration_ms": 500, "easing": "ease_out"},
    {"op": "animate", "nodes": ["Summary/*"], "style": ["fade_in", "slide_in"], "side": "bottom", "distance": 12,
     "start_ms": 300, "duration_ms": 500, "stagger_ms": 100, "easing": "ease_out"},
]


def pixels(png):
    """The RGBA bytes and size of an 8-bit RGBA or RGB PNG (what resvg writes), without a library."""
    assert png[:8] == b"\x89PNG\r\n\x1a\n"
    position = 8
    width = height = 0
    channels = 4
    data = b""
    while position < len(png):
        (length,) = struct.unpack(">I", png[position:position + 4])
        kind = png[position + 4:position + 8]
        body = png[position + 8:position + 8 + length]
        if kind == b"IHDR":
            width, height, depth, colour = struct.unpack(">IIBB", body[:10])
            assert depth == 8 and colour in (2, 6), (depth, colour)
            channels = 4 if colour == 6 else 3
        elif kind == b"IDAT":
            data += body
        position += 12 + length
    raw = zlib.decompress(data)
    stride = width * channels
    rows = []
    previous = bytearray(stride)
    for row in range(height):
        start = row * (stride + 1)
        kind = raw[start]
        line = bytearray(raw[start + 1:start + 1 + stride])
        for index in range(stride):
            left = line[index - channels] if index >= channels else 0
            up = previous[index]
            corner = previous[index - channels] if index >= channels else 0
            if kind == 1:
                line[index] = (line[index] + left) & 0xFF
            elif kind == 2:
                line[index] = (line[index] + up) & 0xFF
            elif kind == 3:
                line[index] = (line[index] + (left + up) // 2) & 0xFF
            elif kind == 4:
                guess = left + up - corner
                distances = (abs(guess - left), abs(guess - up), abs(guess - corner))
                nearest = left if distances[0] <= distances[1] and distances[0] <= distances[2] else (
                    up if distances[1] <= distances[2] else corner)
                line[index] = (line[index] + nearest) & 0xFF
        rows.append(bytes(line))
        previous = line
    return width, height, channels, b"".join(rows)


def differing_pixels(first, second):
    """How many pixels differ between two PNGs of the same size (None if the sizes differ)."""
    width, height, channels, a = pixels(first)
    other_width, other_height, other_channels, b = pixels(second)
    if (width, height, channels) != (other_width, other_height, other_channels):
        return None
    return sum(1 for index in range(0, len(a), channels) if a[index:index + channels] != b[index:index + channels])


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    with Session(PROJECT, fresh=True) as session:
        project = session.call("project_create", {"name": "Northwind"})["boards"][0]
        board = session.call("board_create", {"parent": project, "name": "Screens", "kind": "Design"})["boards"][0]
        names = build(session, board)
        session.call("history_checkpoint", {})
        built = len(session.calls)
        arguments_before = len(session.arguments)

        # The agent's turn.
        applied = session.call("motion_apply", {"board": board, "ops": ENTRANCE})
        looked = session.call("composition_frame_render", {
            "board": board, "time_ms": TIMES_MS, "save_to": str(OUT / "customers.png")})
        static = session.call("design_render", {"board": board, "items": [names["screen"]],
                                                "save_to": str(OUT / "customers-static.png")})
        session.call("history_checkpoint", {})
        turn_calls = len(session.calls) - built
        turn_arguments = session.arguments[arguments_before:]

        # Checks after the turn (not part of it).
        timeline = session.call("timeline_read", {"board": board, "include_keys": False})
        session.call("history_undo", {})
        undone = session.call("composition_list", {"board": board})
        design_after_undo = session.call("design_read", {"board": board, "ids": [names["screen"]], "depth": 0})
        session.call("history_redo", {})
        redone = session.call("composition_list", {"board": board})

        images = [base64.b64decode(data) for tool, data, _ in session.images if tool == "composition_frame_render"]
        design_png = next(base64.b64decode(data) for tool, data, _ in session.images if tool == "design_render")
        frames = looked["frames"]
        diff_end = differing_pixels(images[2], design_png)
        diff_start = differing_pixels(images[0], design_png)
        layers = timeline["compositions"][0]["layers"]
        timing = [(layer["name"], layer["start_ms"], layer["end_ms"]) for layer in layers]

        def walk(value):
            if isinstance(value, dict):
                return any(key in ("x", "y") or walk(inner) for key, inner in value.items())
            if isinstance(value, list):
                return any(walk(inner) for inner in value)
            return False

        uses_coordinates = any(walk(arguments) for arguments in turn_arguments)
        result = {
            "build_calls": built,
            "turn_calls": turn_calls,
            "turn": session.calls[built:built + turn_calls],
            "layers": timing,
            "frames": [{key: frame[key] for key in ("time_ms", "frame", "width", "height", "is_static_design")}
                       for frame in frames],
            "design_render": [static["width"], static["height"]],
            "pixels_differing_at_2s": diff_end,
            "pixels_differing_at_0s": diff_start,
            "compositions_after_undo": len(undone["compositions"]),
            "screen_after_undo": len(design_after_undo["nodes"]),
            "compositions_after_redo": len(redone["compositions"]),
            "renders": [frame["saved_to"] for frame in frames] + [static["saved_to"]],
            "server": session.version,
        }
        (OUT / "result.json").write_text(json.dumps(result, indent=2))
        print(json.dumps(result, indent=2))
        print(session.report())
        sidebar, *cards = timing
        checks = {
            f"turn ≤ {MAX_CALLS} calls (DA1 build not counted)": turn_calls <= MAX_CALLS,
            "0 hand-computed coordinates (no x or y sent in the turn)": not uses_coordinates,
            "sidebar first, then 4 cards 0.1 s apart": sidebar[0] == "Sidebar" and len(cards) == 4
            and [card[1] for card in cards] == [300.0, 400.0, 500.0, 600.0] and sidebar[1] == 0.0,
            "looked at 0, 1 and 2 s": [frame["time_ms"] for frame in frames] == TIMES_MS and len(images) == 3,
            "the 0 s frame is not the design": diff_start not in (None, 0) and not frames[0]["is_static_design"],
            "the 2 s frame equals the static design": diff_end == 0 and frames[2]["is_static_design"],
            "one undo step for the turn": len(undone["compositions"]) == 0 and len(redone["compositions"]) == 1
            and len(design_after_undo["nodes"]) == 1,
        }
        for name, is_met in checks.items():
            print(("PASS " if is_met else "FAIL ") + name)
        return 0 if all(checks.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
