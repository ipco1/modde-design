# Scenario scripts

Agent scenarios from `docs/ROADMAP.md`, run against `fc-mcp` over stdio. Each script builds on `mcp_session.py`,
which refuses a binary that wasn't built from the current commit (`serverInfo.version`), counts the tool calls and
saves the images tools return.

```bash
cargo build -p fc-mcp
python3 scripts/scenarios/<scenario>.py      # prints the call count; renders go under target/scenarios/<Id>/
```

Use a throwaway project under `/tmp`, keep the script in the repo, and write the result in the scenario's status
history (`docs/scenarios/<Id>-*.md`) and in the ROADMAP table: date, commit, numbers.
