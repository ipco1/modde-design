#!/usr/bin/env python3
"""Runs `fc-mcp` the way an MCP host does and checks what hosts depend on.

A host (Kiro, T3 Code, Claude Code, Cursor, VS Code, Gemini CLI, Codex) starts the server without a shell, with a
bare environment, talks JSON-RPC over its pipes, reads the tool list into the model's context and kills the process
when the chat ends. `mcp_session.py` is a convenient client for scenarios; this script is the awkward one: it is
strict about the protocol and checks what a host trips on.

    python3 scripts/scenarios/mcp_host_check.py --server target/debug/fc-mcp
    python3 scripts/scenarios/mcp_host_check.py --server ... --app target/debug/frankencanvas   # also live mode
    python3 scripts/scenarios/mcp_host_check.py --server ... --big                              # a 65 MB line too

`--app` opens the app's window on a throwaway project (in a folder whose socket path is longer than a Unix socket
address allows), runs a live session against it and ends the app with SIGTERM: an app that closes on the signal must
leave its change saved and its socket removed; one that is ended on the spot must start again over the dead socket
file. The exit code is 0 when every check passes. Numbers a host's limits care about (tool count, size of the tool list) are printed as notes.

Real hosts tried by hand on 2026-12-03 are in the fc-mcp README, "Trying it from real hosts".
"""

import argparse
import json
import os
import queue
import re
import shutil
import signal
import struct
import subprocess
import sys
import tempfile
import threading
import time
import zipfile
import zlib
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
SUPPORTED_VERSIONS = ["2025-06-18", "2025-03-26", "2024-11-05"]
TOOL_NAME = re.compile(r"^[a-zA-Z0-9_-]{1,64}$")
# What a host may refuse in a tool's input schema: a combinator at the top, where it wants one object.
TOP_LEVEL_COMBINATORS = ("oneOf", "anyOf", "allOf", "not", "enum")
# Hosts' limits on tools, from their docs and bug trackers: VS Code Copilot Chat rejects more than 128 tools in one
# request, Cursor warns past 40.
HOST_TOOL_LIMITS = {"VS Code (Copilot)": 128, "Cursor (warning)": 40}


class Failure(AssertionError):
    pass


def check(condition, message):
    if not condition:
        raise Failure(message)


