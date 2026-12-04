# Track 8 · Figma and Sketch files (I7.1, I7.2)

Written, not compiled: nobody ran cargo on this track (run rules). The only check made is `rustfmt --check` over the
new files, which parses them (no syntax errors). Nothing was tried against a real `.sketch` or `.fig`: the tests build
their own files, so the reader of `.fig` in particular is **unverified against Figma's output** (see "Unverified").

## What was built, per row

| Row | State | What |
|:--|:--|:--|
| I7.2 Sketch | done | `.sketch` zip → Design pages: `document.json` → pages, `pages/<id>.json` → layers, `images/*` → assets (by content hash, once per picture). Artboard → frame (background colour as fill, clipping on), group, shape group, rectangle (fixed radius and per-corner radii), oval, shape path / triangle / star / polygon (points with curve handles → pen path), text, bitmap, symbol master → component, symbol instance → instance. Fills (solid, linear / radial / angular gradient, image pattern), first border, shadows, inner shadows, layer and background blur, opacity. |
| I7.1 Figma | partial | `.fig` (bare fig-kiwi, or a zip with `canvas.fig` + `images/`): header, two deflate-raw chunks, kiwi schema and message decoded generically. CANVAS → page; FRAME / SECTION / GROUP / RECTANGLE / ROUNDED_RECTANGLE / ELLIPSE / TEXT / SYMBOL (component) / INSTANCE; VECTOR / STAR / REGULAR_POLYGON / BOOLEAN_OPERATION through `fillGeometry` (first contour) and LINE (two points) as pen paths; solid and image fills, first stroke, drop and inner shadows, blurs, corner radii, rotation. Left: zstd-compressed files, gradient transforms, text spans, auto layout, constraints (all listed below). |
| MCP | done | `design_page_import {board, path, pages?}` |
| UI | done | Dropping a `.sketch` or `.fig` on a Design board, or choosing it in the upload picker (new filter "Figma and Sketch files"), imports it instead of making a file card. On a Draft board these stay file cards. |

## One command, no new Command variant

`PagesCommand::Import(DesignImport)` (op `import`, MCP tool `design_page_import`). `fc_core::design_import::read` (the
tool and the app worker call it) opens the file, copies pictures into `assets/` and returns the command with every page
as plain `NodeSpec`s (the type `design_apply` takes), so applying it reads nothing from disk and means the same on every
replica (code-style 8.1). `design_import::apply` (routed in `command.rs`, which gives it the stamp) then:

1. makes one Design page per file page (an empty target page takes the first one);
2. builds each page's nodes with `Command::Design` in batches within `MAX_NEW_NODES` / `MAX_OPS`, pages that hold
   components first, so instances on other pages link to them (`component_link`);
3. runs the fixups: `design_apply` can't insert a pen path or a rotation, so each such node is inserted as a rectangle of
   the right box with a key, and then becomes the path / is turned (`ImportedPage::fixups`, instances' copies of those
   parts are updated too);
4. a refused batch is retried layer by layer, then with components and instances as plain frames, then the layer is
   dropped and counted. If page creation itself fails, the pages made are deleted and the target page restored.

The outcome returns the pages as `boards` and `notes`: the first note is the summary, then what was left out as
`N × what` lines.

## What each format maps and what it drops

