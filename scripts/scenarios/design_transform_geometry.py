"""DA-T3: wrap a free design fragment, then fit its frame after an edit."""

import tempfile

from design_customers import new_design_space
from mcp_session import Session, TARGET

MAX_CALLS = 5
TOLERANCE = 0.01


def close(actual, expected):
    assert len(actual) == len(expected)
    assert all(abs(a - b) <= TOLERANCE for a, b in zip(actual, expected)), (actual, expected)


def box(node):
    return tuple(node[key] for key in ("x", "y", "width", "height"))


def world_corner(node, parent):
    return node["x"] + parent["x"], node["y"] + parent["y"]


def main():
    with tempfile.TemporaryDirectory(prefix="fc-da-t3-") as project, Session(project) as session:
        board = new_design_space(session, "Fragment")

        def apply(*ops):
            return session.call("design_apply", {"board": board, "ops": ops})

        def read(root):
            result = session.call("design_read", {"board": board, "ids": [root], "problems": False})
            return {node["id"]: node for node in result["nodes"]}

        initial = apply(
            {"op": "insert", "node": {"type": "rect", "key": "left", "x": -40, "y": 20,
                                      "width": 40, "height": 20, "fill": "#F25B02"}},
            {"op": "insert", "node": {"type": "ellipse", "key": "right", "x": 60, "y": 36,
                                      "width": 30, "height": 30, "fill": "#18181B"}},
        )
        left, right = (initial["names"][key] for key in ("left", "right"))
        start = len(session.calls)
        wrapped = apply({"op": "frame_selection", "nodes": [right, left], "key": "fragment"})
        root = wrapped["names"]["fragment"]
        nodes = read(root)
        frame = nodes[root]
        assert frame["children"] == [left, right]
        close(box(frame), (-40, 20, 130, 46))
        close(world_corner(nodes[left], frame), (-40, 20))
        close(world_corner(nodes[right], frame), (60, 36))

        apply({"op": "update", "node": left, "x": 48, "y": 4}, {"op": "fit_frame", "node": root})
        nodes = read(root)
        frame = nodes[root]
        assert frame["children"] == [left, right]
        assert nodes[left]["parent"] == nodes[right]["parent"] == root
        close(box(frame), (8, 24, 82, 42))
        close(world_corner(nodes[left], frame), (8, 24))
        close(world_corner(nodes[right], frame), (60, 36))

        result = session.call("design_render", {"board": board, "items": [root], "scale": 1})
        assert (result["width"], result["height"]) == (82, 42), result
        calls = len(session.calls) - start
        assert calls <= MAX_CALLS, session.report()
        assert session.images, "design_render did not return an image"
        print(f"{session.version}: {calls} calls; bounds 130x46 -> 82x42; both world positions and stack verified.")

        apply({"op": "ungroup_frame", "node": root})
        page = session.call("design_read", {"board": board, "problems": False})
        siblings = [node for node in page["nodes"] if node["id"] in (left, right, root)]
        assert [node["id"] for node in siblings] == [left, right], siblings
        assert all(node.get("parent") is None for node in siblings), siblings
        close(box(siblings[0]), (8, 24, 40, 20))
        close(box(siblings[1]), (60, 36, 30, 30))
        assert len(session.calls) - start == calls + 2
        print("2 more calls: frame removed; both roots kept their bounds and stack.")
        print(*session.save_images(TARGET / "scenarios" / "DA-T3"), sep="\n")


if __name__ == "__main__":
    main()
