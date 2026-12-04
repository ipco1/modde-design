---
inclusion: fileMatch
fileMatchPattern: "crates/fc-app/**"
---

# Interface rules

The source of every screen is the Pencil kit `modde ui.pen` (node ids in AGENTS.md §1; PNG exports in
`docs/design/interfaz/`). Build to the kit; when the kit has no frame for what you need, follow its nearest
component and flag it with a `// ponytail:` comment and in your report.

- **Name.** Visible strings say **Modde**; the isotipo `brand/logo` in bars, menus and About, the logotipo
  `brand/lockup` on Home (`crates/fc-app/assets/brand/`). Every string is English.
- **Colour.** Chrome is grey. Colour means content, people, state, or the one accent, Modde orange `#F25B02`
  (`brand/orange`). Mode colours: Draft amber, Design orange, Motion wine. Canvas selection stays blue. Error is
  `#DC2626`, warning lemon `#D4B106` (dark `#FFE14D`). Every colour is a token function in `theme.rs` named after its
  pen variable; never a literal in UI code.
- **Text.** Inter for the chrome. Contrast ≥ 4.5:1; never `#A1A1AA` on white.
- **Icons.** Phosphor regular, official SVGs, one weight (`icons.rs`). No emoji as icons. Select is
  `navigation-arrow`; add text is the classic T.
- **Grid.** 4 px. Equal things are equal.
- **Menus, floating bars, popovers, tooltips** are dark in both themes and short, like Figma and FigJam; the rest
  goes in submenus (`docs/design/menus-and-bars.md`).
- **Motion in the chrome** explains a change. Nothing slides in sideways on load; first paint is a skeleton revealed
  in place. Respect reduced motion.
- **Show only what works.** No disabled "Soon" controls; Motion is never shown as coming later.
- **Text editing is WYSIWYG**: no Markdown marker ever shows, around the caret either.
- **Modes look related.** The same component (`Card/Frame`, the properties panel, the comment popover) is one
  component in every mode, never a per-mode copy.
- "Done" for a UI change needs a person to have used it. Screenshots capture only the app window.
