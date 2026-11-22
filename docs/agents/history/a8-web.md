## 2026-11-22 · Link card, web video, map, images from a URL (DR5.4, DR5.8.1, DR5.10, DR5.5.1 URL part), agent A8 web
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
