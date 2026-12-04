# Tasks: one place, one flow

> A task is ticked only when a passing scenario uses it (`docs/ROADMAP.md`). "Built" means the code and its tests
> exist and nobody has run the scenario yet. Status as of 2026-12-04, v0.1.8.

- [ ] 1. One project, three modes
  - [ ] 1.1 Design space card on a Draft board: thumbnail, "Open in Design", double-click opens Design mode
    - Built (headless tests in `canvas/space_card_tests.rs`); waits for DP1 or FL1
    - _Requirements: 1.1, 1.2_
  - [ ] 1.2 "Animate in Motion" on a frame opens Motion on its composition, making one when there is none
    - Built; waits for MOP1
    - _Requirements: 1.3_
  - [ ] 1.3 Breadcrumb Project / File / Page / Selected frame in Design and Motion, every part navigates
    - Built (QA 0.1.5 track E); waits for FL1
    - _Requirements: 1.4_
  - [ ] 1.4 Mode switcher shows the three modes, none disabled
    - _Requirements: 1.5_

- [ ] 2. Mood board → Design
  - [x] 2.1 Agent side: `moodboard_read`, palette into variables, images by asset reference, fonts carried
    - DA7 passed 2026-11-30 (5 calls, 4 images by asset); fonts DA10 passed
    - _Requirements: 2.1, 2.3, 2.4, 2.5_
  - [ ] 2.2 "Use board palette" in a design space: one colour variable per swatch of its Draft board, one undo step,
    plus its MCP tool and tests (proposal, lead's judgment)
    - Not built
    - _Requirements: 2.2_

- [ ] 3. Design → Motion
  - [x] 3.1 Compositions on frames with keys relative to Design; the last frame equals the design
    - MOA1 passed 2026-12-01 (0 pixels off)
    - _Requirements: 3.1, 3.4_
  - [x] 3.2 Animated components: instances play the main's animation
    - MOA4 passed 2026-12-01
    - _Requirements: 3.3_
  - [ ] 3.3 A design edit shows in every composition on its frame without a re-import
    - Follows from relative keys; no scenario checks it by itself yet (add to FL1)
    - _Requirements: 3.2_

- [ ] 4. Back on the board
  - [x] 4.1 Send to Draft from a frame or composition; the preview card points at the frame and plays its animation
    - MOA2 passed 2026-12-01 (`frame_send_to_draft`, the card loops)
    - _Requirements: 4.1, 4.2, 4.3_
  - [ ] 4.2 Lightbox on double-click with "Edit in Design/Motion" and full screen
    - Built (`motion/lightbox.rs`); waits for MOP1
    - _Requirements: 4.4_
  - [ ] 4.3 A card whose frame or design space is gone paints the reason
    - Built (`canvas/cards/frame_preview.rs`, `paint_missing`); add to FL1
    - _Requirements: 4.5_

- [ ] 5. See everything
  - [ ] 5.1 Home lists projects with thumbnails and their last change
    - _Requirements: 5.1_
  - [ ] 5.2 Thumbnails and summaries on board, design space and preview cards
    - Board cards: kiroween-cut 1.7; design space and preview cards built
    - _Requirements: 5.2_
  - [ ] 5.3 Search across boards, frames and comments; opening a result navigates to it
    - Waits for MP2
    - _Requirements: 5.3_
  - [ ] 5.4 Present a board: full screen, arrows, Esc
    - Built (`present/`); waits for MP3
    - _Requirements: 5.4_

- [ ] 6. Feedback from friends
  - [ ] 6.1 Comment pins at a point or area, tied to the frame under them, avatars, clusters, drag to move
    - Built (comments v2, `canvas/comment_mode/`, 49 tests); waits for CO1
    - _Requirements: 6.1_
  - [ ] 6.2 Threads: replies, @mentions, reactions, edit "(edited)", delete, resolve, mark as unread
    - Built; waits for CO1
    - _Requirements: 6.2_
  - [ ] 6.3 Timed comments in Motion on the ruler and in the viewer
    - Built (MO24); Motion keeps its own popover (comments-behaviour K18); waits for MOP1
    - _Requirements: 6.3_
  - [ ] 6.4 Comment panel: Open / Resolved, search with `@name` / `@me`, sort
    - Built; waits for CO1
    - _Requirements: 6.4_
  - [ ] 6.5 One comment behaviour in Draft, Design and Motion; comment mode and "open this thread" reachable over
    MCP (today they are view state without an MCP field)
    - _Requirements: 6.5_

- [ ] 7. Work as a team
  - [ ] 7.1 Host on this computer: `modde-design serve` and the bundled `cloudflared`, invite link from anywhere
    - Built and in the release workflow; waits for CO1
    - _Requirements: 7.1_
  - [x] 7.2 Share offers only Host on this computer (or the configured server); no hosted service, no disabled option
    - Built (`topbar/share/live.rs`); the modde.design option was removed (owner, 2026-12-04)
    - _Requirements: 7.2_
  - [ ] 7.3 Join from a clicked or pasted invite link (app menu, paste on the board, `collab_join`)
    - Built; waits for CO1
    - _Requirements: 7.3_
  - [ ] 7.4 Presence: cursors with names and colours; the agent as a collaborator
    - Built (`collab/presence.rs`); waits for CO1
    - _Requirements: 7.4_
  - [ ] 7.5 One Command order, broadcast, undo per person, assets by hash
    - Built (`fc-sync`, `fc-server`, `collab/e2e.rs`); waits for CO1. Property test: kiroween-cut 5.2
    - _Requirements: 7.5, 7.6_
  - [ ] 7.6 Tasks with the project's people, due dates, My tasks, calendar
    - Built (DR8); no scenario yet
    - _Requirements: 7.7_

- [ ] 8. The agent as a teammate
  - [ ] 8.1 MCP parity in every mode (about 390 tools)
    - Design and Motion scenarios pass (DA1–DA11, MOA1–MOA7); Draft waits for MA1
    - _Requirements: 8.1_
  - [ ] 8.2 Live changes with the agent's cursor; its turn undoes as one step
    - _Requirements: 8.2_
  - [ ] 8.3 Renders for the agent: boards, frames, composition instants
    - Frames and instants: DA1, MOA1. Draft boards: `board_render` built; waits for MA1
    - _Requirements: 8.3_
  - [ ] 8.4 Run MA1 from Kiro for real, write the study, fix what the host trips on
    - _Requirements: 8.4_
  - [ ] 8.5 Run FL2: the agent animates the person's frame and sends it to Draft
    - _Requirements: 8.1, 8.2_

- [ ] 9. The sample project (`docs/agents/sample-project.md`)
  - [ ] 9.1 S1: ship the archive in the app, open it on a first run, "Open sample project" on Home and in the app
    menu, its MCP tool and tests
    - _Requirements: 9.2_
  - [ ] 9.2 S2: build *Hollow Pines* through `fc-mcp`, export it under 30 MB, write `docs/sample-project.md` with the
    credits and the video's shot list
    - _Requirements: 9.1, 9.3, 9.4_

- [ ] 10. Running in minutes
  - [ ] 10.1 One executable with `mcp` and `serve`; the release carries ffmpeg and cloudflared
    - Built (v0.1.8 workflow); Windows `serve` and `mcp` over pipes not checked
    - _Requirements: 10.1_
  - [ ] 10.2 PL2: from the README to the sample project in ≤ 10 minutes on a clean machine
    - _Requirements: 10.2_
  - [ ] 10.3 The copied agent config works in Kiro without edits
    - _Requirements: 10.3_
  - [ ] 10.4 SU1: the video under 3 minutes, on the sample project
    - _Requirements: 9.1, 10.2_
