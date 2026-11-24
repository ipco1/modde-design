---
name: code-style
description: Frankencanvas code standard, for Rust today (fc-core, fc-app on egui, fc-mcp, fc-net) and the future web view of a project. Readable code for someone who arrives without the project's history, every feature built for heavy boards (100+ images, 20-30+ videos, 40+ GIFs, lots of text), and every change to shared data written so it can sync later through a server (cloud) or between peers (P2P). Use this skill whenever you write, change, refactor or review code in this repo, name something, or write comments or tests. Also use it whenever you touch anything that runs every frame, decodes media, imports files, saves or loads, parses outside data, adds a Command or an id, or talks to another process or the network.
---

# Code style: readable, fast, and ready to sync

The standard for writing Frankencanvas code: Rust today (`fc-core`, `fc-app` on egui, `fc-mcp`, `fc-net`) and a web
view of a project later (section 9).

Three rules sit under everything else:

1. **Code is written for someone who arrives without the history.** They haven't seen the screens, the code that came
   before or the decisions made in a chat. If understanding a line means opening another file or asking someone, the
   line is badly written.
2. **Every feature is built for the target load.** One board holds 100+ images, 20–30+ videos, 40+ GIFs and hundreds
   of text cards, and a project holds many boards. Those numbers are the floor, not the ceiling (section 6).
3. **Every change to shared data can travel.** Today one person edits a local folder. Later the same project syncs
   through a server or between peers (DR10). A `Command` is what travels, so it must mean the same thing on every
   machine that applies it, and anything that arrives from outside is treated as hostile (section 8).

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
| One applied command with its author, time and transaction | operation (`Operation`) | event, change |
| A canvas tool and an MCP tool | tool, both. Say which when both are in scope | |
| The folder on disk **and** a top-level board | project, both today. **Open decision** (TODO). Don't add a third meaning | |
| A copy of a project on one machine (later: one device in a sync) | replica | client, node, peer (except in P2P transport code) |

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
// Before: t, tr, bb and g live for 70 lines of a draw loop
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
(`finish_pen(app, PathEnd::Open)`) or become two functions. More than three bools in one struct are usually one enum.

**1.5 One name means one thing in the whole repo.** `w` has been a wall, a workspace, a world point, a width and a
socket writer in different files, so whoever reads `w` first has to work out which. `Outcome` is the command result
in fc-core and a decode result in `media/mod.rs`. Use the name the repo already has for the concept; if the name is
taken by another concept, pick a new one.

**1.6 Numbers get a name.** A value that means something in the product (a size, a gap, a limit, a budget, a delay)
is declared once, with its unit, at the top of the file or in `theme.rs`. Plain arithmetic (`0.5` for half) needs no
name. Long literals get separators: `5_000`, `4 * 1024 * 1024`.

```rust
// Before (command.rs): 48 in free_spot; 4 and 1000 in item_update
Some((lo, hi)) => v2(hi.x + 48.0, lo.y),
*font_size = c.font_size.expect("checked").clamp(4.0, 1000.0)

// After
/// Gap between the existing content and an item placed without a position (world units).
const FREE_SPOT_GAP: f32 = 48.0;
/// Sizes a text label can have (world units). Values outside are clamped.
const MIN_FONT_SIZE: f32 = 4.0;
const MAX_FONT_SIZE: f32 = 1000.0;
```

The media and journal budgets are the model to copy (`MAX_PLAYING`, `POSTER_SIDE`, `EVICT_AFTER`, `MAX_UNDO_WEIGHT`):
a name, a unit, and a line that says why that value.

## 2. Functions and flow

**2.1 One statement per line.** A tuple binding is for a pair that belongs together (`let (min, max)`), never for
declaring unrelated values on one line. A call that changes state gets its own line, not a slot inside a struct
literal.

