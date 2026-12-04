---
inclusion: always
---

# Product: Modde (modde.design)

**Modde** is mood board, design and motion in one place (owner, 2026-12-03: "El nombre de la app es Modde o
Modde.design"). The domain and the hosted collaboration service are **modde.design**. Code, crates and data folders
still say Frankencanvas, the code name, until the rename lands; every new visible string says Modde.

Kiroween 2026, category **Frankenstein**: Milanote + Storyflow + Pen + Figma, with a pinch of After Effects,
stitched onto one infinite canvas, written in Rust. Every action in the app is also an MCP tool, so the user's agent
(Kiro over ACP, or any MCP host) works next to them, live.

## The promise: one place, one flow

A creative project lives in Modde from the first reference to the finished animation, and the people around it
(friends, a team, an agent) see and comment on the same thing. The flow every feature has to protect:

| Step | Mode | What happens | What carries over to the next step |
|:--|:--|:--|:--|
| Inspire | Draft | Collect images, videos, GIFs, links, notes; sort them into walls; extract a palette; sketch the story; plan tasks | Assets by id, palette colours, font cards, notes |
| Design | Design (a design space, a card on a Draft board) | Frames, auto layout, components, variables, text styles, comments | The board's colours become variables, its images and fonts are used by reference (scenario DA7) |
| Animate | Motion (compositions on Design frames) | Keys, easing, springs, paths, timeline, render | The frame is the design: the last frame equals the design's render (MOA1) |
| Share | Draft, Design, Motion | "Send to Draft" puts a linked, playing preview on the board; comments, live sessions, present, export | Feedback lands where the work is, and goes back to the step it is about |

Rules that follow from it:
- **Nothing is exported from one mode to be imported into another.** If a step needs a file round trip, the
  feature is not done.
- **Prefer links to copies** in anything new that crosses modes: the Draft preview of a frame follows the frame
  (MO28). A copy is a choice the user makes, not the default.
- **One project, one breadcrumb.** Project / File / Page / Selected frame in Design and Motion; Draft boards nest.
  The user can always tell where they are and go back (Back to Draft, back/forward).
- **Feedback and teamwork are everywhere.** Comments, presence, per-person undo and the agent work the same in all
  three modes; a feature that only works for one person alone is half done.
- **Show only what works** (owner, 2026-12-04, Share: "que tenga coherencia"). No disabled "Soon" controls, no
  options that lead nowhere. Motion is never shown disabled or "coming soon" (owner, 2026-11-30).

## Who it is for

Someone running a creative project (a game, a launch, a brand, a short film) who today juggles a mood board app, a
design tool and an animation tool, and sends screenshots to friends for feedback. Target load per board: 100+
images, 20–30+ videos, 40+ GIFs, hundreds of text cards. Those numbers are the floor.

Priority when two things compete: (1) mood board, (2) story, (3) design tools, (4) motion. All three modes ship.

## Feedback and teamwork

| Need | How Modde does it |
|:--|:--|
| A friend's opinion | Comment pins on boards, frames and areas (Figma's way: avatar pins, threads, reactions, @, resolve); timed comments in Motion; present mode |
| Working together | Live sessions: Share › Live session on modde.design (when it answers) or Host on this computer (`modde-design serve` + bundled `cloudflared`); invite links; presence; assets by content hash |
| Who did what | Every Command has an author; undo per person; an agent's turn undoes as one step; trash; versions |
| An agent on the team | MCP parity (skill `mcp-parity`); live through the running app; the agent shows as a collaborator |

A self-hosted server is reached only by its invite link or a config key, never by a screen (owner, 2026-12-03).

## Look and feel

Halloween lives in the content (the sample project *Hollow Pines*), never in the chrome. Chrome is grey, one Modde
orange accent (`#F25B02`), mode colours Draft amber, Design orange, Motion wine, Phosphor regular icons, no emoji,
every string in English. Interface rules: `.kiro/steering/ui.md`.

## How work is planned

- `docs/ROADMAP.md`: scenarios with numbers, run for real. Progress is the scenarios, never a share of a list.
- Specs: `.kiro/specs/one-place/` (the flow between modes, feedback, teamwork, the sample project) and
  `.kiro/specs/kiroween-cut/` (the first cut). `docs/TODO.md` is the reference backlog; the submission checklist is
  `docs/MILESTONES.md` (M5).

The owner's standing instructions and feedback log are in AGENTS.md, which wins on any conflict:

#[[file:AGENTS.md]]
