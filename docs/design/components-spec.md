# Design components: behaviour spec (rebuild of overrides and sync)

Owner, 2026-12-04: users say Design's components "lack too much and are very bad". The feature stays; its core is
rebuilt from this spec. Whoever writes the code works from this file and our own code only.

Status: spec, nothing built. Rows are numbered (`C1.1`…) so code, tests and the scenario can cite them.

## 0. Why the current core fails

Read in the code on 2026-12-04 (`fc-core/src/components.rs`, `design_tree/apply/components/`):

1. Overrides are a patch map on the instance root, keyed by **layer name path** (`"pill/label"`). Renaming a layer in
   the main, or two layers with the same name, orphans or misdirects them with no warning.
2. Edits from commands other than Design `update` are kept only for the 13 fields `Authored` lists. Opacity,
   effects, paint stacks, auto layout and a part's size are lost on the next sync.
3. A value set back to the main's stays an override.
4. Every board command rebuilds every instance on the board, each with several O(items) walks. The cost grows with
   instances × items.
5. The UI lacks most of what people expect from Figma (section 7).

What stays: the `design_apply` op surface and its MCP tool, `ComponentRole` (main, set, instance, part), component
properties, slots, descriptions, components linked from other pages, the Assets tab and the inspector sections.

## 1. Model

**C1.1** Roles stay as they are: `Main`, `Set`, `Instance`, `Part`. An instance's children are real items, drawn,
exported and read like any node.

**C1.2** A part keeps its own values in its own fields (its `style`, `paint`, `kind` text…). It no longer gets them
re-applied from a patch on the root. `Part` becomes:

```rust
pub struct Part {
    /// The node of the instance's main it mirrors.
    pub source: Id,
    /// The override groups this part sets itself (section 2); every other group follows `source`.
    pub overridden: BTreeSet<Group>,
}
```

**C1.3** The instance root keeps `main`, `source` (nested), `properties` and `main_size`, plus its own
`overridden: BTreeSet<Group>` for the groups it changed on itself. `Instance::own` and `Instance::overrides` (the
path map) go away after migration (C9).

**C1.4** A nested instance (an instance inside a main) becomes, inside each instance of that main, an `Instance`
with `source` set. Its swap, variant and property values are its own fields; they are overrides of the outer
instance when they differ from what the main's nested instance has (groups `swap`, `variant`, `props`).

**C1.5** `Group` is a closed enum, serialized snake_case. Each group names the item fields it covers (one function,
`group_fields`, is the only place that knows the mapping):

| Group | Our fields |
|:--|:--|
| `text` | the text's words (`ItemKind::Text` text) |
| `typography` | `typeface`, `font_size`, text alignment and spacing |
| `fill` | `style.fill`, `paint.fills`, `paint.hidden_fill`, fill token bindings |
| `stroke` | `style.stroke`, `style.stroke_width`, `paint.strokes`, `paint.stroke`, side widths, stroke token bindings |
| `text_color` | `style.text_color` and its binding (texts, icons) |
| `effects` | `paint.effects`, `paint.blend` |
| `opacity` | `transform.opacity` |
| `visible` | `is_hidden` |
| `name` | `name` |
| `corners` | frame/rect radius, `corners`, radius binding |
| `layout` | auto layout padding, gap and alignment (not direction, see C3.2) |
| `size` | `transform.size` when it is not produced by layout or constraints (C2.4) |
| `sizing` | hug / fill / fixed of the part in its parent's layout |
| `clip` | `clips_content` |
| `icon` | an icon's name |
| `media` | a media item's asset |
| `mode` | a frame's `variable_mode` |
| `swap`, `variant`, `props` | a nested instance's main, variant and property values (C1.4) |
| `slot` | a slot copy's content (C6) |

A field added to `Item` later must be put in a group or listed in `group_fields` as "never an override" (a test
checks every field of `Item` is in exactly one of the two).

## 2. How an override is recorded

**C2.1** Commands don't know about overrides. Any command (properties panel, text editing, an MCP tool, Motion)
just edits items. After the command, the sync compares, for each part and instance the command touched, its state
before and after, group by group.

