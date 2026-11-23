# Requirements: the Kiroween cut

## Introduction

What Frankencanvas ships for Kiroween 2026 (deadline 2026-12-04). This spec formalises the "Kiroween cut" in
`docs/TODO.md` (written 2026-11-23); the `DRx.y` ids point at the owner's Draft spec backlog there. Story, design tools
and motion are out of this cut.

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