```rust
// Before (a drop overlay)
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

**2.2 At most 120 characters per line.** Nothing formats the code yet (section 10), so wrap by hand: a long struct
literal gets one field per line, and a long chain gets one call per line.

**2.3 Early returns, no tricks.** `let ... else`, `?` and `match` are the tools. No `bool::then(..).flatten()` as a
disguised `if`, no array indexed by a bool, and no `.expect("checked")` after an `is_some()` test: bind the value with
`if let` instead.

```rust
// Before
let story_start = (!app.doc.links.is_empty()).then(|| app.doc.story_start()).flatten();

// After
let story_start = if app.doc.links.is_empty() { None } else { app.doc.story_start() };
```

```rust
// Before (command.rs, item_update: still there, fix it when you touch it)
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
shutdown". Otherwise handle the error or show it.

**2.4 At most one conditional per expression.** `if a { x } else { y }` is the ternary. With more than two paths, or a
branch with real work in it, write a function with early returns, or a `match`.

```rust
// Before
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
A draw pass that paints every item *and* measures cards *and* dispatches resize commands is three jobs. The measuring
can stay in the paint pass, because immediate mode measures while it paints, but applying the resizes belongs in its
own function.

About 60 lines per function and 400 per file are the ceiling, not the goal. Don't split a file just to get under the
limit: split it by topic. When a new topic would grow a file that is already over (63 files are, `command.rs` has
~1 450 lines), give the topic its own module, as `canvas/` did.

**2.6 Reuse before you write, and keep the surface small.**

- Search before adding a helper (`grep` the name of the concept, read the module's `//!`). Two copies of the same
  function drift apart: `offset_seconds` (local time zone) lives twice, in `fc-app/src/clock.rs` and
  `fc-mcp/src/tools/task.rs`, and the import grid (`grid_centers`, `card_size`) twice in fc-app and fc-mcp. Code that
  two crates need goes into the crate both depend on, and the copy is deleted in the same change.
- `pub` only what another module uses; `pub(crate)` or private otherwise. A private function can change without
  checking callers.
- No commented-out code, no unused functions kept "for later", no `_old` copies. Git keeps the history.
- A trait, a generic or a macro needs at least two real users. One implementation is a plain function or struct.

## 3. Data, types and errors

**3.1 Data has a shape: parse it into a typed struct at the edge.** MCP arguments, `workspace.json`, a peer's message,
ffprobe output, the clipboard and dropped files are read once, with serde, into named types. `serde_json::Value`
stays at the edge (the JSON-RPC envelope in `fc-mcp/src/lib.rs`) and out of the logic.

```rust
// Before (fc-mcp): an untyped record read back by keys; a typo in a key still compiles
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

Three or more values that travel together are a struct with named fields, not a tuple: swap two `&str` in a tuple
and it still compiles.

Ids that must not be mixed are newtypes: `#[serde(transparent)] pub struct BoardId(u64)` keeps the same JSON.
`ids.rs` does it for colours, labels, tasks and the rest; `Id` (item) and `BoardId` are still `u64` aliases, so
`ItemTransform { board: item, item: board, .. }` compiles (TODO).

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
- Never `unwrap()` or `expect()` on outside data: files, `workspace.json`, MCP input, a peer's message, ffprobe
  output, the clipboard, a web page. `expect("why it can't fail")` is only for an invariant the code guarantees, as in
  `expect("document is always serializable")`. Tests and benches may unwrap.
- Nothing from outside panics us. A broken asset is a `MediaFrame::Failed`; a bad call is a tool result with
  `isError: true`; a bad page is a link card without a preview. A panic on a worker thread silently kills that
  worker, and in `fc-mcp` it ends the agent's connection.

**3.4 States and kinds are enums**, matched with `match`: `MediaKind`, `BoardKind`, `Tool`. Strings are matched only
at the edge (file extensions in `assets.rs`, compared without case: `PHOTO.JPG` is a JPEG). On our own enums, list the
variants instead of writing `_ =>`, so that a new variant doesn't compile until someone handles it. `tool_name()` in
fc-mcp lists every command.

