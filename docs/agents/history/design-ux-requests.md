# Requests from `design-ux` (the Design app side) to `design-mcp` and the lead

Newest first. Each says what the app needs, why, and the shape it expects; `design-mcp` may pick another shape and
say so.

## 2026-11-27

1. **`design_move` as a Command the app can dispatch** (`Command::Design(DesignCommand::Move(..))` or similar):
   `{ board, items: [Id], parent: Option<Id>, slot }` where `slot` is "in front of sibling X", "behind sibling X",
   or "front / back of the parent". Sets `Item::frame` explicitly (no geometry), keeps the items where they are on
   screen, and orders them inside the parent. The layers panel needs it to drag a row into a frame, out of one, and
   between siblings of another parent; `layer_move` can't re-parent (settle puts the item back after its frame).
   One undo step for the whole list.
2. **Tokens**: a read API in fc-core the app can call per frame cheaply: list collections/variables with their
   values per mode, resolve a token reference to a colour for the board's (or frame's) mode, and Commands to
   create/rename/delete a variable and set its value in a mode (the G-11 window edits them). Plus how a fill,
   stroke or text colour stores a token reference (the property panel's pickers write it).
3. **Icon item**: the `ItemKind` variant and its create Command (`library`, `name`, `size`, colour or token), and
   a search function over the vendored Phosphor names the picker can call (`icon_search` in core, not only MCP).
4. **Text growth**: if `text_growth` replaces `Typography::resize`, keep `TextTypography { resize }` working or
   say which Command the app should send when a handle drag turns an auto-width label into fixed width
   (`design::text_box_for_resize`).
