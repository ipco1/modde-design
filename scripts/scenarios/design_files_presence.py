"""T6: file a project in Drafts, then open a node on a locally locked board."""

import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

from mcp_session import Session, ToolError


def draft_filing(root):
    with Session(project=root) as session:
        project = session.call("project_create", {"name": "Campaign"})["boards"][0]
        session.call("project_update", {"project": project, "is_draft": True, "status": "in_progress"})
        drafts = session.call("project_list", {"is_draft": True})["result"]
        assert [(draft["id"], draft["status"]) for draft in drafts] == [(project, "in_progress")]
        assert session.call("project_list", {"is_draft": False})["result"] == []

    # A new MCP process sees the saved classification and can move the same project back.
    with Session(project=root) as session:
        assert session.call("project_list", {"is_draft": True})["result"][0]["id"] == project
        session.call("project_update", {"project": project, "is_draft": False})
        projects = session.call("project_list", {"is_draft": False})["result"]
        assert [(entry["id"], entry["status"]) for entry in projects] == [(project, "in_progress")]
        assert session.call("project_list", {"is_draft": True})["result"] == []
        print(f"T6 Drafts: 8 calls across two fresh sessions on {session.version}")
    return project


def check_windows_writer_lease(root, project):
    # An open read handle conflicts with the exclusive share mode of the Windows writer lease.
    # There is no live pipe here, so this exercises the MCP process's normal offline fallback.
    with (root / ".workspace-writer").open("rb"), Session(project=root) as session:
        try:
            session.call("project_update", {"project": project, "is_draft": True})
        except ToolError as error:
            assert "Cannot acquire the workspace writer lease" in str(error), error
        else:
            raise AssertionError("MCP wrote to a workspace whose writer lease is unavailable")
        projects = session.call("project_list", {"is_draft": False})["result"]
        assert [(entry["id"], entry["status"]) for entry in projects] == [(project, "in_progress")]
        print("T6 Windows writer lease: 2 calls; fallback edit refused, offline read unchanged")


def wait_for_live(root, app):
    with Session(project=root) as probe:
        end = time.monotonic() + 15
        last_error = "App ended during startup"
        while time.monotonic() < end and app.poll() is None:
            try:
                probe.call("app_status", {})
                return
            except ToolError as error:
                last_error = error
                time.sleep(0.25)
        raise RuntimeError(f"App never answered in live mode: {last_error}")


def expect_bad_link(session, url):
    try:
        session.call("link_open", {"url": url})
    except ToolError as error:
        assert "Expected a Modde board or item link" in str(error), error
    else:
        raise AssertionError(f"Accepted malformed activation: {url!r}")


def locked_review(root, project):
    with Session(project=root) as session:
        board = session.call("board_create", {"parent": project, "name": "Screens", "kind": "Design"})["boards"][0]
        item = session.call("design_apply", {
            "board": board,
            "ops": [{"op": "insert", "node": {"type": "frame", "key": "hero", "name": "Hero", "width": 640, "height": 360}}],
        })["names"]["hero"]
        session.call("board_open", {"board": board})
        assert session.call("view_set", {"editing_locked": True})["editing_locked"] is True
        item_url = f"fc://item/{board}/{item}"
        selected = session.call("link_open", {"url": item_url})
        assert (selected["current_board"], selected["selection"], selected["editing_locked"]) == (board, [item], True)
        expect_bad_link(session, item_url + "?path=C:\\elsewhere")
        expect_bad_link(session, f"fc://item/{board}/%32")
        status = session.call("app_status", {})
        assert (status["current_board"], status["selection"], status["editing_locked"]) == (board, [item], True)
        session.call("design_apply", {"board": board, "ops": [{"op": "update", "node": item, "name": "Hero review"}]})
        tree = session.call("design_read", {"board": board})
        assert any(node["id"] == item and node["name"] == "Hero review" for node in tree["nodes"])
        unlocked = session.call("view_set", {"editing_locked": False})
        assert unlocked["editing_locked"] is False
        assert len(session.calls) <= 12
        print(f"T6 locked review: {session.report()}; one agent edit, two rejections, selection intact")
        first = session.call("document_tabs", {"op": "open", "board": board})
        assert first["tabs"] == [board]
        second = session.call("document_tabs", {"op": "open", "board": project})
        assert (second["tabs"], second["current_board"]) == ([board, project], project)
        closed = session.call("document_tabs", {"op": "close", "board": project})
        assert (closed["tabs"], closed["current_board"]) == ([board], board)
        print("T6 document tabs: 3 calls; two tabs, active close selects nearest tab")
        return board, item


def desktop_activation_and_windows(root, project, board, item, executable, env):
    with Session(project=root) as session:
        session.call("board_open", {"board": project})
        subprocess.run([executable, "--activate-link", f"fc://item/{board}/{item}"], env=env, check=True, timeout=15)
        activated = session.call("app_status", {})
        assert (activated["current_board"], activated["selection"]) == (board, [item])
        print("T6 native activation: one CLI invocation forwarded to the existing writer; board and item focused")

    separate = root.parent / "separate"
    with Session(project=separate) as session:
        session.call("project_create", {"name": "Second workspace"})
    with subprocess.Popen([executable, str(separate)], env=env) as other:
        try:
            wait_for_live(separate, other)
            for path, name in [(root, "Campaign"), (separate, "Second workspace")]:
                with Session(project=path) as session:
                    projects = session.call("project_list", {})["result"]
                    assert [entry["name"] for entry in projects] == [name], projects
            print("T6 native windows: two live workspace writers, each with its own project list")
        finally:
            if other.poll() is None:
                other.terminate()
            other.wait(timeout=10)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--drafts-only", action="store_true", help="Run offline filing and, on Windows, the writer-lease check.")
    parser.add_argument("--headless-fixture", action="store_true", help="Use the Windows app test binary in FC_APP.")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="fc-t6-") as directory:
        temporary = Path(directory)
        root = temporary / "workspace"
        project = draft_filing(root)
        if os.name == "nt":
            check_windows_writer_lease(root, project)
        if args.drafts_only:
            return
        config = temporary / "config"
        prefs = config / "frankencanvas" / "prefs.json"
        prefs.parent.mkdir(parents=True)
        prefs.write_text(json.dumps({"checks_for_updates": False, "projects_folder": str(root)}), encoding="utf-8")
        executable = os.environ.get("FC_APP", "")
        if not Path(executable).is_file():
            raise SystemExit("Set FC_APP to the freshly built app for the live acceptance test.")
        env = dict(os.environ, XDG_CONFIG_HOME=str(config))
        command = [executable, str(root)]
        if args.headless_fixture:
            env["FC_T6_FIXTURE_ROOT"] = str(root)
            command = [executable, "--exact", "remote::windows::tests::windows_live_fixture", "--ignored"]
        with subprocess.Popen(command, env=env) as app:
            try:
                wait_for_live(root, app)
                board, item = locked_review(root, project)
                if os.name == "nt" and not args.headless_fixture:
                    desktop_activation_and_windows(root, project, board, item, executable, env)
            finally:
                if app.poll() is None:
                    app.terminate()
                app.wait(timeout=10)


if __name__ == "__main__":
    main()
