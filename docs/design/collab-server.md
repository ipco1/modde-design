# Live collaboration: self-hosted server, built for modde.design

Status: design, nothing built. Replaces the one-paragraph proposal under DR10 in `docs/TODO.md` and fills in
Requirement 4 of `.kiro/specs/kiroween-cut/`.

## 1. Decision and sources

- **Owner (2026-12-03):** the public repo ships a self-hosted collaboration mode, and the app can also connect to
  **modde.design**, our own service. modde.design is private and free until we say otherwise. The self-hosted mode
  may do less, but it must work. Design the self-hosted mode with modde.design in mind.
- **Kiroween rules:** the repo must hold all the code the submitted project needs to work, under an open source
  licence. So the self-hosted server is part of the submission and is what the video demonstrates. modde.design is
  the business plan, not something the judges need.
- **Licence:** AGPL-3.0-only (AGENTS, 2026-11-26). The owner holds the copyright, so the private service may build on
  the open server without publishing its own code. That holds only while every line in the open crates is the
  owner's: outside contributions need a CLA first (open decision O5).
- **How others do it:** Figma's multiplayer (Figma blog, "How Figma's multiplayer technology works", 2019) uses one
  server as the authority per document, applies changes per property with the last writer winning, has clients
  create ids that carry the client's number so they never collide, and orders children with fractional keys.
  Replicache and Linear use a similar client model: apply your own change at once, then rebase it on what the
  server confirmed. This design follows them. Choices with no source are marked *judgment*.

## 2. The idea in one picture

The open server and modde.design are the same program. modde.design adds private plug-ins for accounts, storage
and billing. The app has one client, and the server tells it what it can do.

```text
                         ┌──────────────── fc-server (open, AGPL) ───────────────┐
 Modde app ──┐  wss://   │  HTTP + WebSocket ─► Room (fc-sync) ─► fc_core::apply  │
 Modde app ──┼──────────►│        │                 │                            │
 agent (MCP)─┘ via app   │      Auth           RoomStore      AssetStore         │
                         └────────┼─────────────────┼──────────────┼─────────────┘
                     self-hosted: │ invite tokens   │ folders      │ assets/ folder
                     modde.design:│ accounts (OIDC) │ Postgres     │ S3-compatible
                                  └── private crate modde-cloud ────┘
```

## 3. Where the line runs between open and private

| Part | Open repo (AGPL) | modde.design only (private) |
|:--|:--|:--|
| Wire protocol, room engine, replica logic | `crates/fc-sync` | uses it as is |
| Server binary: HTTP, WebSocket, asset upload, rooms | `crates/fc-server` (lib + bin) | uses the lib, swaps the plug-ins |
| Who you are | invite links, then a member token per device | accounts, Google or GitHub sign-in, sessions |
| Where rooms live | a folder per room (a normal project folder) | database and object storage, backups |
| Where assets live | the room's `assets/` folder | object storage behind a CDN |
| Several servers | no: one process | many nodes, rooms placed on nodes |
| Email invites, notifications, billing, admin | no | yes |
| The app's client, Share UI, server picker | `crates/fc-app/src/collab/` | the same client, no fork |

**Rule:** a feature that changes how a board behaves for everyone in a room lives in the open crates. The private
side only adds plug-ins (identity, storage, scale, money). Then the two modes can never drift apart in how they
edit a board, and a fix to collaboration lands in the open repo first.

The plug-ins are three traits in `fc-server`, each with one open implementation:

| Trait | Job | Open implementation | Private implementation |
|:--|:--|:--|:--|
| `Auth` | turns a credential into an identity and a role in a room | `InviteAuth`: invite tokens and member tokens in `<data>/auth.json` | `AccountAuth`: sessions from sign-in |
| `RoomStore` | loads a room's snapshot, appends operations, compacts | `FolderStore`: `<data>/rooms/<room>/` | `CloudStore` |
| `AssetStore` | stores and serves files by hash | `FolderAssets`: the room's `assets/` | `BucketAssets` |

