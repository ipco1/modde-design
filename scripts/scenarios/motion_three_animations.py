"""MOA8 · One button, three animations: Intro, Hover and Outro as named compositions on the same frame; then
precompose the label and icon into their own scene.

    CARGO_TARGET_DIR=... nice -n 10 cargo build -j 8 -p fc-mcp && cp $CARGO_TARGET_DIR/debug/fc-mcp /tmp/fc-mcp-moa8
    FC_MCP=/tmp/fc-mcp-moa8 CARGO_TARGET_DIR=... python3 scripts/scenarios/motion_three_animations.py

Targets (docs/scenarios/MOA8-several-animations-per-frame.md): ≤ 5 calls for the turn (the button is setup, not
counted), 0 ids in the turn (names only), the three compositions live on the one frame and each renders on its
own (its own pictures, different from the other two), the precomposed button looks the same in all three
compositions (0 pixels off at each one's start, middle and end), and the whole turn undoes as one step. Files under
`target/scenarios/MOA8/`.
"""

import json
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from mcp_session import REPO, Session  # noqa: E402
from motion_customers import differing_pixels  # noqa: E402
from motion_scenes import names_by_id  # noqa: E402

OUT = REPO / "target" / "scenarios" / "MOA8"
PROJECT = "/tmp/fc-moa8"
MAX_CALLS = 5
SCALE = 2
NAMES = ["Intro", "Hover", "Outro"]
LENGTHS_MS = {"Intro": 600, "Hover": 200, "Outro": 400}
# The pumpkin button on a night backdrop: Halloween lives in the content.
PUMPKIN = "#EA580C"
PUMPKIN_HOVER = "#F97316"
NIGHT = "#1C1917"
BUTTON = {"type": "frame", "name": "Button", "x": 0, "y": 0, "width": 280, "height": 72, "radius": 36,
          "fill": PUMPKIN, "layout": "horizontal", "align": "center", "justify": "center", "gap": 12, "children": [
              {"type": "icon", "name": "Icon", "icon": "ghost", "size": 28, "color": "#FFF7ED"},
              {"type": "text", "name": "Label", "text": "Trick or treat", "font_size": 22, "font_weight": 600,
               "color": "#FFF7ED"}]}

# The agent's turn, first call: three named animations on the one frame.
THREE = [
    {"op": "composition_create", "frame": "Button", "name": "Intro", "duration_ms": LENGTHS_MS["Intro"],
     "fps": 30, "background": NIGHT},
    {"op": "animate", "nodes": ["Button"], "style": ["fade_in", "scale_in"], "duration_ms": 350},
    {"op": "animate", "nodes": ["Button/*"], "style": ["fade_in", "slide_in"], "distance": 12, "start_ms": 150,
     "duration_ms": 350, "stagger_ms": 100},
    {"op": "composition_create", "frame": "Button", "name": "Hover", "duration_ms": LENGTHS_MS["Hover"],
     "fps": 30, "background": NIGHT},
    {"op": "keys_set", "nodes": ["Button"], "property": "scale", "keys": [
        {"time_ms": 0, "value": 1, "easing": "ease_out"}, {"time_ms": 200, "value": 1.06}]},
    {"op": "keys_set", "nodes": ["Button"], "property": "fill", "keys": [
        {"time_ms": 0, "value": PUMPKIN, "easing": "ease_out"}, {"time_ms": 200, "value": PUMPKIN_HOVER}]},
    {"op": "keys_set", "nodes": ["Button/Icon"], "property": "rotation", "keys": [
        {"time_ms": 0, "value": 0, "easing": "ease_out"}, {"time_ms": 200, "value": -12}]},
    {"op": "composition_create", "frame": "Button", "name": "Outro", "duration_ms": LENGTHS_MS["Outro"],
     "fps": 30, "background": NIGHT},
    {"op": "animate", "nodes": ["Button/*"], "style": ["fade_out", "slide_out"], "side": "top", "distance": 12,
     "duration_ms": 250, "stagger_ms": 60},
    {"op": "animate", "nodes": ["Button"], "style": ["fade_out", "scale_out"], "duration_ms": 300},
]
LOOK = [f"Button/{name}" for name in NAMES]


def frames_of(render):
    """{(composition name, time_ms): png bytes} of a several-composition render saved to disk."""
    found = {}
    for one in render["renders"]:
        for frame in one["frames"]:
            found[(one["name"], frame["time_ms"])] = Path(frame["saved_to"]).read_bytes()
    return found


