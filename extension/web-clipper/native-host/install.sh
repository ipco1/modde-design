#!/usr/bin/env bash
# Registers fc-clip-host, the native messaging host of the Modde web clipper, with the browsers on this computer
# (Linux and macOS; Windows has install.ps1). Run it once, then load the extension in the browser (see ../README.md).
#
#   install.sh [--host <path to fc-clip-host>] [--project <folder>] [--uninstall]
#
# --host     default: fc-clip-host on PATH, else target/release or target/debug of this checkout.
# --project  the project folder the clips go to (default: $FRANKENCANVAS_HOME or ~/Documents/Frankencanvas).
# Nothing is written outside your home folder, and nothing is run with extra rights.
set -euo pipefail

HOST_NAME="design.modde.clipper"
# The id Chromium browsers give the extension: it comes from the `key` in manifest.json, so it never changes.
CHROMIUM_EXTENSION_ID="kokdbnfmgkcakcknbmmionpmdbookbec"
FIREFOX_EXTENSION_ID="clipper@modde.design"

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
host=""
project="${FRANKENCANVAS_HOME:-$HOME/Documents/Frankencanvas}"
uninstall=0

while [ "$#" -gt 0 ]; do
  case "$1" in
    --host) host="${2:?--host needs a path}"; shift 2 ;;
    --project) project="${2:?--project needs a folder}"; shift 2 ;;
    --uninstall) uninstall=1; shift ;;
    -h|--help) sed -n '2,10p' "${BASH_SOURCE[0]}"; exit 0 ;;
    *) echo "install.sh: unknown argument $1" >&2; exit 2 ;;
  esac
done

case "$(uname -s)" in
  Darwin)
    support="$HOME/Library/Application Support"
    chromium_dirs=("$support/Google/Chrome" "$support/Chromium" "$support/Microsoft Edge" "$support/BraveSoftware/Brave-Browser")
    firefox_dirs=("$support/Mozilla")
    data="$support/Modde"
    ;;
  *)
    config="${XDG_CONFIG_HOME:-$HOME/.config}"
    chromium_dirs=("$config/google-chrome" "$config/chromium" "$config/microsoft-edge" "$config/BraveSoftware/Brave-Browser" "$config/vivaldi")
    firefox_dirs=("$HOME/.mozilla")
    data="${XDG_DATA_HOME:-$HOME/.local/share}/modde"
    ;;
esac

# Where each browser looks for the host manifest: Chromium browsers in `NativeMessagingHosts` inside their
# profile folder, Firefox in `native-messaging-hosts` (Linux) or `NativeMessagingHosts` (macOS) next to it.
manifest_paths() {
  for dir in "${chromium_dirs[@]}"; do
    [ -d "$dir" ] && echo "chromium|$dir/NativeMessagingHosts/$HOST_NAME.json"
  done
  for dir in "${firefox_dirs[@]}"; do
    if [ -d "$dir" ]; then
      if [ "$(uname -s)" = "Darwin" ]; then
        echo "firefox|$dir/NativeMessagingHosts/$HOST_NAME.json"
      else
        echo "firefox|$dir/native-messaging-hosts/$HOST_NAME.json"
      fi
    fi
  done
}

if [ "$uninstall" = 1 ]; then
  while IFS='|' read -r _ path; do rm -f "$path" && echo "removed $path"; done < <(manifest_paths)
  rm -f "$data/fc-clip-host.sh" && echo "removed $data/fc-clip-host.sh"
  exit 0
fi

if [ -z "$host" ]; then
  for candidate in "$(command -v fc-clip-host || true)" "$here/../../../target/release/fc-clip-host" "$here/../../../target/debug/fc-clip-host"; do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then host="$candidate"; break; fi
  done
fi
if [ -z "$host" ] || [ ! -x "$host" ]; then
  echo "install.sh: can't find fc-clip-host. Build it (cargo build --release -p fc-mcp) or pass --host <path>." >&2
  exit 1
fi
host="$(cd "$(dirname "$host")" && pwd)/$(basename "$host")"

# The browser starts the host with no arguments of ours, so a small script adds the project folder.
mkdir -p "$data"
wrapper="$data/fc-clip-host.sh"
{
  echo '#!/bin/sh'
  printf 'exec %q --project %q "$@"\n' "$host" "$project"
} > "$wrapper"
chmod 755 "$wrapper"

json_string() { python3 -c 'import json,sys; print(json.dumps(sys.argv[1]))' "$1"; }

written=0
while IFS='|' read -r family path; do
  mkdir -p "$(dirname "$path")"
  if [ "$family" = chromium ]; then
    allowed="\"allowed_origins\": [\"chrome-extension://$CHROMIUM_EXTENSION_ID/\"]"
  else
    allowed="\"allowed_extensions\": [\"$FIREFOX_EXTENSION_ID\"]"
  fi
  cat > "$path" <<JSON
{
  "name": "$HOST_NAME",
  "description": "Modde web clipper: saves what the extension sends to a board's Unsorted tray",
  "path": $(json_string "$wrapper"),
  "type": "stdio",
  $allowed
}
JSON
  echo "registered with $family: $path"
  written=$((written + 1))
done < <(manifest_paths)

if [ "$written" = 0 ]; then
  echo "install.sh: found no browser profile folder. Start the browser once, then run this again." >&2
  exit 1
fi
echo "host:    $host"
echo "project: $project"
echo "Now load the extension (README.md) and click its button."
