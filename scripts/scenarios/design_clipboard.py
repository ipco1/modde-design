"""T5: reuse a badge on two screens and transfer appearance without changing copy."""

import base64
import os
from pathlib import Path
import struct
from tempfile import TemporaryDirectory

from mcp_session import Session, ToolError


def insert(node):
    return {"op": "insert", "node": node}


def fixture(session, board):
    session.call("variables_set", {"board": board, "variables": [{"name": "accent", "value": "#264CB2"}]})
    badge = {"type": "frame", "key": "badge", "width": 184, "height": 64, "fill": "#E7EFFF",
             "children": [{"type": "text", "key": "label", "text": "Ready", "x": 16, "y": 16,
                           "font_size": 24, "font_weight": 700, "color": "$accent"}]}
    first = {"type": "frame", "key": "first", "x": 320, "width": 240, "height": 180, "children": [
        {"type": "rect", "key": "placeholder", "x": 24, "y": 24, "width": 32, "height": 24},
        {"type": "text", "key": "target", "text": "Keep these words", "x": 24, "y": 110,
         "font_size": 13, "width": 180, "height": 48},
    ]}
    second = {"type": "frame", "key": "second", "x": 640, "width": 240, "height": 180}
    ids = session.call("design_apply", {"board": board, "ops": list(map(insert, [badge, first, second]))})["names"]
    session.call("paint_update", {"board": board, "item": ids["label"],
                                  "effects": [{"kind": {"type": "layer_blur", "radius": 1.0}}]})
    return ids


def read(session, board):
    return {item["id"]: item for item in session.call("board_read", {"board": board, "compact": False})["items"]}


def run(session):
    project = session.call("project_create", {"name": "Clipboard rehearsal"})["boards"][0]
    board = session.call("board_create", {"parent": project, "name": "Screens", "kind": "Design"})["boards"][0]
    ids = fixture(session, board)
    before = read(session, board)
    clip = session.call("items_copy", {"board": board, "items": [ids["badge"]]})
    assert len(clip["items"]) == 2, clip
    args = {"board": board, "source_board": board, "clip": clip}
    frames = {"type": "into_frames", "frames": [ids["first"], ids["second"]]}
    copies = session.call("items_design_paste", {**args, "placement": frames})["items"]
    assert len(copies) == len(set(copies)) == 4, copies
    session.call("items_lock", {"board": board, "items": [ids["second"]], "is_locked": True})
    try:
        session.call("items_design_paste", {**args, "placement": frames})
    except ToolError as error:
        assert "locked" in str(error), error
    else:
        raise AssertionError("paste into two frames accepted a locked destination")
    session.call("items_design_paste", {**args, "placement": {"type": "replace", "items": [ids["placeholder"]]}})
    properties = session.call("items_copy_properties", {"board": board, "item": ids["label"]})
    session.call("items_paste_properties", {"board": board, "items": [ids["target"]], "properties": properties})
    after = read(session, board)
    assert len(after) - len(before) == 5, "four multi-paste items and one new replacement child"
    for (badge, label), frame in zip(zip(copies[::2], copies[1::2]), frames["frames"]):
        assert after[badge]["frame"] == frame and after[label]["frame"] == badge
    placeholder = ids["placeholder"]
    assert after[placeholder]["frame"] == before[placeholder]["frame"]
    assert after[placeholder]["transform"]["pos"] == before[placeholder]["transform"]["pos"]
    assert "Frame" in after[placeholder]["kind"]
    target = after[ids["target"]]
    source = after[ids["label"]]
    assert target["kind"]["Text"]["text"] == "Keep these words"
    assert target["kind"]["Text"]["font_size"] == source["kind"]["Text"]["font_size"]
    assert target["typeface"] == source["typeface"]
    assert target["style"]["text_color"] == source["style"]["text_color"]
    assert target["tokens"]["color"] == "accent"
    assert target["paint"]["effects"] == source["paint"]["effects"]
    png = session.call("design_render", {"board": board, "items": [copies[0]]})
    image = base64.b64decode(session.images[-1][1])
    assert image[:8] == b"\x89PNG\r\n\x1a\n"
    assert struct.unpack_from(">II", image, 16) == (184, 64) == (png["width"], png["height"])
    assert len(session.calls) <= 16, session.report()
    print(session.report())
    print("4 unique copies, 2 correct parents, 1 atomic refusal, 1 preserved ID, 1 token, 1 effect, PNG 184 x 64")
    if output := os.environ.get("FC_CLIPBOARD_SCENARIO_PNG"):
        Path(output).write_bytes(image)


if __name__ == "__main__":
    with TemporaryDirectory(prefix="fc-design-clipboard-") as directory, Session(project=directory) as session:
        run(session)
