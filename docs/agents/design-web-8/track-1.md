# Track 1 · Slots and component docs (G9.1, G9.5, G3.4, G9.6, G10.3)

Written, not compiled (run rule: no cargo in the tracks). The lead compiles once at the end.

## What was built, per row

| Row | Status | What |
|:--|:--|:--|
| G9.1 Slots: create | done | `Frame::slot: bool` (`kinds/frame.rs`). `design_apply` op `{"op": "slot", "node", "slot": true\|false}` marks / unmarks an **empty frame inside a main** (also unmarks: G9.9 comes with it). Refused: not a frame, section/slice, outside a main, a copy of another page's main, a frame with content, an instance's copy of a slot. A slot stays empty in the main: `insert`/`move`/`paste` into it is refused (`can_hold`). `design_read` gives `slot: true` on the frame, in the main and in every instance. |
| G9.5 Slots: add and edit content in an instance | done | The instance's copy of the slot (a `Part` with the flag) holds the instance's own nodes. `sync_instance` rebuilds the part from the main and **keeps the nodes inside it** (moved along if the slot moves, per-child layout settings kept, an instance put in a slot is rebuilt after the outer one). Inspector: Slot section on the slot's copy with "Add <main>" rows (first 6 mains of the page) and "Clear content"; layers drop through `move`; paste through `items_design_paste`. |
| G3.4 Replace nodes inside an instance | done (web-cut size) | Only inside a slot: `insert` with the slot (or a frame in it) as `parent`, `move` into/out of/between slots, `copy`, `delete`, `replace` work on slot content; `{"op": "slot", "node": <slot in the instance>, "children": [...]}` replaces everything in one call (`[]` clears). `replace`, `move` and `delete` on any other node of an instance are still refused (message now says what slot content allows). `check_parent` of the design paste lets a paste into a slot through. |
| G9.6 What can change on the slot layer | done | One rule: the slot part's place, size, auto layout, grid cell and constraints follow the main (`update` on it, and an `instance_set`/`copy`/insert `overrides` path that reaches a slot, refuse `x y width height min_width max_width absolute layout gap padding align justify columns rows row_gap grid_* column_span row_span cell_align_* constraints`). Fill, stroke, opacity, radius, effects stay per-instance overrides (Figma's rule; web-cut says only "layout follows the main"). |
| G10.3 Description | done | `MainComponent.description` and `ComponentSet.description` (optional, 2000 chars). Set with `description` on a `component`/`component_set` node (`ComponentSpec`), or `component_properties` `{"node", "description"}` (`""` removes; trimmed). `design_read` returns it as `component.description` on the main, the set, and its instances. Inspector: a Description field (commit on Enter/blur) in the Main component and Component set sections. A linked copy copies it with the role. |

## For the React export track (Track 2): the names

All in `fc_core::components`:

- `slots(doc, &tree, root) -> Vec<Id>`: the slot frames of a main, or of an instance (its copies), tree order; not those of nested instances.
- `slot_of(doc, &tree, node) -> Option<Id>`: the closest slot a node is, or sits inside (so a node of a main is "markup" when `None`).
- `slot_content(&tree, slot) -> &[Id]`: the nodes right inside a slot (empty in a main; the instance's own in an instance).
- `is_slot(item)`, `is_slot_part(item)`; `MainComponent::description`, `ComponentSet::description` for the doc comment.
- HTML export needs no change: an instance's parts and its slot content are ordinary items under the slot's copy, so they render in place.
- In a main a slot frame is `{children}`; in an instance usage, `slot_content(&tree, copy)` is the JSX children.

## Files

Core: `components.rs` (model, `slots`, `slot_of`, `slot_content`, `is_slot*`, `make_plain`, `outer_instance` stops at a slot), `kinds/frame.rs`, `design_tree/apply.rs` (`DesignOp::Slot`, guards), `design_tree/apply/components.rs` (`can_hold`, detach), `.../components/slots.rs` (new: `SlotOp`, rules), `.../components/sync.rs` (content kept), `.../components/properties.rs` (`description`), `.../components/spec.rs`, `design_tree/mod.rs` (`Node.slot`), `items/clip/design.rs` (paste into a slot).
App: `inspector/design/component.rs`, `.../component/slots.rs` (new), `.../component/properties.rs` (one literal), `canvas/overlays.rs` (`paint_slots`).
MCP: `tools/design_tree.rs` (guide text; the tools are `design_apply` / `design_read`, so no new tool and `tool_name()` is untouched). Inventory rows added to `.kiro/skills/mcp-parity/SKILL.md`.

## New Commands and tools

None at the top level: `DesignOp::Slot(SlotOp)` inside `design_apply`; new fields `description` (`component_properties`, component node) and `slot` (`design_read` node).

## Tests written (not run)

- `design_tree/apply/components/slot_tests.rs` (core): marking + read + `slots`/`slot_of`; marking rules and a slot staying empty in the main; fill, main edits (title text, slot gap) keep content and ids; free content (`insert`, `delete`, `move` between instances, `replace`), other nodes still refused, layout props refused on the slot (update and override), fill allowed; an instance put in a slot follows its own main and the card; undo/redo, copy-paste of an instance with content, paste into a slot (and into the instance refused), detach; description set / trimmed / cleared / too long.
- `crates/fc-mcp/tests/component_slots.rs`: the same flow over MCP (mark, fill, main edit, refusals, clear + undo), and the description.

## Ponytails

- Invented UI (`// ponytail:` in code): slot stripes + dashed violet outline on canvas (`paint_slots`), the "Add <main>" rows (first 6 mains, no picker), the Slot section copy.
- Slot content authored inside a nested instance that sits in a main (`card/footer` slot, filled in the main) is not copied to new instances of that main; each instance fills its own.
- The layout rule does not check an override path that goes through a nested instance to its slot.
- Unmarking a slot, or deleting it in the main, drops the instances' content with it (one undo step brings it back).
- Dragging a layer into a slot on the canvas itself (not the layers panel) was not touched: it goes through the existing frame-drop path.

## Requests for the lead

- Compile watch-list: `Frame` got a field (all literals use `..Default`); `MainComponent`, `ComponentSet`, `NodeComponent`, `ComponentPropertiesOp`, `Node` got fields (the only literals found are fixed); a new `DesignOp` variant (exhaustive matches in `describe` and `DesignCommand::items` are done; other tracks adding variants will conflict in the same three places in `design_tree/apply.rs`); `Run::slot_op` is named so because `Run::slot` already exists.
- The Pencil kit has no slot frame look or Slot panel: this needs the owner's call (flagged above).
- `docs/design-funciones.md` G9/G3.4/G10.3 rows and `docs/TODO.md` ticks only after a person has used it by hand.