A trait needs two real users (code-style 2.6). Here the private crate is the second user. Until it exists, each
trait has a test double as its second user.

## 4. What a room is

- **A room holds one project:** the project's root board, its sub-boards, the people and labels it uses, and its
  trash. *Judgment:* sharing per project (DR10.3) and not per workspace, because one `workspace.json` holds all of
  a person's projects and nobody wants to share all of them.
- **The server owns the shared copy, and every app holds a replica.** The host is a replica too. "Share live" does
  not open the host's folder to others: it copies the project into a room (`project_copy.rs` already copies a
  project between workspaces) and then opens the room. modde.design works the same way, so the flow is identical
  for both modes.
- **A replica is its own project folder** under `<projects home>/Shared/<server>/<room>/`, in the normal format,
  plus a local `.collab.json` (server URL, room id, member token, last confirmed sequence). Because it is a
  separate workspace, a room's ids never collide with the person's own projects. The app opens it like any project
  (`cargo run -- <folder>` already works), and it keeps working offline.
- **On a self-hosted server, a room is a normal project folder** (`<data>/rooms/<room>/workspace.json` plus
  `assets/`). An admin can stop the server and open the room in the app. No other format.

## 5. The protocol (`fc-sync`)

WebSocket at `/rooms/<room>/ws`, one JSON message per frame. Messages are the serde JSON of fc-core types, with
`snake_case` keys and a `type` tag (code-style 9). Small HTTP endpoints sit next to it:

| Endpoint | Job |
|:--|:--|
| `GET /.well-known/modde` | `ServerInfo`: name, protocol version, fc-core workspace version, `Capabilities` |
| `POST /rooms` | create a room from an uploaded project (snapshot + asset list); answers the room id and the owner's token |
| `PUT /rooms/<room>/assets/<hash>` | upload a file; the server checks the hash before keeping it |
| `GET /rooms/<room>/assets/<hash>` | download a file (needs a member token) |
| `GET /join/<room>` | a small page that opens `fc://join?...` in the app, or says how to get the app |

Messages from the app to the server:

| Message | Fields | Meaning |
|:--|:--|:--|
| `hello` | `protocol`, `app_version`, `credential`, `since_seq`, `person` (name, colour) | join; `since_seq` asks only for what this replica missed |
| `submit` | `local_seq`, `transaction_key`, `command`, `agent` (optional client name) | apply this Command |
| `checkpoint` | | the gesture or agent turn is over (closes the server-side transaction) |
| `undo_own`, `redo_own` | `agent` (optional) | undo or redo this person's (or this person's agent's) last step |
| `presence` | `board`, `cursor`, `selection`, `viewport`, `activity` | where I am; never stored |
| `admin` | `RoomAdmin` (below) | invites, roles, removal; checked against the role |

Messages from the server to the app:

| Message | Fields | Meaning |
|:--|:--|:--|
| `welcome` | `replica`, `seq`, `role`, `members`, `capabilities`, and a `snapshot` or the missed `ops` | you are in |
| `op` | `seq`, `replica`, `local_seq`, `operation` | one applied operation, in the room's order, sent to everyone including its sender |
| `reject` | `local_seq`, `reason` | your submit was refused (a `CommandError`, or the role does not allow it) |
| `presence` | `replica`, fields above | someone moved; sent at most every `PRESENCE_INTERVAL` |
| `members` | list | someone joined, left or changed role |
| `state_hash` | `seq`, `hash` | the blake3 of the room's workspace at `seq`; a replica that disagrees asks for a snapshot |
| `bye` | `reason` | removed, room deleted, server stopping, or "update the app" |

`operation` is one of two things:

- `command`: a `Command` with the `Stamp` the server wrote. The server always writes the author and the time
  itself, from the authenticated identity and its own clock, so nobody can sign as someone else.
- `patch`: a `history::Changes` (the before and after of each item, link and board). Only the server makes patches:
  undo, redo and version restore are not Commands today (`journal.rs`), so their result travels as the state they
  produce. `Changes` needs serde for this (section 13).

