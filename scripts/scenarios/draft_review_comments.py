"""Scenario R1 (Draft MCP, DR17 "Review with comments"): an agent reviews a mood board by leaving comments on it
instead of changing it: one about some words of a note, one about a place on a picture, one about a whole card.

Targets, decided before running:
  - 3 findings take 3 `comment_start` calls, and the whole review is at most 8 calls (read the board, look for
    existing threads, start 3, read the threads back, checkpoint);
  - no card of the user changes: every note keeps its text and every card its place, except that a thread sits next to
    the card it is about;
  - every comment is marked as the agent's, anchored to the right card, with the quoted words found in the text and
    the place as the agent gave it;
  - a second review pass finds the open threads first (`comment_list` with `open_only`) and replies to a thread with
    `comment_add` instead of starting a second one, so the board has 3 threads after both passes;
  - a quote that isn't in the note and a place off the picture are refused and add nothing;
  - the whole review is one undo step (`history_checkpoint`, then `history_undo` removes the 3 threads).

Usage: `python scripts/scenarios/draft_review_comments.py` after building `fc-mcp` (pass the binary copy in `FC_MCP`).
It uses a throwaway project folder under /tmp and deletes it.
"""

import base64
import shutil
import struct
import sys
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from mcp_session import Session, ToolError  # noqa: E402

PROJECT = Path("/tmp/fc-review-comments")


def png(width, height):
    """A small sunset-coloured picture, enough to be an image card."""
    rows = b""
    for y in range(height):
        rows += b"\x00" + b"".join(bytes((40 + 200 * y // height, 30 + 90 * x // width, 70)) for x in range(width))

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")


def main():
    with Session(project=PROJECT, fresh=True, allow_stale=True) as session:
        review_calls = []

        def agent(name, arguments):
            """A call the review itself needs (the script's own checks use `session.call` and aren't counted)."""
            review_calls.append(name)
            return session.call(name, arguments)

        project = session.call("project_create", {"name": "Manor"})["boards"][0]
        notes = session.call(
            "items_create",
            {
                "board": project,
                "items": [
                    {"key": "light", "kind": {"Note": {"text": "Moody light, **too dark** for the cover"}}, "pos": {"x": 0, "y": 0}},
                    {"key": "palette", "kind": {"Note": {"text": "Palette: ash, bone, rust"}}, "pos": {"x": 400, "y": 0}},
                ],
            },
        )["items"]
        light, palette = notes
        picture = png(240, 160)
        hero = session.call(
            "media_import",
            {"board": project, "files": [{"base64": base64.b64encode(picture).decode(), "name": "hero.png"}], "pos": {"x": 0, "y": 400}},
        )["items"][0]
        # The user's cards before the review, which is a turn of its own for undo.
        session.call("history_checkpoint", {})
        before = {item["id"]: item for item in session.call("board_read", {"board": project})["items"]}

        read = agent("board_read", {"board": project})
        assert len(read["items"]) == 3
        open_threads = agent("comment_list", {"board": project, "open_only": True})
        assert open_threads["threads"] == []

        words = agent(
            "comment_start",
            {
                "board": project,
                "item": light,
                "text": "Too dark for a cover: lift the shadows or pick a lighter shot.",
                "quote": {"text": "**too dark**"},
            },
        )["items"][0]
        place = agent(
            "comment_start",
            {"board": project, "item": hero, "text": "Blown highlights in this corner.", "spot": {"x": 0.85, "y": 0.15}},
        )["items"][0]
        whole = agent(
            "comment_start",
            {"board": project, "item": palette, "text": "No source for this palette. Where does it come from?"},
        )["items"][0]

        # Mistakes are refused and add nothing.
        count = len(session.call("board_read", {"board": project})["items"])
        for refused in (
            {"board": project, "item": light, "text": "x", "quote": {"text": "too bright"}},
            {"board": project, "item": hero, "text": "x", "spot": {"x": 1.4, "y": 0.2}},
            {"board": project, "item": light, "text": "x", "quote": {"text": "Moody"}, "spot": {"x": 0.5, "y": 0.5}},
        ):
            try:
                session.call("comment_start", refused)
                raise SystemExit(f"{refused} should have been refused")
            except ToolError as error:
                print(f"refused: {error}")
        assert len(session.call("board_read", {"board": project})["items"]) == count

        listed = agent("comment_list", {"board": project})
        by_thread = {thread["thread"]: thread for thread in listed["threads"]}
        assert len(by_thread) == 3
        for thread in by_thread.values():
            assert thread["started"]["by"]["type"] == "agent", thread
        assert by_thread[words]["anchor"] == light
        assert by_thread[words]["quote"]["text"] == "**too dark**" and by_thread[words]["is_quote_in_text"] is True
        assert by_thread[words]["quote"]["start"] == 13, by_thread[words]["quote"]
        assert abs(by_thread[place]["spot"]["x"] - 0.85) < 1e-5 and by_thread[place]["anchor"] == hero
        assert by_thread[whole]["anchor"] == palette and "quote" not in by_thread[whole] and "spot" not in by_thread[whole]
        assert listed["open_counts"] == {str(light): 1, str(hero): 1, str(palette): 1}, listed["open_counts"]
        agent("history_checkpoint", {})
        print(f"review: {len(review_calls)} calls (target 8), threads: {len(by_thread)}")
        assert len(review_calls) <= 8

        # The user's cards are as they were; only the three threads were added.
        after = {item["id"]: item for item in session.call("board_read", {"board": project})["items"]}
        for item_id, item in before.items():
            assert after[item_id]["kind"] == item["kind"], f"card {item_id} changed"
            assert after[item_id]["transform"]["pos"] == item["transform"]["pos"], f"card {item_id} moved"
        assert len(after) == len(before) + 3

        # The whole review is one undo step.
        session.call("history_undo", {})
        assert session.call("comment_list", {"board": project})["threads"] == []
        session.call("history_redo", {})
        assert len(session.call("comment_list", {"board": project})["threads"]) == 3
        print("one undo removes the three threads, one redo brings them back")

        # A second pass reads the open threads first and replies instead of starting a second thread.
        again = session.call("comment_list", {"board": project, "open_only": True, "item": light})
        assert [thread["thread"] for thread in again["threads"]] == [words]
        session.call("comment_add", {"board": project, "item": words, "text": "Checked again: still too dark."})
        threads = session.call("comment_list", {"board": project})["threads"]
        assert len(threads) == 3 and next(t for t in threads if t["thread"] == words)["message_count"] == 2

        # The words move with the text: edit the note and the quote follows, or is reported as gone.
        session.call("item_update", {"board": project, "item": light, "text": "Soft light, **too dark** at the edges"})
        moved = next(t for t in session.call("comment_list", {"board": project})["threads"] if t["thread"] == words)
        assert moved["is_quote_in_text"] is True
        session.call("item_update", {"board": project, "item": light, "text": "Soft light, bright at the edges"})
        gone = next(t for t in session.call("comment_list", {"board": project})["threads"] if t["thread"] == words)
        assert gone["is_quote_in_text"] is False and gone["quote"]["text"] == "**too dark**"
        print("the quote follows an edit and is reported as gone when its words are")

        print(session.report())

    shutil.rmtree(PROJECT, ignore_errors=True)


if __name__ == "__main__":
    main()
