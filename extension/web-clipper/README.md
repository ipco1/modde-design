# Modde web clipper (DR15.1)

A browser extension (Chromium browsers and Firefox, Manifest V3) that sends what you find on the web to the
**Unsorted tray** of a Modde board: the page as a link card, the text you selected as a note, and the pictures on the
page as image cards. Nothing lands on the canvas; you sort the clips from the tray panel later.

## How it works

```text
extension (popup, right-click menu)
   │  native messaging: length-prefixed JSON over stdin/stdout
   ▼
fc-clip-host            crates/fc-mcp/src/bin/fc-clip-host.rs, crates/fc-mcp/src/native_host.rs
   │  three requests only: ping, boards, clip
   ▼
tray_clip (MCP tool)    fetches the pages and downloads the pictures (fc-net: no local addresses, size and time
   │                    limits), then makes the cards with one `tray_add`
   ▼
the app's socket        live if Modde has the project open (you see the tray count change), else the project folder
```

A browser extension can't open the app's local socket, so the browser starts `fc-clip-host`, which is `fc-mcp`'s own
server behind three fixed requests. The same `tray_clip` and `tray_add` tools are there for an agent that collects
research for you.

## Install

1. Build the host: `cargo build --release -p fc-mcp` (it makes `target/release/fc-clip-host`).
2. Register it with your browsers (once):
   - Linux and macOS: `native-host/install.sh [--project <folder>]`
   - Windows: `powershell -NoProfile -ExecutionPolicy Bypass -File native-host\install.ps1 [-Project <folder>]`

   The project folder is the one Modde opens (default `~/Documents/Frankencanvas`, or `$FRANKENCANVAS_HOME`).
   `--uninstall` (`-Uninstall`) removes it again.
3. Load the extension:
   - **Chrome, Edge, Brave, Chromium:** `chrome://extensions`, turn on Developer mode, **Load unpacked**, pick this
     folder. Its id is `kokdbnfmgkcakcknbmmionpmdbookbec`, fixed by the `key` in `manifest.json`, and the installer
     lets only that id talk to the host.
   - **Firefox (140 or later):** `about:debugging`, **This Firefox**, **Load Temporary Add-on**, pick `manifest.json`.
     It stays until Firefox closes; a permanent install needs the add-on signed.

## Use

- Click the toolbar button: pick the board, tick what to save (the page, the selected text, pictures), **Save**.
  The board is remembered.
- Right-click a page, a link, a picture or selected text: **Save … to Modde**, to the board you picked last. The
  toolbar button says "OK" or "!" for a moment (hover it for why).

## Limits and notes

- At most 50 clips per save, 100 000 characters per selected text, 200 MB per picture; pages are fetched with their
  preview (title, description, image, icon). A clip that can't be made is skipped and the popup says why.
- The host connects to Modde like an MCP client named "Web clipper", so Settings › Agent and MCP applies: with
  "Let agents edit" off, or the server for agents stopped, a save is refused and says so.
- Not done: store packages and signing, Safari, a keyboard shortcut, clipping a whole collection of a moodboard site.
- Not tried on Windows or macOS: `install.ps1` and the macOS folders in `install.sh` follow the browsers'
  documentation but were not run there. The icon is a placeholder: the tray glyph from Phosphor (MIT) on brand orange.

## Tests

`crates/fc-mcp/tests/clip_host.rs` runs the real `fc-clip-host` process as a browser does (pipes, the browser's
extra arguments) and reads the project back; `tests/tray_clip_tools.rs` covers the tools; `fc-core` tests the command
(`tray/tests.rs`).