def main():
    if OUT.exists():
        shutil.rmtree(OUT)
    OUT.mkdir(parents=True)
    with Session(PROJECT, fresh=True) as session:
        # Setup, not counted: the button, as designed.
        project = session.call("project_create", {"name": "Haunt"})["boards"][0]
        board = session.call("board_create", {"parent": project, "name": "Buttons", "kind": "Design"})["boards"][0]
        session.call("design_apply", {"board": board, "ops": [{"op": "insert", "node": BUTTON}]})
        session.call("history_checkpoint", {})
        setup_calls = len(session.calls)
        arguments_before = len(session.arguments)

        # The agent's turn.
        made = session.call("motion_apply", {"board": board, "ops": THREE})
        before = session.call("composition_frame_render", {"board": board, "compositions": LOOK, "scale": SCALE,
                                                          "save_to": str(OUT / "before.png")})
        precomposed = session.call("layers_precompose", {"board": board, "composition": "Button",
                                                        "nodes": ["Button/Icon", "Button/Label"], "name": "Content"})
        after = session.call("composition_frame_render", {"board": board, "compositions": LOOK, "scale": SCALE,
                                                         "save_to": str(OUT / "after.png")})
        session.call("history_checkpoint", {})
        turn_calls = len(session.calls) - setup_calls
        turn_arguments = session.arguments[arguments_before:]

        # Checks (not part of the turn).
        listed = session.call("composition_list", {"board": board})["compositions"]
        button_frame = made["compositions"][0]["frame"]
        on_button = [(view["name"], view["duration_ms"], view.get("is_default", False)) for view in listed
                     if view["frame"] == button_frame]
        content = [(view["name"], view["duration_ms"]) for view in listed if view["frame"] != button_frame]
        timelines = {name: session.call("timeline_read", {"board": board, "composition": f"Button/{name}"})
                     ["compositions"][0] for name in NAMES}
        button_layer_paths = sorted({layer["path"] for view in timelines.values() for layer in view["layers"]})
        plays = {name: [(play["path"], play["animation"]) for play in view["instances"]]
                 for name, view in timelines.items()}
        before_frames = frames_of(before)
        after_frames = frames_of(after)
        off = {f"{name}@{time_ms:g}": differing_pixels(png, after_frames[(name, time_ms)])
               for (name, time_ms), png in before_frames.items()}
        ends = {name: before_frames[(name, float(LENGTHS_MS[name]))] for name in NAMES}
        middles = {name: before_frames[(name, LENGTHS_MS[name] / 2)] for name in NAMES}
        distinct_pairs = {
            f"{first} vs {second}": differing_pixels(middles[first], middles[second])
            for index, first in enumerate(NAMES) for second in NAMES[index + 1:]
        }
        hover_end_vs_intro_end = differing_pixels(ends["Hover"], ends["Intro"])
        statics = {render["name"]: [frame["is_static_design"] for frame in render["frames"]]
                   for render in before["renders"]}
        if shutil.which("magick"):
            for stage in ("before", "after"):
                rows = []
                for name in NAMES:
                    row = OUT / f"{stage}-row-{name}.png"
                    shots = sorted(OUT.glob(f"{stage}-Button-{name}-*ms.png"),
                                   key=lambda path: float(path.stem.rsplit("-", 1)[1].removesuffix("ms")))
                    subprocess.run(["magick", *map(str, shots), "-bordercolor", "#444", "-border", "4", "+append",
                                    str(row)], check=False)
                    rows.append(str(row))
                subprocess.run(["magick", *rows, "-append", str(OUT / f"{stage}-sheet.png")], check=False)

        # One undo step: the whole turn goes, the button is as designed again.
        session.call("history_undo", {"board": board})
        after_undo = session.call("composition_list", {"board": board})["compositions"]
        design = session.call("design_read", {"board": board, "depth": 0})
        top_names = sorted(node["name"] for node in design["nodes"])
        result = {
            "setup_calls": setup_calls,
            "turn_calls": turn_calls,
            "turn": session.calls[setup_calls:setup_calls + turn_calls],
            "on_button": on_button,
            "content": content,
            "button_layer_paths_after": button_layer_paths,
            "instances_play": plays,
            "is_static_design_before": statics,
            "differing_pixels_before_vs_after": off,
            "differing_pixels_between_middles": distinct_pairs,
            "differing_pixels_hover_end_vs_intro_end": hover_end_vs_intro_end,
            "precompose_answer": [(view["frame"], view["name"]) for view in precomposed["compositions"]],
            "after_undo": {"compositions": after_undo, "top_level_nodes": top_names},
            "server": session.version,
        }
        (OUT / "result.json").write_text(json.dumps(result, indent=2))
        print(json.dumps(result, indent=2))
        print(session.report())
        checks = {
            f"turn ≤ {MAX_CALLS} calls (the button not counted)": turn_calls <= MAX_CALLS,
            "0 ids in the turn (names only)": not any(names_by_id(args) for args in turn_arguments),
            "Intro, Hover and Outro on the one frame, Intro the default": on_button == [
                ("Intro", 600.0, True), ("Hover", 200.0, False), ("Outro", 400.0, False)],
            "each composition renders on its own (9 pictures, their middles all differ)":
                len(before_frames) == 9 and all(count > 0 for count in distinct_pairs.values()),
            "Intro and Outro start or end off the design, Hover ends away from it":
                (statics["Intro"][0], statics["Intro"][-1], statics["Outro"][0], statics["Outro"][-1],
                 statics["Hover"][-1]) == (False, True, True, False, False) and hover_end_vs_intro_end > 0,
            "Content holds a namesake of each composition": content == [
                ("Intro", 600.0), ("Hover", 200.0), ("Outro", 400.0)],
            "the label and icon tracks left the button; its instance plays each namesake":
                all(path in ("Button", "Button/Content") for path in button_layer_paths)
                and all(plays[name] == [("Button/Content", name)] for name in NAMES),
            "the precomposed button looks the same (0 pixels off at 3 instants of each)":
                len(off) == 9 and all(count == 0 for count in off.values()),
            "one undo takes the whole turn out": after_undo == [] and top_names == ["Button"],
        }
        for name, is_met in checks.items():
            print(("PASS " if is_met else "FAIL ") + name)
        return 0 if all(checks.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
