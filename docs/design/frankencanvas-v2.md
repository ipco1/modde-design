# Frankencanvas v2: design direction

Pencil file: `kiroween thing.pen`
- `qRWlK`: Design mode, a frame is selected (x 1540, y 0)
- `gdhY3`: panels collapsed (x 1540, y 1000)
- `x2tmo`: icon components, Phosphor duotone (x 1540, y -260)
- `bi8Au`: v1 (the current egui app), left untouched for comparison

Rules followed: `~/Documents/design-work/isaac-dsgn.md`, chiefly §0, §5, §6 and §17. Product research: `docs/research/*.md`.

## What the product is

One infinite canvas where a small team plans, writes, designs and animates an interactive story.

| Organ | Comes from | What it puts on the canvas |
|:--|:--|:--|
| Board | Milanote | Columns, notes, image cards, swatches, to-dos, nested boards |
| Story | StoryFlow Editor | Scene nodes, choices, conditions (`if has_key`), effects (`set has_key = true`), Start |
| Design | Pen + Figma | Frames with auto layout, shapes, pen, text, components with variants, layers |
| Motion (a pinch) | AE/Figma-style keyframes | "On scene enter" presets, plus a timeline drawer for the selection |

**The stitch.** This is the feature none of the four apps has. A design frame can be *bound* to a story scene. The scene's title, text and choices then fill the frame's layers, with one button per choice. Play story runs the scenes through their bound screens, using each screen's motion.

## Shell (§6.0: chosen from the product, not copied from another one)

It is a work tool for one document with many object kinds. The shell uses Figma UI3 / Pen floating islands over a full-bleed canvas:
- **Left island (248).** File switcher, then Layers · Story · Assets tabs. Below them, Boards: Milanote's nested boards play the role of Figma pages. Then the layer tree, where a diamond marks animated layers.
- **Right island (272).** Play story (the single CTA), then the inspector: Frame, Auto layout, Story binding, Fill and Motion.
- **Toolbar** (bottom center). Tools grouped by organ: Move/Hand | Note/Image/To-do | Scene/Connect | Frame/Rect/Ellipse/Pen/Text | Comment.
- **Motion drawer** (bottom). Tracks for the selection only, a playhead and easing spans. It collapses into a transport bar.
- **Collapsed state** (`gdhY3`). Every island shrinks to a pill and the canvas uses the whole window (§6.1).

The Attio rail+panel was rejected. It suits many modules with lists; this app has one document.

## Visual language

| Token | Value | Source |
|:--|:--|:--|
| `fc-canvas` | `#EBEDEE` | Milanote canvas (research, read from its CSS) |
| `fc-island` | `#FFFFFF`, 12 radius, hairline `#E4E4E7`, shadow 0 1 3 6% | Pen/Figma islands, Attio "white window" |
| text ramp | `#18181B` / `#52525B` / `#71717A` | isaac-dsgn §6.8 known-good tones |
| `fc-accent` | `#2563EB`: selection, Play story, keyframes at the playhead | isaac-dsgn §23 (5.17:1 with white) |
| conditions | amber pill `#FEF3C7` / `#78350F` | StoryFlow typed pills, toned down (my call) |
| effects | green pill `#ECFDF3` / `#14532D` | same |
| components | violet `#7C3AED` label, `#A78BFA` border | Figma convention for components |
| fonts | Inter (UI), Geist Mono (numbers, code) | Milanote and Attio use Inter; mono is my call |
| icons | Phosphor duotone, official paths from `@phosphor-icons/core@2.1.1` | isaac-dsgn §17 |

The chrome stays grey. Colour appears only in content (notes, swatches, the game screen), in meaning (if/set pills, Start) and in the one accent. Halloween lives in the content (The Manor story, the ghost, the stock photos), never in the chrome.

## Invented: flag before building

- All sample content: The Manor scenes, the `has_key` variable, the to-dos, the Ravenhurst caption, the swatch names. The photos are stock.
- The binding model (Title ← scene title, Body ← scene text, Choices ← one button per choice).
- Motion presets (None / Fade up / Float / Custom).
- 28px layer rows (Figma density) instead of the 32px Attio rows.
- The ghost-icon mark stands in for a real logo, which does not exist yet.

## Next (not done)

- Story mode and Board mode frames, the Play story overlay, and the left panel's Story tab (variables).
- Skeleton first paint (§16) and the motion spec (§15) for the prototype.
- Dark theme.
- The prototype itself. The current app is egui, so either port this design to egui or move to a web/Tauri shell. This needs a decision.
