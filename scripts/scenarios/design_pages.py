"""DA11: organize screens and local components across design pages."""

import os
from pathlib import Path
from tempfile import TemporaryDirectory

from mcp_session import Session


def build(session, board, name, kind="frame"):
    return session.call("design_apply", {
        "board": board,
        "ops": [{"op": "insert", "node": {
            "type": kind, "key": "root", "name": name, "width": 320, "height": 180, "fill": "#F25B02",
        }}],
    })["names"]["root"]


def check_geometry(session, board):
    start = len(session.calls)
    # ponytail: fixed fixture bounds keep this geometry check separate from the position-free page workflow.
    ids = session.call("design_apply", {"board": board, "ops": [
        {"op": "insert", "node": {"type": "section", "key": "section", "x": 400, "y": 0,
                                  "width": 100, "height": 75, "children": [
                                      {"type": "frame", "key": "artboard", "x": 40, "y": 20,
                                       "width": 30, "height": 40, "fill": "#F25B02"},
                                  ]}},
        {"op": "insert", "node": {"type": "slice", "key": "slice", "x": 450, "y": 30,
                                  "width": 20, "height": 15}},
    ]})["names"]
    session.call("place_scale", {"board": board, "items": [ids["artboard"]], "scale": 2,
                                 "anchor": {"x": 440, "y": 20}})
    tree = session.call("design_read", {"board": board, "problems": False})
    nodes = {node["id"]: node for node in tree["nodes"]}
    assert nodes[ids["section"]]["type"] == "section"
    assert nodes[ids["slice"]]["type"] == "slice"
    artboard = nodes[ids["artboard"]]
    assert artboard["parent"] == ids["section"]
    assert (artboard["x"], artboard["y"], artboard["width"], artboard["height"]) == (40, 20, 60, 80)
    export = session.call("export_svg", {"board": board, "items": [ids["section"]]})
    assert (export["width"], export["height"]) == (60, 80)
    cropped = session.call("design_render", {"board": board, "items": [ids["slice"]]})
    assert (cropped["width"], cropped["height"]) == (20, 15)
    assert len(session.images) == 2
    assert len(session.calls) - start <= 5
    print("5 geometry calls: artboard 30 × 40 → 60 × 80 at fixed top left; section export and 20 × 15 slice passed.")


def main():
    with TemporaryDirectory(prefix="fc-design-pages-") as project:
        with Session(project=project) as session:
            root = session.call("project_create", {"name": "Recipe app"})["boards"][0]
            space = session.call("board_create", {"parent": root, "name": "Design", "kind": "Design"})["boards"][0]
            screen = build(session, space, "Home")
            page = session.call("design_page_create", {"board": space, "name": "Components"})["boards"][0]
            build(session, page, "Button", kind="component")
            session.call("design_page_rename", {"board": space, "name": "Screens"})
            session.call("design_page_set_separator", {"board": page, "separator_before": True})
            session.call("design_page_move", {"board": page, "before": space})
            count = len(session.calls)
            assert not session.uses_coordinates()

        with Session(project=project) as session:
            pages = session.call("design_pages_read", {"board": page})["pages"]
            assert [(row["board"], row["name"]) for row in pages] == [(page, "Components"), (space, "Screens")]
            assert [row.get("separator_before", False) for row in pages] == [True, False]
            for board, name, kind in [(space, "Home", "frame"), (page, "Button", "component")]:
                result = session.call("design_read", {"board": board, "depth": 0, "problems": False})
                assert [(node["name"], node["type"]) for node in result["nodes"]] == [(name, kind)]
            output = os.environ.get("FC_SCENARIO_OUTPUT")
            render = {"board": space, "items": [screen]}
            if output:
                render["save_to"] = str(Path(output).resolve())
            session.call("design_render", render)
            assert len(session.images) == 1
            count += len(session.calls)
            assert count <= 12 and not session.uses_coordinates()
            print(f"{count} calls on {session.version}; 2 isolated pages, 1 separator, 0 coordinates, 1 screen PNG")
            check_geometry(session, page)


if __name__ == "__main__":
    main()
