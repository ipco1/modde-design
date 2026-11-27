# Run brief: Design v2, an agent-first MCP and a usable Design mode

The owner's verdict on Design after a real session: "the product is bad, the experience is bad". The study of that
session is `docs/agents/frankencanvas-mcp-estudio.md` (Spanish, the owner's; read all of it). Same brief, same guide:
Frankencanvas took ~340 MCP calls, ~190 loose items, coordinates computed by hand and no way to see the result;
Pencil took ~19 calls with frames, auto layout, tokens, icons and PNG checks.

**Goal of this run:** the acceptance test in §7 of the study passes: the same *Customers* screen (1440×1024) in
**≤ 20 MCP calls**, 0 hand-computed coordinates, everything inside its frame, three font weights, icons, tokens with
light/dark, checked with a render before delivery. And a person using Design in the app feels it works like Figma.

## What is already on `main` and why the session didn't see it

The session's MCP server was a stale `target/debug/fc-mcp` built before Design merged, so F1 (`unknown variant
Frame`) is a stale binary, not a missing feature. On `main` today: `ItemKind::Frame`, `frame_create` (presets),
`frame_update`, auto layout (`layout_set`, `layout_child`, `layout_wrap`, `layout_remove`), `text_typography`
(line height, letter spacing, align, auto width / auto height / fixed), `item_style` with `font_family` and
`font_weight`, groups, masks, paint (gradients, image fills, effects), polygons, vector editing, booleans,
`export_svg`, ruler guides. Containment in frames is **geometric** (`kinds/frame.rs`), and auto layout frames name
their children.

What is still true of the study: no explicit parent on create, no relative positions, no batch, style not on create,
raw RGBA (no tokens), no icons, no render the agent can see, no layout problem check, `board_read` too big, `Ellipse`
as a bare string fails, rects have a default stroke, `arrange_align` only to the group's box, tools are one-op-each and
hard to discover (208 tools).

## Shape of the new MCP (lead's design; agents may refine, say what and why)

Like Pencil (`batch_design`, `batch_get`, screenshots, variables) and Figma's plugin API (a node tree with
parents, auto layout, `layoutSizing` fill/hug/fixed, variables with modes):

1. **A node view of a design space.** Every item in a design board is a node with `id`, `name`, `type`
   (`frame`, `text`, `rect`, `ellipse`, `polygon`, `path`, `image`, `icon`, `group`), `parent`, `x`/`y` **relative to
   the parent's top-left**, `width`/`height` as a number or `"fill"` / `"hug"`, layout props on frames, style with
   token references. Positions in the existing model stay centre/world; the conversion lives in one fc-core module
   (`design_tree/`), tested both ways.
2. **Explicit parent in Design.** A node's parent is stored, not guessed: `Item::parent` (or a frame's child list)
   for frames and groups, with order = z-order inside the parent. Geometric containment stays only as the default
   when the app drops an item over a frame. Migration: existing design boards get their geometric parents written
   once on load (file version bump in `migrate.rs`).
3. **`design_apply`**: one call, many operations, one undo step, all-or-nothing with a clear error naming the
   operation. Operations: `insert` (a whole subtree with children, returns a `name → id` map), `update`, `move`
   (re-parent, index), `delete`, `copy` (with overrides), `replace`. Nodes in the same call reference each other by a
   local name (`"@sidebar"`). Each op maps onto Commands inside `fc-core` (MCP parity: the UI emits the same
   Commands). A JS `execute` tool (Pencil style) is **out** for now: no JS engine dependency; revisit if the
   declarative ops can't hit ≤ 20 calls.
4. **`design_read`**: the tree, compact by default (id, name, type, bounds, parent, children), with `ids`, `depth`,
   `fields`, `within`, and `problems` per node.
5. **`design_render`**: PNG of a node or a region as an MCP **image content** block, live or offline: rasterize the
   SVG export with resvg (already a dependency of the app; move or share it so fc-mcp can use it). Scale parameter,
   a size budget.
6. **`design_check`**: problems without looking: text that overflows or is clipped, nodes outside their parent,
   overlaps between siblings in a non-layout frame, missing fonts, icons not found, contrast below 4.5:1 for text.
7. **Variables (tokens)**: project variables (colour, number, string) with modes (light, dark), referenced from
   fills, strokes, text colours, radii, gaps and paddings (`"$surface"`), a mode per design board or frame, MCP
   `variables_set` / read, and SVG export resolves them.
8. **Icons**: an `Icon` item (`library: "phosphor"`, `name`, `size`, colour or token), using the 1,512 vendored
   Phosphor SVGs (owner rule: Phosphor regular), `icon_search`, and a clear error for an unknown name with
   suggestions.
9. **Text**: `text_growth` (`auto`, `fixed_width`, `fixed_size`) honoured on create; the measured size comes back in
   the outcome and in `design_read` (measuring needs font metrics in fc-core or fc-mcp: use the same fonts the app
   uses; `ab_glyph`/`fontdb` or the egui font data, decide and say why).
10. **Small fixes**: `Ellipse` and every unit variant accepted as a string or an object; new rects/ellipses without a
    default stroke; `board_read` compact and filterable (F11); `align_to` an item with an `inset` (F14); check F15
    (tree lists a board that `board_read` says doesn't exist).
11. **Discoverability**: MCP `instructions` in `initialize` and a `design_guide` resource/tool that explains the
    workflow (design_apply → design_check → design_render); `serverInfo.version` includes the git commit so a stale
    binary is visible; README section on keeping `target/debug/fc-mcp` fresh.

## The app side (Design UX)

Nobody has used Design by hand yet. It must feel like Figma, in this order:
- Frame tool drag; drop into a frame re-parents (explicit parent); dragging out of a frame un-parents; the layers
  panel shows and edits the real tree (drag to re-parent, reorder inside a parent).
- Selection like Figma: click selects the top-level node inside the frame, double-click goes deeper, Ctrl/Cmd+click
  selects the deepest, Shift+Enter selects the parent, Enter the children; hover outlines; 8 resize handles; rotate
  outside corners; Shift keeps ratio, Alt from centre.
- Smart guides and snapping to siblings, the parent's edges and centre, spacing guides; distances with Alt.
- Text: click to type, Enter/Esc to leave, auto width by default, resize the box switches to fixed width.
- Properties panel after Figma UI3 / the kit's G-03: position relative to the parent, W/H with fill/hug/fixed,
  auto layout section (direction, gap, padding, alignment matrix), fill/stroke/effects with token pickers, text with
  family, weight, size, line height, letter spacing, alignment.
- Variables window (G-11), icon picker, colour picker with tokens.
- Canvas: frames labelled with their name above them, selection colours from the kit, smooth zoom; no lag with 500
  nodes in a design space.

## Rules

Everything in `docs/agents/ui-kit-run.md` "Setup" and "Rules" still applies (own worktree and branch, commit on your
branch, MCP parity with Commands + tools + tests, code-style skill, English in files, no `cargo clean`, no release
builds, no `cargo fmt`, screenshots of the app window only). The owner asked for speed over exhaustive checks:
build, clippy, tests, and one run of the acceptance test (for the MCP agent) or one look at the app (for the UX agent).
