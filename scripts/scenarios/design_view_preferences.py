"""T4: replace release copy in one design batch without touching locked text."""

import argparse
from pathlib import Path
from tempfile import TemporaryDirectory

from mcp_session import Session


ORIGINAL = {
    "Title": "Preview",
    "Details": "Preview / Preview",
    "Reference": "Preview",
    "Other": "preview",
}


def labels(session, board):
    tree = session.call("design_read", {"board": board, "fields": ["text"], "problems": False})
    return {node["name"]: node["text"]["text"] for node in tree["nodes"] if "text" in node}


def run(session, output):
    project = session.call("project_create", {"name": "Release copy"})["boards"][0]
    board = session.call("board_create", {"parent": project, "name": "Release", "kind": "Design"})["boards"][0]
    created = session.call("design_apply", {"board": board, "ops": [{"op": "insert", "node": {
        "type": "frame", "key": "release", "name": "Release", "width": 320, "height": 180,
        "layout": "vertical", "gap": 8, "padding": 12,
        "children": [
            {"type": "text", "key": name.lower(), "name": name, "text": text}
            for name, text in ORIGINAL.items()
        ],
    }}]})
    session.call("items_lock", {"board": board, "items": [created["names"]["reference"]], "is_locked": True})
    session.call("history_checkpoint", {})

    before_edit = len(session.calls)
    session.call("design_apply", {"board": board, "ops": [{
        "op": "replace_text", "find": "Preview", "replacement": "Review",
    }]})
    assert len(session.calls) - before_edit == 1
    assert not session.uses_coordinates()
    assert labels(session, board) == {**ORIGINAL, "Title": "Review", "Details": "Review / Review"}
    session.call("design_render", {"board": board, "items": [created["names"]["release"]], "scale": 1})
    images = session.save_images(output)
    assert len(images) == 1, images
    session.call("history_undo", {})
    assert labels(session, board) == ORIGINAL
    print("PASS: 1 edit call, 3 replacements in 2 layers, 2 unchanged layers, 1 undo")
    print(f"Render: {images[0]}")
    print(session.report())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True, help="Directory for the render")
    args = parser.parse_args()
    with TemporaryDirectory(prefix="fc-t4-design-") as project, Session(project=project) as session:
        run(session, args.output)