**C2.2** A group that changed and now **differs from the source node** is added to `overridden`. A group that
changed and now **equals** the source is removed: setting a value back to the main's clears the override.

**C2.3** Variables: a group that follows the same variable as the source is not an override, even when the resolved
value differs (a mode switch). Binding a different variable, or unbinding, is one.

**C2.4** Geometry that layout or constraints produce is never an override: a part resized because its parent is auto
layout, an ancestor was resized, or the text is auto-sized.

**C2.5** On a root instance these are its own, never overrides: position, rotation, its size (the `main_size` rule
stays), `name` when renamed, the board's frame membership, lock. `swap`, `variant` and `props` on a root instance are
its own choices, not overrides.

**C2.6** The "before" state is the part and instance items as they were when the command started. Only boards with
instances take it, and only the touched items are compared (the command's changed ids), so a command that touches
no component pays nothing.

**C2.7** Limits stay: at most `MAX_OVERRIDES` overridden groups per instance tree, `MAX_NESTING` levels.

## 3. What can't be changed inside an instance

Checked after the command, before the sync; a refused command is rolled back with the message shown.

**C3.1** Structure is locked outside slots: adding, removing, reordering or reparenting parts is refused ("edit the
main component, or detach the instance first").

**C3.2** Refused on a part: its position or rotation, its constraints, its absolute/in-flow choice, auto layout
direction and wrap. (Padding, gap and alignment are the `layout` group and are allowed.)

**C3.3** **Delete** on a part hides it instead (group `visible`), as in Figma. Delete on the root instance deletes
the instance.

**C3.4** Copying a part out of an instance (copy/paste, drag out) makes a plain node; a nested instance copied out
stays an instance of its own main.

**C3.5** **Copying a main** (copy/paste, duplicate, Alt-drag) pastes an **instance** of it. A variant duplicated
inside its set stays a variant (with a new value, C5.3).

**C3.6** Cycles are refused: a main can't contain, directly, through nested instances or through an instance-swap
property value, an instance of itself. The message names the loop ("Card → Button → Card"). A file that already has
a loop is repaired on open by detaching one instance, and the repair is reported.

## 4. Sync: how instances follow their main

**C4.1** Runs once per board command, after the override recording (C2) and before auto layout, as today.

**C4.2** Only mains whose subtree the command changed are "dirty". Only instances of dirty mains (and the instances
that contain those, outward) are touched. A command on a board without components does no component work, and a
drag of a plain layer does none either.

**C4.3** Matching a main's node to its mirror in an instance, in order: the part whose `source` is that node; else,
after a variant switch or swap, the part whose source has the same **name path in the main** (the main's names,
never the instance's, so renaming a part changes nothing); else a new part with a new id. Ids of matched parts never
change, so selection, comments and Motion tracks on them survive.

**C4.4** Value-only edits on the main (any group of C1.5, no structure change) are copied into every mirror that
doesn't override that group, without rebuilding.

**C4.5** Structure edits on the main (add, remove, reorder, reparent, type change) rebuild the instances of that
main. On rebuild, each matched part keeps its overridden groups' values. A part whose type changed keeps the groups
that still apply and drops the others.

**C4.6** The fast path (C4.4) and the full rebuild must give the same document. A test-only switch forces the full
rebuild; the core tests run the component suite both ways and compare.

**C4.7** Undo: the user's edit, the overrides it recorded and the instances it changed are one undo step (today's
journal already diffs the whole transaction).

**C4.8** Collaboration: instance content is data like any other. The author's command computes it; receivers apply
the result and never re-sync it themselves.

## 5. Variants and properties

**C5.1** A set's variants are its child mains; their values are `MainComponent::variant` (as today). The default
variant is the first one in reading order (top-left).

**C5.2** Picking a variant on an instance points it at the matching sibling: all values equal, else the one that
shares the most. The part matching of C4.3 runs, and an override survives the switch only in groups where the two
variants' nodes were equal. Overridden **text** always survives.

**C5.3** Add variant: from the set or a variant, makes a copy beside the selected one with a new value of the
chosen property ("Default 2"), and puts the value field in edit mode. Available as the canvas "+" button below a
selected variant and in the inspector.

**C5.4** Variant properties: rename, reorder, rename a value, add a value, pick the default (moves that variant to
the top-left). Duplicate combinations are shown as a warning on the set, not refused.

**C5.5** Component properties, as today: boolean (drives `visible`), text (drives `text`), instance swap (drives
`swap`), plus **preferred values** for instance swap and slots (shown first in pickers).

**C5.6** Binding from the layer: selecting a node inside a main shows "Component property" with: create a property
from this field, bind to an existing one, unbind, make slot.

**C5.7** Defaults follow the main: hiding a node bound to a boolean property in the main changes that property's
default; editing the text of a node bound to a text property changes its default.

**C5.8** Expose nested instances: a nested instance in a main can be marked "exposed"; its properties then show on
the outer instance, under the nested instance's name.

**C5.9** Renaming a property keeps the values instances (and nested overrides) have for it.

**C5.10** Several instances selected: the inspector shows the properties they share; values that differ show
"Mixed"; a change applies to all.

## 6. Swap, reset, detach, main

**C6.1** Swap: the instance follows another main. Property values with the same name and kind carry over; overrides
carry over to parts matched by name path (C4.3). Swap picker has a search field, arrow keys and Enter, preferred
values first, then this page, then other pages.

**C6.2** Reset: "Reset all changes" clears every overridden group and property value (root size stays). The
inspector lists the overridden groups of the selected part or instance, each with its own reset. Enabled whenever
anything is overridden, root included.

**C6.3** Detach: the instance and its parts become plain nodes with their current values; nested instances stand on
their own. A nested instance can't be detached alone (as today).

**C6.4** Go to main: selects the main, or opens its page for a linked copy (as today).

**C6.5** Push changes to main: writes the selected instance's overridden values into the main (not its size, swaps,
properties or slot content), then clears them on that instance.

**C6.6** Main deleted: its instances keep their content and show "Main component deleted" with **Restore main
component**, which rebuilds the main from that instance at its old place, reusing the old main id and the parts'
source ids, so every other instance re-links. The trash restores it too.

**C6.7** Select all instances of a main (from the main or from any instance).

## 7. Slots

**C7.1** As today: a frame in a main marked as slot stays empty there; each instance fills its copy. Filling a slot
sets the `slot` group on that copy; "Reset slot" clears it.

**C7.2** Slot content survives every sync and variant switch while the new main still has a slot of that name path.

**C7.3** Slot picker: preferred components first, then all components, then "Reset slot".

## 8. UI (after the kit: `RightPanel/Design/instance`, `Assets/ComponentTile`, `Layers/Row/instance/*`)

**C8.1** Context menu, by selection: frame → Create component; several → Create component, Create multiple
components, Combine as variants; instance → Go to main component, Swap…, Reset all changes, Push changes to main,
Detach instance, Select all instances; main → Select all instances, Add variant.

**C8.2** Instance panel: a header row with the main's name, swap dropdown and icons (go to main, reset, detach,
more ⋯); variant rows; property rows; the overrides list (C6.2). Text property fields send their change when the
field loses focus or on Enter, not per keystroke.