**3.5 Make invalid values impossible to store, not just to create.** A rule checked only inside `apply` protects the
UI and MCP, but not a `workspace.json` edited by hand, an old file, or (later) a peer's operation. Where a string has a
format (a date, a time, a hex colour, a URL), give it a newtype whose `Deserialize` checks the format, so every way in
goes through the same check. Today `due_date: Option<String>` is checked by `check_task` on apply, while
`calendar.rs` slices it as `date[..7]`: a non-ASCII date from disk panics the calendar.

Numbers from outside are checked too: positions and sizes must be finite (`NaN` and infinity break hit testing and
layout forever once saved), counts and lengths have a maximum (section 8.7).

**3.6 Text is UTF-8: never cut a string at a byte index you didn't get from that string.** `&text[..12]` panics if
byte 12 is inside a character, and outside text (web pages, notes, file names) is full of them. This crashed for real:
`decode_entities` in `fc-net/src/page.rs` did `rest[..rest.len().min(12)]`, so a page whose title held `&`, ten
letters and an `é` panicked the link-preview parser. It now searches the bytes, and a test tries every distance.

- Search for an ASCII delimiter in the bytes: `rest.as_bytes().iter().take(12).position(|&byte| byte == b';')`. A
  position of an ASCII byte is always a character boundary.
- Cut by characters with `char_indices()`, or ask for a slice that may not exist with `text.get(..end)`, which gives
  `None` instead of panicking.
- Byte slicing is fine for data you built or checked as ASCII (`text.is_ascii()` first, as `kinds/mod.rs` does for
  dates and times; hex hashes).
- A user-visible length ("40 characters") counts `chars()`, not `len()`.

## 4. Comments

**4.1 What goes in a comment:** the rule, and the why that the code can't say. In English, in full sentences, and not
cut in the middle of a line. Good ones from this repo:

```rust
// Stream the hash so large videos are never loaded whole.                                        (assets.rs)
// Check the target first, so a bad board or wall doesn't leave copied files behind for nothing.  (fc-mcp media.rs)
// Rounded so float noise (0.1 s -> 99.999 ms) does not hold a frame back.                        (media/still.rs)
// SAFETY: `localtime_r` only writes the `tm` we pass and is thread-safe; a zeroed `tm` is a valid value. (clock.rs)
```

**4.2 What doesn't go in a comment:** anything that lives in git or in another document.

- Commit hashes, dates, the names of people or agents, and sections of design docs go in the commit message or in
  AGENTS.md. Who owns a file is in AGENTS.md's table, not in a header such as ``//! OWNER: agent `core-wall`.``
- History ("legacy", "moved to", "v2", "as before", "the old X") talks about code that no longer exists. Write the
  rule instead. If you keep an alias for old names while callers move, say when it goes, and delete it once nothing
  uses it.
- Don't repeat the item's own name (`/// Draws a wall.` on `draw_wall`).

**4.3 Every function that isn't obvious gets a `///` doc comment**, in the form the code already uses: what it does
or returns first, then the odd case. Don't start with the function's name, since rustdoc already shows it.

```rust
/// Applies a command. On error nothing is changed.
/// Decode size bucket for a card covering `display_px` physical pixels.
```

Each file starts with a `//!` that says what the module is for and what its contract is (see `app.rs`,
`media/mod.rs`, `canvas/index.rs`, `journal.rs`). Doc comments on Command args structs and their fields **are the MCP
tool descriptions**, through schemars. Write them for an agent, and say what the user would do in the UI to get the
same result.

**4.4 Odd behaviour always gets a comment**, unless you fix it. `item_update` clamps `font_size` to 4–1000 without an
error, and the field's doc comment only says "Text label font size." An agent that sends 2 000 gets 1 000 and is
never told.

