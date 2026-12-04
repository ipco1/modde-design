"""Scenario MA3, scripted (Draft MCP), and the two diagrams of DR16.5.8: an agent turns a paragraph into a board of
walls, notes, a to-do and a kanban, then draws a mind map and a flow chart, each in one call.

Targets, decided before running:
  - MA3, a board from a paragraph: at most 6 calls from the fresh project to the finished board, the render included;
    one `items_create` makes every card; no coordinate sent by hand; the whole turn is one undo step;
  - the mind map (16 notes, 15 arrows): at most 3 calls; every arrow goes from a note to one in the next column to the
    right, every parent sits between its first and last child, nothing overlaps;
  - the flow chart (7 notes, 7 labelled arrows, one of them a loop back): at most 3 calls; every arrow goes down the
    page except the loop back, nothing overlaps;
  - the agent looks at each board (`board_render`) before it answers.

Usage: `python scripts/scenarios/draft_board_from_idea.py` after building fc-mcp (pass the binary in `FC_MCP`). It makes
no request to the web and uses a throwaway project folder under /tmp. Renders go under `target/scenarios/MA3/`.
"""

import shutil
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from mcp_session import Session  # noqa: E402

REPO = Path(__file__).resolve().parents[2]
PROJECT = "/tmp/fc-ma3"

# ponytail: the idea, the mind map's branches and the flow chart's steps are invented sample data for this scenario.
IDEA = (
    "A one-day shoot of a horror short in a lighthouse: a crew of five. Three scenes (the arrival, the lamp room, the "
    "storm). Props: a lantern, a logbook, a fog machine. Risks: weather and the landowner's permit. Plan it as "
    "prep, shoot and wrap."
)


def box(item):
    position, size = item["transform"]["pos"], item["transform"]["size"]
    return (
        position["x"] - size["x"] / 2,
        position["y"] - size["y"] / 2,
        position["x"] + size["x"] / 2,
        position["y"] + size["y"] / 2,
    )


def overlapping(items):
    """Pairs of items (not inside a wall) that share area."""
    boxes = [(item["id"], box(item)) for item in items if item["parent"] is None]
    found = []
    for index, (first, a) in enumerate(boxes):
        for second, b in boxes[index + 1 :]:
            if a[0] < b[2] and a[2] > b[0] and a[1] < b[3] and a[3] > b[1]:
                found.append((first, second))
    return found


def note(key, text):
    return {"key": key, "kind": {"Note": {"text": text}}}


def board_from_the_idea(session, project):
    before = len(session.calls)
    wall = lambda key, title: {"key": key, "kind": {"Wall": {"title": title}}}  # noqa: E731
    in_wall = lambda key, text: {"kind": {"Note": {"text": text}}, "wall": key}  # noqa: E731
    items = [
        note("assumptions", "Assumptions: shoot day is a Saturday in March; the crew is five; the permit is not yet signed."),
        wall("scenes", "Scenes"),
        in_wall("scenes", "1. The arrival: the keeper's boat comes in at dusk."),
        in_wall("scenes", "2. The lamp room: the lantern is lit and something answers."),
        in_wall("scenes", "3. The storm: the tower in black water, one light."),
        wall("props", "Props"),
        in_wall("props", "Brass lantern, working."),
        in_wall("props", "The keeper's logbook, 1924."),
        in_wall("props", "Fog machine and fluid."),
        wall("risks", "Risks"),
        in_wall("risks", "Weather: a storm window of two hours at most."),
        in_wall("risks", "The landowner's permit must be signed first."),
        {
            "kind": {
                "Todo": {
                    "title": "Before the shoot day",
                    "tasks": [{"text": "Sign the permit"}, {"text": "Rent the fog machine"}, {"text": "Check the tide table"}],
                }
            },
            "wall": "risks",
        },
        {
            "kind": {
                "Kanban": {
                    "title": "Plan",
                    "columns": [{"name": "Prep"}, {"name": "Shoot"}, {"name": "Wrap"}],
                    "tickets": [
                        {"column": 0, "title": "Scout the lighthouse"},
                        {"column": 0, "title": "Sign the permit"},
                        {"column": 1, "title": "Arrival and lamp room"},
                        {"column": 1, "title": "The storm, if the weather allows"},
                        {"column": 2, "title": "Back up the cards and return the props"},
                    ],
                }
            }
        },
    ]
    layout = {"shape": "grid", "columns": 3, "gap": 32}
    session.call("workspace_tree", {})
    created = session.call("items_create", {"board": project, "items": items, "layout": layout, "idempotency_key": "ma3"})
    session.call("board_render", {"board": project, "max_side": 1000})
    session.call("history_checkpoint", {})
    return session.calls[before:], created


def diagram(session, parent, name, items, links, layout):
    """A board of its own, and the one call that fills it. Returns the board id and the calls the diagram took."""
    board = session.call("board_create", {"parent": parent, "name": name})["boards"][0]
    session.call("history_checkpoint", {})
    before = len(session.calls)
    made = session.call("items_create", {"board": board, "items": items, "links": links, "layout": layout})
    session.call("board_render", {"board": board, "max_side": 1000})
    session.call("history_checkpoint", {})
    return board, made, len(session.calls) - before


