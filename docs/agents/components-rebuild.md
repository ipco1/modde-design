# Design components rebuild, core (2026-12-04)

**Paused (owner, 2026-12-04, night).** The agent was stopped mid-work. Its changes are saved as WIP commit
`d2808432` on branch `t3/design-components-rebuild` (worktree `~/.t3/worktrees/kiroween1/t3-c309a4cf`): 37 files,
about +2,050 / −856 lines, not compiled, not reviewed. To resume, start an agent on that branch with this brief and
ask it to first compile (`scripts/remote-cargo.sh check -p fc-core`) and report which rows are done.

Owner: "empieza a armarlo así mismo porque el actual está malo, spawnea sonnet 5.5 high." One Sonnet 5.5 (high)
agent on provider Kiro SEIS builds the core of the spec. The UI (spec section 8) comes after, once this lands and
the Design panel tracks in flight (`t3/design-right-panel-match`, `t3/design-left-panel`) are merged.

**Spec:** `/home/longrun/.t3/projects/kiroween1/docs/design/components-spec.md` (read it by this absolute path; it is
not in your worktree). It is the only reference: work from it and from our own code. Don't look up other projects'
component code, and don't name any outside project in code, comments, tests or docs.

## Track: core C1–C7 and C9

| Rows | What |
|:--|:--|
| C1 | `Part::overridden`, `Instance` root groups, `Group` enum + `group_fields`, nested swap/variant/props as groups |
| C2 | override recording by before/after diff of the touched parts and instances, cleared when equal to the source, variables, layout-derived geometry, root-owned fields |
| C3 | guards with rollback: structure locked outside slots, refused part edits, delete hides, copy out makes plain, copy a main pastes an instance, cycles named and repaired on open |
| C4 | dirty sync (only instances of changed mains), matching by source then main name path, value fast path, structural rebuild, test-only full-rebuild switch, one undo step |
| C5 | variant switch keeps agreed overrides (text always), `variant_add` beside, variant property edits, preferred values, `property_bind`, defaults follow the main, exposed nested instances, property rename keeps values, several instances (core part: applying to many) |
| C6 | swap carries props and overrides, `instance_reset { groups }`, detach, `instance_push`, `main_restore`, select all instances (query) |
| C7 | slots under the new model, reset slot |
| C9 | migration of the old `own` / `overrides` path map, new file version in `migrate.rs` |

Tests: section 11, rows 1–29, as core tests in `fc-core` (one test per row, named after the rule, citing the row).
Row 30 (the bench) as an `#[ignore]` test with the board of section 10, run once in release and the numbers put in
`docs/HISTORY.md`.

MCP parity: every new op is a `DesignOp` in `design_apply`; update its docs in `crates/fc-mcp/src/tools/design_tree.rs`
and add an MCP test for each new op.

## Files

- Yours: `crates/fc-core/src/components.rs`, `crates/fc-core/src/design_tree/apply/components.rs` and
  `apply/components/`, `crates/fc-core/src/migrate.rs` (new version only), the component parts of
  `crates/fc-core/src/command.rs` (the sync wiring around `sync_components`), `crates/fc-mcp/src/tools/design_tree.rs`
  (op docs) and MCP tests.
- Callers that break when `Instance::own` / `overrides` go away (app inspector `inspector/design/component.rs`,
  `design/components.rs`, Motion `motion/component.rs`, exports, `design_render`, `design_check`): keep them
  compiling and behaving with the smallest change. Note each one under "Requests for the lead".
- Keep working: SVG and code export (slots, properties), Motion components and variant transitions (MOA4, MOA9),
  Draft frame previews, linked copies from other pages.

## Rules

- Load the skills `.kiro/skills/code-style/SKILL.md` and `.kiro/skills/mcp-parity/SKILL.md` first. Read `AGENTS.md`.
- Cargo only through `scripts/remote-cargo.sh` (no local cargo). While working: `check -p fc-core`,
  `test -p fc-core components`. At the end: `clippy --workspace --all-targets` (no warnings in your files) and
  `test --workspace`.
- Commit on your branch at the end (no push, no merge into `main`). No credit to any AI in the commit message.
- Add a `docs/HISTORY.md` entry (newest first): what changed, which rows, tests, bench numbers, what is not done.

## Done means

Rows C1–C7 and C9 built, tests 1–29 pass, the bench numbers recorded, `clippy` and `test --workspace` clean, the
app and `fc-mcp` still build, committed on the branch. Final report: per row built / partial / not built, the test
list, the bench numbers, and "Requests for the lead" (UI changes C8 needs, any API the UI must call).