**4.5 Deliberate shortcuts:** `// ponytail: <what was simplified>, <when to change it>`. Use the same tag on anything
invented (sample data, new UI, colours), as AGENTS.md says. A budget's ponytail shows the math:
`// ponytail: 512 px keeps 50 posters ~60 MB of VRAM; zoomed-in paused videos look a bit soft.`
When the "when" arrives, do the change. Anything that can't sync yet (section 8) gets one too, saying what sync will
need: `author.rs` does it for `Author::User` without a person id.

**4.6 Every `unsafe` block has a `// SAFETY:` comment** that says why each condition of the call holds, and lives in
one small function with a safe signature. No `unsafe` in fc-core.

## 5. UI code (egui)

**5.1 Shape of a file:** the `//!` module doc, then `use`, the constants, the module's types (its `*State`), the entry
(`pub fn show`), and then the private helpers in the order the entry calls them. One topic per module.

**5.2 The UI never changes the model.** It emits a `Command` through `app.dispatch` (MCP parity). UI-only state
(hover, a drag in progress, the camera, an open menu) lives in named fields of the module's state struct, like
`CanvasState`, never in the `Workspace` (section 8.6).

**5.3 Derived values get a name before the paint call**, instead of being computed inside it:

```rust
let is_hovered = hovered == Some(item.id);
let wants_play = *media == MediaKind::Video && (is_hovered || app.sel.items.contains(&item.id));
// Decode near the size the card covers on screen (physical pixels).
let display_px = geo.size.max_elem() * geo.scale * ctx.pixels_per_point();
let frame = app.media.frame_sized(&ctx, asset, *media, wants_play, is_hovered, display_px);
```

**5.4 No silenced lints.** Write `#[expect(lint, reason = "...")]`, never `#[allow(lint)]`: it says why, and it warns
once the lint stops firing (three `#[allow]` are left, in `story.rs` and `media/mod.rs`). A function with more than ~6
parameters takes a struct. `as` casts are for display math (`f64 as f32`); a value that gets saved, sent or indexes
something converts with `try_from` or `From`.

**5.5 Colours and sizes live in `theme.rs`**, named by role, with one name per colour. Tokens are functions because
their value depends on the mode (`theme::bg_canvas()`, `theme::border()`). No `Color32::from_rgb` in a widget file,
and no second palette under other names (the `tone` module in `projects.rs` still has its own `DANGER`: switch it to
the theme token when you touch it). Shared widgets live in `widgets.rs`: use them instead of styling an egui widget
again. The design rules in AGENTS.md apply: grey chrome, one blue accent `#0070D6`, text contrast ≥ 4.5:1, the 4 px
grid, Phosphor regular icons, no emoji as icons, light and dark, and reduced motion respected.

## 6. Performance at the target load

The target user's board has **100+ images, 20–30+ videos, 40+ GIFs and hundreds of text cards**, in a project with
many boards. Design for that load, build for it, and check against it before you say done. The failure to avoid is the
owner's bug report in AGENTS.md: select all the videos, they all play, and the viewport crumbles.

**6.1 Per-frame work follows what is on screen, not what is on the board.**

- Cull first. Skip what is outside the viewport before any media request, text layout or allocation. The board index
  (`canvas/index.rs`) holds item and link bounds in a grid, plus the draw order and wall counts, rebuilt only when
  `doc_revision` changes. Query it; don't loop over `doc.items` in a frame.
- Use levels of detail. A card too small to read draws a block instead of text (`Geo::shows_text`). Media decodes near
  the size it covers on screen (`decode_side(display_px, ...)`) and again sharper when the card grows.
- Work over a whole board or project runs when something changes, not every frame. Cache derived data (draw order, id
  indexes, search, text layout) and key it on a revision that `dispatch` bumps.

**6.2 No hidden O(n²), and no allocation you can avoid in a loop.**

- `Vec::contains`, `iter().find` and `Document::item(id)` (a linear scan) don't go inside a loop over items or links.
  Build a `HashMap` or `HashSet` once, before the loop, or use the board index. The cost is invisible at 50 cards and
  shows at 1 000.
