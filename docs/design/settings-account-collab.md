# Settings, account and collaboration

Owner request (2026-11-30): the settings menu, the account and the collaboration panel are missing. Design every
icon, component and screen for all their options, after Figma or Pencil. Work in parts; the owner approves each.

Pencil: frame `50 · Settings` (`x4w1M`), row "Settings, account and collaboration" on the page. Icons: section Q
of `02 · Icons`. PNG exports: `docs/design/interfaz/pantallas/settings/`.

Sources: Figma's account settings (Account, Notifications, Security with active sessions; Figma Learn, "View and
manage account settings") and its Preferences menu (snap to pixel grid, snap to objects, nudge amount, theme), the
app today (`crates/fc-app/src/prefs.rs`, `prefs_window.rs`: theme, undo and redo buttons, 24 hour clock, new
board grid and start zoom, turning shortcuts off) and AGENTS (media budget, MCP parity, After Effects shortcuts that
can be customized). Rows not from those are marked *judgment*.

## Part 1 · Settings (done, waiting for approval)

**Two ways in, like Figma.** The app menu holds **Preferences ›** with the quick toggles (snap to grid, snap to
items, keep the tool, double-click adds a note, undo and redo buttons, reduce motion, Theme ›, Nudge amount ›,
Keyboard shortcuts…, Settings…). **Settings…** (`Ctrl+,`) opens the window with everything.

**Window:** a themed modal, 880 × 620, radius 12. A left list (216 px) grouped App · Connections · Help; the
content scrolls on the right. Each row is a label, an optional one-line description, and the control on the right.
Changes apply at once; there is no Save button.