class Host:
    """One server process, started as a host starts it: no shell, a bare environment, pipes."""

    def __init__(self, server, project, extra_env=None, cwd="/"):
        # What a harness passes on: PATH and HOME, little else. No XDG_RUNTIME_DIR, no TMPDIR, no DISPLAY.
        env = {"PATH": os.environ.get("PATH", "/usr/bin:/bin"), "HOME": str(Path.home())}
        env.update(extra_env or {})
        self.process = subprocess.Popen(
            [str(server), "--project", str(project)],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env, cwd=cwd,
        )
        self.lines = queue.Queue()
        self.stderr = []
        threading.Thread(target=self._pump_stdout, daemon=True).start()
        threading.Thread(target=self._pump_stderr, daemon=True).start()
        self.next_id = 0

    def _pump_stdout(self):
        for raw in self.process.stdout:
            self.lines.put(raw)
        self.lines.put(None)

    def _pump_stderr(self):
        for raw in self.process.stderr:
            self.stderr.append(raw.decode("utf-8", "replace"))

    def send_raw(self, data):
        self.process.stdin.write(data if isinstance(data, bytes) else data.encode())
        self.process.stdin.flush()

    def send(self, message):
        self.send_raw(json.dumps(message) + "\n")

    def read(self, timeout=30):
        """The next message the server wrote. Anything on stdout that isn't one JSON-RPC message is a failure."""
        try:
            raw = self.lines.get(timeout=timeout)
        except queue.Empty:
            raise Failure(f"no reply within {timeout} s")
        check(raw is not None, "the server closed its stdout")
        try:
            message = json.loads(raw)
        except ValueError:
            raise Failure(f"stdout carried something that is not JSON: {raw[:120]!r}")
        replies = message if isinstance(message, list) else [message]
        for reply in replies:
            check(reply.get("jsonrpc") == "2.0", f"a message without jsonrpc 2.0: {str(reply)[:120]}")
        return message

    def nothing_waiting(self, wait=0.3):
        try:
            self.lines.get(timeout=wait)
        except queue.Empty:
            return True
        return False

    def request(self, method, params=None, id=None, timeout=30):
        self.next_id += 1
        message = {"jsonrpc": "2.0", "id": self.next_id if id is None else id, "method": method}
        if params is not None:
            message["params"] = params
        self.send(message)
        reply = self.read(timeout)
        check(reply.get("id") == message["id"], f"reply id {reply.get('id')!r} for request id {message['id']!r}")
        return reply

    def notify(self, method, params=None):
        message = {"jsonrpc": "2.0", "method": method}
        if params is not None:
            message["params"] = params
        self.send(message)

    def initialize(self, version="2025-06-18", name="host-check"):
        reply = self.request("initialize", {
            "protocolVersion": version,
            "capabilities": {"roots": {"listChanged": True}, "sampling": {}},
            "clientInfo": {"name": name, "version": "1.0"},
        })
        self.notify("notifications/initialized")
        return reply["result"]

    def call(self, name, arguments=None, timeout=60):
        """A tool call that must succeed: its `structuredContent`."""
        reply = self.request("tools/call", {"name": name, "arguments": arguments or {}}, timeout=timeout)
        check("result" in reply, f"{name}: protocol error {reply.get('error')}")
        result = reply["result"]
        text = " ".join(block.get("text", "") for block in result.get("content", []))
        check(not result.get("isError"), f"{name} failed: {text[:300]}")
        return result.get("structuredContent", {})

    def call_error(self, name, arguments=None):
        """A tool call that must fail as a tool error: its text."""
        reply = self.request("tools/call", {"name": name, "arguments": arguments or {}})
        result = reply.get("result", {})
        check(result.get("isError") is True, f"{name} was expected to fail: {str(reply)[:200]}")
        return " ".join(block.get("text", "") for block in result.get("content", []))

    def close(self, timeout=10):
        """Closes stdin, as a host does when the chat ends, and returns the exit code."""
        try:
            self.process.stdin.close()
        except OSError:
            pass
        try:
            return self.process.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            self.process.kill()
            raise Failure(f"the server was still running {timeout} s after its stdin closed")


def png(width, height, rgb):
    """A small valid PNG, made by hand so the script needs no imaging library."""
    rows = b"".join(b"\x00" + bytes(rgb) * width for _ in range(height))

    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")


def docx(folder, text):
    path = folder / "brief.docx"
    body = "".join(f"<w:p><w:r><w:t>{line}</w:t></w:r></w:p>" for line in text.split("\n"))
    xml = ('<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/'
           f'wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>')
    with zipfile.ZipFile(path, "w") as archive:
        archive.writestr("word/document.xml", xml)
    return path


# ------------------------------------------------------------------------------------------------ the checks

CHECKS = []
NOTES = []


def check_case(function):
    CHECKS.append(function)
    return function


@check_case
def initialize_negotiates_a_protocol_version_hosts_know(ctx):
    for asked in ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25", "1999-01-01"]:
        host = ctx.host()
        info = host.initialize(asked)
        got = info["protocolVersion"]
        check(got in SUPPORTED_VERSIONS, f"asked {asked}, the server answered {got}")
        if asked in SUPPORTED_VERSIONS:
            check(got == asked, f"asked {asked}, the server answered {got}")
        check(info["serverInfo"]["name"] and info["serverInfo"]["version"], "serverInfo needs a name and a version")
        check("tools" in info["capabilities"], "the tools capability is missing")
        check(isinstance(info.get("instructions"), str) and info["instructions"], "no instructions")
        check(host.close() == 0, "a clean exit when stdin closes")


@check_case
def the_initialized_notification_gets_no_reply_and_ping_works(ctx):
    host = ctx.host()
    host.initialize()
    check(host.nothing_waiting(), "the server answered a notification")
    reply = host.request("ping")
    check(reply["result"] == {}, f"ping answered {reply}")
    host.notify("notifications/cancelled", {"requestId": 99, "reason": "user"})
    host.notify("notifications/roots/list_changed")
    check(host.nothing_waiting(), "the server answered a notification")
    check(host.request("ping")["result"] == {}, "ping after notifications")
    host.close()


