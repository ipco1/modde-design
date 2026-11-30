# FFmpeg

Release builds of Frankencanvas include `ffmpeg`, `ffprobe` and `ffplay` (where the build has it) from the FFmpeg
project, as separate programs the app starts for video and audio. They are licensed under the GNU GPL version 3 or
later (GPL builds). Frankencanvas itself is AGPL-3.0.

- FFmpeg: https://ffmpeg.org (licence: https://ffmpeg.org/legal.html)
- Builds used: Linux and Windows from https://github.com/BtbN/FFmpeg-Builds, macOS from
  https://ffmpeg.martin-riedl.de. Their source and build scripts are linked on those pages.

To use your own ffmpeg instead, delete these files from the app's folder; the app then runs the ones on `PATH`.
