"""MOA6 · Several scenes: an intro, a screen and an outro, each animated as its own composition, become one film:
the agent nests the three into a Film composition, one after another, looks at it and exports one MP4 that plays
all three in order.

    CARGO_TARGET_DIR=... nice -n 10 cargo build -j 8 -p fc-mcp
    CARGO_TARGET_DIR=... python3 scripts/scenarios/motion_scenes.py

Targets (docs/scenarios/MOA6-nested-scenes.md): ≤ 6 calls for the turn (the three scenes are setup, not counted),
0 ids and 0 computed times in the turn (names only), the film is exactly as long as the three scenes, frames
looked at, each nested scene plays at its own time (the film's frame equals the scene's own frame, pixel for
pixel), one MP4 that plays intro, screen and outro in order (ffprobe: H.264, the frame's size, the film's length;
sampled frames show each scene's background and the screen's card settled). Files under `target/scenarios/MOA6/`.
"""

import copy
import json
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from mcp_session import REPO, Session  # noqa: E402
from motion_customers import differing_pixels, pixels  # noqa: E402
from motion_export import probe  # noqa: E402
from motion_spring_path import BOUNCE_IN, STAGE  # noqa: E402

OUT = REPO / "target" / "scenarios" / "MOA6"
PROJECT = "/tmp/fc-moa6"
MAX_CALLS = 6
SCALE = 0.5
WIDTH = 800
HEIGHT = 500
# Each scene's background, so a sampled frame says which scene it shows.
INTRO_FILL = "#2E1065"
SCREEN_FILL = STAGE["fill"]
OUTRO_FILL = "#7C2D12"
INTRO_MS = 1500
SCREEN_MS = 1500
OUTRO_MS = 1000


def title_scene(key, name, fill, title, subtitle, x):
    """A scene with a centred title and subtitle, laid out by auto layout."""
    return {"type": "frame", "key": key, "name": name, "x": x, "y": 0, "width": WIDTH, "height": HEIGHT,
            "fill": fill, "layout": "vertical", "align": "center", "justify": "center", "gap": 12, "children": [
                {"type": "text", "name": "Title", "text": title, "font_size": 56, "font_weight": 600,
                 "color": "#FAFAF9"},
                {"type": "text", "name": "Subtitle", "text": subtitle, "font_size": 22, "color": "#E7E5E4"}]}


def screen_scene():
    """MOA5's stage with its ticket card, as the middle scene."""
    scene = copy.deepcopy(STAGE)
    scene.update({"key": "screen", "name": "Screen", "x": WIDTH + 100, "y": 0})
    return scene


def setup_ops():
    """The three scenes' animations (setup): the intro rises in, the screen is MOA5's bounce, the outro scales in."""
    screen = [dict(op, frame="@screen") if op["op"] == "composition_create" else op for op in BOUNCE_IN]
    return [
        {"op": "composition_create", "frame": "@intro", "duration_ms": INTRO_MS, "fps": 30},
        {"op": "animate", "nodes": ["Intro/*"], "style": ["fade_in", "slide_in"], "distance": 32,
         "duration_ms": 600, "stagger_ms": 200},
        *screen,
        {"op": "composition_create", "frame": "@outro", "duration_ms": OUTRO_MS, "fps": 30},
        {"op": "animate", "nodes": ["Outro/*"], "style": ["fade_in", "scale_in"], "duration_ms": 500,
         "stagger_ms": 150},
    ]


# The agent's turn: the film frame, then the nest, the sequence and the length in one motion_apply.
FILM = {"type": "frame", "name": "Film", "x": 0, "y": HEIGHT + 200, "width": WIDTH, "height": HEIGHT,
        "fill": "#000000"}
