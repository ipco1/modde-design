# Design: one place, one flow

## Overview

The flow works because there is one model under all three modes. A project is one workspace; Draft boards and
design spaces are boards in one tree; a composition is a Design frame with time; a Draft preview card points at a
frame. Every change is a `Command` with an author, whether it comes from the UI, MCP or a live session.

```text
 Project (workspace.json + assets/<hash>)
 └─ Draft board ─────────────── cards: images, videos, notes, swatches, fonts, story scenes, tasks, comments
    ├─ design space card ──┐
    ├─ preview card ───────┼──► points at (board, frame); plays the frame's composition
    └─ Design board (BoardKind::Design)
       └─ pages → frames ─── nodes, auto layout, components, variables, comment pins
                  └─ composition (Motion) ── time layers → tracks → keys, relative to the Design values

 egui app ──┐                                   ┌── fc-mcp (stdio; the user's agent)
 fc-server ─┼── Command (author, txn) ─► apply ─┼── journal ─► undo per author, trash, versions
 (room)     ┘                                   └── fc-sync replica ─► other members
```

## Seams between modes

| Seam | Mechanism | Where |
|:--|:--|:--|
| Draft → Design | A design space is a child board of kind Design with a card on its Draft board; the card's thumbnail is a render of its content | `fc-core/src/workspace.rs` (`BoardKind`), `space_card.rs`, app `canvas/cards/board.rs` |
| Mood board → variables and images | `moodboard_read` returns swatches, asset ids and font cards; Design image fills and image nodes take an asset id; fonts are carried by `fc-fonts` | `fc-mcp/src/tools/`, `fc-core/src/variables.rs`, `crates/fc-fonts/` |
| Design → Motion | A composition lives on a frame and keys are offsets from the Design values (`motion/composition.rs`), so editing the design moves the animation with it and an entrance ends on the design | `fc-core/src/motion/`, app `design/export.rs` ("Animate in Motion"), `motion/` |
| Design / Motion → Draft | `ItemKind::FramePreview { board, frame }`: a pointer, not a copy. `draft_board_above` and `placement` pick the board and the spot; the card renders the still frame or plays the composition through the media budget; a missing frame paints its reason | `fc-core/src/kinds/frame_preview.rs`, tool `frame_send_to_draft`, app `canvas/cards/frame_preview.rs`, `media/frame_preview.rs`, `motion/lightbox.rs` |
| Where am I | Breadcrumb Project / File / Page / Selected frame; Back to Draft; back/forward history | app `breadcrumb.rs`, `boards/`, `design/mod.rs` |

## Feedback and teamwork

| Part | Mechanism | Where |
|:--|:--|:--|
| Comment threads | `CommentThread` with a presentation (pin at a point or an area, tied to the frame under it via `container_at`), messages, reactions, resolved, unread per person; Motion threads carry a `time` (instant or stretch, layer) | `fc-core/src/kinds/comment.rs`, tools `comment_*`, app `canvas/comment_mode/`, `canvas/comments_panel/`, `motion/` |
| Live session | Clients send Commands to a room; the server orders and broadcasts them; each client's replica applies them in that order. Assets travel by hash | `crates/fc-sync/`, `crates/fc-server/`, app `collab/` |
| Hosting | modde.design when `/.well-known/modde` answers; Host on this computer runs `modde-design serve` and the bundled `cloudflared`; a self-hosted server only by invite link or config key | app `collab/http.rs`, `collab/host.rs`, `topbar/share/live.rs` |
| Presence | Cursors in each member's colour with a name; an agent's cursor marks it working | app `collab/presence.rs`, `canvas/agent_cursor.rs` |
| Authorship | `Author` on every journal entry; undo per author; an agent turn is one transaction | `fc-core/src/journal.rs`, `author.rs`, `history.rs` |

## Decisions

- **Pointers across modes, not copies.** The preview card, image nodes and compositions refer to what they show
  by id. A copy would drift from its source the first time someone edits it, and the flow would break silently.
- **Relative keys.** Motion keys are offsets from Design (0 = as designed), so a layout change in Design never
  needs re-keying and the last frame of an entrance equals the design.
- **Commands for collaboration.** A live session replays the same Commands the UI and MCP emit, so collaboration,
  undo and parity have one source.
- **Comments are content.** Threads are items in the document, so they sync, undo, show in search and reach MCP
  like everything else.
- **Show only what works.** The Share window lists modde.design only when it answers; nothing ships disabled.
- **"Use board palette" is a proposal** (lead's judgment, flagged): today only agents turn a palette into
  variables (DA7). A one-click action for people closes the same seam.

## Error handling

- A preview card whose frame or design space is gone paints the reason instead of failing.
- A guest's Command that names a local path is refused; assets are fetched by hash and checked against it.
- Joining with a bad or revoked invite must say why and leave the project as it was (not checked by hand yet).
- Missing fonts are listed (`design/missing_fonts.rs`) and replaced for drawing, never silently swapped in the file.

## Testing strategy

- Core test per Command and MCP test per tool (skill `mcp-parity`); headless app tests for each seam (design space
  card, Send to Draft, lightbox, comment mode, Join).
- Agent scenarios already cover parts of the flow: DA7 (mood board → design), MOA1 (design → motion), MOA2 (export
  and Send to Draft), MOA4 (animated components).
- New scenarios this spec needs, to add to `docs/ROADMAP.md` when first run:
  - **FL1 · The whole flow by hand** (new): from an empty project, collect 10 references, open a design space,
    build a card from the board's palette and pictures, animate it, send it to Draft, and present the board.
    Targets: ≤ 20 minutes, no file leaves the project, ≤ 3 "how do I…?", friction log.
  - **CO1 · Two people, two machines** (new): host on this computer, a friend joins from the invite link, both edit
    one board and one frame, the friend leaves three comments, the host resolves them. Targets: edits show on the
    other machine within 1 s, nothing lost, undo stays per person.
  - **FL2 · The agent takes one step** (new): with a person in the app, the agent animates the frame the person just
    designed and sends it to Draft. Targets: ≤ 6 calls, shows live, one undo step.
- PL2 (install from the README on a clean machine) and SU1 (the video, using the sample project) close the spec.