@check_case
def request_ids_come_back_as_they_were_sent(ctx):
    host = ctx.host()
    host.initialize()
    for sent in [7, "abc-123", 2**53 - 1, 0, "0", -4]:
        reply = host.request("ping", id=sent)
        check(reply["id"] == sent and type(reply["id"]) is type(sent), f"{sent!r} came back as {reply['id']!r}")
    host.close()


@check_case
def the_tool_list_is_what_a_host_can_load(ctx):
    host = ctx.host()
    host.initialize()
    reply = host.request("tools/list")
    tools = reply["result"]["tools"]
    check(len(tools) > 0, "no tools")
    names = [tool["name"] for tool in tools]
    check(len(set(names)) == len(names), "duplicate tool names")
    problems = []
    try:
        from jsonschema import Draft202012Validator
    except ImportError:
        Draft202012Validator = None
    for tool in tools:
        name, schema = tool["name"], tool["inputSchema"]
        if not TOOL_NAME.match(name):
            problems.append(f"{name}: not a valid tool name")
        if not tool.get("description", "").strip():
            problems.append(f"{name}: no description")
        if schema.get("type") != "object" or not isinstance(schema.get("properties"), dict):
            problems.append(f"{name}: the schema is not one object with properties")
        for key in TOP_LEVEL_COMBINATORS:
            if key in schema:
                problems.append(f"{name}: `{key}` at the top of the schema, where hosts want one object")
        defs = schema.get("$defs", {})
        for ref in re.findall(r'"\$ref":\s*"#/\$defs/([^"]+)"', json.dumps(schema)):
            if ref not in defs:
                problems.append(f"{name}: $ref to a missing definition {ref}")
        if Draft202012Validator is not None:
            try:
                Draft202012Validator.check_schema(schema)
            except Exception as error:
                problems.append(f"{name}: not a valid JSON Schema ({str(error)[:80]})")
    size = len(json.dumps(reply))
    # Claude Code counted 397 303 tokens for the 975 816 bytes this list had on 2026-12-03: 2.46 bytes a token.
    NOTES.append(f"tools/list: {len(tools)} tools, {size / 1024:.0f} KB (about {size / 2.46 / 1000:.0f}k tokens when a host loads it all)")
    for host_name, limit in HOST_TOOL_LIMITS.items():
        if len(tools) > limit:
            NOTES.append(f"{host_name} takes up to {limit} tools; fc-mcp lists {len(tools)} (see --toolset in the README)")
    host.close()
    check(not problems, "; ".join(problems[:8]) + (f" (+{len(problems) - 8} more)" if len(problems) > 8 else ""))


@check_case
def errors_are_the_ones_a_host_understands(ctx):
    host = ctx.host()
    host.initialize()
    unknown = host.request("tools/call", {"name": "no_such_tool", "arguments": {}})
    check(unknown.get("error", {}).get("code") == -32602, f"an unknown tool answered {unknown}")
    not_object = host.request("tools/call", {"name": "workspace_tree", "arguments": [1]})
    check(not_object.get("error", {}).get("code") == -32602, f"array arguments answered {not_object}")
    method = host.request("no/such/method")
    check(method.get("error", {}).get("code") == -32601, f"an unknown method answered {method}")
    check("board" in host.call_error("board_read", {}), "a missing argument should name it")
    check(host.call_error("board_read", {"board": 9999}), "a board that doesn't exist is a tool error")
    host.send_raw("{not json\n")
    broken = host.read()
    check(broken["error"]["code"] == -32700 and broken["id"] is None, f"bad JSON answered {broken}")
    check(host.request("ping")["result"] == {}, "the server survives a bad line")
    host.close()


@check_case
def lines_with_crlf_blank_lines_pipelined_requests_and_batches_are_read(ctx):
    host = ctx.host()
    host.initialize()
    host.send_raw('\r\n\n{"jsonrpc":"2.0","id":1,"method":"ping"}\r\n')
    check(host.read()["id"] == 1, "a CRLF line")
    host.send_raw("".join(json.dumps({"jsonrpc": "2.0", "id": n, "method": "ping"}) + "\n" for n in range(10, 15)))
    check([host.read()["id"] for _ in range(5)] == list(range(10, 15)), "pipelined requests answer in order")
    host.send_raw(json.dumps([{"jsonrpc": "2.0", "id": 21, "method": "ping"}, {"jsonrpc": "2.0", "id": 22, "method": "ping"}]) + "\n")
    batch = host.read()
    check(isinstance(batch, list) and [reply["id"] for reply in batch] == [21, 22], f"a batch answered {batch}")
    host.close()