NEST = [
    {"op": "composition_create", "frame": "Film", "fps": 30},
    {"op": "composition_nest", "nested": ["Intro", "Screen", "Outro"]},
    {"op": "layers_sequence", "nodes": ["Intro", "Screen", "Outro"]},
    {"op": "composition_update", "fit_to_content": True},
]
# Instants to look at: one in each scene, and the screen's card settled.
LOOK_MS = [750, 1800, 2600, 3500]
# The same instants in each scene's own time, to compare with the film.
LOCAL = {750: ("Intro", 750), 1800: ("Screen", 300), 2600: ("Screen", 1100), 3500: ("Outro", 500)}
# Sampled from the MP4 (seconds) and the scene each must show.
SAMPLES = [(0.75, "Intro", INTRO_FILL), (2.25, "Screen", SCREEN_FILL), (3.5, "Outro", OUTRO_FILL)]


def rgb(hex_color):
    return tuple(int(hex_color[index:index + 2], 16) for index in (1, 3, 5))


def video_frame(path, seconds, png):
    """Writes the MP4's frame at `seconds` as a PNG and returns its bytes (None if ffmpeg can't)."""
    command = ["ffmpeg", "-v", "error", "-y", "-ss", f"{seconds}", "-i", str(path), "-frames:v", "1",
               "-pix_fmt", "rgb24", str(png)]
    try:
        subprocess.run(command, check=True, capture_output=True)
    except (OSError, subprocess.CalledProcessError):
        return None
    return Path(png).read_bytes()


def pixel(png, x, y):
    """The RGB of one pixel of a PNG."""
    width, _, channels, data = pixels(png)
    start = (y * width + x) * channels
    return tuple(data[start:start + 3])


def is_near(color, wanted, tolerance=12):
    return all(abs(a - b) <= tolerance for a, b in zip(color, wanted))


def is_orange(color):
    red, green, blue = color
    return red > 200 and 80 < green < 160 and blue < 60


# Fields that name a node or a frame; an integer in one of them is an id.
ID_FIELDS = {"frame", "composition", "node", "nodes", "nested", "parent", "items"}


def names_by_id(value):
    """Whether a call's arguments name a node or a frame by id instead of by name."""
    if isinstance(value, dict):
        for key, inner in value.items():
            is_id = isinstance(inner, int) or isinstance(inner, list) and any(isinstance(x, int) for x in inner)
            if key in ID_FIELDS and is_id or names_by_id(inner):
                return True
    if isinstance(value, list):
        return any(names_by_id(inner) for inner in value)
    return False


