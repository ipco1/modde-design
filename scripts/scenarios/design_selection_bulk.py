"""T2: find matching product cards, edit them and their labels atomically, and render."""

import argparse
from pathlib import Path
from tempfile import TemporaryDirectory

from mcp_session import Session

MAX_CALLS = 19


def fixture():
    cards = [
        {"type": "rect", "key": key, "x": x, "y": y, "width": 100, "height": 56,
         "fill": fill, "stroke": "#111827", "visible": visible}
        for key, x, y, fill, visible in [
            ("card_a", 24, 24, "#CBD5E1", True),
            ("card_b", 184, 24, "#CBD5E1", True),
            ("control", 344, 24, "#E2E8F0", True),
            ("hidden", 48, 80, "#CBD5E1", False),
        ]
    ]
    for key, text, x in [("label_a", "Silver", 30), ("label_b", "Gold", 190)]:
        cards.append({"type": "text", "key": key, "x": x, "y": 42, "text": text,
                      "font_size": 14, "color": "#111827"})
    # ponytail: a separate pair of sample swatches exercises spacing without moving the test catalogue.
    return [
        {"op": "insert", "node": {"type": "frame", "key": "catalogue", "width": 480, "height": 112,
                                  "fill": "#FFFFFF", "children": cards}},
        {"op": "insert", "node": {"type": "frame", "key": "other", "x": 500, "width": 180, "height": 112,
                                  "children": [
                                      {"type": "rect", "key": "unrelated", "x": 24, "y": 24,
                                       "width": 100, "height": 56, "fill": "#CBD5E1", "stroke": "#111827"},
                                      {"type": "rect", "key": "swatch_a", "x": 24, "y": 80,
                                       "width": 24, "height": 20, "fill": "#7DD3FC"},
                                      {"type": "rect", "key": "swatch_b", "x": 100, "y": 86,
                                       "width": 24, "height": 20, "fill": "#1D4ED8"},
                                  ]}},
    ]


def run(session, output):
    project = session.call("project_create", {"name": "Product catalogue"})["boards"][0]
    board = session.call("board_create", {"parent": project, "name": "Catalogue", "kind": "Design"})["boards"][0]
    ids = session.call("design_apply", {"board": board, "ops": fixture()})["names"]

    def select(rule, keys):
        return session.call("design_selection_find", {
            "board": board, "rule": rule, "items": [ids[key] for key in keys],
        })["items"]

    cards = select("same_fill", ["card_a"])
    assert cards == [ids["card_a"], ids["card_b"]], cards
    assert select("same_stroke", ["card_a"]) == [*cards, ids["control"]]
    assert select("matching_objects", ["card_a"]) == cards
    labels = select("same_font", ["label_a"])
    assert labels == [ids["label_a"], ids["label_b"]], labels
    assert select("invert", ["card_a", "card_b"]) == [ids["control"], *labels]
    smart = session.call("arrange_smart_read", {"board": board, "items": cards})
    assert smart["smart"] == {"order": cards, "gap": 60}

    swatches = [ids["swatch_a"], ids["swatch_b"]]
    arrangement = {"board": board, "items": swatches}
    session.call("arrange_tidy", arrangement)
    assert session.call("arrange_smart_read", arrangement)["smart"] == {"order": swatches, "gap": 16}
    session.call("arrange_tidy", {**arrangement, "gap": 8})

    def update(nodes, **props):
        session.call("design_apply", {"board": board, "ops": [
            {"op": "update", "node": item, **props} for item in nodes
        ]})

    def read():
        tree = session.call("design_read", {"board": board, "fields": ["style", "text"], "problems": False})
        return {node["id"]: node for node in tree["nodes"]}

    update(cards, width=128, fill="#7DD3FC", stroke="#1D4ED8")
    session.call("history_checkpoint", {})
    update(labels, text="Available", font_size=16)
    edited = read()
    assert all(edited[item]["text"]["text"] == "Available" for item in labels)
    assert all(edited[item]["text"]["font_size"] == 16 for item in labels)
    session.call("history_undo", {})
    restored = read()
    assert [restored[item]["text"]["text"] for item in labels] == ["Silver", "Gold"]
    assert all(restored[item]["text"]["font_size"] == 14 for item in labels)
    assert [(restored[item]["x"], restored[item]["y"]) for item in swatches] == [(24, 80), (56, 80)]
    for item in cards:
        assert restored[item]["width"] == 128
        assert restored[item]["style"]["fill"].lower() == "#7dd3fc"
        assert restored[item]["style"]["stroke"].lower() == "#1d4ed8"
    for key in ("control", "hidden", "unrelated"):
        assert restored[ids[key]]["width"] == 100
        assert restored[ids[key]]["style"]["stroke"].lower() == "#111827"
    session.call("design_render", {"board": board, "items": [ids["catalogue"]]})
    assert len(session.images) == 1
    if output is not None:
        session.save_images(output)
    assert len(session.calls) <= MAX_CALLS
    print(session.report())
    print("2 same-fill/appearance, 3 same-stroke, 2 same-font, 3 inverted, smart gaps 60 and 16 → 8, "
          "2 labels restored, 1 render.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, help="directory for the rendered PNG")
    args = parser.parse_args()
    with TemporaryDirectory(prefix="fc-t2-") as project:
        with Session(project=project) as session:
            run(session, args.output)
