"""T2 follow-up: reorder, duplicate, resize and delete within explicit smart selections."""

import argparse
from pathlib import Path
from tempfile import TemporaryDirectory

from mcp_session import Session, ToolError

MAX_CALLS = 39
SIZE = 40
GAP = 16


def fixture():
    # ponytail: Fixed product-card fixtures make the independent position assertions reproducible.
    cases = {
        "row": (24, 24, None),
        "column": (24, 112, 1),
        "grid": (160, 112, 2),
    }

    def card(key, x=0, y=0, fill="#7DD3FC"):
        return {"type": "rect", "key": key, "name": key, "x": x, "y": y,
                "width": SIZE, "height": SIZE, "fill": fill}

    children = [
        card(f"{case}_{index}", x + index % (columns or 4) * (SIZE + GAP),
             y + index // (columns or 4) * (SIZE + GAP))
        for case, (x, y, columns) in cases.items() for index in range(4)
    ]
    children += [
        card("locked", 376, 24, "#64748B"),
        card("nonmatching", 432, 24, "#FCA5A5"),
        {"type": "frame", "key": "auto", "x": 160, "y": 320, "width": 160, "height": 56,
         "layout": "horizontal", "gap": GAP, "children": [card("auto_a"), card("auto_b")]},
    ]
    return [{"op": "insert", "node": {"type": "frame", "key": "catalogue", "width": 496, "height": 392,
                                     "fill": "#FFFFFF", "children": children}}], cases


def run(session, output):
    project = session.call("project_create", {"name": "Free card runs"})["boards"][0]
    board = session.call("board_create", {"parent": project, "name": "Catalogue", "kind": "Design"})["boards"][0]
    ops, cases = fixture()
    ids = session.call("design_apply", {"board": board, "ops": ops})["names"]
    session.call("items_lock", {"board": board, "items": [ids["locked"]], "is_locked": True})

    def read():
        return {node["id"]: node for node in session.call(
            "design_read", {"board": board, "fields": ["layout"], "problems": False},
        )["nodes"]}

    def tidy(items, **change):
        return session.call("arrange_tidy", {"board": board, "items": items, **change})

    def edit(items, operation, item, **size):
        return tidy(items, edit={"op": operation, "item": item, **size})

    def positions(nodes, order, origin, columns, sizes):
        columns = columns or len(order)
        widths = [max(width for width, _ in sizes[column::columns])
                  for column in range(min(columns, len(sizes)))]
        heights = [max(height for _, height in sizes[row:row+columns])
                   for row in range(0, len(sizes), columns)]
        for i, (item, (width, height)) in enumerate(zip(order, sizes, strict=True)):
            node = nodes[item]
            row, column = divmod(i, columns)
            expected = (origin[0] + sum(widths[:column]) + column * GAP,
                        origin[1] + sum(heights[:row]) + row * GAP, width, height)
            measured = (node["x"], node["y"], node["width"], node["height"])
            assert measured == expected, (item, measured, expected)

    def refuses(message, items, item):
        try:
            edit(items, "duplicate", item)
        except ToolError as error:
            assert message in str(error), error
        else:
            raise AssertionError(f"smart edit accepted {message}")

    baseline = read()
    row_a, row_b = ids["row_0"], ids["row_1"]
    session.call("history_checkpoint", {})
    session.call("design_apply", {"board": board, "ops": [{"op": "update", "node": row_a, "width": 56}]})
    ordinary = read()
    assert ordinary[row_a]["width"] == 56 and ordinary[row_b] == baseline[row_b]
    session.call("history_undo", {})
    refuses("locked", [row_a, row_b, ids["locked"]], row_a)
    refuses("auto layout", [ids["auto_a"], ids["auto_b"]], ids["auto_a"])

    for case, (x, y, columns) in cases.items():
        a, b, c, d = (ids[f"{case}_{i}"] for i in range(4))
        selected = [a, b, c, d]
        tidy(selected, reorder={"item": d, "before": a})
        positions(read(), [d, a, b, c], (x, y), columns, [(SIZE, SIZE)] * 4)
        copy, = edit(selected, "duplicate", d)["items"]
        selected.append(copy)
        positions(read(), [d, copy, a, b, c], (x, y), columns, [(SIZE, SIZE)] * 5)
        edit(selected, "resize", copy, width=64, height=64)
        positions(read(), [d, copy, a, b, c], (x, y), columns, [(40, 40), (64, 64), *([(40, 40)] * 3)])
        if case == "grid":
            session.call("history_checkpoint", {})
        edit(selected, "delete", d)
        final = read()
        assert d not in final
        positions(final, [copy, a, b, c], (x, y), columns, [(64, 64), *([(40, 40)] * 3)])
        assert final[ids["locked"]] == baseline[ids["locked"]]
        assert final[ids["nonmatching"]] == baseline[ids["nonmatching"]]
        frame = ids["catalogue"]
        assert {k: v for k, v in final[frame].items() if k != "children"} == {
            k: v for k, v in baseline[frame].items() if k != "children"
        }
        assert final[frame]["layout"]["layout"] == "none"
        assert all(final[ids[key]] == baseline[ids[key]] for key in ("auto", "auto_a", "auto_b"))
        if case == "grid":
            session.call("history_undo", {})
            positions(read(), [d, copy, a, b, c], (x, y), columns, [(40, 40), (64, 64), *([(40, 40)] * 3)])

    session.call("design_render", {"board": board, "items": [ids["catalogue"]]})
    assert len(session.images) == 1
    assert len(session.calls) <= MAX_CALLS
    if output:
        session.save_images(output)
    print(session.report())
    print("Row, column, 2-column grid: 16-unit track gaps and exact order after all four operations; "
          "locked and auto layout refused; ordinary resize left its neighbour in place; grid delete undone; one render.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, help="directory for the rendered PNG")
    args = parser.parse_args()
    with TemporaryDirectory(prefix="fc-smart-reflow-") as project:
        with Session(project=project) as session:
            run(session, args.output)
