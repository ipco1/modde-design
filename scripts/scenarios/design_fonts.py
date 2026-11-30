"""DA10 · Fonts travel with the project: a screen in Playfair Display (Google Fonts) and a font installed on this
computer renders the same after the project folder is copied somewhere else.

    cargo build -p fc-mcp && python3 scripts/scenarios/design_fonts.py

The agent's job (counted): find an installed family that isn't on Google Fonts (`font_search`), make a design
space, build a card whose title and body are in Playfair Display and whose caption is in the installed family
(`design_apply` names the families, nothing else), and render it. Then the user copies the project folder (not a
call), and a fresh server, offline and with an empty font cache, renders the same card again.

Targets (docs/scenarios/DA10-fonts.md): ≤ 6 calls; both families copied into the copied project's `assets/`; the
two renders identical; 0 problems (no missing font) in the copy; renders saved under target/scenarios/DA10/.
"""

import json
import os
import shutil
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from mcp_session import REPO, Session  # noqa: E402

PROJECT = Path("/tmp/fc-da10")
COPY = Path("/tmp/fc-da10-copy")
OUT = REPO / "target" / "scenarios" / "DA10"
GOOGLE_FAMILY = "Playfair Display"
# The installed family the caption uses: this one when the machine has it, else the first installed family
# that isn't on Google Fonts.
PREFERRED_INSTALLED = "DejaVu Serif"


def card(board, installed_family):
    text = lambda name, value, size, weight, family, **extra: {  # noqa: E731
        "type": "text", "name": name, "text": value, "font_size": size, "font_weight": weight,
        "font_family": family, "color": "#2B1D3A", **extra}
    # ponytail: the copy and colours are made up for the scenario (Halloween content, not chrome).
    return {"board": board, "ops": [{"op": "insert", "node": {
        "type": "frame", "key": "card", "name": "Tour card", "width": 560, "layout": "vertical",
        "padding": [40, 44], "gap": 14, "fill": "#F3EBDD", "radius": 16, "children": [
            text("Title", "Night tours of the manor", 44, 700, GOOGLE_FAMILY, letter_spacing=-0.5),
            text("Body", "Candlelit walks through the rooms nobody sleeps in.", 20, 400, GOOGLE_FAMILY,
                 width="fill"),
            text("Caption", "Every Friday from dusk · 12 guests a night", 14, 400, installed_family)]}}]}


def pick_installed(session):
    found = session.call("font_search", {"section": "installed", "limit": 200})
    candidates = [family for family in found["families"] if not family["on_google_fonts"]]
    for family in candidates:
        if family["family"] == PREFERRED_INSTALLED:
            return family["family"]
    if not candidates:
        raise SystemExit("no installed family that isn't on Google Fonts")
    return candidates[0]["family"]


def project_fonts(root):
    workspace = json.loads((root / "workspace.json").read_text())
    fonts = []
    for board in workspace["boards"].values():
        fonts.extend((board.get("project") or {}).get("fonts", []))
    return fonts


def main():
    for folder in (PROJECT, COPY):
        shutil.rmtree(folder, ignore_errors=True)
    OUT.mkdir(parents=True, exist_ok=True)
    failures = []
    with Session(PROJECT) as session:
        project = session.call("project_create", {"name": "Hollow Manor"})["boards"][0]
        setup = len(session.calls)
        installed = pick_installed(session)
        space = session.call("board_create", {"parent": project, "name": "Screens", "kind": "Design"})["boards"][0]
        started = time.monotonic()
        applied = session.call("design_apply", card(space, installed))
        apply_seconds = time.monotonic() - started
        node = applied["names"]["card"]
        first = session.call("design_render", {"board": space, "items": [node], "save_to": str(OUT / "1-original.png")})
        print(f"installed family: {installed}; design_apply took {apply_seconds:.1f} s")
        print("fonts:", json.dumps(applied.get("fonts", {})))
        original_calls = len(session.calls) - setup
        print(session.report())

    # The user copies the project folder; nothing of this computer's font cache goes with it.
    shutil.copytree(PROJECT, COPY, ignore=shutil.ignore_patterns(".lock", ".frankencanvas.sock"))
    empty_cache = tempfile.mkdtemp(prefix="fc-da10-cache-")
    os.environ["XDG_CACHE_HOME"] = empty_cache
    with Session(COPY) as session:
        second = session.call("design_render", {"board": space, "items": [node], "save_to": str(OUT / "2-copy.png")})
        copy_calls = len(session.calls)
        print(session.report())
    shutil.rmtree(empty_cache, ignore_errors=True)

    calls = original_calls + copy_calls
    fonts = {font["family"]: font for font in project_fonts(COPY)}
    for family in (GOOGLE_FAMILY, installed):
        faces = fonts.get(family, {}).get("faces", [])
        missing_files = [face["asset"] for face in faces if not (COPY / "assets" / face["asset"]).is_file()]
        if not faces:
            failures.append(f"{family}: the copied project carries no faces")
        if missing_files:
            failures.append(f"{family}: faces without a file {missing_files}")
        print(f"{family}: {len(faces)} faces carried "
              f"({', '.join(str(face['weight']) + ('i' if face.get('is_italic') else '') for face in faces)})")
    same = (OUT / "1-original.png").read_bytes() == (OUT / "2-copy.png").read_bytes()
    print(f"DA10: {calls} calls, renders identical: {same}, problems in the copy: {second['problem_count']}")
    for problem in second["problems"][:10]:
        print("  ", problem)
    if calls > 6:
        failures.append(f"{calls} calls (> 6)")
    if not same:
        failures.append("the copy renders differently")
    if first["problem_count"] or second["problem_count"]:
        failures.append(f"problems: {first['problem_count']} original, {second['problem_count']} copy")
    print("renders:", OUT / "1-original.png", OUT / "2-copy.png")
    if failures:
        print("FAILED:")
        for failure in failures:
            print("  ", failure)
        sys.exit(1)
    print("DA10 passed")


if __name__ == "__main__":
    main()
