# Design A/B decisions

These are lead recommendations, not approved changes. No storage migration or new dependency is introduced by this
document. The Design recount defines the open rows; the current implementation and `modde ui.pen` are the baseline.

## A1.11 and A1.14 — Load boards on demand and make changes reviewable in Git

The checkout already reads **version 6** (`crates/fc-core/src/model.rs`, `migrate.rs`). Version 5 introduced
explicit frame parents; version 6 introduced Motion. A new incompatible storage format must therefore be
**version 7 or later**, not v5. Today `project::load` reads one `workspace.json` into a complete `Workspace`,
`project::save` replaces it atomically, and undo uses workspace diffs. The asset store is already content-addressed.

| Option | Benefit | Cost |
|:--|:--|:--|
| Keep v6 and defer parsing board payloads within `workspace.json` | Can reduce startup work without changing the saved format | Cannot skip reading the large file, save just one board, or isolate Git conflicts between boards |
| Split by stable board ID with a versioned manifest | Unchanged boards keep their paths and bytes; startup can load index metadata and just the open board | Needs a crash-safe multi-file transaction, a lossless migration, lazy access in core and MCP, and recovery tooling |
| Use an embedded database | Transactions and indexed lazy reads are available off the shelf | New dependency and binary storage; does not solve readable Git diffs |

**Pick: a versioned manifest plus stable per-board JSON files, gated on migration and recovery acceptance.**
Keep tree/order and cross-board metadata in the manifest, documents (including Motion) in board files, and assets
by their existing hashes. Key filenames by immutable ID, not user-facing titles. Write only dirty documents and
order fields deterministically; do not make a rename move the document on disk. Keep the existing audit and undo
semantics, fetching required board contents before cross-board commands apply. In Git, different-board edits should
merge cleanly; edits to the same board may still need a user-resolved conflict. Detect conflicts explicitly instead
of trying to load unresolved JSON or automatically merge arbitrary operations.

Commit each update as a recoverable transaction: stage new bytes, retain the previous manifest and affected board
files until commit, and verify recovery on interruption before and after each replace. A manifest hash mismatch must
identify the affected board and stop writes, not instantiate an empty document. Migrate into a sibling staging
location under the existing project lock, compare board counts, IDs, revisions and asset references, and retain an
untouched v6 recovery copy. Ensure an older app pointed at the converted folder refuses to save rather than
mistaking it for a new empty workspace.

**Acceptance before approval:** open only 1 document of a 100-board fixture at startup; edit one board and change
only that board file plus any necessary manifest metadata; merge two edits to distinct boards without conflict;
round-trip a v6 project with explicit frames, components, Motion, trash and assets without semantic loss; recover to
either complete generation at every injected interruption. Do not mark A1.11/A1.14 built until those pass.

## A4.11 — Interface language

Pencil Settings `O1xF8` shows English and “More languages later.” The app, tool schemas and user data remain
English or unchanged until a locale is approved. Only app-owned display strings are localizable; Command keys,
user-authored content and MCP contracts must not change.

| Option | Benefit | Cost |
|:--|:--|:--|
| Keep English only | Matches the current kit and needs no new code | Does not implement switching languages |
| Typed in-tree message keys with bundled English and a second catalog | No crate; compile-time key ownership; enough for a bounded prototype | Plurals, interpolation, fallback, extraction and translator tooling would become product code |
| Adopt Fluent catalogs with English fallback | Handles placeholders and plurals without inventing syntax; translators work outside Rust | New dependency and a substantial screen-by-screen string migration |

**Pick: keep the current English UI until approved, then use Fluent for a complete second locale**, not a dropdown
that translates only the settings window. Audit the terminology before translation. Keep project/app locale
separate from date/time formatting, and only expose locales that have coverage for all shipping surfaces.
Acceptance: complete key coverage; 0 missing-key placeholders in light/dark walkthroughs; unchanged user strings
and MCP schemas; persisted locale across restart; keyboard and screen-reader labels translated alongside the UI.

## A9.1 — Spell check

| Option | Benefit | Cost |
|:--|:--|:--|
| OS spell-check services | No bundled dictionaries | Different language coverage and results on Windows, macOS and Linux; several integration paths |
| Offline Hunspell-compatible engine and reviewed dictionaries | Repeatable behavior and privacy; users can work offline | New dependency, separate dictionary licenses, dictionary maintenance and additional bytes |
| Hosted service | Small app bundle | Sends text away, is network-dependent, and would need explicit policy and consent |

