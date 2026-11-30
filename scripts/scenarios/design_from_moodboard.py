"""DA7 · Design from the mood board: a Draft board's colours, images and fonts become the variables and the image
nodes of a screen in a design space.

    cargo build -p fc-mcp && python3 scripts/scenarios/design_from_moodboard.py

Setup (not counted, it is the user's mood board): a Draft board with five swatches, four pictures from the demo
project and a font card. The agent's job (counted): read the board (`moodboard_read`), make a design space, turn
the palette into variables (raw colours plus three roles that alias them) and the font into a string variable, build
a landing page whose gallery shows the board's pictures by asset reference, then render and check.

Targets (docs/scenarios/DA7-design-from-the-mood-board.md): ≤ 6 calls, every image node by asset reference (an
asset of the mood board, no copy), `design_check` 0, the render saved under target/scenarios/DA7/ and looked at.
"""

import shutil
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from mcp_session import REPO, Session  # noqa: E402

PROJECT = Path("/tmp/fc-da7")
OUT = REPO / "target" / "scenarios" / "DA7"
# The demo board's pictures, in the main checkout (read only; media_import copies them).
DEMO_ASSETS = Path("/home/longrun/.t3/projects/kiroween1/app/assets")
PICTURES = ["0464555d782448f9a6ad16b0ce78921c.jpg", "0a0753c66ce571bb87255c8e2a0cafa6.jpg",
            "0bf93a1fd8784ee5c253de71469413bd.jpg", "178f61ac85f761e3839f87d63ea096a3.jpg"]
# ponytail: a Halloween palette made up for the scenario (the content, not the chrome).
SWATCHES = [("Night plum", "#2B1D3A"), ("Candle", "#E8C07D"), ("Bone", "#F3EBDD"), ("Ember", "#C2410C"),
            ("Moss", "#3F5A3A")]
GALLERY_HEIGHT = 220


def luminance(hex_color):
    channels = [int(hex_color[index:index + 2], 16) / 255 for index in (1, 3, 5)]
    linear = [value / 12.92 if value <= 0.03928 else ((value + 0.055) / 1.055) ** 2.4 for value in channels]
    return 0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]


def roles(colors):
    """The agent's reading of the palette: the darkest is the page, the lightest the text, the brightest of the
    rest the accent."""
    by_light = sorted(colors, key=lambda color: luminance(color["hex"]))
    page, text = by_light[0], by_light[-1]
    rest = by_light[1:-1]
    accent = max(rest, key=lambda color: luminance(color["hex"]))
    return {"page": page["token"], "text": text["token"], "accent": accent["token"]}


def landing(board, images):
    gallery = [{"type": "image", "name": f"Picture {index + 1}", "asset": image["asset"],
                # The card's aspect ratio at the gallery's height.
                "width": round(GALLERY_HEIGHT * image["width"] / image["height"]), "height": GALLERY_HEIGHT}
               for index, image in enumerate(images)]
    text = lambda value, size, weight, color="$text", **extra: {  # noqa: E731
        "type": "text", "text": value, "font_size": size, "font_weight": weight, "font_family": "$font-display",
        "color": color, **extra}
    return {"board": board, "ops": [{"op": "insert", "node": {
        "type": "frame", "key": "page", "name": "Haunted Manor tours", "width": 1280, "layout": "vertical",
        "gap": 56, "padding": [32, 64, 64, 64], "fill": "$page", "children": [
            {"type": "frame", "name": "Header", "fill": "none", "width": "fill", "layout": "horizontal",
             "align": "center", "justify": "space_between", "children": [
                 text("Hollow Manor", 18, 600),
                 {"type": "frame", "name": "Nav", "fill": "none", "layout": "horizontal", "gap": 28,
                  "children": [text(label, 14, 400) for label in ("Tours", "Stories", "Visit")]}]},
            {"type": "frame", "name": "Hero", "fill": "none", "width": "fill", "layout": "vertical", "gap": 20,
             "children": [
                 text("Night tours of the manor", 56, 600, letter_spacing=-1.5),
                 text("Candlelit walks through the rooms nobody sleeps in. Every Friday from dusk.", 18, 400,
                      width=640),
                 {"type": "frame", "name": "Book", "layout": "horizontal", "padding": [12, 22], "radius": 999,
                  "fill": "$accent", "children": [text("Book a night", 15, 600, "$page")]}]},
            # Rows that wrap at the page's width, so any number of pictures fits.
            {"type": "frame", "key": "gallery", "name": "Gallery", "fill": "none", "layout": "wrap",
             "width": "fill", "gap": 16, "children": gallery}]}}]}


def main():
    shutil.rmtree(PROJECT, ignore_errors=True)
    OUT.mkdir(parents=True, exist_ok=True)
    failures = []
    with Session(PROJECT) as session:
        project = session.call("project_create", {"name": "Hollow Manor"})["boards"][0]
        board = session.call("board_create", {"parent": project, "name": "Mood board"})["boards"][0]
        files = [{"path": str(DEMO_ASSETS / name)} for name in PICTURES]
        session.call("media_import", {"board": board, "files": files})
        session.call("swatch_create", {"board": board, "colors": [{"hex": hex_color, "name": name}
                                                                  for name, hex_color in SWATCHES]})
        font = session.call("project_font_create", {"project": board, "family": "Inter", "weights": [400, 600]})
        session.call("item_create", {"board": board, "kind": {"Font": {"font": font["fonts"][0]}}})
        setup = len(session.calls)

        mood = session.call("moodboard_read", {"board": board})
        space = session.call("board_create", {"parent": project, "name": "Site", "kind": "Design"})["boards"][0]
        picked = roles(mood["colors"])
        variables = [{"name": color["token"], "value": color["hex"]} for color in mood["colors"]]
        variables += [{"name": role, "value": f"${token}"} for role, token in picked.items()]
        variables.append({"name": "font-display", "value": mood["fonts"][0]["family"], "kind": "string"})
        session.call("variables_set", {"board": space, "variables": variables})
        page = session.call("design_apply", landing(space, mood["images"]))
        render = session.call("design_render", {"board": space, "items": [page["names"]["page"]],
                                                "save_to": str(OUT / "1-landing.png")})
        calls = len(session.calls) - setup
        print(f"read {len(mood['colors'])} colours, {len(mood['images'])} images, {len(mood['fonts'])} fonts; "
              f"roles {picked}")
        print(f"DA7: {calls} calls, {render['problem_count']} problems")
        for problem in render["problems"][:10]:
            print("  ", problem)

        tree = session.call("design_read", {"board": space, "fields": ["style", "text"]})
        session.calls.pop()  # the script's own check
        board_assets = {image["asset"] for image in mood["images"]}
        image_nodes = [node for node in tree["nodes"] if node["type"] == "image"]
        used = {node["style"].get("asset") for node in image_nodes}
        if len(image_nodes) != len(mood["images"]) or not used <= board_assets:
            failures.append(f"image nodes {len(image_nodes)} using {used}, mood board has {board_assets}")
        families = {node["text"]["font_family"] for node in tree["nodes"] if "text" in node}
        if families != {mood["fonts"][0]["family"]}:
            failures.append(f"text families {families}")
        if calls > 6:
            failures.append(f"{calls} calls (> 6)")
        if render["problem_count"]:
            failures.append(f"design_check: {render['problem_count']} problems")
        print(session.report())
        print("render:", OUT / "1-landing.png")
    if failures:
        print("FAILED:")
        for failure in failures:
            print("  ", failure)
        sys.exit(1)
    print("DA7 passed")


if __name__ == "__main__":
    main()
