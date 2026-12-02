"""MOA11 · Logo reveal: a shape mattes the wordmark, and the mark's pieces follow their parent. On a dark 800 × 450
stage, a mark (an orange moon with a ghost and two sparkles around it, side by side in one frame) sits left of the
wordmark "HOLLOW HILL", both placed by auto layout. The moon pops in with a spring, turning a quarter turn and
dropping into place, and the ghost and sparkles follow it (Parent & Link) though Design keeps them its siblings. Then
a white wipe slides across behind the wordmark and reveals it left to right as an alpha track matte; the wipe
itself is never seen. 2.4 s at 30 fps; the agent looks at twelve instants.

    CARGO_TARGET_DIR=/home/longrun/.t3/projects/kiroween1/target nice -n 10 cargo build -j 8 -p fc-mcp
    FC_MCP=/tmp/fc-mcp-moa10-11 python3 scripts/scenarios/motion_logo_reveal.py

Targets (docs/scenarios/MOA11-logo-reveal.md): ≤ 5 calls for the turn (the stage build not counted); pixels
outside the matte clear (inside the wordmark's box, right of the wipe's edge, every pixel is the stage colour, and
the wipe's own white never shows); the revealed part shows the words; moving the parent moves every child (each
child's centre and rotation at every frame are the moon's move, turn and scale applied to its design place, within
0.5 px and 0.1°); the Lottie file carries the matte (`td` right above a `tt` layer); frames looked at. Renders
under `target/scenarios/MOA11/`.
"""

import base64
import json
import math
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from mcp_session import REPO, Session, ToolError  # noqa: E402
from motion_customers import pixels  # noqa: E402
from motion_web_export import browser, lottie_web  # noqa: E402

OUT = REPO / "target" / "scenarios" / "MOA11"
PROJECT = "/tmp/fc-moa11"
MAX_CALLS = 5
SCALE = 1
FPS = 30
STAGE_COLOR = (0x0B, 0x0B, 0x12)
TIMES_MS = [0, 150, 300, 450, 600, 800, 1000, 1100, 1200, 1400, 1600, 2400]
# The instants the matte check reads: before, during and after the reveal.
MATTE_TIMES_MS = [0, 800, 1000, 1100, 1200, 1400, 1600, 2400]
# Mid-reveal, where the wipe's edge crosses the words (it reaches them after 900 ms, ease in-out).
DURING_MS = [1000.0, 1100.0, 1200.0, 1400.0]
# The frames lottie-web is stopped at: before, mid-reveal and after.
LOTTIE_FRAMES = [0, 33, 72]
# Shares of the wordmark's pixels right of the wipe's edge that lottie-web may draw off the stage colour (it
# anti-aliases the matte's edge on its own).
MAX_LOTTIE_LEAK = 0.002
CHILDREN = ["Ghost", "Spark 1", "Spark 2"]
# How much wider and taller than the wordmark the wipe is, each side (pixels), and how far left it starts.
WIPE_MARGIN = 20
WIPE_TRAVEL = -560

STAGE = {"type": "frame", "key": "stage", "name": "Stage", "width": 800, "height": 450, "fill": "#0B0B12",
         "layout": "horizontal", "align": "center", "justify": "center", "gap": 40, "children": [
             {"type": "frame", "key": "mark", "name": "Mark", "width": 160, "height": 160, "fill": "none",
              "children": [
                  {"type": "ellipse", "key": "moon", "name": "Moon", "x": 32, "y": 32, "width": 96, "height": 96,
                   "fill": "#F59E0B"},
                  {"type": "icon", "key": "ghost", "name": "Ghost", "icon": "ghost", "x": 108, "y": 4,
                   "width": 44, "height": 44, "color": "#F8FAFC"},
                  {"type": "icon", "key": "spark1", "name": "Spark 1", "icon": "sparkle", "x": 4, "y": 16,
                   "width": 28, "height": 28, "color": "#FDBA74"},
                  {"type": "icon", "key": "spark2", "name": "Spark 2", "icon": "sparkle", "x": 20, "y": 124,
                   "width": 22, "height": 22, "color": "#FDBA74"}]},
             {"type": "text", "key": "word", "name": "Wordmark", "text": "HOLLOW HILL", "font_size": 64,
              "font_weight": 600, "color": "#F8FAFC"}]}

