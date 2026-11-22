# Lead notes for the final looker (cross-agent follow-ups found while merging phase 2)

- Two origin concepts: A8 `Item.origin` (fc_core::origin::Origin) and A9 `Item::image.origin` (ImageOrigin). Unify.
- A5 and A8 each parse Google Maps URLs; keep one. A5 paste URL should call web::add_url.
- A9 `Item::image` sits beside ItemKind::Media; could move into the variant.
- A9: ImageStackCreate/Split don't check locked items; item_create doesn't validate media asset ids.
- Sync: image crop/adjust not shared between synced copies (ponytail in sync.rs).
- DR5.3.8 page outside a board needs a project-level page home + A1 tree row; A2 deep link should open pages (A7 requests).
- A1: page editor should call resume::note_document_opened (Recent docs); dashboard thumbnail could reuse A2's board thumbnail.
- A12: need a Command + MCP tool to add people to the workspace (assignees only 'Me'). A12 task text and PartEdit now has ws: use project colours in task text.
