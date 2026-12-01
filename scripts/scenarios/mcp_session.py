"""A small MCP client for scenario scripts: starts `fc-mcp` over stdio, refuses a stale binary, counts tool calls
and saves the images tools return.

Usage from a scenario script:

    from mcp_session import Session
    with Session(project="/tmp/fc-da1", fresh=True) as session:   # fresh: start from an empty /tmp project
        board = session.call("board_create", {"parent": project, "name": "Screens", "kind": "Design"})
        ...
        session.save_images("target/scenarios/DA1")
        print(session.report())

A binary is stale when its `serverInfo.version` (`0.1.0+<commit>`) is not the commit of the checkout's HEAD. Build
first: `cargo build -p fc-mcp`. Pass `allow_stale=True` only to reproduce an old run.
"""

import base64
import json
import os
import shutil
import subprocess
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
# Worktrees build into one shared folder (AGENTS.md), so follow `CARGO_TARGET_DIR` when it is set.
TARGET = Path(os.environ.get("CARGO_TARGET_DIR", REPO / "target"))
# `FC_MCP` names a copy of the binary: another worktree building into the shared folder can replace
# `debug/fc-mcp` between your build and your run.
SERVER = Path(os.environ.get("FC_MCP", TARGET / "debug" / "fc-mcp"))


class ToolError(Exception):
    """A tool call that came back with `isError: true`."""


class Session:
    def __init__(self, project, allow_stale=False, server=SERVER, fresh=False):
        self.project = str(project)
        self.allow_stale = allow_stale
        self.server = str(server)
        self.fresh = fresh
        self.calls = []
        self.arguments = []
        self.images = []
        self.next_id = 0
        self.process = None

    def __enter__(self):
        if self.fresh:
            if not self.project.startswith("/tmp/"):
                raise SystemExit(f"fresh=True only empties projects under /tmp, not {self.project}")
            shutil.rmtree(self.project, ignore_errors=True)
        os.makedirs(self.project, exist_ok=True)
        self.process = subprocess.Popen(
            [self.server, "--project", self.project],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            text=True,
        )
        info = self._rpc("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "scenario"}})
        self.version = info["serverInfo"]["version"]
        self._check_fresh()
        self._notify("notifications/initialized")
        return self

    def __exit__(self, *exc):
        self.process.stdin.close()
        self.process.wait(timeout=10)

    def call(self, name, arguments):
        """Calls a tool and returns its structured content. Raises `ToolError` on a tool error. Counts the call."""
        result = self._rpc("tools/call", {"name": name, "arguments": arguments})
        self.calls.append(name)
        self.arguments.append(arguments)
        for block in result.get("content", []):
            if block.get("type") == "image":
                self.images.append((name, block["data"], block.get("mimeType", "image/png")))
        if result.get("isError"):
            text = " ".join(block.get("text", "") for block in result.get("content", []))
            raise ToolError(f"{name}: {text}")
        return result.get("structuredContent", {})

    def save_images(self, folder):
        """Writes every image a tool returned as `<n>-<tool>.png` under `folder`; returns the paths."""
        os.makedirs(folder, exist_ok=True)
        paths = []
        for index, (tool, data, _mime) in enumerate(self.images, start=1):
            path = Path(folder) / f"{index}-{tool}.png"
            path.write_bytes(base64.b64decode(data))
            paths.append(str(path))
        return paths

    def uses_coordinates(self):
        """Whether any call so far placed a node by hand: an `x` or `y` key anywhere in its arguments."""

        def walk(value):
            if isinstance(value, dict):
                return any(key in ("x", "y") or walk(inner) for key, inner in value.items())
            if isinstance(value, list):
                return any(walk(inner) for inner in value)
            return False

        return any(walk(arguments) for arguments in self.arguments)

    def report(self):
        """One line for the scenario's status history."""
        return f"{len(self.calls)} calls on {self.version}: {', '.join(self.calls)}"

    def _check_fresh(self):
        head = subprocess.run(
            ["git", "-C", str(REPO), "rev-parse", "--short=10", "HEAD"], capture_output=True, text=True
        ).stdout.strip()
        built_from = self.version.split("+", 1)[-1].removesuffix("-dirty")
        if built_from != head and not self.allow_stale:
            raise SystemExit(f"fc-mcp is stale: built from {built_from}, HEAD is {head}. Run `cargo build -p fc-mcp`.")

    def _send(self, message):
        self.process.stdin.write(json.dumps(message) + "\n")
        self.process.stdin.flush()

    def _notify(self, method):
        self._send({"jsonrpc": "2.0", "method": method})

    def _rpc(self, method, params):
        self.next_id += 1
        self._send({"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params})
        while True:
            line = self.process.stdout.readline()
            if not line:
                raise RuntimeError(f"fc-mcp closed during {method}")
            reply = json.loads(line)
            if reply.get("id") == self.next_id:
                if "error" in reply:
                    raise RuntimeError(f"{method}: {reply['error']}")
                return reply["result"]