**Versions.** `protocol` is a number. The server refuses a `hello` whose protocol or fc-core workspace version it
cannot serve, with a `bye` that says which app version to get. Messages change by adding fields with
`#[serde(default)]` (code-style 8.10). modde.design always runs the newest server, so the app prompts for an update
when it is behind.

## 6. Order, speed and conflicts

**Order:** the server applies submits one at a time per room with `fc_core::command::apply` and numbers them
(`seq`). Everyone applies the same operations in the same order, and `apply` is deterministic (code-style 8.2), so
everyone ends with the same workspace. `state_hash` checks this every `HASH_EVERY_OPS` operations. A mismatch
reloads the snapshot and is logged as a bug.

**Speed (apply locally, then rebase):** the app does not wait for the server to show its own change.

- The replica keeps `confirmed` (the workspace at the last `seq` it received) and `pending` (its own submits the
  server has not echoed yet, in order). What the screen shows is `confirmed` plus `pending`.
- When an `op` arrives with this replica's `local_seq`, the replica drops it from `pending` and applies it to
  `confirmed`. When an op from someone else arrives, the replica applies it to `confirmed` and replays `pending` on
  a copy. All ops that arrived in one frame are applied before a single replay.
- With nothing pending, which is the common case, the op is applied straight to the shown workspace and nothing is
  copied. The copy and replay run on the collab worker, never on the UI thread (code-style 6.3).
- A `reject` drops that submit from `pending`, replays, and shows the reason in a toast.

**Ids.** This is the hard part. Today `apply` takes new ids from counters (`Workspace::next_id`,
`Document::next_id`). If two replicas create a card at the same moment, each one shows item 57 locally. The server
gives 57 to one of them and 58 to the other, so the next move that replica sends for "57" moves the wrong card.
Code-style 8.3 already gives the direction, and Figma does the same. *Judgment* on how to get there without
rewriting every creation Command:

- Each replica gets a number in the room (`ReplicaId`, handed out by the server in `welcome`, kept in
  `.collab.json`). Room ids are `replica << 32 | counter`. A web view reads ids as JavaScript numbers, which are
  exact up to 2^53, so `MAX_REPLICAS_PER_ROOM` is 2^20. Ids that already existed when the room was made belong to
  replica 0, so files stay valid.
- fc-sync applies a Command from replica R through `apply_as(ws, command, R)`. Before `apply`, it points the
  workspace counter and the counters of every board at R's next free id (stored in the room as
  `id_cursors: BTreeMap<ReplicaId, u64>`). After `apply`, it stores the highest id used back as R's cursor. Every
  replica runs the same wrapper, so the ids are the same everywhere, and a replica's own optimistic apply gets the
  ids the server will give, because only its own commands move its own cursor.
- Part ids (tasks, rows, columns, tickets) are `max + 1` inside their item (`ids::next_part_id`), so the same
  problem happens at that scale. Version one accepts it: two people adding a task to the same to-do list in the
  same instant can make one person's next edit land on the other person's task. *Ponytail:* move part ids onto the
  same replica cursors before the first public release.

**Conflicts:**

- Most Commands change single fields (`ItemUpdate` with `Option` fields), so a colour change and a move on the same
  card both survive. When two people change the same field, the later one in the room's order wins, as in Figma.
- Text in notes and pages travels as the whole text today, so if two people type in the same note at once, the
  later one wins. Character-level merging (a text CRDT such as `yrs`) is planned, behind `richtext/edit.rs`
  (code-style 8.4). Until then, presence shows who is typing in which card (`activity: editing <item>`) so people
  can see the clash coming.
- Commands that place by index (a slot in a wall) can land one slot off after someone else inserts. This is
  accepted in version one.
- A Command on something that is gone is refused (`CommandError`) and arrives as a `reject`. It never applies
  halfway.

## 7. Identity, invites and roles

- **Roles:** owner, editor, commenter, viewer (DR10.1). One function decides who may do what,
  `fc_core::access::allows(role, &Command) -> bool` (code-style 8.8). The server calls it for every submit. The app
  calls the same function to hide what the role can't do, but the server's check is the one that counts. A
  commenter may only run comment and reaction Commands, and a viewer may run none.
