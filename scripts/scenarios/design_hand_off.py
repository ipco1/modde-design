"""DA6 · Hand-off: DA1's *Customers* screen exported as SVG and as HTML + CSS (and Tailwind) that look like the
render.

    cargo build -p fc-mcp
    python3 scripts/scenarios/design_hand_off.py

DA1 is built first in a session that isn't counted. The counted session renders the screen (`design_render`),
exports the SVG (`export_svg`) and the code (`design_export_code` with a hand-off folder). Then headless Chromium
(an independent renderer) draws the SVG and the HTML page at 1440 × 1024, and each is compared pixel by pixel with
the render.

Targets (docs/scenarios/DA6-hand-off.md): ≤ 4 calls; SVG in Chromium vs render and HTML in Chromium vs render each
below the thresholds of differing pixels (a pixel differs when a channel is off by more than 48 of 255); the
renders looked at.
"""

import json
import shutil
import struct
import subprocess
import sys
import zlib
from pathlib import Path

import numpy

sys.path.insert(0, str(Path(__file__).resolve().parent))
from design_customers import build_customers, new_design_space  # noqa: E402
from mcp_session import REPO, Session  # noqa: E402

OUT = REPO / "target" / "scenarios" / "DA6"
PROJECT = "/tmp/fc-da6"
MAX_CALLS = 4
CHANNEL_TOLERANCE = 48
# Shares of pixels allowed to differ. Text is drawn by two engines (resvg and Skia with hinting), so glyph edges
# differ; layout errors move whole blocks and show up as several percent.
MAX_SVG_DIFF = 0.02
MAX_HTML_DIFF = 0.04


def read_png(path):
    """An 8-bit RGB or RGBA PNG (no interlace) as an H × W × 3 uint8 array."""
    data = Path(path).read_bytes()
    assert data[:8] == b"\x89PNG\r\n\x1a\n", f"{path} is not a PNG"
    position = 8
    chunks = []
    width = height = color_type = None
    while position < len(data):
        length, kind = struct.unpack(">I4s", data[position:position + 8])
        body = data[position + 8:position + 8 + length]
        if kind == b"IHDR":
            width, height, depth, color_type, _, _, interlace = struct.unpack(">IIBBBBB", body)
            assert depth == 8 and interlace == 0 and color_type in (2, 6), f"unsupported PNG {path}"
        elif kind == b"IDAT":
            chunks.append(body)
        position += 12 + length
    channels = 4 if color_type == 6 else 3
    raw = zlib.decompress(b"".join(chunks))
    stride = width * channels
    rows = numpy.zeros((height, stride), dtype=numpy.int32)
    previous = numpy.zeros(stride, dtype=numpy.int32)
    for y in range(height):
        start = y * (stride + 1)
        kind = raw[start]
        line = numpy.frombuffer(raw[start + 1:start + 1 + stride], dtype=numpy.uint8).astype(numpy.int32)
        if kind == 0:
            current = line
        elif kind == 2:
            current = (line + previous) & 0xFF
        else:
            current = numpy.zeros(stride, dtype=numpy.int32)
            for x in range(stride):
                left = current[x - channels] if x >= channels else 0
                up = previous[x]
                corner = previous[x - channels] if x >= channels else 0
                if kind == 1:
                    predictor = left
                elif kind == 3:
                    predictor = (left + up) // 2
                else:
                    estimate = left + up - corner
                    distances = (abs(estimate - left), abs(estimate - up), abs(estimate - corner))
                    predictor = (left, up, corner)[distances.index(min(distances))]
                current[x] = (line[x] + predictor) & 0xFF
        rows[y] = current
        previous = current
    pixels = rows.reshape(height, width, channels).astype(numpy.uint8)
    if channels == 4:
        # Over white, as a page shows it.
        alpha = pixels[:, :, 3:4].astype(numpy.float32) / 255.0
        pixels = (pixels[:, :, :3] * alpha + 255.0 * (1.0 - alpha)).round().astype(numpy.uint8)
    return pixels


def difference(first, second):
    """The share of pixels that differ, and a picture of where (red over a faded first image)."""
    height = min(first.shape[0], second.shape[0])
    width = min(first.shape[1], second.shape[1])
    a = first[:height, :width].astype(numpy.int32)
    b = second[:height, :width].astype(numpy.int32)
    differs = (numpy.abs(a - b) > CHANNEL_TOLERANCE).any(axis=2)
    share = float(differs.mean())
    picture = (a * 0.3 + 178).astype(numpy.uint8)
    picture[differs] = (220, 38, 38)
    return share, picture


