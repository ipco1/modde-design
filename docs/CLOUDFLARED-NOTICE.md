# cloudflared

Release builds of Frankencanvas include `cloudflared` from Cloudflare, as a separate program the app starts for
"Host on this computer": it opens a quick tunnel (`https://<words>.trycloudflare.com`) so the invite link works
from anywhere, not only on your local network. It is licensed under the Apache License 2.0. Frankencanvas itself is
AGPL-3.0.

- cloudflared: https://github.com/cloudflare/cloudflared (licence: Apache-2.0, `LICENSE` in that repository)
- Build used: Cloudflare's official release binaries from that repository's Releases page.

Quick tunnels need no Cloudflare account. Their address changes every time hosting starts, and Cloudflare gives no
uptime guarantee for them.

To use your own cloudflared instead, delete this file's program from the app's folder; the app then runs the one on
`PATH`. Without any cloudflared, hosting still works on your local network.