- **Author with a person:** `Author::User` gets a `person: PersonId` (the ponytail in `author.rs`). The `serde`
  default is the local person, so old files still load. In a room, each member is a `Person` in the room's people
  list, so mentions, assignments, trash tabs and per-person undo (DR11.1) work with the existing code.
- **Agents:** an agent connects to its person's app over MCP as it does today. The app sends the agent's Commands
  with `agent: "<client>"`, and the server stamps them as `Author::Agent { client, person }`. The agent shows in
  presence as "<Person>'s agent (<client>)", with its own cursor (DR10.6.3).
- **Self-hosted identity:** there are no accounts. An invite link carries an invite token tied to a role. On first
  join, the server creates the member and hands back a member token that the replica keeps in `.collab.json`.
  The OS keychain can hold it later (*ponytail*). Turning a link off or regenerating it (DR10.2.2) revokes its
  invite token, not the members who already joined. The owner removes a member with `admin`. Tokens are stored on
  the server only as hashes.
- **modde.design identity:** the person signs in (Account, part 2 of `settings-account-collab.md`). The session
  token is the `credential`. Email invites and teams come from the private `Auth`. The app does not know which
  `Auth` it is talking to: it sends a credential and gets a role back.

`RoomAdmin` (from the `admin` message): `invite_link_create { role }`, `invite_link_revoke`, `member_role_set`,
`member_remove`, `room_rename`, `room_delete`. These change server state, not the board model, so they are not
`Command`s. They follow the `history_undo` path (a live request, like `remote::Request`) and each has an MCP tool
(section 10).

## 8. Assets

- Media and files travel by content hash, never by path (code-style 8.6, Requirement 4.3). The app imports a file
  into the replica's `assets/` as it does today, uploads it with `PUT .../assets/<hash>`, and only then submits the
  Command that names the hash. The server refuses a Command that names a hash it doesn't have.
- The server hashes what it receives and drops anything that doesn't match. It never reads a path that a client
  sent.
- A replica downloads missing assets in the background, starting with the ones on screen. Until a file arrives, the
  card shows its skeleton. This keeps a board with 30 videos usable while it fills in.
- Limits: `MAX_ASSET_BYTES` per file, and a room quota from `Capabilities` (self-hosted defaults in section 11).

## 9. Presence

- Presence messages carry the board, cursor (world units), selection, viewport and activity. The app sends one at
  most every `PRESENCE_INTERVAL` (50 ms) and only when something changed. The server relays them and never stores
  them. They are local state for each replica, never part of the workspace (code-style 8.6).
- The UI already exists in the kit: `Collab/PresenceAvatar`, cursors with names, follow mode (frame `52 ·
  Collaboration`). Follow, spotlight and cursor chat are view state, not Commands.

## 10. In the app

**Where the live copy lives (Share modal):** two options, nothing more.

- **modde.design**, listed first, marked "Free". It needs sign-in. Shown only when its `/.well-known/modde` answers.
- **Host on this computer** (below).
- **No "add a server" anywhere in the UI** (owner, 2026-12-03): the UI pushes people to sign up for modde.design.
  A self-hosted server is reached in two hidden ways only: (a) opening its invite link, which carries the server,
  and (b) the `collab_server` key in the app's preferences file or the `FRANKENCANVAS_SERVER` environment
  variable, for people who run their own. Both are written up in the repo's README and `fc-server`'s README, so
  the submission stays complete and anyone can still run it.
- When a custom server is set, the Share modal shows it in place of "Host on this computer", with its name from
  `/.well-known/modde`. The server setting is a local preference, never synced.

**Share live (Share modal):** pick a server, then **Start live session**. The app uploads the project to a new room,
switches to the room's replica, and shows the invite link with its role and a Copy button. When the server is not
reachable, the modal says so and offers to try again. *Judgment:* the original project stays where it was, and
the modal says that the live copy now lives on the server.

