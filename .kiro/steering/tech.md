---
inclusion: always
---

# Tech

## Crates

| Crate | Role |
|:--|:--|
| `fc-core` | Document model, every `Command`, queries, journal (author, undo), exports (SVG, HTML/CSS, Tailwind, React, Lottie). No UI dependencies |
| `fc-app` | The egui/eframe desktop app; its binary is `modde-design` |
| `fc-mcp` | MCP server (stdio JSON-RPC), one tool per Command, live through the app's socket |
| `fc-sync` | Collaboration engine without I/O: protocol, room, replica |
| `fc-server` | Room server: WebSocket rooms, invite links, a folder per room |
| `fc-render` | SVG to pixels (resvg) and composition video (MP4, GIF, WebM, PNG sequence) through ffmpeg |
| `fc-fonts` | Installed fonts, the Google Fonts catalogue, font embedding |
| `fc-net` | SSRF-safe HTTP fetches with limits |

**One executable** (owner, 2026-12-04): `modde-design` is the app, `modde-design mcp` the MCP server and
`modde-design serve` the room server. Releases ship it with `ffmpeg`, `ffprobe`, `ffplay` and `cloudflared`, and
nothing else. `fc-mcp` and `fc-server` still build on their own for development and VPSs.

## Rules that hold everywhere

- Every model change is a `fc_core::command::Command` applied by `command::apply`, from the UI
  (`app.dispatch`), MCP and live sessions alike. That gives parity, undo per author and collaboration from one
  place. Skill: `.kiro/skills/mcp-parity/SKILL.md`.
- A Command never carries a local path from another machine; assets travel by content hash.
- Media decodes off the UI thread at the size shown; nothing heavy runs per frame. Skill:
  `.kiro/skills/code-style/SKILL.md`.
- Video and audio need `ffmpeg`, `ffprobe`, `ffplay`; PDF pages need `pdftoppm`; Host on this computer needs
  `cloudflared`. The app looks next to its own executable first (`fc_core::bundled::program`), then on `PATH`.

## Building on this machine

- Every cargo command goes through `scripts/cargo-limited.sh` (one build at a time, 5 cores, 8 GB), or through
  `scripts/remote-cargo.sh` when the brief says remote builds only. Windows: `scripts/cargo-limited.ps1`.
- While working: `check -p <crate>` and `test -p <crate> <filter>`. Once at the end: `clippy --workspace
  --all-targets` and `test --workspace`.
- A scenario copies `target/debug/fc-mcp` to `/tmp/fc-mcp-<branch>` and passes it as `FC_MCP`; the runner refuses a
  binary whose `serverInfo.version` isn't `HEAD`.

## Done means verified

```bash
scripts/cargo-limited.sh clippy --workspace --all-targets   # no warnings in files you touched
scripts/cargo-limited.sh test --workspace                   # plain cargo test only covers fc-app (default-members)
```

Run the app (`scripts/cargo-limited.sh run -- /tmp/fc-test`) when the change is visible. Say what you verified and
what you could not. Then run the scenario it serves (`docs/ROADMAP.md`; agent scenarios through
`scripts/scenarios/`), record its status there, and add an entry to `docs/HISTORY.md` (newest first). Tick
`docs/TODO.md` and spec tasks only for a passing scenario.
