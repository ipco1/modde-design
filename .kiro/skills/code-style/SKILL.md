---
name: code-style
description: Frankencanvas code standard, for Rust today (fc-core, fc-app on egui, fc-mcp) and the future web view of a project. Readable code for someone who arrives without the project's history, and every feature built for heavy boards (100+ images, 20-30+ videos, 40+ GIFs, lots of text). Use this skill whenever you write, change, refactor or review code in this repo, name something, or write comments or tests. Also use it whenever you touch anything that runs every frame, decodes media, imports files, saves or loads.
---

# Code style: readable code that holds a heavy board

The standard for writing Frankencanvas code: Rust today (`fc-core`, `fc-app` on egui, `fc-mcp`) and a web view of a
project later (section 8).

Two rules sit under everything else:

1. **Code is written for someone who arrives without the history.** They haven't seen the screens, the code that came
   before or the decisions made in a chat. If understanding a line means opening another file or asking someone, the
   line is badly written.
2. **Every feature is built for the target load.** One board holds 100+ images, 20–30+ videos, 40+ GIFs and hundreds
   of text cards, and a project holds many boards. Those numbers are the floor, not the ceiling (section 6).

The standard applies to new code and to the function you touch. It is not a reason for a mass pass over the repo.

## 0. Names for data (model, JSON, MCP, web)

English everywhere, and **one name per concept**:

| Concept | Name in code | Don't call it |
|:--|:--|:--|
| One canvas and its content | board (`Board`; its content is a `Document`). A folder is a board with `BoardKind::Folder` | canvas, page |
| Anything placed on a board | item (`Item`, `ItemKind`) | node, element, object |
| How an item looks on the mood board (note, media, board card) | card. A UI word, for drawing code and UI copy | |
| A titled column that stacks cards | wall (`ItemKind::Wall`). The draft calls it Column: open decision in TODO | column |
| An arrow between two items | link | edge, connection |
| A file in `assets/`, named by its content hash | asset (`AssetId`) | file, upload |
| An item that shows an asset | media (`ItemKind::Media`, `MediaKind::{Image, Gif, Video}`) | |
| A user action as data, and what it returns | command (`Command`), outcome (`Outcome`) | action, op, result |
| A canvas tool and an MCP tool | tool, both. Say which when both are in scope | |
| The folder on disk **and** a top-level board | project, both today. **Open decision** (TODO). Don't add a third meaning | |

- Fields and JSON keys are `snake_case`, with the same name in Rust, in `workspace.json`, in MCP arguments and in the
  web. A command serializes as `{"type": "board_create", ...}`. MCP tools are named noun first (`board_create`,
  `items_move`; see the mcp-parity skill).
- A field that points at another thing is named after the thing and typed as its id: `board: BoardId`,
  `wall: Option<Id>`, `asset: AssetId`. When the id and the thing are both in scope, the id is `board_id`.