**Host on this computer (self-hosted only):** the app can start `fc-server` itself on `127.0.0.1`. If `cloudflared`
is installed, it also opens a quick tunnel for a public `https://` link (the DR10 proposal in TODO). Without it, the
link works on the local network. This is the demo path: no VPS needed.

**Join:** an invite link opens the app through `fc://join?server=<url>&room=<id>&invite=<token>` (deep links already
go through `boards/deep_link.rs`; `DeepLink::parse` gets a `join` form with the same strict grammar). The app asks
for a name and a cursor colour, then opens the replica.

**Offline:** edits made offline stay in `pending`, which is saved in the replica folder, and are sent on reconnect,
up to `MAX_PENDING` (DR10.6.5). Above that, the app stops editing the room and says why. The status (synced,
syncing N, offline, rejected) shows next to the avatars in the top bar.

**MCP on a replica:** live MCP goes through the app, so agents work in a room with no extra work. Offline `fc-mcp`
on a replica folder would write a copy that the server never sees, so `fc-mcp` refuses to write when it finds
`.collab.json` and the app is not running, with an error that says to open the app.

**MCP parity (skill `mcp-parity`):** each user action gets a tool. They run through the live socket, like
`history_undo`.

| Tool | Does |
|:--|:--|
| `collab_share_start` | Start live session: project and server in, room and invite link out |
| `collab_join`, `collab_leave` | join from an invite link, leave a room |
| `collab_status` | connection state, pending count, last `seq` |
| `collab_members_list`, `collab_member_role_set`, `collab_member_remove` | who has access |
| `collab_invite_link_create`, `collab_invite_link_revoke` | invite links with a role |
| `collab_presence_list` | who is online, on which board, doing what |
| `collab_host_start`, `collab_host_stop` | Host on this computer |

## 11. Capabilities: what each mode offers

The server sends `Capabilities` in `/.well-known/modde` and in `welcome`. The app shows or hides features from
these flags, never from the server's name. So one client serves both modes, and a self-hosted server can turn on
more later without an app change.

| Capability | Self-hosted (open) | modde.design |
|:--|:--|:--|
| Live editing, presence, agents in presence, per-person undo, comments | yes | yes |
| Assets by hash | yes, local disk | yes, storage + CDN |
| `accounts` (sign-in, same identity on every device) | no: invite links and a member token per device | yes |
| `email_invites`, `notifications` (DR10.2.1, DR10.7) | no | yes |
| `public_links` (read-only link without an app, DR10.4) | no, it needs the web view | yes, when the web view exists |
| `teams` (Settings › Team) | no | yes |
| `max_members` per room | 10 by default (config) | set by the plan |
| `max_room_bytes` | 2 GB by default (config) | set by the plan |
| `max_asset_bytes` | 500 MB by default (config) | set by the plan |
| Backups, long history, several nodes | no (admin copies the folder) | yes |

*Judgment:* the self-hosted defaults fit a small team on one machine; they are config flags, not hard limits. The
gap between the two modes is identity, scale and services. Editing a board is the same in both.

## 12. Budgets and limits (code-style 6.5, 8.7)

| Name | Value | Why |
|:--|:--|:--|
| `MAX_MESSAGE_BYTES` | 8 MB | a page edit carries the whole text; the journal caps the log at 4 MB, so 8 MB gives room for both and still caps a hostile frame |
| `PRESENCE_INTERVAL` | 50 ms | 20 updates a second looks smooth for cursors; 10 people send ≤ 200 small messages a second |
| `MAX_PENDING` | 2 000 submits | about an hour of offline editing; replaying 2 000 ops on a copy takes well under a second (to be measured) |
| `HASH_EVERY_OPS` | 500 | hashing a large workspace's JSON takes tens of ms on the worker; often enough to catch a split early |
| `SNAPSHOT_EVERY_OPS` | 1 000 | the server rewrites `workspace.json` and truncates `ops.jsonl`; a new replica downloads one snapshot plus at most 1 000 ops |
| `MAX_REPLICAS_PER_ROOM` | 2^20 | keeps room ids under 2^53 for a web view |
| Room queue | 256 submits per connection | a client that floods gets `bye` instead of filling the server's memory |