@check_case
def a_working_session_of_the_kind_an_agent_runs(ctx):
    host = ctx.host(project=ctx.project("work"))
    host.initialize()
    project = host.call("project_create", {"name": "Haunted manor"})["boards"][0]
    board = host.call("board_create", {"parent": project, "name": "Refs"})["boards"][0]
    notes = [{"kind": {"Note": {"text": f"Reference {n}"}}} for n in range(120)]
    made = host.call("items_create", {"board": board, "items": notes, "idempotency_key": "refs-1"})
    check(len(made["items"]) == 120, f"items_create made {len(made['items'])}")
    again = host.call("items_create", {"board": board, "items": notes, "idempotency_key": "refs-1"})
    check(again.get("idempotent_replay") is True, "a repeat with the same key is not applied again")
    check(len(host.call("board_read", {"board": board, "ids": made["items"][:3]})["items"]) == 3, "ids filter")
    page = host.call("board_read", {"board": board, "limit": 50})
    check(len(page["items"]) == 50 and page["has_more"] is True and page["item_count"] == 120, "board_read pages")
    seen, after = [], None
    while True:
        args = {"board": board, "compact": True, "limit": 40}
        if after:
            args["after"] = after
        page = host.call("board_read", args)
        seen += [item["id"] for item in page["items"]]
        after = page.get("next_after")
        if not after:
            break
    check(sorted(seen) == sorted(made["items"]), "paging returns every item once")
    images = ctx.write("pictures", {f"p{n}.png": png(40, 30, (n * 40, 90, 160)) for n in range(4)})
    imported = host.call("media_import", {"board": board, "files": [{"path": str(p)} for p in images]})
    check(len(imported["items"]) == 4, f"media_import made {len(imported['items'])}")
    rendered = host.request("tools/call", {"name": "board_render", "arguments": {"board": board}}, timeout=120)["result"]
    pictures = [block for block in rendered["content"] if block["type"] == "image"]
    check(pictures and pictures[0]["mimeType"] == "image/png" and len(pictures[0]["data"]) > 100, "board_render returns an image block")
    brief = docx(ctx.root, "Title of the brief\nA haunted manor on a hill.\nFog, candles and bones.")
    text = host.call("file_read_text", {"file": {"path": str(brief)}, "limit": 40})
    check("haunted manor" in text["text"] and text["has_more"] is True, f"file_read_text read {text['text']!r}")
    host.call("history_checkpoint")
    undone = host.call("history_undo")
    check(undone["changed"] is True, f"history_undo said {undone}")
    check(host.call("history_redo")["changed"] is True, "history_redo")
    host.close()
    ws = json.loads((ctx.project("work") / "workspace.json").read_text())
    check(ws, "the project was saved")


@check_case
def limits_answer_with_errors_that_say_what_to_do(ctx):
    host = ctx.host(project=ctx.project("limits"), extra_env={"FC_MCP_CALLS_PER_MINUTE": "6"})
    host.initialize()
    for _ in range(6):
        host.call("workspace_tree")
    refused = host.call_error("workspace_tree")
    check("rate limit" in refused and "Wait" in refused, f"the seventh call was refused with {refused!r}")
    host.close()
    host = ctx.host(project=ctx.project("limits"))
    host.initialize()
    board = host.call("project_create", {"name": "Limits"})["boards"][0]
    long_list = host.call_error("items_delete", {"board": board, "items": list(range(1, 10002))})
    check("more than 10000 entries" in long_list, long_list)
    host.close()


@check_case
def a_big_line_is_refused_and_the_next_request_is_answered(ctx):
    if not ctx.big:
        return
    host = ctx.host()
    host.initialize()
    filler = "x" * (65 * 1024 * 1024)
    host.send_raw('{"jsonrpc":"2.0","id":5,"method":"ping","params":{"pad":"' + filler + '"}}\n')
    reply = host.read(timeout=120)
    check("request too large" in reply["error"]["message"], f"a 65 MB line answered {str(reply)[:200]}")
    check(host.request("ping")["result"] == {}, "the next request is answered")
    host.close()