**C8.3** Main / set panel: description, variant properties (C5.4), component properties (C5.5–5.8), instance count
over the whole Design space.

**C8.4** Assets tab: tiles with a thumbnail (rendered off the UI thread and cached), grouped by page; search; drag
into a frame or an auto layout slot; Alt-drop on an instance swaps it.

**C8.5** Layers panel: component, set, instance and slot icons in the component colour; a part shows a dot when it
has overrides.

**C8.6** Shortcuts stay: Ctrl+Alt+K create, Ctrl+Alt+B detach, Ctrl+Alt+Shift+V combine.

**C8.7** Every UI action above is a `design_apply` op (MCP parity). New ops: `component_create_multiple`,
`variant_add` with `beside`, `property_bind`, `instance_reset { groups }`, `instance_push`, `main_restore`,
`instance_select_all` (a query, not an op).

## 9. Migration

**C9.1** Files with the old `Instance::own` and `Instance::overrides` (path map) are converted on open, once: each
path that resolves gets its props written onto the part and the matching groups set in `overridden`; paths that
don't resolve are dropped and counted in the migration report. New file version in `migrate.rs`.

## 10. Targets (my judgment, to confirm)

| Measure | Target |
|:--|:--|
| Board with 300 mains and 2,000 instances (≈20,000 parts): edit a value in a main | ≤ 16 ms to sync (release build) |
| Same board: drag a plain layer | 0 component work per frame |
| Same board: edit a part inside one instance | ≤ 2 ms to sync |
| Structural edit of a main used 200 times | ≤ 50 ms |
| Open the migrated file | every old override that resolved still shows |

