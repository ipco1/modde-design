"""MOA3 · Edit someone else's animation by name: MOA1's entrance on DA1's *Customers* screen gets slower cards
(1.5×), ease-in-out on them, and a 0.5 s hold at the end. The agent knows only names ("Customers", "Summary/*").

    nice -n 19 cargo build -p fc-mcp -j 4
    python3 scripts/scenarios/motion_edit_by_name.py

Targets (docs/scenarios/MOA3-edit-an-animation-by-name.md): ≤ 5 calls for the turn with `timeline_read` before and
after (the DA1 build and MOA1's animation not counted), 0 ids and 0 computed times sent, every card 750 ms long,
every card segment `ease_in_out`, the sidebar untouched, the composition 2500 ms, the 2500 ms frame equal to the
static design, one undo step. Renders under `target/scenarios/MOA3/`.
"""

import base64
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from customers_screen import build  # noqa: E402
from mcp_session import REPO, Session  # noqa: E402
from motion_customers import ENTRANCE, differing_pixels  # noqa: E402

OUT = REPO / "target" / "scenarios" / "MOA3"
PROJECT = "/tmp/fc-moa3"
MAX_CALLS = 5
TIMES_MS = [0, 750, 1500, 2500]
# Fields that would carry a time the agent computed (a key's time, a range, a new length).
TIME_FIELDS = ("time_ms", "start_ms", "end_ms", "by_ms", "at_ms", "duration_ms", "anchor")

# The agent's edit, as it writes it: names, a factor and a length to add; no id, no key time.
EDIT = [
    {"op": "keys_scale", "composition": "Customers", "nodes": ["Summary/*"], "factor": 1.5},
    {"op": "keys_interpolation_set", "nodes": ["Summary/*"], "easing": "ease_in_out"},
    {"op": "composition_update", "extend_ms": 500},
]


def layers_by_name(timeline):
    return {layer["name"]: layer for layer in timeline["compositions"][0]["layers"]}