@check_case
def an_offline_change_waits_for_a_busy_project_and_then_goes_through(ctx):
    project = ctx.project("busy")
    host = ctx.host(project=project)
    host.initialize()
    host.call("project_create", {"name": "One"})
    lock = project / ".lock"
    lock.write_text("another process\n")
    started = time.time()
    message = host.call_error("project_create", {"name": "Two"})
    waited = time.time() - started
    check("busy" in message and 1.5 < waited < 10, f"waited {waited:.1f} s, said {message!r}")
    lock.unlink()
    host.call("project_create", {"name": "Two"})
    host.close()
    check(not lock.exists(), "the lock is given back when the server ends")


@check_case
def the_server_ends_when_a_host_kills_it_and_leaves_no_lock_behind(ctx):
    project = ctx.project("killed")
    host = ctx.host(project=project)
    host.initialize()
    host.call("project_create", {"name": "Before the kill"})
    host.process.send_signal(signal.SIGTERM)
    try:
        host.process.wait(timeout=10)
    except subprocess.TimeoutExpired:
        host.process.kill()
        raise Failure("SIGTERM did not end the server")
    check(not (project / ".lock").exists(), "a killed server left its lock")
    json.loads((project / "workspace.json").read_text())
    follow_up = ctx.host(project=project)
    follow_up.initialize()
    names = [node["name"] for node in follow_up.call("workspace_tree")["result"]]
    check("Before the kill" in names, f"the project after the kill has {names}")
    follow_up.close()


@check_case
def live_mode_works_in_a_deep_folder_and_a_signal_closes_the_app_cleanly(ctx):
    if not ctx.app:
        return
    deep = ctx.root
    while len(str(deep / ".frankencanvas.sock")) <= 140:
        deep = deep / "a-folder-name-with-twenty-chars"
    deep.mkdir(parents=True)
    # The app keeps the user's preferences in `$XDG_CONFIG_HOME` and lists recent projects: give it a home of its own,
    # so this check leaves nothing in the real one.
    home = ctx.root / "app-home"
    env = {k: v for k, v in os.environ.items() if k in ("PATH", "DISPLAY", "WAYLAND_DISPLAY", "XDG_RUNTIME_DIR", "XAUTHORITY")}
    env.update({"HOME": str(home), "XDG_CONFIG_HOME": str(home / "config"), "XDG_DATA_HOME": str(home / "data"),
                "XDG_STATE_HOME": str(home / "state"), "XDG_CACHE_HOME": str(home / "cache")})
    # The app's log goes to a file: a pipe nobody reads fills up, and then the app stops writing and waits.
    log = ctx.root / "app.log"
    app = subprocess.Popen([str(ctx.app), str(deep)], env=env, stdout=subprocess.DEVNULL, stderr=log.open("wb"))
    socket = deep / ".frankencanvas.sock"
    try:
        for _ in range(300):
            if socket.exists() or app.poll() is not None:
                break
            time.sleep(0.2)
        check(app.poll() is None, f"the app ended early: {log.read_text(errors='replace')[-300:]}")
        check(socket.exists(), "no socket after 60 s")
        host = ctx.host(project=deep)
        host.initialize()
        status = host.call("app_status")
        check("current_board" in status, f"app_status answered {status}")
        board = status["current_board"]
        notes = [{"kind": {"Note": {"text": f"live {n}"}}} for n in range(40)]
        batch = host.call("items_create", {"board": board, "items": notes})
        check(len(batch["items"]) == 40, "40 notes in the running app")
        pictures = ctx.write("live-pictures", {f"p{n}.png": png(30, 20, (n * 50, 60, 200)) for n in range(5)})
        imported = host.call("media_import", {"board": board, "files": [{"path": str(p)} for p in pictures]})
        check(len(imported["items"]) == 5, "5 pictures in one live import")
        live_read = host.call("board_read", {"board": board, "compact": True})
        check(live_read["item_count"] >= 45, f"the app shows {live_read['item_count']} items")
        host.call("history_checkpoint")
        check(host.call("history_undo")["changed"] is True, "undoing the agent's turn in the app")
        host.call("history_redo")
        host.call("history_checkpoint")
        # Two changes in a row, then the signal at once: the second waits in the app's one-second save interval, so
        # it reaches the disk only if closing on SIGTERM saves what is queued.
        host.call("item_create", {"board": board, "kind": {"Note": {"text": "first words"}}})
        host.call("item_create", {"board": board, "kind": {"Note": {"text": "last words"}}})
        host.close()
        app.send_signal(signal.SIGTERM)
        try:
            code = app.wait(timeout=20)
        except subprocess.TimeoutExpired:
            app.kill()
            raise Failure("the app did not end within 20 s of SIGTERM")
        if code == 0:
            # The app closes its window on SIGTERM, like Quit: it saves, and dropping its server removes the socket.
            check(not socket.exists(), "the socket file is still there after SIGTERM")
            saved = json.loads((deep / "workspace.json").read_text())
            check("last words" in json.dumps(saved), "the change made just before SIGTERM is in the saved project")
            NOTES.append("the app closed cleanly on SIGTERM: saved, socket removed")
        else:
            # A build without a handler for the signal: the system ends it on the spot. What must still hold is that
            # the next start finds the dead socket file and takes over, and the project file is whole.
            NOTES.append(f"the app ended with code {code} on SIGTERM (no handler in this build): checking the restart")
            json.loads((deep / "workspace.json").read_text())
            app = subprocess.Popen([str(ctx.app), str(deep)], env=env, stdout=subprocess.DEVNULL, stderr=log.open("ab"))
            again = ctx.host(project=deep)
            again.initialize()
            for _ in range(150):
                if app.poll() is not None or again.request(
                    "tools/call", {"name": "app_status", "arguments": {}}
                ).get("result", {}).get("isError") is False:
                    break
                time.sleep(0.2)
            check(app.poll() is None, "the app did not start again over the dead socket file")
            check("current_board" in again.call("app_status"), "the restarted app answers live requests")
            again.close()
    finally:
        if app.poll() is None:
            app.kill()