- In a per-frame loop, don't build a `String` (`format!`), a `Vec` or a `HashMap` per item when a cached value or a
  reused buffer does. Text layout is the expensive one: cache galleys by content and width.
- Clone only what you keep. Pass `&str`, `&[T]` and `&Item` instead of owned values a function only reads; clone the
  `Workspace` or a `Document` never in a frame, and only off the UI thread otherwise.

```rust
// Before: two linear scans of all items for every link, every frame
let a = doc.transform_at(doc.item(from)?, t);
let b = doc.transform_at(doc.item(to)?, t);

// After: one map (or the board index), built when the board changes
let items_by_id: HashMap<Id, &Item> = app.doc.items.iter().map(|item| (item.id, item)).collect();
for link in &app.doc.links {
    let (Some(from), Some(to)) = (items_by_id.get(&link.from), items_by_id.get(&link.to)) else { continue };
```

**6.3 Nothing slow on the UI thread.** File I/O, hashing, decoding, ffmpeg and ffprobe, serializing the whole
workspace, `fsync` and the network all run on a worker. The result comes back to the frame loop, which picks it up
without blocking: a channel drained once per frame (`media/mod.rs`) or a `JoinHandle` checked with `is_finished`
(`import.rs`). Meanwhile the card shows a skeleton, or the hint line shows the progress.

**6.4 Saving is debounced and off the UI thread.** A change only marks the app unsaved. `autosave.rs` hands a
snapshot to one save thread at most every `SAVE_INTERVAL` (1 s), the thread writes only the newest one, and Ctrl+S
and closing the window flush. So never call `FrankApp::save` per command or per frame: it is the blocking flush, for
Ctrl+S. Before this, live MCP saved after every command, up to 64 times in one frame; now an agent that creates 100
cards writes the file once. Every write goes through that one thread (two writers would share
`workspace.json.tmp`).

**6.5 Every resource has a named budget and an eviction rule:** threads (`WORKERS`), playing videos (`MAX_PLAYING`),
decode sizes (`decode_side` up to `IMAGE_MAX_SIDE`, `GIF_MAX_SIDE` and `VIDEO_MAX_SIDE`; `POSTER_SIDE`), GIF frames
(`GIF_MAX_FRAMES`, `GIF_TEXTURE_BUDGET`), cache lifetime (`EVICT_AFTER`), the operation log (`MAX_OPERATIONS`,
`MAX_LOG_BYTES`) and undo (`MAX_UNDO_STEPS`, `MAX_UNDO_WEIGHT`). A new kind of resource (textures, processes, threads,
sockets, memory, queued messages) doesn't ship without its budget. Do the memory math at the target load and write it
next to the constant, as `GIF_TEXTURE_BUDGET` does: 40 GIFs of 60 frames at 256 px take ~350 MB and fit, and at
512 px they would take ~1.2 GB, so each keeps about every third frame.

**6.6 Repaint only while something moves.** Call `request_repaint` or `request_repaint_after` only while a video
plays, a GIF animates or a skeleton waits, and never for decoration under reduced motion. An idle board costs no
frames.