**Pick: offline dictionaries after dependency and license review.** Start with one bundled English dictionary and
allow a per-user dictionary and explicit language choice. Feed visible words from the existing rich-text parser
to a bounded background job keyed by item revision; never send raw Markdown or replace a stale byte range.
Skip code and URLs, do not check offscreen text per frame, and make applying a suggestion use the same text edit
as typing. Acceptance: 0 findings in a fixture's code and URLs; correct UTF-8 text range on each flagged word;
suggestion undo restores exact text; no outbound requests; no noticeable typing delay on the heavy-board scenario.

## A10.1 — Document color profiles

`Color16` and its perceptual conversion currently interpret all channels as sRGB. Egui draws the display view,
and `fc-render` rasterizes SVG via resvg. Merely tagging exported pixels would not make the canvas or sampled
colors profile-aware.

| Option | Benefit | Cost |
|:--|:--|:--|
| sRGB and Display P3 with published matrices and transfer functions | Two known profiles; no general ICC dependency | Requires the same color pipeline for each renderer and consistent gamut policy; cannot handle arbitrary input profiles |
| ICC color management library for import, display and export | Supports embedded profiles and platform monitor profiles | New dependency plus transform/cache, validation, and cross-platform rendering work |
| Write profile metadata only | Small | Incorrect output when encoded channels were not transformed; misleading preview |

**Pick: start with a bounded sRGB/Display P3 implementation only after agreeing on preview and export scope.**
Keep existing boards sRGB by default. “Assign” changes the interpretation without rewriting channels;
“Convert” preserves appearance in gamut and reports any clipped colors separately. Share a tested
linear-light conversion path for solids, tokens, gradients and media; preserve alpha; render an honest sRGB
fallback on a non-wide-gamut surface. Revisit ICC dependency only for arbitrary profiles or monitor transforms.
Acceptance: reference swatches within ΔE00 1 in gamut, unmodified alpha, no change to default sRGB reference
renders, explicit clipping warnings, and correct profiles when PNG exports are reopened in a second viewer.

## B13.1–B13.3 — 3D transforms, perspective and nested planes

Pencil G-08 labels 3D Transform and Perspective as Beta. It does not define the 3D property panel or a nested
depth example. Egui can draw textured 2D triangles; it cannot provide perspective-correct interpolation or a
depth buffer for overlapping items as a layer-level feature.

The proposed controls and nested states now have a separate Pencil sheet, `Design A/B · 3D and Perspective`
(`EktsH`): Preserve 3D `v2CGc`/`N9MaF9`, Flatten `A3Thft`/`NHdMv` (light/dark). The example plane colors and
values are illustrative; existing kit frames were not changed.

| Option | Benefit | Cost |
|:--|:--|:--|
| Project each layer to a quadrilateral and render with adaptive 2D tessellation | Can reuse egui and bounded raster caches; little renderer setup | Warps approximate texels, does not correctly resolve intersecting planes, and can leave export inconsistent |
| Shared projection and depth compositor for isolated 3D subtrees | Correct nested transform inheritance, flattening and overlapping planes; preview and raster export can share a path | Significant renderer and hit-testing work; software compositor needs an explicit performance budget |
| Move the app to a separate GPU 3D compositor | Can handle deeper scenes with perspective-correct sampling and depth | Changes renderer/backend assumptions and likely needs new dependencies; harder to keep headless export identical |

**Pick: a shared depth compositor isolated to 3D subtrees, with a bounded software reference renderer first.**
Keep existing 2D items on the current fast path. Persist an optional typed transform and perspective/pivot, with
explicit preserve-3D versus flatten on containers. Share matrix composition, near-plane clipping, depth ordering
and hit testing between UI and export. Use cached content textures at the visible scale, and paint only the
projected pixels in egui; do not reinterpret a 2D rotation or post an unimplemented Effects control. Rasterize
affected subtrees for formats that cannot represent the transform and disclose any loss of editability. If the
software path fails the heavy-board budget, use its tests as the GPU path's reference before adding a dependency.

**Wave 3 acceptance:** straight edges meet at the expected vanishing point; rotating a parent transforms a
preserved child in 3D view, while a flattened child matches the parent's projected plane; two intersecting
opaque planes resolve depth on both sides of their intersection; canvas and raster export disagree by at most
1 px at sampled landmarks; unaffected 2D scenes retain existing visuals and frame budget. Design the Beta
controls and nested-state examples in Pencil before connecting UI. The
[projected cover scenario](../scenarios/design-ab-projected-cover.md) defines the fixture. A quadrilateral-only
demo is not completion.
