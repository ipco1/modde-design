"""MOA13 · Markers and work area: a notification toast has an intro (it slides in, 0–600 ms), a loop (its bell
rings twice, 600–1800 ms) and an outro (it leaves, 1800–2400 ms). The agent marks the intro's end and the loop's
end by name, sets the work area between them (what the app plays and loops), and renders only that range: a
looping GIF and a Lottie file, through the render queue.

    CARGO_TARGET_DIR=... nice -n 10 cargo build -j 8 -p fc-mcp
    cp $CARGO_TARGET_DIR/debug/fc-mcp /tmp/fc-mcp-moa13
    FC_MCP=/tmp/fc-mcp-moa13 CARGO_TARGET_DIR=... python3 scripts/scenarios/motion_markers.py

Targets (docs/scenarios/MOA13-markers-and-work-area.md): ≤ 4 calls for the turn (the scene and its animation not
counted); markers named and used by name only (no marker id and no time in the work area or the ranges); the GIF
has exactly the 36 frames between the markers (ffprobe), starts on the intro's end and loops forever; the Lottie
file is frames 0–36 with both markers; a PNG sequence of the work area (a check, not the turn) is pixel-exact
with `composition_frame_render` at 600 ms and 1766.7 ms, and the frame before the range differs. Renders under
`target/scenarios/MOA13/`.
"""

import json
import shutil
import subprocess
import sys
from pathlib import Path

import numpy

sys.path.insert(0, str(Path(__file__).resolve().parent))
from mcp_session import REPO, Session  # noqa: E402

OUT = REPO / "target" / "scenarios" / "MOA13"
PROJECT = "/tmp/fc-moa13"
MAX_CALLS = 4
FPS = 30
FRAME_MS = 1000 / FPS
INTRO_END_MS = 600
LOOP_END_MS = 1800
RANGE_FRAMES = round((LOOP_END_MS - INTRO_END_MS) / FRAME_MS)
WIDTH, HEIGHT = 640, 360

# The scene, laid out by auto layout: a toast with a bell in the middle of a dark stage.
STAGE = {"type": "frame", "key": "stage", "name": "Notification", "width": WIDTH, "height": HEIGHT,
         "fill": "#1C1917", "layout": "vertical", "align": "center", "justify": "center", "children": [
             {"type": "frame", "key": "toast", "name": "Toast", "width": 380, "height": "hug", "fill": "#F5F5F4",
              "radius": 16, "padding": 20, "layout": "horizontal", "gap": 16, "align": "center", "children": [
                  {"type": "icon", "key": "bell", "name": "Bell", "icon": "bell", "width": 40, "height": 40,
                   "color": "#EA580C"},
                  {"type": "text", "text": "Your pumpkin is ready", "font_size": 20, "font_weight": 600,
                   "fill": "#1C1917"}]}]}


def ring(start_ms):
    """One ring of the bell from `start_ms`: a swing left, right, a smaller left, and back (600 ms)."""
    return [{"time_ms": start_ms, "value": 0, "easing": "ease_in_out"},
            {"time_ms": start_ms + 100, "value": -18, "easing": "ease_in_out"},
            {"time_ms": start_ms + 200, "value": 16, "easing": "ease_in_out"},
            {"time_ms": start_ms + 300, "value": -8, "easing": "ease_in_out"},
            {"time_ms": start_ms + 400, "value": 0}]


# Setup, someone else's animation: intro, a loop of two rings, outro.
ANIMATION = [
    {"op": "composition_create", "frame": "@stage", "duration_ms": 2400, "fps": FPS},
    {"op": "animate", "nodes": ["@toast"], "style": ["fade_in", "slide_in"], "distance": 32, "duration_ms": 600},
    {"op": "keys_set", "nodes": ["@bell"], "property": "rotation", "keys": ring(600) + ring(1200)},
    {"op": "animate", "nodes": ["@toast"], "style": ["fade_out", "slide_out"], "distance": 32, "duration_ms": 600},
]

BETWEEN = {"from_marker": "Intro end", "to_marker": "Loop end"}
# The agent's turn, as it writes it.
MARK_AND_QUEUE = [
    {"op": "marker_add", "name": "Intro end", "time_ms": INTRO_END_MS, "note": "The toast is in place."},
    {"op": "marker_add", "name": "Loop end", "time_ms": LOOP_END_MS, "color": "purple",
     "note": "The bell has rung twice; the outro starts."},
    {"op": "work_area_set", **BETWEEN},
    {"op": "render_queue_add", "format": "gif", "range": BETWEEN},
    {"op": "render_queue_add", "format": "lottie", "range": BETWEEN},
]