def main():
    if OUT.exists():
        shutil.rmtree(OUT)
    OUT.mkdir(parents=True)
    with Session(PROJECT, fresh=True) as session:
        # Setup, not counted: three animated scenes.
        project = session.call("project_create", {"name": "Haunt"})["boards"][0]
        board = session.call("board_create", {"parent": project, "name": "Trailer", "kind": "Design"})["boards"][0]
        scenes = [
            title_scene("intro", "Intro", INTRO_FILL, "Haunted House", "A Kiroween tour", 0),
            screen_scene(),
            title_scene("outro", "Outro", OUTRO_FILL, "See you there", "Friday 31 · 9 pm", 2 * (WIDTH + 100)),
        ]
        session.call("design_apply", {"board": board, "ops": [{"op": "insert", "node": node} for node in scenes]})
        session.call("motion_apply", {"board": board, "ops": setup_ops()})
        session.call("history_checkpoint", {})
        setup_calls = len(session.calls)
        arguments_before = len(session.arguments)

        # The agent's turn.
        session.call("design_apply", {"board": board, "ops": [{"op": "insert", "node": FILM}]})
        nested = session.call("motion_apply", {"board": board, "ops": NEST})
        looked = session.call("composition_frame_render", {
            "board": board, "composition": "Film", "time_ms": LOOK_MS, "scale": SCALE,
            "save_to": str(OUT / "film.png")})
        exported = session.call("composition_export", {"board": board, "composition": "Film", "formats": ["mp4"],
                                                       "save_to": str(OUT)})
        session.call("history_checkpoint", {})
        turn_calls = len(session.calls) - setup_calls
        turn_arguments = session.arguments[arguments_before:]

        # Checks (not part of the turn).
        timeline = session.call("timeline_read", {"board": board, "composition": "Film", "include_keys": False})
        film = timeline["compositions"][0]
        bars = [(play["name"], play["in_ms"], play["out_ms"], play["start_ms"]) for play in film["instances"]
                if play["path"].count("/") == 1]
        same_as_scene = {}
        for time_ms, (scene, local_ms) in LOCAL.items():
            own = session.call("composition_frame_render", {
                "board": board, "composition": scene, "time_ms": [local_ms], "scale": SCALE,
                "save_to": str(OUT / f"own-{scene.lower()}.png")})
            own_png = Path(own["frames"][0]["saved_to"]).read_bytes()
            film_png = Path(OUT / f"film-{time_ms}ms.png").read_bytes()
            same_as_scene[time_ms] = differing_pixels(film_png, own_png)
        mp4_path = exported["files"][0]["path"]
        mp4 = probe(mp4_path)
        samples = {}
        for seconds, scene, fill in SAMPLES:
            png = video_frame(mp4_path, seconds, OUT / f"mp4-{seconds}s.png")
            corner = pixel(png, 8, 8) if png else None
            samples[seconds] = {"scene": scene, "corner": corner, "is_that_scene": bool(corner)
                                and is_near(corner, rgb(fill))}
        settled = video_frame(mp4_path, 2.6, OUT / "mp4-2.6s.png")
        card_at_place = settled is not None and is_orange(pixel(settled, WIDTH // 2, HEIGHT // 2))
        if shutil.which("magick"):
            sheet = OUT / "film-sheet.png"
            shots = [str(OUT / f"film-{time_ms}ms.png") for time_ms in LOOK_MS]
            subprocess.run(["magick", *shots, "+append", str(sheet)], check=False)
        result = {
            "setup_calls": setup_calls,
            "turn_calls": turn_calls,
            "turn": session.calls[setup_calls:setup_calls + turn_calls],
            "film_duration_ms": film["duration_ms"],
            "bars": bars,
            "nested_answer": [view["name"] for view in nested["compositions"]],
            "differing_pixels_film_vs_scene": same_as_scene,
            "renders": [frame["saved_to"] for frame in looked["frames"]],
            "mp4": mp4,
            "mp4_path": mp4_path,
            "render_ms": exported["render_ms"],
            "samples": samples,
            "card_at_its_place_at_2_6_s": card_at_place,
            "server": session.version,
        }
        (OUT / "result.json").write_text(json.dumps(result, indent=2))
        print(json.dumps(result, indent=2))
        print(session.report())
        total_ms = INTRO_MS + SCREEN_MS + OUTRO_MS
        checks = {
            f"turn ≤ {MAX_CALLS} calls (the three scenes not counted)": turn_calls <= MAX_CALLS,
            "0 ids in the turn (names only)": not any(names_by_id(args) for args in turn_arguments),
            f"the film is {total_ms} ms, the three scenes end to end": film["duration_ms"] == total_ms,
            "the bars play intro, screen, outro in order": bars == [
                ("Intro", 0.0, INTRO_MS, 0.0), ("Screen", INTRO_MS, INTRO_MS + SCREEN_MS, INTRO_MS),
                ("Outro", INTRO_MS + SCREEN_MS, total_ms, INTRO_MS + SCREEN_MS)],
            f"{len(LOOK_MS)} frames looked at": len(looked["frames"]) == len(LOOK_MS),
            "each nested scene plays at its own time (film frame = scene frame, 0 pixels off)":
                all(count == 0 for count in same_as_scene.values()),
            "the MP4 plays: H.264, 800 × 500, the film's length": mp4 is not None and mp4["codec"] == "h264"
            and (mp4["width"], mp4["height"]) == (WIDTH, HEIGHT) and abs(mp4["duration_s"] - total_ms / 1000) < 0.05
            and mp4["frames"] == total_ms * 30 // 1000,
            "sampled MP4 frames show intro, screen, outro in order":
                all(sample["is_that_scene"] for sample in samples.values()),
            "the screen's card has bounced in and settled at its place in the MP4": card_at_place,
        }
        for name, is_met in checks.items():
            print(("PASS " if is_met else "FAIL ") + name)
        return 0 if all(checks.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