# ------------------------------------------------------------------------------------------------ the runner

class Context:
    def __init__(self, server, app, big):
        self.server, self.app, self.big = Path(server).resolve(), (Path(app).resolve() if app else None), big
        self.root = Path(tempfile.mkdtemp(prefix="fc-host-check-"))
        self.hosts = []

    def project(self, name):
        return self.root / name

    def host(self, project=None, extra_env=None):
        host = Host(self.server, project or self.project(f"p{len(self.hosts)}"), extra_env)
        self.hosts.append(host)
        return host

    def write(self, folder, files):
        directory = self.root / folder
        directory.mkdir(parents=True, exist_ok=True)
        paths = []
        for name, data in files.items():
            (directory / name).write_bytes(data)
            paths.append(directory / name)
        return paths

    def cleanup(self):
        for host in self.hosts:
            if host.process.poll() is None:
                host.process.kill()
        shutil.rmtree(self.root, ignore_errors=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--server", default=os.environ.get("FC_MCP", str(REPO / "target" / "debug" / "fc-mcp")))
    parser.add_argument("--app", default=os.environ.get("FC_APP"), help="the app binary, to check live mode too")
    parser.add_argument("--big", action="store_true", help="also send a 65 MB line")
    parser.add_argument("--only", help="run the checks whose name contains this")
    args = parser.parse_args()
    if not Path(args.server).exists():
        sys.exit(f"no server at {args.server}: build it, or pass --server")
    context = Context(args.server, args.app, args.big)
    failed = 0
    try:
        for case in CHECKS:
            if args.only and args.only not in case.__name__:
                continue
            started = time.time()
            try:
                case(context)
                print(f"ok    {case.__name__} ({time.time() - started:.1f} s)")
            except Failure as failure:
                failed += 1
                print(f"FAIL  {case.__name__}: {failure}")
            except Exception as error:
                failed += 1
                print(f"ERROR {case.__name__}: {type(error).__name__}: {error}")
    finally:
        context.cleanup()
    for note in NOTES:
        print(f"note  {note}")
    print(f"{len(CHECKS) - failed if not args.only else '-'} passed, {failed} failed")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