# The brief, as the agent writes it.
REVEAL = [
    {"op": "composition_create", "frame": "@stage", "duration_ms": 2400, "fps": FPS},
    {"op": "keys_set", "nodes": ["@moon"], "property": "scale", "keys": [
        {"time_ms": 0, "value": 0, "easing": "spring"}, {"time_ms": 700, "value": 1}]},
    {"op": "keys_set", "nodes": ["@moon"], "property": "rotation", "keys": [
        {"time_ms": 0, "value": -90, "easing": "ease_out"}, {"time_ms": 700, "value": 0}]},
    {"op": "keys_set", "nodes": ["@moon"], "property": "y", "keys": [
        {"time_ms": 0, "value": -40, "easing": "ease_out"}, {"time_ms": 700, "value": 0}]},
    {"op": "layer_update", "nodes": ["@ghost", "@spark1", "@spark2"], "parent": "@moon"},
    {"op": "keys_set", "nodes": ["@wipe"], "property": "x", "keys": [
        {"time_ms": 600, "value": WIPE_TRAVEL, "easing": "ease_in_out"}, {"time_ms": 1600, "value": 0}]},
    {"op": "layer_update", "nodes": ["@word"], "matte": {"source": "@wipe", "mode": "alpha"}},
]


def box(node):
    return node["x"], node["y"], node["width"], node["height"]


def region_pixels(png, area):
    """The pixels of `area` (x, y, width, height in frame pixels) as (x, y, rgb)."""
    width, height, channels, data = pixels(png)
    x0, y0, w, h = area
    found = []
    for y in range(max(0, math.floor(y0 * SCALE)), min(height, math.ceil((y0 + h) * SCALE))):
        row = y * width * channels
        for x in range(max(0, math.floor(x0 * SCALE)), min(width, math.ceil((x0 + w) * SCALE))):
            found.append((x / SCALE, y / SCALE, tuple(data[row + x * channels: row + x * channels + 3])))
    return found


def is_stage(rgb):
    return max(abs(a - b) for a, b in zip(rgb, STAGE_COLOR)) <= 3


def is_ink(rgb):
    return min(rgb) > 150


def lottie_stills(animation, width, height):
    """lottie-web's pictures of `animation` stopped at LOTTIE_FRAMES, one under the other (a PNG)."""
    data_js = OUT / "animation.js"
    data_js.write_text("window.ANIMATION = " + json.dumps(animation) + ";")
    players = "".join(f'<div class="player" id="player{index}"></div>' for index in range(len(LOTTIE_FRAMES)))
    page = OUT / "lottie-stills.html"
    page.write_text(f"""<!doctype html><html><head><meta charset="utf-8"><style>
html, body {{ margin: 0; background: #ff00ff; }}
.player {{ width: {width}px; height: {height}px; overflow: hidden; }}
</style><script src="{lottie_web().as_uri()}"></script><script src="{data_js.name}"></script></head>
<body>{players}<script>
let stopped = 0;
{json.dumps(LOTTIE_FRAMES)}.forEach((frame, index) => {{
  const animation = lottie.loadAnimation({{ container: document.getElementById('player' + index), renderer: 'svg',
    loop: false, autoplay: false, animationData: JSON.parse(JSON.stringify(window.ANIMATION)) }});
  animation.addEventListener('DOMLoaded', () => {{
    animation.goToAndStop(frame, true);
    stopped += 1;
    if (stopped === {len(LOTTIE_FRAMES)}) {{
      requestAnimationFrame(() => requestAnimationFrame(() => {{ window.RESULT = {{ stopped }}; }}));
    }}
  }});
}});
</script></body></html>""")
    still = OUT / "lottie-stills.png"
    _, errors = browser(page, width, height * len(LOTTIE_FRAMES), screenshot=still)
    return still, errors