def probe(path):
    """What ffprobe reads of a video file: codec, size, frame count and length (None if it can't read it)."""
    command = ["ffprobe", "-v", "error", "-select_streams", "v:0", "-count_frames", "-show_entries",
               "stream=codec_name,width,height,nb_read_frames:format=duration", "-of", "json", str(path)]
    try:
        answer = subprocess.run(command, capture_output=True, text=True, check=True).stdout
    except (OSError, subprocess.CalledProcessError):
        return None
    data = json.loads(answer)
    stream = data["streams"][0]
    return {"codec": stream["codec_name"], "width": stream["width"], "height": stream["height"],
            "frames": int(stream.get("nb_read_frames", 0)), "duration_s": float(data["format"].get("duration", 0))}


def gif_loops_forever(path):
    """Whether the GIF has the NETSCAPE2.0 extension with a loop count of 0 (play forever)."""
    data = Path(path).read_bytes()
    marker = data.find(b"NETSCAPE2.0")
    return marker >= 0 and data[marker + 13:marker + 15] == b"\x00\x00"


def rgb(path, frame=0):
    """Frame `frame` of an image or video file as an RGB array, through ffmpeg."""
    command = ["ffmpeg", "-v", "error", "-i", str(path), "-vf", f"select=eq(n\\,{frame})", "-vframes", "1",
               "-f", "rawvideo", "-pix_fmt", "rgb24", "-"]
    raw = subprocess.run(command, capture_output=True, check=True).stdout
    return numpy.frombuffer(raw, dtype=numpy.uint8).reshape(HEIGHT, WIDTH, 3).astype(numpy.int16)


def share_off(first, second, tolerance):
    """The share of pixels whose channels differ by more than `tolerance`."""
    return float((numpy.abs(first - second).max(axis=2) > tolerance).mean())


