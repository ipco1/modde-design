---
inclusion: always
---

# Tech

- Rust workspace: `fc-core` (model, Commands, no UI deps), `fc-app` (egui/eframe desktop app), `fc-mcp` (MCP server,
  stdio JSON-RPC), `fc-net` (SSRF-safe HTTP fetches).
- Every model change is a `fc_core::command::Command` applied by `command::apply`. The UI only emits Commands, and
  `fc-mcp` exposes each one as a tool. Skill: `.kiro/skills/mcp-parity/SKILL.md`.
- Code style and performance rules: `.kiro/skills/code-style/SKILL.md`.
- Video and audio need `ffmpeg`, `ffprobe`, `ffplay` on `PATH`; PDF pages need `pdftoppm`.

## Done means verified

```bash
cargo build --workspace
cargo clippy --workspace --all-targets   # no warnings in files you touched
cargo test --workspace                   # plain cargo test only covers fc-app (default-members)
```

Run the app (`cargo run -- /tmp/fc-test`) when the change is visible. Say what you verified and what you could not.
Then run the scenario it serves (`docs/ROADMAP.md`; agent scenarios through `scripts/scenarios/`), record its
status there, and add an entry to `docs/HISTORY.md` (newest first). Tick `docs/TODO.md` lines only for a passing
scenario.