def rotate(vector, degrees):
    cos, sin = math.cos(math.radians(degrees)), math.sin(math.radians(degrees))
    return vector[0] * cos - vector[1] * sin, vector[0] * sin + vector[1] * cos


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    with Session(PROJECT, fresh=True) as session:
        # Setup, not counted: the stage, then a wipe the wordmark's size, out of the auto layout.
        project = session.call("project_create", {"name": "Haunt"})["boards"][0]
        board = session.call("board_create", {"parent": project, "name": "Logo", "kind": "Design"})["boards"][0]
        names = session.call("design_apply", {"board": board, "ops": [{"op": "insert", "node": STAGE}]})["names"]
        word = session.call("design_read", {"board": board, "path": "Stage/Wordmark", "depth": 0})["nodes"][0]
        word_x, word_y, word_w, word_h = box(word)
        wipe = {"type": "rect", "key": "wipe", "name": "Wipe", "absolute": True, "fill": "#FFFFFF",
                "x": word_x - WIPE_MARGIN, "y": word_y - WIPE_MARGIN,
                "width": word_w + 2 * WIPE_MARGIN, "height": word_h + 2 * WIPE_MARGIN}
        names.update(session.call("design_apply", {"board": board, "ops": [
            {"op": "insert", "parent": names["stage"], "node": wipe}]})["names"])
        session.call("history_checkpoint", {})
        setup_calls = len(session.calls)

        # The agent's turn.
        session.call("motion_apply", {"board": board, "ops": REVEAL})
        looked = session.call("composition_frame_render", {
            "board": board, "time_ms": TIMES_MS, "scale": SCALE, "save_to": str(OUT / "logo.png")})
        session.call("history_checkpoint", {})
        turn_calls = len(session.calls) - setup_calls

        # Checks (not part of the turn).
        images = dict(zip(TIMES_MS, [base64.b64decode(data) for tool, data, _ in session.images
                                     if tool == "composition_frame_render"]))
        wipe_poses = session.call("composition_pose_read", {"board": board, "nodes": ["@wipe"],
                                                            "time_ms": MATTE_TIMES_MS})
        word_area = (word_x, word_y, word_w, word_h)
        wipe_area = (word_x - WIPE_MARGIN, word_y - WIPE_MARGIN, word_w + 2 * WIPE_MARGIN, word_h + 2 * WIPE_MARGIN)
        matte = {}
        for frame in wipe_poses["frames"]:
            time = frame["time_ms"]
            edge = frame["nodes"][0]["x"] + wipe_area[2] / 2
            word_pixels = region_pixels(images[int(time)], word_area)
            # One pixel of slack for the edge's anti-aliasing.
            outside = [rgb for x, _, rgb in word_pixels if x >= edge + 1]
            inside = [rgb for x, _, rgb in word_pixels if x < edge - 1]
            around = [rgb for x, y, rgb in region_pixels(images[int(time)], wipe_area)
                      if not (word_x - 2 <= x <= word_x + word_w + 2 and word_y - 2 <= y <= word_y + word_h + 2)]
            matte[time] = {
                "wipe_right_edge": round(edge, 1),
                "outside_pixels": len(outside),
                "outside_not_clear": sum(not is_stage(rgb) for rgb in outside),
                "inside_ink": sum(is_ink(rgb) for rgb in inside),
                "wipe_white_seen": sum(is_ink(rgb) for rgb in around),
            }
        design = session.call("design_read", {"board": board, "path": "Stage/Mark", "depth": 1})["nodes"]
        design_centers = {node["name"]: (node["x"] + node["width"] / 2, node["y"] + node["height"] / 2)
                          for node in design}
        mark = next(node for node in design if node["name"] == "Mark")
        frame_times = [frame * 1000 / FPS for frame in range(0, 26)]
        poses = session.call("composition_pose_read", {"board": board, "nodes": ["@moon", "@ghost", "@spark1",
                                                                                   "@spark2"], "time_ms": frame_times})
        worst_px = 0.0
        worst_degrees = 0.0
        for frame in poses["frames"]:
            placed = {node["path"].split("/")[-1]: node for node in frame["nodes"]}
            moon = placed["Moon"]
            moon_rest = (mark["x"] + design_centers["Moon"][0], mark["y"] + design_centers["Moon"][1])
            for child in CHILDREN:
                rest = (mark["x"] + design_centers[child][0], mark["y"] + design_centers[child][1])
                arm = rotate(((rest[0] - moon_rest[0]) * moon["scale"], (rest[1] - moon_rest[1]) * moon["scale"]),
                             moon["rotation"])
                expected = (moon["x"] + arm[0], moon["y"] + arm[1])
                worst_px = max(worst_px, math.dist(expected, (placed[child]["x"], placed[child]["y"])))
                gap = (placed[child]["rotation"] - moon["rotation"]) % 360
                worst_degrees = max(worst_degrees, min(gap, 360 - gap))
        moved = [frame for frame in poses["frames"]
                 if any(node["rotation"] != 0 or node["scale"] != 1 for node in frame["nodes"])]
        lottie_folder = OUT / "lottie"
        shutil.rmtree(lottie_folder, ignore_errors=True)
        session.call("composition_export", {"board": board, "formats": ["lottie"], "save_to": str(lottie_folder)})
        exported = next(lottie_folder.glob("*.json"), None)
        layers = json.loads(exported.read_text())["layers"] if exported else []
        tt = [index for index, layer in enumerate(layers) if layer.get("tt") == 1]
        carries_matte = bool(tt) and layers[tt[0] - 1].get("td") == 1 and layers[tt[0] - 1]["nm"] == "Wipe"
        # lottie-web plays it: mid-reveal the words right of the wipe's edge are the stage colour there too.
        lottie_matte = {}
        lottie_errors = ["no Lottie file"]
        if exported:
            still, lottie_errors = lottie_stills(json.loads(exported.read_text()), 800, 450)
            sheet = still.read_bytes()
            mid = LOTTIE_FRAMES[1] * 1000 / FPS
            edge = matte[mid]["wipe_right_edge"] if mid in matte else None
            for position, frame in enumerate(LOTTIE_FRAMES):
                area = (word_x, word_y + position * 450, word_w, word_h)
                found = region_pixels(sheet, area)
                cut = edge if frame == LOTTIE_FRAMES[1] else (word_x - 10 if frame == 0 else word_x + word_w + 10)
                outside = [rgb for x, _, rgb in found if x >= cut + 1]
                lottie_matte[frame] = {
                    "outside_pixels": len(outside),
                    "outside_not_clear": sum(not is_stage(rgb) for rgb in outside),
                    "ink": sum(is_ink(rgb) for x, _, rgb in found if x < cut - 1),
                }
        timeline = session.call("timeline_read", {"board": board, "include_keys": False})
        links = {layer["name"]: layer for layer in timeline["compositions"][0]["layers"]}

        # A parent loop (the moon following the ghost that follows it) and a matte loop must be refused, and
        # leave the composition as it was.
        refusals = {}
        for what, update in [("parent", {"nodes": ["@moon"], "parent": "@ghost"}),
                             ("matte", {"nodes": ["@wipe"], "matte": {"source": "@word"}})]:
            try:
                session.call("layer_update", {"board": board, **update})
                refusals[what] = None
            except ToolError as error:
                refusals[what] = str(error)
        after = session.call("timeline_read", {"board": board, "include_keys": False})
        is_unchanged = after["compositions"][0]["layers"] == timeline["compositions"][0]["layers"]

        result = {
            "setup_calls": setup_calls,
            "turn_calls": turn_calls,
            "turn": session.calls[setup_calls:setup_calls + turn_calls],
            "wordmark_box": word_area,
            "matte": matte,
            "children_worst_px": round(worst_px, 3),
            "children_worst_degrees": round(worst_degrees, 3),
            "frames_with_the_parent_moving": len(moved),
            "lottie": str(exported) if exported else None,
            "lottie_web": lottie_matte,
            "lottie_web_errors": lottie_errors,
            "lottie_layers": [(layer["nm"], layer.get("tt"), layer.get("td")) for layer in layers],
            "read_back": {name: {"matte": layer.get("matte"), "parent": layer.get("parent")}
                          for name, layer in links.items()},
            "loop_refusals": refusals,
            "loops_left_it_unchanged": is_unchanged,
            "renders": [frame["saved_to"] for frame in looked["frames"]],
            "server": session.version,
        }
        if shutil.which("magick"):
            sheet = OUT / "logo-sheet.png"
            subprocess.run(["magick", "montage", *result["renders"], "-tile", "4x3", "-geometry", "400x225+4+4",
                            "-background", "#333333", str(sheet)], check=False)
            result["sheet"] = str(sheet)
        (OUT / "result.json").write_text(json.dumps(result, indent=2))
        print(json.dumps(result, indent=2))
        print(session.report())
        during = [matte[time] for time in DURING_MS]
        leaks = [entry["outside_not_clear"] / max(1, entry["outside_pixels"]) for entry in lottie_matte.values()]
        checks = {
            f"turn ≤ {MAX_CALLS} calls (stage build not counted)": turn_calls <= MAX_CALLS,
            "pixels outside the matte clear (every one the stage colour)":
                all(entry["outside_not_clear"] == 0 for entry in matte.values()),
            "the wordmark is hidden before the wipe and whole after it":
                matte[0.0]["inside_ink"] == 0 and matte[0.0]["outside_not_clear"] == 0
                and matte[2400.0]["outside_pixels"] == 0 and matte[2400.0]["inside_ink"] > 500,
            "mid-reveal both sides are there (words left of the edge, clear right of it)":
                all(entry["inside_ink"] > 0 and entry["outside_pixels"] > 0 for entry in during),
            "the wipe itself is never seen": all(entry["wipe_white_seen"] == 0 for entry in matte.values()),
            "moving the parent moves every child (≤ 0.5 px, ≤ 0.1°, over the moon's 0.8 s of motion)":
                worst_px <= 0.5 and worst_degrees <= 0.1 and len(moved) >= 20,
            "the Lottie file carries the matte (td right above tt)": carries_matte,
            "lottie-web plays the matte: hidden at 0, clear right of the edge mid-reveal, whole at the end":
                not lottie_errors and len(lottie_matte) == len(LOTTIE_FRAMES) and max(leaks) <= MAX_LOTTIE_LEAK
                and lottie_matte[0]["ink"] == 0 and lottie_matte[33]["ink"] > 0 and lottie_matte[72]["ink"] > 500,
            "timeline_read names the matte and the parents":
                links["Wordmark"]["matte"]["source"]["path"] == "Stage/Wipe"
                and all(links[child]["parent"]["path"] == "Stage/Mark/Moon" for child in CHILDREN),
            "a parent loop and a matte loop are refused and change nothing":
                all(reason and "loop" in reason for reason in refusals.values()) and is_unchanged,
            f"{len(TIMES_MS)} frames looked at": len(images) == len(TIMES_MS),
        }
        for name, is_met in checks.items():
            print(("PASS " if is_met else "FAIL ") + name)
        return 0 if all(checks.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