def write_png(path, pixels):
    height, width, _ = pixels.shape
    raw = b"".join(b"\x00" + pixels[y].tobytes() for y in range(height))

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body) & 0xFFFFFFFF)

    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    Path(path).write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(raw, 6))
                           + chunk(b"IEND", b""))


def chromium():
    for name in ("chromium", "chromium-browser", "google-chrome", "google-chrome-stable"):
        found = shutil.which(name)
        if found:
            return found
    return None


def screenshot(browser, page, png, width, height):
    """Headless Chromium's picture of `page` at `width` × `height` CSS pixels, scale 1."""
    command = [browser, "--headless", "--disable-gpu", "--hide-scrollbars", "--allow-file-access-from-files",
               "--force-device-scale-factor=1", "--run-all-compositor-stages-before-draw",
               "--virtual-time-budget=5000", f"--window-size={width},{height}", f"--screenshot={png}",
               page.as_uri()]
    subprocess.run(command, check=True, capture_output=True, timeout=180)


def svg_page(folder, svg):
    """A page that shows the SVG inline at its size, with the hand-off's fonts (an <img> SVG can't load fonts)."""
    css = (folder / "styles.css").read_text()
    faces = "\n".join(line for line in css.splitlines() if line.startswith("@font-face"))
    page = folder / "svg.html"
    page.write_text(f"<!doctype html><html><head><meta charset=\"utf-8\"><style>{faces}\nbody{{margin:0}}"
                    f"svg{{display:block}}</style></head><body>{svg}</body></html>")
    return page


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    with Session(project=PROJECT, fresh=True) as setup:
        board = new_design_space(setup, "Store admin")
        root = build_customers(setup, board)
    folder = OUT / "customers"
    shutil.rmtree(folder, ignore_errors=True)
    render_png = OUT / "render.png"
    with Session(project=PROJECT) as session:
        session.call("design_render", {"board": board, "items": [root], "scale": 1, "save_to": str(render_png)})
        svg = session.call("export_svg", {"board": board, "items": [root]})
        code = session.call("design_export_code", {"board": board, "item": root, "save_to": str(folder)})
        calls = len(session.calls)
        version = session.version
        report = session.report()
    (OUT / "customers.svg").write_text(svg["svg"])
    width, height = round(code["width"]), round(code["height"])
    result = {"calls": calls, "size": [width, height], "notes": code["notes"], "server": version,
              "files": sorted(str(path.relative_to(folder)) for path in folder.rglob("*") if path.is_file())}
    browser = chromium()
    checks = {f"calls ≤ {MAX_CALLS}": calls <= MAX_CALLS, "hand-off folder written": "index.html" in result["files"]}
    if browser is None:
        result["browser"] = "no Chromium installed: the pages were not compared"
        checks["compared in a browser"] = False
    else:
        render = read_png(render_png)
        html_png = OUT / "html-chromium.png"
        screenshot(browser, folder / "index.html", html_png, width, height)
        svg_png = OUT / "svg-chromium.png"
        screenshot(browser, svg_page(folder, svg["svg"]), svg_png, width, height)
        svg_share, svg_picture = difference(render, read_png(svg_png))
        html_share, html_picture = difference(render, read_png(html_png))
        write_png(OUT / "diff-svg.png", svg_picture)
        write_png(OUT / "diff-html.png", html_picture)
        result.update({"svg_diff": round(svg_share, 4), "html_diff": round(html_share, 4)})
        checks[f"SVG in Chromium = render (≤ {MAX_SVG_DIFF:.0%} pixels differ)"] = svg_share <= MAX_SVG_DIFF
        checks[f"HTML in Chromium = render (≤ {MAX_HTML_DIFF:.0%} pixels differ)"] = html_share <= MAX_HTML_DIFF
    (OUT / "result.json").write_text(json.dumps(result, indent=2))
    print(json.dumps(result, indent=2))
    print(report)
    for name, is_met in checks.items():
        print(("PASS " if is_met else "FAIL ") + name)
    return 0 if all(checks.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
