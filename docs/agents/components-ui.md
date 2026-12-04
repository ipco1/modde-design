# Design components UI (spec section 8), 2026-12-05

The core (spec C1–C7, C9) is on `main` since `9b9eccd9`. This track builds the app UI on top of it. One Sonnet 5.5
(high) agent on provider Kiro SEIS, its own worktree, remote builds only.

**Spec:** `/home/longrun/.t3/projects/kiroween1/docs/design/components-spec.md`, section 8 (and the rows it cites).
**Design:** Pencil `modde ui.pen`, frame `05d · Design components system` (`oYO7i`); PNG
`/home/longrun/.t3/projects/kiroween1/docs/design/interfaz/componentes/oYO7i.png`. Read nodes through the Pencil MCP
(`get_app_state`, then `execute` with `Get`/`TakeScreenshot`); never edit the .pen file. Match it in both themes.

## What to build

| Kit node | Spec | Where |
|:--|:--|:--|
| `ContextMenu/Design/{Selection, Main component, Instance, Layer in instance}` | C8.1, C3.3 | `canvas/menu.rs` (component group of the Design layer menu) |
| `Props/Instance` default / changes / mixed / missing | C6.2, C6.6, C5.10, C8.2 | `inspector/design/component.rs` (+ `component/`) |
| `Props/ComponentMain` main / set | C5.3–C5.5, C8.3 | same |
| `Props/ComponentProperty` unbound / bound / slot | C5.6, C7 | `inspector/design/component/slots.rs`, new `binding.rs` |
| `Popover/SwapInstance` | C6.1 | `inspector/design/component/variants.rs` (swap row) |
| `Popover/SlotFill`, `Popover/EditProperty` | C7.3, C5.5 | `inspector/design/component/` |
| `Canvas/AddVariant` and the set on the canvas | C5.3 | `canvas/overlays.rs` |
| `Layers/Row/Component parts` (set, slot, part, part-overridden) | C8.5 | `design/layers.rs` |
| `Notice/FileNotes` | C3.6, C9 | shown once when a file opens (`Workspace::open_notes`); ask the lead if it needs `app.rs` |
| Assets tiles with thumbnails, drag into auto layout, Alt-drop swaps | C8.4 | `design/components.rs`, `design/assets.rs` |

Ops the UI sends (all exist in `design_apply`): `instance_reset { groups, properties }`, `instance_push`,
`main_restore`, `property_bind`, `variant_add { beside }`, `variant_set { make_default }`, `component_properties`
with `preferred`, `slot` with `preferred`, `component_create_multiple`, `instance_set { exposed }`; query
`component_instances`; `design_read` gives `component.overridden` for the layer dot. Several instances: one
`instance_set` per instance in one `design_apply`; "Mixed" from reading each one's `component.properties`.

Rules from the spec: text property fields send on Enter or blur, never per keystroke. Reset all is enabled whenever
anything is overridden, root included. Delete on a part hides it. Copying a main pastes an instance (core does it;
check the UI path goes through the core). Thumbnails render off the UI thread and are cached (code-style skill).

## Rules

- Read `AGENTS.md`, load `.kiro/skills/code-style/SKILL.md` and `.kiro/skills/mcp-parity/SKILL.md`.
- Never name an outside project anywhere.
- Cargo only through `/home/longrun/.t3/projects/kiroween1/scripts/remote-cargo.sh` (run it from your worktree).
  While working: `check -p fc-app`, `test -p fc-app components`. At the end: `clippy --workspace --all-targets` and
  `test --workspace`.
- App tests (harness in `design/canvas_tests.rs`) for each menu entry, the reset per group, the swap picker keys,
  add variant, delete-hides and the layer dot.
- Flag invented UI with `// ponytail:`. Commit often on your branch; no push, no merge. `docs/HISTORY.md` entry.

## Done means

Every row above built and matching the kit in both themes, tests added and passing, `clippy` and `test --workspace`
clean, committed. Final report: per row built / partial / not built, tests, what needs a person to try (DP-W2,
spec section 12), and "Requests for the lead".
