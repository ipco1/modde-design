# Requirements: one place, one flow

## Introduction

Modde's promise (owner, 2026-12-04: Draft, Design and Motion "all in one", one place with a good flow, to see
everything, get inspired, get feedback from friends and work as a team): a creative project lives in one Modde
project from the first reference to the finished animation, and the people around it see and comment on the same
thing.

The kiroween-cut spec built the parts (the mood board, the operation log, MCP, SVG export, basic Design). This spec
is about the seams between them: going from one mode to the next without a file round trip, coming back with the
result, and the feedback and teamwork that run across all three modes. Product rules: `.kiro/steering/product.md`.

Scenario ids (`DA`, `MOA`, `MP`, `PL`, `SU`) point at `docs/ROADMAP.md`. Ids marked *new* are proposed here and go
into the roadmap when they are first run.

## Requirements

### Requirement 1: One project holds the three modes

**User Story:** As someone running a creative project, I want my references, screens and animations in one
project, so that I never hunt for the latest version across three apps.

#### Acceptance Criteria

1. WHEN the user adds a design space on a Draft board THEN the system SHALL create a child board of the Design kind
   and a card for it on the board, with a thumbnail of its content and "Open in Design".
2. WHEN the user opens a design space THEN the system SHALL switch to Design mode, and "Back to Draft" SHALL return
   to the board the design space lives on.
3. WHEN the user picks "Animate in Motion" on a frame THEN the system SHALL open Motion on that frame's composition,
   creating it when the frame has none.
4. WHILE the user is in Design or Motion THE system SHALL show the breadcrumb Project / File / Page / Selected frame,
   and each part SHALL navigate to its level.
5. The mode switcher SHALL show Draft, Design and Motion as available whenever the current project has content for
   them; no mode SHALL be shown disabled or "coming soon".

### Requirement 2: From the mood board to the design

**User Story:** As a designer, I want the colours, images and fonts I collected to be ready in Design, so that the
screen starts from the mood board instead of from scratch.

#### Acceptance Criteria

1. WHEN an agent reads a Draft board (`moodboard_read`) THEN the system SHALL return its swatches, its images by
   asset id and its font cards, enough to build the design's variables and image nodes from them.
2. WHEN a person picks "Use board palette" in a design space THEN the system SHALL create one colour variable per
   swatch of the Draft board the space lives on, named after the swatch, in one undo step.
3. WHEN a Design node uses an image from the mood board THEN the system SHALL reference the same asset id, never a
   copy of the file.
4. WHEN a font card's family is used in Design THEN the system SHALL use that family and carry its files in the
   project when the licence allows it.
5. The agent's whole step SHALL take at most 6 MCP calls with every image by asset reference (scenario DA7).

### Requirement 3: From the design to motion

**User Story:** As a designer, I want to animate the screen I designed without rebuilding it, so that the animation
always matches the design.

#### Acceptance Criteria

1. A composition SHALL live on a Design frame and animate that frame's own nodes; keys SHALL be relative to the
   Design values, so the end of an entrance shows the design exactly.
2. WHEN the design changes THEN every composition on that frame SHALL show the change at its next frame, without a
   re-import.
3. WHEN a main component has an animation THEN every instance SHALL play it, and changing the main's timing SHALL
   change them all (scenario MOA4).
4. The last frame of an entrance SHALL be 0 pixels off the design's render (scenario MOA1).

### Requirement 4: Back on the board

**User Story:** As someone who shows work to others, I want the frames and animations I made to show up on the mood
board next to their references, so that the whole project reads in one place.

#### Acceptance Criteria

1. WHEN the user picks "Send to Draft" on a frame or a composition THEN the system SHALL add a preview card to the
   nearest Draft board above the design space, beside the design space's card.
2. The preview card SHALL point at the frame (board and frame id), so editing the frame or its animation updates the
   card; nothing SHALL be copied.
3. WHEN the frame has a composition THEN the card SHALL play it in a loop, within the board's video playback budget;
   otherwise it SHALL show the still frame with its size.
4. WHEN the user double-clicks the card THEN the system SHALL open a centred lightbox over a darkened board (Motion
   plays, Design is still) with "Edit in Design" or "Edit in Motion" and full screen.
5. WHEN the frame is deleted THEN the card SHALL show that its frame is gone instead of failing.

### Requirement 5: See everything

**User Story:** As a project owner, I want to see the state of the whole project at a glance, so that I know what
exists and where to go next.

#### Acceptance Criteria

1. Home SHALL list every project with a thumbnail and its last change.
2. Every board, design space and preview card SHALL show a thumbnail of its current content and a summary of what is
   inside.