def main():
    if OUT.exists():
        shutil.rmtree(OUT)
    OUT.mkdir(parents=True)
    with Session(PROJECT, fresh=True) as session:
        # Setup, not counted: the scene and its animation.
        project = session.call("project_create", {"name": "Haunt"})["boards"][0]
        board = session.call("board_create", {"parent": project, "name": "Promo", "kind": "Design"})["boards"][0]
        session.call("design_apply", {"board": board, "ops": [{"op": "insert", "node": STAGE}]})
        session.call("motion_apply", {"board": board, "ops": ANIMATION})
        session.call("history_checkpoint", {})
        setup_calls = len(session.calls)
        arguments_before = len(session.arguments)

        # The agent's turn.
        session.call("motion_apply", {"board": board, "ops": MARK_AND_QUEUE})
        rendered = session.call("render_queue_render", {"board": board})
        session.call("history_checkpoint", {})
        turn_calls = len(session.calls) - setup_calls
        turn_arguments = session.arguments[arguments_before:]

        # Checks, not part of the turn.
        timeline = session.call("timeline_read", {"board": board, "include_keys": False})
        composition = timeline["compositions"][0]
        exported = session.call("composition_export", {"board": board, "formats": ["png_sequence"],
                                                       "range": "work_area", "save_to": str(OUT)})
        edges = [INTRO_END_MS - FRAME_MS, INTRO_END_MS, LOOP_END_MS - FRAME_MS]
        looked = session.call("composition_frame_render", {"board": board, "time_ms": edges,
                                                          "save_to": str(OUT / "viewer.png")})
        whole = session.call("composition_frame_render", {"board": board, "time_ms": [300, 1000, 2100],
                                                         "save_to": str(OUT / "whole.png"), "scale": 0.5})

        items = {item["file"]["format"]: item for item in rendered["items"] if "file" in item}
        gif_path = items["gif"]["file"]["path"]
        lottie_path = items["lottie"]["file"]["path"]
        gif = probe(gif_path)
        lottie = json.loads(Path(lottie_path).read_text())
        png_folder = Path(exported["files"][0]["path"])
        pngs = sorted(png_folder.glob("frame-*.png"))
        viewer = [frame["saved_to"] for frame in looked["frames"]]
        first_exact = share_off(rgb(pngs[0]), rgb(viewer[1]), 0)
        last_exact = share_off(rgb(pngs[-1]), rgb(viewer[2]), 0)
        before_differs = share_off(rgb(pngs[0]), rgb(viewer[0]), 8)
        gif_first = share_off(rgb(gif_path, 0), rgb(pngs[0]), 24)
        gif_last = share_off(rgb(gif_path, RANGE_FRAMES - 1), rgb(pngs[-1]), 24)
        for index in (0, 6, 12, RANGE_FRAMES - 1):
            subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", gif_path, "-vf", f"select=eq(n\\,{index})",
                            "-vframes", "1", str(OUT / f"gif-frame-{index:02}.png")], check=True)

        markers = {marker["name"]: marker for marker in composition["markers"]}
        queue = timeline["render_queue"]
        lottie_markers = [(marker["cm"], marker["tm"], marker["dr"]) for marker in lottie.get("markers", [])]

        def names_only(value):
            """Whether every marker reference in the turn is a name and no work area or range gives a time."""
            if isinstance(value, dict):
                for key, inner in value.items():
                    if key in ("from_marker", "to_marker", "marker") and not isinstance(inner, str):
                        return False
                    if key in ("start_ms", "end_ms"):
                        return False
                    if not names_only(inner):
                        return False
                return True
            if isinstance(value, list):
                return all(names_only(inner) for inner in value)
            return True

        result = {
            "setup_calls": setup_calls,
            "turn_calls": turn_calls,
            "turn": session.calls[setup_calls:setup_calls + turn_calls],
            "markers": composition["markers"],
            "work_area": composition.get("work_area"),
            "render_queue": queue,
            "rendered": rendered["items"],
            "gif": gif,
            "gif_loops_forever": gif_loops_forever(gif_path),
            "lottie": {"fr": lottie["fr"], "ip": lottie["ip"], "op": lottie["op"], "markers": lottie_markers,
                       "bytes": Path(lottie_path).stat().st_size},
            "png_sequence_frames": len(pngs),
            "first_frame_vs_viewer_600ms_off": first_exact,
            "last_frame_vs_viewer_1766ms_off": last_exact,
            "first_frame_vs_viewer_566ms_off": before_differs,
            "gif_first_frame_vs_png_off": gif_first,
            "gif_last_frame_vs_png_off": gif_last,
            "whole_renders": [frame["saved_to"] for frame in whole["frames"]],
            "server": session.version,
        }
        (OUT / "result.json").write_text(json.dumps(result, indent=2))
        print(json.dumps(result, indent=2))
        print(session.report())
        gif_item = next(item for item in queue if item["format"] == "gif")
        checks = {
            f"turn ≤ {MAX_CALLS} calls (scene and animation not counted)": turn_calls <= MAX_CALLS,
            "markers by name: no marker id and no time in the work area or the ranges":
                names_only(turn_arguments[0]["ops"][2:]),
            "timeline_read names both markers at their times and the work area between them":
                markers.get("Intro end", {}).get("time_ms") == INTRO_END_MS
                and markers.get("Loop end", {}).get("time_ms") == LOOP_END_MS
                and composition.get("work_area") == {"start_ms": INTRO_END_MS, "end_ms": LOOP_END_MS},
            "the queue shows the range between the markers and its frame count":
                gif_item["range_label"] == "Between markers Intro end → Loop end"
                and gif_item["frames"] == RANGE_FRAMES,
            f"the GIF has exactly the {RANGE_FRAMES} frames between the markers (ffprobe) and loops forever":
                gif is not None and gif["codec"] == "gif" and gif["frames"] == RANGE_FRAMES
                and abs(gif["duration_s"] - RANGE_FRAMES / FPS) < 0.05 and result["gif_loops_forever"],
            "the GIF starts on the intro's end and ends a frame before the loop's end (≤ 2 % off, GIF palette)":
                gif_first <= 0.02 and gif_last <= 0.02,
            f"the Lottie file is frames 0–{RANGE_FRAMES} at {FPS} fps with both markers":
                (lottie["ip"], lottie["op"], lottie["fr"]) == (0, RANGE_FRAMES, FPS)
                and lottie_markers == [("Intro end", 0, 0), ("Loop end", RANGE_FRAMES, 0)],
            f"the work area's PNG sequence is {RANGE_FRAMES} frames, pixel-exact with the viewer at both ends":
                len(pngs) == RANGE_FRAMES and first_exact == 0.0 and last_exact == 0.0,
            "and the frame before the range is not in it (it differs from the first)": before_differs > 0.001,
        }
        for name, is_met in checks.items():
            print(("PASS " if is_met else "FAIL ") + name)
        return 0 if all(checks.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