| Section | Rows |
|:--|:--|
| General | Open on start (the last board, Home, a new board) *judgment* · Restore zoom and position · Projects folder (show, change) · Autosave status · Check for updates automatically · Version and Check now |
| Appearance | Theme: Light, Dark, System (preview cards) · Interface scale 90–125 % *judgment* · Reduce motion (follow the system, on, off) · Show undo and redo buttons |
| Canvas | New boards: dot grid, start zoom, minimap · Editing: snap to grid, snap to other items, double-click adds a note, keep the tool after use, nudge small and big step (Figma) |
| Media | Videos playing at once (the playback budget, default 6) · Play GIFs · Video sound · ffmpeg and pdftoppm found or missing · Images on import *judgment* |
| Keyboard shortcuts | Search by action or keys · preset (After Effects default) · Restore defaults · each row: keys, reset on hover, a switch to turn it off; click the keys to record new ones; a conflict names the other action and offers Replace |
| Notifications | Task reminders · Agent finished · Comments and mentions · Sound · Desktop notifications with a test · Email (disabled until there is an account) |
| Language and region | Interface language · Date format · 24 or 12 hour clock (today's pref) · First day of the week · Time zone (follows the computer) |
| Agent and MCP | Server for agents (running or stopped, start, stop) · Let agents edit · Ask before an agent deletes · Show the agent's cursor · connected clients with status (connected, idle, error) · the MCP config to copy |
| Storage | Disk use by kind (media, cache, fonts, other) · Clear cache · Empty the trash after · Empty trash (confirm) · Project folder |
| About | Version and licence · Updates · What's new · Help · Report a problem (crash log) · Licences |

**Components:** `Settings/NavItem` (default, hover, selected), `Settings/Row` (default, disabled),
`Settings/SectionHeader` (title, group), `Settings/ThemeCard` (light, dark, system × default, hover, selected),
`Settings/ShortcutRow` (default, hover, recording, conflict, off), `Settings/StatusPill` (ok, warning, error, off),
`Settings/AgentClient` (connected, idle, error), `Settings/StorageMeter` (default, full), `Settings/Confirm`
(default, danger).

**States shown:** shortcut recording, conflict, search with matches and with none, agent server stopped, restore
shortcuts and empty trash confirmations, disk almost full with the toast after clearing the cache, the app menu
with Preferences › Theme › open, and six sections in the dark theme.

MCP parity: every row is a preference. The app needs a `prefs_set` tool for each new key when it is built
(`fc_core::remote::PrefsSet` exists for today's keys).

## Part 2 · Account (done, waiting for approval)

Pencil: frame `51 · Account` (`tNvZS`), next to Settings. Exports: `docs/design/interfaz/pantallas/account/`.

**Principle (*judgment*, the app is local first):** the app works without an account. Signing in only adds sync
between computers and sharing. Every sign-in screen offers "Continue without an account".

**Where it lives, like Figma:** the avatar at the right end of the top bar opens the account menu; Settings gets an
**Account** group (Profile, Security, Plan and billing). Signed out, the group is one **Sign in** item.

| Place | Content |
|:--|:--|
| Account menu, signed in | Name, email and plan · Account settings… · Settings… · Theme › · Switch account › (accounts, add another) · Upgrade to Cloud… · Help › · What's new · Sign out |
| Account menu, signed out | Not signed in · Sign in… · Create an account… · Settings… · Theme › · Help › · What's new |
| Sign in | Google, GitHub, email · Continue without an account · email and password (focus, wrong password, signing in) · code sent by email · two-factor code (wrong) · create an account · reset password |
| Profile | Photo (upload, remove) · Name · Email (change, confirmed by password and a link) · Cursor colour · Sign-in methods (Google, GitHub: connect, disconnect) · Delete account (type DELETE) |
| Security | Password · Two-factor (set up with a QR code and a typed key, then a code) · Recovery codes · Signed-in devices (this device, sign out others) · Access tokens for agents and scripts (new token shown once, revoke, expired) — Figma has REST API tokens; here they serve MCP clients that run elsewhere |
| Plan and billing | Local (free, current) and Cloud plans · Payment method · Billing email · Invoices (paid, due, download) |

Plan names and the price are placeholders (*judgment*; the owner plans a paid service later, AGENTS 2026-11-26).

**Components:** `Account/AvatarButton` (default, hover, open, signed out), `Auth/Field` (default, focus, error,
disabled), `Auth/ProviderButton` (Google, GitHub, email × default, hover), `Auth/CodeInput` (empty, typing,
error), `Account/SessionRow` (this device, other), `Account/LinkedRow` (linked, unlinked), `Account/TokenRow`
(active, expired), `Account/PlanCard` (local current, cloud offer, cloud current), `Account/InvoiceRow` (paid, due).

MCP parity: none of this changes the board model. Sign-in and tokens are app and server state; an agent never
signs in for the user.

## Part 3 · Collaboration (done, waiting for approval)

Pencil: frame `52 · Collaboration` (`CrUcg`), after Account. Exports: `docs/design/interfaz/pantallas/collaboration/`.

Sources: Figma's Share dialog (invite field with a role, who has access, link access, copy link), its multiplayer
(avatars in the toolbar, click to follow, spotlight, cursor chat with `/`), comments (`C`, pins and a panel with
filters), notifications (the bell) and version history; the app today (`topbar/share.rs`: you, agents over MCP,
the board link, the MCP config; `people.rs`; the existing `CommentThread`, `CommentPin`, `Cursor` and `AvatarStack`).
Agents are collaborators: they appear in the people list, with a cursor, in mentions and in the activity.

| Place | Content |
|:--|:--|
| Share, signed in | Invite field (chips: person, valid, invalid with a message; suggestions) and a role · Who has access (you, owner, editor, viewer, pending invite with resend, agent) · role menu (can edit, view, comment, make owner, remove access) · Link (only people invited / anyone with the link, can view or edit; expiry and password *judgment*) · Copy link · Connect an agent · toast after inviting |
| Share, signed out | Today's local share: sign in banner, who can edit (you, agents), the `fc://` board link, the MCP config |
| Presence | Avatars in the top bar (active, idle, following, agent, +N) · hover card (follow, wave, comment) · follow mode (frame in the person's colour, Stop · Esc) · spotlight request · cursors with names, cursor chat, the agent's cursor with what it is doing |
| Comments | Pins on the board · panel with All, Unread, Mine, Resolved · thread · new comment with @ for people and agents |
| Notifications | Bell panel: All, Mentions, Requests · access request with Decline and Let them edit · mentions, agent finished, resolved, task due |
| Activity | Changes by people and agents (Undo on an agent's change) · named versions (show, restore, duplicate, rename, copy link) · Save a version… |
| Access states | No access (request with a note, switch account) · view only (toolbar hidden, Request to edit) · offline (changes kept, sync later) |
| Settings › Team | Team name · invite · members with roles (owner, admin, member, guest) · pending invite · leave the team. Roles are *judgment*, after Figma's team roles |

**Components:** `Collab/PersonRow` (you, editor, viewer, pending, agent, owner), `Collab/InviteChip` (valid,
invalid, person), `Collab/LinkAccess` (restricted, view, edit, local), `Collab/PresenceAvatar` (active, idle,
following, agent, more), `Collab/NotificationRow` (unread, read, request), `Collab/ActivityRow` (person, agent,
version), `Collab/CommentItem` (unread, read, resolved, selected).

MCP parity, when built: invites, roles, link access, comments, resolve and versions are user actions, so each needs
a Command and a tool (people and comments already have some, `people_add`, `people_rename`). Follow, spotlight and
cursor chat are view state, not model changes.