3. WHEN the user searches THEN the system SHALL find cards, frames and comments across the project's boards by text,
   label and kind, and opening a result SHALL navigate to it (scenario MP2).
4. WHEN the user presents a board THEN the system SHALL show it full screen, step with the arrows and leave with Esc
   (scenario MP3).

### Requirement 6: Feedback from friends

**User Story:** As someone who wants opinions, I want friends to point at the exact thing they mean and reply in
place, so that feedback lands on the work instead of in a chat.

#### Acceptance Criteria

1. WHEN someone places a comment THEN the system SHALL pin it at a point or an area, tied to the frame under it when
   there is one, with the author's avatar, and moving the frame SHALL move the pin.
2. A thread SHALL support replies, @mentions, reactions, edit with "(edited)", delete, resolve and mark as unread.
3. WHEN someone comments in Motion THEN the comment SHALL hold an instant or a stretch of the composition and show on
   the timeline's ruler and in the viewer.
4. The comment panel SHALL list Open and Resolved threads, search by text and by `@name` or `@me`, and sort them.
5. Comments SHALL work the same in Draft, Design and Motion, and every comment action SHALL have an MCP tool.

### Requirement 7: Work as a team

**User Story:** As a team, we want to edit one project at the same time and see each other, so that we work
together instead of sending files.

#### Acceptance Criteria

1. WHEN the host picks Share › Live session › Host on this computer THEN the system SHALL start its own room server
   (`modde-design serve`) and, with the bundled `cloudflared`, give an invite link that works from anywhere.
2. The Share window SHALL offer Host on this computer, or the configured server when one is set, and no hosted
   service or disabled option SHALL show (owner, 2026-12-04: no accounts, no hosted service).
3. WHEN someone clicks an invite link or pastes it into the app THEN the system SHALL open the Join window (name,
   colour) and join the room.
4. WHILE people and agents are in a session THE system SHALL show each one's cursor in their colour with their name,
   and an agent as a collaborator.
5. The server SHALL apply Commands in one order and broadcast them; undo SHALL stay per person.
6. WHEN a member imports media THEN its bytes SHALL travel by content hash, and no Command SHALL make another machine
   read a local path.
7. Tasks SHALL take assignees from the project's people, with due dates, My tasks and the calendar.

### Requirement 8: The agent as a teammate

**User Story:** As a user with Kiro open, I want my agent to work in the same project as me, in every mode, so that
I can hand it a step of the flow and see it happen.

#### Acceptance Criteria

1. Every user action in every mode SHALL be a `Command` with an MCP tool (skill `mcp-parity`).
2. WHEN the app has the project open THEN the agent's changes SHALL show live, with its cursor, and its turn SHALL
   undo as one step.
3. WHEN an agent needs to see its work THEN the system SHALL render boards, frames and composition instants for it.
4. "Build me a mood board about *X*" SHALL take at most 15 calls, credit every image and undo in one step
   (scenario MA1).

### Requirement 9: The sample project shows the flow

**User Story:** As a new user (or a judge watching the video), I want to open a finished example, so that I see what
Draft, Design and Motion do together before I start my own.

#### Acceptance Criteria

1. The app SHALL ship one sample project, *Hollow Pines* (`docs/agents/sample-project.md`), with a mood board, a
   trailer story, a Design website (Landing at 1440 and 390, Press kit), a Motion hero composition, its preview card
   on the board, tasks with people and a comment thread.
2. WHEN the app starts with no project THEN the system SHALL open the sample project; Home and the app menu SHALL
   offer "Open sample project", which imports a fresh copy.
3. Every picture, video and GIF in it SHALL be CC0 or public domain with its credit kept, its fonts OFL, and the
   archive SHALL stay under 30 MB.
4. The project SHALL be built through `fc-mcp`, as an agent user would, and every tool problem met SHALL be written
   down.

### Requirement 10: Running in minutes

**User Story:** As someone who just heard of Modde, I want to download it and start, so that nothing stands between
me and the first board.

#### Acceptance Criteria

1. A release SHALL hold one executable, `modde-design` (app, `mcp`, `serve`), plus `ffmpeg`, `ffprobe`, `ffplay`
   and `cloudflared`, and nothing SHALL ask the user to install another program.
2. A person SHALL go from the README to a running app with the sample project open in at most 10 minutes on a clean
   machine (scenario PL2).
3. WHEN the user copies the agent config from Settings › Agent and MCP THEN it SHALL name the app's full path and
   work in Kiro without edits.
