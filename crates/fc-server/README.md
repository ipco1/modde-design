# fc-server: live collaboration for Modde

The server behind "Share live". It keeps one copy of a shared project (a *room*), puts every member's changes in one
order, saves them before telling anyone, and relays presence (cursors). The app (and later modde.design) speaks
`fc_sync::protocol` to it. Design: [`docs/design/collab-server.md`](../../docs/design/collab-server.md).

It is the same program in three places: on a VPS you run, as a child process the app starts ("Host on this
computer"), and as modde.design, which only swaps the three plug-ins (`Auth`, `RoomStore`, `AssetStore`) in
`fc_server::Plugins`.

## Run it

```bash
cargo run -p fc-server -- --help
cargo run -p fc-server -- --bind 0.0.0.0:7430 --data /srv/modde --admin-token "$SECRET" --name "Studio server"
```

| Flag | Environment | Default |
|:--|:--|:--|
| `--bind <ip:port>` | `FC_SERVER_BIND` | `127.0.0.1:0` (any free port) |
| `--data <folder>` | `FC_SERVER_DATA` | `./fc-server-data` |
| `--name <text>` | `FC_SERVER_NAME` | `Modde server` |
| `--admin-token <secret>` | `FC_SERVER_ADMIN_TOKEN` | made up, printed in the `listening` line |
| `--public-url <url>` | `FC_SERVER_PUBLIC_URL` | none (set it behind a tunnel or proxy) |
| `--max-members <n>` | `FC_SERVER_MAX_MEMBERS` | 10 per room |
| `--max-rooms <n>` | `FC_SERVER_MAX_ROOMS` | 20 |
| `--max-room-bytes <n>` | `FC_SERVER_MAX_ROOM_BYTES` | 2 GB of files per room |
| `--max-asset-bytes <n>` | `FC_SERVER_MAX_ASSET_BYTES` | 500 MB per file |
| `--exit-when-stdin-closes` | | off; the app uses it so the server dies with the app |

A flag wins over its variable. The server speaks plain HTTP and WebSocket: put it behind a TLS proxy (Caddy, nginx) or
a tunnel for the internet. It stops on Ctrl+C or SIGTERM: it says goodbye to every member and saves every room.

### What it prints (for the app that starts it)

The first line on standard output, once the server listens, is one JSON object (`fc_sync::protocol::Listening`).
Everything else goes to standard error.

```json
{"event":"listening","url":"http://127.0.0.1:41233","port":41233,"protocol":1,"admin_token":"9f2c…"}
```

`admin_token` is present only when the server made the token up (none was given); `public_url` only when one was
given. Read the line, then call the server at `url`.

## Rooms, members and invite links

1. **Create a room.** `POST /rooms` with `Authorization: Bearer <admin token>` and a JSON `CreateRoom`
   (`{"workspace": <the project>, "owner_name": "Ana"}`). The answer (`CreatedRoom`) holds the room id and the owner's
   member token. Only the admin token creates rooms, so a tunnel to a hosted server doesn't open it to the world.
2. **Connect.** WebSocket `/rooms/<room>/ws`. The first message is `hello` with the credential; the answer is
   `welcome` (a snapshot, or the operations since `since_seq`). The owner uses `{"type":"member","token":…}`.
3. **Invite.** The owner sends `{"type":"admin","op":"invite_link_create","role":"editor"}` and gets the token back
   (`invite_link`). One link per role is active; making another replaces it, and `invite_link_revoke` turns it off
   without removing anyone who joined with it. The link the app shows is

   ```text
   fc://join?server=<url>&room=<id>&invite=<token>
   ```

   (`GET /join/<room>?invite=<token>` is a small web page that opens that link in the app.) The first `hello` with
   `{"type":"invite","token":…}` creates the member and returns a `member_token` for that device. Tokens are 256-bit
   random values and are stored only as hashes.
4. **Roles** (`owner`, `editor`, `commenter`, `viewer`): `fc_core::access::allows` decides on every submit. Only the
   owner manages members and invite links; emptying the trash is owner-only; nobody edits the people list with a
   Command (the room adds a person when someone joins).

Files travel by content hash: `PUT /rooms/<room>/assets/<id>` and `GET` the same path, with
`Authorization: Bearer <member token>`. `<id>` is what Modde calls an asset id (32 hex characters of the file's blake3
hash, then an optional extension). The server hashes the upload as it arrives and refuses a mismatch (422), a file
over `--max-asset-bytes` (413) or a room over `--max-room-bytes` (413). Editors and owners upload; every member reads.

### Limits a client must respect

- No more than 256 submits waiting for their echo on one connection (`MAX_QUEUED_SUBMITS`); more closes the
  connection. After an offline spell, send the pending list in windows.
- Messages are at most 8 MB; presence is relayed at most every 50 ms per member; the first message must arrive within
  10 seconds.
- After a refused submit the room refuses that replica's later submits until it sends `resync` (see
  `fc_sync::replica::Replica::reject`, which returns what to send).

## Where things are saved

```text
<data>/auth.json            invite links (hashes only)
<data>/rooms/<room>/state.json      the room's snapshot, exactly as the replicas hold it
<data>/rooms/<room>/ops.jsonl       operations since the snapshot, fsynced before each echo
<data>/rooms/<room>/members.json    who joined (token hashes only)
<data>/rooms/<room>/workspace.json  the room as a normal Modde project; stop the server and open the folder in the app
<data>/rooms/<room>/assets/         the room's files
<data>/uploads/                     uploads in progress (cleared at start)
```

Every `SNAPSHOT_EVERY_OPS` (1 000) operations the server rewrites `state.json`, refreshes `workspace.json` and
truncates `ops.jsonl`. An acknowledged edit survives a crash: the echo goes out only after the log line is on disk.

## Pointing the app at your own server

There is no screen for this on purpose: the app's Share window offers modde.design and "Host on this computer". Two
hidden ways reach a server of your own:

- open its invite link (`fc://join?...`), which carries the server; or
- set the `collab_server` key to the server's URL in the app's preferences file, or the `FRANKENCANVAS_SERVER`
  environment variable. The Share window then shows that server in place of "Host on this computer".

## Tests

`cargo test -p fc-server` starts the server in-process on `127.0.0.1:0` and talks to it over real WebSockets and HTTP
with real `fc_sync` replicas: live editing and equal state hashes, reconnect, restart, roles, files, refusals.