- A number with a unit says it, in the type or in the name: `EVICT_AFTER: Duration`, `delays_ms`, `display_px`.
  Positions and sizes in fc-core are **world units**. Screen points get a `screen_` prefix and physical pixels a `_px`
  suffix. Mixing the spaces is a silent bug (AGENTS.md's card-text gotcha is one).
- Words go in English order: `asset_id`, never `id_asset`.
- What people write and what comes from outside (note text, file names, ffprobe output) is stored as it came. It is
  never translated or renamed.
- A name that isn't decided yet goes to the owner before you use it (TODO, "Open decisions").

## 1. Names

**1.1 The length of a name goes with its scope.** One or two letters only when the variable lives a few lines (a
closure, a short loop, a small block) or is a Rust or egui convention. If it lives more than ~10 lines, it gets a name
that reads on its own.

| Short is fine | Always a name |
|:--|:--|
| `i`, `j` (indices), `k`, `v` (map entries), `x`, `y` (coordinates), `a`, `b` (the two sides in a small helper), `e` (an error in `map_err`), `f` (`fmt::Formatter`), `ui`, `ctx` (egui), `id` | an item (`item`, not `it`), a command's args (`update`, not `c`), a transform, a bounding box, a world point, a wall, the time, the zoom, a count |

Repo-wide short names, accepted like `MCP` or `GIF`: `ws` (the `Workspace`), `doc` (a board's `Document`), `cmd` (a
`Command`), `cam` (the canvas camera), `sel` (the selection). Don't add new ones.

```rust
// Before (canvas.rs, draw_items): t, tr, bb and g live for 70 lines
let t = app.time;
for idx in order {
    let item = &app.doc.items[idx];
    let tr = app.doc.transform_at(item, t);
    let bb = tr.aabb();
    let screen_bb = Rect::from_min_max(cam.to_screen(rect, bb.min), cam.to_screen(rect, bb.max)).expand(40.0);
    if !screen_bb.intersects(rect) {
        continue;
    }
    let g = Geo::new(&cam, rect, &tr);

// After
let time = app.time;
for index in order {
    let item = &app.doc.items[index];
    let transform = app.doc.transform_at(item, time);
    let bounds = transform.aabb();
    let screen_bounds = Rect::from_min_max(cam.to_screen(rect, bounds.min), cam.to_screen(rect, bounds.max));
    if !screen_bounds.expand(CULL_MARGIN).intersects(rect) {
        continue;
    }
    let geo = Geo::new(&cam, rect, &transform);
```

**1.2 No home-made abbreviations.** `tr`, `bb`, `g`, `it`, `col`, `dup`, `kids` and `n` become `transform`, `bounds`,
`geo`, `item`, `color`, `duplicate`, `children` and `count`. Abbreviations that everybody uses are fine: MCP, ACP, GIF,
RGBA, UI, URL, `px`, `ms`, `fps`, plus the repo-wide names above.

**1.3 English in every name**, comment, log line, error message and UI string. Spanish lives in the chat with the
owner and in the owner's own documents, nowhere else.

**1.4 A bool reads as a yes/no question:** `is_hovered`, `has_caption`, `can_undo`, `wants_play`, `was_dropped`.
Never `flag`, `check`, `status`, `mode` or a bare word (`plain`, `fit`, `busy`) for a bool. A `true` or `false`
literal as an argument says nothing at the call site: `finish_pen(app, false)` should take an enum
(`finish_pen(app, PathEnd::Open)`) or become two functions.

**1.5 One name means one thing in the whole repo.** Today `w` is a wall in `command.rs`, a workspace in its tests, a
world point in `canvas.rs`, a width in `breadcrumb.rs` and a socket writer in a `remote.rs` test, so whoever reads `w`
first has to work out which. `Outcome` is the command result in fc-core and a decode result in `media/mod.rs`. A wall's
cards are `wall::children` in one file and `kids` in another. Use the name the repo already has for the concept; if
the name is taken by another concept, pick a new one.

**1.6 Numbers get a name.** A value that means something in the product (a size, a gap, a limit, a budget, a delay)
is declared once, with its unit, at the top of the file or in `theme.rs`. Plain arithmetic (`0.5` for half) needs no
name.

```rust
// Before (command.rs): 48 in free_spot; 4 in item_update and again in the transform scaling
Some((lo, hi)) => v2(hi.x + 48.0, lo.y),
*font_size = c.font_size.expect("checked").clamp(4.0, 1000.0)

// After
/// Gap between the existing content and an item placed without a position (world units).
const FREE_SPOT_GAP: f32 = 48.0;
/// Sizes a text label can have (world units). Values outside are clamped.
const MIN_FONT_SIZE: f32 = 4.0;
const MAX_FONT_SIZE: f32 = 1000.0;
```

The media budgets are the model to copy (`MAX_PLAYING`, `POSTER_SIDE`, `EVICT_AFTER`): a name, a unit, and a line that
says why that value.

## 2. Functions and flow

**2.1 One statement per line.** A tuple binding is for a pair that belongs together (`let (min, max)`), never for
declaring unrelated values on one line. A call that changes state gets its own line, not a slot inside a struct
literal.

```rust
// Before (import.rs, drop overlay)
let (pad, icon, gap, h) = (16.0, 20.0, 8.0, 40.0);

// After: layout values on the 4 px grid, named once at the top of the file
const PILL_PADDING: f32 = 16.0;
const PILL_ICON_SIZE: f32 = 20.0;
const PILL_GAP: f32 = 8.0;
const PILL_HEIGHT: f32 = 40.0;
```

```rust
// Before (command.rs, apply)
C::ProjectCreate(c) => Ok(Outcome { boards: vec![ws.add_project(non_empty(&c.name, "Untitled project"))], ..Default::default() }),

// After
C::ProjectCreate(create) => {
    let project = ws.add_project(non_empty(&create.name, "Untitled project"));
    Ok(Outcome { boards: vec![project], ..Default::default() })
}
```

**2.2 At most 120 characters per line.** Nothing formats the code yet (section 9), so wrap by hand: a long struct
literal gets one field per line, and a long chain gets one call per line.

**2.3 Early returns, no tricks.** `let ... else`, `?` and `match` are the tools. No `bool::then(..).flatten()` as a
disguised `if`, no array indexed by a bool, and no `.expect("checked")` after an `is_some()` test: bind the value with
`if let` instead.

```rust
// Before (canvas.rs)
let story_start = (!app.doc.links.is_empty()).then(|| app.doc.story_start()).flatten();

// After
let story_start = if app.doc.links.is_empty() { None } else { app.doc.story_start() };
```

```rust
// Before (command.rs, item_update)
match &mut it.kind {
    ItemKind::Note { text } | ItemKind::Text { text, .. } if c.text.is_some() => *text = c.text.clone().expect("checked"),
    _ => {}
}

// After
if let (ItemKind::Note { text } | ItemKind::Text { text, .. }, Some(new_text)) = (&mut item.kind, &update.text) {
    *text = new_text.clone();
}
```

`let _ =` on a `Result` needs a comment that says why the error can't matter, such as "the workers only hang up at
shutdown". Otherwise handle the error or show it. `draw_items` ends with a bare `let _ = app.dispatch(...)`.

**2.4 At most one conditional per expression.** `if a { x } else { y }` is the ternary. With more than two paths, or a
branch with real work in it, write a function with early returns, or a `match`.

```rust
// Before (canvas.rs, draw_items)
let phase = if reduced_motion { 0.0 } else { ((ctx.input(|i| i.time) * std::f64::consts::TAU / 1.6).sin() as f32 + 1.0) * 0.5 };

// After
/// Skeleton shimmer in 0..=1, one pulse every `SKELETON_PULSE_SECS`. Flat under reduced motion.
fn skeleton_phase(time_secs: f64, prefers_reduced_motion: bool) -> f32 {
    if prefers_reduced_motion {
        return 0.0;
    }
    let wave = (time_secs * std::f64::consts::TAU / SKELETON_PULSE_SECS).sin() as f32;
    (wave + 1.0) * 0.5
}
```

**2.5 A function does one thing, and its name says which.** If describing it takes an "and", it is two functions.
`draw_items` paints every item, *and* measures cards, *and* dispatches resize commands. The measuring can stay in the
paint pass, because immediate mode measures while it paints, but applying the resizes belongs in its own function.

About 60 lines per function and 400 per file are the ceiling, not the goal. Don't split a file just to get under the
limit: split it by topic. When a new topic would grow a file that is already over (`canvas.rs` has 1 851 lines of
input, tools, drawing and the text editor), give the topic its own module.

## 3. Data, types and errors

**3.1 Data has a shape: parse it into a typed struct at the edge.** MCP arguments, `workspace.json`, ffprobe output,
the clipboard and dropped files are read once, with serde, into named types. `serde_json::Value` stays at the edge
(the JSON-RPC envelope in `fc-mcp/src/lib.rs`) and out of the logic.

```rust
// Before (fc-mcp/src/media.rs): an untyped record read back by keys; a typo in a key still compiles
Err(reason) => skipped.push(json!({ "name": name, "reason": reason })),
// ...
let why: Vec<String> = skipped.iter().map(|s| format!("{}: {}", s["name"].as_str().unwrap_or(""), s["reason"].as_str().unwrap_or(""))).collect();

// After
#[derive(Serialize)]
struct Skipped {
    name: String,
    reason: String,
}

Err(reason) => skipped.push(Skipped { name, reason }),
// ...
let why: Vec<String> = skipped.iter().map(|file| format!("{}: {}", file.name, file.reason)).collect();
```

Three or more values that travel together are a struct with named fields, not a tuple. `Tool::ALL` is
`[(Tool, Icon, &str, Key, &str); 11]`, read back as `let (_, icon, name, key, hint) = ...`: swap `name` and `hint` and
it still compiles. The same goes for the five bools in `let (redo, undo, save, dup, up) = ctx.input_mut(...)`.

```rust
pub struct ToolInfo {
    pub tool: Tool,
    pub icon: Icon,
    pub name: &'static str,
    pub key: Key,
    pub hint: &'static str,
}
```

Ids that must not be mixed are newtypes: `#[serde(transparent)] pub struct BoardId(u64)` keeps the same JSON. Today
`Id` and `BoardId` are both aliases of `u64`, so `ItemTransform { board: item, item: board, .. }` compiles (TODO).

**3.2 The typed args are the contract.** Each MCP tool parses its arguments into its Command's args struct
(`tools::parse::<T>`), and the schemars schema of that struct is what the host sees. So a field the tool accepts is a
field on the struct, and its doc comment is its description (4.3). Never read an argument out of a `Value` by key.
Read raw JSON only where a struct can't express what matters (an absent field and `null` must mean different things),
with a comment at the read that says so.

**3.3 One error channel.** A function returns `Result<T, E>`. A refusal that the user or the agent reads ("board 12
does not exist") is the error: `CommandError`. Never write a function that returns a message *and* an error, such as
`Result<Option<String>, E>` or `(T, Option<String>)`. Partial success is data, not an error: `media_import` returns
the cards it created and the files it skipped, each with its reason.

- fc-core returns typed errors (`CommandError`, `AssetError`). `String` errors are fine at a binary's edge, because
  fc-mcp turns every error into a tool error anyway.
- Never `unwrap()` or `expect()` on outside data: files, `workspace.json`, MCP input, ffprobe output, the clipboard.
  `expect("why it can't fail")` is only for an invariant the code guarantees, as in
  `expect("document is always serializable")`. Tests may unwrap.
- A broken asset or a bad call never panics. A broken asset is a `MediaFrame::Failed`; a bad call is a tool result
  with `isError: true`.

**3.4 States and kinds are enums**, matched with `match`: `MediaKind`, `BoardKind`, `Tool`. Strings are matched only
at the edge (file extensions in `assets.rs`). On our own enums, list the variants instead of writing `_ =>`, so that a
new variant doesn't compile until someone handles it. `apply_doc` names the seven workspace-level commands in its last
arm, and `tool_name()` in fc-mcp lists every command.

## 4. Comments

**4.1 What goes in a comment:** the rule, and the why that the code can't say. In English, in full sentences, and not
cut in the middle of a line. Good ones from this repo:

```rust
// Stream the hash so large videos are never loaded whole.                                        (assets.rs)
// Check the target first, so a bad board or wall doesn't leave copied files behind for nothing.  (fc-mcp media.rs)
// Rounded so float noise (0.1 s -> 99.999 ms) does not hold a frame back.                        (media/still.rs)
```

**4.2 What doesn't go in a comment:** anything that lives in git or in another document.

- Commit hashes, dates, the names of people or agents, and sections of design docs go in the commit message or in
  AGENTS.md. Who owns a file is in AGENTS.md's table, not in a header such as ``//! OWNER: agent `core-wall`.``
- History ("legacy", "moved to", "v2", "as before", "the old X") talks about code that no longer exists. Write the
  rule instead. `theme.rs` keeps four aliases (`BG`, `CANVAS`, `PANEL`, `TEXT_DIM`) under
  `// Legacy names (used across the app). Values moved to the v3 palette.` When you touch a use, switch it to the real
  token, and delete each alias once nothing uses it.
- Don't repeat the item's own name (`/// Draws a wall.` on `draw_wall`).

**4.3 Every function that isn't obvious gets a `///` doc comment**, in the form the code already uses: what it does
or returns first, then the odd case. Don't start with the function's name, since rustdoc already shows it.

```rust
/// Applies a command. On error nothing is changed.
/// Decode size bucket for a card covering `display_px` physical pixels.
```

Each file starts with a `//!` that says what the module is for and what its contract is (see `app.rs` and
`media/mod.rs`). Doc comments on Command args structs and their fields **are the MCP tool descriptions**, through
schemars. Write them for an agent, and say what the user would do in the UI to get the same result.

**4.4 Odd behaviour always gets a comment**, unless you fix it. `item_update` clamps `font_size` to 4–1000 without an
error, and the field's doc comment only says "Text label font size." An agent that sends 2 000 gets 1 000 and is
never told.

**4.5 Deliberate shortcuts:** `// ponytail: <what was simplified>, <when to change it>`. Use the same tag on anything
invented (sample data, new UI, colours), as AGENTS.md says. A budget's ponytail shows the math:
`// ponytail: 512 px keeps 50 posters ~60 MB of VRAM; zoomed-in paused videos look a bit soft.`
When the "when" arrives, do the change. The `tone` palette in `projects.rs` is a copy "until theme.rs exposes
light-chrome tokens", and theme.rs has them now.

## 5. UI code (egui)

**5.1 Shape of a file:** the `//!` module doc, then `use`, the constants, the module's types (its `*State`), the entry
(`pub fn show`), and then the private helpers in the order the entry calls them. One topic per module.

**5.2 The UI never changes the model.** It emits a `Command` through `app.dispatch` (MCP parity). UI-only state
(hover, a drag in progress, the camera, an open menu) lives in named fields of the module's state struct, like
`CanvasState`.

**5.3 Derived values get a name before the paint call**, instead of being computed inside it. The media branch of
`draw_items` does it right:

```rust
let is_hovered = hovered == Some(item.id);
let wants_play = *media == MediaKind::Video && (is_hovered || app.sel.items.contains(&item.id));
// Decode near the size the card covers on screen (physical pixels).
let display_px = g.size.max_elem() * g.s * ctx.pixels_per_point();
let frame = app.media.frame_sized(&ctx, asset, *media, wants_play, is_hovered, display_px);
```

**5.4 No silenced lints.** Write `#[expect(lint, reason = "...")]`, never `#[allow(lint)]`: it says why, and it warns
once the lint stops firing. `#[allow(clippy::too_many_arguments)]` on `draw_media` (nine parameters) is the case to fix
when you touch it: group the parameters in a struct, or write the reason. `as` casts are for display math
(`f64 as f32`); a value that gets saved or indexes something converts with `try_from`.

**5.5 Colours and sizes live in `theme.rs`**, named by role, with one name per colour. No `Color32::from_rgb` in a
widget file. Today `canvas.rs` and `projects.rs` declare theme colours again under other names (`BOARD_BG` is
`theme::CANVAS_BG`, `HAIRLINE` is `theme::LINE`, `tone::DANGER` is `theme::BLOOD`). Switch a use to the theme token
when you touch it. The design rules in AGENTS.md apply: grey chrome, one blue accent `#2563EB`, text contrast ≥ 4.5:1,
the 4 px grid, Phosphor duotone icons, no emoji as icons, and reduced motion respected.

## 6. Performance at the target load

The target user's board has **100+ images, 20–30+ videos, 40+ GIFs and hundreds of text cards**, in a project with
many boards. Design for that load, build for it, and check against it before you say done. The failure to avoid is the
owner's bug report in AGENTS.md: select all the videos, they all play, and the viewport crumbles.

**6.1 Per-frame work follows what is on screen, not what is on the board.**

- Cull first. Skip what is outside the viewport before any media request, text layout or allocation. `draw_items`
  does this; `draw_links` doesn't yet.
- Use levels of detail. A card too small to read draws a block instead of text (`Geo::shows_text`). Media decodes near
  the size it covers on screen (`decode_side(display_px, ...)`) and again sharper when the card grows.
- Work over a whole board or project runs when something changes, not every frame. Cache derived data (draw order, id
  indexes, search) and key it on a revision that `dispatch` bumps. `at_rest` shows the pattern: it compares the
  workspace with the last undo snapshot only when `has_uncommitted_changes` is set. `draw_order` still rebuilds its
  sets and maps every frame (TODO).

**6.2 No hidden O(n²).** `Vec::contains`, `iter().find` and `Document::item(id)` (a linear scan) don't go inside a
loop over items or links. Build a `HashMap` or `HashSet` once, before the loop. The cost is invisible at 50 cards and
shows at 1 000.

```rust
// Before (canvas.rs, link_endpoints, called for every link on every frame): two scans of all items per link
let a = doc.transform_at(doc.item(from)?, t);
let b = doc.transform_at(doc.item(to)?, t);

// After: one map per frame (or one on the Document, rebuilt when items change)
let items_by_id: HashMap<Id, &Item> = app.doc.items.iter().map(|item| (item.id, item)).collect();
for link in &app.doc.links {
    let (Some(from), Some(to)) = (items_by_id.get(&link.from), items_by_id.get(&link.to)) else { continue };
```

**6.3 Nothing slow on the UI thread.** File I/O, hashing, decoding, ffmpeg and ffprobe, serializing the whole
workspace and the network all run on a worker. The result comes back to the frame loop, which picks it up without
blocking: a channel drained once per frame (`media/mod.rs`) or a `JoinHandle` checked with `is_finished` (`import.rs`).
Meanwhile the card shows a skeleton, or the hint line shows the progress. Known gap (TODO): autosave clones the
workspace and writes the JSON on the UI thread after each edit.

**6.4 Every resource has a named budget and an eviction rule:** threads (`WORKERS`), playing videos (`MAX_PLAYING`),
decode sizes (`decode_side` up to `IMAGE_MAX_SIDE`, `GIF_MAX_SIDE` and `VIDEO_MAX_SIDE`; `POSTER_SIDE`), GIF frames
(`GIF_MAX_FRAMES`, `GIF_TEXTURE_BUDGET`) and cache lifetime (`EVICT_AFTER`). A new kind of resource (textures,
processes, threads, sockets, memory) doesn't ship without its budget. Do the memory math at the target load and write
it next to the constant, as `GIF_TEXTURE_BUDGET` does: 40 GIFs of 60 frames at 256 px take ~350 MB and fit, and at
512 px they would take ~1.2 GB, so each keeps about every third frame.

**6.5 Repaint only while something moves.** Call `request_repaint` or `request_repaint_after` only while a video
plays, a GIF animates or a skeleton waits, and never for decoration under reduced motion. An idle board costs no
frames.

**6.6 The model stays light.** fc-core holds ids, numbers and text, never pixels, decoded frames or file bytes. Undo
keeps up to 200 snapshots of the whole `Workspace`, so every byte in the model is paid for up to 200 times.

**6.7 Check it, with numbers.**

- Measure in a release build (`cargo run --release`). The dev profile optimizes the dependencies (`opt-level = 2`)
  but not our crates, so dev builds run slower than what users get.
- Before saying a feature is fast, try it on a heavy board: select all, zoom out until everything is on screen, pan,
  drop 30 files at once, and type in a note. Until there is a generator (TODO), fill a throwaway project with fc-mcp
  offline (`media_import`, `item_create`). ffmpeg's `testsrc` makes test media; vary a filter such as `hue` so the
  files differ, because identical files are stored once. Keep the project path short: live mode's socket path can't
  pass 107 bytes (TODO).
- Watch for hitches while panning, CPU at idle (it should be near zero), and memory and VRAM (`htop`, the process table
  of `nvidia-smi`). If the per-process VRAM doesn't move as cards load, compare debug builds instead: texture sizes
  don't depend on the build.
- Say in your report what you measured and what you couldn't.

## 7. Tests

- A test's name is a sentence that states the rule. The repo mostly does this already:
  `deleting_a_board_card_deletes_the_board_and_duplicate_skips_it`, `bad_input_is_a_tool_error_not_a_crash`,
  `without_a_running_app_the_server_falls_back_to_offline`. A test is the best documentation of the shape of the data.
- A name that lists topics (`links_paths_style_order_keys`, `items_and_walls`) is several tests in one. Split it when
  you touch it, one rule per test.
- Names inside tests follow section 1: `let (mut workspace, project) = ...`, not `let (mut w, p) = ws();`.
- Every Command has a core test and an MCP test (mcp-parity). A budget, a size bucket or an eviction rule gets a test
  of its rule.

## 8. Web view (future)

The web view isn't built and its stack isn't decided. These rules hold now, so it stays possible:

- **fc-core is the contract.** The web view reads the same project (`workspace.json` + `assets/`) through fc-core's
  types or their JSON. Keep fc-core free of egui, OS threads, child processes, sockets and file dialogs (today its
  dependencies are serde, schemars, blake3 and imagesize). Platform code lives in fc-app or fc-mcp.
- **One wire format:** the serde JSON of fc-core types, with `snake_case` fields and commands as
  `{"type": "board_create", ...}`. The web uses those names as they are and doesn't rename contract fields.
- **Types come from Rust.** The web's types are generated from the JSON Schemas that schemars already derives, never
  written by hand. (This is the lead's judgment; the generator gets chosen with the stack.)

If the web view is the egui app compiled to wasm, sections 0–7 apply as they are. Media playback then needs a browser
path, because there is no ffmpeg process and no OS thread in a browser.

If it's a TypeScript front (React, as in the owner's original guide):

- File structure: imports, types, constants, pure helpers, small components, and the main component last. One
  component per topic. Past about 300 lines or 5 components, split the file by topic.
- State has a name: `const [form, setForm]`, not `[s, setS]`. When changing one field changes others, that is a named
  function or a `useReducer`, not an effect hidden inside a setter.
- Derived values get a name before the JSX instead of being computed inside it.
- Types always: no `// @ts-nocheck`, `as any` or `as never`, and no cast of a response (`body as BoardRead`). The
  generated types are the contract.
- Colours and sizes go in CSS variables built from the same tokens as `theme.rs`, never in the TSX.
- The performance rules are the same: render only what is on screen, load media at the displayed size
  (`loading="lazy"`, `srcset`, `preload="none"` with a poster), keep a playback budget for videos and GIFs, and do no
  work on the main thread per animation frame.
- The formatter and linter get decided with the stack.

## 9. How it's enforced

- `cargo clippy --workspace --all-targets` with no warnings in your files, and `cargo test --workspace`.
- Formatting isn't enforced yet. There is no `rustfmt.toml`, and `cargo fmt --check` reports 567 diffs at rustfmt's
  default width of 100. The proposal (owner's call, in TODO) is a `rustfmt.toml` with `max_width = 120`, then one
  formatting commit with no other change. Until then, don't run `cargo fmt` on the workspace, because it rewrites
  every file under the other agents' feet. Wrap by hand.
- Names, comments, typed data and budgets are checked in code review, with the checklist below.
- The web front's tooling gets decided with its stack.

## Checklist before "done"

- [ ] Names read on their own: no new abbreviations, bools are questions, no `true`/`false` literal arguments.
- [ ] Values that mean something are named, with their unit. Colours and sizes come from `theme.rs`.
- [ ] One statement per line, 120 columns at most, at most one conditional per expression, no tricks.
- [ ] Data is typed at the edge. One error channel. No `unwrap` on outside data, no bare `let _ =` on a `Result`.
- [ ] Comments say the rule and the why. No history, names or dates. `ponytail:` on every shortcut.
- [ ] Per frame: culled, no O(n²), nothing slow on the UI thread, repaint only while something moves.
- [ ] A new resource has a budget, an eviction rule and its memory math at the target load.
- [ ] Tests are named as rules. Clippy is clean. Anything performance-sensitive was tried in a release build on a
  heavy board.
