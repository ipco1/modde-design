# T6 · Inspect a locked design and jump to a layer

A designer locks their board while reviewing an agent's work. The designer can select and inspect a
layer without changing it. The agent can open that layer by a copied `fc://` link and keep editing
through its separately configured access. The lock belongs to the window, not the file.

## Targets

- In at most 8 calls across two fresh MCP sessions, file a project in Drafts, reopen the workspace
  and move the project back. It appears in exactly one filtered list and keeps its id and status.
- At most 12 MCP tool calls: create one Design board and one layer, lock it, resolve a copied link,
  reject two malformed links, verify the live view is still intact, submit one agent edit, and unlock.
- The live status reports the board, selected item and lock. A rejected link leaves both board and
  selection unchanged. No filesystem target can come from an activation URI.
- In 2 Windows MCP calls with the writer lease unavailable and no live pipe, refuse a fallback edit
  and verify the saved project is unchanged.
- In 3 live calls open two different document tabs and close the active one; the neighboring
  document is active afterwards.
- In the app, select from the canvas and the layers panel while locked; inspect properties; try a
  drag, an inspector edit, Delete, Undo and Paste. The board remains unchanged. Switch boards and
  return: the first is still locked and the other is editable. The cursor identifies only a local
  agent; roles, remote cursors and cursor chat require a server.
- For files, open a second local workspace without replacing the first. Keep each project's state
  independent. On Windows, registration is an explicit reversible local action, never an MCP tool.
  Do not enable the handler on a shared workstation during automated validation.
- The Windows scenario invokes the registered command's arguments directly, without registering anything:
  one extra process focuses an item in the existing writer, then two native windows answer separately.

## Run

On Windows, run the approved `remote-cargo.ps1` with
`--out target\remote-win-design-ab-t6 build --target x86_64-pc-windows-gnu -p fc-mcp -p fc-app`.
Set `FC_MCP` and `FC_APP` to the downloaded `fc-mcp.exe` and `frankencanvas.exe` and run
`python scripts\scenarios\design_files_presence.py`. The script creates an isolated project. It does not
register an OS protocol or simulate human interaction. `--drafts-only` runs the independent offline
filing and Windows writer-lease slices. The optional `--headless-fixture` accepts the Windows
`fc-app` test binary in `FC_APP` in place of the desktop
executable. It exercises the live protocol but not painting or human interaction.

Windows `--drafts-only` (2026-12-02): passed on `0.1.2+6e048174ec-dirty`. Drafts took 8 calls
across two fresh MCP processes. The writer-lease check took 2 calls with no pipe: the edit was
refused and the saved project was unchanged. This used the remote build snapshot taken before the
additional recent-list guard and item-focus regression test.

Windows `--headless-fixture`: passed with fresh `fc-mcp` `0.1.2+6e048174ec-dirty`. Drafts took 8 calls
across two MCP processes. Locked review took 11 calls: two malformed links rejected with the same
selection, one agent edit accepted. Document tabs took 3 calls, with the neighbor active after close.
Desktop startup, native file opening and human review were not tested.

Integrated Windows desktop build `0.1.2+9597f02501-dirty` (2026-12-02): all five automated slices
passed. Filing took 8 calls, the writer lease 2, locked review 11, and tabs 3. One activation process
focused the exact board and item in the existing writer. Two app windows answered independently
with their own project lists. Workspace Clippy and tests passed on the remote Linux builder.

## Desktop scope

The Windows app owns the writer lease from before load through the last autosave. Local dispatch,
history and import entry points respect the window's locks; authorized agent commands use their
separate access-controlled path. Open Project chooses `workspace.json` and starts a separate window.
Settings can enable and disable the same-user `fc:` handler without replacing an existing handler.
External links target only the workspace configured for startup. Public viewers, roles, remote cursors
and cursor chat need a server. Manual picker, registration and locked-board review are still open.
