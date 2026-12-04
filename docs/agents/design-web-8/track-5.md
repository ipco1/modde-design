# Track 5: variables and web kit (H2.3, H2.9, H7.1)

Written without cargo (owner's rule for this run): nothing here was compiled or run. The lead's single
`clippy --workspace --all-targets` and `test --workspace` is the first check.

## Rows

| Row | What was built | Status |
|:--|:--|:--|
| H2.3 duplicate a variable | `VariablesCommand::Duplicate(VariableDuplicate { board, names, to })`: a copy has the original's kind, collection and value in every mode, sits right after it, is named `name-copy`, `name-copy-2`… (cut to stay a valid name) or `to` (one name only). One command copies several. Variables window footer: "Duplicate" / "Duplicate N" (enabled when rows are picked); the copies become the picked rows. MCP `variables_duplicate`. | done |
| H2.9 import tokens from CSS | `variables/css_import.rs`: a typed, capped parser; `VariablesCommand::ImportCss(CssImport { board, css, collection })`; MCP `variables_import_css`; Variables window "Import CSS" panel (paste into the box, "Paste" from the clipboard, "Open file…" for a `.css`, "Import", "Close"; the panel shows what was left out). | done |
| H7.1 web UI kit | `SystemTemplate::WebKit` ("Web UI kit", category Design) in `templates/system/web_kit.rs`; listed by `template_list`, applied by `template_apply {"system": "web_kit"}`, offered in the library and in the suggestions of a design space (keywords). | done |

## H2.9 rules (css_import.rs)

- Read as data. Refused (error, nothing changes): text over 256 KB, a NUL, braces that don't match, blocks nested over 4 deep,
  over 512 blocks, an alias loop (`variables_set`'s alias check), and a text with no usable custom property.
- Read: `--x` declarations in `:root` / `html` / `:host` / `body` / `*` (the collection's first mode), in a theme block
  (`[data-mode="dark"]`, `[data-theme=dark]`, any `[data-*=x]` after a page selector, `.dark`, `html.dark`, `.theme-dark`)
  and under `@media (prefers-color-scheme: x)` (`@layer` and `@supports` are read through). A mode the collection
  lacks is added (up to 16). Everything else (`.card {}`, `@font-face`, other media) is ignored.
- Typed: colour (`#rgb`, `#rrggbb[aa]`, `rgb()`, `hsl()`, names) → colour; `16px`, `1rem`/`1em` (×16), plain number → number;
  `200ms`, `0.2s` → duration; `cubic-bezier()` / `spring()` → easing; `var(--x[, fallback])` → alias `$x` (kind from
  its target, in the CSS or the project); anything else (font stack, `calc()`, `50%`, quoted text) → string (quotes cut).
  A value that doesn't fit its variable's kind (from the first mode that has one) is left out and listed in `notes`.
- Caps: names 64 chars, strings 1 000, numbers ≤ 10 000 000, 2 000 variables, 16 modes, 50 reasons listed (all counted).
- A variable the project already has in another collection is left out, not moved.
- Round trip: `variables_css` → `variables_import_css` gives back the same kinds and values (test). Known losses
  (ponytail comments): `space/md` is written `--space-md` (slashes don't come back); a number's unit comes from its name
  on export, so an import of `--foo: 1.5` re-exports as `1.5px`; booleans and easings have no CSS export form.

## H7.1 kit contents

`Web UI kit` frame holding captions and four components, bound to tokens:
Button (component set, Variant Primary/Secondary × Size Small/Medium/Large, properties `Label`, `Has icon`), Input (set,
State Default/Focus/Error, properties `Label`, `Placeholder`), Nav bar (brand, three links, nested small button, property
`Brand`), Card (title, text, nested medium button, properties `Title`, `Body`). Variables (default collection, light/dark):
`color/primary`, `primary-text`, `surface`, `surface-alt`, `border`, `text`, `text-muted`, `focus`, `error`; `space/xs..xl`;
`radius/sm..lg`. Text styles: `heading/lg`, `heading/md`, `body`, `body/sm`, `label/lg`, `label`, `label/sm`, `caption`.

How it is built: `variables_set` + one `design_apply` on a scratch design space inside `build()`, then `templates::capture`.
Built once (`OnceLock`) and shared. `TemplateContent` gained `variables`, `variable_modes`, `text_styles` (serde default,
skipped when empty). `place` adds the ones the project doesn't have by name (one value per project mode: same-named mode,
else the template's first) and re-resolves the project. `capture` also fills them when a captured board is a Design space,
so a user's saved design template carries its tokens (default collection only).

## Files

- fc-core: `variables.rs` (`VariableDuplicate`, `duplicate_name`, `duplicate_variables`, two variants, `resolve_project` and
  `MAX_TEXT_STYLES` made visible), `variables/css_import.rs` (new), `variables/css_import_tests.rs` (new),
  `templates/mod.rs`, `templates/capture.rs`, `templates/place.rs`, `templates/suggest.rs` (keywords),
  `templates/system.rs` (variant, info, content, the sample-content test now exempts the kit),
  `templates/system/web_kit.rs` (new, with tests).
- fc-mcp: `tools/design_tree.rs` (two `kind_tool!`s, `variables_tool_name`, guide text), `tests/variables_tokens.rs` (new).
- fc-app: `design/variables.rs` (Duplicate, Import CSS panel, 3 tests).
- `.kiro/skills/mcp-parity/SKILL.md`: three inventory rows.

## New Commands and tools

`Command::Variables(VariablesCommand::Duplicate)` ↔ `variables_duplicate`; `VariablesCommand::ImportCss` ↔
`variables_import_css`; the kit is `Command::Template(Apply)` with `{"system": "web_kit"}` (no new Command).

## Tests written, not run

- fc-core `variables/css_import_tests.rs` (15): round trip, theme blocks and media, new modes and class themes, typing, comments and
  quotes, left-out reasons, alias to a project variable, collection import, hostile text, alias loop, re-import, duplicate (4).
- fc-core `templates/system/web_kit.rs` (5): builds with 2 sets / 11 mains / 2 instances, variables and styles, apply adds tokens once
  and keeps instances on mains, project with other modes, library listing. Plus the existing system-template tests now cover
  the kit (applies to an empty board with and without samples, names unique, category used).
- fc-mcp `tests/variables_tokens.rs` (5).
- fc-app `design/variables.rs` (3): duplicate, import, file size guard.

## Ponytails (invented)

Kit colours, sizes, copy and the `#C2410C` accent (white on `#F25B02` is 3.4:1); the Import CSS panel (plain multi-line field,
monospace, blocking file dialog); `Icon::Stack` for Duplicate and `Icon::DownloadSimple` for Import CSS (no kit icons for them).

## Requests for the lead

- The compile step should watch: `web_kit::build()` is the riskiest code (a scratch `design_apply` with component sets, nested
  instances, property paths `field/value` and `logo/name`, `stroke_widths`); a wrong op shows as the test message
  "the kit does not build: components: …". `web_kit()` returns an empty template when it fails (the library then shows an
  empty card), so that test is the guard.
- `json!` blocks in `web_kit.rs` use `if … else` and `format!` as values; if the macro refuses one, hoist it into a `let`.
- The Pencil kit has no frame for the Import CSS panel or a Duplicate button (AGENTS.md says design there first); the app's
  version follows the existing footer buttons. Say if it should be drawn in `modde ui.pen`.
- docs: tick H2.3, H2.9, H7.1 in `docs/design-funciones.md` / `design-left.md` after a person has used them.