def card_segments(layer):
    """The easing of every segment of a layer (each key but the last names the segment that starts at it)."""
    return [key.get("easing") for track in layer["tracks"] for key in track["keys"][:-1]]


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    with Session(PROJECT, fresh=True) as session:
        # Setup, not counted: DA1's screen and MOA1's entrance, made by someone else.
        project = session.call("project_create", {"name": "Northwind"})["boards"][0]
        board = session.call("board_create", {"parent": project, "name": "Screens", "kind": "Design"})["boards"][0]
        names = build(session, board)
        session.call("motion_apply", {"board": board, "ops": ENTRANCE})
        static = session.call("design_render", {"board": board, "items": [names["screen"]],
                                                "save_to": str(OUT / "customers-static.png")})
        session.call("history_checkpoint", {})
        setup_calls = len(session.calls)
        arguments_before = len(session.arguments)

        # The agent's turn.
        before = session.call("timeline_read", {"board": board, "composition": "Customers", "nodes": ["Summary/*"]})
        applied = session.call("motion_apply", {"board": board, "ops": EDIT})
        looked = session.call("composition_frame_render", {
            "board": board, "composition": "Customers", "time_ms": TIMES_MS, "save_to": str(OUT / "customers.png")})
        after = session.call("timeline_read", {"board": board, "composition": "Customers"})
        session.call("history_checkpoint", {})
        turn_calls = len(session.calls) - setup_calls
        turn_arguments = session.arguments[arguments_before:]

        # Checks after the turn (not part of it).
        sidebar_edited = session.call("timeline_read", {"board": board, "nodes": ["@sidebar"]})
        session.call("history_undo", {})
        undone = session.call("timeline_read", {"board": board, "include_keys": False})
        sidebar_undone = session.call("timeline_read", {"board": board, "nodes": ["@sidebar"]})
        session.call("history_redo", {})
        redone = session.call("composition_list", {"board": board})

        design_png = next(base64.b64decode(data) for tool, data, _ in session.images if tool == "design_render")
        images = [base64.b64decode(data) for tool, data, _ in session.images if tool == "composition_frame_render"]
        diff_end = differing_pixels(images[-1], design_png)
        cards_before = [layer for layer in before["compositions"][0]["layers"]]
        cards_after = [layer for name, layer in layers_by_name(after).items() if name != "Sidebar"]
        sidebar_after = layers_by_name(after)["Sidebar"]
        undone_cards = [layer for layer in undone["compositions"][0]["layers"] if layer["name"] != "Sidebar"]

        def sends_ids_or_times(value, key=None):
            if isinstance(value, dict):
                return any(sends_ids_or_times(inner, name) for name, inner in value.items())
            if isinstance(value, list):
                return any(sends_ids_or_times(inner, key) for inner in value)
            is_id = key in ("composition", "nodes", "frame") and isinstance(value, int)
            is_time = key in TIME_FIELDS
            return is_id or is_time

        edit_arguments = [arguments for name, arguments in zip(session.calls[setup_calls:], turn_arguments)
                          if name == "motion_apply"]
        result = {
            "setup_calls": setup_calls,
            "turn_calls": turn_calls,
            "turn": session.calls[setup_calls:setup_calls + turn_calls],
            "cards_before": [(layer["name"], layer["start_ms"], layer["end_ms"]) for layer in cards_before],
            "cards_after": [(layer["name"], layer["start_ms"], layer["end_ms"]) for layer in cards_after],
            "card_easings_after": sorted({easing for layer in cards_after for easing in card_segments(layer)}),
            "duration_ms": [before["compositions"][0]["duration_ms"], after["compositions"][0]["duration_ms"]],
            "frames": [{key: frame[key] for key in ("time_ms", "frame", "is_static_design")}
                       for frame in looked["frames"]],
            "pixels_differing_at_2500ms": diff_end,
            "answer_of_the_edit": [(layer["name"], layer["start_ms"], layer["end_ms"])
                                   for layer in applied["compositions"][0]["layers"]],
            "undone_cards": [(layer["name"], layer["start_ms"], layer["end_ms"]) for layer in undone_cards],
            "duration_after_undo": undone["compositions"][0]["duration_ms"],
            "duration_after_redo": redone["compositions"][0]["duration_ms"],
            "renders": [frame["saved_to"] for frame in looked["frames"]] + [static["saved_to"]],
            "server": session.version,
        }
        (OUT / "result.json").write_text(json.dumps(result, indent=2))
        print(json.dumps(result, indent=2))
        print(session.report())
        durations = [round(layer["end_ms"] - layer["start_ms"], 2) for layer in cards_after]
        starts = [layer["start_ms"] for layer in cards_after]
        checks = {
            f"turn ≤ {MAX_CALLS} calls, timeline_read before and after":
                turn_calls <= MAX_CALLS and result["turn"][0] == "timeline_read" and "timeline_read" in result["turn"][2:],
            "0 ids and 0 computed times in the edit": not any(sends_ids_or_times(args) for args in edit_arguments),
            "every card 750 ms (1.5 × 500)": len(cards_after) == 4 and durations == [750.0] * 4,
            "the strip stretched as one (starts 150 ms apart)": starts == [300.0, 450.0, 600.0, 750.0],
            "every card segment ease_in_out": result["card_easings_after"] == ["ease_in_out"],
            "the sidebar untouched": sidebar_edited["compositions"][0]["layers"]
            == sidebar_undone["compositions"][0]["layers"]
            and (sidebar_after["start_ms"], sidebar_after["end_ms"]) == (0.0, 500.0),
            "composition 2000 → 2500 ms": result["duration_ms"] == [2000.0, 2500.0],
            "the 2500 ms frame is the static design": diff_end == 0 and looked["frames"][-1]["is_static_design"],
            "looked at 0, 750, 1500 and 2500 ms": [frame["time_ms"] for frame in looked["frames"]] == TIMES_MS
            and len(images) == len(TIMES_MS),
            "one undo step for the turn": result["duration_after_undo"] == 2000.0
            and [round(layer["end_ms"] - layer["start_ms"]) for layer in undone_cards] == [500] * 4
            and result["duration_after_redo"] == 2500.0,
        }
        for name, is_met in checks.items():
            print(("PASS " if is_met else "FAIL ") + name)
        return 0 if all(checks.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