def main():
    started = time.time()
    with Session(project=PROJECT, fresh=True, allow_stale=True) as session:
        project = session.call("project_create", {"name": "Lighthouse shoot"})["boards"][0]
        session.call("history_checkpoint", {})

        # ---- MA3
        print("idea:", IDEA[:90], "...")
        job_calls, created = board_from_the_idea(session, project)
        view = session.call("board_read", {"board": project})
        kinds = [next(iter(item["kind"])) if isinstance(item["kind"], dict) else item["kind"] for item in view["items"]]
        print(f"MA3: {len(job_calls)} calls ({', '.join(job_calls)}), {len(view['items'])} cards: {sorted(set(kinds))}")
        print("     skipped:", created.get("skipped", "nothing"), "| overlaps:", overlapping(view["items"]))
        assert len(job_calls) <= 6, f"{len(job_calls)} calls"
        assert not created.get("skipped"), created["skipped"]
        assert {"Note", "Wall", "Todo", "Kanban"} <= set(kinds), kinds
        assert not overlapping(view["items"]), overlapping(view["items"])
        session.call("history_undo", {})
        assert session.call("board_read", {"board": project})["items"] == [], "one undo leaves cards behind"
        session.call("history_redo", {})
        assert len(session.call("board_read", {"board": project})["items"]) == len(view["items"]), "redo lost cards"

        # ---- the mind map
        branches = {
            "Story": ["The arrival", "The lamp room", "The storm"],
            "Look": ["Fog", "Brass and flame", "Salt and rust"],
            "Sound": ["The bell", "Waves", "Silence"],
            "People": ["The keeper", "The surveyor"],
        }
        nodes = [note("centre", "Lighthouse horror short")]
        arrows = []
        for branch, leaves in branches.items():
            nodes.append(note(branch, branch))
            arrows.append({"from": "centre", "to": branch})
            for leaf in leaves:
                nodes.append(note(f"{branch}/{leaf}", leaf))
                arrows.append({"from": branch, "to": f"{branch}/{leaf}"})
        tree = {"shape": "tree", "center": "centre"}
        board, made, map_calls = diagram(session, project, "Mind map", nodes, arrows, tree)
        mind_map = session.call("board_read", {"board": board})
        by_id = {item["id"]: item for item in mind_map["items"]}
        names = {value: key for key, value in made["names"].items()}
        problems = []
        for link in mind_map["links"]:
            parent, child = by_id[link["from"]["item"]], by_id[link["to"]["item"]]
            if not child["transform"]["pos"]["x"] > parent["transform"]["pos"]["x"]:
                problems.append(f"{names[child['id']]} is not right of {names[parent['id']]}")
        for parent_key, leaves in branches.items():
            ys = [by_id[made["names"][f"{parent_key}/{leaf}"]]["transform"]["pos"]["y"] for leaf in leaves]
            parent_y = by_id[made["names"][parent_key]]["transform"]["pos"]["y"]
            if not min(ys) <= parent_y <= max(ys):
                problems.append(f"{parent_key} is not between its children")
        print(f"mind map: {map_calls} calls, {len(mind_map['items'])} notes, {len(mind_map['links'])} arrows, problems: {problems}")
        assert map_calls <= 3 and not made.get("skipped") and len(mind_map["links"]) == len(arrows)
        assert not problems and not overlapping(mind_map["items"]), (problems, overlapping(mind_map["items"]))

        # ---- the flow chart
        steps = {
            "brief": "Brief arrives",
            "scout": "Scout the location",
            "permit": "Is the permit signed?",
            "pick": "Pick another location",
            "shoot": "Shoot day",
            "cut": "Rough cut",
            "review": "Review with the director",
        }
        flow_nodes = [note(key, text) for key, text in steps.items()]
        flow_arrows = [
            {"from": "brief", "to": "scout"},
            {"from": "scout", "to": "permit"},
            {"from": "permit", "to": "shoot", "label": "yes"},
            {"from": "permit", "to": "pick", "label": "no"},
            {"from": "pick", "to": "scout", "label": "try again"},
            {"from": "shoot", "to": "cut"},
            {"from": "cut", "to": "review"},
        ]
        board, made, flow_calls = diagram(session, project, "Flow chart", flow_nodes, flow_arrows, {"shape": "flow"})
        chart = session.call("board_read", {"board": board})
        by_id = {item["id"]: item for item in chart["items"]}
        names = {value: key for key, value in made["names"].items()}
        going_up = []
        for link in chart["links"]:
            origin, target = by_id[link["from"]["item"]], by_id[link["to"]["item"]]
            if not target["transform"]["pos"]["y"] > origin["transform"]["pos"]["y"]:
                going_up.append(f"{names[origin['id']]} -> {names[target['id']]}")
        labels = sorted(link["label"] for link in chart["links"] if link["label"])
        print(f"flow chart: {flow_calls} calls, {len(chart['items'])} notes, arrows going up: {going_up}, labels: {labels}")
        assert flow_calls <= 3 and not made.get("skipped") and len(chart["links"]) == len(flow_arrows)
        assert going_up == ["pick -> scout"], going_up
        assert labels == ["no", "try again", "yes"], labels
        assert not overlapping(chart["items"]), overlapping(chart["items"])

        assert not session.uses_coordinates(), "a coordinate was sent by hand"
        saved = session.save_images(REPO / "target" / "scenarios" / "MA3")
        print(f"renders looked at: {len(saved)} ({saved[0] if saved else 'none'})")
        assert len(saved) == 3, "the agent must look at each board"
    shutil.rmtree(PROJECT, ignore_errors=True)
    print(f"scenario MA3 and the diagrams (scripted) passed in {time.time() - started:.1f} s")


if __name__ == "__main__":
    main()