Both: layer opacity, hidden layers (kept hidden), names, boxes (positions in Design are from the frame, so a group's
offset is added to its children), rotation of leaf layers (frames, groups and instances lose it). Dropped and listed:
layers nested deeper than 32 levels, layers over the node limits, flips, rotated groups / frames / instances, symbol and
instance overrides, text spans with their own style (the first span's style is used), borders outside the shape
(drawn centred), extra borders (only the first is kept), curves with unequal handles (our paths mirror the outgoing
handle), blend modes, pictures that can't be read.

Sketch only: shared layer and text styles and library symbols (counted, not kept), clipping masks (the masked layers
show whole), boolean operations (shapes stay separate), slices / hotspots / unknown classes, text without a readable
string (Sketch before 52 stored it as a binary archive), gradient borders (first colour), motion and zoom blur.

Figma only: gradient fills (first stop's colour), internal canvases (library components), ellipse arcs and rings (full
ellipse), vector shapes without a readable outline, extra contours of a vector, effects other than shadows and blurs,
every node type that isn't in the table above (FigJam objects, stickies, tables, widgets…), instances whose main isn't
in the file become empty frames.

Refused with a typed error ([`ImportError`], `Display` is what the tool and the status line say): not a zip or
fig-kiwi, broken or truncated zip or container, chunk that doesn't inflate, a kiwi schema or message that doesn't hold
together, caps hit (`MAX_FILE_BYTES` 1 GiB, `MAX_ENTRY_BYTES` 128 MiB per page / canvas, `MAX_UNPACKED_BYTES` 2 GiB,
`MAX_ZIP_ENTRIES`, `MAX_PAGES`, `MAX_NODES`, kiwi definitions / fields / depth / value count), **zstd** data and
**FigJam** boards (`ImportError::Unsupported`), a page asked for that isn't there.

## Files

New: `crates/fc-core/src/design_import/{mod,build,package,sketch,kiwi,fig,apply,tests}.rs`,
`crates/fc-mcp/src/tools/design_import.rs`, `crates/fc-mcp/tests/design_import_tools.rs`,
`crates/fc-app/src/import/design_file.rs`.
Edited (small, additive): `fc-core/src/lib.rs` (module), `design_pages.rs` (the `Import` variant, `board()`, one refusing
arm), `command.rs` (one arm routing the import with its stamp), `fc-mcp/src/tools/{mod,design_pages}.rs` (family and
`tool_name`), `fc-mcp/tests/handler.rs` (`design_page_import` in `ALL_TOOLS`), `fc-app/src/import.rs` (the `design_file`
module, one `ImportState` field, the picker filter, one `take` call in `import_sources`, one `poll` call).

## Tests written (not run)

fc-core `design_import/tests.rs`: a Sketch file with two pages end to end (artboard, rectangle with radius / border /
shadow, text with font and weight, group offset, oval, open curved path, bitmap into assets, symbol master and linked
instance on another page, dropped list); page filter and `NoSuchPage`; instance without a main becomes an empty frame;
import into a non-design board changes nothing; broken Sketch files (truncated zip, no document, not UTF-8 page or
document, missing file); nesting past the limit; the command's JSON round trip. A kiwi writer for the tests builds a
fig-kiwi canvas (frame, rectangle, text): imports with right boxes, fills, radius and font; non-UTF-8 name; truncated at
nine cut points, chunks that don't inflate, a chunk length past the end, zstd, FigJam; an array count past the data; a
schema with a missing type, an oversized count and a number cut short; kiwi numbers round trip; the rotated-box
arithmetic. fc-mcp `design_import_tools.rs`: a Sketch file into a design space (pages, names, counts, summary note),
page filter by name into a non-empty space, and the refusals (relative path, missing file, text file, truncated zip,
FigJam, non-design board).

## Ponytails (in the code, `// ponytail:`)

- Font family from a PostScript name splits CamelCase into words (`SFProText` → `SF Pro Text`); breaks names like
  `ABeeZee`. A lookup of installed PostScript names would be exact.
- Sketch angular gradients start at 12 o'clock (-90°) like CSS: unchecked.
- Figma gradients keep their first stop's colour (the paint's transform matrix isn't read).
- Figma path command numbers (0 close, 1 move, 2 line, 3 quadratic, 4 cubic, little-endian f32) are from memory.
- The toast and status line of the app import are my UI (no Pencil design for an import result); no page picker in the
  UI (the tool has `pages`).

## Unverified (read before trusting `.fig`)

The kiwi decoder follows evanw/kiwi's published binary format and is tested against a writer I wrote from the same
description, so a shared misreading of the format would pass. The Figma field names (`nodeChanges`, `guid`, `parentIndex`
with `position`, `transform` m00…m12, `size`, `fillPaints`, `strokePaints`, `strokeWeight`, `effects`, `textData`,
`fontName`, `lineHeight`, `symbolData`, `fillGeometry` / `commandsBlob`, `blobs[].bytes`, `frameMaskDisabled`, `arcData`,
`internalOnly`) and that group children are positioned relative to their group are from memory of Figma's public schema.
A name that isn't there reads as absent (the layer is dropped and listed), never guessed, but a try with a real `.fig`
saved by the current Figma app is the first thing to do by hand. Same for a real `.sketch` of Sketch 2024+.

## Requests for the lead

1. **zstd for `.fig`** (newer files, likely): add the `zstd` crate (C) or `ruzstd` (pure Rust) to fc-core and call it in
   `fig::inflate`, the only place that sees chunk bytes (it refuses zstd by name today).
2. `mcp-parity` inventory row (not added here to avoid table conflicts between tracks): "Design › Import a Sketch or
   Figma file (drop it on the canvas, upload picker; File ▸ Import has no entry yet) | `design_page_import` | [x]".
   The File menu entry "Import Figma…" / "New from Sketch file" of the specs is not built: the picker and the drop are
   the UI.
3. The operation record keeps recent commands; an import command carries every node of the file, so a big import is one
   large record entry (the journal's byte cap evicts it first). Same trade-off as `project_import`.
4. Compile watch list: `design_import/apply.rs` relies on `Workspace::boards` (public map), `Workspace::delete`,
   `components::ComponentRole::Part(part).source` and `Document::item_mut`; `kiwi.rs`/`fig.rs` rely on
   `flate2::read::DeflateDecoder` (already a dependency); `package.rs` mirrors `project_archive.rs`'s zip calls
   (`entry.name().map(...)`, `by_index`, `size`, `is_dir`) for zip 9. `sketch.rs` uses `serde(deserialize_with)` with a
   generic `lenient` helper. `tests.rs` uses `flate2::write::DeflateEncoder` and `zip::ZipWriter`.
