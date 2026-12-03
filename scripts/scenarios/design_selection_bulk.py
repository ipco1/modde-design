"""T2: find matching product cards, edit them and their labels atomically, and render."""

import argparse
from pathlib import Path
from tempfile import TemporaryDirectory

from mcp_session import Session, ToolError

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

    start = len(session.calls)
    axes = [
        ("small", "default"), ("large", "active"), ("small", "hover"),
        ("large", "hover"), ("small", "pressed"),
    ]
    variants = [{"type": "component", "key": f"{size}_{state}", "variant": {"size": size, "state": state}}
                for size, state in axes]
    ids = session.call("design_apply", {"board": board, "ops": [
        {"op": "insert", "node": {"type": "component_set", "key": "button", "children": variants}},
        {"op": "insert", "node": {"type": "instance", "key": "small_instance", "component": "@small_default"}},
        {"op": "insert", "node": {"type": "instance", "key": "large_instance", "component": "@large_active"}},
    ]})["names"]
    instances = [ids["small_instance"], ids["large_instance"]]

    def set_state(state):
        return {"board": board, "ops": [{"op": "instance_set", "node": item, "variant": {"state": state}}
                                      for item in instances]}

    def mains():
        nodes = session.call("design_read", {"board": board, "ids": instances, "problems": False})["nodes"]
        return {node["id"]: node["component"]["main"] for node in nodes if node["id"] in instances}

    session.call("design_apply", set_state("hover"))
    expected = dict(zip(instances, (ids["small_hover"], ids["large_hover"])))
    assert mains() == expected
    try:
        session.call("design_apply", set_state("pressed"))
    except ToolError as error:
        assert "no variant" in str(error), error
    else:
        raise AssertionError("A missing Large/Pressed variant must refuse the batch")
    assert mains() == expected
    assert len(session.calls) - start == 5
    print("5 variant calls: 2 State changes, both Size axes preserved, unavailable combination refused atomically.")


def page_matching(session):
    project = session.call("project_create", {"name": "Page matching"})["boards"][0]
    board = session.call("board_create", {"parent": project, "name": "Gallery", "kind": "Design"})["boards"][0]
    start = len(session.calls)

    def artboard(key, x, badge_x=10):
        return {
            "type": "frame", "key": key, "x": x, "width": 100, "height": 80,
            "children": [
                {"type": "rect", "key": f"{key}_badge", "x": badge_x, "y": 12, "width": 24, "height": 18},
                {"type": "text", "key": f"{key}_label", "x": 40, "y": 12, "text": "Trial"},
            ],
        }

    nodes = [artboard("a", 0), artboard("b", 200), artboard("offset", 400, 11),
             {"type": "frame", "visible": False, "children": [artboard("hidden", 600)]}]
    ids = session.call("design_apply", {
        "board": board, "ops": [{"op": "insert", "node": node} for node in nodes],
    })["names"]

    def matches(key):
        return set(session.call("design_selection_find", {
            "board": board, "items": [ids[key]], "rule": "matching_page_objects",
        })["items"])

    assert matches("a") == {ids["a"], ids["b"]}
    assert matches("a_badge") == {ids[key] for key in ["a_badge", "b_badge", "offset_badge"]}
    assert len(session.calls) - start == 3
    print(f"3 page matching calls on {session.version}: 2 artboard matches and 3 equivalent leaf layers.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, help="directory for the rendered PNG")
    parser.add_argument("--page-matching", action="store_true", help="run the page matching fixture")
    args = parser.parse_args()
    with TemporaryDirectory(prefix="fc-t2-") as project:
        with Session(project=project) as session:
            if args.page_matching:
                page_matching(session)
            else:
                run(session, args.output)
