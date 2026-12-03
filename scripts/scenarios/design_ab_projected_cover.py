"""MCP acceptance fixture for B13.1–B13.3; see docs/scenarios/design-ab-projected-cover.md."""

import math
import struct
import tempfile
import zlib

from mcp_session import REPO, Session

OUT = REPO / "target" / "scenarios" / "projection-depth"
# ponytail: unrelated high-contrast fills for unambiguous pixel assertions, not document defaults.
LEFT = (235, 64, 112, 255)
RIGHT = (36, 159, 214, 255)


def read_rgba(path):
    """Decode the scenario PNG without requiring a Python imaging package."""
    data = path.read_bytes()
    assert data[:8] == b"\x89PNG\r\n\x1a\n"
    width, height, depth, color, _, _, interlace = struct.unpack_from(">IIBBBBB", data, 16)
    assert (depth, color, interlace) == (8, 6, 0)
    chunks = []
    offset = 8
    while offset < len(data):
        size, kind = struct.unpack_from(">I4s", data, offset)
        if kind == b"IDAT":
            chunks.append(data[offset + 8:offset + 8 + size])
        offset += size + 12
    raw = zlib.decompress(b"".join(chunks))
    stride = width * 4
    rows = [bytearray(stride)]
    for row in range(height):
        start = row * (stride + 1)
        mode = raw[start]
        assert mode <= 4
        line = bytearray(raw[start + 1:start + 1 + stride])
        for column in range(stride):
            left = line[column - 4] if column >= 4 else 0
            above = rows[-1][column]
            corner = rows[-1][column - 4] if column >= 4 else 0
            estimate = left + above - corner
            paeth = min((left, above, corner), key=lambda value: abs(value - estimate))
            line[column] = (line[column] + (0, left, above, (left + above) // 2, paeth)[mode]) & 255
        rows.append(line)
    assert (width, height) == (640, 480)
    return lambda x, y: tuple(rows[y + 1][4 * x:4 * x + 4])


def plane(key, fill):
    return {"type": "rect", "key": key, "x": 20, "y": 30, "width": 300, "height": 220, "fill": fill}


def update(item, **props):
    return {"op": "update", "node": item, **props}


def check_corners(pixel, distance, angles, half_width=150):
    corners = []
    for angle in map(math.radians, angles):
        for x in (-half_width, half_width):
            factor = distance / (distance + x * math.sin(angle))
            world_x = 320 + x * math.cos(angle) * factor
            for y in (-110, 110):
                world_y = 240 + y * factor
                corners.append((world_x, world_y))
    worst_error = 0.0
    for side in (-1, 1):
        for vertical in (-1, 1):
            x, y = max(corners, key=lambda point: side * point[0] + vertical * point[1])
            sample_row = int(y - 2 * vertical)
            columns = (column for column in range(640) if pixel(column, sample_row)[3])
            column = (min if side < 0 else max)(columns)
            rows = (row for row in range(480) if pixel(column, row)[3])
            row = (min if vertical < 0 else max)(rows)
            # Compare the visible boundary of the raster, not the center of the outermost pixel.
            actual_x = column + (side > 0)
            actual_y = row + (vertical > 0)
            error = math.hypot(actual_x - x, actual_y - y)
            assert error <= 1, (x, y, actual_x, actual_y, error)
            worst_error = max(worst_error, error)
    return worst_error


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    project_dir = tempfile.mkdtemp(prefix="project-", dir=OUT)
    with Session(project_dir) as session:
        project = session.call("project_create", {"name": "Projected cover"})["boards"][0]
        board = session.call("board_create", {"parent": project, "name": "Cover", "kind": "Design"})["boards"][0]
        setup = len(session.calls)

        def apply(*ops):
            return session.call("design_apply", {"board": board, "ops": ops})

        ids = apply({"op": "insert", "node": {
            "type": "frame", "key": "cover", "name": "Cover", "x": 0, "y": 0,
            "width": 640, "height": 480, "fill": "none", "clip": True,
            "children": [{"type": "frame", "key": "context", "name": "Cover group", "x": 150, "y": 100,
                          "width": 340, "height": 280, "fill": "none", "clip": False,
                          "children": [plane("left", "#eb4070"), plane("right", "#249fd6")]}],
        }})["names"]
        cover, context, left, right = (ids[key] for key in ("cover", "context", "left", "right"))

        def render(name):
            path = OUT / f"{name}.png"
            result = session.call("design_render", {"board": board, "items": [cover], "save_to": str(path)})
            assert not result["skipped"], result
            return path

        baseline = render("1-flat-baseline")
        apply(update(context, projection={"distance": 800, "nested": "preserve"}),
              update(left, projection={"rotation_y_deg": 38}),
              update(right, projection={"rotation_y_deg": -38}))
        preserved = read_rgba(render("2-preserve-800"))
        for y in (165, 215, 260, 310):
            assert preserved(248, y) == LEFT, (248, y, preserved(248, y))
            assert preserved(392, y) == RIGHT, (392, y, preserved(392, y))
        preserve_error = check_corners(preserved, 800, (-38, 38))

        apply(update(context, projection={"distance": 600, "rotation_y_deg": 13, "nested": "preserve"}))
        rotated = read_rgba(render("3-preserve-600-parent-13"))
        rotated_error = check_corners(rotated, 600, (51, -25))
        apply(update(context, projection={"distance": 600, "rotation_y_deg": 13, "nested": "flatten"}))
        flattened = read_rgba(render("4-flatten-600-parent-13"))
        flatten_error = check_corners(flattened, 600, (13,), half_width=150 * math.cos(math.radians(38)))
        assert flattened(248, 215) == LEFT and flattened(392, 215) == RIGHT
        assert len(session.calls) - setup <= 8, session.report()
        print(session.report())
        worst_error = max(preserve_error, rotated_error, flatten_error)
        print(f"8 depth samples; 12 corner landmarks (max error {worst_error:.3f} px); 3 transparent projection PNGs")
        print(f"Baseline: {baseline}")
        print(f"Project: {project_dir}")


if __name__ == "__main__":
    main()
