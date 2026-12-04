# Requirements: the Kiroween cut

## Introduction

The first cut of Modde (code name Frankencanvas) for Kiroween 2026 (deadline 2026-12-04). This spec formalises the
"Kiroween cut" in `docs/TODO.md` (written 2026-11-23); the `DRx.y` ids point at the owner's Draft spec backlog there.
It covers the parts: the mood board, the operation log, MCP, collaboration, SVG export (Requirement 5, added
2026-11-23, `Kx.y` ids from part K of `docs/design-funciones.md`) and a basic Design mode (Requirement 6, added
2026-11-26). Motion became a launch mode on 2026-11-30 (`docs/motion-funciones.md`, scenarios MOA/MOP).

The seams between the parts (Draft → Design → Motion → back to Draft), feedback and teamwork are in the successor
spec, `.kiro/specs/one-place/`.

## Requirements

### Requirement 1: Mood board

**User Story:** As someone collecting references, I want to drop images, GIFs, videos, links and notes on one board,
so that I can see a project's look in one place.

#### Acceptance Criteria

1. WHEN the user drops or pastes one or many images, GIFs or videos THEN the system SHALL add them as cards near the
   drop point, copied into the project folder and deduplicated by content hash.
2. WHEN a board holds 100+ images, 20–30+ videos and 40+ GIFs THEN the system SHALL stay interactive: media decodes
   off the UI thread, at the size shown, with a playback budget for videos.
3. WHEN the user pastes a URL THEN the system SHALL create a link card with title, description and preview (DR5.4).
4. WHEN the user picks "Extract palette" on an image THEN the system SHALL create 5–8 swatches of its main colours
   (DR5.11.3).
5. WHEN the user applies masonry THEN the system SHALL lay cards out in equal-width columns, images keeping their
   aspect (DR4.11.4).
6. The board SHALL support labels (DR7.4), file cards (DR5.7), to-dos with due dates and assignees (DR5.13, DR8.1,
   DR8.3), captions (DR5.5), headings (DR5.2), lock (DR4.8) and copy/cut/paste (DR4.5).
7. WHEN a board contains sub-boards THEN each board card SHALL show a content summary and a thumbnail (DR2.2.2,
   DR2.2.8).

### Requirement 2: Every change is an operation

**User Story:** As a user working next to an agent, I want every change recorded with its author, so that I can undo
my own work or the agent's whole turn.

#### Acceptance Criteria

1. WHEN any Command is applied (UI or MCP) THEN the system SHALL record its author and transaction.
2. WHEN the user presses Ctrl+Z THEN the system SHALL undo only that user's last transaction (DR11.1).
3. WHEN the user undoes an agent turn THEN the system SHALL revert the whole turn as one step (DR11.2).
4. WHEN anyone deletes items or boards THEN the system SHALL move them to the trash, restorable (DR11.4, DR16.6).

### Requirement 3: Agent parity over MCP

**User Story:** As a user with Kiro open, I want my agent to do anything I can do in the app, so that "build me a mood
board" works end to end.

#### Acceptance Criteria

1. Every user-facing action SHALL be a `Command` with a matching `fc-mcp` tool (skill `mcp-parity`).
2. WHEN the app has the same project open THEN the system SHALL show the agent's changes live (DR16.7).
3. WHEN an agent asks to see an image THEN the system SHALL return the image or a thumbnail (DR16.4.5).
4. WHEN an agent passes image URLs THEN the system SHALL fetch them through `fc-net`, store them as assets and credit
   the source (DR16.5.10).
5. WHEN an agent creates a wall or column with N cards in one call THEN the system SHALL apply them as one
   transaction and report partial failures (DR16.5.2).
6. The MCP server SHALL enforce per-call limits and SHALL NOT touch sharing, permissions or accounts (DR16.6).

### Requirement 4: Collaboration, self-hosted

**User Story:** As a user, I want to share a board with a friend and see each other's edits, so that the judges (or a
team) can join a live session.

#### Acceptance Criteria

1. WHEN the host starts sharing THEN the system SHALL run `fc-server` and print a link with a token (DR10.2.2).
2. WHEN two clients edit the same board THEN the server SHALL apply Commands in one order and broadcast them.
3. WHEN a guest imports media THEN assets SHALL travel by hash, and a guest SHALL never make the host read a local
   path.
4. WHEN people and agents are connected THEN each SHALL appear as a collaborator with presence (DR10.6.3), and undo
   SHALL stay per person (DR11.1).

### Requirement 5: Export to SVG

**User Story:** As someone who drew a logo or an icon on the board, I want to export it as SVG, so that I can use it
in a website, an app or another design tool without losing quality.

#### Acceptance Criteria

1. WHEN the user exports a selection of rectangles, ellipses, paths and text THEN the system SHALL write one SVG file
   whose `viewBox` fits the selection's bounds (K1.1.1).
2. WHEN a shape has a fill, a stroke (width and colour) or opacity THEN the SVG SHALL draw it the same way, and
   paths SHALL keep their bezier curves (K1.1.2).
3. WHEN the selection contains text THEN the system SHALL export it as `<text>` with its font, size, weight and colour
   (K1.1.3). Converting text to outlines is out of this cut.
4. WHEN the selection contains an image or an imported SVG THEN the system SHALL embed it as a `data:` URI (K1.1.4).
5. WHEN the user picks "Copy as → SVG" THEN the system SHALL put the same SVG markup on the clipboard (K1.2).
6. WHEN the selection contains something that can't be drawn in SVG (video, link, board cards, to-dos and other
   cards) THEN the system SHALL leave it out and list it in a warning before exporting (K1.3.3).
7. WHEN an agent calls the `export_svg` tool with item ids THEN `fc-mcp` SHALL return the same SVG as text, without
   changing the workspace (K4.5).
8. WHEN an exported SVG is imported back THEN it SHALL pass `svg::sanitize` and draw at the same size.

### Requirement 6: Design mode, basic

**User Story:** As someone who collected references on a Draft board, I want to open a design space next to them
and lay out a screen with frames, shapes and text, so that I can turn the mood board into a first design and
export it.

#### Acceptance Criteria

1. WHEN the user adds a design space on a Draft board (toolbar, DR5.21) THEN the system SHALL create a child board of
   the Design kind with a card that shows a thumbnail of its content and "Open in Design".
2. WHEN the user opens a design space THEN the top bar's mode switcher SHALL show Design (Motion is a launch mode
   since 2026-11-30 and is never shown as "Soon"), the
   toolbar SHALL be the Design toolbar (Move, Hand, Frame, Rectangle, Ellipse, Line, Pen, Text, Image), and "Back
   to Draft" SHALL return to the board the design space lives on.
3. WHEN the user draws a frame or picks a preset (Desktop 1440×1024, Tablet 768×1024, Phone 390×844) THEN the
   system SHALL add a titled artboard with a fill that clips what is inside it. An item is inside the frame drawn
   below it whose bounds hold the item's centre; moving a frame moves what is inside it.
4. WHEN a design space is open THEN the left panel SHALL list its layers front to back, with each frame's content
   indented under it; a row selects, renames, hides, locks and drags to reorder its layer.
5. WHEN items are selected in Design THEN the right panel SHALL show and edit position, size, rotation, corner
   radius, opacity, fill, stroke colour and width, text font, size, weight and colour, and alignment.
6. Every action of this requirement SHALL be a Command with an MCP tool (`board_create` with `kind: Design`,
   `item_create` with a `Frame`, `frame_update`, `layer_hide`, `layer_move`, `item_style`, `export_svg`).
