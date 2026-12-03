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


def main():
    with TemporaryDirectory(prefix="fc-design-pages-") as project:
        with Session(project=project) as session:
            root = session.call("project_create", {"name": "Recipe app"})["boards"][0]
            space = session.call("board_create", {"parent": root, "name": "Design", "kind": "Design"})["boards"][0]
            screen = build(session, space, "Home")
            page = session.call("design_page_create", {"board": space, "name": "Components"})["boards"][0]
            build(session, page, "Button", kind="component")
            session.call("design_page_rename", {"board": space, "name": "Screens"})
            session.call("design_page_move", {"board": page, "before": space})
            count = len(session.calls)
            assert not session.uses_coordinates()

        with Session(project=project) as session:
            pages = session.call("design_pages_read", {"board": page})["pages"]
            assert [(row["board"], row["name"]) for row in pages] == [(page, "Components"), (space, "Screens")]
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
            print(f"{count} calls on {session.version}; 2 isolated pages, 0 coordinates, 1 screen PNG")


if __name__ == "__main__":
    main()
