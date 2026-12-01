"""MOA2 · Export it and send it to Draft: MOA1's animated *Customers* screen becomes an MP4 and a GIF in one call,
and a playing preview card on the project's Draft board in another, over MCP only.

    cargo build -p fc-mcp
    python3 scripts/scenarios/motion_export.py

Targets (docs/scenarios/MOA2-export-and-send.md): ≤ 3 calls for the turn (DA1's build and MOA1's animation not
counted); both files play (ffprobe reads them: H.264 for the MP4, a looping GIF, the composition's length); the
Draft card exists, points at the composition's frame and loops (the composition repeats). Files under
`target/scenarios/MOA2/`.
"""

import json
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from customers_screen import build  # noqa: E402
from mcp_session import REPO, Session  # noqa: E402
from motion_customers import ENTRANCE  # noqa: E402

OUT = REPO / "target" / "scenarios" / "MOA2"
PROJECT = "/tmp/fc-moa2"
MAX_CALLS = 3


def probe(path):
    """What ffprobe reads of a video file: codec, size, frame count and length (None if it can't read it)."""
    command = ["ffprobe", "-v", "error", "-select_streams", "v:0", "-count_frames", "-show_entries",
               "stream=codec_name,width,height,nb_read_frames:format=duration", "-of", "json", str(path)]
    try:
        answer = subprocess.run(command, capture_output=True, text=True, check=True).stdout
    except (OSError, subprocess.CalledProcessError):
        return None
    data = json.loads(answer)
    stream = data["streams"][0]
    return {
        "codec": stream["codec_name"],
        "width": stream["width"],
        "height": stream["height"],
        "frames": int(stream.get("nb_read_frames", 0)),
        "duration_s": float(data["format"].get("duration", 0.0)),
    }


def gif_loops_forever(path):
    """Whether the GIF has the NETSCAPE2.0 extension with a loop count of 0 (play forever)."""
    data = Path(path).read_bytes()
    marker = data.find(b"NETSCAPE2.0")
    return marker >= 0 and data[marker + 13:marker + 15] == b"\x00\x00"


def main():
    if OUT.exists():
        shutil.rmtree(OUT)
    OUT.mkdir(parents=True)
    with Session(PROJECT, fresh=True) as session:
        project = session.call("project_create", {"name": "Northwind"})["boards"][0]
        board = session.call("board_create", {"parent": project, "name": "Screens", "kind": "Design"})["boards"][0]
        names = build(session, board)
        session.call("motion_apply", {"board": board, "ops": ENTRANCE})
        session.call("history_checkpoint", {})
        before = len(session.calls)

        # The agent's turn.
        exported = session.call("composition_export", {"board": board, "formats": ["mp4", "gif"],
                                                       "save_to": str(OUT)})
        sent = session.call("frame_send_to_draft", {"board": board, "frame": "@screen"})
        session.call("history_checkpoint", {})
        turn_calls = len(session.calls) - before

        # Checks after the turn (not part of it).
        draft = session.call("board_read", {"board": sent["board"]})
        composition = session.call("composition_list", {"board": board})["compositions"][0]
        card = next(item for item in draft["items"] if item["id"] == sent["item"])
        files = {file["format"]: file for file in exported["files"]}
        mp4 = probe(files["mp4"]["path"])
        gif = probe(files["gif"]["path"])
        result = {
            "turn_calls": turn_calls,
            "turn": session.calls[before:before + turn_calls],
            "render_ms": exported["render_ms"],
            "files": exported["files"],
            "mp4": mp4,
            "gif": gif,
            "gif_loops_forever": gif_loops_forever(files["gif"]["path"]),
            "draft_board": sent["board"],
            "card": {"id": card["id"], "name": card["name"], "kind": card["kind"]},
            "composition": {key: composition[key] for key in ("frame", "duration_ms", "fps", "repeat")},
            "server": session.version,
        }
        (OUT / "result.json").write_text(json.dumps(result, indent=2))
        print(json.dumps(result, indent=2))
        print(session.report())
        duration_s = composition["duration_ms"] / 1000.0
        checks = {
            f"turn ≤ {MAX_CALLS} calls (DA1 and MOA1 not counted)": turn_calls <= MAX_CALLS,
            "the MP4 plays: H.264, the frame's size, the composition's length": mp4 is not None
            and mp4["codec"] == "h264" and (mp4["width"], mp4["height"]) == (1440, 1024)
            and abs(mp4["duration_s"] - duration_s) < 0.1 and mp4["frames"] == composition["frame_count"],
            "the GIF plays and loops": gif is not None and gif["codec"] == "gif" and gif["frames"] > 1
            and result["gif_loops_forever"],
            "the Draft card exists and points at the composition": card["kind"].get("FramePreview") == {
                "board": board, "frame": names["screen"]} and sent["board"] == project,
            "the card loops (animated, the composition repeats)": sent["is_animated"]
            and composition["repeat"] == "loop",
        }
        for name, is_met in checks.items():
            print(("PASS " if is_met else "FAIL ") + name)
        return 0 if all(checks.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