## 11. Acceptance tests (core, our own, one per rule)

Each is written from the row it cites.

1. An edit to a part's fill, opacity, effect or text survives a later value edit in the main (C2.1, C4.4).
2. An unrelated main edit still reaches an overridden part (another group) (C4.4).
3. Setting a part's fill back to the main's clears the override (C2.2).
4. Renaming a layer in the main keeps the instance's overrides on it (C4.3).
5. Two layers with the same name: overrides stay on the right one (C4.3).
6. A mode switch on a part bound to a variable is not an override (C2.3).
7. Resizing an instance doesn't record size overrides on laid-out parts (C2.4).
8. Adding, reordering, reparenting inside an instance is refused with the message (C3.1).
9. Delete on a part hides it (C3.3).
10. Copying a main pastes an instance; duplicating a variant in its set adds a variant (C3.5).
11. A cycle through a nested instance and through an instance-swap default are both refused, the loop named (C3.6).
12. A command on a board without components, and a plain-layer drag, run no component sync (C4.2).
13. Add, remove and reorder in the main propagate; matched parts keep ids and overrides (C4.5).
14. Fast path equals full rebuild over a seeded sequence of random edits (C4.6).
15. One undo takes back an edit and every instance it changed (C4.7).
16. Variant switch keeps overrides where variants agree and drops the others; text always kept (C5.2).
17. Add variant beside makes a new value and keeps the set's combinations unique (C5.3).
18. Picking a default variant moves it to the top-left (C5.4).
19. Boolean default follows hiding the bound node in the main (C5.7).
20. Exposed nested properties set from the outer instance (C5.8).
21. Renaming a property keeps instance values, nested ones too (C5.9).
22. Swap carries same-named properties and name-matched overrides (C6.1).
23. Reset one group, reset all, and reset when only the root changed (C6.2).
24. Detach keeps current values; nested instances stand alone (C6.3).
25. Push writes overrides into the main and clears them on the instance (C6.5).
26. Delete a main, restore it from an instance: every other instance re-links (C6.6).
27. Slot content survives a main edit and a variant switch; reset slot clears it (C7.1, C7.2).
28. Migration of a file with path overrides (C9.1).
29. Every `Item` field is in a group or in the "never an override" list (C1.5).
30. The scale board of section 10 meets its targets (bench, release).

## 12. Scenario

**DP-W2 (people, in the app):** build a button component with two variant properties (type, state), a text and a
boolean property and an icon slot; place 20 instances on two pages; override text, fill and icon in five; edit the
main's radius and padding; switch variants; swap one; reset one; detach one; delete and restore the main. Pass when
every override shown before is still there after each step, and nothing needs MCP. Runs after C1–C8 land.

## 13. Build order

1. Core: C1, C2, C3, C4 (with tests 1–15, 29), C9.
2. Core: C5, C6, C7 (tests 16–28).
3. UI: C8.
4. Bench (test 30) and DP-W2.

Things that read components today and must keep working: SVG and code export (slots, properties), `design_render`,
`design_check`, Motion components and variant transitions (`motion/component.rs`, MOA4, MOA9), Draft frame
previews, linked copies from other pages.
