## 2026-11-22 · File card, PDF preview, video speed and frame grab, audio card (DR5.7, DR5.8.2–DR5.8.4, DR5.9), agent A10 file-video-audio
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