Server storage per room: `workspace.json` (snapshot), `ops.jsonl` (operations since the snapshot, appended and
fsynced before the echo goes out, so an acknowledged edit survives a crash), `assets/`, `members.json`.

## 13. Changes the core needs (lead only)

1. `Author::User { person: PersonId }`, with a `serde` default so old files still load (`author.rs`, the ponytail
   there). Undo per person in `journal.rs` keys on it.
2. `Author::Agent { client, person: Option<PersonId> }`, same default.
3. `serde` on `history::Changes`, `Change`, `UnitValue` and `OrderChange`, so patches can travel.
4. `fc_core::access` with `Role` and `allows(role, &Command)`, listing every Command variant with no `_ =>`, so a
   new Command doesn't compile until it has a role (like `tool_name()` in fc-mcp).
5. `DeepLink::Join { server, room, invite }` in `deep_link.rs`.
6. An `id_cursors` hook: a way for fc-sync to set and read the workspace and board counters around `apply`
   (section 6). It touches no Command.
7. A property test in fc-sync: random Commands from three replicas, applied in the server's order, give the same
   `state_hash` on every replica, and each replica's optimistic ids match the server's (spec design, "Testing
   strategy").

New crates: `fc-sync` (no I/O, so the web view can use it later) and `fc-server` (tokio, axum, WebSocket). Both are
new dependencies, so the lead approves them.

## 14. Order of work and the scenario

**Scenario CO1, "Two people and an agent on one mood board"** (to add to `docs/ROADMAP.md`). Numbers decided
before building:

- Two apps on two machines, joined over a `cloudflared` quick tunnel from Host on this computer, plus one agent
  through MCP on the guest's app.
- 10 minutes of editing on a board with 100 images, 20 videos and 40 GIFs: both people drag, write notes and
  delete things, and the agent creates 50 cards.
- Pass: a change shows on the other screen in under 500 ms on the tunnel (*judgment*: Figma feels instant under
  about 100 ms on a LAN, and a tunnel adds a round trip); no `state_hash` mismatch; zero lost edits after a
  restart of the server in the middle; Ctrl+Z on each side undoes only its own edits; the agent shows in presence;
  every video and image arrives on the guest's side.

**Slices**, each one useful on its own:

1. Core changes 1–4 and 6, plus `fc-sync` with the room engine, the rebase, and the property test. No network yet.
2. `fc-server` with `InviteAuth`, `FolderStore`, `FolderAssets`, WebSocket, upload and download.
3. App: `collab/` worker, the replica folder, the server picker, Share live, Join, status in the top bar.
4. Presence cursors and avatars, agents in presence.
5. Host on this computer with `cloudflared`, and the `collab_*` MCP tools.
6. Run CO1 for real and record it.

Per-person undo over the server, comments with roles, and offline beyond a short drop can wait until after the
submission.

## 15. Open decisions for the owner

- **O7. Self-hosted server hidden (decided, owner 2026-12-03):** no UI to add one; invite links and a config key
  only.
- **O1. Is modde.design shown before it is live?** It won't be live tomorrow. Options: (a) list it only when
  `/.well-known/modde` answers, (b) list it with "Not available yet". AGENTS says Motion is never shown as "coming
  soon", and the same reason applies here. Proposal: (a).
- **O2. Is the live copy on the server, or the host's own folder?** This design puts it on the server, the same as
  modde.design. The other option keeps the host's folder as the truth, but then the self-hosted mode works
  differently from modde.design.
- **O3. Self-hosted defaults:** 10 members, 2 GB per room, 500 MB per file.
- **O4. Name of the server binary:** `fc-server` now, renamed with the rest when the Modde rename lands.
- **O5. CLA for outside contributors**, before the repo takes its first outside pull request (keeps the private
  service possible).
- **O6. Before the deadline:** slices 1–3 and 5 are about two days of work for two agents. With one day left,
  either the video shows collaboration working and other areas wait, or collaboration goes in the write-up as the
  next step.