**6.7 The model stays light.** fc-core holds ids, numbers and text, never pixels, decoded frames or file bytes. Undo
keeps a diff per step (`history::diff`) and one baseline copy of the workspace, so a field that is big and changes
often (a page's whole text) is paid for in every step that touches it.

**6.8 Check it, with numbers.**

- Measure in a release build (`cargo run --release`). The dev profile optimizes the dependencies (`opt-level = 2`)
  but not our crates, so dev builds run slower than what users get.
- Before saying a feature is fast, try it on a heavy board: select all, zoom out until everything is on screen, pan,
  drop 30 files at once, type in a note, and let an agent create 100 cards over live MCP. The benches in
  `fc-app/src/canvas/bench.rs` and `rich_bench.rs` build heavy boards; fc-mcp offline (`media_import`, `item_create`)
  fills a throwaway project. ffmpeg's `testsrc` makes test media; vary a filter such as `hue` so the files differ,
  because identical files are stored once. Keep the project path short: live mode's socket path can't pass 107 bytes.
- Watch for hitches while panning, CPU at idle (it should be near zero), and memory and VRAM (`htop`, the process table
  of `nvidia-smi`).
- Say in your report what you measured and what you couldn't.

## 7. Tests

- A test's name is a sentence that states the rule: `deleting_a_board_card_deletes_the_board_and_duplicate_skips_it`,
  `bad_input_is_a_tool_error_not_a_crash`, `without_a_running_app_the_server_falls_back_to_offline`. A test is the
  best documentation of the shape of the data.
- A name that lists topics (`links_paths_style_order_keys`) is several tests in one. Split it when you touch it, one
  rule per test.
- Names inside tests follow section 1: `let (mut workspace, project) = ...`, not `let (mut w, p) = ws();`.
- Every Command has a core test and an MCP test (mcp-parity). A budget, a size bucket or an eviction rule gets a test
  of its rule.
- Every parser of outside data gets a test with hostile input: empty, huge, non-ASCII at the edges of every limit,
  `NaN`, a truncated file. Where the space of inputs is big, a property test (`proptest`) states the rule: "any string
  parses without a panic", "apply then undo restores the workspace", "the same operations in the same order give the
  same workspace" (section 8.9).

## 8. Ready to sync: cloud and P2P

Nothing syncs yet. The plan (spec `.kiro/specs/kiroween-cut/`, Requirement 4) is a server that puts every replica's
Commands in one order and broadcasts them, and later possibly peers that exchange operations directly. Code written
now must not make that impossible. Each rule says what the code does today, so you know what you are building on.

**8.1 The Command is the unit of sync.** Everything that changes shared data is a `Command` applied by
`command::apply`, already true for the UI and MCP. A Command is plain serde data: no egui types, no file handles, no
local paths that another machine can't read, no pointers into memory. If an action can't be expressed as a Command
that would mean the same on another machine, it is not shared data (8.6).

**8.2 `apply` is deterministic.** The same workspace and the same Command give the same result on every machine and
every run. So inside `apply` (and what it calls):

- no clock: the time comes in the `Stamp` (`author.rs` reads the clock only in `Stamp::now`, at the edge);
- no randomness, no file system, no network, no environment, no locale;
- no iteration over a `HashMap` or `HashSet` where the order shows in the result (ids handed out, items appended,
  serialized output): use a `BTreeMap`, a `Vec`, or sort first;
- no float math whose result is saved and can differ between platforms (`sin`, `powf`, `exp` may differ in the last
  bit). Layout that every replica recomputes from saved data is fine; a value written into the model is computed once,
  by whoever issues the Command, and carried in it.

**8.3 New things get their id from the Command, not from a counter inside `apply`.** Today `apply` hands out ids from
counters (`Workspace::next_id`, `Document::next_id`, `next_part_id`). With one ordered server that still works, but two
replicas that create offline both make item 57, and a replica can't show a new card before the server answers. The
direction (lead's judgment, owner decides with DR10):

- an id is unique across replicas: the replica's number in the high bits and its own counter in the low bits of the
  same `u64`. Existing ids are replica 0, so files and JSON stay valid;
- the issuer picks the id and puts it in the Command (`id: Option<Id>`, filled by the UI or MCP before dispatch);
  `apply` uses it, refuses one that already exists, and falls back to its counter only while the field is `None`;
- don't add a new kind of counter-allocated id. When you touch a creation Command, add the optional id field.

**8.4 Commands carry intent, at the smallest grain.** Two replicas editing different things must both win.

- Change fields, not whole objects: `ItemUpdate` with `Option` fields, so a colour change and a text change on the
  same card both survive. A Command that replaces a whole item, list or document loses the other side's edit.
- Place things relative to other things, not by array index: `index: Option<usize>` (a position in a wall) points at
  a different slot once someone inserts above it. Prefer "after item X" or a fractional order key. Z order and list
  order are the same problem.
- Move by what the user did when that is what they meant (a delta for a drag of many cards), and say in the doc
  comment which one the Command uses.
- Text is the hard case. Today a page edit carries the whole text, so two people typing in the same page means the
  last one wins. Real-time text needs character-level merging (a text CRDT, such as `yrs` or automerge's text). Keep
  text edits behind the rich-text engine's edit functions (`richtext/edit.rs`) so the engine can change without
  touching every caller.

**8.5 Safe to repeat, safe to refuse.**

- Idempotent: a Command sent twice (a retry after a timeout) doesn't create twice. With ids from the Command (8.3) a
  repeated create is refused as "already exists"; operation ids (`OperationId`) let a receiver drop what it has seen.
- A Command against something that is gone or changed returns a typed refusal (`CommandError`) or applies to what is
  left, and says so. It never panics and never half-applies: on error nothing changes (already the rule of `apply`).
- Undo of a step that someone else changed since reverts only what nobody touched and reports the rest
  (`UndoReport::kept`). New undoable data follows the same rule through `history::diff`.

**8.6 Shared data and local state never mix.**

- Shared, in the `Workspace` and in Commands: boards, items, links, people, labels, trash, project info.
- Local, never synced: the camera, the selection, the open board, hover, drags, playback, window layout, recent
  items, theme and other preferences (`view_state.rs`, the UI-kit's preferences file, the UI state structs), and
  machine facts: absolute paths, the OS user, socket paths, ports.
- Assets travel by content hash (`AssetId`); a Command names the hash, never a path. `media_import` takes local paths,
  which is right for this machine's MCP and wrong for anything that arrives from another replica (spec 4.3).

**8.7 Everything from outside is hostile.** `workspace.json` from disk, an old project, MCP arguments, a web page, a
dropped file and, later, every message from a server or a peer. At that edge:

- parse into typed data that can't hold invalid values (3.5); check numbers are finite and within range;
- cap every size: string length, items per batch, rows per table, nesting depth, message bytes, files per import. A
  cap is a named constant with its unit (1.6), and going over it is a typed refusal, not a truncation nobody hears of;
- never let outside data choose a local path, a local-network address (`fc-net` refuses them; keep every fetch going
  through `fc_net::fetch`), a process to run, or an amount of memory to allocate;
- no panic on any input (3.3, 3.6). A test with hostile input proves it (section 7).

**8.8 One place decides who may do what.** When roles arrive (DR10.1), the check is one function in fc-core that
takes the author and the Command, called by `apply`'s caller for every Command, from the UI, MCP or the network
alike. No permission checks spread through UI code. Every Command already carries its author in the `Stamp`; keep it
that way, and don't add a path that applies a Command without one. `Author::User` has no person id yet (ponytail in
`author.rs`).

**8.9 Order comes from the server or a logical clock, never from wall time.** `Stamp::at_ms` is wall-clock time for
showing "edited 5 min ago". Clocks on two machines disagree, so never sort operations, pick a winner or expire
something by it across replicas. When sync arrives, order is the server's sequence number, or a Lamport or hybrid
logical clock for P2P. A property test checks it: the same operations in the same order give the same workspace on
two replicas.

**8.10 Formats are versioned and change additively.** `workspace.json` has a version and `migrate.rs` (file versions
1–4) upgrades old files. A new field gets `#[serde(default)]` so older files load; a renamed or removed field needs a
migration step and a test with an old file. Wire messages (`fc_core::remote` today, the sync protocol later) follow
the same rule, because two replicas can run different versions. Never reuse a field name for a new meaning.

**8.11 Save and send the smallest thing that changed.** Today the whole workspace (every project and board) is one
`workspace.json`, rewritten on each save. Sync will move operations, and storage will move per board. So new code
doesn't assume "save everything" is cheap (6.4), keeps a board's data inside its `Document`, and coalesces chatty
edits (a typing session) into one Command before they leave the UI.

**8.12 Offline first.** The app works with no network. Nothing waits for a server on the UI thread; a send that
fails is queued and retried, with the queue bounded (6.5) and shown when it isn't empty.

## 9. Web view (future)

The web view isn't built and its stack isn't decided. These rules hold now, so it stays possible:

- **fc-core is the contract.** The web view reads the same project (`workspace.json` + `assets/`) through fc-core's
  types or their JSON. Keep fc-core free of egui, OS threads, child processes, sockets, file dialogs and `unsafe`
  (its dependencies are serde, serde_json, schemars, blake3, imagesize and roxmltree). File reading and writing in fc-core lives in seven
  files today (`project.rs`, `assets.rs`, `versions.rs`, `view_state.rs`, `gallery.rs`, `kinds/font.rs`,
  `kinds/file.rs`). Don't add an eighth: new file access goes through those, so a browser build has few places to
  swap. Platform code lives in
  fc-app, fc-mcp or fc-net.
- **One wire format:** the serde JSON of fc-core types, with `snake_case` fields and commands as
  `{"type": "board_create", ...}`. The web uses those names as they are and doesn't rename contract fields.
- **Types come from Rust.** The web's types are generated from the JSON Schemas that schemars already derives, never
  written by hand. (This is the lead's judgment; the generator gets chosen with the stack.)

If the web view is the egui app compiled to wasm, sections 0–8 apply as they are. Media playback then needs a browser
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

## 10. How it's enforced

- `cargo build --workspace`, `cargo clippy --workspace --all-targets` with no warnings in your files, and
  `cargo test --workspace`. Plain `cargo` only covers fc-app (`default-members`).
- Formatting isn't enforced yet. There is no `rustfmt.toml`, and `cargo fmt --check` reports about 5 500 diffs at
  rustfmt's default width of 100. The proposal (owner's call, in TODO) is a `rustfmt.toml` with `max_width = 120`,
  then one formatting commit with no other change while no agent has open work. Until then, don't run `cargo fmt` on
  the workspace, because it rewrites every file under the other agents' feet. Wrap by hand.
- A stricter lint pass for reviews, not yet a gate: `cargo clippy --workspace -- -W clippy::pedantic`. Worth fixing
  where it fires in your files: `case_sensitive_file_extension_comparisons`, `string_slice`, `needless_pass_by_value`,
  `implicit_saturating_sub` and friends, `float_cmp`, `unreadable_literal`.
- Names, comments, typed data, budgets and the sync rules are checked in code review, with the checklist below.
- The web front's tooling gets decided with its stack.

## Checklist before "done"

- [ ] Names read on their own: no new abbreviations, bools are questions, no `true`/`false` literal arguments.
- [ ] Values that mean something are named, with their unit. Colours and sizes come from `theme.rs`.
- [ ] One statement per line, 120 columns at most, at most one conditional per expression, no tricks.
- [ ] Searched for an existing helper first. No duplicate, no dead or commented-out code, nothing `pub` that needn't be.
- [ ] Data is typed at the edge and can't hold invalid values. One error channel. No `unwrap` on outside data, no
  bare `let _ =` on a `Result`, no byte slicing of outside text.
- [ ] Comments say the rule and the why. No history, names or dates. `ponytail:` on every shortcut. `SAFETY:` on
  every `unsafe`.
- [ ] Per frame: culled through the board index, no O(n²), no avoidable allocation, nothing slow on the UI thread,
  no save per command, repaint only while something moves.
- [ ] A new resource has a budget, an eviction rule and its memory math at the target load.
- [ ] Sync-ready: the change is a Command with plain data, `apply` stays deterministic, new ids can come from the
  Command, field-level updates, no array positions, no local state or local paths in shared data, outside input
  capped and checked, the file format change is additive or migrated.
- [ ] Tests are named as rules, including hostile input for parsers. Clippy is clean. Anything performance-sensitive
  was tried in a release build on a heavy board.
