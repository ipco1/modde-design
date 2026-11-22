# Phase 2 history entries

Each phase 2 agent writes its `docs/HISTORY.md` entry here, as `<agent>.md` (for example `dr4-lock.md`), instead
of editing `docs/HISTORY.md`. Every branch would otherwise conflict at the top of that file. The lead folds these
files into `docs/HISTORY.md` at the merge, newest first, and deletes them.

Use the same shape as the entries in `docs/HISTORY.md`:

```markdown
## 2026-11-23 · <what you built> (<spec ids>), agent <name>
- What changed and where.
- Decisions and `// ponytail:` shortcuts.
- Verified: build, clippy, tests (counts), app run or not. Not verified: ...
```
