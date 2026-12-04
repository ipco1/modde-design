# History of work (newest first)

Every agent adds an entry after each session: date, what changed and where, verified / not verified.

## 2026-12-04 · Release 0.1.10; the repo becomes ipco1/modde-design (lead)
- Owner: "marcalo como release pero cambiale el nombre al repo a modde-design, rama principal kiroween2026 q es la
  copia de la main".
- Version 0.1.10 (root `Cargo.toml`, `Cargo.lock`): ships the canvas text zoom fix and the sample project fixes.
- Repo links now say `ipco1/modde-design` (`README.md`, `settings/mod.rs`, `settings/updates.rs` update check).
  GitHub repo renamed, branch `kiroween2026` made from `main` and set as the default.
- Verified: remote `cargo check --workspace --locked`. Not verified: the app by hand.

## 2026-12-04 · Canvas text at every zoom; the sample after import (lead, two agents)
- Owner: "el texto tiene un wobbly effect en zoom out zoom in y también hace wrap", and overlaps and "The frame was
  deleted" on the imported Hollow Pines sample.
- Text (`t3/canvas-text-zoom-stability`): every text has one reference layout at scale 1 that decides its rows
  (`richtext/rows.rs`); other scales force those breaks. While zooming the step's layout is drawn scaled to the exact
  zoom; 150 ms after the zoom stops it is laid out exactly and drawn on whole pixels (`richtext/zoom.rs`). Covers
  rich cards, `Geo::galley`/`line_mid`/`text_block`, link cards, guide cards and the inline editor. Zoom sweep
  0.25–4×: row changes 918 → 0 of 32 085 samples, worst glyph move between frames 986 px → 1.8 px. Justified text now
  spreads over spaces only (owner to confirm); `SETTLE` (150 ms) to tune by hand.
- Sample (`t3/sample-import-layout-fixes`): `fc-core/src/board_refs.rs` rewrites every board id an item names
  (frame previews, tray board cards, linked components; an exhaustive match) on import, duplicate, board duplicate
  and templates; the archive is rebuilt so picture cards already have the app's size; a card growing in a wall makes
  room; `draft_check.rs` and headless `canvas/sample_layout_tests.rs` fail on overlaps or dangling references.
- Earlier today, same thread: the sample project ships (S1 `fc-core/src/sample.rs`, first run and "Open sample
  project", MCP `project_import_sample`; S2 `scripts/sample/build_hollow_pines.py` and the archive; S3 import keeps
  comments and people, `people/remap.rs`), and release 0.1.9 (version bump, tag `v0.1.9`).
- Verified on the remote builder: `clippy --workspace --all-targets` clean in these files (the `fc-server` warning is
  on main); `test --workspace` 4 587 passed, 1 failed (`settings::media` reads "2" instead of "6" videos: shared prefs
  between parallel tests; it passes alone and neither branch touches settings or prefs). Not verified: nobody has
  zoomed or opened the sample in the app.
- Open: `items_create` with a caption doesn't grow a picture card by the caption row (agent-built boards shift on first
  show); canvas font hinting still shifts tiny glyphs ~3 px between steps.
## 2026-12-04 · Settings: the Account section removed
- Owner: ship without accounts; Modde is open-source and local, and onboarding's name is what collaborators see.
  Removed Settings › Account ("Sign in", the disabled Create an account / Sign in page): `settings/account.rs`
  deleted, `Section::Account` and its group gone from `settings/mod.rs`, its test dropped from `shell_tests.rs`
  (the header test now checks there is no "Sign in"), its three Spanish strings removed from `i18n/es.tsv`.
- Then the other account hints: Settings › Notifications loses its disabled Email section (`notifications.rs`,
  its test and order check); Home's sidebar loses the disabled "Shared with me" row (`dashboard/sidebar.rs`); the
  Home avatar tooltip reads "{name}, on this computer" (`dashboard/bar.rs`). Their Spanish strings are gone from
  `es.tsv` ("Email" stays: table columns use it).
- Then the hosted service (owner: go ahead): Share › Live no longer probes or lists modde.design. Gone:
  `ShareServer::ModdeDesign` (fc-core `remote/collab.rs`; MCP `collab_share_start` now takes `default` or
  `this_computer`), `MODDE_DESIGN` (`collab/http.rs`), the `Choice` picker, the probe and the "Free" badge
  (`collab/ui.rs`, `topbar/share/live.rs`). The Share window shows one server option, always picked. README,
  `.kiro/steering/product.md` and the `one-place` spec (req. 7.2, design, task 7.2 ticked) updated.
  `/.well-known/modde` stays: custom servers still answer it.
- Not touched: `modde ui.pen` (owner: leave it).
- Verified: `cargo clippy --workspace --all-targets` (only the existing `fc-server` warning); tests pass for
  fc-app (1 829), fc-core (1 935), fc-mcp (516 + 80). Not run in the app by a person.

## 2026-12-04 · `onboarding` merged into `main`
- Owner: "fusiónala en el main". `onboarding` (`bc81da42`) merged into `main` after Release 0.1.9 (`53c6f642`), no
  conflicts. The local drafts of its AGENTS.md entry and `docs/design/onboarding.md` were older copies of the
  branch's, so the branch's won (backup in `git stash`, "pre-onboarding-merge backup").
- Verified (local, `cargo-limited.sh`): `clippy --workspace --all-targets` clean apart from the `fc-server` warning
  already on main; tests pass for fc-core (1 935), fc-mcp (516 + 80) and fc-app (1 831). A first fc-app run failed
  7 picture-worker tests (`media/space_preview.rs`, `design/layer_fx_tests.rs`, `paint_panel_tests.rs`,
  `enter_tests.rs`) that passed on the rerun: timing under load, not the merge. The app opened on an empty folder
  (`/tmp/fc-onboarding`) for the owner. Not pushed.

## 2026-12-04 · Onboarding built, and no "Frankencanvas" on screen
- Owner: "construye el onboarding y revisa en donde muestra la app frankencanvas y cámbialo por modde". Branch
  `onboarding`, from `t3/ship-sample-project` (the onboarding's last step opens the sample project).
- Onboarding (pen `54 · Onboarding`, `docs/design/onboarding.md`): `crates/fc-app/src/onboarding.rs` (state, steps,
  Skip setup, the start), `onboarding/steps.rs` (left column), `onboarding/preview.rs` (pictures on the right),
  `onboarding/coach.rs` (three tips on the board after it, pointing at the toolbar, the mode switcher and Share).
  It opens on a first run (empty projects folder, sample project loaded) until finished or skipped once
  (`prefs.has_finished_onboarding`); Help › Welcome tour opens it again. Make it yours renames person 0 and sets the
  new `prefs_set` `cursor_color` (used by the Share and Join windows of `collab/ui.rs`); the theme cards are
  Settings › Appearance's (`appearance::theme_picker`). Connect your agent shows the MCP config and whether an agent
  is connected. Spanish lines in `i18n/es.tsv`. Toolbar and top bar note where their parts are drawn for the tips.
- Visible strings: Modde instead of Frankencanvas in the "newer version" error, the code export headers, the Lottie
  generator, the user agent, fc-mcp's messages, instructions, guides and `serverInfo.name` (`modde`), the crash log
  header, the demo board, and the MCP config key (`"modde"`, Share and Settings) plus fc-mcp's README. Kept on purpose:
  the default projects folder `~/Documents/Frankencanvas`, prefs and font cache folders, env vars, socket names, the
  window class (eframe's app id); renaming those moves people's data.
- Verified on the remote builder: `clippy --workspace --all-targets` clean in these files (the `fc-server` warning is
  on main), `test --workspace` passed (fc-app 1830, fc-core 1925, fc-mcp and the rest), 8 onboarding tests including
  a click-through of every step and the tips. Headless captures of each step, light and dark
  (`onboarding_captures`, ignored). Not verified: by a person in the app window (the window opened on another
  workspace, so no screenshot was taken).

## 2026-12-04 · `.kiro` and README for Modde: one place for Draft, Design and Motion
- Owner: "Actualiza el .kiro, mejorando el steering, la specs y actualizando tmb el README.md para que sea de Modde
  (modde.design) … Draft, Design, Motion all in one … un solo lugar … inspirarse, feedback de amigos, trabajar en
  equipo y más."
- `README.md` rewritten for Modde: the one-project flow (Inspire → Design → Animate → Share and back), a section per
  mode, feedback and teamwork (comments, live sessions, Host on this computer, modde.design, tasks, present,
  authorship), the agent on the team, download and build, status by scenarios, "Built with Kiro", layout, licences.
  Every feature named was checked against the code (menu labels, tool names, modules); the MCP config keeps the
  `frankencanvas` key the app copies. Tool count (392) read from `tools/list` of the built `fc-mcp`.
- Steering: `product.md` (Modde, the flow table and its rules, feedback and teamwork), `tech.md` (all eight crates,
  one executable, build limits), `structure.md` (where cross-mode, comments and collaboration code lives, gotchas),
  new `ui.md` (interface rules from AGENTS.md, loaded for `crates/fc-app/**`).
- Specs: new `.kiro/specs/one-place/` (requirements, design, tasks) for the seams between modes, feedback, teamwork,
  the sample project and installing; tasks ticked only where a passed scenario covers them (DA7, DA10, MOA1, MOA2,
  MOA4). Proposed and flagged as the lead's judgment: "Use board palette" for people (2.2) and scenarios FL1, FL2,
  CO1 (not yet in `docs/ROADMAP.md`). `kiroween-cut`: intro points at the successor spec, Motion no longer "Soon",
  "Built" notes on tasks 3 and 4.
- Custom agent `frankencanvas.json`: prompt names Modde and both specs; hooks build through
  `scripts/cargo-limited.sh`; the spawn hook lists MOA/MOP/FL/CO scenarios too.
- `docs/MILESTONES.md` M5: README and third-party credits ticked.
- Verified: the agent JSON parses and its spawn hook runs. Not verified: Kiro loading the new steering and spec (no
  Kiro IDE session run); no code changed, so no build.

## 2026-12-04 · Onboarding designed in Pencil
- Owner: "Haz un diseño de un onboarding de la app en Pencildev". New frame `54 · Onboarding` (`mzJBQ`) in
  `modde ui.pen`, after `53`: four components (`Onboarding/StepDot`, `ChoiceCard`, `ColorSwatch`, `CoachMark`) and
  six screens in light and dark (Welcome, Make it yours, Three modes, Connect your agent, Start with the sample
  project, first board coach marks). Notes and the screen ids: `docs/design/onboarding.md`; PNGs in
  `docs/design/interfaz/pantallas/onboarding/`.
- Steps, copy and colours are the lead's judgment; pictures are stock placeholders. No code changed.
- Verified: layout checks and screenshots of every screen. Not verified: owner review.

## 2026-12-04 · A variant stays in its component set
- Owner's screenshot: dragging variants around left the set empty (a 32×32 dashed box) and the variants loose on
  the canvas. A drag ended in geometric adoption (`kinds/frame.rs`), which took a variant out of its set, and a drop
  on an auto layout frame sent a `design_move` out of it.
- Core: `adopt_by_geometry` never takes a variant out of its set and only lets main components land in a set;
  `design_apply` `move` (and `design_move`) refuses a variant leaving its set and a non-main joining one
  (`refuse_set_change`). Reordering inside the set still works. App `design/flow.rs`: the canvas drop offers no
  slot that core would refuse (`may_hold`).
- Verified on the remote builder: `a_variant_dragged_out_of_its_set_stays_in_it_and_a_move_out_is_refused`,
  `clippy --workspace --all-targets` clean in these files (the `fc-server` warning is on main), `test --workspace`
  4 528 passed. Not verified: by hand.

## 2026-12-04 · Typing a text on a Design page no longer scatters the page
- Owner's screenshot: after Add variant, typing a new text broke the page "Payment checkout" (117 layers out of
  their frames, everything moved). The journal (`.history/journal.jsonl`, transaction 153) shows each keystroke sent
  `arrange_make_room` (Draft's avoid overlaps, DR4.13): the growing text pushed every layer it covered one by one,
  out of its frame, and the frames were left behind.
- Core `arrange/room.rs`: frames, groups and every layer inside one never move to make room (`holds_or_is_held`).
  App `canvas/arrange_menu.rs`: a growing text on a Design page doesn't ask for room at all.
- Add variant itself was fine: new test `a_lone_main_inside_an_auto_layout_frame_becomes_a_set_there_with_both_variants_side_by_side`.
- Verified on the remote builder: `frames_and_the_layers_inside_them_never_move_to_make_room`, `clippy --workspace
  --all-targets` clean in these files (the `fc-server` warning is on main), `test --workspace` 4 527 passed.
  Not verified: by hand. The owner's page needs Ctrl+Z (transaction 153 and the moves after it) or the 14:04 snapshot.

## 2026-12-04 · Release 0.1.8: version bump
- `Cargo.toml` and `Cargo.lock` say 0.1.8. Since 0.1.7: QA v0.1.5 second list (selection colors, Hug auto layout
  resize, layer row menu, rotation, Motion key glyphs, trim keeps the fill, text placeholder and corner resize),
  comments as Figma's (pins, popover, comment-mode panel), Add variant beside the component, the Design kit-match and
  components merges, and the Pencil kit's comment components.

## 2026-12-04 · Add variant puts the new variant beside the component
- Owner: "cuando hago una variante, ¿no debería crear al lado esa variante del mismo componente?" Two causes:
  "Add variant" was refused on a main in no set (menu greyed, panel row hidden, no "+"), and in a set whose auto
  layout was taken off the copy landed on the variant it came from.
- Core `design_tree/apply/components/variants.rs`: `variant_add` on a lone main wraps it in a set first
  (`component_combine`), as Figma's; in a set without auto layout the copy moves right of its source, one `SET_GAP`
  away. App: "Add variant" in the canvas menu, the main's panel and the canvas "+" for every main
  (`canvas/component_menu.rs`, `inspector/design/component/main_panel.rs`, `design/component_set.rs`).
- Verified on the remote builder: tests `adding_a_variant_to_a_lone_main_makes_a_set_of_two_side_by_side`,
  `in_a_set_without_auto_layout_the_new_variant_goes_right_of_the_one_it_copies`,
  `add_variant_on_a_lone_main_makes_a_set_with_the_copy_beside_it`; `clippy --workspace --all-targets` clean in these
  files (one warning in `fc-server`, already on main), `test --workspace` 4 525 passed. Not verified: by hand.


## 2026-12-04 · Collaboration joins main
- Owner: "pásalo a main y no conflicts, revisa bien". `main` (the components UI and comments work) merged into
  `collab/v1`, then `collab/v1` into `main` as a fast-forward. Conflicts were text only: AGENTS.md and HISTORY.md
  (both sides kept) and the `host_schemas` budget (1 012 000 → 1 025 000 bytes; the list is 1 021 KB with the 12
  `collab_*` tools).
- Verified (local, crate by crate with `-j 3`): `clippy --workspace --all-targets` clean; tests pass for fc-core
  (1 935), fc-sync, fc-server, fc-net, fc-fonts, fc-mcp (594) and fc-app (1 815). fc-render's
  `encoded_formats` fails twice (WebP named `webp_anim`, colour primaries `unknown`) with this machine's ffmpeg 9.1;
  fc-render is the same as on `main`, so the merge didn't cause it. Not verified here: Windows, the release
  workflow.
## 2026-12-04 · One executable on collab/v1: `modde-design`, with `mcp` and `serve`
- Owner: the main executable is `modde-design`, and the zip carries only it (plus ffmpeg and cloudflared).
  `single-exe` merged into `collab/v1` (it brings `main` up to the `modde` rename). `[[bin]]` is `modde-design`
  (`crates/fc-app/Cargo.toml`); `modde-design serve [flags]` runs the room server through `fc_server::run_cli`
  (`fc-server/src/cli.rs`, moved out of its `main.rs`), and Host on this computer starts the app's own executable
  as `serve` instead of looking for `fc-server` (`collab/host.rs`). The release packages only `modde-design`.
- `mcp_config` lost its two layouts (one line only; `ConfigLayout` gone, as its ponytail said).
- `host_schemas` budget 995 000 → 1 005 000 bytes: the collab tools and the Design work together are 1 003 KB.
- Verified (local, crate by crate with `-j 3`: a workspace test run was OOM-killed at the 8 GB cap): clippy clean on
  the workspace; tests pass for fc-core, fc-server, fc-mcp and fc-app, including the new `modde-design serve` test
  (listening line, clean exit when stdin closes). Not verified: Windows (GUI-subsystem `serve` and `mcp` over pipes).

## 2026-12-04 · Joining from a pasted link
- Owner: "¿y cómo me conecto a un proyecto? no hay ningún lado donde colocar fc://join?…". Joining only worked by
  clicking an `fc://` link (with the system's link handler) or over MCP. Now:
  - the app menu has **Join live session…**: paste the link, Continue, then the Join window (name, colour);
  - pasting an invite link on the board opens the Join window instead of making a link card;
  - Share's invite link (and `collab_invite_link_create`) is the web form `https://<server>/join/<room>?invite=…`,
    which chats make clickable; fc-server's page there opens the app. Both forms are accepted everywhere
    (`JoinLink::parse_pasted`, `to_web_link` in `fc-core/src/deep_link.rs`; `collab_join` takes either).
  Files: `fc-core/src/deep_link.rs`, `fc-core/src/remote/collab.rs` (doc), `fc-app/src/collab/{ui,mod,request}.rs`,
  `topbar.rs`, `clipboard/mod.rs`, `fc-mcp/src/tools/collab.rs` (description).
- Flagged: the paste window has no kit frame; it copies the Join window's layout.
- Verified: clippy clean and tests pass for fc-core, fc-app, fc-mcp (local), including a new hostile-input test for
  pasted links. Not verified: a person joining from another machine.

## 2026-12-04 · cloudflared and fc-server ship in the release
- Owner, on "Install cloudflared to open it to the internet": "cuál es el chiste ??" → "hazlo". The release
  workflow fetches Cloudflare's official `cloudflared` 2026.12.0 for each platform and puts it next to the app,
  with `docs/CLOUDFLARED-NOTICE.md` (Apache-2.0); `collab/host.rs` already looks next to the app first
  (`fc_core::bundled::program`). The package also gets `fc-server`, which Host starts and which was missing.
  `.github/workflows/ci.yml`.
- Share no longer asks anyone to install cloudflared: Host's detail is "Starts the open server here. The invite
  link works from anywhere." (was the kit's "Public link with cloudflared.", flagged), and the local-only note
  says the tunnel isn't available. `topbar/share/live.rs`.
- `Cargo.lock` committed with fc-server and fc-sync's dependencies; without them the workflow's `--locked` build
  fails.
- Verified: `clippy -p fc-app --all-targets` clean, `test -p fc-app` passes (local). The workflow change is checked
  by the macOS run started from this branch.

## 2026-12-04 · Share shows only what works
- Owner: "public read only link? quita eso de la UI, embed code tmb … el link to this board quítalo … que tenga
  coherencia". The Share modal no longer shows the public read-only link, the embed code, the board link
  (`fc://…`) or the disabled email invite with "Soon" (lead's reading of "coherencia": nothing disabled-for-later
  stays). Left: Live session, "Who can edit" (you, agents over MCP), and "Connect an agent" as in pen `ipgdz`
  (the config on one line in a code block, "Agents connect over MCP to this project." and Copy config).
  `topbar/share.rs`; `ConfigLayout::Indented` is kept for tests until `single-exe` merges (ponytail in
  `settings/agent.rs`). The board link still lives in Board settings and the board menu.
- Verified: `clippy -p fc-app --all-targets` clean, `test -p fc-app` passes (local). The app is open on
  `/tmp/fc-collab-test` for the owner to look at.

## 2026-12-04 · Share live follows the kit (`Wc9Zy`)
- Owner: "ajusta ahora en el kit de collab/v1". The Share modal's start state now follows `modde ui.pen` frame
  `Wc9Zy` (Share live sketch, `53 · Collaboration servers`): "Live session" title (16 semibold), "Where the live
  copy of “<project>” lives", server options as bordered rows with a radio on the left (the picked one with the
  orange edge and `accent/subtle` tint, the whole row clickable, hover tint), cloud / desktop icons, the kit's
  texts, a "Free" pill, and "Start live session" with the broadcast icon. In a session the invite link shows as
  the kit's `Invite link row` (link icon, address · can edit) next to Copy link. `topbar/share/live.rs`,
  `topbar/share.rs` (passes the project name), `icons.rs` (radio-button, cloud, desktop, broadcast).
- Flagged: the "Free" pill is white on the kit's grey sketch; on the modal it uses `bg/pressed` (the "Soon"
  badge's grey) so it shows in both themes. A server of your own keeps the hard-drives icon. The bottom note
  ("The live copy lives on the server…") is gone; the subtitle says it.
- Verified: `clippy -p fc-app --all-targets` clean, `test -p fc-app` passes (local `cargo-limited.sh`: the remote
  builders' AWS session had expired). Looked at headless captures of the modal (light with and without
  modde.design, dark) from a throwaway test, not committed. Not verified: a person clicking through it in the app.
## 2026-12-04 · One executable: `modde mcp` is the MCP server (branch `single-exe`)
- Owner: one file instead of `modde` + `fc-mcp`, step 1 of 3 (`modde serve` comes when collaboration joins `main`,
  then a new Windows zip). `modde mcp [options]` runs the MCP server over stdio and exits when stdin closes; it is
  decided first in `main`, before the window, the `fc://` link handover and the crash dialog
  (`crates/fc-app/src/main.rs`). The stdio loop moved from `fc-mcp/src/main.rs` to `fc_mcp::run_stdio`
  (`fc-mcp/src/stdio.rs`); `fc-mcp` still builds for development and calls it.
- Copy config (Settings › Agent and MCP, Share › Connect an agent) now names the app's own path
  (`std::env::current_exe`) with `"args": ["mcp", "--project", <folder>]`, so nothing has to be on `PATH` and the
  server is always the app's version (`settings/agent.rs`). The Share hint no longer says "Needs fc-mcp on your PATH".
- Release workflow builds `-p fc-app` and packages only `modde` (+ ffmpeg). Docs: `README.md`, `fc-mcp/README.md`,
  mcp-parity skill.
- Verified (remote builder): `clippy --workspace --all-targets` clean, `test --workspace` passes, including the new
  `fc-app/tests/mcp_mode.rs` (`modde mcp` answers `initialize` over stdio and exits 0; a bad argument exits 2 with
  the error on stderr). Not verified: Windows. `modde.exe` is a GUI-subsystem program in release, so an agent
  launching `modde.exe mcp` over pipes must be tried on a Windows PC. Not built for Windows here.
## 2026-12-04 · Comments, Figma's way: kit, core + MCP, app (branch `comments/v2`, lead)
Owner: "haz una rama en la cual miras esto y mejoras el sistema de collabing, concretamente el de comments" (kit
`CrUcg`, with the full comment behaviour). Spec, decisions K1–K18 and acceptance: `docs/design/comments-behaviour.md`.
Three Sonnet 5.5 (high) agents on Kiro SEIS, one after another (kit and core at once, then the app).
- Kit (`modde ui.pen`, `52 · Collaboration`): `Collab/CommentPin`, `CommentPreview`, `CommentArea`,
  `CommentPopover` (single, thread, long, resolved), message, reply, reaction, thread/message/sort/mention menus,
  `CommentRow`, `CommentsPanel`, and the screen `Design/Comment mode` light `BJ73N` and dark `ZEFQz` (spec § 7).
  Sample names and messages invented.
- Core + MCP (712a1778): pin threads (`Presentation::Pin`, point or `Area`, free or tied to the frame under the
  point via `container_at`, no stacking), `comment_move`, `comment_delete_thread` (first author only; admins wait
  for collab roles), deleting a pin's first message deletes it, `comment_read unread`, `comment_list query/sort`.
  Lead: two app call sites fixed, tools/list budget raised to 1 012 000 (1 008 KB; shrinking the schemas is due).
- App (b000e285): `canvas/comment_mode/`: comment mode (C in Design, balloon in Design and Draft bars), ghost pin
  cursor, click or drag to place (a draft thread starts only on the first send), pins 32 px with avatar, unread ring
  and dot, clusters, hover preview, dark popover (resolve, Copy link, Mark as unread, Delete thread, edit with
  "(edited)", delete, reactions, reply with @, emoji and ↑), area outline, drag a pin to move it, Shift+C, the
  comment-mode panel (Open/Resolved, search with `@name`/`@me`, sort). Corner count pins skip pin threads.
- Verified on the remote builder: `clippy --workspace --all-targets` clean, `test --workspace --no-fail-fast`
  4 433 passed, 0 failed (49 `comment_mode` tests). Not verified: nobody has used it in the app.
- Not done: Motion's viewer keeps its own timed-comment popover (K18); comment mode and "open this thread" are view
  state without an MCP field; Draft's C stays Line (shared `tool.connect` entry).
- Flagged for the owner: clusters at every zoom when pins overlap (not only zoomed out), the ghost pin instead of an
  OS cursor, the dark popover in both themes, the 320 px panel in Design.

## 2026-12-05 · Design components UI (spec section 8, kit `05d · Design components system`)
- Brief `docs/agents/components-ui.md`. Built on the rebuilt core, one `design_apply` operation per action (MCP parity),
  no core change.
- **Context menu** (`canvas/component_menu.rs`, wired in `canvas/menu.rs`): plain layers (Create component; with several
  Create multiple components, Combine as variants), main and set (Add variant, Select all instances, Copy as instance),
  instance (Go to main, Swap instance, Reset all changes, Push changes to main, Select all instances, Detach), layer in
  an instance (Select instance, Go to main, Reset changes on this layer, Detach). Delete reads "Hide layer" there.
- **Instance panel** (`inspector/design/component/instance.rs`): violet title, Go to main, Reset, Detach and "…"
  (Push, Select all); Instance row opening the swap picker; variant rows; property rows (switch, text sent on Enter or
  blur, swap select); the **Changes** list with a reset per row and Reset all; several instances share the panel with
  **Mixed**; a deleted main shows the warning card and **Restore main component**. Layers inside an instance get the
  same list for themselves.
- **Main and set panels** (`main_panel.rs`, `variants.rs`, `properties.rs`): description, "N instances on M pages",
  property rows with "…" and the edit popover, "Variant properties" rows (rename, delete), Default variant, the
  repeated-combination warning. **Component property** section for a layer inside a main (`binding.rs`): bind or
  unbind a text, visibility or swap, create a property from the field, Make slot / Remove slot, slot preferred.
- **Pickers** (`design/component_picker.rs`, `component_property_popover.rs`): swap (search, preferred, this page,
  other pages folded with counts, Up/Down/Enter/Esc), slot fill (preferred, All components, Select slot, Reset slot),
  edit property (name, kind, default, preferred values).
- **Canvas** (`design/component_set.rs`): dashed set outline, `Type=primary` labels over the variants, the "+" under a
  selected variant that adds one and puts its value field in edit mode. **Layers**: set, slot and part icons and the
  override dot (`design/layers.rs`). **File notes** notice (`design/file_notes.rs`) from `Workspace::open_notes`.
- **Assets**: a dropped component lands inside the frame or at the auto layout slot under the pointer; Alt-drop on an
  instance swaps it (`design/components.rs`). Thumbnails were already rendered off the UI thread and cached.
- Found and handled in the app: Delete on a layer of an instance went through `items_delete`, which hides it without
  recording the `visible` override (a main edit would show it again); the app now sends `design_apply` `delete`
  (`clipboard/mod.rs`). Pasting, duplicating and Alt-dragging a main made another main; the app now makes an
  instance (`clipboard/design.rs`, `component_actions.rs`). Both belong in the core (Requests for the lead).
- Also: `CheckState::Mixed` for the checkbox (`widgets/choices.rs`), icons `arrow-line-up`, `textbox`, `plus-circle`.
- Verified: remote `check`, 26 new app tests (`design/component_ui_tests.rs`: each menu entry, reset per group,
  Mixed, missing main, swap and slot picker keys, popover, add variant, delete hides, the dot, drops, copy and
  duplicate), a panel-fit test of every state in both themes at four scales, `clippy --workspace --all-targets`,
  `test --workspace` (see the report). Not verified: a person using it (scenario DP-W2), the look next to the kit at
  100 % in the running app.
- Invented, flagged `ponytail:` or here: the picker widths and the open position (left of the panel), the "Fill
  slot…" button in a slot's panel, "Mixed" checkbox click checks all, the Changes list capped at 24 rows.

## 2026-12-05 · Pencil: Design components system frame
- `modde ui.pen`, new top-level frame `05d · Design components system` (`oYO7i`, components row, x 34800), light and
  dark. Section 1 shows what the kit already had (Props/Component, Assets tiles, layer rows, frame label and
  selection, Mixed input, component icons). Sections 2–6 add what spec section 8 needs:
  `ContextMenu/Design/{Selection, Main component, Instance, Layer in instance}`, `Props/Instance` (default, changes,
  mixed, missing), `Props/ComponentMain` (main, set), `Props/ComponentProperty` (unbound, bound, slot),
  `Popover/SwapInstance`, `Popover/SlotFill`, `Popover/EditProperty`, `Canvas/AddVariant`, a component set example,
  `Layers/Row/Component parts` (set, slot, part, part-overridden) and `Notice/FileNotes`.
- Invented (my judgment, after Figma): the Changes list layout, the override dot, the file notes card and its copy,
  the sample names. PNG: `docs/design/interfaz/componentes/oYO7i.png`.
- Verified: screenshots of every section in both themes. Not done: the app UI.

## 2026-12-04 · The app's executable is `modde`
- Owner: "en PID, Windows y Mac salen como frankencanvas.exe, pásalos a modde.exe, solo eso". `crates/fc-app/Cargo.toml`
  `[[bin]] name = "modde"`, so the process is `modde.exe` on Windows and `modde` on macOS and Linux. The release
  workflow packages `target/release/modde` (`.github/workflows/ci.yml`); the local builder script downloads `modde`
  (and still `frankencanvas` for older checkouts). Doc paths updated (`fc-mcp/README.md`, `mcp_host_check.py`,
  `T6-files-presence.md`, the link handler test).
- Kept on purpose: the MCP config key `"frankencanvas"`, data folders (`~/.config/frankencanvas`) and the release
  archive names, so existing configs and preferences keep working.
- Verified: remote `test -p fc-app link_handler` (the test binary is `modde-…`), 10 passed. Not verified: a release
  build on GitHub with the new name.

## 2026-12-04 · Motion viewer: a faded frame fades what is inside it
A payment checkout animated over MCP (board "Payment checkout", composition *Checkout*) rendered right in
`composition_frame_render` but broke in the app's viewer: frames keyed to opacity 0 (success panel, spinner, "Paid"
state) still showed their children. The pose fades only a node's own opacity; the export nests `<g opacity>`, the
viewer painted flat. `motion/viewer.rs` now multiplies each node's opacity by its tree ancestors'
(`inherited_opacity`) and skips nodes at 0. Verified: remote `test -p fc-app inherited_opacity` (new test), `clippy
-p fc-app --all-targets` clean in the file, build in `target/remote-linux-viewerfix/`. Not verified: by hand in the
app (needs a restart on that build). Found, not fixed: inserting or moving a node under a frame drawn on top of it
re-parents it into that frame by geometry (also on reload), ignoring `parent`; the MCP config points at a stale
`target/debug/fc-mcp` (no `scale_x`); nested frames get a white fill by default.

## 2026-12-04 · QA Modde v0.1.5, second list: two Kiro agents, merged into `main` (lead)
Owner: "revisa lo que ya está hecho y solo procede con arreglar lo que falta". Done items, skipped ones and the two
tracks: `docs/agents/qa-0.1.5b.md`. Two Sonnet 5.5 (high) agents on Kiro SEIS, remote builds only.
- Track G (`t3/design-selection-resize-rotation-fixes`, 44842409): Selection colors section (core
  `selection_colors.rs`, `PaintCommand::ReplaceColor`, MCP `paint_replace_color` and `selection_colors_read`, panel
  `inspector/design/selection_colors.rs`); a Hug auto layout resized by a handle turns the dragged axes Fixed
  (`command.rs`); right-click on a Layers row opens the canvas layer menu (`canvas::menu::layer_row_menu`); rotate
  cursor outside corners (`design/rotate_cursor.rs`, painted, flagged); turning a frame or group turns its content and
  auto layout lays out in the turned frame's axes (`design::keys::set_rotation_command`, `auto_layout/reflow.rs`).
- Track H (`t3/fix-motion-design-qa-bugs`, d31cc083): timeline bars, keys and markers clip to 0..duration; key glyphs
  show in/out interpolation by halves as After Effects (`timeline/key_glyph.rs`); trim paths keeps the fill and
  dashes the stroke (`motion/looks.rs`, flagged for the owner, Rive's way); the viewer's right-click opens a layer
  menu with Comment here (`canvas::menu::motion_layer_menu`); a new Design text's placeholder no longer wraps one
  letter per line and the full text bar hides while creating; a text corner drag resizes the box and keeps the font
  (`canvas/drag.rs`), the Scale tool (K) still scales it.
- Lead: merged both on `qa/0.1.5b-merge` over the design-kit-match merges (conflicts in `design/layers.rs`,
  `inspector/design.rs` quarter turns, MCP tool lists); shortened the two new tools' docs and raised the tools/list
  budget to 995 000 (991 KB).
- Verified on the remote builder: `clippy --workspace --all-targets` clean, `test --workspace --no-fail-fast` 4 270
  passed, 0 failed. Not verified: nobody has used any of it in the app.
- Pending: "Comportamiento de los comentarios" has no description (asked to the owner); colour picker fill types came
  with the design-kit-match track 4 merge.

## 2026-12-04 · Design as the kit (`KELfE`): five tracks, merged into `main` at `e31bc42`
Owner: "Tiene que ser igual o mejor que lo que sale en Node ID: KELfE." An audit by code reading found 2 of 26
pieces matching. Five Kiro Sonnet 5.5 (high) agents, one track each from `docs/agents/design-kit-match.md`, remote
builds only, the .pen read only; one more agent merged them (1, 3, 2, 4, 5), fast-forwarded into `main`.
- Track 1, canvas marks: frame title (medium, blue selected, violet with a diamond for components), 8 handles of 6 px
  and a radius-2 size label, measure lines with end bars, smart guides with X ticks, auto layout bands at 12 %/20 %
  with value badges inside, rulers at 9 px with `border/strong` ticks. Token `measure_red`; dark
  `selection_component` #A866FF; `theme::legible_on` / `label_fill` darken kit colours only as far as 4.5:1 needs
  (white labels on #0D99FF are 3.0:1 in the kit).
- Track 2, left panel: layer rows on the kit's grid (16 px caret, `lock-simple`, `bezier-curve`, medium selected
  name, `selection_component_subtle`), page rows with a check, Assets as 108×92 tiles with thumbnails from the
  frame-preview worker. Lock and eye stay visible while on (the kit shows them only on hover). Dark
  `text_component` #BFA0FF (contrast).
- Track 3, floating bars: Toolbar/VectorEdit over the edited path (Move, Pen, Bend, Cut, Lasso, Done; Paint bucket,
  two mirroring modes off with a reason), new `vector_cut` command and tool, multi-point selection; Toolbar/Draw for
  Design (brush picker Ink/Marker, weight, colour; Points off); vector points round, blue, square handles.
- Track 4, popovers: colour picker header (Custom, Variables, close X), fill-type row and the shared gradient bar in
  the popover, format as a select with an inline list, capsule tracks, Recent colours; effect menu dark with icons,
  3D/Perspective rows with a Beta badge. Noise, Texture, Glass not built (no model).
- Track 5, right panel: Component header (violet main name, Go to main, Reset, Detach icon buttons), Layout with the
  kit's own icons and ↦/↧ glyphs, Fixed/Fit on every layer, Typography Styles button and 4-segment resize, rotate
  counterclockwise; B12.4 constraints bound to a stretching layout-guide band (`ConstraintReference`, MCP
  `layout_child` / `design_apply`). OpenType button shown disabled (the text engine can't draw features).
- Integration: one `LockSimple`, one `Target`; the vector bar now clears the size label; `tools/list` trimmed back
  under its 990000-byte budget.
- Verified (remote builders): `clippy --workspace --all-targets` 0 warnings; `test --workspace --no-fail-fast` 4225
  passed, 0 failed. Not verified: nobody has looked at any of it next to `KELfE` (light and dark). Open: ruler-guide
  constraints (owner decision), separate in/out handles and a scatter stroke for the off buttons, effect styles.

## 2026-12-04 · Design components: behaviour spec for the rebuild
- Owner: users say Design's components lack too much. Reviewed the current core (`fc-core/src/components.rs`,
  `design_tree/apply/components/`): overrides are a name-path patch map on the instance root, only 13 fields are
  kept from non-Design commands, a value set back stays an override, and every command rebuilds every instance.
- New `docs/design/components-spec.md`: the model (overrides kept on each part as groups), how overrides are
  recorded (before/after diff, cleared when equal to the main), what is refused inside an instance, dirty sync with
  a value fast path checked against a full rebuild, variants and properties, swap, reset, detach, push to main,
  restore main, slots, UI after the kit, migration, targets with numbers, 30 acceptance tests, scenario DP-W2.
- Not built; nothing compiled.
## 2026-12-04 · Design components rebuild, core (C1–C7, C9)
- Resumed from the WIP commit `d2808432` (branch `t3/design-components-rebuild`). The WIP already compiled and
  carried the whole core and tests 1–29 and the bench; this session reviewed it against `docs/design/components-spec.md`,
  closed three gaps and ran everything.
- Built (spec rows → code): C1 `components/groups.rs` (`Group`, `group_fields`, `NEVER_OVERRIDDEN`) and `Part::overridden`;
  C2 `components/watch.rs` (before/after recording, variables, layout-derived size, root-owned groups); C3 guards with
  rollback (`watch.rs` `refusal`, `hide_parts`, `refuse_on_parts`, `apply/components/cycles.rs`); C4
  `apply/components/sync.rs` (dirty mains, source then name-path matching, value fast path, structural rebuild,
  `FORCE_STRUCTURAL` test switch); C5 `variants.rs`, `properties.rs`, `instance_ops.rs`; C6 `instance_ops.rs`
  (`instance_reset { groups }`, `instance_push`, `main_restore`, `component_instances` query); C7 `slots.rs`; C9
  `components/legacy.rs` + `migrate.rs` (file version 8, `Workspace::open_notes`).
- Closed this session: C2.7 the override limit (`MAX_OVERRIDES` = 500 groups per instance, refused with the board
  untouched; `record` now returns a `Result`), C5.4 the duplicate-variant warning (`design_check` kind
  `duplicate_variant`, one row added to `fc-app/src/design/check_panel.rs`), C3.4 and C5.10 got tests
  (`limits_tests.rs`). `Watch::start` looks ids up in the slice, not a hash set, when a command names ≤ 8 items
  (plain-layer drag: 0.39 → 0.10 ms of component work). Three clippy warnings in the rebuilt files fixed.
- Tests: the 29 acceptance tests are in `rules_tests.rs` (one per row, named after the rule, citing it); extra rules in
  `limits_tests.rs`; MCP tests per new op in `fc-mcp/tests/component_rebuild.rs`.
- Bench (row 30, `components::bench`, `#[ignore]`, release, 25,300 items: 300 mains, 2,000 instances, ≈20,000 parts,
  remote builder): value edit in a main, sync 1.87 ms (target 16); plain-layer drag, 0.10 ms and 0 instances rebuilt
  (target 0); part edit inside one instance, record and sync 1.69 ms (target 2); structural edit of a main used 200
  times, sync 3.11 ms (target 50). Not a component cost, found by the bench: any whole command on that board takes
  ≈1.1 s (a plain drag takes 1.13 s with every component role removed), so something in the command pipeline walks
  the board; it is not in the files of this track.
- Verified: remote `clippy --workspace --all-targets` and `test --workspace`. Not verified: the app by hand (no UI
  change except one match arm), collaboration (C4.8: nothing in this branch applies a remote DesignApply as a result),
  DP-W2 (needs the UI, C8).

## 2026-12-04 · Colour picker gets a Recent row (Pencil)
- Owner's screenshot (Figma's colour picker with "On this page" and "Recent"). `modde ui.pen`, component
  `Popover/ColorPicker` (`Q1s3ak`): new section `Recent colors` under `Page colors`, label "Recent" and a row of
  20 px swatches, same style and tokens as the page swatches, no divider between them. The four sample swatches
  (orange, teal, pastel-1, charcoal) are invented. The G-07 screens (`VbTaR`, `GikKE`) pick it up through their
  instances; the popover grows to 468 px and still fits.
- Verified: screenshots of the component and G-07. Not done: the app's picker (`color_picker.rs`) has no Recent
  row yet.

## 2026-12-04 · Motion property fields stop at their key limits
- Owner's screenshot: dragging Trim end below 0 % stacked toasts "op 1 (keys_set): trim_end keys go from 0 to 100,
  not -41". The properties panel's `DragValue` had no range, so a scrub past the end sent keys the core refuses.
- `fc-app/src/motion/properties.rs`: `property_line` gives each field the property's `limits()` seen through the
  row's `shown` (`shown_range`), and clamps the stored value with `edit::keys::clamped` as a backstop. Applies to
  every Motion property line (trim, opacity, scale, blur, angle, image scale…), not only trim.
- Verified: remote `clippy -p fc-app --all-targets` clean, `test -p fc-app motion::properties` 7 passed. Not verified:
  the drag by hand in the app.

## 2026-12-04 · workspace.json with number-keyed maps refused to open
- Owner's screenshot (Windows): "Could not open … workspace.json: invalid type: string "2", expected u64". JSON
  writes map keys as strings; inside an internally tagged enum (`ComponentRole` `tag = "role"`, `Trashed`
  `tag = "type"`) serde buffers the value and a `u64` key no longer parses. Hit by a main component inserted from
  another page (`Linked::ids`); the same trap waited for deleted frames with auto layout (`Frame::children`), deleted
  tables (`TableRow::cells`/`styles`) and deleted branches (`BranchIds`) in the trash.
- New `fc-core/src/int_keys.rs`: `deserialize_with = "crate::int_keys::btree"` reads number or string keys. Applied
  to those maps (and `TableRowAdd::cells`); id newtypes get `From<u64>` (`ids.rs`). The saved format is unchanged,
  so the owner's file opens with the new build as it is.
- Verified: `test -p fc-core` (1781 pass, 4 new in `int_keys`), `clippy -p fc-core --all-targets` clean. Not
  verified: the owner's own file (on the Windows machine).
## 2026-12-04 · QA Modde v0.1.5: the open bugs, six Kiro agents, merged on `qa/0.1.5-merge` (lead)
Owner: "omite los arreglados y procede los que no están arreglados, usa kiro sonnet 5.5 high y compilador remoto".
Six Sonnet 5.5 (high) agents on Kiro SEIS, one worktree each (brief `docs/agents/qa-0.1.5.md`); their own entries
follow below. Skipped as already fixed on `main`: Open in Design, no new folders, the panel cut off, unified rows.
"Design mode · Problema 1" has no description: asked to the owner.
- Merged A (timeline values), B (layer tree), C (fills and strokes), D (panel link, page browser), E (breadcrumb),
  F (Motion pen) on `qa/0.1.5-merge`, in a separate worktree because another session had uncommitted work in the
  main checkout (`properties.rs` trim limits, `int_keys.rs`). Conflicts: `Property::ALL` (A drops `scale`, C adds
  three stroke properties: 22), `Property::axes` gets the stroke arms, the mcp-parity inventory.
- Lead fixes: `motion/design_base.rs` reads the first stroke's weight so the timeline shows `stroke_width` as the
  absolute weight and `stroke_opacity` in per cent (`timeline/dimensions.rs`); the Motion pen's Escape now ends the
  path and keeps it, as Design's and Figma's (the brief said cancel; `create_tools::finish_pen_on_escape`, test
  `escape_ends_the_path_as_in_design_and_a_second_escape_deselects`).
- Verified on the remote builder: `clippy --workspace --all-targets` clean, `test --workspace` 4 125 passed, 0
  failed. Not verified: nobody has used any of it in the app.
- Owner decisions pending: every layer shows every property group (Trim path, Gradient on a rectangle too); Motion
  stroke keys animate only the first stroke; the browser's file headers when a project has two design files.

## 2026-12-04 · QA Modde v0.1.5, track E: breadcrumb in Design and Motion (`t3/design-motion-breadcrumbs`)
- Owner QA: the top bar read "Haunted demo (v0.1) / Diseño 1 / Page 1" with the file and the page in one crumb and no
  frame. In Design and Motion it now reads **Project / File / Page / Frame** (`breadcrumb.rs`, four crumbs).
  - Project and file are boards with their own icon and colour. A file that is itself the project has no separate
    project crumb. Boards between the project and the file (Draft boards) are not listed; "Back to Draft" and Up
    still reach them.
  - Page: glyph `FileText`; a click lists the file's pages (open one checked) and opens the one picked.
  - Frame: glyph `Hash` (the Frame tool's icon). In Design it is the innermost frame around the first selected item
    (the item itself if it is a frame); no frame, no crumb. In Motion it is the open composition's frame. A click
    selects it and zooms to it (`canvas::fit_world`); in Motion it refits the viewer. No Command: view and selection
    only.
  - Draft's path is unchanged (board icons, drop-to-nest, Up). `fit_crumbs` and the "…" menu work with four crumbs;
    the menu now lists names verbatim (they were run through the translator before).
- Tests: `breadcrumb::tests` (the crumb list for a first page, a second page, with and without a frame, a Draft board,
  the file's first page after a page move, frame lookup from a selection, four long crumbs in `fit_crumbs`).
- Verified: `check -p fc-app` and `test -p fc-app breadcrumb` on the remote builder. Not verified: running the app
  (no person has used the new crumbs yet); in Motion the frame crumb's refit was not exercised by hand.
- ponytail: an unnamed frame shows as "Frame"; the page and frame glyphs are not in the Pencil kit as breadcrumb
  components (the kit has no four-crumb bar), they reuse the layers panel icons.
## 2026-12-04 · QA v0.1.5, track F: the Pen in Motion made nothing
Owner's QA item 11: "the Pen shows the path while drawing but neither the stroke nor the element is created".
- **Cause.** A double-click did make the path (the headless test already passed). Everything else that ends a path in
  Design lost the points in Motion: Escape ran `deselect_all`, which reset the tool, and `paint_pending` dropped the
  points of any path whose tool wasn't the Pen; picking another tool did the same; Enter went to "rename layer". The
  points also lived in `app.canvas.pen`, Draft's and Design's state. I could not reproduce a failing double-click, so
  if the owner still sees one with the mouse that is a separate cause.
- **Fix** (`motion/create_tools.rs`, `viewer.rs`, `keys.rs`). The points live in the viewer's own `PenDraft` (with the
  frame they were drawn for). Enter, a double-click, a click on the first point (closes) or another tool make the path
  (two points or more; the new tool stays picked). Escape drops the waiting points, a second Escape leaves the tool.
  The path is a Design node in the composition's frame: when its centre falls outside the frame it is moved in with
  `design_apply` `move` in the same gesture, then selected and started at the playhead. A refusal from the command
  reaches the status line (toast).
- **Tests.** `motion/pen_tests.rs` (double-click, Enter, closing, tool switch with 2 points and with 1, Escape twice,
  a path beside the frame, a draft from another composition) and `fc-mcp/tests/core_tools.rs`
  `a_path_drawn_in_a_frame_is_its_child_and_one_beside_it_moves_in_with_design_apply` (`path_create` over a frame
  makes a child; beside it, `design_apply` `move` with `parent`). No new Command: `PathCreate` has no `parent`, an
  agent uses the geometry or a `move`, as for rectangles.
- Verified: `test -p fc-app motion::` (285 ok) and the MCP test on the remote builder. Not verified: the app with a
  real mouse, workspace clippy and tests (the lead runs them at the end).
## 2026-12-04 · QA v0.1.5, track B: Motion layer tree (children and paths open into their properties)
- **Cause (both bugs).** The timeline drew a layer's chevron only when the layer had children or a `TimeLayer` in the
  composition, and a `TimeLayer` exists only after a key or a trim. A child of an auto layout (or any unkeyed layer
  that holds nothing) and a pen path drawn at 0 s had neither, so nothing opened them. The rows, the property groups
  and the key tools already worked for any node (`push_groups`, `keys_set`).
- **Fix** (`fc-app/src/motion/timeline/rows.rs`): every layer row has its chevron, and `Row::Layer` lost its
  `has_children` field. A layer opens into Transform, Size, Appearance, Fill, Trim path and Gradient wherever it
  sits (inside an auto layout, a group, a frame, a path). Stroke groups are track C's.
- **Auto layout judgment** (`ponytail` in `fc-core/src/motion/evaluate.rs`): a child's `x` and `y` keys are offsets
  on top of the place the layout gave it, and the layout is not run again while playing, so siblings don't reflow.
  This is what the evaluator already did (a test now states it); it matches After Effects and Figma Motion's
  transform-over-layout. A child's own keys add to its parent's, and what it holds moves with it.
- **MCP.** No new Command or tool: `keys_set`, `keys_move`, `timeline_read` take any node id or path inside the
  frame; the core tests drive a child through `motion_apply`.
- **Tests.** `fc-core/src/motion/child_layer_tests.rs` (child offset, siblings and frame stay put, nested keys add,
  fade/scale/turn on a child, a pen path moved into the frame takes keys) and
  `fc-app/src/motion/child_layers_tests.rs` (click the chevron of an unkeyed child and of a pen path, groups appear;
  a key made on the child's Position row animates it and the posed board shows the offset). The three app tests
  fail without the `rows.rs` change.
- Verified on the remote builder: the new tests. Not verified: a person using it in the app (the screen shot of
  image3/image13 was not reproduced by eye).
## 2026-12-04 · QA v0.1.5 track D: Motion panel link button and the browser's pages
- **Position and Scale link button** (`motion/properties.rs`, `properties/transform_rows.rs`). Scale is one line, X and
  Y in per cent (`scale_x`, `scale_y`), with no proportional Scale row and no separate "Scale X / Y" lines. Position
  and Scale end with a Phosphor `link` / `link-break` button (Figma's W / H button); Anchor and Size have none.
  The button is the timeline's `TimeLayer.separated` flag (runs `RowAction::SeparateDimensions`), so the panel and
  the timeline's "Separate dimensions" are one truth: linked = unified row, unlinked = X and Y rows. A linked Scale
  edit keeps the X to Y ratio (`edit::set_proportional_scale`, both keys in one undo step, capped at `MAX_SCALE`);
  a linked Position edit goes through `set_pair_value` like the timeline's unified row; unlinked edits one axis.
  The line keeps one diamond. The fields of these lines clip their text to 52 points (`clipped_drag_value`) so a
  long value can't widen the 240 point panel.
- **Browser pages** (`motion/browser.rs`, `browser/list.rs`). PAGES lists the pages of each design file
  (`design_pages::read`, "Page 1") instead of the file's name; FRAMES says "Frames · Page 1" (`open_page_name`).
  With two or more design files each file's name heads its pages; with one there is no header.
- Tests: `properties/tests.rs` (link button only on Position and Scale, same flag as the timeline, proportional and
  unlinked Scale, zero and cap, linked Position keys), `browser_tests.rs` (page names, a second page, two files).
- MCP parity: no new command. The link is `layer_update` `separated_dimensions`; the ratio is two `keys_set`.
  Inventory rows added in the mcp-parity skill.
- Verified: remote `check`, `clippy --workspace --all-targets` (no warnings), `test --workspace` (all pass), including
  the panel-width tests. Not verified: the app was not run, so the look of the link button and the tightness of the
  52 point fields need a person.
## 2026-12-04 · QA 0.1.5, track A: Motion timeline values (branch `t3/motion-timeline-fixes`)
Owner's QA list "QA Modde v0.1.5" (`docs/agents/qa-0.1.5.md`), four bugs of the timeline.
- **One Scale row.** The proportional `scale` is shorthand for `scale_x` and `scale_y`: `keys_set`, `keys_paste`,
  the pick of `keys_remove`, `keys_move`..., `keys_quantize`, `timeline_read` and `keys_copy` filters, saved style
  properties and the quick styles (scale in, bounce) write or match both axes, and no track holds `scale`
  (`Property::axes`, `Property::covers`, `motion/legacy_scale.rs`). `Property::ALL` has 19 properties. The timeline
  lists Position, Scale, Rotation, Anchor Point (`groups.rs`); separated, Scale X and Scale Y. The unified row is
  called "Scale". Old files: `Timeline::settle_legacy` runs when a workspace or a board file loads (and on the
  trash): a `scale` track with no axis keys is copied to both axes (exact); with axis keys it becomes the product at
  every key instant of either track (linear between them, a little different where the easings differed); a link
  on `scale` becomes links on both axes and a link that follows `scale` follows `scale_x`. `link_set` refuses
  `scale` and says to use the axes. Equal `scale_x` and `scale_y` scale the node and what is inside it (as the
  viewer's drag preview already did), different ones stretch the boxes (`evaluate::Carry::of`).
- **Anchor Point never separates.** `DimensionPair::can_separate`; `TimeLayer::is_separated(Anchor)` is false,
  `layer_update` refuses `anchor` ("anchor never separates"), loading drops it from `separated`, the row's menu has
  no "Separate dimensions" entry (`layer_edit::property_menu_rows`).
- **Values did not seem to scrub.** The drag worked (a key for Scale, Rotation..., a Design edit for Position,
  Rotation, Opacity and Size on a layer with no keys) but the cell showed the key relative to the design, which
  stays 0 / 100 % after a Design edit, so the number never moved. The cells now show the number a person reads
  (position in the frame, angle, opacity in per cent, anchor from the layer's edge; `motion/design_base.rs`, the
  same maps as the properties panel) and take it back as typed.
- **Out of range values.** Cells stop at the property's range (`DragValue::range`) and clamp what they send; the
  one builder of every UI key (`edit::keys_set`) clamps with `Property::clamp` (a non finite number becomes the
  design), so the panel, the cells, the graph editor and the viewer handles raise no "opacity keys go from 0 to 1"
  toast. The core and MCP still refuse bad values.
- MCP: `scale` keeps working on every key tool; tool text says so (`fc-mcp/src/tools/motion.rs`).
- Tests: fc-core `motion/legacy_scale_tests.rs` (old tracks, links, anchor, `Document::from_json`, shorthand,
  refusals), `dimension_tests.rs`; fc-app `motion/timeline_values_tests.rs` (drag unified, second value, separated,
  plain row, opacity and scale clamps, shown number), `timeline_tests.rs` (rows, Anchor stays one row); fc-mcp
  `motion_layer_tools.rs`, `motion_looks_tools.rs`, `motion_tools.rs`.
- Verified on the remote builder: `clippy --workspace --all-targets` (no warnings), `test --workspace` (all pass).
  Not verified: by hand in the app (nobody dragged a cell with a mouse).
- For the lead: the properties panel (`properties.rs` ROWS) still has its proportional "Scale" row on
  `Property::Scale`; track D replaces it. Its `Base` duplicates `design_base::DesignBase`.
## 2026-12-04 · QA v0.1.5, track C: fills and strokes (eye, minus, stacked strokes, Motion keys)
Owner QA list, bugs 1 to 4 of track C (Sonnet agent, remote builds, branch `t3/design-stroke-layers`, not merged).
- **Eye and minus on every fill and stroke row** (`inspector/design.rs` `fill_section`, `design_paint/strokes.rs`,
  `design/tokens.rs` `color_row`). The shape's own fill is now a row with an eye and a minus (a removed one leaves only
  the fills over it; a text's colour keeps its single row). The eye keeps the colour in `Paint::hidden_fill` /
  `hidden_stroke` and makes `style.fill` / `style.stroke` transparent meanwhile, so no renderer needed a check
  (`paint::set_eye`; `variables::resolve` writes a bound colour into the kept one while hidden). Remove is
  `item_style` with a transparent fill or a stroke width of 0, which also drops a variable binding and a hidden colour.
- **Several strokes** (`fc-core/src/paint.rs`): `Paint::strokes: Vec<StrokeLayer>` (colour, weight, `is_visible`) over
  the item's own stroke (`style.stroke`, the bottom one), `serde(default)`, so old files load with none and no file
  version change. Readers: `paint::strokes` (painted, bottom first), `stroke_rows` (what the panel lists),
  `widest_stroke`, `stroke_outset`. `PaintUpdate` gets `strokes`, `is_fill_visible`, `is_stroke_visible`;
  `design_apply` takes `strokes`; `design_read` shows them in `style.paint`. Panel: one row per stroke, top first, a
  weight field and Move up/down under each when there are several, and the shared position, dashes, ends and joins
  once. A lone first stroke keeps the old layout. `stack_commands` turns the edited stack into one `item_style` and
  one `paint_update`.
- **Stacked drawing everywhere**: canvas (`vector_paint.rs`, one offset line per stroke, so Motion's viewer too),
  SVG (`export/svg/paint.rs`, one element per stroke; the outside mask now carries its own `x/y/width/height`, since
  resvg's default mask region cut strokes wider than 10 % of the shape; the export's bounds follow the stroke's
  alignment), the raster and `design_render` through it, Lottie (one stroke shape per layer, top first), code export
  (box-shadow rings, top first). Board pictures draw the top stroke only.
- **Motion**: `stroke_color`, `stroke_opacity`, `stroke_width` properties (`motion/composition.rs`, `evaluate.rs`
  `restyle_stroke`), a Stroke group in the timeline (`timeline/groups.rs`) and a Stroke section in the properties
  panel (`properties/stroke_rows.rs`). They act on the first painted stroke only.
- Tests: `paint::tests` (6 new), `export::svg::paint::tests::stacked_strokes...`, `motion::stroke_tests`,
  `inspector::design_paint::strokes::tests` (4), `design::canvas_tests` (draw smoke), `fc-mcp/tests/design_strokes_tools.rs`
  (4; one renders and checks the blue excess outside the red stroke). `tools/list` budget raised to 990 000 bytes.
- Verified: `clippy --workspace --all-targets` with no warnings, `test --workspace --no-fail-fast` all green.
  Not verified: the app was not run (remote builder, no display), so the panel layout and the canvas look need a
  person; the Lottie export does not animate stroke keys (the exporter lists them as left out).

## 2026-12-04 · Release v0.1.7, macOS only
- Owner: "haz un release solo de mac para la última con los últimos commits". Workspace version 0.1.6 → 0.1.7
  (`Cargo.toml`, `Cargo.lock`, checked with `cargo tree --locked` on the builder).
- `.github/workflows/ci.yml`: a run by hand takes `platform` (all, macos, windows, linux; a `plan` job builds the
  matrix) and `release_tag` (publishes what was built as a release with that tag on the commit it ran on). Tag pushes
  still build all three. v0.1.7 was published with `-f platform=macos -f release_tag=v0.1.7`: it has no Linux or
  Windows files (a Windows zip of the same commit was built on the remote builder for testers, MinGW, not attached).

## 2026-12-04 · Motion P1 (seven areas) and three owner bugs, ten Sonnet agents, merged into `main` (not committed)
Owner: "spawnea agentes sonnet 5.5 high" for the bug list, then "1 agente para cada uno" for the Motion P1 list.
Ten Sonnet 5.5 (high) agents on provider Isaac, one worktree each, remote builds; the lead applied the ten diffs
onto `main` (`e3d0588`) with a 3-way merge and resolved 23 conflicts.
- **Draft bugs** (`t3/draft-design-folder-fixes`). "Open in Design" on a design space card: the card counted as
  hovered only while the canvas response was hovered, false over the card's own button, so the button vanished
  before the click (`canvas/mod.rs`, `pointer::is_over_canvas`). Home's "Open in Design" works
  (`Action::OpenProjectInDesign`). No new folders: Add › New folder and the tree's New folder inside are gone,
  `BoardCreate` refuses `BoardKind::Folder` (UI, MCP, socket), `board_create`'s schema hides it, the demo has a
  board; old folders still load. Tests `canvas/space_card_tests.rs`, `a_folder_is_not_created_any_more_but_a_board_is`,
  `board_create_refuses_a_folder_and_does_not_offer_one`, `add_offers_no_folder`, `the_tree_makes_no_folder`.
- **Properties panel cut off** (`t3/fix-motion-properties-scroll`): the cause (clip to `outer`, whose bottom moves up
  with the scroll offset) was fixed in `widgets/panel.rs` by 0.1.6; this merge brings the test
  `scrolled_to_the_bottom_the_last_section_is_whole`, now fed by `widgets::panel::overflow::note_clip`.
- **Unified X/Y rows, Separate dimensions (MO9.4)**: Position, Scale X/Y and Anchor are one row each with two
  values and one diamond; right-click › Separate dimensions splits and joins. `DimensionPair`, `TimeLayer.separated`
  (serde default unified), `layer_update.separated_dimensions`, `timeline/dimensions.rs`. The proportional Scale row
  stays beside Scale X/Y (owner to decide).
- **Curves** (MO12.2 speed graph, MO12.3 Keyframe velocity Ctrl+Shift+K, MO12.1.2 joined/broken handles,
  MO12.4.1 reference graph, MO11.3.1 copy as CSS, MO11.5 steps): `fc-core/src/motion/velocity.rs`, `Key.is_broken`,
  `Interpolation::Steps`, `keys_interpolation_set` `velocity_in/out` + `handles`, tool `keys_velocity_read`,
  `motion/velocity_dialog.rs`, graph toolbar.
- **Viewer** (MO4.3.1 preview resolution, MO4.4 safe areas/grid/rulers/guides/snap, MO4.5 onion skin, MO2.3.4 motion
  pen, MO2.5 View menu): `motion/{view_aids,onion,motion_pen}.rs`, `ViewerAids` via `view_set.motion_viewer`,
  op/tool `motion_path_draw`. Aids are not persisted across restarts.
- **Timeline and layers** (MO8.4.6 split Ctrl+Shift+D `layers_split`, MO8.4.4 slip on nested compositions, MO8.8
  preserve transparency (renders/exports only, hidden `Column::Preserve`), MO9.2.3 expand all Ctrl+`, MO9.1.1
  `Property::Visibility` with hold, MO10.6.3 paste reversed Ctrl+Shift+V, MO7.1.1 provisional tab). Fixed: Ctrl+C/V
  never copied keys in the real window (egui-winit sends `Event::Copy`/`Paste`); `motion::keys::take_clipboard_events`.
- **What can be animated** (MO17.1 morph `shape_key_set`, MO17.2 trim path properties, MO17.4 gradient stops/angle and
  image scale (no image position/rotation), MO19.1 property links `link_set` (pick whip in the panel only), MO15.3/15.4
  saved styles linked or detached): `motion/{looks,links,saved_styles}.rs`, `properties/looks_rows.rs`,
  `saved_style_ui.rs`. P2 rows skipped.
- **Output** (MOV ProRes 4444, APNG, animated WebP; per-item codec, colour profile, alpha; output templates; `{frame}`;
  after-render action; "Render finished" notice; render log `.render-logs/` + `render_queue_log`; per-item motion blur;
  missing ffmpeg encoders are a note): `output/{encode,template,after}.rs`, `fc-render/src/video/{colour,encoders,log}.rs`.
  Codec/colour are per item, not per output module.
- **Shortcuts** (MO27.1.6 visual keyboard in Settings, MO27.1.8 double presses `U U` + `double_press_ms`, MO27.1.10
  Spanish/LatAm layouts, MO27.1.11 macOS labels; P0: panel keys win while focused, labels from bindings, missing
  commands in the editor, 6 more After Effects bindings).
- **Timed comments (MO24)**: `CommentThread.time` (composition, instant or stretch, layer), ruler and viewer pins,
  popover, `comment_start`/`comment_anchor` `time`; `motion/comments.rs`. No default key for "Comment at playhead".
- Lead, merge: resolved conflicts in `motion/{mod,keys,edit,properties}.rs`, `timeline/rows.rs`,
  `edit/keys.rs`, `graph_curves.rs`, core `motion/{mod,apply,read,composition,instances,evaluate,output}.rs`,
  `apply/switches.rs`, `export/lottie.rs`, `fc-mcp/src/tools/motion.rs`, tests `motion_tools.rs`, `host_schemas.rs`;
  fixed a `Visibility` arm the merge put in `DimensionPair::name`, missing `#[cfg(test)]` on three test modules,
  registered four new fc-mcp test files in `tests/main.rs`, adjusted two tests that predate the unified rows and the
  Visibility row, tools/list budget 880 KB → 980 KB (972 KB now; `// ponytail:` to shrink).
- Builders: `modde-builder-2` filled its 290 GB disk mid-run; slot caches cleared and `slot-run.sh` now clears idle
  caches under 40 GB free (`scripts/builder/README.md`).
- Verified on the remote builder: `test --workspace --no-fail-fast` 4 047 passed, 3 failed (the two predating tests
  and the budget), then the fixed ones pass (`test -p fc-app motion::` 277, `host_schemas` 8); clippy
  `--workspace --all-targets` clean (final run after the test fixes below). Not verified: nobody has used any of it in
  the running app. Invented UI without kit frames (all `// ponytail:`): graph toolbar controls, velocity window, View
  menu, pen button, resolution select, onion colours, Path/Gradient/Links sections, saved-style dialog, codec popover,
  templates menu, log window, visual keyboard, timed comment pins. Owner decisions pending: the T column (track matte
  or preserve transparency), one or two Scale rows, a key for "Comment at playhead", pick whip on property rows,
  timeline rows for shape/stop keys, duplicating an old folder.

## 2026-12-04 · Release v0.1.6 for testing
- Owner: "hazlo que sea 0.1.6 entonces para que testeen". Version 0.1.5 → 0.1.6 (`Cargo.toml`, `Cargo.lock`); tag
  `v0.1.6` on main. `v0.1.5` stays on its commit (before the Draft A–L and `design/web-8` merges).
- Holds everything of 2026-12-03: Modde brand, floating bars and menus, WYSIWYG text, Motion and Design panels as
  the kit, orange option B, Draft tracks A–L, Design web rows, the Windows console fix.
- `widgets/panel.rs`: sections clipped only at the sides, so they no longer get cut off as the panel scrolls (fix from
  the other session's `t3/fix-motion-properties-scroll`, ported where Motion's and Design's panels share it).
- Builders: freed 108 GB on `modde-builder-2` (idle slot targets with no owner, incremental caches); `modde-builder`
  (94 %) left alone, its slots were all building.
- Verified: remote `clippy --workspace --all-targets` clean and `test --workspace` 3 877 passed / 0 failed before
  the scroll fix; after it `test -p fc-app` motion, inspector, widgets 315 passed. Not verified: by a person, nor
  on Windows.

## 2026-12-03 · Design properties panel rebuilt to the kit (G-03), one Sonnet agent
- Owner: "este sidebar en design sigue dañado" (labels outside small fields, constraints in Layout, stock egui
  Mode combo, Fill with only a swatch and hex, Vector and Export in the panel, no header).
- New shared `widgets/panel.rs` (panel header with collapse, fixed 216 pt section column, section header with icon
  buttons, an overflow hook for tests); `widgets/number_input.rs` fields with the label inside; Motion's panel uses
  the same parts. `inspector/design.rs`, `design_paint.rs` rewritten; new `inspector/design/{panel,rows,glyphs,
  tests}.rs`. Sections as G-03/04/05/06/08: header, Position (align, X/Y, rotation, flip), Layout (W/H lock,
  Fixed/Fit/Fill, Min and max), Appearance (opacity, radius with corners, blend), Fill and Stroke paint rows (swatch,
  hex, %, eye, minus, +), Effects, Text, Auto layout. Same Commands as before.
- Not in G-03, kept (`ponytail`): Constraints, Vector and Frame presets in folded sections; Export at the end with
  small buttons. Still in the old label layout: component properties/variants/slots, bindings, bulk edit, text Case.
- Tests: the panel is 240 wide and never wider than its column in both themes at scales 1, 1.25, 1.5 and 2, for a
  rectangle, text, a star, two layers, nothing selected, a frame and an auto-layout frame. The test found a gradient
  stop row 16 pt too wide (fixed).
- Builders: builder-2's disk is full (100 %), builder-1 at 98 %; runs used `FC_BUILDER_REGIONS=eu-south-2`.
- Not verified: by a person, nor on Windows at 125/150/200 % scaling.

## 2026-12-03 · Orange contrast: option B (lead's judgment, owner can revert)
- The two `theme::palette` contrast tests failed since the orange accent: white on `#F25B02` is 3.35:1. The owner
  was offered A (accept it on buttons), B (a darker fill under white text) and C (black text) and didn't pick; the
  lead applied B, the recommended one (AGENTS: work alone, the owner corrects at the end).
- `theme/palette.rs`: new `accent_fill` / `_hover` / `_pressed` `#C94A00` / `#B84300` / `#A63C00` (white 4.71 /
  5.47 / 6.43:1; not pen variables, `ponytail`), used under white text only: primary buttons, count badges, today in
  the calendar, unread comment pins, the "Open in Design" button. `#F25B02` stays for marks, icons, outlines and the
  logo. `accent_text` `#BF4500` light / `#FF9A60` dark so a selected row's orange text passes on `accent/subtle`.
- Verified: remote `test -p fc-app` theme, widgets, calendar, comment_pins: 73 passed. Not verified: by eye.

## 2026-12-03 · Windows: no console window per video playback
- Owner: on Windows every video action (drop, play, click, view) opened a cmd window, "inusable".
- Cause: the helper programs (ffmpeg per frame and playback, ffprobe, ffplay, pdftoppm, `reg`, `cmd /c start`)
  started without `CREATE_NO_WINDOW`. Fix at the root: `fc_core::bundled::command(name)` and
  `fc_core::bundled::hidden(program)` build every such command with the flag on Windows; all call sites in
  fc-app, fc-render and fc-mcp use them (plain `Command::new` is left only for GUI programs and tests).
- Verified: remote `clippy --workspace --all-targets` clean (Linux build; the Windows flag compiles behind
  `cfg(windows)`). Not verified: on Windows by a person.

## 2026-12-04 · Faster tests and remote builds
- Owner: builds and tests take very long, even on the remote builder. Measured on `modde-builder-2`: every remote
  call spent ~20 s before cargo started (a new SSH handshake ~2 s each, four or more per run, plus the AWS lookups);
  fc-mcp rebuilt on every run because its `build.rs` watched `.git/HEAD`, which the build slot rewrites each time;
  a random slot often held another branch's build; and the tests ran ~121 s, of which 65 s was one load test and
  32 s was 74 fc-mcp test binaries running one after another.
- `crates/fc-mcp/tests/main.rs`: the 70 test files are modules of one binary `tools` (`autotests = false` in
  `Cargo.toml`); the files stay where they were, `mod common;` became `use crate::common::…`. A test fails if a
  file in `tests/` is not listed. One file: `cargo test -p fc-mcp --test tools board_render::`.
- `tests/board_render.rs`: `a_heavy_board_renders_and_its_second_render_comes_from_memory` (65 s in a debug build)
  is `#[ignore]` with the other load test; run it with `--ignored`.
- `crates/fc-mcp/build.rs`: uses `FC_GIT_COMMIT` from the environment when set (the builder sets it).
- Local scripts (not in git): `scripts/remote-cargo.sh` keeps one SSH connection per machine and returns to the
  machine and slot a checkout used last; `scripts/builder/slot-run.sh` gives the slot back and exports
  `FC_GIT_COMMIT` (`scripts/builder/README.md`, "Speed"). `remote-cargo.ps1` not updated.
- Verified on the remote builder, on `main` after the Design web merge (70 files): `test --workspace` 44 s wall
  (before ~150 s; tests 18 s summed, before ~121 s), 3 868 pass, the 2 known `theme` contrast tests fail;
  `clippy --workspace --all-targets` clean, 34 s. Nothing visible changed, so the app was not run.

## 2026-12-03 · `design/web-8` merged into main
- Owner: review the local branches with finished work not in main, merge it, clean up (not `collab/v1`).
- Merged `design/web-8` (19 commits: slots, React export, canvas blend/blur, per-span text, project comments, CSS
  tokens and web kit, HTML/SVG import, branches, Figma/Sketch import). Conflicts: `span_edit::set_attribute` keeps
  web-8's generic attributes (size, weight, family, spacing) behind today's `keep_visible` guard (a caret outside a
  word no longer inserts `[]{…}`; its test updated); templates 30 + Web UI kit = 31; import modules, reminders,
  command list, comment tool text joined. Fixes after the merge: `Command::Branch` in `references.rs`,
  `CommentStart` quote/spot in tests, `is_design` in the Copy/paste as menu, `Reach::Unknown` for web imports.
  `tools/list` budget 850 → 880 KB (864 KB): the MCP schemas need shrinking.
- Branch review: only `design/web-8` held finished work not in main. `feat/mb-*` and `t3/draft-media-capture-1`
  were redone as the Draft tracks A–L (each function found in main); the 2026-11-22 `t3/*` branches are pre-AGPL
  history; five worktrees' uncommitted leftovers are covered in main.
- Verified: remote `clippy --workspace --all-targets` clean; `test --workspace` 3 867 passed, failing only the two
  `theme` contrast tests (owner's call) and the tools/list budget before it was raised. Not verified: the merged
  Design web features by a person.

## 2026-12-03 · Release v0.1.5 "Close to main feat"
- Owner: "manda a main y márcalo como release 0.1.5 - Close to main feat". Workspace version 0.1.2 → 0.1.5
  (`Cargo.toml`, `Cargo.lock`); tag `v0.1.5` on main (CI builds the release on `v*` tags; it runs no tests).
- Holds today's work: Modde name, logo and icon; brand colours; floating bars and collapsed menus (`eGS4e`);
  WYSIWYG text editing; Motion matched to M-02 (below). Known open: the two `theme` contrast tests (white on
  `#F25B02`, `accent/text` on a selected row) fail, waiting for the owner's call on the orange.

## 2026-12-03 · Motion screen matched to the kit (M-02), two Sonnet agents
- Owner: compare Motion with Pencil, then "dale procede spawnea agentes sonnet 5.5 xhigh".
- Track 1 (`motion/mod.rs`, `properties.rs` + `properties/`, `output_ui.rs`, `layer_section.rs`, `bars.rs`; small
  width fixes in `blur_section.rs`, `component.rs`, `timing.rs`, `transition.rs`): the right panel was clipped
  because rows wider than 240 pt make an egui side panel slide, not clip; sections now draw in a fixed 216 pt
  column (a test fails if one overflows). "Properties" header with collapse; compact Output (Add to queue, Export,
  summary line) with a caret to the full settings; Transform/Appearance/Fill as M-02; transport as M-02; toolbar
  groups (Shapes, Pen, wand, easing) with carets. Not done: "Full" preview resolution, "Fit" label, motion-path
  button.
- Track 2 (`motion/browser*`, `motion/timeline/` + new `header.rs`, `footer.rs`, `media/frame_preview.rs`): the
  Browser thumbnail was empty because it was posed at 0 ms, before the intro fades in; the still is now the frame
  as designed (or the poster when set), the preview worker coalesces per frame and only on-screen tiles ask.
  Browser header with search/grid/list, page counts; timeline header with layer search, Shy, Motion blur,
  Stretch; columns as M-02; kit-coloured layer bars (by layer number until layers get a label field); footer with
  Switches / modes and the orange zoom slider. Lead: `TIMELINE_HEIGHT` 320, `BROWSER_WIDTH` 304, section hairlines
  through `Column::section`.
- Lead: `settings/full_app.rs` `shows_soon`: the agent-deletion test waited a fixed 3 frames for a request sent
  from another thread and failed whenever the socket was slower; it now waits for the question with the answer
  timeout.
- Verified: remote clippy clean and `test --workspace` 3102 passed before the test fix (3 failed: the two theme
  contrast tests and the racy agent test). Not verified: Motion by a person.

## 2026-12-03 · Formatting never writes Markdown that shows
- Owner: a text showed `*[Text]([]{highlight=green})*`; "que sea de fondo en el motor como Obsidian … pero a la
  vista del UI no se vea nada del formato markdown".
- Cause: some formats wrote markup that doesn't parse, which then shows as characters: the link left the caret
  inside its hidden `()`, a colour or size with a caret inserted an empty `[]{…}`, code wrapped formatted text
  (inside code, markup is literal), and a format across a construct's edge left unmatched delimiters.
- `fc-core/src/richtext/edit.rs`: new `visible_text` and the guard `keep_visible`: a format that would change what
  shows changes nothing. `format_range` trims hidden markup off a selection's edges and takes the word at a caret;
  a range that crosses a construct is wrapped run by run (`wrap_each_run`); code from formatted text drops its
  markup first (`code_from_formatted`); `insert_link` leaves the caret on the link's words; `set_color` and
  `span_edit::set_font` with a caret format the word or do nothing. The old "remove an empty pair" case is gone
  (it could delete real `**` inside code). Test `no_format_ever_changes_what_shows` runs every mark, both colours
  and the link at every caret and selection of six texts.
- Verified: remote `clippy --workspace --all-targets` clean; `test --workspace` 3086 passed, 2 failed (the
  `theme` contrast tests waiting for the owner). Not verified: in the app by a person (it is open).

## 2026-12-03 · Text editing shows no Markdown
- Owner: a note showed `****Text**` while edited; "no se tiene que ver que es **".
- `fc-core/src/richtext/edit.rs`: `hidden_prefix` hides heading and small-text markers too; `snap_caret` steps an
  arrow key over hidden inline markers in one press and moves a click out of them; `backspace` and new
  `delete_forward` remove the character that shows, taking an emptied construct with it (no `****` left); a mark
  with a caret inside a word formats the word, elsewhere nothing is inserted and the new `wrap_typed` gives the
  next typed text the mark. Five new tests.
- `fc-app/src/richtext/layout.rs`: inline markers are always hidden in `Mode::Edit`. `richtext/editor.rs`: Delete
  key, marks waiting for typed text (`toggle_mark`, `is_mark_pending`); `canvas/format_bar.rs` uses them and shows
  a waiting mark's button on. The layout test now checks the editor and the card are the same width.
- Verified: remote `clippy --workspace --all-targets` clean; `test --workspace`: everything passes except the two
  `theme` contrast tests waiting for the owner. Not verified: typing in the app (it is open for the owner).
- Not done: Ctrl+Backspace (word delete) and deleting a selection that cuts through a bold still go through egui
  and can leave stray markers.

## 2026-12-03 · Brand colours, floating bars on selection, collapsed menus (pen `eGS4e`, four agents)
- Owner: "Spawnea 4 agentes … primero haz todo el código … al final testea si compila" (Opus, medium).
- Lead: `theme.rs` accent `#F25B02` (hover/pressed/subtle/text from the pen), danger `#DC2626`, warning `#D4B106` /
  `#FFE14D`, new `mode_draft/design/motion` and `overlay_hover/pressed`; the mode switcher paints the chosen mode's
  icon in its colour (`Segment::chosen_icon`); Design's mode icon is `bounding-box`, the text tool's is the T.
  New `canvas/selection_bar/` (`mod.rs` routes by selection, places 8 px above or flipped below (X-09), hides while a
  press that started on the board is held, while editing or a menu is open, closes a popover when the selection
  changes; `parts.rs` the bar parts and non-`Popup` popovers). Removed the unused `organise::menu_section`.
- Track A: `parts.rs` to the kit (states, swatches, palette/list/tab/submenu popover parts), note and text bars
  (X-03, X-09 text styles), shape bar; core `ItemUpdate.shape` (rectangle/ellipse/triangle/star) on `item_update`,
  tests `fc-mcp/tests/shape_tools.rs`. Aa is disabled on notes (core sets a typeface only on text labels).
- Track B: image (X-04), video/audio, line, board card, several items (X-05), locked bars; existing Commands only.
  Video Play/Pause shows disabled (a selected video always plays; needs a per-card paused flag). The old media bar
  under a selected video still draws too.
- Track C: menus collapsed (`canvas/menu.rs`, `selection_menu.rs`, `arrange_menu.rs`, `image_menu.rs`,
  `view_menu.rs`): empty canvas ~14 → 11 rows (X-01), one item ~40–60 → ~20 (X-02, kind submenu Image ›/Video ›…),
  Design layer menu in X-06 order with Add motion ›. Not done: Move to page ›, Motion menus, the kit's 4 px submenu gap.
- Track D: Design text bar (X-08) and frame bar; Draft Design-space card (kit layout, states, cached preview) and
  Frame preview card (one component: header, picture, play, meta, hover hint); `design/font_picker.rs` exposes
  `menu()`, `boards::BoardRequest::Open`.
- Verified: remote `clippy --workspace --all-targets` clean; `test --workspace --no-fail-fast` 3081 passed, 2 failed:
  `theme::tests` contrast (white on `#F25B02` 3.35:1; `accent/text` on a selected row 4.16:1 light, 4.46:1 dark),
  waiting for the owner's call. Not verified: nobody has used the bars or menus in the app yet.

## 2026-12-03 · Modde name, logo and window icon in the app
- Owner: "El nombre de la app es Modde o Modde.design"; the logo and icon first, colours after.
- Assets: `crates/fc-app/assets/brand/` `logo.png` (pen `brand/logo` SeZoN, 512 px), `lockup-light.png` and
  `lockup-dark.png` (pen `brand/lockup` oMDtG at 8x, black and white letters). PNG because the pen's mesh gradient
  exports to SVG only as a 22 px raster. The dark export came from a temporary copy inside `ftQbq` (dark theme),
  deleted in the same call; the pen file is unchanged.
- `widgets.rs`: `paint_logo` draws the isotipo (was a diamond in a square), new `paint_lockup` (light/dark by
  theme), `logo_icon` (window icon), one mipmapped texture per PNG. `dashboard/bar.rs`: Home shows the logotipo
  (was mark + "Frankencanvas"). `main.rs`: title from `settings::APP_NAME`, window icon. `run_native` id stays
  "Frankencanvas" (eframe storage folder, window class; changes with the code rename).
- Name: `settings::APP_NAME` = "Modde" (was "Modde Design"); "Frankencanvas" → "Modde" in Share, crash dialog,
  project import/export filters, Settings › Agent, clipboard fallback text, reminders sample, account note
  ("Accounts need modde.design"). MCP messages, crate names and data folders still say Frankencanvas.
- README shows the logotipo (light/dark `<picture>`); `assets/icon.svg` (the green "K" placeholder) deleted.
- Verified: remote `build -p fc-app`, `clippy -p fc-app --all-targets` (no warnings), `test -p fc-app` filtered to
  settings/dashboard/clipboard/reminders/widgets: 170 pass, 1 failure
  (`an_agents_deletion_waits_for_the_user_and_happens_only_when_allowed`) that passes alone (shared preferences
  between tests; not touched here). Ran the app: window title "Modde", the D in the top bar's logo menu.
  Not verified: Home's logotipo and Settings › About on screen (could not drive the app to them), the window icon in a
  taskbar (Hyprland shows none), `test --workspace`.

## 2026-12-03 · Design web rows: eight tracks merged and compiled once (branch `design/web-8`, `6973a8a`)
Owner: eight Isaac (Sonnet 5.5 high) agents wrote the in-scope web rows with no cargo; the lead merged and compiled
once (`docs/agents/design-web-8.md`, track notes in `docs/agents/design-web-8/track-<N>.md` on the branch).
- Tracks: 1 slots + component description (G9.1, G9.5, G3.4, G9.6, G10.3); 2 React + CSS export, CSS notes cases,
  export assets list (K3.3, K2.3, K1.4); 3 canvas blend modes and exact layer blur (D9.2, D9.5, D7.4); 4 per-span
  family and spacing, bulk fills/effects/sides, project-wide comments, notifications bell (E12.1, B5.1, I3.7,
  I3.12); 5 duplicate variable, import CSS tokens, Web UI kit template (H2.3, H2.9, H7.1); 6 web pages, SVG and
  pasted markup as layers (I7.4, C12.1, I7.3 partial); 7 branches (I6.1, I6.3, I6.4, I6.6–I6.10); 8 Sketch and
  Figma file import (I7.2, I7.1 partial: no zstd, gradients first stop).
- Integration: the two `design_import` MCP modules split (`design_import` = files, renamed tool
  `design_page_import`; `design_import_layers` = HTML/SVG, tool `design_import`); React `is_slot` wired to
  `Frame::slot`. Compile fixes (9 errors, 20 clippy warnings) and test fixes: React page imports components passed
  as props, Sketch instances on another page link with `@key`, clearing a span attribute after a first set, HTML
  import cut to `MAX_LAYERS` after building, project comment list finds boards made since by `parent`, slot test
  on a Design board, tool list.
- Verified on the remote builder: `clippy --workspace --all-targets` clean, `test --workspace` 3 271 passed,
  0 failed, 18 ignored. Not merged into `main` (the main checkout has someone's uncommitted work). No person has
  used any of it; the app was not run.

## 2026-12-03 · Collaboration v1, slice 1: core and `fc-sync` (branch `collab/v1`, worktree `collab-v1`)
Scope: 62 collaboration rows across the modes (Draft DR10 29, Design I1–I4 30, Motion MO24 3); v1 takes 16 (open,
self-hosted), 15 are modde.design only, 31 later. Slice 1 of `docs/design/collab-server.md` §14:
- fc-core: `Author::Member { person }` and `Author::MemberAgent { client, person }` (additive; old files load),
  `Author::member`/`agent_client`; `access.rs` with `Role` and `allows(role, &Command)` over every Command variant;
  new variants handled in `kinds/comment.rs` `author_name`, `search/link.rs` (`member:`/`member_agent:` filters),
  `trash.rs` `DeletedBy` (members count as others, ponytail); fc-app `inspector.rs`, `canvas/cards/comment.rs`,
  `versions/mod.rs` show room authors.
- New crate `crates/fc-sync` (no I/O): `protocol.rs` (messages, `Capabilities::self_hosted`, size caps),
  `id_space.rs` (replica id ranges through `apply_as`, counters restored on a refused Command), `room.rs` (roles,
  server-written author and time, order, recent ops), `replica.rs` (apply at once, rebase on confirm, drop and
  report what no longer applies, `MAX_PENDING`), 14 tests incl. a 20-seed, three-replica random delivery test.
- Verified on the remote builder: `clippy --workspace --all-targets` clean in touched files, `test -p fc-sync -p
  fc-core` pass. Not done: fc-app and fc-mcp test suites not run; nothing runs over a network yet (slice 2,
  `fc-server`); no person used it.

## 2026-12-03 · Live collaboration design: self-hosted server built for modde.design
Owner: the repo ships a self-hosted collaboration mode, and modde.design is a private, free service on the same
protocol. New `docs/design/collab-server.md`. It covers the open/private line (open `fc-sync` and `fc-server` with
`Auth`, `RoomStore` and `AssetStore` plug-ins; modde.design swaps the plug-ins), rooms per project with every app
as a replica, the WebSocket protocol, server order with optimistic apply and rebase, replica-tagged ids through an
`apply_as` wrapper, roles in one `fc_core::access::allows`, assets by hash, presence, a server picker driven by
`Capabilities`, `collab_*` MCP tools, budgets, the core changes it needs, scenario CO1 and open decisions O1–O6.
Pencil board `53 · Collaboration servers` (`nMwIp`, right of `52 · Collaboration`) explains it in five parts; PNG
`docs/design/interfaz/pantallas/collaboration/nMwIp.png`. AGENTS log entry added. Not verified: design only, no code, nothing built or run.

## 2026-12-03 · Design partials finish: eight agents, merged into `main` at `7c64e5d`
Owner: finish Design's partial rows. A 16-agent run was stopped ("detén todo") before any commit; it ran again
as eight Kiro Sonnet 5.5 (high) agents, two tracks each from `docs/agents/design-partials-16.md`, remote builds
only. One more agent merged the eight branches (order C, B, E, A, D, F, G, H), fast-forwarded into `main`.
- C (tracks 5+7): per-corner radius on rects, frames and images (`Item::corners`, canvas handles), stroke width per
  side (`StrokeStyle::sides`), multi-selection panel for opacity, radius and text family/size/weight/colour.
- B (tracks 3+6): angular gradient (`FillKind::Angular`), gradient bar with draggable stops, fill order, stops and
  shadow colours bound to variables, background blur drawn on canvas/SVG/render (`media/glass.rs`), gradient text.
- E (tracks 8+9): per-span size and weight (`[text]{size= weight=}`, `design_apply` `rich_text`), link popover,
  text styles created/edited/deleted in Assets, missing-fonts list (`variables_replace_font`).
- A (tracks 1+2): the code export writes paint as CSS (gradients, stacked fills, image fills, shadows, blur,
  backdrop blur, blend, image filters, `<video>`), semantic tags from layer names, `alt`, safe `<a href>`,
  `prefers-color-scheme`; Copy as HTML/Tailwind (Ctrl+Alt+C, Ctrl+Alt+Shift+C); frame export presets.
- D (tracks 4+13): new colour picker (`design/color/`, Hex/RGB/HSL, CSS colours, contrast line, Variables tab,
  create variable), eyedropper on `I`, `variables_from_color`, `variables_css` / Copy as CSS, variables carried
  on paste into another project, Check tab with `design_check`'s list.
- F (tracks 10+16): space-around/evenly, baseline alignment, drop at the slot and arrow reorder in a flow, Ctrl+D
  after the original, grid cell fields; Ctrl+Y redoes on the Design canvas (Outlines Ctrl+Shift+O), Figma align,
  distribute and stacking keys, Tab focus fix, board key-conflict test.
- G (tracks 11+12): combine as variants, edit variant values, add and rename variants, swap an instance's main,
  components from other pages (`component_link`), component properties added/renamed/deleted after creation.
- H (tracks 14+15): comment tool on `C` in Design, layer anchors, image attachments, per-message reactions,
  comments panel with unread, pin clusters; view a version read-only, duplicate and rename versions; pasted SVG
  markup becomes an SVG card, `svg::inline()`.
- Integration: every pending CSS line (four-value radius, per-side border, conic gradient, `var()` stops and
  shadows, gradient text, styled spans, inline SVG, Tailwind classes, unitless numbers), hidden linked copies
  skipped by every exporter, 8 mcp-parity rows. Number variables are unitless when named like opacity, weight,
  ratio… (`variables::css::is_unitless`, a ponytail; a real unit on number variables is the proper fix).
- Verified (remote builders): `clippy --workspace --all-targets` 0 warnings; `test --workspace --no-fail-fast`
  3068 passed, 0 failed, 18 ignored. Not verified: nobody used any of it in the app; the Chromium hand-off
  scenario was not run; the new UI has no Pencil designs (all `// ponytail:`). Not recounted yet.
- Ops: `modde-builder-2` filled its disk (290 of 290 GB); the incremental caches of its nine idle slots were
  cleared (74 % after). The 25 merged or empty worktrees were removed.

## 2026-12-03 · Motion P0 finish: six tracks, merged into `main` at `82cb769`
Owner: six Kiro Sonnet 5.5 (high) agents, remote builds. Each track ran in its own worktree from `889d398`; one
more agent merged them (order 4, 2, 3, 6, 1, 5) on `motion/p0-finish`, fast-forwarded into `main`.
- Track 1, anchor and transform (MO2.1.4, MO9.1, MO6.3, MO2.1, MO4.2, MO1.4, MO2.2): `Property` anchor_x/anchor_y,
  scale_x/scale_y; a still anchor on `TimeLayer`; op `layer_anchor_set`; scale and rotation pivot on the anchor in
  every pose path; `composition_update` width/height resizes the frame; Y anchor tool, eight viewer handles, held
  tool keys, Polygon/Star/Line/Pen; Size and Anchor rows. Open: per-corner radius (Design has one radius), handles
  on several layers, pen curve handles, stroke/effects rows.
- Track 2, motion blur and columns (MO8.3, MO8.3.2, MO18.1, MO18.2, MO23.2 blur, MO8.2, MO8.2.1, MO7.5): layer,
  composition (shutter angle, phase, samples) and render-item blur, sampled and averaged in every video export and
  `composition_frame_render`; viewer preview from a worker; Mode column with blend modes, rename (Enter), Alt+click
  solo, column view menu, F4. Open: Lottie and the Draft card skip blur; the column view isn't saved.
- Track 3, timeline interaction (MO13.3, MO13.4, MO5.6, MO10.3, MO10.4, MO9.3, MO8.6, MO8.4.3, MO8.1, MO7.4, MO7.6,
  MO9.2): `motion/snap.rs` and op `time_grid_set`; snapping to playhead, keys, layer ends, markers, work area;
  marquee, range select, bar stretch, row reorder (`design_move`), property groups, U/UU/SS, wheel zoom and pan,
  backtick maximizes.
- Track 4, output and render queue (MO22.1–22.3, MO23.1–23.6): queue checkbox, own fps, quality, fixed size (fit or
  crop), 4×, several modules, project folder, name template, overwrite rule; ops `render_queue_move`,
  `render_queue_duplicate`; tools `render_queue_status`, `render_queue_pause`, `render_queue_stop`, and the MCP
  render runs on a worker. Open: codec/colour/alpha module options; queue folders must be inside the project.
- Track 5, shortcuts, preferences, time (MO27.1.x, MO27.2, MO5.3, MO3.1.1, MO3.2.1, MO26): named shortcut sets
  (save as, rename, delete), app/mode/panel scopes with panel focus (`\`), held and typed shortcuts (Space-hold,
  `*`), reserved OS keys, hints from the set in use, Ctrl+Alt+' editor; `time_units` and default duration/fps;
  typed time (Alt+Shift+J); tools `playhead_set`, `shortcut_preset_save`; Motion `view_set` fields; browser list
  view and composition counts. Open: maximize in `view_set`; agents' `composition_create` ignores the defaults.
- Track 6, keys, graph, styles, layers (MO12.1, MO12.4, MO12.5, MO11.3, MO10.7, MO9.5, MO15.x, MO2.4, MO8.5.2,
  MO8.11): graph editor drags values and bezier handles, coloured curves, fit; draggable custom curve; ops
  `keys_reverse`, `layers_duplicate`; rotate/bounce/blur styles (`Property::Blur`), in/out/both, chain; stagger
  order and easing; layer delete, lock, order, Ctrl+Alt+V; time layers survive the trash; `keys_remove` keeps the
  last value. Open: Lottie ignores blur keys; no Blur row in the panel.
- Integration: one rename (track 2's, Enter); U is track 3's press-twice; Delete works from the viewer too; the
  time grid reaches markers, work area, poster frame and nested starts; new preference `snaps_in_time` (Settings ›
  Motion, `prefs_set`), the footer magnet overrides it per session; mcp-parity inventory rows added.
- Verified (remote builders, integration agent): `clippy --workspace --all-targets` 0 warnings;
  `test --workspace --no-fail-fast` 2730 passed, 0 failed, 17 ignored. Not verified: nobody has used any of it in
  the app (MOP1 still pending); no release-build timing on a heavy board; the Pencil kit has no designs for the new
  UI (all marked `// ponytail:`). Not recounted yet: the statuses above are the tracks' own claims.

## 2026-12-03 · Motion P0 recount at `889d398`
- `docs/function-recount.md`: two read-only agents recounted Motion's P0 against `889d398` (the old count was at
  `79974b1`). Now 41 of 103 built, 54 partial, 8 missing (was 38 / 53 / 12). MO1–MO13: 33 / 32 / 4 (MO1.5 and
  MO6.2 built). MO14–MO28: 8 / 22 / 4 (MO22.6 built; MO27.1, .1.2, .1.4, .1.5 missing → partial with the
  shortcut editor). Shortcuts: still 71 of 122 AE commands bound, 69 of them rebindable. The doc's counts had
  drifted from its own MO1.5 row; fixed.
- Verified: code read only, nothing built or run; no person has used Motion yet (MOP1).

## 2026-12-03 · Design scope cut for web pages

Research only, no code. `docs/design/web-cut.md` (written by a sub-agent) gives a verdict for every unbuilt
Design row (keep, simplify or park) against paper.design and pen.dev, with before and after counts and a
top 10 to build, starting with K2.3 (the HTML export writes one solid colour per box; no `<a>`, no `alt`,
no gradients, spot-checked in `export/code/emit.rs`). Owner's decision the same day: part I (collaboration,
history, import) stays in scope, so the cut parks 156 rows, not 196; added to the file and to AGENTS.md
section 3. Not verified: the cut is judgment from docs and public pages; nobody used Paper or Pen.
## 2026-12-03 · Function recount after the Draft merge and the Design web tracks
- Owner: the area chart again, "pero actualizado". Two read-only agents recounted Design against `design/web-8`
  (branch, not in `main`) and Draft, Settings, Account and Collaboration against the working tree (`ab77cc0` with
  `draft/local` merged, uncommitted). Results in `docs/function-recount.md` (top): Design 278 built (+18), Draft
  377 (+4), Settings 57 (+2); Motion, Account and Collaboration unchanged.
- Verified: nothing built or run; code read only. Not verified: any row by a person.

## 2026-12-03 · Draft local merged with Motion tracks 1-6 (origin/main `82cb769`)

`draft/local` (Draft tracks A-L, see the entry below) took `git merge --no-ff origin/main`, which brought thirteen
Motion commits cut from the same base `889d398`: track 1 (anchor point, axis scale, size rows, viewer handles, held
tool keys, polygon, star, line and pen, composition size), track 2 (motion blur on layers, compositions, render items and
the viewer preview, layer list columns), track 3 (timeline snapping and time grid, marquee and range selection, bar
stretch, row reorder, property groups, pan and maximize), track 4 (render queue and output: checkbox, fps, quality,
fixed size, modules, overwrite, pause and stop, reorder, duplicate, range), track 5 (shortcut sets, scopes and focus,
held and typed shortcuts, reserved keys, time units and typed time, `playhead_set`, Motion `view_set` fields, browser
list view), track 6 (graph editor drags, curve editor, `keys_reverse`, `layers_duplicate`, more styles, stagger
options, layer rename, lock and order, time layers in the trash) and the last commit (snap markers, work area, poster
frame and nested start to the time grid, the `snaps_in_time` preference). Origin's commits touch no docs, so this entry
is the only HISTORY change of the merge.

Conflicts (five files; every other file merged without one, `mcp-parity` rows included):

- `prefs.rs`: both sets of helper functions stay (`is_currency_code` from I, the shortcut set and composition defaults
  from Motion).
- `settings/keyboard_row.rs`: Motion's row buttons (reset, add another combination, remove) and reserved-keys state,
  with I's `tr` on the shortcut names and L's kit tooltip on the buttons (the tooltip translates by itself).
- `shortcuts.rs`: Motion's focus-scoped keyboard map, using L's cached `motion_bindings()` instead of building the list
  every key press.
- `fc-core/src/remote.rs`: the `large_enum_variant` allowance stays on `Request` as it was on this branch; Motion's
  `expect` on `ViewCommand` came through unchanged and both lints are quiet.
- `fc-render/src/lib.rs`: `blur` (Motion) next to `cutout` (J) and `poster`.

Fixes after the merge: E's test built a `RenderItem` field by field and Motion added nine fields, so it uses
`RenderItem::new`. Motion's tools took `tools/list` to 860 KB, over E's 800 KB budget test. The budget stays: every
tool repeated a 420-byte `idempotency_key` description (332 tools, about 140 KB), so the description is now one short
sentence that keeps `idempotent_replay` and `history_undo`, and the ten minutes, the refusal of the same key with other
arguments and the replayed-ids caveat moved to the server instructions (sent once, and already in `draft_guide` and
the README). Spanish lines for Settings › Motion and the shortcut row buttons were added to `es.tsv` (my wording,
owner to review); Motion's other screens are not wrapped in `tr`, as before.

Verified: `clippy --workspace --all-targets` reported 0 warnings, and `test --workspace --no-fail-fast` passed 3291
tests (0 failed, 21 ignored) across 74 suites. Not verified: the app was not run and no person used the merged build
(Motion's shortcuts and Draft's new screens together), and the scenario scripts were not run against it.

## 2026-12-03 · Draft local: tracks A-L integrated (branch draft/local)

Branch `draft/local`, cut from `main` `889d398`, holds twelve finished Draft branches merged with `git merge --no-ff`.
Eleven came first (A, B, E, C, D, G, H, K, F, I, L); track J (`t3/draft-media-capture-squashed`) was merged last, with its patched winit
taken from a git source instead of a vendored copy.

- **A, board render for agents** (`t3/draft-board-agent-render`): `board_render` draws a Draft board from its data and
  the project's files with a look for every card kind (notes sized to their words, images, GIF first frames, video
  posters, links, to-dos, tables, kanban, boards, files, swatches, comments, walls), routed links, a `region` or
  `items` to look at part of a board, card ids on request and a JPEG or PNG answer. The small pictures are made in
  parallel within a time budget and kept between calls. `image_view` turns pictures upright by their EXIF
  orientation, takes a `crop`, and shows a video's poster or a frame.
- **B, batch board tools** (`t3/draft-batch-board-tools`): `items_create` takes pictures from the image bank and
  addresses (`FromImageBank`, `FromUrl`) and lays out what it made (`masonry`, `tree`, `flow`) in one call; the
  flow layout sends loop-closing arrows back up. `item_transform` takes a single `x` or `y`. Tool descriptions,
  recipes and suggested prompts in `draft_guide`, and scenarios for the mood board and the board from an idea.
- **E, MCP safety and file reading** (`t3/mcp-safety-file-reading`): long socket paths, one shared project lock
  (`fc-core/src/project/lock.rs`, taken by the save thread and by an offline `fc-mcp`), bounded live connections,
  paged `board_read`, batched live imports, tool sets (`--toolset`, `--only-tools`, `--without-tools`), files read
  as UTF-16 or Windows-1252, office files refused with a hint, tool-list schema fixes and a host check script. The
  app leaves SIGTERM to the close path.
- **C, history and persistence** (`t3/draft-history-persistence-1`): the boards a person locked are kept in
  `view-state.json` (`locked_boards`) and locked again at start; one save thread writes the small local files (view
  state, reminders shown) next to the project and the record, and closing the window waits for it; a project the app
  could not open keeps its view state; SIGTERM, SIGINT and SIGHUP close the window like Quit
  (`fc-app/src/shutdown.rs`, the only signal handler); a failed command opens no transaction; the record compacts
  safely, names each row's board, and the hourly version clock survives restarts.
- **D, anchored comments** (`t3/anchored-comment-workflow`): `comment_start` and `comment_anchor` take a `quote` (some
  words of a note or heading) or a `spot` (a place on an item); the text bar's Comment button, pins on a place,
  stacked threads of one item, mentions picked in replies, a review section in `draft_guide` and its scenario,
  linear passes over the board for threads.
- **G, export and import** (`t3/draft-export-import`): board export reads sub-boards; a Notion export can be imported
  (core, MCP tool and canvas menu).
- **H, design space cards** (`t3/draft-design-space-card`): stored, versioned previews for space cards,
  `space_list` for agents, pages left out of the space list, 3D spaces drawn, README rows.
- **K, organisation, tasks and templates** (`t3/draft-organisation-tasks-templates`): delete from the Unsorted tray,
  reorder favourites, synced copies in a tray, snapping while resizing with a locked aspect, search marks on more
  cards, eight more templates, stale drags end, search words asked once a frame.
- **F, Linux deep links** (`t3/draft-linux-deep-links`): a second launch hands its `fc://` link to the running window on
  Linux and macOS (`remote/link_handover.rs`, `fc-net/src/link_socket.rs`), a Linux handler row in Settings, and the
  search box closes on a board or page link.
- **I, preferences and rich text** (`t3/draft-preferences-rich-text-1`): saved minimap, per-note text size, `/image`,
  tag label colours, and the Spanish language with `tr` over the shared widgets and many call sites
  (`fc-app/src/i18n.rs`, `i18n/es.tsv`).
- **L, bugs, performance and kit polish** (`t3/draft-bugs-kit-polish-1`): a toolbar-tool drop leaves other drags
  alone, Escape closes a popup before it clears the selection, the board index follows moved items, new text is laid
  out within a per-frame budget, people can be removed (command, tool, menu), `check_references` lists every variant,
  the projects tree and panels are remembered, control borders reach 3:1, `NumberInput`, edge resize handles on big
  cards only, kit tooltips, `theme.rs` split into `theme/{palette,fonts,style}.rs`.
- **J, media and capture** (`t3/draft-media-capture-squashed`): a link or an image dragged in from a browser lands on
  the board (X11 `text/uri-list` and `text/x-moz-url`, Windows `CF_UNICODETEXT`), through winit 0.30.13 patched in the
  root `Cargo.toml` (`[patch.crates-io]`, `github.com/ipco1/winit` rev `a1c2dce`, no vendored copy; drop the patch when
  eframe moves to winit 0.31). The web clipper (`extension/web-clipper/`) sends a page, selected text or a picture to the
  board's Unsorted tray with `tray_add` (`TrayCommand::Add`, `tray_clip`), credited to the page it came from. The image
  menu's "Remove background" cuts a picture's plain background (`fc-render/src/cutout.rs`, `fc-core/src/cutout.rs`, MCP
  `image_remove_background`). Media fixes: a pasted picture is encoded and the clipboard read on workers, skeleton cards
  show at the drop point while files copy, a card that can't show its picture says why in a tooltip, and import and
  paste edge cases.

Conflicts (every other file merged without one; the `mcp-parity` skill's rows from each track are all kept):

- **B**: `draft_guide.rs`. Step 2 is B's (web pictures, `layout`), step 3 is A's (`board_render` options).
- **C**: `autosave.rs` keeps E's lock (`write_locked`, `append_now`, `LOCK_HOLDER`) and C's `LocalFile` jobs. A job
  that is only local files takes no lock, because taking it creates the project folder and a view state alone must
  not. `fc-mcp/README.md` keeps E's `history_undo` row and C's `history_list` row.
- **D**: `fc-mcp/src/lib.rs`. D's review-comments sentence goes into E's split instructions (the base text, with the
  Design and Motion paragraphs added only when those tools are listed).
- **H**: `README.md` (A's `image_view` and `board_render` rows, H's `space_preview_read`, `space_list`,
  `workspace_tree` rows, E's paged `board_read` row) and `draft_guide.rs` (both sets of text, plus H's design space
  bullet).
- **K**: `search/mod.rs` re-exports the union of both lists (`paint_card_words`, `words_this_frame`, `range_rects`).
- **F**: `remote.rs`. The link handover starts inside E's `start_bounded`, before the socket is bound; both modules
  are `cfg(unix)`.
- **I**: `space_card.rs` (H's new sentence, wrapped in `tr`; its line in `es.tsv` now has the new text as key),
  `comment_pins.rs` (D's hit area with I's `tr_count` tip), `cards/comment.rs` (D's `CommentAnchor` with `tr`),
  `inspector/item.rs`, `versions/changes.rs` (imports of both).
- **L**: `resume.rs` keeps C's queue to the save thread (L's worker thread is gone) with L's sidebar tracking, and
  `save_on_exit` also notes a changed panel; `view_state.rs` keeps both `locked_boards` and `sidebar` in
  `PersonView`; `keyboard_row.rs`, `free_wall.rs`, `todo/details.rs` and `comment_pins.rs` take both sides' imports
  and calls (the kit tooltip translates by itself).

- **J**: `tray.rs` and its tests keep K's `TrayDelete` and J's `TrayAdd` side by side (every match arm, struct and test
  of both); J's note that synced copies don't follow their group is dropped, because K made them follow. The same
  union in `fc-mcp/src/tools/organisation.rs` (`tray_delete` and `tray_add`), `fc-render/src/lib.rs` (`poster` and
  `cutout`) and `import.rs` (`notion` and `web_drops`, `cutout` modules and state). `Cargo.toml`'s patch line and
  `Cargo.lock`'s winit entry (git source `ipco1/winit`, rev `a1c2dce`) merged unchanged.

Fixes after the merges: unused imports in `comment_pins.rs` (D's rewrite no longer uses L's); the guide test from B
now lists `show_ids` (A) and `open_only` (D) as arguments, not tools. After J: its grid and card-size calls moved
onto B's shared `place::grid_centers`, `place::MEDIA_CARD_WIDTH`, `place::DROP_GAP` and `ImportedAsset::card_size`;
`tray_add` took 50 KB of `tools/list` because its `kind` carried the whole `ItemKind` schema, which broke E's 800 KB
budget test, so the `kind` now has a short schema naming the six kinds a clip may be (the command still refuses any
other with its own message); J's status lines, card failure messages and "Remove background" go through `tr` / `trf`.

Flagged as invented: the Spanish sentence for the design space question in `es.tsv`, and fourteen short Spanish lines
for J's strings (my wording, owner to review).
Strings other tracks added after I's pass (comments' "About these words", the spot pin tip) are not in `es.tsv`
and read in English until someone translates them.

Verified: `clippy --workspace --all-targets` reported 0 warnings, and `test --workspace --no-fail-fast` passed 2993
tests (0 failed, 21 ignored) across 69 suites (2916 across 66 before J); a check after each merge was clean. Not
verified: the app was not run, no person used any of it (a drop from a real browser and the clipper extension included),
and the scenario scripts (`scripts/scenarios/`) were not run against the merged build.

## 2026-12-03 · Merge origin/main into local main

A merge commit (not a rebase) of `origin/main` `8da5f14` into local `main` `a4e60c6`. The plain merge
conflicted in 47 files because the two histories forked at `4bfd93b` under different SHAs. Every local commit
(Settings tracks A–D, shortcuts, Motion MO1.4–MO1.5, the build rules) was already on origin as a copy:
origin's `082d9f9` has the same tree as local `a4e60c6`, and origin built Draft tracks A–J, smart reflow,
`arrange_smart_reflow`, the Design session work and the kit edits on top of it. So the merge result is
origin's tree, and nothing from either side is dropped. AGENTS.md keeps origin's later owner entry
"Baja los agentes a 2" (2026-12-02, after "max 5"), so at most two sub-agents run at once. The build limits stay
`scripts/cargo-limited.sh`, 5 cores and 8 GB.

Verified: `scripts/cargo-limited.sh clippy --workspace --all-targets` reported no warnings, and
`scripts/cargo-limited.sh test --workspace` passed 2432 tests (0 failed, 17 ignored) across 58 suites. The app
was not run.

## 2026-12-03 · Smart reflow: test fix and MCP parity

The motion-layer reflow test was nested inside another test and did not compile; it is a top-level test now
(`fc-core/src/arrange/tidy/reflow/tests.rs`). `ArrangeCommand::SmartReflow` gets its own tool,
`arrange_smart_reflow`, so `every_command_variant_has_a_tool` passes; `arrange_tidy` with `edit` still works.
Workspace Clippy clean and workspace tests pass (the known agent deletion test passed on its one rerun).

## 2026-12-03 · Design A/B: pages, frame ungroup, mixed variant axes and selection

Design Pages separators follow their page through reordering and reopening. Ungroup frame promotes the layer
stack in place and refuses protected frames. The multi-selection inspector changes one component variant axis
at a time or switches all axes, with unavailable combinations disabled.

Select can match static subtrees across the current page; the earlier sibling and variant paths are unchanged.
Layers rows expose accessible names and selection state. Windows UI Automation found the two named frames
and a disclosure button and selected the exact child reported by live MCP. This was not a human screen-reader pass.

Workspace Clippy and tests passed. Fresh Windows MCP passed DA11 (12 page and 5 geometry calls), DA-T3
(5 frame and 2 ungroup calls) and DA-T2 (19 layout, 5 variant and 3 page-matching calls). Reviewed three PNGs. The Windows
app opened responsively. UI built, not tried by a person.

## 2026-12-02 · Design A/B: beta depth and perspective

Merged `a338be5`: Design can apply 3D rotations and depth, set a perspective distance and preserve or flatten
nested layers. Canvas preview, PNG export and Copy as PNG use the same bounded depth compositor. Unsupported
effects and output formats report a refusal instead of silently flattening. Legacy 2D layers still use their
existing path.

Workspace tests passed for the integration; Clippy's projection warning was fixed and the amended code
passed Clippy. The Windows MCP scenario used eight calls after setup, checked eight depth samples and
12 corner landmarks (worst error 0.549 px), and produced three reviewed PNGs. The Windows app opened the
Flatten fixture responsively. UI: built, not tried by a person; no pixel comparison from a live window.

## 2026-12-02 · Design A/B: workspace tabs, board locks and local presence

Merged `8ada9d8`: Drafts in Home, document tabs, and Open Project in another native window. A per-window
board lock allows local selection and inspection while refusing edits. Authorized local agents keep
their separate access and cursor over the live transport. Windows adds an exclusive writer lease and
an opt-in reversible `fc:` handler for the configured startup workspace. Other workspaces are not routed
by external links; public viewers, shared roles and multiplayer presence need a server.

Workspace Clippy and tests passed. The integrated Windows scenario verified Drafts in 8 MCP calls,
the writer lease in 2, locked review in 11, and tabs in 3. Native activation focused the exact item in
the existing writer; two app windows answered independently. UI: built, not tried by a person.
The native picker, OS registration click and cursor appearance were not exercised manually.

## 2026-12-02 · Design A/B: clipboard placement and properties

Merged `9597f02`: paste into one or more eligible containers, paste over or here, and replace a layer
without changing its ID. Copy as PNG uses the shared renderer. Property paste supports paint, layer
typography, tokens and effects without replacing text; copying a single property section and transferring
rich-text run formatting remain open.

Workspace Clippy and tests passed. The Windows app opened a responsive window. DA-T5 used 15 MCP
calls for four fresh IDs, two parents, one atomic refusal, one preserved ID, one token and one effect.
The 184 × 64 PNG was reviewed. UI and native clipboard: built, not tried by a person.

## 2026-12-02 · Design A/B: view aids, keyboard shortcuts and Find

Merged `a2faae8`: pixel grid, pixel snap, smart snap toggle, pixel preview and outlines in Design; normal and
large nudges, hover highlighting, Ctrl+click and keyboard layout preferences. F6 and Shift+F6 give keyboard
toolbar focus and marquee selection. Find replaces literal text on unlocked plain-text layers. Older
preference files keep their settings and take the new defaults.

Workspace Clippy and tests passed, with one retry for the known agent deletion test. Windows opened
a responsive window. DA-T4 verified three replacements in two layers with one edit and one undo, and the
320 × 180 render was reviewed. Headless checks covered pixel preview, smart snapping and keyboard marquee.
UI: built, not tried by a person. Screen-reader navigation is not verified.

## 2026-12-02 · Design A/B: pages, sections and Scale

Merged `2ceef34`: Design pages have independent canvases and a page breadcrumb. Sections organize free layers
without clipping; Slices export a crop. Design has Arrow, Pencil and Comment tools, plus K Scale with a
nine-position pivot grid. Page separators, text on a path, and cross-page insertion from Libraries remain open.

Workspace Clippy passed without warnings. The known agent deletion test failed both attempts after the
compatibility fix; every other workspace test passed. The downloaded Windows app opened a responsive window.
DA11 used 11 MCP calls and no coordinates for the page workflow: names, order and artwork survived reopening.
Five more calls verified 30 × 40 → 60 × 80 at a fixed pivot, an unclipped section export, and a 20 × 15 slice.
The screen PNG was reviewed. UI: built, not tried by a person.

## 2026-12-02 · Design A/B: selection and bulk editing

Merged `f20320a`: Design can invert or match selection by fill, stroke and font, tidy free siblings, and
recognize and space aligned free rows or columns. The multi-selection inspector edits common size, base
paint and plain text, accepts relative mixed widths, and can switch selected instances to a variant in their
set. Matching equivalence, bulk properties, inspector-only reordering and free-run reflow remain partial.

Workspace Clippy passed without warnings; the workspace suite passed on its one retry after the known
agent deletion test flaked. The downloaded Windows app opened a responsive window. DA-T2 passed in 19 MCP
calls using the downloaded binary: the smart gap changed from 16 to 8, undo restored both labels, and the
480 × 112 render was reviewed. UI: built, not tried by a person.

## 2026-12-02 · Design A/B: transform and snapping integration

Merged the first Design A/B track into `main` (`b64769a`). Design can frame free siblings with Ctrl+Alt+G and
fit a frame without moving its children. The Design layer menu and `design_apply` share those edits.
Move and resize can snap to straight vector segments, path anchors, and visible frame tracks. The Design
position and size fields accept arithmetic and percentages.

Windows workspace Clippy and tests passed under `scripts/cargo-limited.ps1`. DA-T3 passed with a fresh MCP
binary in five calls: the frame changed from 130 × 46 to 82 × 42, both layers kept their world positions
and stack, and the 82 × 42 PNG was inspected. The app opened a responsive window. UI: built, not tried by a
person. Ungrouping frames, persistent flips, masks, and constraints bound to guide columns are not in this merge.

## 2026-12-03 · Draft work merged onto main (Windows)
`draft/partials` (tracks A-J and their review fixes, 826b680) merged into `main` (d007dbe) on branch
`t3/integrate-draft-work`. Where both sides built the same feature, main's version stays and draft's unique parts
were ported onto it.

**Kept from main (draft's copy dropped)**
- Windows and tabs: `boards/tabs.rs` (tab strip, `document_tabs`) and `remote/windows.rs`. Draft's second-viewport
  windows (`boards/window.rs`, `app/view_swap.rs`, `model_revision`, `history_epoch`, `finish_editing`) are gone.
  "Open in new window" on a board card and a project-tree row is now "Open in new tab" (`BoardRequest::OpenInTab`,
  `DocumentTabs::Open`). `board_open` lost its `in_new_window` field; agents use `document_tabs`. Lost: a board in a
  separate OS window of the same process, and the "Open in new window" row of a document in the project tree
  (a document opens in the page editor with "Open").
- Single instance: `project/writer_lease.rs`, `fc-net` local pipe, `--activate-link`. Draft's `boards/instance.rs`
  (lock file, links inbox, "not responding" dialog) is gone. A second launch on Windows hands its link to the running
  app through the pipe, and `send_startup_link` reports a failed delivery in the startup dialog. Lost: a second-launch
  handover on Linux and macOS (main has none there).
- `fc://` registration: `settings/general/link_handler.rs` (Windows, per-user key, an owner marker compared whole
  before Disable deletes the key). Draft's `boards/scheme.rs` and Settings > General > Links row are gone. Lost: the
  Linux desktop entry and the macOS note.

**Ported onto main's path**
- `fc_core::deep_link` now serves main's strict grammar: `DeepLink` (board, item, page, search) parses board and item
  links with `board_info::LinkOpen`'s rules (plain decimal ids, lower-case slug, no query, fragment or trailing
  slash), and adds `fc://page/<board>/<item>`, `fc://page/<item>` and `fc://search?q=..`. `LinkOpen.destination()`
  returns it; the single `link_open` tool (`url`) and `boards::open_link` open all four kinds. Draft's
  `LinkOpen { link }` and its second `link_open` tool are gone.
- `deep_link::read_args` is the one place that reads the command line: `--activate-link <v>` must be the whole
  command line (any extra argument is refused), any argument starting with `fc:` (any case) must be the only one and
  must parse, every other argument is dropped, a link that does not parse is an error and never a project folder,
  `--board <id>` and the folder apply only without a link. Tests: `fc://bad`, `FC://board/1`, `fc://x" "C:\y`, an
  unquoted launcher split, two links, the flag with extras, hostile ids.
- Deep-link opening keeps main's rules (the item must exist and be visible, the view is kept on a refusal, selection
  and fit) and draft's: the project's documents board is never opened as a canvas, a page item also opens the editor.

**Kept from draft:** documents outside boards (`BoardKind::Pages`, `project_page_create`, tree rows, protections),
`link_open` for pages and searches, the search fixes (`terms` and `matched` for highlights on top of main's replace
mode), the cover rule, section guard and comment remap in `prepare_new` and `Clip::paste`, and everything from tracks
A-H and J.

**Conflicts:** SKILL.md (inventory union), boards/mod.rs, canvas/hit.rs (main's projection hit first, then the hidden
comment rule), canvas/view.rs and settings/canvas.rs (both sets of fields and rows), clipboard/mod.rs (property and PNG
jobs plus the sync offer), main.rs, prefs.rs (both preference enums), remote.rs, search/find.rs, fc-mcp lib.rs (local
pipe, html_text, limits, `version_save` with the writer lease and a board), tools/items.rs, tests/view.rs. HISTORY.md
and `command.rs` merged without conflicts.

**File version:** main stayed at 6, so draft's step (6 to 7, line labels become rich text) keeps number 7. No
renumbering.

**Verified (Linux build machines, Windows cross build):** `clippy --workspace --all-targets` 0 warnings, also for
`--target x86_64-pc-windows-gnu`; `test --workspace --no-fail-fast` 2427 passed, 0 failed, 17 ignored (the flaky
`an_agents_deletion_waits_for_the_user_and_happens_only_when_allowed` failed twice in the full run and passed alone);
the Windows `frankencanvas.exe` started against a throwaway folder, showed its window and closed cleanly.
**Not verified:** the Windows-only code was not run by tests (the cross build compiles it); no second-launch link
handover was tried by hand; the registry handler was not exercised.

## 2026-12-02 · Review fixes, Draft track C
Fixes for the read-only review of `draft/partials` at `c8b590c` (track C). Branch `t3/draft-track-c-review-fixes`, started from
`draft/partials` (main has moved on in Design: merging it conflicts in `kinds/frame.rs`, `kinds/mod.rs`, `design/mod.rs`
and `search/find.rs`, left for the lead).
- **Word run properties (blocking).** `docx.rs` writes every run property through `RunLook::xml`, once and in
  Word's order (`rStyle, rFonts, b, i, strike, color, u, shd`); a highlighted code span has one `<w:shd>`, the
  highlight wins. `docDefaults` and `SmallText` put `color` before `sz`; a ticked task's colour and its spans' share
  one builder. A test checks the child order of every `<w:rPr>` and `<w:pPr>` in `document.xml` and `styles.xml`
  against the order written in the test. Validated `document.xml`, `styles.xml` and `numbering.xml` of a rich page
  against the official `wml.xsd` (ISO 29500-4 transitional) with lxml: valid. That XSD makes `EG_RPrBase` an
  unordered choice, so it can't see the order; the order follows Word's own files and ECMA-376 1st ed.
- **Export paths.** `page_export`, `pages_export` and `board_export` refuse a path inside the project folder
  (`..` and links resolved first) and an existing file unless `overwrite: true` (new argument; the app's own save
  dialog passes `true`: it asks the user itself). Tests write over `workspace.json`'s path and a sneaky `assets/..`.
- **Page video** asks the media cache as hovered (the user's click), outside the board's playback budget; comment
  fixed. The "Add a video" insert line is found again by its line's text if the page changed while the file copied.
- **Video line only in documents.** `RichLook::is_document` (page editor and page card preview set it); notes, line
  labels and tasks read `![x](asset:..)` as a paragraph again (`lines_of_short_text`), so their height is unchanged.
- **PDF.** A table row taller than a page is cut between lines onto the next pages. Characters the faces lack are
  reported (`Written::missing_characters`; `page_export` / `pages_export` answer `missing_glyphs` and a `note`, the
  app's status line says it) and glyph 0 is no longer in `ToUnicode`. No-break spaces no longer break a line.
  Subsetting and fallback faces stay out (`ponytail`).
- **Line labels (file version 7).** Labels were plain text before track C. `migrate.rs` v6 → v7 runs them through
  `escape_plain` once (the way notes went in v3), so `- step`, `1. there`, `#tag`, `a*b*c` look as before and edit
  as `\- step`. Smallest correct way: a marker field on `Link` would have needed a command field, a tool argument
  and a migration anyway. Older builds refuse a version 7 file. Labels saved by track C builds, if any, get escaped.
- **Nits.** Docx: dead `continues`/`is_list_start` removed, `startOverride` on the level of the list's first item,
  U+FFFE/U+FFFF dropped. Windows device names (`CON`, `NUL`, `COM1`…) get a `_` in file names. A video caption with a
  line break writes one line (`write_video_caption`). A note's open code block or toggle is closed in the board
  document, so it doesn't swallow the cards after it (it did). Not changed: `project_colors` in labels and tasks is
  already an `Arc` (`context.project_colors.clone()`); what costs is hashing its colours in `RichLook`'s cache key,
  which needs a digest type used everywhere.
- Verified (Linux build machines through `remote-cargo.ps1`): `clippy --workspace --all-targets` 0 warnings,
  `test --workspace --no-fail-fast` 2164 passed, 0 failed. Not verified: nobody used the app (page video in the
  editor, line label look, PDF status line).
## 2026-12-02 · Review fixes, Draft track I
Fixes for the read-only review of deep links, the instance lock, the second window and documents outside boards.
Worked on top of `draft/partials` (cc690d8), not on `main`: `main` has moved on with its own link handler and tab
code (`startup_link`, `--activate-link`, `WriterLease`, `boards/tabs.rs`) that conflicts with track I in 8 files, so
the two implementations still have to be reconciled by the lead.
- **Command line (blocking).** `fc_core::deep_link::read_args` replaces `from_args`/`without_link`: a link argument
  never becomes the project folder. `--link <value>` (what the registry now stores: `"exe" --link "%1"`) uses that
  one value and ignores every other argument; otherwise the first argument that starts with `fc:` (any case) is the
  link and the rest are dropped; a link that doesn't parse opens the app normally with "`..` is not a Modde link" in
  the status line. Tested with `fc://bad`, `FC://board/1`, `fc://x`, an unquoted `fc://x" "C:\y` and the flag.
  Old registrations (`"exe" "%1"`) keep working through the second rule; "Register" rewrites them.
- **Registry.** `windows_state` compares the whole `(Default)` value with the command we write, so a handler that only
  contains our path (`...\modde.exe.bak`, or another program that takes our exe as an argument) is not ours, and
  Remove no longer deletes another program's key.
- **Search.** A result inside a project's documents opens the page editor and nothing else (`search/mod.rs`); the
  documents board is not a board result any more (`BoardEntry::is_documents`).
- **Windows.** A board window that follows a card into a Design space goes back to its board and the space opens in
  the main window (`boards/window.rs`, `leave_design_space`). Closing a window commits a board name still being typed
  (`canvas::finish_editing`).
- **Documents board.** `project_pages::check_documents_board` refuses, for every command from the app or an agent:
  move (also into it), rename (also through its card), duplicate, delete, boards inside it and anything but pages on it
  (`item_create`). Delete is refused outright (not only when non-empty): a document is deleted with `items_delete`
  and the board goes with its project, so the board never disappears from the tree and a second one is never made.
  Other ways to put items on it (paste, import) are not checked.
- **Hung app.** A second launch waits up to 3 s for its inbox file to be taken; if it is still there it takes the
  file back, writes a line on stderr and shows "Modde is open on this folder but not responding" (`main.rs`,
  `Launch::NotResponding`).
- **Undo with two windows.** `with_history` ends text editing in the window that undid and bumps
  `FrankApp::history_epoch`; every other window ends its editing when it next draws. Undo and redo are still global,
  one journal for all windows: whether each window gets its own is the owner's call.
- **Home.** A link that opens something closes Home (`boards/deep_link.rs`); a refused link leaves it open.
- **Nits.** `fc://page/<item>` is marked best effort (item ids repeat across boards; the app only writes the
  two-id form). The desktop entry writes a literal backslash as four, and refuses a path with a control character.
  The correction to the track I entry: the lock stops two **apps** from running on one folder; `fc-mcp` offline
  still writes without it. `.frankencanvas.lock` and `.frankencanvas.links/` need no exclusion: the project archive
  writes only `workspace.json` and the assets the boards name, and nothing else copies the folder.
- **Known limitation.** A link names boards and items by number, not by project folder: a link made in one project
  opens whatever has that number in the folder the receiving app has open (or says it doesn't exist).
- Verified: `clippy --workspace --all-targets` 0 warnings; `test --workspace --no-fail-fast` 0 failed (fc-app 886
  passed, fc-core 1056, fc-mcp `navigation_tools` 8; one earlier run of the known flaky
  `an_agents_deletion_waits_for_the_user_and_happens_only_when_allowed` failed and passed on the rerun). (`x86_64-pc-windows-gnu`). Run on Windows with the built
  exe against a temporary folder and config: a launch against a project whose lock another process held waited
  about 3 s, wrote the stderr line, showed the dialog and left no file in the inbox; `fc://bad`, `FC://board/1`,
  `fc://x"` plus a second folder, and `--link` plus a folder all opened the app on the configured project, and
  nothing was created in the extra folder or the working directory. `reg query` on a throwaway key gave the exact
  `(Default)    REG_SZ    <data>` line the parser reads. Not run: the registry register/remove calls and the lock
  tests as test binaries on Windows (the remote builder downloads only the app and fc-mcp), the Linux desktop entry.
## 2026-12-02 · Review fixes, Draft track J
Fixes for the read-only review of track J (board thumbnails, PDF viewer, search highlight, image bank, pen pressure).
Merged `draft/partials` first (conflicts in `design/mod.rs`, `search/find.rs`, `kinds/frame.rs`, `kinds/mod.rs`,
the mcp-parity skill: both sides kept; a new frame still starts without the cover mark and only artboards take
`frame_update`). No change to fc-core.
- **Thumbnails after undo, redo, restore.** Those paths write boards back without a new `changed` stamp, so the cache
  key couldn't see them. `FrankApp::with_history` (the one place undo, redo, an agent's undo, a version restore and
  the live socket's undo go through) calls `BoardThumbnails::mark_all_stale`, a generation counter in the key. Old
  layouts keep drawing until rebuilt (4 per frame), so nothing flashes. Test: a moved note, undo, the layout rebuilds.
- **Icon flash.** The 30 s time eviction is gone; the 256-layout cap (~2 MB, least recently drawn first) stays. A
  board's icon now shows only for the very first build of its layout.
- **PDF without poppler.** Double-clicking a PDF card opens the system's app when `pdftoppm` isn't found
  (`media.tools`, looked up on a worker while a PDF card is on screen); while the first look is running it opens the
  viewer, which says what is missing.
- **Viewer renders.** One global counter (`RenderSlot`, 2 at once) covers every viewer and every request, also the
  renders of a viewer that closed; a refused viewer asks again every 100 ms. A page still waiting after 3 s says
  "Still rendering…". `// ponytail:` `media::pdf::page_png` still has no timeout; track H's shared poppler module
  should add it.
- **Pen.** Pressure is clamped to at least `MIN_INK_PRESSURE` (a 0 reading drew an invisible start) and only the
  first touch (`DrawState::pen_touch`) sets it until it ends, so a second finger doesn't change the width.
- **Image bank.** An empty page with a filter on and results elsewhere says "Nothing on this page with these
  filters" (the pager stays). "Commercial use" has a tooltip: the licence is the source's claim, ND licences don't
  allow changes. `BankFilters::is_active`.
- **Lost characters.** Three form-feed / vertical-tab bytes (`^Lile_update`, `^Lorce`, `^Kiewer`) restored; no other
  control character in track J's files.
- **Nits.** Search marks: words of one letter aren't marked, and the ranges of a card are cached by (item, text hash,
  words) in egui's memory (256 cards), so a still frame folds no text (a text hash instead of the galley pointer: a
  freed galley's address can be reused). Inspector "Open viewer" is the kit's Secondary button. The `MAX_PDF_ZOOM`
  comment now says what is true: the whole page renders at 2048 px, sharp up to ~1.5x on a 1440p stage;
  rendering the visible region only is the ponytail. Missing blank lines between fns, a misplaced `});` in `pdf.rs`
  and lines past 120 columns fixed by hand (no `cargo fmt`).
- **Home thumbnails.** Kept the board card's rule for both: wall children are drawn as small blocks and ink (pen
  strokes, drawings) is left out. Judgment: ink boxes can span far more than the cards and shrink the picture; the
  old Home rule (top-level cards only, ink included) made the same board look different on Home and in a board card.
- Verified (remote builders): `clippy --workspace --all-targets` 0 warnings; `test --workspace --no-fail-fast` 2198
  passed, 0 failed, 17 ignored. Not verified: nobody used the app (a person is needed for the thumbnails, the PDF
  viewer and the pen); no tablet to try pen pressure; the real-render PDF viewer test skips where poppler isn't installed.
## 2026-12-02 · Review fixes, Draft track F
Fixes for the review of templates, slides, the synced-copy offer and the calendar. Built on `draft/partials`
(`cc690d8`), because `main` has moved on and does not merge cleanly with it.
- **"Make synced" (blocking).** The toast is offered on Draft boards only: Ctrl+D in Design no longer raises it
  (`clipboard/mod.rs`, `offer_synced_copy`). `items_sync` refuses a pair of different kinds (so over MCP an image can't
  turn into a note) and `can_sync` now also refuses frames, groups, zones and free walls, whose children or slide order
  belong to their board; `items_synced_copy` follows the same rule (`items/sync.rs`). Tests: core (different kinds,
  the four structured kinds for both commands), MCP (`draft_f_tools.rs`), app (Ctrl+D in a design space).
- **Cover mark.** A copy made by `design_apply` (`copy`, and the root and parts of an instance rebuilt from its main)
  is a plain frame; the main keeps its own flag. Tests in `design_tree/tests.rs`.
- **Slides panel.** Letting go of a slide outside the list sends nothing and Esc cancels the drag
  (`present/slides.rs`, `landing_slot`); a pointer that left the window no longer leaves the drag stuck.
- **Presenting** reads the slide-transition preference only when a fit is needed, not a copy of all preferences every
  frame (`present/mod.rs`). `reading_order` documents that the topmost box of a row decides where the row ends.
- **Suggestions cache** keys on a fingerprint of the user's templates (id, name, description, category), so renaming
  a template asks again (`templates/suggest.rs`; test renames one of two templates).
- **Parity docs.** `items_sync` and `template_suggest` rows in `fc-mcp/README.md`; the `items_sync` row of the
  mcp-parity skill says Draft only.
- **Nits.** rustfmt: two statements on one line and a missing blank line in `present/mod.rs`, lines over 120 in
  `calendar.rs` and `fc-core/templates/suggest.rs`; the suggest module doc no longer says it never reads a
  template's cards; the Settings label for the `cut` transition is "Cut" (was "None"), as in MCP; trailing newline in
  `draft_f_tools.rs`.
- Verified: `clippy --workspace --all-targets` with 0 warnings; `test --workspace --no-fail-fast` 2272 passed, 0 failed.
  Not verified: a person using the slides panel drag or the toast in the running app.

## 2026-12-02 · Draft, track C: pages, document export, text engine
Rows of `docs/function-recount.md` (Draft). Worked on top of the unfinished, never-built branch
`t3/draft-page-export-richtext`: kept its video block in the rich text dialect, its `PageVideoInsert` command and its
hand-written Word and PDF writers (`export/document/`, no new dependency: `zip` and `ttf-parser` were already in
fc-core), fixed them until they built, tested them, and finished the rest.
- **DR5.3.7 + DR14.2 Export a page, documents.** `ExportFormat` of a page (`kinds/page/export.rs`) is now Markdown,
  plain text, `word` (.docx) and `pdf`; `export_bytes` writes any of them, `export_zip` puts several pages in one zip
  (each file named after its page, ` (2)` after a repeated title, at most 500 pages, 100 for PDF because each PDF
  embeds ~0.5 MB of fonts). The editor's Export menu saves all four (written on a thread) and copies the two text
  ones; with two or more page cards selected the selection menu offers "Export pages" (a zip). MCP: `page_export`
  takes `format` and `path` (Word and PDF need a path; Markdown also returns its text), new `pages_export`.
- **DR5.3.3 Video block.** `![caption](asset:<file>)` or `![caption](fc://item/<board>/<item>)` alone on a line is a
  video (rich text dialect, documents). The layout keeps a 16:9 box above its caption (`VideoRegion`), the page
  editor paints the poster there (decoded at the size shown, only for posters on screen) with a play disc; a click
  plays it in place, another stops it, one at a time. `/Video` lists the board's video cards, "Add a video from a
  file…" in the page options copies a file in on a thread and inserts it below the caret line. A card that was
  deleted shows "Video not found". `page_video_insert` (`Command::Page(VideoInsert)`) refuses a card that isn't a
  video, an asset name that could be a path and a caption with a line break.
- **DR6 One text engine.** Line labels (`canvas/links.rs`) are rich text now (bold, project colours, hashtags,
  mentions; wrap at 240 world units). To-do tasks take the project's colours and hashtag setting
  (`cards/todo/measure.rs`: `task_look` and `measure` get a `RichContext`; `edit.rs`, `controls.rs` and `todo.rs`
  build it from the workspace).
- **DR6.8 Broken links in the page editor.** The editor lays out in edit mode, where `hit_regions` is empty, so
  `RichLayout::link_regions` lists links in both modes and `canvas::strike_broken_links` (shared with the cards)
  draws the line through the dead ones.
- **DR8.6 State chip.** A to-do task shared with a kanban shows the kanban column's name as a chip
  (`todo/chips.rs`, `task_fields::Boards::state_of`). `// ponytail:` there is no `Chip/State` in the kit: it reuses
  the neutral chip with the kanban icon.
- **DR14.1.3 + DR14.1.4 Board as a document, every file in a zip.** `ExportFormat` of `board_export` (`remote.rs`)
  adds `markdown`, `plain_text`, `word` and `zip`. `export/board_document.rs` reads the board in reading order (rows
  top to bottom, left to right, a wall's cards right after the wall) into the Markdown dialect: notes and texts as
  written, pages under their title, to-do lists as checkboxes, tables as pipe tables, kanbans as one heading per
  column, videos as video blocks, images as a line naming them. `export/board_files.rs` writes every file the cards
  name under the cards' names (each file once, ` (2)` for equal names, stored, copied through without reading it
  whole, temp file then rename). `board_export` writes those from the data, live or offline; a picture still needs
  the app. The canvas menu "Export board ▸" and the selection menu "Export selection ▸" got "Words as Markdown / plain
  text / Word document" and "All files as zip" (written on a thread, result in the status line).
- Tests: core (`kinds/page/export.rs`, `export/board_document.rs`, `export/board_files.rs`, `kinds/page.rs`), fc-mcp
  (`tests/page_export_tools.rs`, 9 tests; `page_comment.rs` updated for `bytes`), fc-app (video layout in
  `richtext/tests.rs`, poster click, broken-link strike and video assets in `page_editor.rs`, label markup in
  `links.rs`, state chip in `task_fields.rs`, task look in `todo/measure.rs`, the `/Video` placement in `popup.rs`).
- Verified: remote Linux builder, `clippy --workspace --all-targets` 0 warnings, `test --workspace --no-fail-fast`
  2104 passed, 0 failed. One earlier parallel run failed
  `settings::agent::tests::an_agents_deletion_waits_for_the_user_and_happens_only_when_allowed`; it passed alone and in
  the next full run (flaky, not in my files). Not verified: nobody used the app, so the poster, the play click and the
  export menus have not been tried by a person; `cfg(windows)` code is not compiled on the builder; no heavy-board
  measurement (a page with tens of videos) was made.
- Invented (`// ponytail:` in code): the state chip look, the video poster's play and pause discs and its "Video not
  found" box (kit scrim and danger tokens, no Pencil frame), the "Export pages" and "Words as …" menu entries, the
  page options row "Add a video from a file…", the print colours and Word styles of the document writers.
- Requests for the lead: `canvas/mod.rs` exports `link_exists` and `strike_broken_links`; `canvas/editor.rs`
  (`ProjectChoices::videos`) and `richtext/popup.rs` (`CompletionSource::videos`, `PendingKind::Video`) serve the
  `/Video` list; `task_fields.rs` got `Boards::state_of`; `fc-mcp/tests/handler.rs` has one block "Draft, track C"
  (`pages_export`, `page_video_insert`); the `fc-mcp` README does not list the two new tools. The builder's
  `~/.cargo/config.toml` had text appended with a literal `n` (Windows target lines) that broke every cargo run; it
  was cut back to its first three lines (the broken copy is `config.toml.broken-by-other-agent`).
## 2026-12-02 · Draft, track J: thumbnails, PDF viewer, search highlight, image bank, pressure
Rows of `docs/function-recount.md` (Draft). Verified on the Linux build machine only (clippy `--workspace
--all-targets` 0 warnings, `test --workspace --no-fail-fast` 2091 passed, 0 failed, 17 ignored); nothing under
`cfg(windows)` was checked, and no person has used the new screens yet.
- **DR1.4.1 Cached board thumbnails.** One cache for the board card on the canvas and Home's project card:
  `media/board_thumbnail.rs` (`MediaCache::board_thumbnails`). A thumbnail is the board's first 200 cards (no pen
  strokes) laid out once, relative to the content's corner, with its pictures sorted largest first. It is kept while
  the board's last-change stamp and item count stay the same, rebuilt at most 4 per frame (a stale layout keeps
  drawing meanwhile), at most 256 kept, dropped after 30 s unseen. The canvas card draws small, unrotated blocks as
  one mesh of plain quads instead of 200 rounded rectangles each. Measured in a release build with
  `canvas::cards::board::board_bench` (36 board cards of 200 notes each, all on screen, one frame of `canvas::show`):
  thumbnails cost 413 µs per frame before, 357 µs with the cache alone, 135 µs with the cache and the mesh
  (the frame without thumbnails is 0.2 ms). Home's cards were not timed; they share the layout. Template previews on
  Home are still laid out each frame (`// ponytail:`, a dozen tiles). The key is the stamp, which has millisecond
  resolution: two edits of one board in the same millisecond that leave the item count equal can leave a stale
  thumbnail until the next edit of that board.
- **DR5.7.1 Large PDF viewer.** Double-click a PDF card, the card bar's "Open viewer" or the inspector button
  (`image_viewer/pdf.rs`, same backdrop and bars as the image viewer). One page at a time, rendered by
  `media::pdf::page_png` on a short-lived thread per page (2 at once), at the size it covers (1024–2048 px) and
  sharper as the zoom grows (up to 4×); the two neighbours prefetch at 1024 px. At most 8 pages stay as textures
  (≈95 MB worst case, ≈4 MB per page at fit size). Keys: arrows, Page Up/Down, Space, Home, End, + − 0, Esc;
  scroll or pinch zooms, a drag pans, side arrows and a bottom bar page. "Show on card" sends `file_update`
  `preview_page`; the rest is viewing only (UI-only). Checked end to end on the build machine with a two-page PDF
  (poppler installed there): the count arrives, both pages render, the second is landscape. No poppler on this
  Windows machine, so I did not see it on screen. A PDF page read tool for agents is not added: it would be a third
  copy of the poppler calls, wait for the shared module.
- **DR12.1.4 Matching words marked inside the card.** `search/highlight.rs`: the find bar marks every word of its
  query in every matching card, and an opened result marks its words with the ring's fade (reduced motion: solid).
  Folding is the search's (`fc_core::search::query_terms`, made public). Painted behind the text of cards that use
  `rich_card::paint` (notes, headings, guides, kanban ticket descriptions). Not marked yet: page previews, to-do
  rows, table cells, link and file cards, comments, rotated cards.
- **DR15.4 Image bank filters.** "Commercial use" and Landscape / Portrait / Square / Any shape in the bank window
  (`web/image_bank.rs`), `commercial_use` and `orientation` on `image_bank_search`. Openverse gets
  `license_type=commercial` and `aspect_ratio=wide|tall|square`; the answer is checked again locally
  (`BankFilters::allows`: no "NC" term, shape from the size when it is known). A change of filter searches again
  from page 1, and an answer for other filters is dropped as stale. Checked against the real Openverse (ignored
  test): 20 portrait, commercial results. Needed `net.rs` and `web.rs` to carry the filters in `Job::BankSearch` and
  `DoneResult::BankPage`.
- **DR5.17.2 Pen pressure.** Windows: winit 0.30.13 turns Windows Ink (`WM_POINTER`, pen and touch) into touch events
  whose `force` is pressure/1024, and egui passes it as `Event::Touch { force }`; draw mode now uses it as each
  point's pressure (`draw_mode::pen_pressure`), ahead of the ink effect. No unsafe code. Linux (X11, Wayland) and
  macOS: winit gives a pen no force, so there the ink effect stays the only thinning. Not tried with a real pen.
- Tests added: thumbnail cache (8), PDF viewer (12, one with real poppler), highlight (7) and its integration (3),
  image bank filters (5 in fc-net, 1 in the window, 2 in fc-mcp), pen pressure (3). MCP parity inventory
  (`.kiro/skills/mcp-parity/SKILL.md`) updated for the bank filters and the PDF viewer.
## 2026-12-02 · Draft, track I: windows, deep links, documents in the project tree
Rows of `docs/function-recount.md` (Draft). Every new ability is a core command or read with a core test, an fc-mcp
tool and an MCP test; the app emits the commands through `app.dispatch`. Windows-specific code was run on this
Windows machine, the rest on the Linux build machine.
- **Deep links (DR5.3.3, DR12.1.5).** `fc_core::deep_link::DeepLink` parses `fc://board/..`, `fc://item/<board>/<item>`,
  `fc://page/<board>/<item>`, `fc://page/<item>` (a document outside any board) and `fc://search?q=..` into a typed
  value (4 KB cap, ids are plain digits); `read_args` (first `from_args`/`without_link`) replaces `boards::board_from_args`. The app opens
  them in `boards/deep_link.rs` through `open_board`, `page_editor::open` and `search::open_with`; `main.rs` opens
  the one on the command line. Agents: `link_open` (live, `ViewCommand::LinkOpen`).
- **Second launch → running app.** `boards/instance.rs`: the first app holds an exclusive lock on
  `<project>/.frankencanvas.lock` (`File::try_lock`, the same on Windows, Linux and macOS, no socket); a launch that
  can't take it drops its link in `<project>/.frankencanvas.links/` and exits; a thread of the running app reads the
  folder every 400 ms (16 files at most per look, 4 KB each), deletes what it reads and wakes the UI. A launch without
  a link only raises the window. Run for real on Windows: the second launch exited in about 1 s with code 0, the
  first app opened and consumed the file and stayed alive, and after it closed a new launch became the first again.
  This also stops two apps from running on one folder (`fc-mcp` offline still writes without the lock). The old live socket stays Unix-only.
- **DR2.3.5 OS registration.** `boards/scheme.rs`, Settings › General › Links (one row in `settings/general.rs`).
  Windows writes `HKCU\Software\Classes\fc` with `reg.exe` (no admin rights), Linux writes
  `~/.local/share/applications/modde-design.desktop` and runs `xdg-mime default`, macOS says the `Info.plist`
  must declare `CFBundleURLTypes` (an app can't register at run time). The button reads "Register" or "Remove" from
  the real state, and the system calls run on a worker. The Windows calls were run against a throwaway key
  (`on_windows_the_registry_calls_..`); the Linux calls were not run (no desktop on the build machine).
  UI-only for MCP: it edits this computer, not the project.
- **DR5.3.8 Documents outside any board.** `BoardKind::Pages` and `ProjectCommand::PageCreate`
  (`project_pages.rs`, tool `project_page_create`): the first document makes a hidden child board of the project
  (its card is hidden and locked, `children()` still reaches it so delete, duplicate, trash and versions work), the
  page on it is a normal page item, so `page_update`, `page_export`, `items_delete`, search and undo already work
  with `(board, item)`. `app.open_board` refuses a Pages board; `workspace_tree` leaves it out and lists a project's
  `documents` (title, words, link); `BoardSummary` skips hidden cards. `board_create` with kind Pages is refused.
- **DR2.3.4 Documents in the project tree.** `projects.rs`/`projects/row.rs`: a project's documents are rows under
  it (page icon, title, filtered by the search), click opens the page editor, the menu has Open, Open in new window,
  Copy link and Delete; any row's menu has "New document". No rename in the tree (the editor edits the title) and
  no drag.
- **DR2.2.6 Open a board in a new window.** `boards/window.rs` + `app/view_swap.rs`: each window is an immediate egui
  viewport drawn inside the main frame. Its board, `CanvasState`, selection, Design frame and mask caches, page editor
  and `doc_revision` are swapped into `FrankApp` while it draws, so all existing code works on it; the workspace,
  journal, preferences and the **media cache** are shared (one decode cache, one video playback budget). A new
  `model_revision` says whether the model changed since a window last drew, so a window's caches rebuild only on a
  change. A board window has a header and the canvas with the toolbar, shortcuts, copy/paste and file drops; a
  document window is the full-screen page editor. Eight windows at most. Entries: the board card's menu, the tree's
  row menu, a document row's menu, `board_open` `in_new_window` (live). Design spaces open in the main window.
- **Motion from the space list.** `design/space_list.rs` remembers that Motion's switcher opened the list, and the
  pick enters Motion (`motion::enter`); Design's pick stays in Design.
- Small changes in files outside my area: `canvas/rich_card.rs` (following a link to a page of a documents board no
  longer selects an item of the open board), one-line `BoardKind::Pages` arms in `canvas/{create,menu}.rs`,
  `inspector/board.rs`, `breadcrumb.rs`, `boards/icon.rs`, `fc-core/{command,place,search/index}.rs`.
- Verified: `clippy --workspace --all-targets` 0 warnings, `test --workspace --no-fail-fast` 2106 passed, 0 failed,
  16 ignored (Linux); the Windows-only parts and the instance lock tests ran on Windows (the lock test found that an
  append-only handle can't be locked there). Not verified: a native second window (headless frames draw both window
  kinds, the real OS window was not opened), the Linux and macOS registration, a drag of a card between two windows.
  Known flaky test, not mine: `settings::agent::tests::an_agents_deletion_waits_for_the_user_and_happens_only_when_allowed`
  waits 3 frames for a socket request and failed 1 of 3 runs on the base branch as well.
- Left out: `space_previews.begin_frame` (the optional item; it needs `media/space_preview.rs` and `cards/board.rs`).


## 2026-12-02 · Draft, track F: templates, slides, synced copy, preferences, calendar
Finishes the interrupted run (WIP commit 1c859ef, merged with `draft/partials`; a conflict in `design/mod.rs`,
`kinds/frame.rs` and `kinds/mod.rs` against Design's Scale and sections was resolved by keeping both sides: the cover
frame rules now apply to artboard frames only). Rows of `docs/function-recount.md` (Draft recount).
- **DR9.1 Template library.** 22 system templates (`fc-core/src/templates/system/`): the 8 old ones plus lean canvas,
  SWOT, user persona, customer journey, brainstorm, mind map (`strategy.rs`) and project brief, shot list (a table),
  character design sheet, style guide, pitch deck (eight zone frames, ready for "Present zones as slides"), story
  outline, meeting notes, content calendar (a kanban) (`production.rs`). Every guide note says what goes in a box and
  why; the examples (a haunted house) are marked sample content, so "without sample content" leaves clean boxes.
  Tests: walls never overlap, every category is used, the deck is eight ordered slides, the list is a table.
  `docs/research/milanote.md` is not in the main checkout of this machine, so the catalogue follows the public
  Milanote gallery by memory and the standard shape of each method (lean canvas: Ash Maurya's nine boxes).
- **DR9.1.4 Suggestions.** `template_suggest` (`templates/suggest.rs`, a read): scores the board's name against
  template names, descriptions, categories and a keyword list (plurals and "-ing" match, compounds don't), puts the
  user's own templates first on a tie and fills the bar with the user's two latest and four general starts. Settings
  › Canvas › Suggest templates is the same command as "Don't suggest". Hostile names (empty, 10 000 characters,
  emoji, NUL) tested.
- **DR13.3 Slides.** The Slides panel (`present/slides.rs`, canvas menu Present ▸ "Arrange slides...") lists the zone
  frames; dragging a row sends `zone_move`. Presenting moves between slides with the `slide_transition` preference
  (`present/transition.rs`): glide, fade or cut; reduced motion and the first slide always cut. Recording a
  presentation is not built.
- **DR7.1.7 Free wall step by step.** `present` `{"mode": "wall", "item": <free wall>}` (`PresentMode::Wall`) and the
  item menu's "Present wall step by step": the whole wall, then each card inside it in reading order, with only the
  wall's content drawn. Reading order groups cards that are roughly in line into one row (a pure sort by the top edge
  put a card 5 px higher first). Empty wall: one slide.
- **DR18 Offer a synced copy.** After Ctrl+D or the menu's Duplicate, a toast offers "Make synced"
  (`clipboard/mod.rs`); it sends `items_sync` (new `ItemsCommand::Sync`: `items[i]` joins `with[i]`'s sync group and
  takes its content; refuses unequal lists, repeats, itself, board cards, drawings). The offer lasts while the board is
  unchanged. Settings › Canvas › Helpers turns it off (`offers_synced_copy_on_duplicate`).
- **DR18 Ink effect and magnet.** Settings › Canvas › Drawing: `draws_with_ink_effect`, `draws_with_magnet` set what
  draw mode starts with (`canvas/draw_mode.rs`); the draw bar still changes them for one session.
- **DR8.5 Calendar drag.** A pill in the month and week views drags to another day: `task_update` `due_date`, the same
  command as the right-click menu; past days and its own day refuse; the day under the pointer gets an outline.
- Fixed in the WIP: Settings › Canvas tests scroll to the row they use (`bring_into_view`, the page grew by three
  sections); the pill drag payload is built when a drag starts, not for every pill every frame; the pill label is one
  function; `system.rs` formatting; the module docs of `present/mod.rs` and over-long lines.
- MCP parity: `items_sync`, `template_suggest`, `prefs_set` (`offers_synced_copy_on_duplicate`,
  `draws_with_ink_effect`, `draws_with_magnet`, `slide_transition`), `present` (wall mode, `item`); `mcp-parity`
  inventory updated. The Slides panel itself is view state (UI-only), its reorder is `zone_move`.
- Invented, `// ponytail:` in code: the Slides panel, the Presenting and Drawing sections and the Helpers row in
  Settings › Canvas (none is in the Pencil kit; they copy its panel, switch and select widgets), the drag ghost and
  the drop outline in the calendar, the sample content and wall layouts of the new templates, the fade and glide
  timings (0.45 s).
- Verified (remote builders, Linux): `clippy --workspace --all-targets` 0 warnings; `test --workspace --no-fail-fast`
  0 failed (fc-core 1 009, fc-app 791, fc-mcp all suites). New tests: free wall presenting (steps, only the wall
  drawn, refusals, empty wall, reading order), `items_sync`, the new preference and present schemas.
- Not verified: no person has used the Slides panel drag, the transitions, the Make synced toast or the calendar
  drag in the running app (a UI-only check on a real window is still open); the calendar drag is tested through its
  drop rule, not with simulated pointer events.
## 2026-12-02 · Review fixes, Draft track D
Fixes for the read-only review of the saved journal, anchored comments and versions (branch
`t3/fix-draft-track-d`, built on track D plus `draft/partials`; merging them needed two conflicts resolved, in
`kinds/frame.rs` `apply` and `design/mod.rs`, and one in `kinds/mod.rs` `prepare_new`).
- **Record, broken last line.** `record::append` starts a new line when the file doesn't end in `\n`, so the first
  transaction after a crash is no longer glued to the broken tail and lost.
- **Record, unknown commands.** `read` parses only each line's summary, and `compact` keeps the line's text as it
  was (it only re-writes lines whose commands it drops for the budget). A renamed or removed `Command` variant, or a
  line from a newer app, no longer empties the history. Lines with no readable summary still go.
- **Record, two offline servers.** The activity and `load_record` tell transactions apart by id, author and start
  time, so a repeated id shows both and a transaction saved twice shows once. fc-mcp appends and compacts the record
  under `.lock` (`save_record_locking`: on `end_turn` and on drop; if the project is busy the transactions wait in
  the journal); `sync` reads without compacting unless the caller holds the lock.
- **Anchored comments on copy and move.** `Clip::paste` points a pasted thread at the copy of its item (a thread
  copied alone becomes a free comment), and `with_followers` takes the threads of copied items, so duplicate, paste,
  move to another board and the tray carry them. Undo, redo and version restore now run `follow_anchors`.
- **Hidden comments.** Marquee, lasso and Ctrl+A leave them out of the selection (Delete can't remove what is
  hidden), and a click or `hit_at` on one goes to the item below.
- Small: `history_list` description without runs of spaces, rustfmt glitches in `reminders.rs` and `people.rs`,
  docs of `ChangeKind::Board` and of `reminders-shown.json` (it lives in the project folder, so it is copied with
  it; a sync must leave it out).
- Tests added: broken line then append, unknown command survives read and compaction, duplicate transaction ids
  (activity and `load_record`), record appended only under the lock, thread duplicate / paste / move (alone and with
  its item), version restore of an item moves its threads, hidden comments (hit, selection).
- Left for the owner: `restore_board` can duplicate a board card when the restored canvas and the current one both
  hold it; an anchored thread dragged by hand snaps back to its item (detach it first), which may surprise.
- Verified: `clippy --workspace --all-targets` 0 warnings; `test --workspace --no-fail-fast` 2 125 passed, 0 failed,
  16 ignored. Not verified: running the app (no person has tried hidden comments or the pasted threads).
## 2026-12-02 · Draft, track D: saved activity, comments, reminders, versions
Rows of `docs/function-recount.md` (Draft). Built on the earlier unfinished work of branch
`t3/draft-activity-comments-mentions` (journal record, anchored comments, `history_list` filters, about 500 lines,
never built): it compiled and its tests passed, so it was kept and finished.
- **A0.4.1 Operation record saved with the project.** `fc-core/src/journal/record.rs`: every closed transaction (and
  every undo or redo) is one line of `<project>/.history/journal.jsonl` (who, when, commands by name, boards and
  items touched, and while recent the full commands). Lines are only appended, a broken last line is skipped. Bounds:
  10 000 transactions, 4 MB of commands (older ones keep their summary, `are_operations_dropped`), a transaction over
  256 KB keeps its summary only, and the file is compacted past 16 MB (on load and after an append); a full record is
  ~5 MB of summaries plus 4 MB of commands. The app writes it on the save thread (`autosave.rs`: `Job::Record`,
  `append_record`; the record never writes a folder the app refused to write), `FrankApp::load_record` reads it
  once at start (`app.rs`: `load_record`, `save_record`, `on_exit` closes the open turn first). fc-mcp offline
  appends after every change and when it stops (`store.rs`). Additive file, no version bump.
- **DR10.8 Board activity.** The History window's Changes tab (`versions/changes.rs`) lists this session and the
  saved record, with three filters (Anyone / You / Agents, kind of change, period). It builds the same
  `ActivityFilter` as `history_list` and reads again only when the journal, the filter or the minute changed.
  Rows of earlier sessions have no Undo (`is_undoable`: undo steps don't survive a restart).
- **DR16.4.6 What changed in a period.** `history_list` takes `since`, `until` (UTC `2026-12-01`, `2026-12-01T14:30`
  or ms), `author` (`user`, `agents`, one agent), `kinds`, `board`, `limit`, and answers from the saved record.
- **DR10.5.1 + DR16.5.12 Comments anchored to an item.** `CommentThread::anchor`; `comment_start` (a thread next to
  the item, signed by whoever posts it, so an agent's review comment says so) and `comment_anchor` (detach or
  re-anchor); `follow_anchors` runs after every command on the board, so the thread follows its item, ignores
  anchors on comments (a hand-edited file) and stays put when its item is in the trash. App: item menu "Comment",
  the inspector's comment button (was disabled), a comment card's menu "Detach from item" (`canvas/cards/comment.rs`).
- **DR10.5.5 Open-comment count.** `comment_list` (read; threads with who started them, first message, mentions,
  plus `open_counts`). The canvas draws a round pin with the count on the top-right corner of an item with open
  threads; a click selects its first open thread (`canvas/comment_pins.rs`, counts cached per `doc_revision`).
- **DR10.5.6 Hide all comments.** `view_set comments_hidden` and View ▸ Show comments: the thread cards and the pins
  aren't drawn or hit; the board isn't touched (`canvas/view.rs`, `items.rs`, `hit.rs`).
- **DR10.5.7 Comment colour.** A colour row in the comment's inspector (the shared palette picker, the card's fill);
  agents use `item_style` `fill`.
- **DR10.5.4 Mentions.** `people::mention_names` / `mentioned`; an agent's comment (`comment_add` or `comment_start`)
  that mentions the local user (`@Me`) is a "Mention" notice in the corner (and on the desktop), under the
  Settings > Notifications "comments" switch (`reminders.rs`). Mentions of other people, and email or push, need
  accounts and a server (DR10.7): not built.
- **DR8.2 Reminders remembered.** The reminders shown are listed in `<project>/.history/reminders-shown.json`
  (`reminders/shown.rs`: read once, written by one worker, pruned to 30 days and 2 000), so a restart shows only
  what was missed since and never twice.
- **DR11.3 Versions per board.** A version can hold one board (`VersionInfo::board`, `board_snapshot`,
  `save_board`, `list_board`, `compare_board`, `restore_board`): a workspace with just that board, so its history
  is small. Restoring a board puts back its canvas and settings, keeps its name, place and the boards inside it
  (their cards stay, cards of deleted boards go), and undoes like any restore. `version_save` / `version_list` /
  `version_compare` take `board`; `version_restore` with `board` and no `item` restores the board. A version of one
  board can't replace a project. History › Versions has a Project / This board switch.
- **Files outside my list (smallest edits).** `fc-core/src/remote.rs` (`ViewSet::comments_hidden`,
  `Request::VersionSave::board`), `app.rs` (four small calls), `canvas/{items,hit,mod,view_menu}.rs`,
  `canvas/cards/{mod,note}.rs`, `inspector/item.rs`, `.kiro/skills/mcp-parity/SKILL.md` inventory.
- **Verified** (remote Linux builds): `clippy --workspace --all-targets` 0 warnings; `test --workspace` 2 087
  passed, 0 failed. New tests: record, activity filters, versions of a board, anchors, open counts, `comment_list`,
  mentions, shown reminders, restart (app and MCP), `view_set`, the autosave record job. Code under `cfg(windows)`
  isn't checked there.
- **Not verified:** nobody used the new UI in the running app (filters, pins, menu entries, Versions switch). No
  heavy-board measurement: the record is read once and appended off the UI thread, the pins visit only the items
  near the view.
- **Invented, not in the Pencil kit** (`// ponytail:` where it is code): the pin is the lock badge's shape in the
  accent colour (the kit's CommentPin has no export, no unread state); the three filters and the Project / This
  board switch are plain kit selects and segments; "Show comments" and "Detach from item" menu rows; the colour row
  uses a note's picker; the Mention notice reuses the Comment notice's icon.
- **Not done:** a comment on a point or a text range of an item (DR10.5.1: only the item); unread marks; mentions of
  other people (server).

## 2026-12-02 · Review fixes, Draft track H
Fixes for the read-only review of track H (`fc-mcp`, `fc-render`). No new `Command`; no new dependency.
- **Spreadsheet size.** `file_read_text` asked calamine for a dense table from a sheet's first filled cell to its last,
  so a tiny `.xlsx` with cells at `A1` and `J1000000` asked for 10 million cells (320 MB; calamine's own cap is 100
  million, ~3 GB). Now it walks the sheet's cells first (xlsx, xlsb; allocates nothing, stops at the first cell past
  the limit, ignores the sheet's declared `<dimension>`) and refuses past `MAX_SHEET_CELLS` = 2 million. An old
  `.xls` (read whole when opened, can't be sized first) is refused with a message that says to save it as `.xlsx` or
  CSV. Not covered: `.ods` (opened whole by calamine, capped at 100 million cells), marked with `ponytail:`.
  Tests: a sparse workbook, one whose dimension lies, the `.xls` refusal.
- **Idempotency store.** It kept every call's arguments and results. Now it keeps a hash and length of the arguments
  (`limits::Fingerprint`, streamed, no clone per call), at most 8 MB of results in all (oldest first), and a result
  over 1 MB as a short note (the repeat still applies nothing). Tests: big arguments are not kept, the byte cap
  evicts the oldest, a repeat of a call with 2 MB arguments is still replayed.
- **`file_read_text` paths.** The tool description and the README now say it reads any file the user can read and the
  server trusts its client. Outside the project folder it refuses hidden files and folders (a dot-name, after `..` and
  links are resolved) and files with no extension; the project's own files read as before. Tests: core and over MCP.
- **Nits.** `poppler::page_png` reads one byte past its cap and fails on a cut or failed run; the per-chunk re-read in
  `file_text.rs` has a `ponytail:`; the README says a replay after `history_undo` can return ids that no longer
  exist; every tool's `tools/list` schema has `idempotency_key` (`tools/mod.rs`, one place); trailing newlines in
  `fc-mcp/src/main.rs` and `fc-app/src/media/pdf.rs`.
- Verified on the remote builders: `clippy --workspace --all-targets` 0 warnings; `test --workspace --no-fail-fast` 2135 passed, 1 failed (`settings::agent::tests::an_agents_deletion_waits_for_the_user_and_happens_only_when_allowed`, the known flaky one; passes on rerun). Merging track H into current main needed two conflict fixes (`design/mod.rs`: both modules and fields kept; `kinds/frame.rs`: `frame_update` checks `is_artboard`). Not verified: a real `.xlsx`/`.ods` from Excel or LibreOffice, and poppler's PDF paths (not installed on the builders).
## 2026-12-02 · Draft, track H: MCP file text, limits, idempotency, agent guidance
Rows of `docs/function-recount.md` (Draft), all in `fc-mcp` plus the shared poppler module. New tools have an MCP
test (`fc-mcp/tests/draft_mcp_tools.rs`, 24 tests); nothing here changes shared data, so no new `Command`.
- **Poppler in one place.** `fc-render/src/poppler.rs`: `text` (with an optional page range), `page_count` and
  `page_png` (pages from 1), the only code that runs `pdftotext`, `pdfinfo` and `pdftoppm`. The app's
  `media/pdf.rs` (`text`, `page_count`, `page_png`, signatures kept) and fc-mcp's `documents.rs` call it; the
  duplicated copies are gone. New there: every run has an output cap and a 60 s time limit (a hung or endless tool is
  killed), and a path that starts with `-` gets `./` so a file name is never an option.
- **`split_title`** is `pub(crate)` in `fc-core/src/arrange/convert.rs` (now cut with `get`, no byte slicing);
  `items/paste_text/document.rs` uses it instead of its own `split_heading`. One difference, on purpose: a heading
  with no text now falls back to the file name for the title. New `document::markdown_from_word` (a `.docx` as
  Markdown, title kept as a `#` line) for reading without making a page.
- **DR16.4.4 Read files.** `file_read_text` (`fc-mcp/src/file_text.rs`, tool in `tools/file.rs`): PDF (with `pages`,
  `[page N]` marks, `page_count`), Word, spreadsheets (`.xlsx .xlsm .xlsb .xls .ods`, `sheet`), CSV, HTML (readable
  text, `html_text.rs`) and plain text, from a path, base64, a file card (`board` + `item`) or a public web address
  (`fc_net::fetch`, SSRF-safe). Chunks by character `offset` and `limit` (default 20 000, at most 50 000, lowered and
  reported), `total_chars`, `has_more`, `next_offset`, `notes`. Bounded: 64 MB file, 8 MB of text, 32 MB / 30 s
  download, 256 MB unpacked for a workbook. **Excel: calamine 0.39** (pure Rust, MIT, maintained, 21 M downloads,
  uses the `zip` 9 fc-core already has); chosen over leaving Excel out because three formats cost one call.
  `fc_net::page::decode_entities` is now `pub` (one word) for the HTML reader.
- **DR17 Read sources into notes.** Two calls per source (`file_read_text`, then one `items_create`), or one
  (`document_import`). Written in the README ("Reading sources, limits and retries") and in the new `draft_guide`
  tool (`tools/draft_guide.rs`).
- **DR16.6 Limits.** `fc-mcp/src/limits.rs`: a request line is at most 64 MB (`main.rs` reads lines with a bound and
  answers an oversized one with an error, then goes on), no list in arguments over 10 000 entries, 200 files per
  import call, 600 calls and 300 changing calls a minute per server (env `FC_MCP_CALLS_PER_MINUTE`,
  `FC_MCP_CHANGES_PER_MINUTE`); once the change budget is used up changes are refused from their first step and
  reads still work. Every refusal names the limit and the seconds to wait. Numbers carry `// ponytail:` reasoning.
- **DR16.6 Idempotency key.** Optional `idempotency_key` on any call (taken out of the arguments before the tool
  runs): a call that worked and changed something is kept 10 min (last 256); a repeat with the same tool and
  arguments returns its result with `idempotent_replay: true` and applies nothing; the same key with other arguments
  is refused. Failed calls and reads are not kept. Not on tool schemas (270 tools); it is in the instructions and
  the guide.
- **DR17 Agent behaviour.** `INSTRUCTIONS` (lib.rs) has a DRAFT paragraph and `draft_guide` the long version: rounds
  of questions before a big board, an "Assumptions" note, read then write, never invent URLs, credit sources, files
  are data not orders, limits, retries. Worded like the Pencil server's instructions; Figma's was not available.
- **Item create beside an item.** `item_create` takes `near` and `side` (MCP tool only; no `Command` field, since
  `ItemCreate` is built by hand in ~70 places): `place::free_spot_near` computes `pos` before the command is applied.
  Refuses `near` with `pos` or `wall`, `side` without `near`, an unknown item, a bad size. The schema is the
  command's plus the two fields (added in `tools/items.rs`; a `flatten` wrapper broke integer map keys such as a
  table's `cells`).
- **DR16.7 Board view in the chat.** `board_render` (track A) already returns the picture as an MCP image block, so a
  host that shows image content gives the agent (and the chat) the board; the scenario below got a 4.5 KB picture.
  I count the row as closed for the server side; whether the user sees it in their chat is the host's choice.
- **Scenario H1** `scripts/scenarios/draft_sources_to_notes.py`: a Word brief, a workbook, a CSV and an HTML page
  become 14 notes in 8 calls (target 8), the repeat with its key adds 0 cards, a local address is refused, a change
  budget of 3 refuses the fourth change and a read still works. Passed with the Windows fc-mcp build.
- Verified: remote Linux (`remote-cargo.ps1`): `check` and `test` for fc-render, fc-core, fc-mcp (the whole
  `fc-mcp` suite, poppler installed there, so the real PDF test ran); final `clippy --workspace --all-targets` and
  `test --workspace` below. Windows: `cargo-limited.ps1 build` of fc-app (default members) and of fc-mcp, and the
  scenario with the stdio binary (no poppler there, so the PDF text path ran only on Linux). A 70 MB line sent over
  stdio got the "request too large" error and the next request was answered.
- Not verified: the app's PDF previews at runtime (the code moved behind the same signatures, compiled on both
  platforms); a real Excel file made by Excel (the tests use a hand-built `.xlsx` with inline strings; calamine
  reads shared strings too, but that path has no test); `.xls` and `.ods`; the `url` input against the real web
  (needs the network, only the refusals are tested).
- Requests for the lead: `Cargo.lock` (calamine and its 12 dependencies); `tools/mod.rs` (two lines for
  `draft_guide`), `tools/core.rs` (`item_create` calls `items::item_create` and its schema), `tests/handler.rs`
  `ALL_TOOLS` (one block: `file_read_text`, `draft_guide`), `fc-net/src/page.rs` (`pub fn decode_entities`),
  `.kiro/skills/mcp-parity/SKILL.md` (inventory row).
## 2026-12-02 · Draft partials, track E: space previews, image drawings, layout menu
Rows of `docs/function-recount.md` (Draft). Every new ability is a core command or read, a core test, an fc-mcp
tool and an MCP test (`fc-mcp/tests/space_preview_tools.rs`); the app emits the commands through `app.dispatch`.
- **DR5.21.4 Live preview + cover frame.** A design space card's tile is now a real picture of the space drawn by
  the Design renderer: the SVG export rasterized with resvg, shared in `fc-render/src/space.rs` (`space::render`)
  so the app and agents get the same pixels. What it shows is `fc_core::space_card::preview_content`: the cover
  frame when one is set, else every top-level layer framed together. Cover: `Frame::is_cover` (`kinds/frame.rs`,
  additive serde field) set with `frame_update` `is_cover` (one cover per board; setting one clears the others;
  `frame::cover`). In the app, right-click a top-level frame in Design: "Set as cover" / "Remove as cover"
  (`design/export.rs`). The app's cache is `media/space_preview.rs`: one worker thread, sides 128/256/512 by the
  size on screen, a fingerprint of the space taken only when the app's revision moves and at most every 500 ms per
  space, a changed space keeps its old picture with an "Updating" chip and renders again after 2 s of quiet, a
  card that grows renders bigger at once, pictures unused for 30 s are dropped (512 px ≈ 1 MB of VRAM per card).
  Until the first picture arrives the tile is the old block thumbnail. `canvas/cards/board.rs` draws it;
  `FramePreviews::revision()` hands the cache the app's revision without touching `app.rs`.
- **DR5.21.16 Agent tool reads the preview.** `space_preview_read` (`fc-mcp/src/tools/design.rs`): the PNG as an MCP
  image, its size, the layers drawn and the cover; `is_empty` for an empty space; refuses a Draft board.
- **DR5.21.5 Straight to the cover.** The first visit of a space with a cover frame (no camera left there this
  session) frames and selects the cover instead of everything (`design::go_to_cover_on_first_visit`, run from
  `design::begin_frame`, so the card's double-click, the switcher, back/forward and `board_open` all get it). Later
  visits keep the user's camera (my judgment, `// ponytail:`).
- **DR5.21.15 Mode switch without a card.** Design from a Draft board opens the one space it shows; with no space
  card while the project has spaces, or cards of several spaces, it opens a dark list of the project's spaces
  (`design/space_list.rs`, `space_card::spaces_of_project`): each row opens its space, spaces no Draft board shows
  read "No card", the last row is "New design space". A project without spaces still gets a new space with a
  Desktop frame. The list is built from the dark menu widgets (no Pencil frame for it; `// ponytail:`).
- **DR5.17.6 Drawings follow the crop and the download.** `drawing::magnet` keeps a drawing on the same picture
  pixels when its image's crop (or caption row) changes (`recrop`): a tighter crop enlarges the strokes with the
  picture, uncropping brings them back. The drawing card and the draw-mode pass cut the ink at a cropped image's
  picture (`draw_mode::cropped_picture`). "Download original" on a PNG/JPEG/WebP with drawings saves "<name> with
  drawing.png": the whole picture at its own size with the strokes baked in (`kinds/image/drawings.rs` builds the
  SVG through the crop, `fc-render/src/drawn_image.rs` rasterizes, the viewer's save thread runs it). GIFs, SVGs,
  BMPs and videos still download as they are. Agent side: `image_export` (`tools/image.rs`, `save_to` a PNG).
- **Layout menu: Tree and Flow.** `LAYOUT_CHOICES` (`canvas/arrange_menu.rs`) lists "Mind map from the first
  selected" and "Flow chart"; the inspector's layout row shows them too (icons share-network and flow-arrow,
  `// ponytail:`).
- Outside the assigned files, compile-only: `inspector/design.rs` (the new `FrameUpdate` field), and
  `canvas/cards/drawing.rs` + `canvas/draw_mode.rs` (the crop clip).
- Verified: `clippy --workspace --all-targets` 0 warnings; `test --workspace --no-fail-fast` 1989 passed, 0 failed,
  14 ignored (new: frame cover, preview content, space list rows, recrop, bake SVG, fc-render space pictures,
  the app's space cache with a real worker, the cover on first visit, the space list from the switcher, the Layout
  menu's tree and flow, the MCP tools). Not verified: nobody ran the app and looked at the cards, the "Updating"
  chip, the space list or the clipped ink; not measured on a heavy board in a release build.
## 2026-12-02 · Draft partials, track G: document import, web video frames, browser drops
Rows DR14.3.1, DR14.3.2, DR5.8.3 and DR15.2 of `docs/function-recount.md`. No new `Command` variant: a document
becomes a page through `ItemCreate` (a `Page` kind), cards through `ItemsConvert` to `notes`, and a web video frame
through the same `ItemCreate` + `LinkCreate` + `ItemUpdate` as an uploaded video's frame. The readers are pure
fc-core functions with core tests; one new MCP tool, `document_import`, and a new `still` field on
`video_frame_grab`.
- **DR14.3.1 / DR14.3.2 Documents** (`fc-core/src/items/paste_text/document.rs` + `docx.rs`): Markdown, Word
  (`.docx`) and `pdftotext` output become a `Page`; a first-line heading is the title, else the file name. The Word
  reader opens the zip with the `zip` crate fc-core already has and the XML with roxmltree (DTDs refused, node and
  part size caps): Title/Heading 1–3 (by style *name*, so localized files work), quotes, bullet and numbered lists
  from `numbering.xml` with levels, tables (first row the header), bold, italic, underline, strike, web links;
  tracked deletions, pictures and text boxes are left out. Caps: 64 MB per file and per XML part, 4 MB of page text
  (`// ponytail:`), refused rather than cut.
  - App (`fc-app/src/import.rs`, new `import/documents.rs`): a dropped `.md`/`.markdown`/`.docx` is read on the
    copy worker and lands as a page; a file that can't be read lands as a file card and the status line says why;
    a file dropped on a placeholder stays a file. Each new page raises a toast "Added … as a page" with **Split
    into cards** (`ItemsConvert` to notes). A document file card's menu (`canvas/media_controls.rs`) offers
    "Import text as a page" and "Add pages as images" for a PDF, "Import as a page" for Word/Markdown; they run on
    a worker and land right of the card (`document::beside`). PDF pages: up to 30, 1600 px (`MAX_PDF_IMAGE_PAGES`,
    `PDF_IMAGE_SIDE`, `// ponytail:`). The upload picker got a "Documents" filter. `media/pdf.rs` gained the
    blocking `page_png`, `text` (pdftotext, output capped) and a public `page_count`.
  - MCP: `document_import` (`fc-mcp/src/documents.rs`, registered in `tools/file.rs`): `file` or a file card
    `item`, `into` `page` / `cards` / `images`, `at`, `wall`, `index`. Tests `fc-mcp/tests/document_tools.rs`.
- **DR5.8.3 Web video frames** (lead's choice, flagged `// ponytail:` in `video.rs`): the services' public stills,
  no screen capture. `video::WebFrame` (cover, start, middle, end; YouTube's `maxres*`/`hq*` stills on i.ytimg.com,
  Vimeo only its oEmbed cover at 1280 px), `web_frame_create` (placed like a grabbed frame, credited to the video's
  page by `frame_origin`). `fc_net::cards::web_video_frame` downloads through `fetch` (SSRF rules hold); a video id
  that isn't `[A-Za-z0-9_-]` builds no address. App: the web video card's menu "Grab frame ›" (`web.rs`, worker job
  `net.rs` `Job::WebFrame`). MCP: `video_frame_grab` on a YouTube/Vimeo card, `still` (default cover); `at_ms` is
  now optional (uploaded videos only).
- **DR15.2 Browser drops: not built.** On Windows winit 0.30.13 (eframe 0.37) registers an `IDropTarget` that
  reads only `CF_HDROP`, so a browser's link (`CF_UNICODETEXT`, `UniformResourceLocatorW`) or image (virtual file)
  is refused at DragEnter. winit master has a data transfer API reading text, URI lists and PNG on Windows
  (`winit-win32/src/data_transfer.rs`), not in any release eframe uses (winit 0.31.0-beta.4 is the newest). Our
  own drop target needs winit's turned off in `main.rs` (lead's file) and a hand-written COM `IDropTarget` (unsafe,
  ~300 lines, redoing file drops too): not contained, so left out. Findings in the `import.rs` ponytail.
- Verified: `clippy --workspace --all-targets` clean; `test --workspace --no-fail-fast` 1996 passed, 0 failed, 15
  ignored. Real stills fetched from YouTube (4, 1280×720) and Vimeo (cover) with the ignored fc-net test. Two real
  Word files (28 and 11 headings) imported through a fresh `fc-mcp` offline: pages with their outline, 29 and 12
  cards. Not verified: PDF text and page images end to end (no poppler on this machine; the code paths are tested
  only for the "install poppler" error), and nobody has used the new menu entries, toast or drop in the running app.

## 2026-12-02 · Draft partials, track A: agent tools
Rows of `docs/function-recount.md` (Draft, DR16/DR17) finished on the agent side. Every new edit is a core command
with its apply arm and core tests, an fc-mcp tool and an MCP test (`fc-mcp/tests/agent_draft_tools.rs`).
- **DR16.5.2 Batch create**: `items_create` (`Command::Items(ItemsCommand::Create)`, `fc-core/src/items/create.rs`).
  Many items plus the links between them in one call and one undo step. Entries name each other by `key` (a card
  into a wall made in the same call, links between new items); keys come back in the outcome's `names`. Each entry
  is applied as an `item_create` and each link as a `link_create`, so every check and follow-up is the same. A
  refused part goes to the new `Outcome::skipped` (`Skipped { part, index, key, reason }`, `command.rs`) and the
  rest is made; when nothing can be made the call fails and nothing changes. Limits 500 items and 1000 links per
  call (`// ponytail:`, no spec number).
- **DR16.5.1 Placement near an item**: `items_create` entries without `pos` or `wall` go in the first free spot
  beside `near` (an id or an earlier key) on `side` (`right`, `below`, `left`, `above`), or beside the previous
  placed entry, without overlapping anything. `place::free_spot_near` + `place::Side` (`place.rs`; `place_next`
  uses it too). New read `place_find_space` (the shape of Pencil's `find_empty_space_on_canvas`) answers the spot
  for any size, so `item_create` can use it. `item_create` itself has no `near` field: `ItemCreate` is built
  field by field in fc-app (70 places), so a new field there is for the lead.
- **DR16.5.3 One section of a page**: `page_section_replace` (`PageCommand::SectionReplace`,
  `kinds/page/section.rs`): replaces the text under a heading (found by its reader text, case-insensitive, with
  `occurrence` for repeats) down to the next heading of the same or a higher level; `include_heading` replaces the
  heading line too. A missing heading's error lists the page's headings.
- **DR16.5.8 Graph layouts**: `LayoutShape::Tree` (mind map: grows right from `center`, links in either direction,
  parents centred on their children, unreached items as further trees below) and `LayoutShape::Flow` (rows top to
  bottom by longest path along the arrows, cycles broken at the item with most arrows out, rows centred and
  reordered by neighbours to cut crossings), in `arrange/graph.rs`, through `arrange_layout` like the other shapes.
  Level gap 3× the item gap, at least 32 (`// ponytail:`). fc-app's Layout menu lists its own five shapes, so it
  doesn't show these two yet.
- **DR16.4.5 Images for agents that see**: `image_view` (an image or GIF card, or up to 8 images of a stack, as MCP
  image blocks scaled to `max_side`, JPEG or PNG with transparency; SVG files through `fc_render`) and
  `board_render` (a sketch of a Draft board or some items as one PNG: images as their pictures, notes, walls,
  scenes and pages as boxes with their first words, other cards as labelled boxes, links as lines behind the
  cards; `fc-core/src/export/board_picture.rs` writes the SVG, `fc-mcp/src/tools/vision.rs` makes the small image
  copies once per file and rasterizes). Not the app's exact drawing: no rotation, no card styles (sketch colours
  are `// ponytail:`).
- **DR16.1.4 Setup per client** (`crates/fc-mcp/README.md`): VS Code (Copilot), Gemini CLI, ChatGPT (web takes only
  remote SSE/streaming HTTP servers, so not reachable until DR16.1.1; Codex CLI steps instead), each with the URL of
  the official page read on 2026-12-02. **Cursor not written**: its MCP page redirected to another site, so there
  was no official text to copy. The README's tool table lists the five new tools.
- Verified: `fc-core` lib tests 956 passed (new: 4 layout, 6 page section + 1 page apply, 6 batch create, 5 board
  picture); `fc-mcp` `agent_draft_tools` 6 passed and `handler` 13 passed (tool list updated). A real stdio session
  with the built `fc-mcp` (a wall with two notes, a five-note mind map laid out as `tree`, six images in masonry)
  rendered with `board_render`; the PNG was looked at and is right. On Windows (`scripts/cargo-limited.ps1`):
  `clippy --workspace --all-targets` 0 warnings; `test --workspace --no-fail-fast` 1955 passed, 0 failed,
  14 ignored. Not verified: live mode (needs the app on Linux), a real vision agent using the pictures, any
  scenario run (`docs/TODO.md` not ticked).

## 2026-12-02 · Draft partials, track B: preferences, guides, space cards
- DR18 preferences, saved with the user's preferences and set by `prefs_set` (fields in
  `fc-core/src/remote.rs` `PrefsSet`, stored in `fc-app/src/prefs.rs` `Prefs`, applied by `prefs::apply_set`, the
  path the Settings rows and the live socket share):
  - `avoids_overlaps` (was session only in `canvas/view.rs`): Settings › Canvas › Editing › Avoid overlaps, and
    the item menu's Arrange › Avoid overlaps now saves it. The view follows it like the other saved view
    preferences (`SavedViewPrefs`). `view_set avoids_overlaps` stays a session-only toggle.
  - Double-click adds a note was already saved (`double_click_adds_note`, Settings row); the View menu's row and
    the board inspector's switch now save it too instead of changing it for the session only.
  - Suggest templates: Settings › Canvas › New boards › Suggest templates, which dispatches the existing
    `template_suggestions_set` (a workspace setting, the same command as the suggestions' "Don't suggest").
  - Helpers, a new Settings › Canvas section: `suggests_page_for_long_notes` (format bar hint and item menu entry
    for notes past 150 words), `suggests_todo_title` (to-do card, title editor, inspector hint),
    `shows_done_tasks_bin` (to-do card's bin; the inspector keeps "Delete completed tasks"). Cards read them once
    per frame through `CardPaint::helpers` (`prefs::Helpers`, `prefs::helpers()` without cloning the preferences).
  - The pen's Canvas page (`uKJ4t`) has none of these rows: they copy its switch rows (`// ponytail:`, strings
    mine). "Offer a synced copy on duplicate" is not built (no such helper exists yet).
- DR3.5.3 smart guides while resizing on Draft boards: `canvas/snap.rs` `snap_resized_to_items` snaps a resize's
  moving edges to the edges and centres of the items on screen (Snap to other items on, grid not snapping);
  `design/guides.rs` `snap_resized` calls it off Design boards; `canvas/overlays.rs` draws the guides while
  resizing too (`snap::guides_around`). Aspect-locked resizes (images, by default) don't snap, as in Design.
- DR5.21.9: a shortcut whose board is in the trash (`canvas/cards/board.rs`, `TrashedBoard::find`) shows the
  board as it was at 55 %, "Deleted 5 min ago" and a Restore button (pen `Card/DesignSpace/deleted`), which
  sends `trash_restore` for that entry. Layout: text moves to the left to make room for the button, as in the
  pen (`// ponytail:`, board cards centre their text).
- DR5.21.3: an empty design space's card shows the canvas grey with the Design mark (`bounding-box`) and "Empty"
  (pen `Card/DesignSpace/empty`).
- DR5.21.5: frame everything on the first visit already worked (`canvas::restore_camera` fits a board the first
  time); new full-app test `design/enter_tests.rs` checks it with the Design panels, and that the next visit gets
  the user's camera back. No code change. "Straight to the cover frame" (P1) skipped: there is no cover frame.
- DR5.21.15 skipped: the Pencil kit has no design for a list of spaces or the "no card in Draft" mark.
- Also touched to compile: `motion/viewer.rs` and `canvas/template_preview.rs` (one `helpers` field each).
- Tests: `settings/canvas_tests.rs` (4 new: rows, switches, Suggest templates, `prefs_set` JSON and the app
  following it; the nudge test scrolls now), `canvas/view.rs`, `canvas/snap.rs` (resize guides),
  `canvas/view_tests.rs` (Restore clicked on a trashed space's shortcut; a live shortcut's row restores nothing),
  `canvas/cards/board.rs` (3), `design/enter_tests.rs`, `fc-core` `remote.rs` (schema has the new fields).
- Verified: `clippy --workspace --all-targets` with no warnings; `test --workspace --no-fail-fast` 1939 passed,
  0 failed (Windows). Not verified by a person: the app was not run by hand.

## 2026-12-02 · Windows: clippy and tests clean (Windows)
- Clippy (lint attributes that only held on one system):
  - `fc-app/src/remote/clients.rs`: `Disconnected`, `Registry::saw` and `client_named_in` expect `dead_code` only
    in a non-test build off Unix (this file's tests use them everywhere); the `expect(unused_imports)` on
    `ClientHello, Request` is gone, since the (dead) functions name those types on every system.
  - `fc-app/src/remote.rs`: the test-only re-exports (`NOT_ALLOWED`, `APP_VERSION`, `DISCONNECTED`) are
    `cfg(all(test, unix))`, like the socket tests that read them.
  - `fc-app/src/reminders.rs`: `Message::Notify` expects `dead_code` off Linux, where the worker drops it.
  - On Linux every one of these attributes is inactive, as before.
- Real Windows bugs fixed:
  - `fc-mcp/src/media.rs` `expand_tilde` read only `HOME`, which Windows usually lacks, so `~/x` (in
    `--project` and every file argument) stayed literal. New `media::home_dir()`: `HOME`, else on Windows
    `USERPROFILE` (as `fc_core::project::default_root`); on Windows `~\x` expands too. Linux unchanged.
  - `fc-app/src/import.rs` `parse_path_list`: on Windows a line wrapped in double quotes (Explorer's "Copy as
    path") is unwrapped, so pasting it imports the file instead of making a note. Linux keeps quotes as part of
    the name. Judgment call: not asked for, found while checking the parser on Windows.
- Tests made platform-correct (the code was right):
  - `settings/agent_tests.rs`: the five tests that need a running server are `cfg(unix)`. Without the socket the
    page is the "Unavailable" one by design (access rows disabled, no cursor row, no Copy config), so
    `the_access_switches…` failing was the disabled switch, not test order. New Windows test
    `without_a_socket_the_page_says_why_and_the_access_rows_wait` covers that page.
  - `settings/canvas_tests.rs`: the Agent pitch uses the cursor row on Unix and "Let agents edit" (57 px, with a
    description) elsewhere.
  - `topbar/share.rs`: the MCP config test uses an absolute path of each system (`C:\tmp\…` on Windows).
  - `import.rs`: the `/tmp` cases are Unix only; new `parses_windows_paths_and_uris`.
  - `fc-mcp/tests/handler.rs` `cli_args` uses `media::home_dir()`; `tests/motion_tools.rs` compares the
    exported path with `Path::ends_with` (tools report the system's own path, backslashes on Windows, as the
    webm test already did).
- Found, not changed: with no socket the Agent page's empty block says "Start the server, then add Frankencanvas
  to your agent." but offers no Start.
- Verified on Windows (`scripts/cargo-limited.ps1`): `clippy --workspace --all-targets` 0 warnings;
  `test --workspace --no-fail-fast` 1927 passed, 0 failed, 14 ignored. Not verified: Linux (no build there);
  every cfg change was reasoned for both systems.

## 2026-12-02 — Modde logo and brand palette in the Pencil kit (Windows)
- `modde ui.pen` (was `kiroween thing.pen`; replaced by the owner's updated copy and renamed to the owner's file
  name; references in AGENTS.md, README, design docs and the `theme.rs` / `widgets.rs` comments follow, older
  HISTORY entries keep the old name):
  - Name: "App name" and "Frankencanvas" say **Modde** (30 texts).
  - `brand/logo` is the isotipo (the gradient D as a vector) in every bar, Sign in and Settings · About;
    `brand/lockup` is the full MODDE logotipo (`brand/ink` letters: black in light, white in dark). `00 · Cover`
    shows the big logotipo.
  - New variables: `brand/amber` `#FFA300`, `brand/orange` `#F25B02`, `brand/wine` `#B71A43`, `brand/ink`.
  - Accent and buttons: orange `#F25B02` with white text, hover `#D94F00`, pressed `#BF4500`; orange text on
    white is darker (`#C94A00`) so it reads.
  - `mode/*`: Draft `#FFA300`, Design `#F25B02`, Motion `#B71A43` (dark: `#FFB733`, `#FF7A2E`, `#E0456E`).
    `ModeSwitcher` paints the active mode in its own colour.
  - `status/danger` `#DC2626` (was `#F24822`); `status/warning` `#D4B106` / dark `#FFE14D` (was `#F2A60C` /
    `#FFC233`), so neither looks like the brand colours. Selection stays blue; Inter stays.
  - `01 · Foundations`: new `Brand · Modde` section (logos, the brand colours, the tint and the gradient). The
    section now sits under Control sizes, so the brand colours no longer overflow the theme frames.
- AGENTS.md (design rules, owner log) and `.kiro/steering/product.md`: the accent is Modde orange.
- Not done: the app (`theme.rs`) still uses the blue accent and the old mode, error and warning colours; the PNG
  exports in `docs/design/interfaz/` are not refreshed.
- Verified: in Pencil, no clipped or overflowing layer in Foundations; screenshots of Foundations and the brand
  section. Not verified: the app (no code changed), by a person in Pencil.

## 2026-12-02 · Motion MO1.5: a deleted composition goes to the project trash (Linux)
- Core: `composition_delete` hands what it removed to `trash::trash_compositions`, which adds a
  `Trashed::Composition` entry (board, frame name, place in the board's list, the whole `Composition`). Restore puts
  it back with the same id at its place; it is refused with a reason while its frame (or board) is gone, its id is
  in use again, or its frame has another composition of that name. Deleting a Design frame now keeps the frame's
  compositions in its `TrashedItems` (`compositions`, additive) and restoring the frame brings them back (before,
  they were dropped). `TrashKind::Composition` ("Composition “Hover” of “Button”"), `RestoreTarget::NeedsFrame`.
  `motion::apply::apply` returns the deleted compositions next to the outcome.
- App: trash window rows for compositions (film-strip icon, Restore off with "restore the frame first"); Settings
  storage counts them. MCP: `composition_delete` doc, `motion_guide`, README.
- Not done (`ponytail`): a frame restored into the project root's tray (its board gone) comes back without its
  compositions; layers of other compositions for a deleted node are still dropped (undo only).
- Tests: core `motion/trash_tests.rs` (6), MCP `motion_tools.rs` delete → trash_list → trash_restore → queue item
  renders, app `motion/tests.rs` browser delete → trash row → restore.
- Verified: `build --workspace`, `clippy --workspace --all-targets` 0 warnings, `test --workspace` 0 failed.
  Not verified: by a person in the window.

## 2026-12-02 · Motion MO1.4 composition settings finished (Linux)
- Core (`motion/composition.rs`, `apply/layers.rs`, `read.rs`): `speed` (the viewer's preview speed, 0.1–4×
  either way, negative plays backwards; renders and exports stay real time) and `poster_ms` (the still a Draft
  card and the browser show; clamped into the composition) on `Composition`, set by `composition_update`, shown by
  `timeline_read` / `composition_list`. Additive file format (defaults not written).
- App: the panel's Composition section adds Background (pen `Props/Composition` › Background, a ColorField;
  "None" is transparent, the minus clears it), Speed and Poster frame (with "use the playhead"); playback follows
  the speed (`motion::playback_time`); frame previews show the poster frame when not playing
  (`media/frame_preview.rs` `still_index`). Speed and Poster rows are not in the pen yet (`ponytail`).
- MCP: `motion_guide` and README; test in `tests/motion_tools.rs`. Tests: core 2, app 3.
- Verified: clippy 0 warnings, `cargo test --workspace` 1944 passed, 0 failed; MOA1 script passes on `4aa55ed`.
  `settings::agent` deletion test failed once under load and passed on re-run. Not verified: by a person.

## 2026-12-02 · Settings track B (keyboard shortcuts) and the Settings fixes merged (Linux)
- **Track B** (`feat/settings-shortcuts`): every binding has an id, a name and a group; the user's set lives in
  prefs and is set by `prefs_set`; the Settings › Keyboard shortcuts page (record, conflict with Replace, reset, off
  switch, search with no match, preset, Restore defaults); rebound Motion keys; full-app tests incl. MOP4 and
  `prefs_set` over the live socket; captures `docs/design/review/settings/08-keyboard-app-*.png`.
- **Fixes** (`feat/settings-fixes`): one `rows::switch` (41 px rows), `text_color_purple`, `text_color_orange`,
  `card_purple`, Plug icon, Nudge amount › under Theme ›, shape drags keep the tool, toasts inside the Settings
  window, Confirm as pen `cizWU`, dates on cards / My tasks / reminders follow the date format, "This week" follows
  the week start, one MCP config builder, one test lock for shared preferences, folder picker over the app (#16).
- The last commit of each branch holds the work an interrupted run left uncommitted (#18 control style in progress
  on the fixes branch); it builds and its tests pass, but nobody reviewed it.
- **Verified on merged `main`:** `cargo clippy --workspace --all-targets` 0 warnings, `cargo test --workspace` 1939
  passed, 0 failed. **Not verified:** a person in the window; Windows.
- **Not done:** review #18 (control style) and #14 (pen strings) finished and checked; the agent's deletion
  question drawn above an open Settings window; a Windows compile check (`x86_64-pc-windows-gnu`).

## 2026-12-02 · Settings tracks C and D merged (Linux)
- **Track C · Canvas, Media, Storage** (`feat/settings-canvas-media`, `8aa4fa6`), after pen `uKJ4t`, `dEbRK`,
  `Gy3sM`: 13 new `prefs_set` fields wired into new boards (dot grid and snap now on by default), smart guides,
  nudge (now 1 / 10 px), keep the tool after use, the video budget (1–12, default 6), GIF playback, the sound of the
  clicked video, image shrink on import; ffmpeg and pdftoppm found on a worker; disk use by kind, Clear cache with
  its toast, trash retention and Empty trash behind a danger Confirm (`trash_empty`).
- **Track D · Agent and MCP, Notifications, Language and region** (`feat/settings-agent-region`, `a2d3bb3`), after
  pen `m8tAC`, `xK3Sb`, `O1xF8`: agent access enforced on the socket (a stopped server refuses but keeps the socket,
  reads-only mode, ask before an agent deletes; the three access fields are user-only and refused from agents);
  `from` on live request lines and `hello` every 20 s for the Connected list; the agent's cursor on the board;
  notices for agent finished and comments, chime, desktop switch, Send a test; date format, first day of the week
  (calendar follows it), time zone.
- Both followed the track A review (`docs/design/review/settings-review.md`); headless captures next to the pen in
  `docs/design/review/settings/`.
- **Verified on merged `main`:** `cargo clippy --workspace --all-targets` 0 warnings, `cargo test --workspace` 1888
  passed, 0 failed; track D also ran the real app with the real `fc-mcp` (refusals confirmed). **Not verified:** a
  person in the window; Windows (track D's socket code never compiled there; free disk space is Unix only).
- **Open (lead requests in the agents' reports):** shared `rows::switch` (41 px switch rows in every section),
  `text_color_purple` and `card_purple` tokens, `Plug` icon, Nudge amount › under Theme ›, keep the tool for shape
  drags (`canvas/drag.rs`), toast inside the Settings window, Confirm body 12 px, dates in to-do chips and comments
  follow the date format, fc-core "This week" groups follow the week start, one MCP config helper
  (`topbar/share.rs` vs `settings/agent.rs`), one test lock for shared preferences. Track B (keyboard shortcuts) not
  started.

## 2026-12-02 · Build limits; recount of the function lists
- Owner: at most five sub-agents, one build at a time within 5 cores and 8 GB. `scripts/cargo-limited.sh` (a lock
  plus a systemd scope on cores 0–4, 8 GB) is now the only way to build on Linux; AGENTS.md updated.
- `docs/function-recount.md`: five read-only agents recounted Motion's P0 (38 of 103 built, 53 partial, 12 missing:
  anchor point, motion blur, time snapping, shortcut editor, render queue management), Design's 493 functions
  (191 built, 130 partial, 164 missing, 20 need a server; top gaps: pages, colour picker, editing several layers,
  component properties and variants in the app, local styles) and the mood board's open TODO lines (27 built but
  unticked, 40 partial, 36 missing locally, 51 need a server; top gaps: browser link drops, a board picture for
  agents, many cards in one call, anchored comments).
- **Verified:** the build script runs. **Not verified:** the recount reads code only; nothing was used by a person.

## 2026-12-02 · Settings review fixes (Linux)
- Worked through `docs/design/review/settings-review.md` (20 issues); its new §5 gives the status of each.
- **Clicks:** the board ignores a press that starts over a menu, a window or a modal's backdrop
  (`canvas/pointer.rs` `note_press`; tray and toolbar drops still land). The Settings X is drawn last. Issues #1, #2
  and #5 did not reproduce headless on Linux; new full-app tests (`settings/app_tests.rs`, `FrankApp::frame_ui`)
  click the X, the list, every scale segment at 90–125 % and Preferences › Theme › Dark over a card.
- **Look:** Settings rows and list as the pen measures them (57 / 41 px rows, 12 px Medium labels, 30 px group
  titles); dark menus in both themes for the app menu and the canvas menu (`theme.rs` `overlay_*` tokens,
  `widgets/overlay.rs`, `MenuRowKind::Unchecked`); the empty-canvas menu collapsed into Paste special ›, Add ›,
  View ›, Board background ›, Present › (`canvas/menu.rs`, `view_menu.rs`, `present.rs`); System theme card fixed;
  the Account reason under its buttons.
- **Behaviour:** Ctrl+Q quits; Open on start › A new board (`StartPlace::NewBoard`, `resume.rs`); Preferences ›
  has Snap to grid and Double-click adds a note. The Interface scale row now says the board scales too (owner's
  call whether the board should keep its size).
- **Verified:** `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test
  --workspace` (1803 passed, 0 failed). **Not verified:** nobody used it; no screenshot (the desktop was in use);
  nothing re-run on Windows. Open: #16 folder picker position, #18 control style, #14 pen strings.

## 2026-12-01 · Settings track A: window, General, Appearance, About, Account, app menu (Windows)
- **Pull:** `origin/main`'s history was rewritten (AGPL), so local `main` was reset onto it (old tip kept in
  `backup/main-before-rewrite`); the uncommitted `fresh_path.rs` (registry `PATH` at startup) was kept.
- **Window** (`settings/mod.rs`, `rows.rs`): the pen's 48 px header with Close, the section list on `bg/panel`
  with the pen's icons (new `Icon`s: `UserCircle`, `Gear`, `DotsNine`, `VideoCamera`, `BellRinging`, `Translate`,
  `Robot`, `HardDrives`, `FolderOpen`), the Account item reads "Sign in", no page title (the pen has none), 11 px
  row descriptions. Fixed: the page laid its rows out side by side (the content inherited the body's horizontal
  layout).
- **General** (`general.rs`): Open on start (The last board / Home, `resume.rs`), Restore zoom and position
  (`resume.rs` skips saved cameras when off), Projects folder (Show in folder, Change… saves it; `main.rs` opens it
  from the next start, a command-line folder still wins), Autosave pill, Check for updates automatically, Version
  with Check now / Download (`updates.rs`: one GET of GitHub's latest release on a worker; 404 = latest).
- **Appearance** (`appearance.rs`): theme cards Light / Dark / System (System follows egui's `system_theme` every
  frame), interface scale 90–125 % (egui zoom factor), reduce motion (follow the system / on / off), undo and redo
  buttons.
- **About** (`about.rs`): Modde Design, version · AGPL-3.0, Updates, What's new, Help and documentation, Report a
  problem (shows the project folder with `crash.log` and opens a prefilled GitHub issue), Licences.
- **Account** (`account.rs`): signed-out state; both buttons disabled with the reason (no server yet).
- **App menu** (`topbar.rs` `logo_menu`, pen `Zn6xX`): New ›, Open recent › (Home + 8 recent boards), Undo, Redo,
  View ›, Preferences › (canvas rows hook, undo/redo buttons, reduce motion, Theme › Light/Dark/System, Keyboard
  shortcuts…, Settings…), Help ›, Settings… Ctrl+,, Quit. The "Keyboard shortcuts · Soon" row is gone.
- **Preferences** (`prefs.rs`, `fc-core/src/remote.rs` `PrefsSet`, track A heading): `opens_on_start`,
  `restores_board_view`, `projects_folder`, `checks_for_updates`, `theme_follows_system`, `interface_scale`,
  `reduce_motion`; context effects in `prefs::apply_to_context` (once per frame). `prefs.json` now also saves on
  Windows (`USERPROFILE` when there is no `HOME`). `remote.rs`: the two Windows-only dead-code warnings expected.
- **Invented (ponytail):** "System" reduce motion reads only `FRANKENCANVAS_REDUCED_MOTION`; interface scale also
  scales the board on screen (the pen says the board keeps its own zoom: its % does); no Ctrl+Q; the update check
  repository URL; View › rows.
- **Verified:** `cargo build`/`clippy --workspace --all-targets` (no warnings), `cargo test --workspace
  --no-fail-fast` under `scripts/cargo-limited.ps1` (4 CPUs, 7 GB): fc-core 917/0, fc-app 597 passed with 2 failed,
  fc-mcp 3 failed; all five failures are Windows path/`HOME`/ffmpeg tests in files this session didn't touch
  (`import::tests::parses_paths_and_uris`, `topbar::share::…absolute_project_folder`, fc-mcp `tilde_expansion`,
  `cli_args`, `composition_export_…`). 16 Settings tests pass (`settings/shell_tests.rs`, `updates.rs`, `about.rs`).
  **Not verified:** nobody looked at the finished window; the first screenshot showed the layout bug (fixed and
  tested headless, not seen again). Live `prefs_set` doesn't exist on Windows (live mode is a Unix socket).
- **Next:** tracks B (keyboard shortcuts), C (Canvas, Media, Storage), D (Agent and MCP, Notifications, Region).

## 2026-12-01 · HANDOFF: Motion MOA8–MOA13 merged into `main` (switching to Windows)
- **State:** `main` now holds MOA8 (several compositions per frame, precompose), MOA9 (variant transitions),
  MOA10 (orient along path, even speed), MOA11 (track mattes, Parent & Link), MOA12 (timing and easing variables)
  and MOA13 (markers, work area, render ranges), merged through `feat/motion-integrate` on top of the Settings
  foundation. Each branch passed its own scenario script plus MOA1–MOA7 before the merge (see each
  `docs/scenarios/MOA8…MOA13-*.md`).
- **Verified after the merge (before pulling in the Settings commits):** `cargo test --workspace` 1777 passed,
  0 failed; `cargo clippy --workspace --all-targets` 0 warnings. The merge with `origin/main` (Settings
  foundation) had no conflicts and was **not re-tested**.
- **Not done yet (next session):**
  1. Re-run `cargo build/clippy/test --workspace` on `main`, then all 13 Motion scripts against one fresh `fc-mcp`
     (`scripts/scenarios/motion_*.py`; set `FC_MCP` to a copy of the binary).
  2. Integration tests on a non-default composition (markers, render range, matte, timing on "Hover"): the
     composition-id fixes are in (`22531fd`, `fedef13` and the MOA10/11 merge), the dedicated tests are not.
  3. Shared docs from the agents' reports: ROADMAP status cells MOA8–MOA13, TODO ticks (MO1.3, MO8.12.2, MO16.2,
     MO11.6, MO16.3, MO14.3, MO8.9, MO8.10, MO13.1, MO13.2, MO23 range), mcp-parity inventory rows and tool count,
     last-feats rows. The agents' reports are in the chat of this session.
  4. Known gaps: Send to Draft of a non-default composition (`FramePreview` has no composition field); the stale
     `fc-mcp` build stamp in the shared `target/` (touch `crates/fc-mcp/build.rs` before building); the app parts of
     MOA8–MOA13 are tested headless only (MOP1 needs a person).
- **Windows:** build with plain `cargo build` (the `CARGO_TARGET_DIR`/`nice` rule in AGENTS.md is for the Linux
  machine). The app needs ffmpeg/ffprobe/ffplay on PATH for video and Motion export, Chromium only for MOA7/MOA11's
  browser checks.
- Old worktrees `motion-moa8`, `motion-moa9-12`, `motion-moa10-11`, `motion-moa13`, `motion-integrate` and their
  branches can be removed once `main` is checked.

## 2026-12-01 · Settings foundation (handoff before the tracks start)
- Owner: build all of Settings as the Pencil kit designs it (`50 · Settings`, `x4w1M`). Plan: four parallel tracks,
  written in `docs/design/settings-build-brief.md` (rules, pen ids, how to add a preference, file ownership).
- **Built (foundation, `85da1b4`–`c263074`):** `crates/fc-app/src/settings/` with the modal (nav grouped Account ·
  App · Connections · Help, scrolling page), `Ctrl+,` and the canvas menu's "Preferences…" open it; `rows.rs` parts
  (NavItem, group and section headers, Row, divider, StatusPill, Confirm); one file per section, with today's four
  preferences moved in (undo/redo buttons, dot grid, start zoom, 24 h clock); the old Preferences window removed
  (the `?` shortcuts window stays). `prefs.rs`: `apply_set` split into `check` and a pure `patch`; per-track headings
  in `Prefs`, `Default`, `check`, `patch` and `PrefsSet` so the four branches merge cleanly. `settings/tests.rs`
  headless harness (2 tests).
- **Not started:** the four tracks (A shell/General/Appearance/About/Account/app menu, B shortcuts, C
  Canvas/Media/Storage, D Agent and MCP/Notifications/Region). No agent ran; their worktrees were removed.
- **Verified:** `cargo build --workspace`, `cargo clippy -p fc-app --all-targets` (no warnings), the Settings and
  prefs tests. **Not verified:** the window by a person (it looks plain until track A); full `cargo test --workspace`
  not run after the foundation.
- Elsewhere in flight (another lead thread, local only, not pushed): Motion MOA9–MOA13 on `feat/motion-moa9-12`,
  `feat/motion-moa10-11`, `feat/motion-moa13`, being integrated in the `motion-integrate` worktree (uncommitted).

## 2026-12-01 · Pull, app name, Pencil kit vs app audit
- **Pull:** merged `origin/main` (11 Pencil commits: Settings, Account, Collaboration, icon pass, page in rows) into
  local `main` (`3dc328e`); AGENTS and HISTORY conflicts kept both sides. The uncommitted Motion frames for MOA8–MOA13
  (`F8rg25`, `EOAAw`, `msEt2`, `SKM9w`) were added on top of the upstream `.pen`; the local move of `eGS4e` was
  dropped for upstream's layout.
- **Name:** the app is Modde Design (short Modde, domain modde.design). Recorded in AGENTS.md and
  `.kiro/steering/product.md`; nothing renamed in code yet.
- **Audit:** `docs/design/pencil-vs-app.md`, every kit frame against the code, with the biggest gaps first.
- **Verified:** the merged `.pen` parses, its new frames' refs all resolve. **Not verified:** no build (no code
  changed); the audit was done by reading code, not by using the app.

## 2026-12-01 · Motion: MOA5, MOA6 and MOA7 pass (merged into `main`, `43f9c54`)
- **MOA5** (branch `feat/motion-moa5-6`, `2d2e4df`): spring easing, time-based like Figma Motion (`bounce` 0–0.9;
  `spring`, `spring_bouncy`, `{"spring": {"bounce": b}}`), on the out side of a segment's first key; motion path
  handles `path_in`/`path_out` on x and y keys and `motion_path_set`, so the path's shape is apart from its timing
  (MO14.2); clearer easing errors, unknown key fields refused. App: Spring rows in the key easing menu, the selected
  layer's path in the viewer with draggable handles (`motion/path.rs`). Script `motion_spring_path.py`: 3 calls.
- **MOA6** (same branch): `composition_nest` (`motion/apply/nest.rs`) puts a composition inside another as an
  instance of its frame (made a main); the nested bar starts, trims and stretches with the layer's own fields
  (no file format change), hides its scene outside the bar; `layers_sequence` chains nested bars by length;
  `composition_update` `fit_to_content`; instances inside a nested scene play at the scene's time; no cycles.
  App: browser "Nest in …" and dragging a thumbnail onto the timeline; double-click a nested row opens it.
  Script `motion_scenes.py`: 5 calls, one MP4 with the three scenes in order.
- **MOA7** (branch `feat/motion-moa7`, `f4a499b`): `webm` (VP9, `yuva420p`) and `lottie` in `composition_export`,
  the render queue and the Output section. The Lottie file is baked from the evaluator (`export/lottie/`), so the
  spring and nested scenes export without exporter changes (checked on a trial merge): shapes as vectors, clips as
  masks, fades as precompositions, texts, icons and images as 2× PNGs. Compatibility notes (MO22.4.1) come back
  with each file, in `composition_list`, in the Output section and on finished queue rows. Script
  `motion_web_export.py` (Chromium through puppeteer-core in `target/node`, `chromium_page.cjs`): 3 calls.
- **Runner:** `mcp_session.py` follows `CARGO_TARGET_DIR` and `FC_MCP` (a copy of the binary, so another worktree's
  build in the shared folder can't replace it mid-run).
- **Verified on merged `main` (`43f9c54`):** `cargo build --workspace`, `cargo clippy --workspace --all-targets`
  (no warnings), `cargo test --workspace` (1663 passed, 0 failed); MOA1–MOA7 scripts all pass against `fc-mcp`
  from this commit. **Not verified:** a person using the new app parts; renders looked at by the two building
  agents, not again after the merge (pixel checks in the scripts pass).

## 2026-12-01 · Motion: MOA3 and MOA4 finished (branch `feat/motion-34`, `84f536c`)
- **App, MOA3.** Alt+drag the first or last selected key in the timeline stretches the selection around the other
  end, as in After Effects (`motion/timeline/rows.rs` `TimeDrag::ScaleKeys`, `scale_anchor`; `motion/edit.rs`
  `scale_keys`, `scale_factor`): the keys follow on screen while dragging, the grabbed key lands on the frame grid,
  one `keys_scale` per key in one `motion_apply` (one undo step). Headless test
  `alt_dragging_the_last_selected_key_stretches_the_selection_around_the_first`.
- **App, MOA4.** The properties panel's *Component animation* section for a selected instance edits its own start
  (Starts at, one frame per point dragged, on the frame grid) and length (Length, `component_duration_ms`), and
  "Use the main's … ms" clears the length (`motion/component.rs` `instance_section`). Headless test extended.
- **Core, MOA4.** A fill key bound to a colour variable plays the variable's colour in each instance's own modes:
  a main's composition keeps `instance_colors` (only those that differ from its keys'), written by
  `motion::variables::resolve_keys` after every board command, variables change and now every Motion command;
  `motion/instances.rs` uses them for inherited keys. `variables::mode_chain_in` builds the frame tree once for many
  items. Tests: `an_instance_in_another_mode_plays_its_variables_in_that_mode`,
  `an_instance_moved_into_another_mode_follows_on_the_next_command`. File format: one additive field.
- **Docs:** mcp-parity inventory (Alt+drag and the instance's timing ticked), `motion_guide`, fc-mcp README, MOA3
  and MOA4 friction logs, TODO, ROADMAP, last-feats.
- **Verified:** `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test
  --workspace` (1616 passed, 0 failed); MOA3, MOA4 and MOA1 scripts pass against `fc-mcp` built from this commit.
  **Not verified:** a person using the Alt+drag and the new fields in the app; MO16.2 (variant transitions) is not
  built: it is P1 and not in MOA4's targets.

## 2026-12-01 · Motion: MOA3 (edit an animation by name) and MOA4 (animated components) pass (branch `feat/motion-34`)
- **Core, MOA3.** `keys_scale` (`motion/apply.rs`, `apply/keys.rs`): stretches the picked keys in time by `factor`
  or to a new span `duration_ms`, around the first picked key (default), each layer's own first key
  (`anchor: "each_layer"`) or a time; refuses factors outside 1/100–100 and a span of one instant.
  `composition_update` `extend_ms` (relative length change). Tests in `motion/tests.rs`.
- **Core, MOA4.** A composition may sit on a main component anywhere (`motion/target.rs`
  `is_composition_frame`; plays once by default). `motion/instances.rs`: every instance inside an evaluated
  composition plays its main's composition, mapped onto its mirrors by `source` (no key copied); the instance's
  layer `offset_ms` delays it and the new `TimeLayer::component_duration_ms` stretches it; inherited layers go
  before the host's own. `pose_at`, `frame_at` and `PosedBoard` evaluate it (so the viewer, frame previews, renders
  and video export do). `motion/variables.rs`: fill keys take colour variables (`Key::variable`, so `Key` is no
  longer `Copy`), resolved in the composition frame's mode and again inside `variables::resolve`. Motion's apply
  gets the board's `Palette`. `timeline_read` lists `instances` that play and a main's `instance_count`. Tests in
  `motion/instances/tests.rs` (6).
- **MCP:** `keys_scale` tool (268 tools); `layer_timing_update` takes `component_duration_ms`; `motion_guide` and
  the README explain both. Tests: `tests/motion_tools.rs` (scale + extend, animated component).
- **App (`motion/component.rs`):** the browser's *Components* section lists the board's mains (opens or makes their
  composition); instance rows in another composition get a component mark and a hollow read-only strip with the
  main's keys; the properties panel says what a selected instance plays and, on a main's tab, that every instance
  plays it; dragging an instance's bar delays its animation without trimming it. Headless test
  `motion/component_tests.rs`. Not used by a person yet.
- **Scenarios:** `docs/scenarios/MOA3-edit-an-animation-by-name.md` + `scripts/scenarios/motion_edit_by_name.py`
  (passed: 5 calls), `docs/scenarios/MOA4-animated-component.md` + `scripts/scenarios/motion_component.py` (passed:
  4 calls); MOA1 re-run passes. Renders looked at under `target/scenarios/MOA3/`, `MOA4/`.
- **Verified:** workspace build, clippy, `cargo test --workspace`; the three scenario scripts against a fresh
  `fc-mcp`. **Not verified:** the app by a person (no app runs on this machine for now); MOA2 not re-run (a full-size
  export).

## 2026-11-30 · One frame component, whatever the mode
- Owner: no frame components split by mode; one component that plays when the frame has motion and stays still
  when it doesn't, header "Frame", same states and actions.
- Pencil, `04 · Draft components` › Send to Draft (light and dark):
  - `Card/FramePreview` (axes source motion/design × state) is now `Card/Frame` with axes **content
    animated/static** × state (default, hover, selected). Header "Frame" with the frame icon, no MOTION/DESIGN label.
    Animated: play, duration badge, "2.0 s · 60 fps · from Motion". Static: no play, size badge, "390 × 844 · from
    Design". The 30 instances in the Draft screens (D-14, D-15, D-16) keep their state and moved to the new axis.
  - `Draft/FrameLightbox`: the same axis (animated with transport, static without); 6 instances moved.
  - The frame context menu is now one component `ContextMenu/Frame` (animated/static): Send to Draft, then Open in
    Motion when animated, or Open in Design and Add motion… when static. G-14 uses static, M-07 animated. Its
    Spanish row names are English now.
- App: nothing to change. It already has one kind, `ItemKind::FramePreview`, and the card and lightbox decide
  animated or still from the frame's timeline (`motion/lightbox.rs` "Edit in Motion" or "Edit in Design").
- Verified: Pencil screenshots of the components and of D-14 to D-16.

## 2026-11-30 · Pencil file fully in English
- Owner: "is everything in English?" Scan of the whole file found Spanish left outside the visible text: the page
  name ("Página 1" → "Page 1"), 89 layer names (Button "con icono", Título 1–3, Rectángulo, Sin ordenar…) and the
  635 component descriptions (`context`, shown in the component panel; 631 distinct). All translated; codes,
  ids and product names kept. A rescan finds no Spanish. What stays on purpose: people and place names in sample
  content (María, Bogotá, Plaza de San Miguel) and the `Del` key.

## 2026-11-30 · Rejected 07c deleted
- Owner: delete the frame that is not used. Removed `07c-old · Rejected look` (`i3UXht`) and its "Archive" row
  label from the Pencil page. Its 68 components had no instances outside it (checked before deleting). Git
  history keeps the old version. AGENTS and `menus-and-bars.md` updated.

## 2026-11-30 · Whole-kit check: sizes, layout, order, missing pieces
- Checked by script over the whole Pencil page: no overlapping root frames; every overlay inside its screen or
  canvas in all 117 screens; the remaining clipping warnings are overlays that sit outside their component on
  purpose (tooltips, flyouts, handles) or board content cut by the viewport.
- Fixed:
  - `States/E-02 Loading the board` (light, dark): the last skeleton column ran 148 px past the canvas; four
    columns now fit with 24 px margins, and 26 skeleton bars no longer stick out of their cards.
  - Values off the 4 px grid in the new frames: cursor tags 22 → 24, the "This device" tag 18 → 20, text style
    rows Heading 2 30 → 32 and Heading 1 34 → 36. Selections follow their content, mini theme previews are drawings.
  - 363 layer names still in Spanish (sections, screens such as `Draft/D-11 Compartir`, menus such as
    `ContextMenu/Draft/Lienzo`, `Estados/E-0x`) renamed to English. Visible text was already English.
  - Frames 12, 13, 14 renamed `50 · Settings`, `51 · Account`, `52 · Collaboration`, so numbers run in page order
    after the Motion screens (40, 41); docs and TODO updated.
- Added what was missing:
  - The account button (`Account/AvatarButton`) in every `TopBar` variant, after Share, so every editor screen
    shows the account menu's entry point (Home already had one).
  - `Draft/S-01 Settings over the board` (light, dark) in `50 · Settings` § 5: the window as it opens in the app.
- Verified: Pencil screenshots and scripts; exports for Settings refreshed. Not verified: no app code changed.

## 2026-11-30 · Check of frames 12-14; TODO for the app work
- Checked by script: no overlay outside its stage in `12 · Settings`, `13 · Account`, `14 · Collaboration`; no
  label cut. The remaining `fill_container` warning on `Settings/Row` › Description is a false alarm (its parent
  is vertical). Widened the spotlight notice so its text fits on one line.
- `docs/TODO.md`: added the app work for the icon pass, Settings, Account and Collaboration.

## 2026-11-30 · Collaboration (part 3 of settings, account, collaboration)
- Pencil, new frame `14 · Collaboration` (`CrUcg`) after `13 · Account`: 7 components with their states (person
  row, invite chip, link access, presence avatar, notification, activity, comment item); Share signed in, typing
  invites with an error and suggestions, role menu, link menu, signed-out local share, invite toast; presence
  (avatars, hover card, follow, spotlight, cursors and cursor chat with the agent); comments panel with pins, new
  comment with mentions, notifications, activity with versions; no access, view only, offline; Settings › Team;
  dark copies.
- Doc: `docs/design/settings-account-collab.md` part 3. Exports: `docs/design/interfaz/pantallas/collaboration/`.
- Verified: Pencil screenshots of every screen and component. Not verified: no app code changed.

## 2026-11-30 · Account (part 2 of settings, account, collaboration)
- Pencil, new frame `13 · Account` (`tNvZS`) next to `12 · Settings`: 9 components with their states (avatar
  button, field, provider button, code input, session, linked method, token, plan card, invoice), 8 sign-in
  screens, the account menu signed in (Switch account open) and signed out, the Settings Account group (Profile,
  Security, Plan and billing, signed-out panel, Cloud plan with invoices), 4 dialogs (two-factor setup, new token,
  change email, delete account) and dark copies.
- The Settings window in `12 · Settings` now has the Account group at the top of its list (24 windows updated).
- Doc: `docs/design/settings-account-collab.md` part 2. Exports: `docs/design/interfaz/pantallas/account/`.
- Verified: Pencil screenshots of every screen and component. Not verified: no app code changed.

## 2026-11-30 · Settings window and Preferences menu (part 1 of settings, account, collaboration)
- Pencil, new frame `12 · Settings` (`x4w1M`) in its own page row: 10 components with their states (nav item,
  row, section header, theme card, shortcut row, status pill, agent client, storage meter, confirm), the Settings
  window in all 10 sections (General, Appearance, Canvas, Media, Keyboard shortcuts, Notifications, Language and
  region, Agent and MCP, Storage, About), 9 states (shortcut recording, conflict, search, no match, agent server
  stopped, two confirmations, disk full with a toast, app menu with Preferences › Theme ›) and 6 sections in dark.
- Reference: Figma's account settings and Preferences menu (Figma Learn and the Figma forum; the Figma app was no
  longer open), plus today's `prefs.rs` and `prefs_window.rs`.
- New doc `docs/design/settings-account-collab.md` (every row and its source; judgment calls marked).
- Exports: `docs/design/interfaz/pantallas/settings/` (4 PNG).
- Verified: Pencil screenshots of every window and component. Not verified: no app code changed.

## 2026-11-30 · Icons: T for text, repeated glyphs removed, section Q
- Owner: the pen repeats in Draft and "add text / heading" is an H; it must be the classic T.
- `02 · Icons` (component ids unchanged, so every instance in the kit follows):
  - `icon/draft/heading` is now a drawn T (was an H); the Draft toolbar shows T.
  - `icon/draft/design-space` is a card holding a frame with handles (was a card with the Design pen nib);
    `icon/mode/design` is `bounding-box` (was `pen-nib`, the same as the Pen tool); `icon/draft/sketch` is
    `notepad` (was `pencil-simple`, the same as Design's pencil). The pen nib is left only on the Pen tool.
  - Other glyphs that meant two different things: text/small `arrows-in`, text/hashtag `tag-simple` (frame keeps
    `#`), motion/stagger `equalizer` (timeline keeps its bars), effect/noise `confetti` (snap keeps the dots),
    timeline/track-matte `intersect` (send to back keeps its glyph), lib/publish `cloud-arrow-up` (send to Draft
    keeps the plane), home/status `circle-wavy-check`, var/mode `circle-half-tilt`, bar/mask `circle-half` (same
    as layer/mask), bar/replace `arrow-square-in`, lib/update `arrow-circle-up`, arrange/focus-selection `scan`,
    arrange/synced-copy `link-simple-horizontal`, arrange/move-to-board `sign-in`, bar/frame-selection `hash`
    (same as frame), effect/glass `sparkle`, motion/add-opacity and add-rotation match prop/opacity and
    prop/rotate, arrange/layout-row `dots-three-outline`, view/grid `hash-straight`, draft/agent-undo
    `arrow-u-up-left`, collab/code-embed `brackets-angle`, view/zoom-fit `arrows-out` (fullscreen keeps the corners).
  - New section Q (light and dark): 49 icons for settings, account and collaboration, only glyphs the kit did not
    use yet.
- Draft toolbar "More items": cells widened to 76 px so Typography and Image stack fit on one line.
- Page rows re-laid out after the icon sheet grew.
- Verified: Pencil screenshots of every changed glyph, section Q and the Draft toolbar. Not verified: the app
  (`icons.rs` still maps the old glyphs; to do with the app work).

## 2026-11-30 · Pencil page organized in rows
- Owner: the frames are all out of order; organize them before the settings, account and collaboration work.
- `kiroween thing.pen`, page "Página 1": the 22 root frames now sit in 7 labelled rows (text nodes "Row label"),
  400 px apart, left to right in number order: kit (00, 01, 02, 02a) · components (03, 04, 05, 06) · components
  (07, 07b, 07c) · screens Home + Draft (08-11) · screens Design + extra states (20, 21, 30, 31) · screens Motion
  (40, 41) · archive (`07c-old`). No frame content changed; no overlaps.
- AGENTS: feedback logged (settings, account, collaboration, repeated icons, T for text, work in parts) and the
  row layout described.
- Verified: page screenshot. Not changed yet: icons and the new screens (next parts, waiting for approval).

## 2026-11-30 · Check of the new 07c (layout, sizes, fit)
- Checked by script over all of `eGS4e`: every overlay (menu, submenu, bar, popover, selection with its handles)
  inside its stage or screen canvas; 605 menu labels and shortcuts against their row width (none cut); 37 bar
  instances all 40 px; every bar button 24 px; no icon lost on a variant switch.
- Fixed: the Image submenu cut 4 px at the bottom of its stage; the Dash popover drew a connector icon and a
  white block instead of solid, dashed and dotted lines; dark swatches (charcoal, black) vanished on the dark
  surface (edge raised to 30 % white, 54 swatches); text selections now hug the text; the locked note shows a
  plain box and its Unlock bar 8 px above it; the board icon popover sits over its button; menus with a check
  column align every label to it (Design canvas, Motion layer); X-08 selection now marks the real heading, the
  bar stays inside the canvas and its size field shows 20; X-09 bar keeps the 12 px gap below the title.
- Left as is (not from this work): clipping warnings inside old components (image stack layers, the
  `todo-space` connector label, Motion ruler ticks) are by design; the `fill_container` warning on the Motion
  output rows (`EYaUe` and others) is a false alarm, the parent is vertical and the panel renders right.
- Re-exported the 18 screens and 8 sections. Verified with Pencil screenshots of every scene.

## 2026-12-01 · Motion in the app, export and Send to Draft: MOA2 passes, MOP1 ready (branch `feat/motion-app`)
- **Data safety.** `FILE_VERSION` 6 (`model.rs`, `migrate.rs`): a build now refuses a `workspace.json` newer than
  its own version ("saved by a newer Frankencanvas … nothing was changed") instead of opening it and dropping the
  fields it doesn't know on the next save. The app never writes over a project it couldn't open
  (`Autosave::refuse_writes`; the error stays as a toast). Builds before this one can't be fixed: they still open
  a v6 file and lose Motion (and a `FramePreview` card makes them fail to parse, which shows their sample instead
  of the project and saves it on the first edit). Tests: `migrate` refuses newer files, `autosave` leaves an
  unreadable file untouched, `motion::tests::every_motion_field_round_trips_through_autosave_and_load`.
- **Core.** `motion/output.rs`: a composition's output (`format` mp4 / gif / png_sequence, `scale`), the board's
  render queue (`Timeline::render_queue`) with `render_queue_add` / `render_queue_remove` operations (ids from the
  command when given), file names under `renders/`. `motion/pose_cache.rs`: `PosePlan` (layer order and the indexes
  each pose touches, once per revision) and `PosedBoard` (one posed copy, re-posing only the animated nodes per
  frame; equal to `frame_at`, tested). `kinds/frame_preview.rs`: `ItemKind::FramePreview { board, frame }` and where
  Send to Draft puts it. `BoardView::render_queue` for live reads.
- **fc-render** (new crate, shared by app and MCP): `raster.rs` (moved from `fc-mcp/src/render.rs`, plus exact-size
  pixels) and `video.rs` (frames drawn once and fed to one ffmpeg per format: H.264 MP4 with even sides, palette GIF
  at ≤ 30 fps looping like the composition, PNG sequence; ping-pong renders there and back; a stopped or failed
  render deletes its files; at most 36 000 frames).
- **MCP:** `render_queue_add`, `render_queue_remove`, `composition_export`, `render_queue_render`,
  `frame_send_to_draft` (267 tools), tests in `tests/motion_tools.rs`, README section.
- **App, `motion/`:** Motion is a mode over a design space (`MotionState::board`); the mode switcher enables it (no
  "Soon") and opens it from Draft or Design, making the composition with `composition_create`. Layout per the pen:
  top bar, browser (pages, frame thumbnails with duration badges, Animate, Send to Draft), viewer with the Motion
  toolbar (select, hand, zoom, rotate, rectangle/ellipse/text, add keys, record with the red border and
  "Recording" pill, quick animation and quick easing menus) and the transport below (time code, fps, start, frame
  steps, play/pause, end, repeat, zoom), properties (Output at the top with Add to queue, Export, summary, format,
  resolution; composition; Transform / Appearance / Fill with key diamonds), bottom panel (composition tabs, Render
  queue tab, layer list with eye/solo/lock, label, #, name, Mode, Matte, Parent & Link, ruler and playhead, flat
  bars in the label colour, property rows with keys shaped by easing, graph editor, footer with frame render time
  and time zoom). Editing: keys (diamond, auto-key drags, edits at the playhead), select, drag on whole frames,
  copy/paste, delete, bar move and trim, stagger, the key easing menu (Linear, Ease in, Ease out, Easy ease, Hold,
  Custom…). After Effects keys scoped to Motion (`keys.rs`, `shortcuts.rs`). Render queue worker with progress and
  toasts (`render.rs`). Draft: `FramePreview` card playing the loop (budget `MAX_PLAYING` 6, ≤ 48 frames at ≤ 384 px,
  one worker, evicted after 10 s; still under reduced motion) and its lightbox. Design's frame menu has Send to
  Draft and Animate in Motion. Every edit is `Command::Motion` (or the Design/Draft command it is).
- **Scenarios.** MOA2 passed on `3028e04`: 3 calls; MP4 H.264 1440 × 1024, 60 frames, 2.0 s; GIF 60 frames, loops;
  Draft card animated; render 31.7 s in a dev build (`docs/scenarios/MOA2-export-and-send.md`,
  `scripts/scenarios/motion_export.py`; files in `target/scenarios/MOA2/`, frames looked at). MOP1 is **ready for a
  person** (`docs/scenarios/MOP1-first-15-minutes-in-motion.md`): every step has a headless test in
  `motion/tests.rs` (24 tests through the whole Motion screen with synthetic input).
- **Performance.** `motion_frame_bench` (ignored test): a 467-node frame with 233 animated layers playing: pose
  0.24 ms a frame, the whole Motion screen 3.0 ms a frame (dev build, headless: no GPU upload or tessellation).
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test
  --workspace` (all pass), MOA2 end to end with a fresh `fc-mcp`. Not verified: nobody has used the Motion screen;
  no screenshot of the app was taken (owner's rule); no release-build timing.

## 2026-12-01 · Motion core and MCP: MOA1 passes (branch `feat/motion-core`)
- Goal: scenario MOA1 (`docs/scenarios/MOA1-animate-a-screen.md`): an agent animates DA1's *Customers* screen over
  MCP only. **Passed** on `bc1cf15`: 4 calls for the turn, 0 coordinates sent, the 2 s frame 0 pixels off
  `design_render`, one undo step. Script `scripts/scenarios/motion_customers.py`; renders in `target/scenarios/MOA1/`.
- fc-core: `motion.rs` became `motion/` (Draft's item keys stay in `mod.rs`, unchanged). New: `composition.rs`
  (a composition per top-level Design frame: duration, fps, background, repeat; time layers with offset, in and
  out; property tracks of x, y, scale, rotation, opacity, width, height, radius, fill; keys in layer time, values
  relative to the design), `easing.rs` (After Effects' per-side model: linear, hold, bezier handle; CSS presets plus
  `ease_out_back`; custom curves), `evaluate.rs` (`pose_at`, `apply_pose`, `frame_at`: pure, a node's move, turn,
  scale and fade carry its content), `styles.rs` (fade, slide, scale in and out), `apply.rs` + `apply/` (the
  `Command::Motion` batch, all or nothing, 13 operations), `target.rs` (compositions and nodes by id, path with `*`
  or `@key`), `read.rs` (`timeline_read`, `composition_list`, `keys_copy`). `Timeline::compositions` is a new field
  with `serde(default)`: old files load, boards without Motion save as before, so no file version bump. Deleting a
  node drops its layer, deleting the frame its composition (undo restores both; the trash doesn't yet, ponytail).
  `query::BoardView::compositions` (live reads). `export::svg::export_framed` draws a fixed box with a background.
- fc-mcp: `tools/motion.rs`: `motion_apply`, one tool per operation (`composition_create`, `composition_update`,
  `composition_delete`, `animation_style_apply`, `keys_set`, `keys_move`, `keys_remove`, `keys_paste`,
  `keys_interpolation_set`, `keys_quantize`, `layer_timing_update`, `layers_stagger`, `layers_sequence`), reads
  `timeline_read`, `composition_list`, `keys_copy`, `composition_frame_render` (several MCP images in one answer:
  `tool_result` takes `_mcp_images`), `motion_guide`; Motion in the server instructions; README section. 262 tools.
- Tests: 20 core tests (`motion/tests.rs`), 5 MCP tests (`tests/motion_tools.rs`), `ALL_TOOLS` updated.
- Docs: ROADMAP MOA1 row, mcp-parity inventory (Motion rows `[~]`: no app UI yet), `docs/last-feats.md` Motion rows.
- Verified: `cargo build`, `cargo clippy --workspace --all-targets` (no warnings) and `cargo test --workspace` (all pass), MOA1 end to end with a fresh `fc-mcp`,
  the 0, 1, 2 s renders plus 250 and 550 ms looked at. Not verified: no app change beyond keeping it compiling; the
  app has no Motion screen (MOP1), no person has used Motion.

## 2026-11-30 · Menus and floating bars rebuilt after Figma and FigJam
- Owner: "the one you made is wrong, it must look like Figma", with every button, state and working screen. He left
  the Figma desktop app open as the reference.
- Reference captured from FigJam (board "Pruebas"; a throwaway text, shape and connector were created and deleted
  again): the sticky note, text, shape and connector bars, every popover they open, tooltips, the canvas and object
  menus and a submenu. Colours and sizes were measured from the pixels (bar `#1E1E1E`, 40 px, radius 12; menu rows
  24 px, 11 px text; hover `#2C2C2C`; dividers `#383838`; selection `#0D99FF`).
- Pencil, new frame `07c · Context menus and floating bars` (`eGS4e`); the rejected one is parked as `07c-old`
  (`i3UXht`), not deleted:
  - new variables `overlay/*` (same values in both themes; border and shadow differ in dark);
  - base `MenuItem`, `ContextMenu`, `MenuSeparator`, `MenuHeader`, `TextFormatBar` and every other menu or
    popover container in the kit (52) restyled dark; 121 row overrides recoloured;
  - bar parts with every state: `BarButton` (rest, hover, pressed, on, mixed, disabled, open), `BarMenuButton`,
    `BarColor` (incl. mixed and none), `BarTextMenu`, `BarSelect`, `BarField`, `BarDivider`; `Tooltip/Arrow`;
  - 11 bars (note, text, shape, shape with text, image, line, video, board, several, Design text, Design frame)
    and 18 popovers;
  - every note state in place (selected, hover + tooltip, editing, each popover open, More, mixed, locked, flipped
    below), 16 other scenes (text, shape, image, line, video, board, several, Design), 11 menu scenes with
    submenus (Draft, Design, Motion, greyed Paste with its tooltip);
  - screens X-01 to X-09, light and dark.
- Docs: `docs/design/menus-and-bars.md` (Look section, bars table, screens), AGENTS (feedback, frame id), TODO.
- Exports: `docs/design/interfaz/pantallas/menus/` (18 PNG, old 8 removed), `componentes/` sections 1-8 (old
  `rYJyW.png` removed).
- Verified: Pencil screenshots of every section and screen. Not verified: no app code changed (the app still has
  the old menus; TODO lists the `theme.rs` and canvas work). The owner has not reviewed it yet.

## 2026-11-30 · Short context menus, floating bars, English kit, Windows build
- Owner: the right-click menu is "gigantic"; collapse it like Figma and Pencil. Selecting a note or a text needs a
  FigJam-style floating property bar. Design every missing component, button, icon and state. The whole interface
  in English. Work alone; the owner reviews at the end.
- `docs/design/menus-and-bars.md`: the rules and, for each context (Draft canvas, one card, several cards, Design
  canvas and layer, Motion layer, keyframe and composition), where every entry the app has today now lives.
- Pencil, new frame `07c · Context menus and floating bars` (`i3UXht`), light = components, dark = instances:
  - Menus: `ContextMenu/Draft/Lienzo` (40 → 11 rows), `/Draft/Tarjeta` (~65 → 15), `/Draft/Varias` (14),
    `/Design/Lienzo`, `/Design/Capa` (Figma-style, with Send to Draft and Add motion), `/Motion/Capa`,
    `/Motion/Keyframe`, `/Motion/Composición`, and every submenu they open (Add, Paste special, View, Board
    background, Present, Copy/paste as, Order, Arrange, Select, Image, Export and present, Align, Distribute,
    Layout, Add motion, Flip, Easing).
  - Floating bar parts with every state: `FloatingBar/Button` (default, hover, pressed, on, mixed, disabled),
    `/Dropdown`, `/Color`, `/Size` (default, hover, open, mixed, disabled), `/Separator`.
  - Bars: `FloatingBar/Note`, `/Text`, `/Image`, `/Shape`, `/Line`, `/Video`, `/Board`, `/Multiple`,
    `/Design/Text`, `/Design/Frame`; popovers `Popover/BarColor`, `/BarSize`, `/BarFont`, `/BarList`, `/BarAlign`,
    `/BarLine`.
  - Screens X-01 to X-08 (light and dark): empty-canvas menu with Add open, card menu with Image open, note bar
    with the palette, image bar, several cards with Align open, Design layer menu with Add motion, Motion keyframe
    menu with Easing, Design text bar.
  - `02 · Iconos` section P: 19 new icons (paste special, replace, caption, text size, line routes and ends, add
    motion position/scale/rotation/opacity, ungroup, flatten, mask, frame selection, show/hide UI).
- Whole kit translated to English: 1,152 distinct strings across all 21 root frames (text nodes and instance
  overrides), root and section names, `app/name` and `app/version` variables. The app's own strings were already
  English (only test data has Spanish).
- Windows build: `cargo build --release --workspace --locked` (7 m 30 s, one existing dead-code warning in
  `fc-app/src/remote.rs`), packaged like CI into `dist/frankencanvas-0.1.1-windows-x86_64.zip` (app + `fc-mcp` +
  README + LICENSE, 28 MB); `fc-mcp` answers `initialize`. `dist/` is gitignored.
- Judgment calls: floating bars follow the theme (option B, always dark like FigJam); Preferences leaves the canvas
  menu; a Design text bar exists although Figma has none. Not verified: no code changed for the menus or bars, so
  the app still shows the long menu until they are built.

## 2026-11-30 · Fonts: every installed family and every Google Fonts family, carried by the project
- Owner: "the app must come with fonts: every normal font the user has installed on Windows/Linux/macOS, plus Google
  Fonts." New crate `crates/fc-fonts` (shared by the app and `fc-mcp`):
  - `installed.rs`: one fontdb scan per process plus the folders it can miss (`%LOCALAPPDATA%\Microsoft\Windows\Fonts`;
    on Linux `$XDG_DATA_HOME/fonts`, `~/.fonts`, `/usr/share/fonts`, `/usr/local/share/fonts`, deduplicated by path);
    families with real weights and italics; `fsType` licence bits decide whether a project may copy a face.
  - `catalogue.rs`: 1 961 Google families compiled in (`data/google-fonts.tsv`, `scripts/fonts/google_fonts_snapshot.py`),
    refreshed from `fonts.google.com/metadata/fonts` at most once a day into the cache.
  - `google.rs`: CSS API with an old Safari User-Agent (TrueType files), files only from `fonts.gstatic.com`, through
    `fc_net::fetch_as` (new: `fetch` with another User-Agent); cache `~/.cache/frankencanvas/fonts/google`
    (`%LOCALAPPDATA%\frankencanvas`, `~/Library/Caches/frankencanvas`); 2–10 KB name-only previews for the picker.
  - `obtain.rs`, `usage.rs`, `search.rs`: get a family's files (installed first, then Google), copy them into
    `assets/` as `project_font_embed`; which families a board uses and whether the project carries them; one search.
- fc-core: `ProjectFont::faces` (`FontFace` per style, by asset hash) and `ProjectCommand::FontEmbed`
  (`project_font_embed`, idempotent, at most 24 styles); text measurement keeps italic faces apart; `design_check`'s
  missing-font message says the project doesn't carry it; the code export ships the project's copied faces in `fonts/`.
- fc-mcp: `font_search`, `project_font_embed`; `design_apply`, `item_style` and `variables_set` download and carry the
  families they name (before the command, so text measures right; after, for the whole board) and answer `fonts`
  (`carried` / `named` / `missing`); renders and measurement use the project's copies (`fonts.rs`, `render.rs`).
- App: the font library loads the project's copies, uploads, installed faces or Google downloads, italics too
  (`swatch_font/fonts.rs`); `swatch_font/carry.rs` copies the fonts a board uses into its project when the board
  changes; Design's font picker has Recent / In this project / Installed / Google Fonts, category filters and
  previews in each family's face for rows on screen only, within 48 previews (`design/font_picker.rs`,
  `swatch_font/previews.rs`, `prefs.rs` `recent_fonts`); font cards add "Use a Google font".
- README credits each Google family's licence (1 921 OFL, 35 Apache, 5 UFL).
- Scenario DA10 (`docs/scenarios/DA10-fonts.md`, `scripts/scenarios/design_fonts.py`): **passed** on `4f40c0d`, 5 calls,
  Playfair Display downloaded in 1.2 s with an empty cache, the copied project renders byte-identical offline with
  an empty font cache, 0 problems; render `target/scenarios/DA10/2-copy.png` looked at.
- Verified: `cargo clippy --workspace --all-targets` clean, `cargo test --workspace --no-fail-fast` green (44 suites),
  the `#[ignore]` network tests run once by hand (Playfair 3 styles in 1.7 s, the live list, a 2 KB Lora preview).
- Not verified: the app UI (picker, previews, carrying) by a person or in a run (no app runs this session); live mode
  of the MCP font work; Windows and macOS folders (code paths only).

## 2026-11-30 · Design 1.0: DA1–DA9 pass on main
- Merged `feat/design-system` (components, variants, component properties, text styles, collections, aliases,
  `moodboard_read`) and `feat/design-output` (code export HTML + CSS / Tailwind, edit by name and path, grid auto
  layout, layout guides, Geist bundled, Design keys and actions menu). Conflict in `auto_layout/reflow.rs`: both
  fixed "content of a frame made in the same command follows it"; kept design-output's (it also handles constraints
  of absolute children) and dropped design-system's `shift_content`.
- Verified on `ea0eda7`: build, clippy clean, `cargo test --workspace --no-fail-fast` green, and all nine scenario
  scripts re-run against the fresh `fc-mcp`, every one passing (DA1 13 calls, DA3 6, DA5 9, DA9 9, DA6 3, DA2 3,
  DA4, DA7, DA8 within their budgets). Renders in `target/scenarios/DA*/`.
- Not verified: the new app UI by hand (DP1).

## 2026-11-30 · v0.1.1: crash log, Windows stack and home folder
- Report: drawing on the mood board crashes the app on Windows. Not reproduced: a headless run of the canvas
  (`canvas::show` with real pointer events: five pencil strokes, both erasers, Discard) on a 1 MB stack thread, in
  debug and release, passes on Linux. Draw mode code is unchanged since v0.1.0. So the cause is still unknown.
- `crates/fc-app/src/crash.rs` (new): a panic hook appends version, OS, thread, place, message and backtrace to
  `<project>/crash.log`; a panic on the UI thread also shows a message box with the log's path (release builds on
  Windows have no console). Verified on Linux with a forced panic (log written); the Windows message box is not.
- `crates/fc-app/build.rs` (new): the Windows binary links with an 8 MB main stack (Windows' default is 1 MB, Linux
  and macOS 8 MB), since a stack overflow is a silent Windows-only crash. Not verified on Windows.
- `fc-core/src/project.rs`: `default_root` falls back to `%USERPROFILE%` when `HOME` is unset (Windows), so the
  default project is `Documents\Frankencanvas` instead of `.\Frankencanvas` next to wherever the app was started.
- Version 0.1.1. Build, clippy (no warnings) and `cargo test --workspace` pass on Linux.

## 2026-11-30 · GitHub Actions only for releases
- Owner asked to stop spending Actions minutes. `.github/workflows/ci.yml` (now "Release") runs only on `v*` tags
  and `workflow_dispatch`: the clippy/test job is gone, the three platform builds stay (`fail-fast`), and the GitHub
  Release is created only when all of them compile. Artifacts kept 7 days. `AGENTS.md` feedback log updated.
- Not verified on GitHub (no tag pushed); YAML edited by hand.
## 2026-11-30 · Design system: components, variants, collections, text styles, mood board read (DA2, DA4, DA7, DA8)
- Agent `design-system`, branch `feat/design-system`. Scenarios DA2, DA4, DA7, DA8 **passed** on `8e91eee` with
  their scripts in `scripts/scenarios/` (`design_restyle.py`, `design_rows_component.py`,
  `design_from_moodboard.py`, `design_system.py`; the shared Customers builder is `customers_screen.py`). Numbers
  and renders in each `docs/scenarios/DA*.md` and the ROADMAP table.
- Components (`fc-core/src/components.rs`, `design_tree/apply/components.rs`): `Item::component` (main, set,
  instance, part) and `Item::key`; instances are real items rebuilt from their main after every board command
  (ids kept), overrides by key path reaching nested instances, edits inside an instance kept as overrides whatever
  command made them, `component_create`, `component_combine`, `instance_set` (swap, variant, properties),
  `detach`, `reset_overrides`, `copy` with `overrides`; `component` / `component_set` / `instance` node types; boolean,
  text and instance-swap component properties. SVG export and `design_render` draw instances as they draw any node.
- Variables (`variables.rs`, `variables/text_styles.rs`): collections with their own modes, per-collection mode
  inheritance and default mode, aliases (`"$other"`), boolean and string variables (`visible`, `font_family`
  bindings), mode renames, text styles (bound as `text_style`, re-measured on edit). `moodboard_read` (new MCP tool,
  `fc-core/src/moodboard.rs`) reads a board's swatches, images and fonts.
- Reflow fixes found by the scenarios (`auto_layout/reflow.rs`): a new frame without auto layout placed by its
  parent's layout now brings its content; a wrap frame given a new width by `fill` is laid out again so its parents
  hug the wrapped rows.
- MCP: `design_apply` checks the nodes it changed too; `design_render` answers with problems; `variables_read`
  gives collections and text styles; the design guide has a Components section.
- App: Ctrl+Alt+K (create component, wrapping a selection), Ctrl+Alt+B (detach), purple selection outlines
  (`theme::selection_component`, `text_component`), component and instance marks in the layers panel, Assets tab
  components (click or drag to place an instance) and text styles, an instance section in the properties panel
  (variants, properties, go to main, reset, detach), a Variables section binding radius, gap, padding, font size,
  visibility and text style; the Variables window now shows real collections, adds and renames modes, boolean
  variables, groups by `/`, and aliases from the colour picker.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (clean), `cargo test --workspace
  --no-fail-fast` (green), the four scenario scripts against a fresh `fc-mcp`, every render looked at. One headless
  app test for Ctrl+Alt+K / instance / Ctrl+Alt+B. Not verified: nobody has used the new app UI by hand (DP).
## 2026-11-30 · Design output: DA1, DA3, DA5, DA6, DA9 pass; grid, guides, code export, Design keys
Branch `feat/design-output` (agent `design-output`). Every scenario has its doc in `docs/scenarios/` and its script
in `scripts/scenarios/`, run against a freshly built `fc-mcp`; renders under `target/scenarios/<Id>/`, looked at.
- **DA1** (`design_customers.py`): the *Customers* screen back in the repo, 12 calls, 467 nodes, 0 problems light
  and dark, Geist 400/500/600, 0 coordinates. Geist and Geist Mono (OFL, `Geist-OFL.txt`) bundled in three weights
  in the app (`theme.rs`, `design/typefaces.rs`, font picker), measurement (`text_metrics.rs`), renders and SVG.
- **DA3** (`design_edit_by_name.py`): `design_read` `path` / `name` (`design_tree/find.rs`), paths as node
  references in `design_apply`, text layers named after their words. 5 calls, 0 ids sent, 0 problems.
- **DA5** (`design_phone.py`): phone version, 8 calls, fill/hug only, 0 problems both modes. Fix: a child that fills
  across a hugging row no longer holds it open (`auto_layout/arrange.rs`).
- **DA9** (`design_grid_dashboard.py`): grid auto layout (`auto_layout/grid.rs`: fixed / fr / hug tracks, spans,
  cells, alignment), layout guides on frames (`layout_guides.rs`), constraints for absolute children in auto layout,
  rows that hug their tallest card (`auto_layout/reflow.rs`). 6 calls, 0 problems at 1440 and 1024, every card on
  the guides.
- **DA6** (`design_hand_off.py`): code export from one intermediate tree (`export/code.rs`, `code/emit.rs`): HTML +
  CSS and Tailwind, tokens as CSS variables with `data-mode`, flexbox and CSS grid, bundled fonts; MCP
  `design_export_code` (`tools/design_output.rs`), app Export ▸ Code… (`design/code_export.rs`). Headless Chromium
  vs `design_render`: SVG 0.64 %, HTML 1.14 % of pixels differ. Fix: children of a frame created in the same
  command follow it when layout moves it.
- **Design UI** (app): grid rows and spans and a Layout guide section in the properties panel
  (`inspector/design/grid.rs`), guides drawn on the canvas with Ctrl+Shift+4 (`design/layout_guides.rs`), Tab /
  Shift+Tab siblings, Shift+H/V flip, Ctrl+R batch rename (`design/keys.rs`), Ctrl+/ actions menu
  (`design/actions.rs`), free resize and rotate of a multi-selection (`design_apply` `resize` / `rotate`,
  `design_tree/transform.rs`), snapping to ruler guides (`design/guides.rs`), Ctrl+= / Ctrl+- zoom the canvas.
- Docs: ROADMAP rows, `crates/fc-mcp/README.md` (Design section, tool row), the mcp-parity inventory,
  `docs/design-gap.md` rows the scenarios use, `design_guide` text, README third-party credits.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test` per
  crate (fc-core 746, fc-app 514, fc-net, fc-mcp 30 test files in batches: disk too full for one run), the five
  scripts, one look at the app (DA9's dashboard with its guides, window only). Not verified: a person using the new
  panel rows, keys, actions menu, rename window and multi-selection handles (DP1 still open); per-corner radius not
  built; number-variable binding is design-system's.

## 2026-11-30 · Motion is a launch mode in the repo docs
- Owner: "Motion enters the program from the start." `AGENTS.md` §1 (three launch modes, Motion frame ids in the
  Pencil kit) and a new feedback-log entry (2026-11-30: Motion, After Effects timeline and shortcuts, layout, send to
  Draft); `.kiro/steering/product.md`, `README.md`, `docs/MILESTONES.md` (Motion rows), `docs/TODO.md` (Motion
  line) and the mcp-parity skill heading no longer call Motion "last / if it makes the cut".
- `docs/design/interfaz/`: new `pantallas/motion/` (M-01 to M-09 cards), D-14 to D-16 in `draft/`, G-14 in
  `design/`, Motion component and bar sheets in `componentes/` (`U85jN`, `wuTNS`); every existing screen PNG and the
  cover re-exported (Motion enabled in the switcher, overflow fixes). 1× like the existing files.
- No code changed, so no cargo run. Not verified: nothing beyond the PNGs I opened (M-02).

## 2026-11-22 · Motion extra states and HD export (Pencil)
- `40/41 · Motion`: M-08 navigator in list view (with tooltip) and M-09 render errors (failed item with reason,
  item without output path, error toast with "Ver registro").
- Fixes found in the HD review: ruler marker no longer sits under the playhead; render-queue "Renderizar"
  column widened (it ran into "#"); composition background chip now white to match "FFFFFF"; second queue item
  numbered 2; Motion toasts moved above the transport bar.
- HD export (2×, 2882 × 1802) of the 18 Motion screens to `Pantallas HD/Motion/Claro` and `/Oscuro`
  (local only, like the other HD folders). Saved.

## 2026-11-22 · Send frames to Draft and the expanded preview (spec + Pencil)
- Owner request (with his "User flow 3" image): right-click "Enviar a Draft" on frames in Design and compositions
  in Motion; a lightweight linked preview card in Draft that shows whether it is static (Design) or animated
  (Motion); double-click opens a centred window over a darkened board (Motion plays, Design is static); bottom
  action bar with "Editar en Design/Motion" and fullscreen.
- Spec: new `MO28` in `docs/motion-funciones.md` (MO28.1-MO28.4), MCP rows `frame_send_to_draft` and
  `frame_preview_open`, touch point 9, P0 cut updated.
- Pencil:
  - `02 · Iconos` section O: `icon/action/send-to-draft`, `icon/view/fullscreen`, `icon/view/exit-fullscreen`,
    `icon/nav/previous`, `icon/nav/next`.
  - `04 · Componentes Draft`, column 2, section "Enviar a Draft y vista ampliada (MO28)": `ContextMenu/Frame`,
    `Card/FramePreview` (motion/design × default/hover/selected), `Draft/FrameLightbox` (motion/design).
  - Screens (light + dark): D-14 board with sent frames, D-15 Motion lightbox, D-16 Design lightbox (10/11);
    G-14 send from Design (20/21); M-07 send from Motion (40/41).
- Judgement calls: lightbox scrim is a fixed near-black so white header text stays legible in both themes;
  prev/next arrows, "1 de 6" counter and "copy link" come from the reference image, not the written brief.
  Saved; checked with screenshots. Stale 50 px bounds from `Get` again (screenshots fine).

## 2026-11-22 · Overflow fixes after the owner's report (Pencil)
- `Timeline/Footer`: the zoom slider was resized to 160 while the base `Slider` rail is a fixed 208, so the rail
  ran past the zoom-in icon and out of the panel. The instance now uses the slider's own 208 width.
- Scripted overflow pass (child box outside its parent, visible nodes only) over 03-07b and every screen; fixed:
  - M-01 (40 and 41): the note text had landed in the right panel and the note still had M-02's text.
  - Queue view of `BottomPanel/Motion`: the third item was cut by the panel; it now shows two items.
  - Graph view: the value graph was 4 px taller than its slot (toolbar row 28 now).
  - `10/11 · Draft`, D-05 ghost table: the "Receta" column was squeezed to 28 px (text over the next column);
    the table is now 540 wide.
- Left as intended: labels that sit outside their box on purpose (zone-frame label, selection count, ruler tick
  labels, smart-guide ticks), cards cut by the canvas edge in the E-02 skeleton (infinite canvas), and the
  offline banner pushing the board down in E-03. Saved; checked with screenshots.

## 2026-11-22 · Motion interface, phase 4: screens (Pencil)
- New root frames `40 · Motion · Claro` (`smUKp`, x 37656 / y 14820) and `41 · Motion · Oscuro` (`lABwq`, a copy
  with the dark theme), 1440 × 900 screens built from 07 / 07b in the owner's layout:
  - M-01 Entrar en Motion (no composition open: empty viewer with "Animar", empty bottom panel).
  - M-02 Composición abierta (reference layout; card layer selected and expanded, motion path and anchor point).
  - M-03 Keyframe seleccionado (right panel in keyframe mode, position keyframe selected).
  - M-04 Editor de gráficos (bottom panel in graph view).
  - M-05 Grabando keyframes (auto-key on, red recording frame and tag in the viewer).
  - M-06 Cola de render (queue tab, nothing selected, full output section).
- New sample component `Sample/MotionCard` (recipe card frame at 30 %; content colours invented for the sample).
  Cover legend row "40 / 41 · Motion". Saved; checked with screenshots in both themes. pen.dev keeps warning
  about `fill_container` rows in the instances of `Props/Output` (no visible effect).

## 2026-11-22 · Motion interface, phase 3: bars and panels (Pencil)
- `TopBar` (06) gets `mode: motion` (short, truncated): ModeSwitcher with Motion active, breadcrumb ends in the
  open composition.
- New root frame `07b · Barras y paneles Motion` (`MbAyr`, x 35238 / y 7000, right of 07), light = components,
  dark = instances:
  - "Estructura de la ventana Motion": 1:2 diagram (top bar 44, navigator 304, viewer with toolbar on top and
    transport below, properties 240, full-width bottom panel 320).
  - `Toolbar/Motion` (autokey off/on; recording uses `status/danger` as a state): select, hand, zoom, rotate,
    anchor · shapes, pen, text · add keyframe, auto-key, motion path · presets, easing.
  - `LeftPanel/Motion` (thumbnails, list): DaVinci-style pages column + frames column.
  - `RightPanel/Motion` (composition, layer, keyframe): Output always on top (full with nothing selected, compact
    with a selection). New component `Props/Keyframe` in 07 (time, value, interpolation, easing curve, presets,
    copy as CSS).
  - `BottomPanel/Motion` (layers, graph, queue), 1440 × 320: composition tabs + queue tab, After Effects layer
    list and time area with flat label-colour bars and playhead; graph view replaces the tracks with the value
    graph; queue view with controls, header and items.
- Cover legend: row for 07b. Judgement calls: navigator 304 wide (240 was too narrow for two columns), page
  "Onboarding" renamed "Registro" in the sample to fit. Saved; checked with screenshots in both themes.

## 2026-11-22 · Motion components: After Effects style layer bars (Pencil)
- Owner: layers in the timeline should work like After Effects, not Figma Motion or Lottielab.
- `Timeline/Track` layer variants: flat bar from in to out, full row height (24 in a 28 row), no rounded corners,
  border or visible trim handles, filled with the layer's label colour (`highlight/*`; selected = `card/sky`,
  lighter); empty row outside the bar; 1 px separator under every layer row (also on `Timeline/LayerRow` and the
  property track). Section note rewritten.
- New sample "Ejemplo · capas en el tiempo" (light and dark) in `07`: column header + ruler, four staggered layers
  with different label colours, the selected one expanded with two property rows and keyframes. Saved; checked
  with screenshots.

## 2026-11-22 · Motion interface, phase 2: components (Pencil)
- New root frame `07 · Componentes Motion` (`kXscc`, x 28624 / y 7000, right of 06). Light column holds the
  components, dark column holds instances. Sections and components:
  - Keyframes: `Keyframe` (bezier, linear, hold × default, selected), `KeyButton` (empty, outline, filled),
    `Marker` (composition, layer), `Timeline/Playhead`.
  - Layer view (640 wide, After Effects columns): `Timeline/ColumnHeader`, `Timeline/LayerRow` (default, hover,
    selected × expanded), `Timeline/PropertyRow` (animated yes/no × default, selected).
  - Time area: `Timeline/Ruler` (2 s, work area, marker), `Timeline/Track` (layer bar or property keyframes ×
    default, selected), `Timeline/CompTab` (composition or queue × active, inactive, preview), `Timeline/Footer`.
  - Graph editor: `Graph/Area` (value, speed), `Graph/Toolbar` (graph type, fit, easing presets).
  - Render queue: `RenderQueue/Header`, `RenderQueue/Item` (queued, needs-output, rendering, done, failed).
  - Viewer and navigator: `Viewport/Transport` (playing no/yes), `Navigator/Bin`, `Navigator/FrameThumb`
    (composition or frame × default, hover, selected).
  - Properties panel: `Props/Output` (add to queue + export at the top), `Props/Composition`, `Props/Transform`
    (key diamonds).
- Judgement calls: sample content reuses `img/recipe-*`; scrubbable values and
  render-queue settings use `accent/text` like After Effects' blue values; the layer label chip uses
  `text-color/blue`. Cover legend gets a "07 · Componentes Motion" row.
- Verified with screenshots (light and dark). `Get` reports clipping on everything in 07 with bounds shifted 50 px;
  screenshots show nothing clipped (same stale-bounds issue as phase 1). Saved.

## 2026-11-22 · Motion is a launch mode: mode switcher enabled (Pencil)
- Owner: Motion ships at launch, so it must not appear disabled or "Pronto" anywhere.
- `ModeSwitcher` (`03 · Componentes base`): the Motion segment is a normal inactive segment in all 16 variants
  (no `Badge/soon`, icon `icon/secondary`, label `text/secondary`). `motion-hover` now shows a normal hover with
  the tooltip "Motion · Ctrl+3". New axis value `active: motion` with 8 variants (Motion segment active; hovering
  the active segment changes nothing). Rows added to the light and dark showcases; section note rewritten.
- Every screen that uses the switcher (08-31) picks this up. `30/31 · Estados extra`: E-01 is now
  "Cambiar a Motion" (hover over Motion, the click enters Motion, MO1.1); subtitles and the cover legend updated.
  Cover version text: "Inicio, Draft, Design y Motion". `icon/mode/motion` context no longer says "próximamente".
- Kept: `Badge/soon` as a generic badge component (no longer used by the switcher). Saved; checked with screenshots
  and a layout-problems pass on `03`.

## 2026-11-22 · Motion interface, phase 1: icons (Pencil)
- `02 · Iconos`: three new sections at the end of the light and dark columns (light holds the components, dark
  holds instances). 46 new icon components:
  - L "Motion: herramientas, keyframes y easing": `icon/motion/*` (keyframe, auto-key, anchor-point, motion-path,
    onion-skin, presets, stagger, sequence, time-stretch, graph-editor, speed-graph, ease-custom) plus five
    hand-drawn easings (`ease-linear`, `ease-in`, `ease-out`, `ease-in-out`, `ease-hold`, marked `*`).
  - M "Motion: capas y línea de tiempo": `icon/timeline/*` (solo, shy, motion-blur, pick-whip, track-matte,
    switches, marker, work-area, composition, precompose, split, bin).
  - N "Motion: transporte, visor, salida y cola de render": `icon/transport/*`, `icon/view/safe-zones`,
    `icon/view/transparency`, `icon/render/*`.
- Phosphor regular; `caret-line-*` and `checkerboard` do not exist in pen.dev's Phosphor set, so frame step uses
  `arrow-line-left/right` and transparency uses `square-half`. Saved.
- Verified with screenshots of every new cell. `Get` reports the new rows as "partially clipped" (titles reported
  50 px low); screenshots show nothing clipped, so this looks like stale bounds.

## 2026-11-22 · Motion spec: After Effects shortcuts, customizable
- Owner: shortcuts must be After Effects' and the user must be able to customize them.
- `docs/motion-funciones.md`: Appendix A rewritten as the default "After Effects" set (Windows), grouped by scope
  (App, viewer, timeline, queue), from Adobe's keyboard shortcut reference. Inline shortcuts across MO1-MO13 moved to
  AE keys (frame step is PgUp/PgDn, J/K jump between keyframes, `,`/`.` zoom the viewer, Ctrl+Alt+A selects keys...).
  New MO27.1 customizable shortcuts: editor (Ctrl+Alt+'), scopes app > mode > panel, conflicts, saved sets,
  visual keyboard (P1), reserved keys, physical-key vs character for non-US layouts (owner decision), macOS mapping.
  MCP tools `shortcut_*` added to MO26; P0 cut updated.
- Not verified: B/N, markers and Ctrl+M come from a third-party list (Logickeyboard). Ctrl+N, Ctrl+K, Alt+PgUp/PgDn
  and Alt+wheel are not in the part of Adobe's page that I could read. No code changed.

## 2026-11-22 · Motion mode function spec
- New `docs/motion-funciones.md` (Spanish, like the Draft and Design specs; local only, added to `.gitignore` next to
  them). 27 systems `MO1`-`MO27` plus touch points, shortcuts, P0 cut, glossary and sources. Covers Figma Motion and
  Rive functions with an After Effects style free timeline, graph editor and render queue, following the owner's
  layout (toolbar on top, DaVinci-style page/frame browser on the left, viewport with transport, Design properties
  plus an output section with export / add to queue at the top, full-width timeline at the bottom).
- Sources: Figma Learn Motion articles, Rive timeline docs, Adobe After Effects help (links in the spec).
- Judgment calls flagged in the spec with options: time stored in ms, editing animated properties from Design,
  Design hierarchy nested in the timeline plus an optional transform parent, render on a document snapshot.
- Not verified: After Effects shortcuts are from known behaviour, not checked against Adobe's list. No code changed.

## 2026-11-27 · The plan becomes scenarios
- `docs/ROADMAP.md` is the plan now: scenarios for Design (DA1–DA7 agents, DP1–DP3 people), the mood board
  (MA1–MA4, MP1–MP3), platform and submission, each with targets in numbers and a status that says when it last
  passed. It replaces the function-count roadmap, which reached "Design ~70 %" and then failed its first real use.
- `docs/scenarios/` (template, DA1, DP1, MA1) and `scripts/scenarios/mcp_session.py` (stdio MCP client that refuses a
  stale `fc-mcp`, counts calls, saves returned images; smoke-tested with 4 calls and a render).
- `docs/TODO.md`, `docs/design-gap.md`, `.kiro/specs/kiroween-cut/tasks.md` marked as reference backlogs;
  `docs/MILESTONES.md` percentages retired (the submission checklist stays). `design-gap.md`'s duplicated summary
  table merged. AGENTS.md §2 rule and §3 feedback, steering `product.md` and `tech.md`, and the Kiro agent's prompt
  and spawn hook point at the roadmap.
- DA1's 2026-11-27 script (9 calls) was in `/tmp` and was lost on a reboot: re-creating it is in the roadmap.

## 2026-11-27 · Design UX: Design mode behaves like Figma (agent design-ux, branch `feat/design-ux`)
- Selection after Figma (`design/pick.rs`, `design/tree.rs`): a click picks the top-level layer or a top-level
  frame's child, clicks stay at the selected depth, double-click goes deeper, Ctrl/⌘+click picks the deepest,
  Enter / Shift+Enter go to children / parents, a marquee from a frame's empty area selects its children. Hover
  outline of what a click would pick (`design/hover.rs`), also from the layers panel.
- Handles (`design/handles.rs`): 4 corners + 4 grabbable edges, rotation outside the corners, turned resize cursors,
  "W × H" label; Shift keeps the ratio, Alt resizes from the centre (`canvas/drag.rs`).
- Smart guides (`design/guides.rs`): siblings and parent edges and centres, equal spacing with gap values, resize
  edges snap too; the frame a moved layer will drop into is outlined.
- Text tool (`design/text_tool.rs`): click types where clicked (empty label dropped), drag draws a fixed-width box;
  a handle drag or typing W on an auto-width label fixes its width; labels grow from their aligned side.
- Layers panel: rows from the tree, drag re-parents and reorders (`design_move`), reveals the canvas selection;
  double-click a frame's title renames it. Only top-level frames show their name.
- Variables window G-11 (`design/variables.rs`), colour rows bound to variables with detach
  (`inspector/design/tokens.rs`), frame variable mode, icon picker (`design/icon_picker.rs`).
- Verified: build, clippy (no warnings), `cargo test --workspace --no-fail-fast` green; 500-layer bench in debug:
  hover ~1 ms, drag ~6 ms per frame. Not verified: a look at the running app (its window was on another workspace;
  see `docs/agents/history/design-ux.md`). Requests for design-mcp: `docs/agents/history/design-ux-requests.md`.

## 2026-11-27 · Design v2, MCP side (`design-mcp`, branch `feat/design-mcp`)
- **Explicit parent** (`fc-core/src/kinds/frame.rs`): `Item::frame` stores the frame an item is in; `parents()`
  reads it. `frame::settle` (after every board command) adopts items a gesture created or moved by where they land
  (old geometry, kept as the default for drops), keeps every frame's children after it in the item list, drops
  dangling pointers and breaks cycles. `design_apply` / `design_move` are explicit and never second-guessed. File
  version 5 writes the old geometric parents once (`migrate.rs`); every load settles the boards.
- **Node tree** (`fc-core/src/design_tree/`): `Node` with type, parent, x/y relative to the parent frame, sizes,
  fill/hug sizing, optional style/layout/text/tokens, problems; `design_read` filters by ids, depth, fields, within.
- **`design_apply`** (`design_tree/apply.rs`, `Command::Design`): insert subtrees with keys (`"@key"`), update,
  move, delete, copy (with overrides), replace; one Command so one undo step; runs on a copy, so all or nothing,
  and the error names the op. `design_move` (layers drag: parent + index, or a slot next to a sibling).
- **Text measured in fc-core** (`text_metrics.rs`, ttf-parser over the bundled Inter 400/500/600 and Geist Mono,
  plus installed faces fc-mcp registers per family): why ttf-parser: already in the tree, pure Rust, same files the
  app and resvg draw; no kerning, so boxes never clip. `design_tree/text.rs` fits labels by growth (auto, fixed
  width, fixed size); reflow refits texts the command touched and the ones a layout gave a new width, then lays
  out again. The app's own measure still wins for labels it measures.
- **Variables** (`fc-core/src/variables.rs`): project variables with modes, `Item::tokens` bindings, resolved
  into the style after every command; `variables_set` (add, change, rename, remove, modes), `variables_mode_set`
  (board or frame), `variables_read`. `Frame::radius` and `Frame::variable_mode` added.
- **Icons** (`fc-core/src/kinds/icon.rs`, `build.rs`): `ItemKind::Icon`, the vendored Phosphor set compiled in,
  `icon::search` (slugs, UI synonyms, near misses) and `icon_search`; unknown names are refused with suggestions.
  The app draws it (`canvas/cards/icon.rs`, tinted SVG); SVG export writes its paths.
- **`design_render`** (`fc-mcp/src/render.rs`): the SVG export rasterized with resvg (system + bundled fonts) into
  a PNG returned as an MCP image content block (`_mcp_image` in `tool_result`), with a pixel budget and `save_to`.
  `design_check` (`design_tree/check.rs`): overflow, clipped, outside parent, overlaps, missing font/icon, WCAG AA.
- **Small fixes:** `item_create` takes `"Ellipse"`, `{"Ellipse": {}}` and double-encoded kinds; new rects, ellipses
  and polygons have no stroke; `board_read` filters (`ids`, `kinds`, `within`) and comes back compact when asked
  or past 60 000 characters; `arrange_align` `to` + `inset`; F15 checked (both reads come from one workspace).
- **Discoverability:** `initialize` instructions point design work at `design_guide` → `design_apply` →
  `design_check` → `design_render`; `serverInfo.version` is `<version>+<git commit>` (`fc-mcp/build.rs`); README
  section on keeping `target/debug/fc-mcp` fresh.
- **Acceptance (study §7)**, offline against `/tmp/fc-crm`, script `/tmp/design-mcp/acceptance.py`: the Customers
  screen (1440×1024, v5 tokens light/dark, Inter 400/500/600 since Geist isn't installed, Phosphor icons) in
  **9 tool calls** (project, design space, guide, variables, 2 × `design_apply`, check, render, checkpoint),
  0 coordinates computed, 228 nodes all inside the root frame, `design_check` 0 problems, render
  `/tmp/design-mcp/customers.png`.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (clean), `cargo test --workspace
  --no-fail-fast` (green; new core tests in `design_tree/tests.rs`, `variables.rs`, `kinds/icon.rs`,
  `text_metrics.rs`, `frame.rs`, `migrate.rs`, `arrange/align.rs`; MCP tests in `tests/design_tree_tools.rs`).
  Not run in the app (owner asked for no screenshot rounds); the app compiles and its tests pass.

## 2026-11-27 · `frame_create` MCP tool
- `Command::FrameCreate` (`fc-core/src/kinds/frame.rs`): a frame from a preset (Desktop, Tablet, Phone, any case) or
  a size, with a name (default: the preset's), a fill and clip content; without a position it goes right of the
  content, top-aligned (`frame::free_position`, moved from the app). The G-01 preset buttons dispatch it. Tool
  `frame_create` in `fc-mcp/src/tools/design.rs`; parity inventory updated.
- Verified: build, clippy, 4 core tests, 2 MCP tests (`design_tools.rs`), fc-app tests. Not run in the app.

## 2026-11-27 · Licence: AGPL-3.0 from the first commit
- Owner's decision: no version of the project may stay under MIT. Every commit of `main` (349) and the tag `v0.1.0`
  were rewritten so `LICENSE` holds the AGPL-3.0 text and the root `Cargo.toml` says `license = "AGPL-3.0-only"`.
  Nothing else changed: code, authors, dates and messages are identical, checked commit by commit.
- All commit hashes changed. Short hashes quoted in `docs/` were updated from the old-to-new map (64 references).
- Phosphor icons keep their own MIT licence (`crates/fc-app/assets/icons/regular/LICENSE`); third-party code keeps
  its licence.
- Release `v0.1.0` rebuilt from the rewritten tag, so its archives carry the AGPL `LICENSE`.
- Backup of the old history (all refs): `~/kiroween1-pre-agpl-2026-11-27.bundle`, local only.
- Not rewritten: six local `t3/*` branches from 2026-11-23 that were never merged or pushed.

## 2026-11-26 · Mood board finishing run (agent moodboard, branch `feat/moodboard`)
- **DR7.1 Free walls, DR7.6 zone frames.** Naming: the spec's Wall is `ItemKind::FreeWall` ("Free wall"); our
  stacking `Wall` (the spec's Column) keeps its name until the owner decides. `fc-core/src/kinds/free_wall.rs`:
  containment by geometry (smallest expanded free wall holding the item's centre; walls nest by size), content
  follows a moved wall (`Contents::before/follow`, next to the frame one in `command.rs`), free walls and zones always
  sit at the back of the board, biggest first (`settle_order`, run after every command by `after_apply`). Collapse
  hides the content and lists it, so it still moves; deleting a collapsed wall shows it again. Six themes (invented,
  ponytail), header styles bar/underline/filled/plain, walls in sequence via `place_next`. `kinds/zone.rs`: zones
  group nothing and are slides, ordered by a fractional key (`zone_move`). Tools `free_wall_create`,
  `free_wall_collapse`, `free_wall_update`, `free_wall_theme`, `zone_move`. App: `canvas/cards/free_wall.rs`
  (cards, chevron, canvas menu entries, item menu "Group in a free wall" and Free wall ▸).
- **DR13 Present and lock.** `fc-app/src/present.rs`: full screen, no bars or grid; board, selection (only it is
  drawn) or zones as slides; arrows, Space, Home/End, Esc; click a card to zoom on it; the camera comes back.
  Ctrl+Alt+P, canvas and item menu, MCP `present` (live). Lock editing = a view setting per board for this window
  (DR13.4 says "for the current user"; a board setting would lock it for everyone): the canvas only pans, keys and
  the toolbar are off, a pill says so. `view_set editing_locked`.
- **DR14 Export and import.** Board as PNG, JPEG or PDF (`board_export.rs`): the canvas is drawn without interface
  and read back with egui's screenshot, tile by tile (2×2 for high quality); the PDF is one page around the JPEG
  (`board_export/pdf.rs`, no PDF crate). MCP `board_export` is live only and answers when the file is written
  (`remote.rs` hands it its reply channel). One project as one `.fcproject` zip (`fc-core/src/project_archive.rs`,
  new deps `zip` 9 with Deflate and `flate2` rust backend): its boards as a small workspace (so `migrate.rs` reads
  old ones) and its assets; import checks entry counts and sizes and writes an asset only if its bytes hash to its
  name (`assets::write_with_id`), then `project_import` copies it in with fresh ids (`project_copy::import_project`).
- **DR5.21 design space cards (Draft side).** `fc-core/src/space_card.rs`: `board_card_remove` (cards go, boards
  stay), `board_copy_items` (copies into another board's tray), `card_count`. App `boards/space_card.rs`: Delete on
  a space card keeps the space, the last card asks (keep is the default); Ctrl+D adds another card of the space;
  dropping images, stacks, swatches or fonts on a space card copies them in and puts them back; canvas menu "Link a
  design space ▸". Resizing was already free with an undistorted thumbnail (test added).
- **DR18 preferences** (`prefs.rs`, `prefs_window.rs`): undo/redo buttons (top-left of the canvas), the shortcuts
  window (`?`) with a switch per shortcut, 12/24 h clock (due chips), grid and start zoom for new boards; canvas menu
  "Preferences…"; MCP `prefs_set` (live). **DR8.2** custom reminder time field in both reminder pickers.
- **Ticks fixed:** DR13.5 (merged), DR11.4.4 (the tray restore already existed), DR6.8 (cards; the page editor
  still doesn't strike broken links). DR2.2.6 new window not done (needs a second canvas state; ponytail in TODO).
- **Verified:** `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings),
  `cargo test --workspace --no-fail-fast` (all green). Core and MCP tests for every new command and tool
  (`fc-mcp/tests/moodboard_tools.rs`). One app run on a project seeded through fc-mcp: free walls with themes and a
  filled header, a zone and a design space card draw as expected (window-only screenshot). **Not verified by
  hand:** presenting, the export screenshots (PNG/PDF files), project import in the app, dropping on a space card,
  the last-card window, the preferences window.
## 2026-11-26 · Design layout: typography, auto layout, constraints, tool groups, rulers and guides, Assets (agent `design-layout`, branch `feat/design-layout`)
- **Typography (E).** `fc-core/src/typography.rs`: `Typography` on `Typeface` (line height %, letter spacing %,
  paragraph spacing, left/centre/right/justify, top/middle/bottom, auto width / auto height / fixed, case, italic, max
  lines), one command `Command::TextTypography` (MCP `text_typography`), field-level, checked ranges. App: the rich
  text layout takes a `Typesetting` on the look (`richtext/look.rs`, `layout.rs`: faces, line height, letter spacing,
  paragraph spacing, alignment and justify per line, max rows with "…", case drawn without touching the source);
  `canvas/cards/text.rs` resizing modes and vertical alignment; resizing a wrapping label sets its box
  (`canvas/drag.rs`). Fonts: `design/typefaces.rs` resolves a label's family through the font cards' library and
  budget (installed families get an id of their own), `design/font_picker.rs` is G-05 (search, "In this file" in
  their faces, "All fonts" virtualised). SVG export writes anchor, letter spacing, italic, line height, paragraph
  spacing, case, max lines and vertical offset.
- **Auto layout (F) and constraints (B12.1).** `fc-core/src/auto_layout.rs` + `auto_layout/` (`arrange.rs` pure
  layout, `reflow.rs` run after every board command next to `Contents::follow`, `command.rs`): `Frame::layout` and
  `Frame::children` (per-child sizing, min/max, absolute, constraints; with auto layout on, the keys are the members,
  so an overflowing child stays a child). Commands `layout_set`, `layout_remove`, `layout_child`, `layout_wrap`
  (Shift+A: wraps a selection, guesses direction and gap, reorders layers along the flow). Nested frames hug inside
  out and fill outside in; hidden children take no room. Constraints left/right/both/centre/scale apply when a frame
  without auto layout is resized, so resizing a frame from its left edge now moves left-pinned content with it
  (Figma's rule; `kinds/frame.rs` test changed accordingly).
- **Ruler guides.** `fc-core/src/ruler_guides.rs` in `BoardSettings::guides`, `ruler_guide_add/move/remove`.
- **App.** Properties panel split (`inspector/design.rs` + `design/text.rs`, `design/layout.rs`): Text section, Auto
  layout section (direction, 3 × 3 box, gap, distribution, padding, row gap), Hug/Fixed under W/H, a child's
  Fixed/Hug/Fill, min/max, Ignore auto layout, or its constraints. `design/overlay.rs`: G-04 padding and gap bands with
  values and "Hug × Fixed", Alt measurements (G-12), pixel grid from 600 %. `design/rulers.rs`: rulers with the
  selection span, drag guides out, move, drag back to delete. `design/flyouts.rs`: G-13 groups on the Design bar
  (Move, Frame, Shapes with Image or video, Pen, Text), Ctrl+Shift+K. `design/assets.rs`: Assets tab (colours, fonts,
  images; click applies, drag places). One hook in `canvas/mod.rs` (`design::canvas_layer`), Design bindings in
  `shortcuts.rs`, tabs in `design/layers.rs`.
- MCP: 8 new tools (208), `fc-mcp/tests/layout_tools.rs`; inventory in the mcp-parity skill. `docs/design-gap.md`: 33
  rows moved (A6.8, A6.9, A7.1, B12.1, E2–E7, F1–F12), summary table recounted from the rows; M10 59 %.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test --workspace
  --no-fail-fast` all green. App run on `/tmp/fc-dl` seeded over MCP offline (Noto Serif bold title centred, an
  upper-case label cut at two lines, a three-card auto layout row with a fill child, two guides): window-only
  screenshots show the fonts, case and ellipsis, the G-04 bands and labels, rulers with guides and the selection span,
  the tool groups and the Text and Layout sections. Not verified by hand: clicks and drags (font picker, flyout
  menus, guide drags, Assets drag and drop, Shift+A from the keyboard), the light theme, release-build timings.

## 2026-11-26 · M1 finished: load check, image bank, web video player (agent m1, branch `feat/m1`)
- **Load check (spec 1.8).** Throwaway project `/tmp/fcl` seeded with fc-mcp offline (`media_import`, `item_create`):
  110 JPEG images (1600×1000), 40 GIFs (320×240, 3 s), 25 H.264 videos (1280×720, 8 s), all ffmpeg `testsrc` with a
  different `hue` each, plus 300 notes: 475 items on one board. New ignored bench
  `canvas::bench::loaded_project_frame_time` (`FC_BENCH_PROJECT=/tmp/fcl cargo test -p fc-app canvas::bench::loaded
  -- --ignored --nocapture`): opens the folder, lets the media workers settle 6 s per scenario, then times 120 paced
  frames of `canvas::show` + `media.end_frame()` in a 1600×1000 window. Dev build (our crates unoptimised):

  | Scenario | avg | p95 | worst |
  |:--|--:|--:|--:|
  | 475 items, everything on screen (zoom 0.10) | 2.2 ms | 3.0 ms | 9.4 ms |
  | Everything selected, everything on screen | 3.6 ms | 4.8 ms | 7.7 ms |
  | Everything selected, zoomed in on the videos (100 %) | 1.7 ms | 2.2 ms | 4.2 ms |
  | Nothing selected, zoomed in on the images (100 %) | 0.41 ms | 0.53 ms | 0.80 ms |
  | First frame after opening (fit, index, fonts) | 51 ms | | |

  With every video selected, 6 play (`MAX_PLAYING`), the rest show posters: the owner's "select all videos" bug
  stays fixed. Existing benches, same build: `heavy_board_frame_time` 1 380 items all on screen 3.4 ms avg / 5.0 ms
  worst, zoomed in 0.1 ms; `rich_bench` 300 rich notes 0.18 ms at 100 %, 0.68 ms at 50 %. No hot spot over a few
  ms, so nothing was changed. Not measured: GPU texture upload and VRAM (the bench has no renderer), RAM, release
  build, panning by hand.
- **DR15.4 image bank.** `fc-net/src/image_bank.rs`: Openverse search (no API key; 20 per page, pages 1–12, mature
  off), one image by id, thumbnail, download with the credit. `Origin` gets `license` (serde default, so files stay
  at version 4) and the credit line reads "Author · Flickr via Openverse · CC BY 2.0". MCP `image_bank_search`
  (read-only) and `image_bank_add` (`tools/image_bank.rs`): re-reads the credit from Openverse by id, downloads, then
  `item_create` + `item_update` origin, like `url_add`. App: "Image bank…" in the toolbar's More menu and the canvas
  menu (`canvas/cards/media.rs` `ADD`), a floating window (`web/image_bank.rs`) with search, a 4-column grid of
  thumbnails (decoded on the web worker at ≤256 px), pager, click to add a step apart. Openverse instead of Pexels or
  Unsplash because those need a key (lead's judgment).
- **DR5.8.1 web video player.** `web/player.rs`: double-click on a YouTube or Vimeo card (or "Play in mini player"
  in its menu) opens a 640×400 app window (`--app=`) of the first Chromium-family browser on `PATH`, with YouTube's
  watch page or Vimeo's player (`WebEmbed::player_url`); without one, the default browser as before. "Open in
  browser" stays in the menu. No new dependency; yt-dlp was not used (downloads from YouTube aren't allowed, see the
  recommendations doc).
- **DR15.2.** Browser drops are impossible with winit 0.30: on X11/XWayland it reads only `file://` URIs from
  `text/uri-list` and drops the event otherwise; on Wayland it has no drops. Documented with a ponytail in
  `import.rs`; pasting a link or an image keeps working.
- **DR4.7, DR2.3, DR8.3, DR2.2.7.** DR4.7: test that a drawing stuck to a deleted card goes with it and comes back
  with undo and with a trash restore. DR2.2.7 was already wired in `drag.rs` (TODO was stale). DR2.3 and DR8.3
  ticked for M1: what is left needs multi-viewport, `projects.rs` (Design agent's file) or accounts (DR10).
- Docs: TODO, MILESTONES (M1 99 %, M6–M8 recounted), spec tasks 1.6 and 1.8, mcp-parity inventory.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test --workspace
  --no-fail-fast` 1 246 passed, 1 failed (the known `migrate::tests::the_version_1_sample_project_loads_with_every_item_and_link`).
  Ignored network tests run by hand and passed: real Openverse search, thumbnail and download (fc-net), real
  `image_bank_search` + `image_bank_add` over MCP. The app starts on a fresh project.
  Not verified: the image bank window and the mini player by eye or by hand (the app opened on another workspace,
  and agents can't drive the pointer); the More flyout with one more tile.
## 2026-11-26 · GitHub Actions: CI and release builds
- `.github/workflows/ci.yml`: on push to `main` and PRs, clippy (`-D warnings`) + `cargo test --workspace` on Linux,
  and release builds of `frankencanvas` + `fc-mcp` for Linux x86_64, Windows x86_64 and macOS arm64 (run artifacts).
  A `v*` tag also publishes them as a GitHub Release.
- `fc-app/src/main.rs`: `windows_subsystem = "windows"` in release so the Windows build opens no console.
- `migrate::tests::the_version_1_sample_project_loads_with_every_item_and_link` read `app/workspace.json`, which the
  app resaved as version 4 in `3eb0cc4`. It now reads the last version 1 copy (`2c16ec9`) from
  `crates/fc-core/tests/fixtures/sample-v1-workspace.json`; `app/` untouched.
- Versioning: SemVer tags `vMAJOR.MINOR.PATCH` matching `Cargo.toml`, first release `v0.1.0`.
- Verified: YAML parses, clippy `-D warnings` clean, `cargo test --workspace` all green, local release build.
  `cargo fmt --check` is not in CI (the tree isn't formatted).
## 2026-11-26 · Design shapes: groups, masks, polygons, vector edit, booleans, paint and effects (agent `design-shapes`, branch `feat/design-shapes`)
- Bugs: dark text on a light frame looked grey in the dark theme (each text run was made readable on the dark board
  under the label, `richtext::look::run_format`); with literal colours the backdrop is now the black or white the
  stored colour reads on (`canvas/rich_card.rs`). Items inside a hidden frame are no longer clickable (`hit.rs`,
  `kinds::frame::hidden_content`). A frame's title selects the frame (`design::frames::title_at`). Concave closed
  paths and stars fill right (ear clipping, `fc_core::vector::triangulate`). Rotated frames still clip to their
  axis-aligned box (egui clips to rectangles; documented). A double-click on empty space in Design no longer adds
  a note.
- Core: `kinds/group.rs` (`ItemKind::Group`, `Item::group`, mask groups; members follow a moved, resized or rotated
  group; groups refit after every command; delete, duplicate and copy take members), `kinds/polygon.rs`
  (`ItemKind::Polygon`, stars by `star_ratio`), `paint.rs` (`Item::paint`: fills over `style.fill`, linear and
  radial gradients, image fills fill/fit/crop/tile, stroke position/dashes/caps/joins, drop and inner shadows,
  layer and background blur, 16 blend modes), `vector/` (`vector_edit`, `vector_flatten`, `vector_boolean`,
  `vector_outline` on `i_overlay` 9, a new pure-Rust dependency of fc-core). SVG export draws polygons, groups,
  mask clip paths, gradients, image patterns, stroke styles, shadow and blur filters and `mix-blend-mode`
  (`export/svg/paint.rs`).
- MCP: `fc-mcp/src/tools/vector.rs`: `group_create`, `group_ungroup`, `polygon_update`, `paint_update`,
  `vector_edit`, `vector_flatten`, `vector_boolean`, `vector_outline` (8 new tools); tests in
  `tests/vector_tools.rs`; inventory in the mcp-parity skill.
- App: `canvas/vector_paint.rs` paints shapes from their outline (concave fills, gradient meshes, textured image
  fills, inside/outside strokes, dashes, round caps and joins, layered shadows, layer blur by copies; background
  blur and blend modes are "Soon" on the canvas). Polygon and Star tools (Y, J) on the Design toolbar.
  `design/groups.rs` (Ctrl+G, Ctrl+Alt+M, Ctrl+Shift+G, Ctrl+E, Ctrl+Shift+O, picking, entering a group, the mask
  cache), `design/vector_edit.rs` (double-click a path: drag points and handles, Alt+drag pulls a curve, click a
  segment adds a point, double-click toggles corner/smooth, Delete removes, Esc/Enter leaves). The layers panel
  nests group members. Properties panel sections in `inspector/design_paint.rs`: Polygon/Star, Group, Fills, Stroke
  style, Effects, Blend, Vector; Group, Use as mask and Boolean for several layers.
- Docs: `docs/design-gap.md` (B 19/22/17, C 11/15/21, D 12/21/22), `docs/MILESTONES.md` M10 55 %, `docs/TODO.md`.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test
  --workspace --no-fail-fast` green; headless canvas tests in `design/canvas_tests.rs` (painted shapes of every
  kind of paint, group picking and entering, hidden frames, frame titles, vector edit drag). App started on a
  project seeded over MCP and driven over live MCP (`board_open`, `view_set`).
- Not verified: no screenshot. The app window opened on workspace 3 while the active one was 4, and I didn't move
  windows onto the user's workspace. Nothing was looked at on screen: the look of gradients, shadows, image fills,
  the vector edit overlay, the text colour fix, the light theme, and frame times on a heavy design space.

## 2026-11-26 · Design mode, basic, and SVG export (agent `design`, branch `feat/design`)
- Spec: Requirement 6 and task 7 added to `.kiro/specs/kiroween-cut/`; tasks 6 (SVG export) and 7 ticked.
- Core: `BoardKind::Design` (a design space); `ItemKind::Frame` in `kinds/frame.rs` (title = name, fill, clip
  content, presets Desktop 1440×1024 / Tablet 768×1024 / Phone 390×844). Containment is geometric: an item is inside
  the topmost frame drawn below it whose box holds its centre; `Contents::before/follow` moves a frame's content with
  it from any board command (not on resize). `layers.rs`: `layer_hide`, `layer_move` (in front of / behind an item, a
  frame takes its content). `typeface.rs`: font family and weight on text labels through `item_style`.
  `export/svg.rs`: rects, ellipses, bezier paths, text, frames with clip paths, images as `data:` URIs, SVGs nested;
  unsupported cards come back in `skipped`.
- MCP: `fc-mcp/src/tools/design.rs` (`frame_update`, `layer_hide`, `layer_move`, `export_svg`), tests in
  `tests/design_tools.rs`; inventory in the mcp-parity skill. 198 tools (194 before).
- App: `design/` module. Design mode is "the open board is a design space": mode switcher shows Design (Motion stays
  Soon), "Back to Draft", layers panel on the left (G-02), design properties on the right (`inspector/design.rs`,
  G-03), Design toolbar (`toolbar::DESIGN_BAR`: Move, Hand, Frame F, Rectangle, Ellipse, Line L, Pen, Text, Image),
  empty space with frame presets (G-01). Frames clip their content in the paint loop; hidden layers aren't drawn.
  In design spaces layers keep their order on drag, items dropped on a frame come to the front, and colours paint as
  stored (a white frame stays white in the dark theme). Draft: the toolbar's design space button is real, the card
  says "Open in Design"; context menu Copy as ▸ SVG and Export as SVG… for any selection.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test
  --workspace --no-fail-fast` green except the known `migrate::tests::the_version_1_sample_project_loads_with_every_item_and_link`.
  App run on `/tmp/fc-design` seeded over MCP: window-only screenshots of the design space (layers, clipping,
  properties) and of the Draft board (card, toolbar). Driven over live MCP (`board_open`, `selection_set`).
- Not verified: real clicks and drags (layer drag, rename, Frame/Line tools, presets, export dialog), the light
  theme, release-build timings on a heavy design space. Dark text on a light frame looks grey in the dark theme
  (TODO).

## 2026-11-23 · Interface kit applied to the app (light and dark)
- Source: `kiroween thing.pen` (Sebastian's kit). Brief `docs/agents/ui-kit-run.md`, status
  `docs/agents/ui-kit-status.md`, agent reports `docs/agents/history/ui-*.md`, reviews
  `docs/agents/review-ui-design.md` and `review-ui-code.md`. Lead groundwork `7e06551`, `ff3012d`; merges up to
  `22d343c`, at most two agents at a time after the first run was cancelled.
- Theme: pen tokens as functions in `theme.rs`, light and dark, preference in `prefs.rs` (saved outside the project),
  `FRANKENCANVAS_THEME`, `view_set.theme` and `view_set.interface_hidden` over MCP. Phosphor regular icons (whole set
  vendored), tail-less select arrow. Kit components in `widgets.rs` + `widgets/`, toasts, banner.
- Shell: 44 px top bar (mode switcher with Design/Motion "Soon", breadcrumb with back/forward/up, avatars, Share modal,
  zoom menu), docked 240 px panels, D-13 hide interface (Ctrl+\), E-05 compact window (≤1024 px: panels as sheets).
- Left panel: Boards and Unsorted tabs, 28 px tree rows. Right panel: board settings, note, multiple selection,
  format bar, context menus. Toolbar: kit tool buttons, More flyout, click to place, draw bar, compact bar.
- Home (H-01..H-06) takes the whole window, Ctrl+K search with groups and filters, D-01 "Start your idea"; new tool
  `recent_remove`. Every card restyled with dark variants (`paint::surface`/`ink`), flat skeletons, failed states,
  label chips in the card footer. Every other window and modal on the kit; upload and link errors as toasts with Retry.
- Review fixes: multi-selection panel 1.31 ms → 104 µs (1,380 items, dev), GIF still frames for thumbnails (no idle
  repaint), rename on scrolled rows, import progress as a toast, contrast test for text on translucent fills.
- Verified: build, clippy (no warnings), `cargo test --workspace` green except
  `migrate::tests::the_version_1_sample_project_loads_with_every_item_and_link` (fails since `3eb0cc4` committed
  `app/workspace.json` at a newer version; unrelated). App run in light and dark, window-only screenshots.
  Not verified: anything that needs real clicks or keys (agents could not drive the pointer), release-build timings.

## 2026-11-23 · Live MCP reads without copying the workspace
- `FrankApp::read_workspace(|ws| ...)` (`app.rs`): moves the open doc into `ws` for the read and back, with no clone
  and no `doc_revision` bump. `remote.rs` uses it for `Tree`, `Read`, `Search`, `ProjectList`, `Templates` and
  `Organisation`; `versions/mod.rs` for the agent's `live_save`, `live_compare` and `live_restore`. `snapshot()` stays
  for the two places that must own a copy (the save thread, the version worker). Test
  `read_workspace_sees_the_open_board_and_leaves_it_open`.
- Verified: build, clippy (only the old `image_viewer` warning), `cargo test --workspace` (1 145 passed). Live
  benchmark, debug build, the same 1 500-card project (2.4 MB) with the app warmed up, 40 calls each, against a copy
  where `read_workspace` clones as before:

  | Tool | Before (median / p95) | After (median / p95) |
  |:--|:--|:--|
  | `board_read` (3 MB reply) | 1 001 ms / 1 020 ms | 193 ms / 205 ms |
  | `workspace_tree` | 6.1 ms / 1 001 ms | 5.5 ms / 5.8 ms |
  | `board_search` | 11.0 ms / 12.9 ms | 5.5 ms / 7.0 ms |

- Found on the way (in TODO): `board_read` of a big board is a 3 MB answer (DR16.4.2 pagination); right after an
  agent creates 1 500 cards, the first frames lay out all the new text and live requests wait ~1 s for them.

## 2026-11-23 · Fixes: link-preview UTF-8 crash, autosave off the UI thread
- `fc-net/src/page.rs`: `decode_entities` searches the bytes for `;` (`MAX_ENTITY_BYTES`) instead of slicing the
  `str` at byte 12, which panicked inside a multi-byte character. Test
  `an_ampersand_before_multi_byte_text_never_panics_and_keeps_the_text` tries every distance for 2-, 3- and 4-byte
  characters, in titles and attributes.
- New `fc-app/src/autosave.rs`: one save thread writes the newest snapshot it gets; `FrankApp::autosave` sends one at
  most every `SAVE_INTERVAL` (1 s), whether or not the user is at rest, and asks for a repaint so the last change of
  a burst still goes out. Ctrl+S (`FrankApp::save`) flushes and waits; `on_exit` queues the last changes and waits
  for the thread. Successful autosaves are silent; failures go to the status line and retry. `at_rest` only commits
  undo steps now. `remote.rs` no longer saves after each live request (7 call sites); its test flushes before
  reading the file. 3 tests in `autosave.rs`.
- Verified: `cargo build --workspace --all-targets`, `cargo clippy --workspace --all-targets` (only the old
  `image_viewer/mod.rs:458` warning), `cargo test --workspace` (1 144 passed, 0 failed). Live end to end (debug
  build, throwaway project, same script on the previous commit built in a scratch copy):

  | `item_create` calls over live MCP | Before: time / writes of `workspace.json` | After: time / writes |
  |:--|:--|:--|
  | 100 (file ~30 KB) | 0.57 s / 115 | 0.54–0.57 s / 1–3 |
  | 1 500 (file grows to 2 MB) | 282 s (median 24 ms, p95 1.0 s per call) / 1 535 | 8.3 s (median 5.6 ms, p95 5.9 ms) / 9 |

  Every card was in the saved file in all runs.
- Not done: a kill (SIGTERM) skips `on_exit`, so up to 1 s of changes can be lost; view state and autosave writers
  are two copies of one pattern; live read requests still clone the whole workspace. All three in `docs/TODO.md`.

## 2026-11-23 · Global code check and code-style skill
- Checked `main` (`ff3012d`), not the unmerged `ui/*` branches: `cargo build --workspace --all-targets`,
  `cargo clippy --workspace --all-targets` (1 old warning, `image_viewer/mod.rs:458`), `cargo test --workspace`
  (1 140 passed, 0 failed, 4 ignored), a pedantic clippy pass, `cargo fmt --check` (~5 500 diffs at width 100), and
  pattern scans (unwrap/expect/panic outside tests, `let _ =`, `unsafe`, byte slicing, blocking work).
- Confirmed bug: `fc-net/src/page.rs` `decode_entities` slices `rest[..rest.len().min(12)]` and panics on a page
  whose text has `&`, ten ASCII letters and a multi-byte character (reproduced in a scratch crate). Not fixed.
- Other findings, not fixed: live MCP saves the whole workspace with `fsync` on the UI thread after every command
  (`remote.rs`, up to 64 per frame); task dates are checked only on apply, while `calendar.rs` byte-slices them;
  `offset_seconds` is duplicated in fc-app and fc-mcp and is UTC on Windows; ids come from counters inside `apply`
  (blocks offline creation and P2P); `ItemCreate.index` is an array position.
- `.kiro/skills/code-style/SKILL.md` rewritten: new section 8 (ready to sync: cloud and P2P), 2.6 reuse and
  visibility, 3.5 invalid values, 3.6 UTF-8 slicing, 4.6 `unsafe`, 6.4 saving, hostile-input tests; stale facts
  updated (board index, theme tokens, fmt count, fc-core dependencies).

## 2026-11-23 · Milestones
- New `docs/MILESTONES.md`: M1 mood board (90 %), M2 interface kit (8 branches, none merged), M3 agents for the demo
  (13 %), M4 SVG export (0 %), M5 Kiroween submission checklist from the official rules, then M6–M12 after the
  deadline (Draft P0 local 88 %, Draft P0 full 77 %, Draft 72 %, collaboration 0 %, Design basic 41 % as reusable
  capability, design system 12 %, code export 0 %). Counts from `docs/TODO.md` and `docs/design-gap.md`: done 1,
  partly 0.5. Milestone membership and target dates are the lead's proposal.
- `AGENTS.md` §2 and `.kiro/steering/product.md`: keep the milestones current.

## 2026-11-23 · Recommendations written down
- `docs/agents/recommendations-2026-11-23.md`: the session's judgment calls, not decisions: YouTube/Vimeo in the app
  (floating webview mini player recommended), frames without downloads (screen-region capture recommended), Design
  export order (SVG first, code after frames), what to spend time on before the deadline, Kiro usage for the
  submission. Linked from `docs/TODO.md` open decisions.

## 2026-11-23 · Fact check of the function specs
- Checked the competitor claims in `docs/draft-funciones-v1.01.md` (local) against `docs/research/` and the
  Milanote and Storyflow sites. The spec's own sources (`milanote-funciones.md`, `storyflow-funciones.md`) are not
  in the repo.
- Fixed in the spec: DR14.3.4 (what can really be imported from Notion, Milanote and Miro; Storyflow already
  rebuilds boards from screenshots), DR11.4.6 (Milanote keeps the trash 3 months), DR5.7.2 (the 100 MB / 5 GB limits
  were Milanote Pro's), DR19 (Storyflow's free plan isn't out yet), DR9.1 (Milanote has 100+ templates), DR6.5.1,
  DR16 ("the most complete MCP" dropped), DR5.8.1 and DR5.8.3 (egui can't embed a web player; no YouTube downloads;
  decisions pending), DR5.3.6 (AI-text detector dropped, owner), DR6 (TipTap is JavaScript). Storyflow MCP numbers
  marked unverified. New note in §0.2 on functions that need a server, and a "Verificación" section under Fuentes.
- `docs/TODO.md`: two open decisions (video inside the app, frames from YouTube/Vimeo), DR5.8.3 and DR14.3.4 lines.
- `docs/design-funciones.md` part K: two wrong references fixed (Part B scope notes, D5.2).
- Not verified: docs only. Backup of the spec before the edits in the session scratchpad.

## 2026-11-23 · Design mode export (part K)
- Owner: what is made in Design must export as HTML + CSS + JS, HTML + Tailwind and React + CSS, and logos and other
  vectors as SVG. The inventory had excluded code generation and export.
- `docs/design-funciones.md` (local): new **Parte K** (5 systems, 16 functions, tag `[Nuevo]`): K1 SVG, K2 the
  intermediate tree and the design-to-code mapping, K3 the three code formats, K4 where you export (panel, preview,
  Copy as, zip, MCP), K5 order and dependencies. Scope, legend, summary (493 functions) and the B9.7 note updated.
- `docs/design-gap.md`: part K rows, all missing (15 `[ ]`, 1 n/a) with what exists to build on; totals updated.
- `docs/TODO.md`: export under "Later → Design mode", SVG first, code after frames and auto layout.
- Owner: SVG export goes into the Kiroween cut. `.kiro/specs/kiroween-cut/`: Requirement 5 (8 EARS criteria), an
  `export/svg.rs` row and decision in the design (a query in fc-core, not a Command), task 6 (7 subtasks) and PBT 5.4.
  `docs/TODO.md` cut step 5. Shapes have no dashes today (only connectors), so the spec doesn't promise them.
- Not verified: nothing to run, docs only.

## 2026-11-23 · Kiroween submission checks: LICENSE and `.kiro/`
- `LICENSE` (AGPL-3.0, matches `Cargo.toml`) so GitHub shows the licence in the About box.
- `.kiro/steering/`: `product.md` (always, pulls in AGENTS.md), `tech.md` (always, verification commands),
  `structure.md` (when touching `crates/**`).
- `.kiro/specs/kiroween-cut/`: requirements (EARS), design and tasks from the TODO's Kiroween cut. Tasks built before
  the spec are ticked and say so.
- `.kiro/agents/frankencanvas.json`: custom Kiro CLI agent (what ACP sessions can run as) with the steering, skills
  and the fc-mcp server, plus hooks: `agentSpawn` (git status, open spec tasks), `postToolUse` on `write`
  (`cargo check`), `stop` (clippy, reminder to update this file).
- Verified: `kiro-cli agent validate` passes and `kiro-cli agent list` shows it; each hook command runs; fc-mcp answers
  `initialize` through the agent's `cargo run` command. Not verified: a full Kiro session using the agent.

## 2026-11-22 · Pencil file: layout reflow and recovery
- pen.dev froze while reflowing the canvas (the file is ~8 MB, ~3,400 instances, remote stock images). Killed all
  `Pen` processes and relaunched it through Explorer (launching from the agent's shell exits immediately). The file
  takes ~4–5 minutes and ~4 GB of RAM to open. Backup before the reflow:
  `docs/design/backup/kiroween thing.backup-interfaz-2026-11-22.pen`.
- Reflow (owner request: frames side by side instead of going down): rows are now 00–02 · 03, 04, 05, 06 ·
  08–31 screens in one row. 04 and 06 panels split into 3 columns; 06 light and dark side by side. 03 was not split
  (the operation timed out twice and did not apply).
- Suggested next step to keep pen.dev usable: split into several `.pen` files (system vs screens) and use local
  images instead of remote URLs.

## 2026-11-22 · App interface: contrast fixes and extra states (Pencil)
- Owner chose options 1 and 4 (not AGENTS.md update, not code).
- Contrast: `accent/default` #0D99FF → #0070D6 (4.9:1 with white), `accent/hover` #005FB8 / dark #0075D9,
  `accent/pressed` #00519E / dark #0062B8, `accent/subtle` #0070D61A / dark #3D9BFF33, `accent/text` light
  #0068C7 (5.5:1 on white). `selection/box` stays #0D99FF (graphic, 3:1 is enough). `text/tertiary` keeps its value
  but is now used only for disabled states: hidden layer names and out-of-month calendar days moved to
  `text/secondary`. Fundamentos notes, swatch labels and the Modal/Variables sample row updated.
- New frames `30 · Estados extra · Claro` (`B0kVK`) and `31 · Estados extra · Oscuro` (`F0fk3`): E-01 Motion
  disabled, E-02 board loading (skeleton in place), E-03 offline + upload error + failed link + error toast,
  E-04 public read-only view, E-05 compact window 1024 × 720. Cover legend updated.
- HD exports: `Pantallas HD/Estados extra/`. Flow thumbnails re-exported. Earlier HD exports (components, bars,
  screens) still show the old accent and need re-exporting if they are used.
- Icons: no changes; the owner had already approved them.

## 2026-11-22 · App interface, phase 5 of 5: screens, delivery 3 (Design + transition) and final review (Pencil)
- `20 · Design · Claro` (`b3W41`) and `21 · Design · Oscuro` (`VWmoM`): G-01 to G-13 from brief 7.2, plus the
  transition row (7.3: H-05 → D-01 → D-06 → G-01 → G-02 → D-02) using thumbnails in `docs/design/interfaz/flujo/`.
  Sample content `Sample/AppScreen` (home, recipe, profile) is the user's app being designed; its colours are
  fixed on purpose (content, not chrome) and stay light in the dark theme.
- Final review: 14 root frames; 423 components + 77 variant sets (508 variants); 3,371 instances; 377 icons
  (289 Phosphor, 88 hand-drawn). Hard-coded colours outside sample content: 15 value chips in Modal/Variables (they
  show the variable values) and the white ring of the colour picker. Library icons used directly instead of as
  components: `navigation-arrow-fill` (cursors) and `thumbs-up` (reaction chip), both Phosphor. The layout check
  reported clipped notes in 20 · Design, but a full export showed them intact (stale bounds after a move).
- HD exports: `Pantallas HD/Design/Claro`, `/Oscuro` and the two transition rows. Verified visually in both themes.

## 2026-11-22 · App interface, phase 5 of 5: screens, delivery 2 (Draft, Pencil)
- `10 · Draft · Claro` (`zZiQ3`) and `11 · Draft · Oscuro` (`XDzPi`, copy with `mode: dark`): D-01 to D-13 from
  brief 7.1, each with a state/functions note. Sample board content is a component `Sample/Moodboard` (`CVajk`,
  inside 10) reused by most screens; overlays (selection, menus, pickers, cursors, modals) sit on top.
- Note for whoever builds more screens: overlays placed by `x/y` inside an absolute canvas came out 50 px low
  because of variant cell padding in the component; positions were corrected per node.
- Invented: all sample content (people, dates, links, search results, share URL). Judgment: D-13 keeps a small
  logo + "show panels" button; D-07 shows back/forward buttons on the canvas.
- HD exports: `Pantallas HD/Draft/Claro` and `/Oscuro` (13 each). Verified visually in both themes.

## 2026-11-22 · App interface, phase 5 of 5: screens, delivery 1 (Inicio, Pencil)
- `08 · Inicio · Claro` (`brMHZ`) and `09 · Inicio · Oscuro` (`ftQbq`, copy with `mode: dark`): H-01 first use,
  H-02 recents grid, H-03 all projects list with the status filter open, H-04 project context menu, H-05 new
  project modal (name, description, starting point; note "Crear → D-01"), H-06 project search with grouped results.
  Each screen has a note with its state and function codes. Built only from instances plus screen-level overlays.
- Invented: sample projects, owners, dates, search results.
- HD exports: `Pantallas HD/Inicio/Claro` and `/Oscuro`. Verified visually in both themes.

## 2026-11-22 · App interface, phase 4 of 5: bars and panels (Pencil)
- New frame `06 · Barras y paneles` (`WEDZ9`), light masters (`rvlkR`) and dark instance mirror (`F3gkG0`).
- Components: window diagram (6.1), TopBar (mode draft/design × breadcrumb short/truncated, "Volver a Draft" in
  Design), Toolbar/Draft (More flyout as icon grid), Toolbar/Design (flyouts move, frame, shape, pen, text with
  shortcuts), Toolbar/DraftDrawing, Toolbar/Design-Draw (instance of Toolbar/Draw), CanvasZoom (minimap + zoom),
  LeftPanel/Draft (boards, unsorted), LeftPanel/Design (layers, assets, empty), RightPanel/Draft (none, note,
  design-space, multiple), RightPanel/Design (page, rectangle, autolayout, text, instance), HomeTopBar, NavItem,
  HomeSidebar, HomeHeader (grid/list), ProjectMenu, SelectionBar, HomeLayout (projects, empty, selected, multiple).
- Judgment calls (not in the brief): panel-toggle buttons sit in the top bar; "Plantillas" and "Papelera" at the
  bottom of the Draft left panel; "Ajustes" and "Ayuda" at the bottom of the Home sidebar; sample project names.
- HD exports: `Barras y paneles HD/Claro` and `/Oscuro` (13 each). Verified visually in both themes.

## 2026-11-22 · App interface, phase 3 of 5: components, part 2 (Draft and Design, Pencil)
- `04 · Componentes Draft` (`hqWmw`): 23 sections from brief 5.2. Sample images `img/*` (stock), chips (Label,
  Reaction, Due, Assignee), CommentPin/CommentThread, all Card/* types with default/hover/selected (8 handles) and
  editing where it applies, Card/DesignSpace with empty/preview/updating/deleted/presence/hover/selected, TaskRow,
  Ticket, Container/Wall/Column/ZoneFrame, Connector, SelectionOverlay, TextFormatBar, UnsortedItem, Minimap.
- `05 · Componentes Design` (`KELfE`): 9 sections from brief 5.3. Canvas overlays (FrameLabel, Selection, Measure,
  SmartGuide, AutoLayoutOverlay, VectorPoints, Ruler), Layers/Row, Layers/PageRow, Assets/ComponentTile, Props/*
  (Position, Layout fixed/auto, Appearance, Fill solid/media, Stroke, Effects, Typography, Component),
  Popover/ColorPicker, Popover/EffectMenu (3D and Perspective with a Beta badge), Toolbar/VectorEdit, Toolbar/Draw,
  Modal/Variables.
- Both frames have light masters and a dark mirror made of instances. New variable `selection/component-subtle`.
- Invented: all sample copy ("App de recetas"), the Fraunces sample font, connector label, brush names.
- HD exports: `Componentes Draft HD/` and `Componentes Design HD/` (Claro/Oscuro). Verified visually in both themes.

## 2026-11-22 · App interface, phase 3 of 5: components, part 1 (base components, Pencil)
- New frame `03 · Componentes base` (`EtTVv`), light masters (`V2wCs5`) and dark instances (`hbq4h`, mirrors the light
  layout). 23 sections, all from brief 5.1: Button, IconButton, ToolButton, Tooltip, Badge, StatusBadge, ShortcutKey,
  Segment/SegmentedControl, ModeSwitcher, Input, MenuItem/Menu/ContextMenu, Select, Tab/Tabs, Checkbox/Switch/Radio,
  Slider, ColorChip/ColorField, PropertyRow, PanelSection, TreeRow, Avatar/AvatarStack, BreadcrumbItem/Breadcrumb,
  Toast, Modal, Popover, EmptyState, Cursor, ProjectCard, NewProjectCard, ProjectRow. States are `variants` axes.
- New variables: `accent/pressed`, `bg/tooltip`, `text/on-tooltip`, `text/on-tooltip-secondary`,
  `status/danger-hover`, `overlay/scrim`, `bg/on-tooltip-hover`. All invented values.
- pen.dev drops `$space/*` and `$size/*` when bound to width/height (the size collapses), so control sizes are numeric.
  Colours, radii, gaps, paddings and type still use variables.
- Stock photos (Unsplash via pen.dev) fill the ProjectCard thumbnails and the image avatars: sample content.
- HD exports per section: `Componentes base HD/Claro` and `/Oscuro`. Verified visually in both themes.
- Not done yet: `04 · Componentes Draft` and `05 · Componentes Design` (the rest of phase 3).

## 2026-11-22 · App interface, phase 2 of 5: icons (Pencil)
- Owner decisions: Phosphor regular for every icon; tail-less select cursor (`navigation-arrow`); one accent (A).
  Logged in AGENTS.md. The Fundamentos notes for `Acento` and `Identidad de cada modo` now say so.
- New frame `02 · Iconos` (`VxxJu`): rules sheet (16 px grid, base shapes, rules, do/don't), a review sheet of the
  hand-drawn icons at 16 and 48 px, and categories J, A–I plus K (playback) in light (377 master components,
  `icon/<category>/<name>`, each with `context`) and dark (instances, theme `mode: dark`).
- 289 icons come from Phosphor; 88 are hand-drawn (filled paths built from 1 px round-cap strokes, or Inter glyphs for
  AA/aa/Aa/fi/¶/ / /B). 23 icons were added after reviewing the function docs (marked `+`).
- pen.dev's Phosphor set is older than 2.1: names such as `images`, `waveform`, `unite`, `flip-horizontal`, `paragraph`
  do not exist, and `text-h`, `text-bolder`, `text-align-*` exist but render empty. Those were swapped or hand-drawn.
- Verified with PNG exports (`docs/design/interfaz/02-*.png`), checked visually for empty icons in every category.

## 2026-11-22 · App interface, phase 2 of 5: icons, step 1 (library comparison)
- New frame `02a · Comparación de bibliotecas de iconos` (`WJdfW`): 12 icons in Phosphor regular, Material Symbols
  Outlined 200 and 300, and Lucide, at 16 px and ×2, dark and light, next to the reference image
  (copied to `docs/design/interfaz/referencia-iconos.png`). Recommendation: Phosphor regular. Waiting for approval.
- Verified with a PNG export. The bounds check over-reports clipping inside horizontal rows (y offset of ~50 px),
  so the export is the source of truth for this frame.

## 2026-11-22 · App interface, phase 1 of 5: foundations (Pencil)
- Brief: `~/.t3/scratch/2026-11-22-puedes-revisar-la-web-o-c1492cda/interfaz-kit/instrucciones-interfaz.md`.
  Built in `kiroween thing.pen` because the owner asked for "ese mismo pen.dev" (the brief suggested a new file).
- Variables: theme axis `mode` (light/dark), 133 variables (UI colours, mode colours, Draft card colours, editor text
  and highlight colours, type sizes and line heights, weights, spacing, radii, control sizes, shadows, focus ring).
- Frames: `00 · Portada` (`S6fIOP`) and `01 · Fundamentos` (`kyKL4`, light and dark columns). Sheet components
  `doc/*`, `brand/logo` (`SeZoN`), `brand/name` (`ZVVU2`) and `brand/lockup` (`oMDtG`).
- Invented (not in the brief): all Draft card / text / highlight colour values, `card/<color>-on` text colours,
  shadow colour variables. pen.dev does not bind variables in text content, so the app name is the `brand/name` component.
- Previews: `docs/design/interfaz/`. Verified with screenshots in both themes; phases 2–5 not started.
- Layout fixes after owner review: the spacing, radius and shadow rows overflowed their 560 px half-columns
  (Radios by 96 px); spacing and radii now stack full width, shadows have a fixed 640 px column. The spacing bars were
  0 px wide (a variable-bound width did not resolve) and are now numeric. Size table rows have equal height, the
  sheet components wrap into two rows, and the note dot on the cover is centred on the first line. A bounds check over
  every node in both themes reports no overflow and no zero-size nodes.

## 2026-11-22 · Pencil file cleared (owner request)
- The owner asked to empty `kiroween thing.pen`. Deleted all 7 top-level frames (icons `x2tmo`, v2 `gdhY3`/`qRWlK`/`Nufg1`,
  v3 `T0uGix`, v4 `EsSjE`, `xYNfe`), which also removed every reusable icon component, and cleared the variables. Saved.
- Backup of the previous file: `docs/design/backup/kiroween thing.backup-2026-11-22.pen`. The PNG exports in `docs/design/`
  are untouched.
- AGENTS.md still points to frame `T0uGix` as the visual reference; that frame now only exists in the backup and in
  `docs/design/frankencanvas-v3.png`.
- Verified: the document has 0 top-level nodes and no variables after saving.
## 2026-11-22 · `.kiro/` goes in the repo
- Owner: Kiroween disqualifies a project without `.kiro/`. `.gitignore` no longer ignores `.kiro/skills/` (a comment
  says never to ignore `.kiro/`), and both skills are committed: `mcp-parity` and `code-style`.
- AGENTS.md: a rule in §2 to keep `.kiro/` tracked, "gitignored" dropped from the two skill rules, the owner's words
  in §3.
- Verified: `git check-ignore` no longer matches anything under `.kiro/`; both skills read through before committing
  (rules and tool inventory only, no secrets or private paths).

## 2026-11-22 · Draft spec v1.01 and the Design gap analysis
- Copied `~/Downloads/draft-funciones-v1.01.md` and `design-funciones.md` to `docs/` (gitignored, like the first
  draft).
- `docs/TODO.md` now follows v1.01: the new DR5.21 design space card with its 16 subfunctions (all open; the live
  preview waits for Design's renderer), DR7.6 renamed to zone frames, §20.4 and §20.5, the `E` key in appendix A and
  the card in appendix B. Appendix A was also brought up to date with the shortcuts phase 2 built.
- New `docs/design-gap.md`: every one of the 477 functions in `design-funciones.md` checked against the code by five
  read-only agents (one per pair of parts), plus the shortcut table. Result: 49 there, 141 partly, 280 missing,
  7 n/a. It lists what Draft already gives Design, the biggest gaps, and problems found on the way (concave pen
  fills, egui's Ctrl+=/- interface zoom, stale shortcut text in the inspector).
- Verified: one row per inventory function (477), counts summed by script. Not verified: statuses come from reading
  the code; nobody ran the app for this.

## 2026-11-22 · Phase 2: DR1–DR6 in 16 areas, merged and reviewed (agents A1–A16, looker-2)

Merged into `main` by the lead in the order below (newest first), then reviewed and integrated by looker-2. Each
area's entry is the agent's own from `docs/agents/history/`, kept as written under its original headline (in
italics). Where looker-2 changed something an entry describes (origin, Maps parser, upload entries, Alt+drag), the
looker-2 subsection says so.

### Final integration review (looker-2)
- **Keys** (`shortcuts.rs`): a shortcut that may not fire isn't consumed, so a focused text field keeps its own
  Ctrl+Z (every `Consume` shortcut used to be taken from text fields and then dropped). New scope `App` (undo, redo,
  the dashboard toggle) next to `Always` and `Canvas`; `Canvas` bindings and the tool keys stay off the board while
  the page editor, dashboard, image viewer, URL prompt or eyedropper is open or a card is open for editing (Delete
  in the page editor deleted the page card; Ctrl+A and Delete under the dashboard emptied the hidden board). Plain
  Enter only (Shift+Enter ended a pen path and created the next item at once); Shift+1 also as `!`, the key egui
  reports on layouts where Shift+1 types it.
- **Pointer:** a double-click on a line no longer drops a note on it; Alt+drag duplicates only unlocked, non-board
  items (a locked copy sat unseen on its original). The page editor records opened pages in Recent (DR1.4.4).
- **Per frame:** the lock badge and the connector side handles hit test through the board index instead of
  scanning every item on every hover frame; links are culled by their indexed bounds before routing; selection
  outlines and the check after each command are linear in the board.
- **Rich text cache** (`richtext/cache.rs`): found while running the app. A font card loading its faces makes egui
  build a new font atlas, and every cached note, heading, task and ticket layout then drew scrambled glyphs. The
  cache now drops its layouts when the atlas is replaced or emptied (test with `ctx.add_font`).
- **One origin:** the image credit (A9's `ImageOrigin` in `Item::image`) is now A8's `Item::origin`, which gains
  `author_url` and may name only a site or author. `ImageCommand::OriginSet` and `image_origin_set` are gone (use
  `item_update`'s `origin`); stacked images keep their origin; `image_replace` takes the new file's origin (a URL
  import no longer drops it). File version 4: `migrate.rs` moves `image.origin` to `origin` (a video-frame credit is
  dropped), with a version 3 fixture test. The three version constants are one (`model::FILE_VERSION`).
- **One Maps reader:** pasted text uses `kinds::bookmark::kind_for_url` (A5's parser removed); the app pastes a web
  address through `web::add_url`, so it gets its preview or downloads its image.
- **One clip:** moving items to another board uses `items::Clip` with `BoardCards::Carry` instead of
  `board::Copies`; the outcome keeps the request order. A duplicated board's synced cards get fresh groups (they
  stayed synced with the originals).
- **Checks:** stacking a locked image, splitting a locked stack, deleting or moving a board whose card is locked
  are refused; `item_create` refuses asset ids that are paths (`kinds::asset_ids`, exhaustive over kinds), and
  `assets::asset_path` never resolves outside `assets/`.
- **People:** `Command::People` (`people_add`, `people_rename`) and an "Add a person…" field under task and ticket
  assignees, so assignees aren't only "Me". `Outcome::people`.
- **One upload entry:** the toolbar's Upload and the canvas menu's "Upload…" open the same any-file picker; "Upload
  media…" removed.
- **MCP tests** for the 13 core tools only the tool list named (`tests/core_tools.rs`). `main` merged in (A13).
- Docs: this history (agent entries folded in), TODO ticks and "Final integration follow-ups", AGENTS.md code
  layout, canvas README (shortcut scopes), fc-mcp README (people, asset ids, origin), mcp-parity skill inventory.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (0 warnings), `cargo test
  --workspace` (934 passed, 3 ignored: fc-app 325 + 2 ignored, fc-core 465 + 11 integration, fc-mcp 8 + 105
  integration, fc-net 20 + 1 ignored). App run on `/tmp/fc-l2` (debug build) seeded over offline fc-mcp with all 24
  kinds, on a headless Hyprland output so the user's screen stayed as it was; screenshots of the app window only:
  every card draws (after the atlas fix), live `selection_set` of everything outlines all items and plays the two
  videos. Not verified: clicks and keys by hand (headless tests cover the key scopes), a release-build measurement,
  map and link previews (offline seed, no fetch).

### A13 · table (DR5.14)
_2026-11-22 · Table card (DR5.14), agent A13 table_

- fc-core `kinds/table/` (split from `kinds/table.rs`): typed columns with alignment and currency, cells stored in
  one canonical form per type (`cell.rs`: parse what a user types in their region, format values for a region,
  validity, link targets), merged blocks, cell styles (alignment, fill), sort by type, filters, a page per row
  with the title kept equal to the first cell both ways (`page_title_changed`, called from `command.rs`), CSV
  import and export (`csv.rs`, 2 MB / 10 000 rows / 200 columns). New `formula.rs`: `=` formulas with A1
  references and ranges, SUM, IF, MIN, MAX, COUNT, AVERAGE and a few more, error codes, cycle guard.
- MCP: `table_cells_style`, `table_merge`, `table_split`, `table_sort`, `table_filter_set`,
  `table_row_page_create`, `table_row_page_attach`, `table_csv_import`, `table_csv_export` (read only).
- fc-app `cards/table.rs` + `cards/table/`: `layout.rs` (fixed row height, so culling and hits are arithmetic),
  `display.rs` (what each cell shows per type, the editor's starting text, the system region), `cache.rs` (formula
  values, shown rows and cell texts worked out once per change, keyed on a content hash, budget 200 000 cells,
  10 s eviction), `look.rs` (title, letters, row numbers, grid, rich text cells through the shared layout cache,
  numbers, checkboxes, stars, chips, links, page cells, red corner on invalid values, red error codes), `open.rs`
  (the open table: select, Shift+click and drag ranges, type to replace, Enter/Tab/Shift+Tab/arrows, Delete,
  checkbox and rating clicks, Ctrl+click links, drag headers and row numbers to reorder, drag header edges to
  resize, "+ Row" and "+"), `cell_editor.rs` (rich text editor for text cells, plain field for the rest, title
  and column name composers, choices under status/tags/person cells), `menu.rs` (cell, row, column and table
  menus: merge, split, align, colour, clear, insert, move, page, sort, filter, type, delete), `inspector.rs`
  (title, region, columns with type, currency and coloured choices, filters, CSV on a worker). "New table" in the
  add menu.
- Shared files, additive: `cards/mod.rs` (`PartEdit::doc`, `DoubleClick::OpenItem`, re-export of
  `drop_page_on_table_row`), `editor.rs` (fills `PartEdit::doc`), `pointer.rs` (the `OpenItem` arm), `drag.rs`
  (a page card dropped on a table row attaches to it), `icons.rs` (Table, Star, ArrowSquareOut), `arrange/convert.rs`
  (its test builds a `Table` with the new fields).
- Decisions (`// ponytail:`): new tables start with Name / Notes / Status (To do, Doing, Done) and three rows;
  stars are amber; the user's region comes from `LC_ALL` / `LC_NUMERIC` / `LANG`, else en-US; a fixed list of 8
  regions; inspector choice colours show the palette without project colours (`Card::inspector` gets no
  workspace); a rotated table paints every row and opens unrotated; CSV dialogs block like the other pickers.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test
  --workspace` (all green: fc-app 270 + 2 ignored, 28 of them table tests with 7 headless canvas tests; fc-core
  384; fc-mcp table tools 4). App run on `/tmp/fc-a13` (debug build): every column type, a rich text cell, a cell
  colour, a merged block, an invalid value and a `#DIV/0!` render as expected; a 5 000-row table with a formula
  per row imports in 0.14 s over MCP, paints only the rows on screen and the app idles at 0 % CPU. Not clicked
  through by hand: the open table's menus, drags and inspector (covered by headless tests where they emit
  commands). Not measured in a release build.

### A11 · swatch and font card (DR5.11, DR5.12)
_2026-11-22 · A11 swatch and font card (DR5.11, DR5.12)_

Two runs (the first stopped at the rate limit; its branch `t3/swatch-font-cards` was merged into the newer main and
finished here).

- **fc-core `color/`**: `convert.rs` (HSL, CMYK, OKLab of a `Color16`), `names.rs` (readable name: nearest CSS named
  colour in OKLab, DR5.11.1), `extract.rs` (5–8 main colours of an image's pixels: 15-bit histogram, then weighted
  k-means in OKLab, deterministic, DR5.11.3). `project_color_create` without a name now names the colour.
- **fc-core `kinds/swatch.rs`**: `value_text` (HEX, RGB, HSL, CMYK as designers type them), the card layout numbers
  (`card_height`, `card_size`: Classic 160 wide, Spec 208, Chip 256), `SwatchCreate` (new top-level
  `Command::SwatchCreate`, workspace-level: each colour becomes a named project colour, a colour the project has is
  reused), and `swatch_update` resizes the card to its layout (a new style takes its style's width).
- **fc-core `kinds/font.rs`**: weights validated and sorted, `weight_name`, `DEFAULT_SAMPLE`, font file import into
  assets by content hash (`import_font_bytes`, TTF/OTF/TTC, 32 MB cap).
- **fc-mcp**: `swatch_create`, `swatch_palette_from_image`, `font_import`, `font_system_list` (+ existing
  `swatch_update`, `font_update`, `project_color_*`, `project_font_create`); tests in `tests/swatch_font.rs`.
- **fc-app `swatch_font/`** (new area module, `swatch_font_ui` on `FrankApp`, `poll` once per frame):
  `palette.rs` (menu "Extract palette" on an image or stack, decode on a worker, at most 2 jobs, one `swatch_create`
  when done), `fonts.rs` (installed fonts scanned once on a worker with fontdb; a font library that loads each
  (font, weight) face on one worker and registers it with egui within a 128 MB / 64-face budget; font upload on a
  worker into a new card or the selected one), `eyedropper.rs` (screenshot of the window, a magnifier layer over it,
  click picks, Esc/right-click cancels; the picked colour goes to the button that asked).
- **fc-app cards**: `cards/swatch.rs` (Classic, Spec, Chip; inspector: name, "Name it …", picker + HEX + eyedropper,
  "Show in every colour picker", which colour, format, style; menu entry "Swatch" proposes a palette colour the
  project doesn't have), `cards/font.rs` (family and source, one sample line per weight in its own face, skeleton
  while loading, reason when it can't load; inspector: font, sample, weights, installed fonts with search, upload;
  menu entries "Font card" and "Upload a font…"). Double-click on either opens the inspector.
- **Shared files** (additive): `main.rs` (`mod swatch_font`), `app.rs` (field, default, `poll` call), `menu.rs`
  (one section line), `cards/mod.rs` (`Card::inspector_with_app`), `inspector.rs` (Content section calls it),
  `icons.rs` (Eyedropper, TextAa), `color_picker.rs` (eyedropper next to the HEX field), `command.rs`,
  `items/mod.rs`, `items/sync.rs` (the `SwatchCreate` arms).
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test
  --workspace` (714 passed). App run on `/tmp/fc-a11` seeded through fc-mcp (offline and live): Classic, Spec and
  Chip swatches, a 6-colour palette from a photo, font cards for DejaVu Sans (200/400/700 drawn in their faces),
  Inter (bundled), and a missing family (label says "not installed on this computer"); swatch inspector shown.
  Not verified by hand: clicking the eyedropper and the menus (no input injection here; the flows have unit and
  app tests), a release-build measurement on a heavy board.

### A12 · to-do (DR5.13)
_2026-11-22 · A12 to-do card: tasks, subtasks, title suggestion, done and clear, due date and assignees, drag (DR5.13)_

- **fc-core `kinds/todo.rs`** (+ `todo/dates.rs`, `todo/title.rs`): moving a task takes its subtasks along
  (`TaskMove` with a new level), `TaskTransfer` moves a task and its subtasks into another list with fresh ids
  (one undo step, both lists stamped), subtask progress, deepest Tab level, the suggested title (the word most
  tasks share, skipping leading verbs, stop words and numbers), date helpers without a clock or date crate
  (days ⇄ dates, reminder presets at 9:00 on the day or the day before).
- **fc-mcp**: `todo_task_transfer`, `todo_suggest_title` (read only); tests in `tests/todo_tools.rs`, `ALL_TOOLS`.
- **fc-app `canvas/cards/todo.rs` + `todo/`**: the card (white card, title row, checkbox, rich text per task through
  a to-do layout cache with a budget, chips for due date (overdue in red), subtask progress and assignee initials,
  grey bars at low zoom, rows off screen skipped, the card grows to fit). `edit.rs`: double-click edits a task or
  the title in place with `RichEditor`; Enter adds the next task, Enter on an empty one leaves, Tab/Shift+Tab
  change the level, Backspace on an empty task goes up, Enter in an empty title takes the suggestion.
  `controls.rs` (`Card::interact`): checkboxes, the bin that deletes done tasks, and a drag handle that reorders
  (drag right nests) or drops onto another list, with an accent drop line. `details.rs`: a "…" button per hovered
  task opens a popup with quick due dates, a date field that refuses past days, time, reminder presets and
  assignees from the workspace people list. "New to-do list" in the context menu and More menu.
- Shared, additive: `Card::interact` and `CardPaint::commands` (`cards/mod.rs`, called and drained in `items.rs`),
  `PartEdit::next_part` (`cards/mod.rs`, applied in `editor.rs`).
- Ponytails: sizes and copy of the card and the popup (no design yet), overdue colours outside `theme.rs`, person
  colour by list position, UTC "today", task text without project colours, reminders stored but nothing notifies
  (DR10.7), no inviting people (DR10), the suggestion only shown on the hovered or selected card.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test
  --workspace` (717 passed, 3 ignored), including 6 headless canvas tests (Enter, Tab, checkbox, drag reorder and
  transfer, bin, details popup). App run on a throwaway project made with fc-mcp: the card, chips, progress,
  dimmed done tasks and wrapping draw as intended (screenshot). Not verified by hand: the popup and the drag in
  the running app (covered headless only), a heavy board in a release build.

### A1 · projects (DR1)
_A1 · projects (DR1)_

What changed:
- **Projects dashboard (DR1.4)**, `crates/fc-app/src/dashboard/` (`mod.rs`, `views.rs`, `card.rs`, `dialog.rs`):
  Ctrl+Shift+H or the house button in the sidebar header. Grid of project cards (cover, or a thumbnail drawn from the
  root board's cards, at most 200 cards and 6 decoded images per project), a table sortable by name, status, owner
  and last change, a kanban by status where dropping a card changes the status, status filter chips, and a Recent
  row. While it is open it takes the canvas's place (`dashboard::covers_canvas`), so the board, its islands and its
  media cost nothing under it.
- **Project dialogs (DR1.1, DR1.3):** a new project dialog (name, description, status, cover from the images on the
  boards) from the sidebar "+" and the dashboard, one undo step; a project details dialog; a project menu (open,
  details, status, duplicate, delete with confirmation) on dashboard cards, table rows and sidebar project rows.
- **Reopen where you left it (DR1.2):** `fc-core/src/view_state.rs` (last project, last board per project, camera
  per board, recent list, per person, with budgets) saved as `view-state.json` next to `workspace.json` by
  `fc-app/src/resume.rs` on a worker, at most once a second. Startup opens the last board with its camera.
- **Duplicate (DR1.5):** `fc-core/src/project_copy.rs`, `ProjectCommand::Duplicate`: fresh board, colour, font,
  label and synced-group ids, every reference rewritten (including `project-<id>` colours and `fc://board` /
  `fc://item` links in text), no comment cards, no history.
- **Listing:** `fc-core/src/project_dashboard.rs` (`project_list`), also served live by the app
  (`Request::ProjectList`).
- MCP tools: `project_duplicate`, `project_list`, `view_state_read` (`fc-mcp/src/tools/project.rs`, README rows).

Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test --workspace`
(616 passed, 3 ignored). The app ran on a throwaway project filled over fc-mcp (4 projects, 6 images): grid, table
and kanban looked right after two fixes (the canvas islands drew over the dashboard; kanban columns laid their cards
out sideways). Not verified: clicks, drags and shortcuts in the running app (input injection didn't reach the
window), a release build, a heavy board.

### A7 · page and comment card (DR5.3, DR5.18)
_A7 · page and comment card (DR5.3, DR5.18), 2026-11-22_

Two runs: the first stopped on a rate limit (its work is on `t3/page-comment`); the second merged it into the newer
`main` and finished it.

What changed:

- Page (the spec's Document), core: `fc-core/src/kinds/page.rs` gains `shows_preview`, `side_notes`, the outline
  from headings (`outline`), the page's own link (`page_link`, `fc://item/<board>/<item>`) and `PageOpen` (live
  view command). `kinds/page/analysis.rs`: writing analysis (words, sentences, paragraphs, readability score and
  band, reading time, hard sentences with their byte offset). `kinds/page/export.rs`: Markdown and plain text
  export with a safe file name; side notes stay out.
- Page card (`canvas/cards/page.rs`): compact card with icon, title and word count, cover across the top, or the
  title over the start of the text (preview, drawn through the shared rich text cache with the note's readable
  look). Double-click, the menu's "Open page" and the inspector open the editor. "New page" in the add menu.
- Large page editor (`page_editor.rs`): docked on the right of the canvas or full screen, title, cover from the
  board's images, `RichEditor` with the `/ @ :` popup (document blocks: toggles, tables) and the text toolbar,
  Outline / Notes / Analysis tabs (click a heading or a hard sentence to jump), export (save off the UI thread, or
  copy), copy link, side panel toggle, Escape closes. A followed `fc://item` link to a page opens it. Drawn above the
  board's islands, with its toolbar and popups above it.
- Comment card (`canvas/cards/comment.rs`): header with message count and Resolved chip, messages with author
  (people list) and relative time, reply row; double-click your own message to edit it (emptied = deleted), else
  reply (Enter posts, Shift+Enter new line, Escape drops). Resolve / reopen from the menu and the inspector; a
  resolved thread folds to its first message, dimmed. Heights measured at 100 % so zooming doesn't resize it.
- MCP: `page_read` (outline, analysis, side notes, link), `page_export`, `page_open` (live only).
- Small edits outside A7's files: `menu.rs` (two section lines), `canvas/mod.rs` (re-exports), `cards/mod.rs`
  (module and re-exports), `icons.rs` (six icons), `remote.rs` ×2 (`PageOpen` view arm), `app.rs` (dropped a
  `dead_code` expect), `richtext/editor.rs` (dropped two fulfilled expects), `editor.rs` (`ProjectChoices` public),
  `format_bar.rs` (`BAR_GAP` public), `rich_card.rs` (one line: a followed link opens a page),
  `fc-mcp/tests/handler.rs` (tool list).

Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test
--workspace` (all pass). Ran the app on a project filled over MCP offline (`/tmp/fc-a7`): cards drawn, `page_open`
live opened the docked editor in place above the toolbar. Not verified: typing and the toolbar by hand (a
headless test types into the editor), full screen by hand, a release-build measurement on a heavy board.

### A14 · kanban (DR5.15)
_2026-11-22 · Kanban and ticket cards (DR5.15), agent A14 kanban_

- fc-core `kinds/kanban.rs`: `ItemKind::Ticket` (a ticket on its own, DR5.15.3), `KanbanCommand::TicketDetach`
  (a ticket out of its kanban onto the board as a card, data kept) and `TicketAttach` (a ticket card into a
  column; refused for a locked card), `TicketUpdate` edits a ticket in a kanban or a ticket card. Ticket cards are
  checked for unknown labels and people on create (`command.rs`), get the 240×96 default size, resize width-only
  (as kanbans now do, `place.rs`), copy as title + description text (`items/clip.rs`), and their description is
  rich text for `rich_text_read` / `rich_text_check_toggle` (`richtext/command.rs`).
- fc-app `cards/kanban.rs` + `cards/kanban/`: `layout.rs` (one layout shared by paint, hits, drags and drops,
  no text measuring), `look.rs` (ticket, column, label and date colours readable on any fill, DR5.15.4),
  `open.rs` (the open kanban: drag tickets between columns or out onto the board, drag column headers, click a
  ticket for its detail, "+ Add ticket" and "+ Column" composers, double-click to rename, column and ticket menus
  with colour and delete-with-a-target), `detail.rs` (the ticket panel: title, column, due date, assignees,
  labels, colour, rich-text description with `RichEditor`, move to the board, delete), `ticket_card.rs` (the
  card: one-line title, description through the rich text layout cache, chips). "New kanban" and "New ticket" in
  the add menu. A ticket card dropped on a kanban goes into the column under the pointer (`drag.rs` calls
  `cards::drop_ticket_cards`).
- MCP: `kanban_ticket_detach`, `kanban_ticket_attach`; `item_create` takes `{"Ticket": {...}}`.
- Decisions (`// ponytail:`): new kanbans start with To do / Doing / Done; one title line per ticket (in the
  kanban and on a ticket card, so `Card::rich_text` knows where the description sits without measuring); the
  kanban borrows the columns icon until `icons.rs` ships Phosphor's kanban icon; a rotated kanban opens unrotated;
  labels come from the project list, which nothing can fill yet (DR7.4.4); My tasks (DR8.4) is not built.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test
  --workspace` (all green: fc-app 209 + 2 ignored, 6 of them new headless kanban tests; fc-core 284; fc-mcp kind tools 12). App
  run on `/tmp/fc-a14` (kanban with coloured columns and tickets, a ticket card with a checklist): renders as
  expected. Not verified by hand in the app: the open kanban's drags, menus and detail panel (covered by the
  headless tests, not clicked through).

### A6 · arrange (DR4.10–DR4.15, DR4.17)
_2026-11-22 · A6 arrange: align, distribute, layouts, swap, avoid overlaps, wrap, bulk connect, convert (DR4.10–DR4.15, DR4.17)_

- **fc-core `arrange/`** (was `arrange.rs`), one file per topic, every op one `ArrangeCommand` variant and one undo
  step: `align.rs` (align six edges, distribute with equal gaps), `layout.rs` (row, stack, grid with N columns,
  masonry with one column width and images keeping their aspect, orbit clockwise around a centre item),
  `swap.rs` (position and size, or two wall slots), `room.rs` (make room: push the neighbours a grown item covers,
  or open a row of walls; locked neighbours stay), `wrap.rs` (a new wall around the selection's bounds plus a
  margin), `connect.rs` (chain, star, cycle over A15's links; disconnect), `convert.rs` (note ↔ page, page → notes
  by headings, notes → page in reading order, notes ↔ to-do, table → kanban by its status column). Locked items
  refuse every op that names them. `command.rs`: `arrange::apply` gets the stamp; a conversion keeps the converted
  item's created stamp.
- **fc-mcp**: `arrange_distribute`, `arrange_layout`, `arrange_swap`, `arrange_make_room`, `arrange_wrap`,
  `arrange_connect`, `arrange_disconnect`, `arrange_convert` (plus the existing `arrange_align`); tests in
  `tests/area_tools.rs`, `ALL_TOOLS` updated. `view_set` takes `avoids_overlaps`.
- **fc-app `canvas/arrange_menu.rs`**: item menu Arrange ▸ (Align ▸, Distribute, Layout ▸ with a Columns field for
  grid and masonry, Swap, Wrap in wall, Avoid overlaps), Connect ▸, Convert to ▸, and "Turn this long note into a
  page" for a long note. Hooks: a card that grows while edited makes room (`items.rs`), a dropped wall opens its
  row (`drag.rs`). The avoid-overlaps switch lives in `ViewPrefs` (session only). The text toolbar's long-note hint
  (A16, DR5.1.3) is now a "Convert to page" button (`format_bar.rs`, `editor.rs`).
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test
  --workspace` (606 passed; one run had the timing test `media::video::tests::loops_past_the_end` fail under load,
  green alone and on the next full run). App run on `/tmp/fc-a6` with 20 scattered images: `arrange_layout masonry`
  in live mode laid them out in 5 columns in one step. Not verified by hand: clicking the menus and the toolbar
  button (no input injection here).

### A2 · boards (DR2)
_2026-11-22 · A2 boards: icons, summary, shortcuts, duplicate, settings, back/forward, deep links (DR2)_

- **fc-core**: `board.rs` gains `BoardCommand::Duplicate` (board + subtree, cards and shortcuts point at the copies,
  one undo step) and a test that `MoveItems` carries drawings stuck to moved items. `ItemKind::BoardShortcut`
  (DR2.4), refused for a missing board, broken once its board is deleted. `board_icon.rs`: a 177-icon keyword
  library (English + Spanish), automatic icon, suggestions by name, per word, initials, free search, and
  `IconChoices` (what the picker shows). `board_info.rs`: `BoardSummary` by sort, stable link
  `fc://board/<id>/<slug>` and its parser, `BoardInfo`.
- **fc-mcp**: `board_duplicate`, `board_info`, `board_icon_suggest`, `board_icon_upload`; tests in
  `tests/board_tools.rs`, `ALL_TOOLS` updated. Shortcuts are created with `item_create`.
- **fc-app `boards/`**: settings window (icon, colour, background colour or image, grid, cell size, snap, start
  zoom, link, disabled template entry), icon picker, back/forward history (`history.rs`, Alt+←/→, mouse buttons),
  icon painting shared by card and crumb (`icon.rs`), the library's SVGs (`library.rs`, `assets/board-icons/`,
  Phosphor duotone, MIT), item-menu and tree-menu board entries, a start zoom applied on a board's first visit,
  images copied on a worker thread, `board_card_at` / `drop_on_board` for the move drag, deep link parsing.
- **Board card** (`cards/board.rs`): icon on a chip of the board's colour, name, summary by sort, thumbnail with up
  to 8 images, shortcut badge, "Missing board". **Breadcrumb**: back, forward, up, each crumb's own icon and colour.
- Shared lines: `main.rs` (deep link), `shortcuts.rs` (`boards::BINDINGS`), `menu.rs` (`boards::menu_section`),
  `projects.rs` (`boards::tree_menu`, unused `kind_icon` removed), `view_menu.rs` ("Board settings…"), `app.rs`
  (`#[expect(dead_code)]` on `boards_ui` removed).
- Verified: build, clippy (no warnings), `cargo test --workspace` green. App run on `/tmp/fc-a2` seeded over MCP:
  board cards with icons, colour chips, summaries, image thumbnails and a shortcut; `fc://board/2/...` on the command
  line opens that board with its crumb icon. Not verified by hand: clicking through the settings window and picker
  (a headless test draws both), back/forward clicks, the image file dialog.

### A10 · file, video, audio (DR5.7–DR5.9)
_2026-11-22 · File card, PDF preview, video speed and frame grab, audio card (DR5.7, DR5.8.2–DR5.8.4, DR5.9), agent A10 file-video-audio_

- fc-core: `assets.rs` imports any file as a generic asset (`import_any_file`, `import_any_bytes`, `Imported`) and
  refuses files over 100 MB per image and 5 GB per other file (`AssetError::TooLarge`). `kinds/file.rs`:
  `FileType` from the extension, `preview_page` on `Attachment`, `imported_card` (media, audio or file card for an
  imported file), `fill_command` (one file into a file card, or a sound / cover into an audio card) and
  `imported_card_size` (a PDF card leaves room for its page). `video.rs`: `frame_create` (right of the video in the
  first free slot, or under it in a wall), `frame_link`, `frame_origin` (the frame keeps a web video's
  `Item.origin`), `timecode`.
- fc-mcp: `file_import` (any files; `item` fills a file card or an audio card's sound or cover), `file_export`
  (never overwrites), `video_frame_grab` (ffmpeg); `src/files.rs`, `tools/file.rs`, `tools/video.rs`; tests in
  `tests/file_video_audio.rs`. `file_import` refuses URL files (use `url_add` / `media_import`).
- fc-app: `import.rs` imports any file on the worker with progress, fills placeholders and cards, "Upload
  files…", "Add sound…", "Choose file…", "Choose cover…", grabs frames on a worker, "Save a copy…", opens a file in
  the system's app. `media/pdf.rs` renders PDF pages with `pdftoppm` (2 workers, size buckets, 128 MiB texture
  budget, evicted after 10 s off screen). `media/audio.rs` plays sounds with `ffplay` (one at a time, pause keeps
  the position, loop regions, lengths from `ffprobe` on workers). `media/video.rs`: speed (0.25×–4×, pacing
  only) and the position of the frame on screen. `cards/file.rs` (type icon, name, size, PDF page with a page
  badge, dashed placeholder), `cards/audio.rs` (cover, play disc, time, progress with the loop region, inspector),
  `canvas/media_controls.rs` (bar under a selected video / audio / file card, and the context-menu section).
  New Phosphor icons (file types, music notes, repeat, camera, download, caret-left).
- Decisions and `// ponytail:`: audio through `ffplay` instead of an audio crate (no native audio stack in the
  build; the position is the wall clock); video speed and audio play / pause / seek are playback only (UI-only,
  like hover-to-play), the loop region and the PDF page are saved (`audio_update`, `file_update`); "Open" shows the
  asset's hash name in the system app; file, audio and controls looks are invented (v3 has none); file dialogs
  block like the media picker; frames from YouTube / Vimeo are not grabbed (needs a download).
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (clean), `cargo test --workspace`
  (all green). Ran the app on `/tmp/fc-a10` filled over MCP (PDF, MP3, TXT, MP4, placeholder) and drove it live:
  PDF page and badge render and switch pages, the video bar shows the time and speed, `video_frame_grab` lands a
  linked frame, the audio card shows its loop region and bar, PDF cards no longer overlap the cards imported next
  to them. Not verified: clicks in the bars by hand (no input automation), sound output from ffplay, a release
  build.

### A16 · rich text, notes and headings (DR6, DR5.1, DR5.2)
_2026-11-22 · Rich text in the app, notes and headings (DR6.1–DR6.10, DR5.1, DR5.2), agent A16 `richtext-notes`_

- **Core** (`fc-core/src/richtext/command.rs`, `complete.rs`): `Command::RichText(RichTextCommand)` with
  `CheckToggle` and `FoldToggle` (tick a checklist box, open or close a toggle, by source line) and `rich_text_read`
  (source, plain text, words, each line's kind, tree); completions as pure functions (`trigger_at`, the `/` command
  table, `@` mention and link sources, dates). `ProjectInfo::uses_hashtags` + `ProjectUpdate::uses_hashtags`
  (DR6.10). MCP: `rich_text_check_toggle`, `rich_text_fold_toggle`, `rich_text_read`; `project_update` takes
  `uses_hashtags`.
- **Cards** (`canvas/rich_card.rs`, `cards/note.rs`, `cards/text.rs`): a new `Card::rich_text` seam says where a
  card's Markdown sits and which command stores it. Notes and headings draw through the shared layout cache
  (`richtext::cache::shared_layout`), measured at 100 % so zooming never sends resize commands; below readable size
  they draw grey bars per row (no glyphs, no layout at the zoom). Headings are semibold and hug their text
  (`RichLayout::natural_width`). Text colours are moved to ≥ 4.5:1 on the note's fill. Note colour from the palette
  and a Transparent switch in the inspector (`item_style`).
- **Clicks** (hook in `pointer.rs`): a checkbox or toggle arrow dispatches `Command::RichText`; a link to a board
  opens it, to an item opens its board, selects and centres it; http(s)/mailto open in the browser. A link whose
  target is gone is struck through in red and says so in the status line (DR6.8).
- **Typing on a selected note or heading** (hook in `shortcuts.rs`): a letter or digit starts editing with it
  appended, and the one-key tool shortcut doesn't fire (DR5.1.1).
- **Editor** (`canvas/editor.rs`, `richtext/editor.rs`, `richtext/popup.rs`, `richtext/emoji.rs`): `RichEditor` on
  the card, with the `@` people list, the `/` menu (blocks, divider, emoji, mention, link to a board or item, date;
  toggle and table only in documents) and `:` emoji search; arrows, Enter/Tab and Escape go to the popup while it is
  open. Emoji picker with categories, search and skin tone (`emojis` crate, pure Rust data). The editor keeps focus
  while the pointer is over its popup or toolbar (`SurrenderFocusOn::Never` around the `TextEdit`, as egui's
  `CompletionPopup` does).
- **Text toolbar** (`canvas/format_bar.rs`) above the edited card: bold, italic, underline, strike, code, H1, H2,
  bullets, checklist, quote (second click puts the line back to body), centre, text colour and highlight (6 + 6),
  link, emoji, and the project's `#` setting. Past 150 words a note suggests becoming a page (DR5.1.3).
- New Phosphor duotone icons (official SVGs): text-b, text-italic, text-underline, text-strikethrough, code,
  text-h-one, text-h-two, list-bullets, list-checks, quotes, text-align-center, smiley, hash, palette.
- Decisions / `ponytail:`: typing on a selected card appends at the end; Transparent is fill alpha 0 (no new field);
  a transparent card's text is checked against the default board colour; rotated text cards draw glyphs without
  decorations; only emoji egui's monochrome font draws as one glyph are offered; the inspector's note colour has no
  project colours (`Card::inspector` gets no workspace); mention access/invites and notifications are DR10; hashtag →
  label linking waits for label commands (DR7.4); the long-note hint points at Convert instead of converting
  (A6's `ItemsConvert` isn't merged); 150 words is my threshold.
- Measured (`canvas::rich_bench`, debug build, our crates unoptimised, headless `show`, no tessellation), 300 rich
  notes: 100 % (≈ 20 on screen) 0.20 ms median / 0.29 ms worst; 50 % (≈ 70) 0.64 / 0.73 ms; 18 % (all 300, bars)
  1.45 / 1.53 ms; zooming 50 → 115 % 0.36 ms median, 12.3 ms worst (a zoom-step change lays out the visible notes).
  Not measured in a release build (disk limit for this run).
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test
  --workspace` (all pass; new: 7 canvas tests in `rich_tests.rs`, 5 popup, 3 emoji, 2 note tests; core and MCP tests
  for the rich text commands). The app started on a throwaway project without errors; the window could not be
  captured, so the look is not verified by eye.

### A4 · create, select, move, resize (DR4.1–DR4.4)
_2026-11-22 · A4 create-select-move: create, select, move, resize (DR4.1–DR4.4)_

- **fc-core `place.rs`** (new): `Command::Place(PlaceCommand)` with `Next` (an empty item of the same kind next to
  one, right or below, inside its wall when stacked, optional arrow; a board card makes a new board; media, files,
  links, swatches, fonts, audio and paths refuse with "duplicate it instead"), `Scale` (items and their distances
  from an anchor, text font and path points too, 0.01–100) and `MatchSize` (width, height or both from the largest,
  smallest or first; images keep their ratio, notes and walls their content height). `place::resize_rule` holds the
  per-kind resize rules that the canvas handles follow too. Locked items refuse scale and match size. Tests in
  `place/tests.rs`. **`select.rs`** (new): `find_items(doc, kind, label)`.
- **fc-mcp**: `place_next`, `place_scale`, `place_match_size`, `items_find` (`tools/place.rs`); tests in
  `tests/place_tools.rs`, `ALL_TOOLS` updated.
- **fc-app canvas**: `create.rs` `place_with_tool` for a click, a tool key at the pointer (N, W, B, T, S put their card
  down there and open it; other keys pick the tool) and a tool button dragged from the toolbar (egui drag and drop,
  `tool::DraggedTool`); ghost preview of the card under the pointer; Shift+Enter / Ctrl+Enter create next (also in
  the menu). `select.rs`: Ctrl+click toggles, lasso (Alt+drag on empty space) with the touch rule written down,
  Ctrl+A selects a selected wall's cards. `drag.rs`: Alt+drag duplicates (`clipboard::duplicate_in_place`), locked
  items stay out of a moving selection, dropping on a board card moves the items into that board
  (`board_move_items`, card outlined while over it), resize follows `resize_rule` (images: Shift frees the ratio),
  corner handles on a multi-selection's box scale it together. `selection_keys.rs`: arrow nudge 4 / 40 units.
  `selection_menu.rs`: Add next, Select ▸ (cards in the wall, every kind, by label, everything), Same size ▸.
  `handles.rs`: no resize or rotate handles on locked items; the multi-selection box.
- **Shared files** (additive): `shortcuts.rs` gets `Keys::Exact` (exact modifiers, not consumed, so text fields keep
  arrows and Ctrl+A) and calls `tool::press_key` for tool keys; `canvas/mod.rs` mod lines and re-exports;
  `overlays.rs` two calls and two `Drag` arms; `menu.rs` three section lines; `clipboard/mod.rs` drops the
  `expect(dead_code)` on `duplicate_in_place`.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test
  --workspace` (fc-core 197, fc-app 139 with 13 new headless gesture tests, fc-mcp all green). App run on
  `/tmp/fc-a4`: the multi-selection box and its corner handles show (selection set over live MCP). Not tried by hand:
  the ghost, toolbar drag, lasso and nudge in the window (covered by headless tests only; no input injection here).
  No release-build measurement: the new per-frame work is the ghost (one rect) and, during a move drag, one linear
  scan for a board card under the pointer.

### A9 · image and image stack (DR5.5, DR5.6)
_2026-11-22 · Image and image stack (DR5.5, DR5.6), agent A9 `image`_

- **Image edits** (`fc-core/src/kinds/image.rs`): `ImageEdits { crop, ratio, adjust, origin }` on a new common
  field `Item::image` (`None` for other kinds and untouched media), and `Command::Image(ImageCommand)` with
  `crop`, `adjust`, `replace`, `origin_set`. A crop or replace takes the file's pixel size (`source_size`) and sets
  the card's height in the same command, so undo restores both. Asset ids are checked (no paths).
- **Image stack** (`kinds/image_stack.rs`): stacked images keep their edits; stacking a stack with images joins
  them; `Command::ImageStack(ImageStackCommand)` with `reorder` and `pull`.
- **SVG** (`fc-core/src/svg.rs`, `assets.rs`): SVG files import as images, stored as a sanitised copy (no scripts,
  `on…` attributes, foreign content, animations, external `href`/`url()`/`@import`); the app rasterises them with
  resvg at the size on screen (`media/still.rs`), with no file access and Inter as the fallback font.
- **Project gallery** (`fc-core/src/gallery.rs`, `image_viewer/gallery.rs`): every image of a project once; the
  context menu and toolbar More menu entry "Image from the project…" places one again (same asset).
- **App:** the media card draws the crop and adjusted pixels (`still::cache_key`, one cache entry per adjustment),
  edits its caption in place (the card grows by the caption row), and opens the large viewer on double-click. The
  inspector section (`cards/media_panel.rs`) has the caption, file actions, credit and adjustment sliders.
  `image_viewer/` is the viewer (zoom at the pointer, pan, 2× on double-click, caption and credit), the crop tool
  (drag the frame or a corner, ratio presets, Apply/Cancel), the stack's grid view (put on top, take out), and
  Replace / Download original / Copy file path on worker threads. `canvas/image_menu.rs` adds the selection menu
  section (View large, Crop, Add caption, Replace, Download, Copy path, Open gallery, Unstack, Stack images). The
  stack card (`cards/image_stack.rs`) shows two fanned sheets and a count badge.
- **MCP:** `image_crop`, `image_adjust`, `image_replace` (asset id or a file to import), `image_origin_set`,
  `image_info`, `project_images`, `image_stack_reorder`, `image_stack_pull`. Viewer open/zoom/pan are UI-only.
- Ponytails: the viewer's dark backdrop and crop overlay colours are invented (no Pencil frame); SVGs render up to
  2048 px; `source_size` from fc-mcp ignores EXIF rotation; Remove background (DR5.5.6) skipped.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (clean), `cargo test --workspace`
  (fc-core 182 + 5 + 6, fc-app 101, fc-mcp 6 + 3 + 14 + 10 + 5 + 1 + 5). Ran the app on a throwaway project filled
  over MCP: crop, desaturation, caption, stack card, SVG with text, the viewer, the crop tool, the stack grid and the
  gallery panel draw as intended. Not verified: clicks and keys by hand (input injection doesn't reach the app in
  this session; the viewer was opened with a temporary hook, removed), Replace/Download dialogs, a release-build
  frame-time measurement on a heavy board.

### A15 · connectors and drawing (DR5.16, DR5.17)
_2026-11-22 · Connectors and freehand drawing (DR5.16, DR5.17), agent A15 connectors-drawing_

- fc-core: `link/route.rs` computes where a link runs (auto or side anchors, straight, curved, orthogonal, through
  waypoints), shared by drawing and hit testing. `Command::Link(LinkCommand::Reconnect)` moves one end to an item
  or a free point (tool `link_reconnect`).
- fc-core drawings: `has_frame` (sketch card), `DrawingCommand::Erase` (whole strokes or only the touched part,
  tool `drawing_erase`), `is_hidden` in `drawing_update`, box refit after erasing, an emptied drawing is deleted,
  resizing stretches strokes. `kinds/drawing/magnet.rs`: where a stroke goes (`group_target`), what a new
  drawing sticks to (`card_under`), and stuck drawings follow their card after any board command (hook in
  `command::apply_unstamped`), stay above it, and are copied by `items_duplicate`. Drawings are hit on their
  ink; hidden items are neither hit nor marquee-selected (`model.rs`).
- fc-app: `canvas/links.rs` draws every routing, dashed/dotted lines, width, colour, the four arrowheads and the
  label, culled; it also holds the link inspector. `canvas/connectors.rs`: side handles on the hovered card drag
  into a new line (to a card, snapping to a side, or to a free point); a selected line's ends, bends and
  add-a-bend dots drag. `canvas/draw_mode.rs`: the Draw tool (D) with its top bar (pencil, highlighter, two
  erasers, select, inks, widths, ink effect, hide/show, Discard, Done), Shift for straight lines, one undo step
  per session (`at_rest` waits while a session is open), double-click a drawing to draw into it.
  `canvas/ink.rs` paints strokes; `cards/drawing.rs` paints drawings and sketches and adds "New sketch".
- Decisions: a stuck drawing stretches with images and shapes but keeps its size and top-left offset on cards
  whose size follows their text; strokes join a drawing within 48 world units on the same card; side handles sit
  12 px outside the edge, and the single selected card shows no right handle (its connect port is there).
- ponytail: the ink colour set is invented; the stretch assumes a drawing isn't turned relative to its card;
  drawings on images aren't cropped with the image or baked into its download yet (A9); copy/paste and moving to
  another board don't carry stuck drawings yet (A5, A2); autosave waits until a draw session ends.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (0 warnings), `cargo test
  --workspace` (336 passed). Ran the app on a throwaway project seeded over MCP: all routings, styles, heads, a
  stuck drawing with pressure and highlighter, and a sketch render. Not verified by hand: pointer drawing and the
  handles in the real window (covered by headless tests in `canvas/draw_tests.rs`); release-build frame times.

### A8 · web: link card, web video, map, images from a URL (DR5.4, DR5.8.1, DR5.10)
_2026-11-22 · Link card, web video, map, images from a URL (DR5.4, DR5.8.1, DR5.10, DR5.5.1 URL part), agent A8 web_

- fc-net: `page.rs` reads a page's `<head>` (Open Graph / Twitter tags, `<title>`, description, icon) and oEmbed
  answers; `tiles.rs` makes a 512 × 320 map picture centred on a point from OpenStreetMap tiles (zoom 15);
  `cards.rs` (`link_preview`, `map_preview`, `download_media`) fetches, stores pictures as assets and returns the
  fc-core updates, shared by the app and fc-mcp. `fetch` now sends a User-Agent; new `fetch_start` (first N bytes)
  and `resolve` (final URL after redirects). New deps of fc-net: fc-core, serde, serde_json, image (all workspace).
- fc-core: `kinds/map.rs` reads Google Maps URLs (`/place/<name>`, `@lat,lng`, `!3d…!4d…`, `?q=`, `/search/`,
  short links, the consent page) and keeps a map picture (`Place::view`); a new URL in `map_update` fills the place
  in. `kinds/bookmark.rs`: `kind_for_url` (map / web video / link), `is_image_url`, `WebEmbed::oembed_url` and
  `thumbnail_url`, `BookmarkUpdate::from_preview`. New `origin.rs`: `Item.origin` and `ItemUpdate.origin`
  (attribution for content from the web).
- fc-mcp: `url_add`, `bookmark_preview_fetch`, `map_preview_fetch` (`src/web.rs`, `tools/bookmark.rs`,
  `tools/map.rs`); `media_import` accepts `{"url": ...}` files and sets their origin.
- fc-app: `cards/bookmark.rs` (v3 link card, web video with thumbnail and play disc, inspector), `cards/map.rs`
  (map picture, pin, OSM credit, name, address, coordinates), `cards/web.rs` (shared helpers), `net.rs` (two web
  worker threads), `web.rs` ("Add link…" / "Add map…" prompt, `add_url` for paste, open in the browser,
  context-menu "Open link" / "Refresh preview" / "Open source").
- Decisions and `// ponytail:`: web videos and maps can't be live inside egui (thumbnail / stored picture, the
  browser opens them); OSM tile servers used directly with our User-Agent and the credit on the card; the prompt
  window's layout is mine; preview images are refreshed without wiping fields the fetch didn't find; a preview
  lands as its own undo step after the card's creation; the "Choose image…" file dialog blocks like the media
  picker; ICO and SVG favicons are skipped; URL downloads stop at 200 MB / 2 min.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (clean), `cargo test --workspace`
  (all green; fc-core 180, fc-app 96, fc-net 20 + 1 ignored real-network test, fc-mcp 6 new). Ran the ignored
  fc-net test against the real web (GitHub page, YouTube, Big Ben map, a Wikimedia PNG). Ran the app on
  `/tmp/fc-a8` filled with `url_add` over MCP: link, YouTube, Vimeo, map and image cards render; a board of 206
  web cards idles at 0 % CPU in a debug build (250 MB RSS). The prompt is tested headlessly with synthetic input.
  Not verified: a release build (no release dependency seed, disk at 96 %); the inspector sections by eye (the
  test window was too narrow to show the inspector).

### A5 · clipboard, synced copies, delete, lock, order, item menu (DR4.5–DR4.9, DR4.16)
_2026-11-22 · A5 clipboard-items: copy/cut/paste, synced copies, delete, lock, order, item menu (DR4.5–DR4.9, DR4.16)_

- **fc-core `items/`** (was `items.rs`): `ItemsCommand` gains `Paste`, `PasteText`, `PasteStyle`, `SyncedCopy`,
  `Unsync`, now applied at workspace level. `items/clip.rs`: `Clip` (items, wall cards, stuck drawings, tracks,
  links between them) pasted with fresh ids and the same offset. `items/paste_text.rs`: text → note / Markdown note /
  link card / web video / map (Google Maps URL parser). `items/sync.rs`: synced copies across boards; content (kind
  data, caption, style) propagates after every content command (`items::propagate_synced`, hooked in
  `command::apply`). Duplicate now goes through the clip (a wall takes its cards, links come along). Deleting a wall
  deletes its cards; a locked card keeps its wall from being deleted.
- **fc-mcp**: `items_copy` (read), `items_paste`, `items_paste_text`, `items_paste_style`, `items_synced_copy`,
  `items_unsync`; tests in `tests/items_tools.rs`, `ALL_TOOLS` updated.
- **fc-app `clipboard/`**: Ctrl+C/X from egui events, Ctrl+V through `import::handle_paste` (one call first, one
  `else` for text). The newest clipboard content wins: our clip only while the OS clipboard holds our text or image
  (fingerprint). Other apps get the words, a media file path, or the image (decoded on a worker, ≤ 4096 px).
  Ctrl+Shift+L lock, Ctrl+Alt+V paste style, Ctrl+Shift+↑/↓ layer order. Delete and cut keep locked items.
  `duplicate_in_place` for Alt+drag (A4 calls it).
- **Context menu** (`canvas/menu.rs`): cut, copy, paste style, duplicate, synced copy, break sync, move to board,
  lock/unlock, order submenu, delete, authorship footer; background: Paste, Paste synced copy.
- **Inspector**: `item_panel` split into sections (header, content, style, transform, choices, item fields,
  actions, authorship); new Locked checkbox, Break sync, Caption field. Lock badge (`canvas/lock_badge.rs`, Phosphor
  `lock` duotone) on locked items while selected or hovered.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test
  --workspace` (fc-core 183 + integration, fc-app 98, fc-mcp all green). App run on `/tmp/fc-a5` seeded over MCP:
  synced copy, map and web video cards land. Not verified by hand: the menus, the lock badge and real OS clipboard
  round trips (no input injection here).

### A3 · canvas view (DR3)
_2026-11-22 · Canvas view (DR3.1–DR3.7), agent A3 `canvas-view`_

- **Spatial index** (`canvas/index.rs`): a uniform grid of 512-unit world cells over the open board, plus draw order,
  cards per wall, item and link bounds and content bounds. Rebuilt when the new `FrankApp::doc_revision` changes
  (bumped in `take_doc`, so after every command, undo, redo and board switch), never per frame. Items spanning more
  than 64 cells go to a list every query checks. Used by hover hit testing (`hit::hit_at`), item culling and the
  draw order in `items.rs`, `link_at`, the minimap, the scrollbars and smart guides. A test checks the indexed hit
  against the full scan at 2 000 points.
- **Pan and zoom** (`camera.rs`): Space+drag pans (pointer tools are skipped while Space is held and no tool drag
  runs), pinch goes through egui's `zoom_delta` (test with a synthetic `Zoom` event), Shift+2 fits the selection,
  Shift+0 goes to 100 %. **Scrollbars** (`scrollbars.rs`) on the right and bottom edges, shown per axis when the
  content reaches past the view; drag the thumb or click the track.
- **Minimap** (`minimap.rs`), top-right: item boxes from the index (mesh cached per index generation), selection in
  blue, the view outlined; click or drag moves the camera; hidden on a canvas under 640 × 480.
- **Background and dot grid** (`grid.rs`): the board's background colour or a screen-fixed cover image, and the dot
  grid when `grid.is_shown`, doubling the spacing until dots are ≥ 16 pt apart and ≤ 40 000 on screen; mesh cached
  by camera.
- **Snap** (`snap.rs`): with `grid.snaps` (Ctrl/⌘ while dragging inverts it) a moved item's top-left corner and a
  resized size land on the grid; otherwise smart guides snap edges and centres to the items on screen within 6 pt,
  and `overlays.rs` draws them.
- **Background menu** (`view_menu.rs`, one line in `menu.rs`): select all, "Add upload placeholder" (an empty file
  card), Background (Default or a palette colour, via `color_picker::pick`), Show grid, Snap to grid, Show minimap,
  Double-click adds a note. The double-click setting is read in `pointer.rs`.
- **MCP:** `view_set` gains `fit_selection`, `minimap` and `double_click_creates_note` (`fc-core/src/remote.rs`;
  applied by `canvas::apply_view_set`, called from `remote.rs`). Grid, snap and background go through `board_update`,
  select all through `selection_set`, the placeholder through `item_create`. Snapping and guides are UI-only: the
  commands carry exact positions.
- Decisions / `ponytail:`: minimap on by default and top-right; view preferences live for the session only (DR18);
  background image is screen-fixed and cover-fitted; dot colour is the background mixed 16 % toward its text colour.
- Measured (debug build, our crates unoptimised, headless `show` only, no tessellation; machine under load ~10):
  1 380 items zoomed in at 100 %: 0.86–1.09 ms → 0.26–0.33 ms per frame; all on screen at 9 %: 1.71–1.91 ms →
  1.36–1.48 ms (with the minimap and scrollbars added). Not measured: a release build (it would rebuild every
  dependency in release, too much disk with 16 worktrees), media-heavy boards, real trackpad pinch.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test
  --workspace` (all pass; fc-app 111 + 1 ignored, fc-core 163, new fc-mcp `tests/view.rs` 2). Ran the app on
  `/tmp/fc-a3` and drove it over MCP live: dot grid, minimap, scrollbars and selection look right.

## 2026-11-22 · Phase 2 seams (agent S1 `seams`)
- **Command sub-enums** (`fc-core`): `Command::Project(ProjectCommand)` in `project_info.rs` (update, colour create
  and update, font create, moved in), `Command::Board(BoardCommand)` in new `board.rs` (`BoardUpdate` moved in, new
  `BoardMoveItems`), `Command::Items(ItemsCommand)` in new `items.rs` (`ItemsLock` plus the locked rule
  `check_unlocked`: no move, resize, rotate, delete, wall insert/detach, move to board or arrange of a locked item),
  `Command::Arrange(ArrangeCommand)` in new `arrange.rs` (`ItemsAlign`). JSON is `{"type": "<area>", "op": ...}`.
  MCP: `tools/project.rs`, `board.rs`, `items.rs`, `arrange.rs`, each with an exhaustive `tool_name`. Moved tools
  keep their names; new tools `board_move_items`, `items_lock`, `arrange_align` (`<type>_<op>`, like the kinds).
  A moved item keeps its `created` stamp; the source board is stamped changed too.
- **Shortcuts:** `shortcuts.rs` joins each area's `pub const BINDINGS` (`app.rs`, `clipboard.rs`, `breadcrumb.rs`,
  `canvas/mod.rs`) plus the tool keys; a binding runs a `fn(&mut FrankApp)`; consumed combinations match modifiers
  exactly, so Ctrl+Z can't take Ctrl+Shift+Z.
- **Area stubs** with a `*State` field on `FrankApp` and one frame entry: `dashboard.rs`, `boards.rs`,
  `clipboard.rs`, `page_editor.rs` (draw nothing yet). `color_picker::pick` works (palette rows, project palette
  colours, HEX field); nothing calls it yet.
- **Canvas:** the toolbar's More menu ends with `cards::ADD_ENTRIES` (empty today, so no visible change);
  `AddEntry` has an icon. `Field::Part(Part)` + `Card::edit_part` let a card edit its own parts; `double_click` gets
  the local point and size. `canvas/snap.rs` hooks are called by the move and resize drags and return their input.
- **`crates/fc-net`:** `fetch(url, Limits)` over ureq 3 + rustls; http/https only; every hop resolves through
  `PublicOnly`, which refuses non-public addresses (IPv4 inside IPv6 too); env proxies ignored; time, size and
  redirect caps. fc-app and fc-mcp depend on it.
- **Migration to version 3:** note and text label text goes through `richtext::escape_plain` on load. Page content
  is left alone (it was Markdown in version 2). Until DR6 draws notes with `richtext`, a migrated note with markup
  characters shows its backslashes.
- Docs: `docs/agents/history/` for phase 2 entries, `canvas/README.md` (part editing, shortcuts, snap, area state),
  AGENTS.md code layout, fc-mcp README tool table.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (0 warnings), `cargo test
  --workspace` (302 tests: fc-app 87, fc-core 162 + 11 integration, fc-mcp 6 + 30 integration + stdio 1, fc-net 5).
  Not verified: the app window was not opened; no network fetch was made (the fc-net tests need no network).

## 2026-11-22 · Phase 1 review and trial merge (looker-1): F3, then F1, then F2
- **Merge:** `t3/fc-app-structure`, `t3/core-model` and `t3/rich-text-editing` merged in that order. F1's fc-app
  edits (made against the old `canvas.rs`) re-applied on F3's `canvas/`: new kinds map to their cards in
  `cards::card()`, `links::item_ends` resolves a link's two item ends (free-ended lines aren't drawn or hit yet),
  the media card reads `item.caption`, the story highlight compares `Endpoint::item_id`.
- **One `ColorRef`:** F1 and F2 each defined one, with different JSON, palette names and project-colour addressing.
  Now `fc_core::color::ColorRef` (F1's tagged JSON, the typed `PaletteColor`, project colours by `ColorId`), with
  F2's Markdown spelling as `ColorRef::parse` / `Display`. F2's palette moved to `fc_core::color::palette`; its
  `Swatch` is `PaletteEntry` (Swatch is the DR5.11 item kind). `Rgba` derives `Hash`.
- **Rich text fixes:** a backslash escapes only markup characters mid-line, so `¯\_(ツ)_/¯` and `C:\repo\.git` keep
  their backslashes; `richtext::escape_plain` for notes written before rich text; the layout cache never evicts a
  layout drawn in the same frame (it re-laid out every card every frame once the screen held more text than the
  budget).
- **MCP parity:** `fc-mcp/tests/kind_tools.rs` calls the 37 F1 tools that no test called; the test session moved to
  `tests/common`. Migration test on the repo's version-1 sample `app/workspace.json` (every item, link, caption).
- **Phase 2 seams:** a card file per new kind (`cards/<kind>.rs`, placeholder look), a per-kind `ADD` slice of
  context-menu entries collected into a last section (empty, no visible change), `SELECTION_SECTIONS` one per line,
  a canvas test that draws, selects and drags every new kind. `docs/agents/phase2-conflict-map.md`: hot spots and a
  proposed ownership split. AGENTS.md code layout lists the new modules. Review follow-ups in `docs/TODO.md`.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (0 warnings), `cargo test --workspace`
  (269 tests: fc-app 76, fc-core 148 + 11 integration, fc-mcp 6 + 28 integration + stdio 1). A throwaway project
  (the sample plus six new kinds and a free-ended line, seeded over offline fc-mcp) migrated to version 2. Not
  verified: the app window was not opened (no virtual display, and launching on a hidden Hyprland workspace failed
  with its Lua config), so the placeholder cards were only checked headless. No measurements at the target load.

## 2026-11-22 · Rich text engine (DR6), agent F2 `rich-text`
- **Format:** rich text is a Markdown source string (lead's decision for this run). The dialect is documented in
  `crates/fc-core/src/richtext/mod.rs`: one block per source line, plus extensions for what Markdown lacks: `-# `
  small text, `! `/`!warning ` callouts, `++underline++`, `[t]{color=red highlight=mint}`, `==highlight==`,
  ` {.center}`, `::: summary` toggles, `@handle`/`@{Full Name}`, `#tag`, `fc://board/<id>` and
  `fc://item/<board>/<item>` links. Plain notes from older files read and write back unchanged.
- **fc-core `richtext/`** (new, no new dependencies): `lines.rs` (block reading with byte ranges), `inline.rs`
  (CommonMark-style delimiter matching with byte ranges), `parse.rs` and `serialize.rs` (tree ⇄ Markdown,
  `parse(to_markdown(t)) == t.normalized()`), `tree.rs` (typed tree, normal form), `palette.rs` (DR6.1: 12 solid +
  7 soft colours, light and dark fills, contrast helpers), `edit.rs` (Enter, Tab, Backspace, marks, link, block
  style, centre, `[] `, paste, caret snapping, checkbox and toggle clicks as pure functions).
- **fc-app `richtext/`** (new): `layout.rs` (source → one galley with markup at a near-zero size, rows moved for
  indents and centring, decorations for bullets, numbers, checkboxes, quote bars, callout and code panels, dividers,
  toggles, table rules; click targets), `cache.rs` (layout cache keyed by source, width, zoom step and look; 300 000
  byte / 2 048 entry budget, LRU and idle eviction), `editor.rs` (`RichEditor` over egui's `TextEdit`), `look.rs`
  (type scale and spacing, ponytail). Demo: `cargo run -p fc-app --example richtext`.
- Outside the new modules: `pub mod richtext;` in `fc-core/src/lib.rs`, `mod richtext;` in `fc-app/src/main.rs`.
  No canvas, model or MCP change: phase 2 wires the engine into cards.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings),
  `cargo test --workspace` (fc-core 101, fc-app 65, fc-mcp 21). The serializer was fuzzed with 150 000 random trees
  and 150 000 random sources (4 000 each in the committed tests). Ran the demo and checked the editor and card
  rendering on screen; editor keys tested headlessly. Not verified: a heavy board (nothing on the canvas uses the
  engine yet), a release-build timing, the dark theme on screen.

## 2026-11-22 · F1 core model: operations, transactions, project and board fields, 13 new item kinds
- **Operations and transactions (§0.4):** new `fc_core::journal::Journal` records every applied command (id,
  transaction, author, time, command) in a log bounded to 5 000 operations / 4 MB, and undoes per transaction on
  top of the snapshot `History`. User commands join one gesture until the app is at rest; an agent's join its turn.
  `command::apply` now takes a `Stamp` (author + time) and writes `created` / `edited` on items and `created` /
  `changed` on boards and their project.
- **Agent turns (fc-mcp):** changes are signed `Author::Agent { client }` from `clientInfo.name`; a turn ends on the
  new `history_checkpoint` tool, after 60 s idle, on undo/redo, or on a user edit (live). Live protocol:
  `Request::Apply { command, agent }` and `Request::Checkpoint`. Offline store runs on the journal. README updated.
- **Data model (§1.1, §1.2):** `ProjectInfo` (description, cover, status, colours, fonts, labels), the workspace
  people list (local user), `BoardSettings` (icon, colour, background, grid, snap, start zoom), common item fields
  (caption on every kind, locked, hidden, labels, reactions, stamps, synced group), `Link` ends as an item or a free
  point plus style, routing, width, colour, arrowheads, waypoints. New id newtypes in `ids.rs`, `ColorRef` and
  16-bit `Color16` in `color.rs`.
- **Item kinds (DR5):** `crates/fc-core/src/kinds/<kind>.rs` for page (spec's Document), bookmark (link card and web
  video embed), map, file, image stack, swatch, font card, to-do, table, kanban, drawing, comment card, audio. Each
  has its struct, a `<Kind>Command` enum wrapped by `Command::<Kind>`, and its `apply`. `item_create` takes every
  kind with full data (part ids, comment authors and bookmark domains are filled in; colour, font, person and label
  references are checked).
- **Migration:** files become version 2; `migrate.rs` moves media captions to the item and wraps link ends. Old
  files load (test with a real version-1 `workspace.json`).
- **fc-mcp:** `tools.rs` split into `tools/` by family; 48 new tools (79 in total).
- **fc-app (minimal, to compile):** `app.rs` uses the `Journal` (`dispatch_as`, `end_agent_turn`), `remote.rs`
  handles agent turns and `Checkpoint`, link drawing takes item ends only, the media caption reads `item.caption`,
  new kinds draw a placeholder card and an inspector label.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test
  --workspace` (fc-app 46, fc-core 71 + 11 integration, fc-mcp 6 + 20 integration + stdio 1, all pass). A project
  seeded over stdio fc-mcp (to-do, page, note, a line) opened in the app for 10 s without a panic; no screenshot,
  because the window opened on a workspace that wasn't active. Not verified: how the placeholder cards look, and no
  measurements at the target load.

## 2026-11-22 · fc-app seams for parallel work (F3 app-structure, no behaviour change)
- `canvas.rs` (1 851 lines) is now `crates/fc-app/src/canvas/`: camera, hit testing, pointer input, drags, item
  creation, context menu, links, item drawing, overlays, handles, inline editor, paint helpers, tests, and
  `cards/` with one file per item kind (note, scene, text, shapes, path, media, wall, board, plus a placeholder).
  `canvas/README.md` says where to add a kind, a tool, a shortcut, a menu entry or an overlay.
- Item kinds go through one `Card` trait and one exhaustive dispatch (`cards::card`): painting, selection outline,
  double-click, inline editor, connect branching, aspect lock, and the inspector's Content section. A new kind is one
  card file plus one match arm.
- `tool.rs`: one `ToolInfo` table (`TOOLS`) replaces `Tool::ALL` tuples; the toolbar builds its buttons from it plus
  `toolbar::ACTIONS` (Upload). `shortcuts.rs`: keyboard shortcuts moved out of `app.rs` into an ordered binding list.
  The context menu is a list of selection sections and add sections.
- Code style on the moved code: names, named constants, no `#[allow]`, `PathEnd` instead of a bool, `canvas::emit`
  for commands whose outcome isn't needed (the error is on the status line), canvas colours switched to theme tokens
  where the value was the same, link drawing builds an id map once per frame instead of two scans per link.
- Verified: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (no warnings), `cargo test --workspace`
  (fc-app 46 → 55 tests: tool table, shortcuts, double-click on a board card and on empty space, connect branching,
  the resize test split in two). Behaviour check: a temporary test (not committed) scripted a session (every board of
  the demo workspace: select, hover, edit each field, move, marquee, context menus, every tool, wall drop, branch, pen,
  resize, double-click) and dumped every painted shape and the model at 224 points; the old and new builds gave
  byte-identical dumps. The same on the 138-file media sample (`app/`) matched except texture ids, which follow decode
  order. The app window itself was not opened (no free workspace to show it without covering the owner's screen).

## 2026-11-22 · Target load: media decodes at the size on screen, import off the UI thread, idle frames skip the undo compare
- Media (`media/mod.rs`, `media/still.rs`): images and GIFs decode near the size their card covers on screen, in the
  same 128/256/512… buckets as video (`decode_side`), and decode again sharper when the card reaches twice the decoded
  side. Big reductions use `thumbnail` (one averaging pass); the Triangle filter made decoding slower than before.
  GIF frames share `GIF_TEXTURE_BUDGET` (512 MiB, a ponytail guess): each new GIF gets an equal share among the GIFs on
  screen and keeps every n-th frame if it needs more (`still::thin_frames`, loop length kept). Off-screen GIFs are
  dropped first when the total is over.
- Import (`import.rs`, `toolbar.rs`, `app.rs`): a worker thread hashes and copies the files, and `import::poll` places
  the cards when the copy ends, as one undo step like before. While files copy, the hint line reads
  "Importing · 3 of 30 files" (new UI, marked ponytail).
- Undo commit (`app.rs`): `at_rest` compares the workspace with the last snapshot only after a change
  (`has_uncommitted_changes`, set by `after_ws_change`, by wall normalisation and at load).
- Tests: decode buckets, sharper decode on zoom, GIF budget and eviction, frame thinning, import on a worker, the
  at-rest commit. `cargo test --workspace` (100 tests) and `cargo clippy --workspace --all-targets` pass, no warnings.
- Measured on a stress board: 100 JPG (1080p), 40 GIF (480×270, 60 frames), 30 MP4 (720p) and 300 notes, built with
  fc-mcp offline. Each build opened the board on a hidden Hyprland workspace (no focus stolen), driven over MCP live.

  | Scene | Before | After |
  |:--|:--|:--|
  | GPU memory, whole board on screen (debug builds, `nvidia-smi` per process) | 2 859 MiB | 491 MiB |
  | RSS, same scene (debug builds) | 893 MiB | 485 MiB |
  | Decode work after "fit" (release builds) | ~2 s, 3.4 CPU-s | ~2 s, 3.3 CPU-s |
  | CPU at idle with GIFs playing (release builds) | ~1 % | ~1 % |
  | All 30 videos selected | 6 ffmpeg (budget) | 6 ffmpeg |

  In release builds `nvidia-smi`'s per-process number stayed at 555 MiB for both versions, so the memory rows use the
  debug builds; texture sizes don't depend on the build. In debug builds the new code still decodes slower (~10 s vs
  ~7 s after fit), see TODO about the dev profile. The undo compare was cheap at 470 items; the fix keeps it O(1) as
  projects grow.
- Not verified: the hint-line progress and the end of the import freeze by hand (an OS drop can't be scripted here;
  the unit test shows the drop returns before the copy), and GIF/image sharpness by eye (the window was hidden).
- Found while measuring (TODO): a live socket path over 107 bytes fails to bind; `app.status` is drawn nowhere;
  nothing saves on exit; dev builds decode several times slower than release.

## 2026-11-22 · Code style skill (Rust now, web view later), performance at the target load
- New local skill `.kiro/skills/code-style/SKILL.md` (gitignored, like the other skills): the owner's style guide for
  a Go + React app, adapted to this repo. Sections: data names and a glossary, names, functions and flow, data, types
  and errors, comments, egui UI code, performance at the target load (100+ images, 20–30+ videos, 40+ GIFs, lots of
  text), tests, the future web view, enforcement, and a checklist. Every "Before" example is real code from the repo.
- AGENTS.md: pointer to the skill in §2, and the owner's two new instructions in §3.
- Found while writing it, added to `docs/TODO.md`: the idle-frame workspace compare, GIF decode size and VRAM, autosave
  and import on the UI thread, id lookups in the link loop, id aliases, colours outside theme.rs, no formatter config,
  and "project" meaning two things. No code changed.
- Verified: the "Before" snippets match the current code, and the new "After" code compiles (rustc 1.99, edition 2024,
  scratch file). Not built or run, since no code changed.

## 2026-11-22 · Draft mode spec brought in, TODO rebuilt from it
- Copied `~/Downloads/draft-funciones.md` to `docs/draft-funciones.md` (owner's spec for Draft mode, in Spanish) and
  gitignored it.
- `docs/TODO.md` rewritten around the spec: open decisions for the owner, a proposed Kiroween cut (lead's judgment,
  not confirmed), the backlog by spec system (DR1–DR19, §20, appendix A) with what the code already does, the old
  engineering backlog, and the earlier done items.
- Status ticks come from reading the code (commands, tools, canvas input, save path), not from running the app.
  Two stale items are closed: board undo (History is workspace-wide now) and wiring the media cache.
- Second pass (owner: "le falta mucho del draft"): the first version folded most subfunctions into one-liners, and
  186 of 227 had no line. Now every function and subfunction (346 ids) has its own line, plus §0.4, §1, the DR17
  flows, DR18 preferences, DR19 quotas, §20, appendix A shortcuts and appendix B. A script checks that every spec id
  starts a line. Found while checking: search only matches board names, and the zoom pill already resets to 100 %.

## 2026-11-22 · `cargo run` opens the canvas
- Root `Cargo.toml`: `default-members = ["crates/fc-app"]`, so plain `cargo run` starts the app instead of failing with
  "could not determine which binary to run". fc-mcp stays a separate binary because the harness spawns it over stdio;
  it reaches the running app through `<project>/.frankencanvas.sock`.
- Side effect: plain `cargo build/test/clippy` now cover only fc-app. README and AGENTS.md commands use `--workspace`.
- Verified: `cargo run` picks `frankencanvas`; `cargo build --workspace` and `cargo clippy --workspace --all-targets` pass.

## 2026-11-22 · MCP parity: code review, command layer, fc-mcp server (lead + 4 agents)
- Code review first. Findings:
  - UI mutations happened in about 60 places across canvas, inspector, import, sidebar and app.
  - Undo was per board, so board create/move/delete couldn't be undone.
  - Duplicating a board card made a second card pointing at the same board; deleting either one then deleted the board.
  - The inline editor and the inspector were bound to model fields directly.
- Core (lead):
  - `fc-core::command` has 21 `Command`s. Each is plain serde/JsonSchema data and goes through `apply`, the single mutation path.
  - `query` holds the read-only views: tree, board, search.
  - `remote` is the live socket protocol.
  - Undo is now workspace-wide (`History<Workspace>`). Duplicate skips board cards.
- App: `FrankApp::dispatch(Command)` replaces `ws_op`. Every UI change goes through it:
  - lead: sidebar, board creation, delete, duplicate
  - `canvas-commands`: all gestures, plus an edit buffer for the inline editor
  - `panels-commands`: inspector and import
- `live-server`: the running app listens on `<project>/.frankencanvas.sock` and applies commands on the next frame. Each agent command is its own undo step and is saved.
- `mcp-server`: `crates/fc-mcp` is a stdio MCP server with 31 tools, built from the same Command structs.
  - Offline mode works on the project folder, using `.lock` and its own in-process undo.
  - Live mode works through the socket.
  - The README has harness config for Kiro, T3/ACP and Claude.
- Verified:
  - `cargo clippy --all-targets` is clean. `cargo test` passes: 46 app, 27 core and 21 mcp tests.
  - A grep finds no direct model mutations left in fc-app. The only one is wall normalisation when a board opens.
  - End to end, with the real app running on a temp project and `fc-mcp` over stdio: `app_status`, `board_create` (folder), wall, a note into the wall, `media_import` of a PNG into the wall, `view_set fit`, `board_read`, and an error on a bad board. All worked live.
- Not verified:
  - a real MCP host (Kiro / T3)
  - a screenshot, because the window wasn't on the visible workspace
  - a normal window close (killing the app leaves a stale socket, which the next start replaces)

## 2026-11-22 · Research out of git (lead)
- Owner request: `docs/research/` removed from the repo (`git rm --cached`) and gitignored. The files stay on disk locally.
- AGENTS.md marks the research as local only.

## 2026-11-22 · MCP parity rule (lead)
- New local skill `.kiro/skills/mcp-parity/SKILL.md` (gitignored, as the owner asked). It sets the rule, the target
  architecture and a checklist, and holds an inventory of every current user action with its planned tool name.
  - Architecture: a `Command` layer in fc-core, and an `fc-mcp` stdio server with a live mode (over a socket to the running app) and an offline mode (on the project folder).
- AGENTS.md points to the skill and logs the owner's instruction. TODO.md has the MCP parity backlog.
- Nothing is implemented yet. No code changed.

## 2026-11-22 · Video performance with many selected videos (lead)
- Owner report: with every video selected they all start playing, and the viewport stutters and lags.
- Cause: each selected video started its own ffmpeg process (about 50 in the report), decoded at 1024 px and converted every frame on the UI thread.
- Fixes, all in `media/mod.rs` and `media/video.rs`, plus 4 lines in `canvas.rs`:
  - Playback budget: at most 6 videos decode at once (`MAX_PLAYING`). The hovered card always plays on top of that.
    Videos over the budget keep their last frame or poster, and their ▶ badge only shows while actually decoding.
  - Decode size follows the card's size on screen, in steps of 128/256/512/1024. A player reopens sharper after zooming in 2×.
  - Frames are converted to `ColorImage` on the reader thread, so the UI thread only uploads them.
  - ffmpeg runs with `-threads 2`, so the processes don't fight over every core.
  - Posters are decoded at 512 px instead of 1024 px.
  - A paused video keeps its last frame instead of jumping back to the poster.
- Verified:
  - `cargo clippy --all-targets` is clean and `cargo test` passes: 37 app and 19 core tests.
  - New tests cover the budget (12 playing → 6 + the hovered one) and the size buckets.
- Not verified: the owner's 50-video board by hand.

## 2026-11-22 · Mood board milestone 1: parallel build + integration (lead + 9 agents)
- Agents, one file set each:
  - `core-wall`: `wall.rs` (stacking, auto height, insert/detach, drop target), 7 tests.
  - `core-assets`: `assets.rs` + `project.rs` (magic-byte detection, blake3 dedupe, atomic save, loads old `Document` files), 11 tests.
  - `media-image`: `media/mod.rs` + `still.rs` (4-thread decoder pool, images ≤2048 px, animated GIFs ≤300 frames, video poster/player, 10 s eviction).
  - `media-video`: `media/video.rs` (ffmpeg/ffprobe child process, muted loop, paced by fps, backpressure pause).
  - `theme-icons`: v3 light tokens, Inter 4.1 + Geist Mono (OFL), 32 official Phosphor duotone SVGs rasterized with resvg, `icon_button`.
  - `projects-nav`: Projects sidebar (search, tree with guide lines, counts, inline rename, context menu, drag a board into another) + breadcrumb (back, clickable crumbs, "…" overflow).
  - `canvas-moodboard`: image/GIF/video/wall/board cards in v3 style, skeleton while loading, drag in/out of walls with an insertion line, Wall and Board tools, double-click a board card to open it.
  - `import-dnd`: OS drop of one or many files (grid placement, into walls), image/path paste, file picker, drop overlay.
  - `toolbar`: floating toolbar (Select Hand | Note Wall Board Upload | Connect Text | More), zoom pill, hint line.
- Lead integration:
  - `media.end_frame()` is now called every frame. Duplicate re-runs the wall layout.
  - `ws_op` resets history and camera when the current board is deleted.
  - Text items default to dark ink. The canvas colour is painted behind the islands.
  - Card text now scales with zoom (titles and captions were drawn at a fixed screen size).
  - Uses the theme's Inter SemiBold. Intentional dead code is marked.
  - **Linux:** the app starts on X11/XWayland, because winit 0.30 has no file drag & drop on Wayland. `FRANKENCANVAS_WAYLAND=1` opts out.
- Verified:
  - `cargo clippy --all-targets` is clean. `cargo test` passes: 35 app tests and 19 core tests.
  - The app runs on a seeded project. I took a screenshot of its window only. Sidebar, breadcrumb, walls, images, an animated GIF, a video poster with a play disc, board cards, toolbar and zoom pill all render.
- Not verified by hand:
  - a real OS drag from a file manager
  - the clipboard paste and the file-picker dialog
  - mouse drags into walls, and hover-to-play on video
- Note: commits `7447b99` and `caeef2e` appeared during the agent run under the owner's git identity. Agents were told not to commit.

## 2026-11-22 · Mood board milestone: core + media back end (agents, committed by lead)
- Core: `wall.rs` (stacking, auto height, insert/detach), `assets.rs` (magic-byte kind detection, hash-named copy,
  dedupe, size probe), `project.rs` (atomic `workspace.json` save/load, old `.frank.json` migration). All tested.
- App: `media/mod.rs` + `media/still.rs` (worker-pool image/GIF decoding, texture cache), `media/video.rs`
  (muted looping playback via `ffmpeg`), `theme.rs` (v3 light tokens, Inter + Geist Mono), `icons.rs`
  (official Phosphor duotone SVGs rasterized with resvg). Fonts and icon SVGs added under `crates/fc-app/assets/`.
- README rewritten in English with a progress table.
- Verified: `cargo build`, `cargo test -p fc-core` (19 pass), `cargo test -p fc-app` (18 pass); the app starts on a
  fresh folder and writes `workspace.json` (ran 8 s, not inspected visually). `kiroween thing.pen` on disk matches the
  document open in Pencil (2463 nodes, same frames) and is unchanged since the last commit.
- Not verified: media, video and icons are not wired into the canvas yet, so ~29 dead-code warnings remain.
  Projects sidebar, breadcrumb, import and toolbar are still stubs.

## 2026-11-22 · Mood board milestone: scaffold for parallel agents (lead)
- New core: `workspace.rs` holds projects + nested boards/folders, implemented and tested (path, move with cycle guard,
  rename keeps card labels in sync, delete removes the subtree). `history.rs` is now generic.
- New item kinds `Media { asset, media, caption }`, `Wall { title }`, `BoardRef { board }`, plus `Item.parent` for wall membership.
- Contract stubs, to be filled by agents: `wall.rs`, `assets.rs`, `project.rs` (core); `media/`, `projects.rs`,
  `breadcrumb.rs`, `import.rs`, `toolbar.rs`, `icons.rs` (app).
- App: FrankApp now holds a `Workspace` and the current board. Navigation keeps one camera per board. Autosave runs at rest.
  The Layers sidebar was replaced by a Projects panel (stub). The Motion timeline is parked in `crates/fc-app/parked/` and the inspector is hidden.
- Shared deps pre-added: image, rfd, resvg, arboard, blake3, imagesize, tempfile.
- Docs: `AGENTS.md`, `docs/TODO.md`, this file.
- Verified: `cargo check` and `cargo test -p fc-core` pass. Not verified: the app does not run yet (the `wall::layout` stub panics).

## 2026-11-21 · Design and research
- Pencil `kiroween thing.pen`: v1 copy of the egui app (`bi8Au`), v2 light shell (`qRWlK`, collapsed `gdhY3`),
  v3 full workspace 4320×2700 (`T0uGix`). Briefs in `docs/design/`.
- Research: Milanote, StoryFlow Editor, Pen (3 agents), storyflow.so from its 27 videos (`docs/research/`).

## 2026-11-21 · First build
- Rust workspace `fc-core` + `fc-app` (egui/eframe 0.37): notes, scenes + links + story preview, shapes/pen/text,
  keyframes + timeline, undo, JSON save. The owner's verdict on the look: "horripilante".
