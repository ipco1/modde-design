"""Scenario MA1, scripted (Draft MCP): an agent builds a mood board about a 1920s lighthouse horror short from the
image bank, then looks at it and checks it.

Targets, decided before running (from `docs/scenarios/MA1-mood-board-from-kiro.md`):
  - at most 15 calls from the fresh project to the finished board, the render included;
  - at least 12 images, every one credited with an author, a source and a licence, read from the card and not made up;
  - walls laid out in masonry, nothing overlapping, no coordinate sent by hand;
  - the whole turn is one undo step, and redo brings it back;
  - the agent looks at the board (`board_render`) before it answers.

Usage: `python scripts/scenarios/draft_mood_board.py` after building fc-mcp (pass the binary in `FC_MCP`). It needs the
internet (Openverse and the sites its pictures live on) and uses a throwaway project folder under /tmp. The render is
saved under `target/scenarios/MA1/`.
"""

import shutil
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from mcp_session import Session, ToolError  # noqa: E402

REPO = Path(__file__).resolve().parents[2]
PROJECT = "/tmp/fc-ma1"

# One wall per theme: its title, what to look for, and a note about it. Six candidates each, so a picture that can't
# be downloaded doesn't leave the board under twelve.
# ponytail: the brief, the themes and the notes are invented sample data for this scenario, not product content.
THEMES = [
    ("Coast and fog", "lighthouse fog", "Fog that hides the tower until it is on top of you. Grey, wet, no horizon."),
    ("The storm", "storm sea waves night", "The storm is the third act: black water, white spray, one light."),
    ("Lamp room", "lantern candle old light", "The lamp is the only warm colour in the film. Brass, glass, flame."),
]
CANDIDATES_PER_THEME = 6
TARGET_IMAGES = 12
MAX_CALLS = 15


def boxes_overlap(first, second):
    return (
        first["min_x"] < second["max_x"]
        and first["max_x"] > second["min_x"]
        and first["min_y"] < second["max_y"]
        and first["max_y"] > second["min_y"]
    )


def box(item):
    position, size = item["transform"]["pos"], item["transform"]["size"]
    return {
        "min_x": position["x"] - size["x"] / 2,
        "max_x": position["x"] + size["x"] / 2,
        "min_y": position["y"] - size["y"] / 2,
        "max_y": position["y"] + size["y"] / 2,
    }


def main():
    started = time.time()
    with Session(project=PROJECT, fresh=True, allow_stale=True) as session:
        project = session.call("project_create", {"name": "Lighthouse"})["boards"][0]
        session.call("history_checkpoint", {})
        setup_calls = len(session.calls)

        session.call("draft_guide", {})
        walls = []
        for title, query, _note in THEMES:
            try:
                found = session.call("image_bank_search", {"query": query})["images"]
            except ToolError as error:
                raise SystemExit(f"this scenario needs the internet: {error}")
            ids = [image["id"] for image in found[:CANDIDATES_PER_THEME]]
            print(f"{title}: {len(found)} results for '{query}', taking {len(ids)}")
            walls.append((title, ids))

        items = [
            {
                "key": "assumptions",
                "kind": {
                    "Note": {
                        "text": "Assumptions: a 1920s lighthouse on a cold coast; the tone is slow, wet and grey with "
                        "one warm light; the pictures are free to use, with their credits on the cards."
                    }
                },
            }
        ]
        picture_keys = []
        for number, ((title, ids), (_title, _query, note)) in enumerate(zip(walls, THEMES)):
            key = f"wall{number}"
            items.append({"key": key, "kind": {"Wall": {"title": title}}})
            items.append({"kind": {"Note": {"text": note}}, "wall": key})
            for position, image in enumerate(ids):
                picture_keys.append(f"{key}-image{position}")
                items.append({"key": picture_keys[-1], "kind": {"FromImageBank": {"image": image}}, "wall": key})
        items.append({"key": "palette", "kind": {"Wall": {"title": "Palette"}}})
        top_level_keys = ["assumptions", *(f"wall{number}" for number in range(len(THEMES))), "palette"]
        arrangement = {"shape": "masonry", "columns": 2, "gap": 32}
        created = session.call(
            "items_create", {"board": project, "items": items, "layout": arrangement, "idempotency_key": "ma1-board"}
        )
        for part in created.get("skipped", []):
            print("   skipped:", part["index"], part["reason"][:120])
        for note in created.get("notes", []):
            print("   note:", note[:140])

        # The swatches land in a row under the picture, which would be on top of its wall's cards: they go in a wall
        # of their own, and the walls are laid out again because that one grew.
        names = created["names"]
        first_image = next(names[key] for key in picture_keys if key in names)
        swatches = session.call("swatch_palette_from_image", {"board": project, "item": first_image})["items"]
        session.call("wall_insert", {"board": project, "wall": names["palette"], "items": swatches})
        again = {"board": project, "items": [names[key] for key in top_level_keys], **arrangement}
        session.call("arrange_layout", again)
        session.call("board_render", {"board": project, "max_side": 1200})
        session.call("history_checkpoint", {})
        job_calls = len(session.calls) - setup_calls

        # What the agent would read back, outside the count.
        view = session.call("board_read", {"board": project})
        top_level = [item for item in view["items"] if item["parent"] is None]
        pictures = [item for item in view["items"] if "Media" in item["kind"]]
        credited = [
            item
            for item in pictures
            if item.get("origin", {}).get("site") and item["origin"].get("license") and item["origin"].get("author")
        ]
        overlaps = [
            (first["id"], second["id"])
            for index, first in enumerate(top_level)
            for second in top_level[index + 1 :]
            if boxes_overlap(box(first), box(second))
        ]
        walls_made = [item for item in view["items"] if "Wall" in item["kind"]]
        print(f"calls for the job: {job_calls} (target {MAX_CALLS}): {', '.join(session.calls[setup_calls:setup_calls + job_calls])}")
        print(f"pictures: {len(pictures)}, credited with author, source and licence: {len(credited)}")
        print(f"walls: {len(walls_made)}, top-level cards: {len(top_level)}, overlaps: {overlaps}")
        print(f"coordinates sent by hand: {session.uses_coordinates()}")
        first_credit = credited[0]["origin"] if credited else {}
        print(f"first credit: {first_credit}")

        saved = session.save_images(REPO / "target" / "scenarios" / "MA1")
        print("render:", saved[-1] if saved else "none")

        session.call("history_undo", {})
        after_undo = session.call("board_read", {"board": project})
        session.call("history_redo", {})
        after_redo = session.call("board_read", {"board": project})

        assert job_calls <= MAX_CALLS, f"{job_calls} calls"
        assert len(pictures) >= TARGET_IMAGES, f"only {len(pictures)} pictures: {skipped}"
        assert len(credited) == len(pictures), "a picture has no full credit"
        assert not overlaps, f"cards overlap: {overlaps}"
        assert not session.uses_coordinates(), "a coordinate was sent"
        assert saved, "the agent never looked at the board"
        assert after_undo["items"] == [], f"{len(after_undo['items'])} cards survive one undo"
        assert len(after_redo["items"]) == len(view["items"]), "redo did not bring the board back"
    shutil.rmtree(PROJECT, ignore_errors=True)
    print(f"scenario MA1 (scripted) passed in {time.time() - started:.0f} s")


if __name__ == "__main__":
    main()
