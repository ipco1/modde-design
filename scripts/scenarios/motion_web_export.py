"""MOA7 · Export for the web: MOA1's animated *Customers* screen, made see-through, becomes a WebM with an alpha
channel and a Lottie file in one call, over MCP only, and both play in a browser.

    CARGO_TARGET_DIR=... cargo build -p fc-mcp
    cp $CARGO_TARGET_DIR/debug/fc-mcp /tmp/fc-mcp-moa7    # a copy another worktree's build can't replace
    FC_MCP=/tmp/fc-mcp-moa7 python3 scripts/scenarios/motion_web_export.py

Targets (docs/scenarios/MOA7-web-export.md): ≤ 3 calls for the turn (DA1's build and MOA1's animation not counted).
Transparency means the composition has no `background` and the frames draw no fill where the page should show:
the turn clears the fill of the screen and of its main area, so only the sidebar, the cards and the table are
drawn. The checks, after the turn:

- WebM: VP9 with `alpha_mode` 1 per ffprobe, the frame's size, 60 frames, 2 s; a frame decoded with libvpx has
  transparent pixels where the reference (`composition_frame_render`) has them.
- Lottie: the basic schema fields (`v`, `fr`, `ip`, `op`, `w`, `h`, `layers`, each layer's `ty`, `ind`, `ks`);
  headless Chromium with lottie-web draws it at three instants over a magenta page, compared pixel by pixel with
  `composition_frame_render` over the same magenta, and plays it.
- The WebM plays in a `<video>` in Chromium; paused on frame 30, the frame it shows (read back through a canvas,
  with its alpha) is clear where the reference is and matches it over magenta.

Files under `target/scenarios/MOA7/`. lottie-web is installed with npm into the shared build folder
(`$CARGO_TARGET_DIR/node`), never into the repo.
"""

import base64
import json
import shutil
import subprocess
import sys
from pathlib import Path

import numpy

sys.path.insert(0, str(Path(__file__).resolve().parent))
from customers_screen import build  # noqa: E402
from mcp_session import REPO, TARGET, Session  # noqa: E402
from motion_customers import ENTRANCE  # noqa: E402

OUT = REPO / "target" / "scenarios" / "MOA7"
PROJECT = "/tmp/fc-moa7"
MAX_CALLS = 3
WIDTH, HEIGHT = 1440, 1024
FPS = 30
# Instants compared with `composition_frame_render`: the sidebar sliding in, the cards entering one after the
# other, and the last frame of the loop (frame 59; frame 60 is the start again).
FRAMES = [12, 30, 59]
# The WebM frame checked in Chromium and decoded by libvpx: mid-animation, the fourth card still fading in.
VIDEO_FRAME = 30
# The page colour under the players: where the animation is transparent, the screenshot shows it.
MAGENTA = (255, 0, 255)
# A channel off by more than this is a differing pixel (as DA6: two renderers draw edges differently).
CHANNEL_TOLERANCE = 48
# Shares of pixels allowed to differ from the reference: lottie-web and resvg anti-alias edges differently, and
# texts are pictures scaled down from 2×. Layout or timing errors move whole cards and show up as several percent.
MAX_LOTTIE_DIFF = 0.02
# Pixels whose alpha may differ between the decoded WebM and the reference (VP9 is lossy at the edges).
MAX_ALPHA_DIFF = 0.01
# How long each player plays in Chromium, and what "plays" means for the Lottie file: lottie-web updates a frame of
# the 30 fps file within its 33 ms (the file's own cost), and the page shows a new frame at least MIN_LOTTIE_FPS
# times a second. The shown rate measures the machine more than the file: headless Chromium paints on the CPU,
# and other builds share it (one run showed 20 fps, the next 9 fps, with the same 12–15 ms updates).
PLAY_MS = 3000
MAX_LOTTIE_FRAME_MS = 33
MIN_LOTTIE_FPS = 5
# The share of the frame that must be see-through for the check to mean anything.
MIN_TRANSPARENT = 0.10
LOTTIE_WEB = TARGET / "node" / "node_modules" / "lottie-web" / "build" / "player" / "lottie_svg.min.js"
PUPPETEER = TARGET / "node" / "node_modules" / "puppeteer-core"
CHROMIUM_PAGE = Path(__file__).resolve().parent / "chromium_page.cjs"


def run(command, **options):
    return subprocess.run(command, check=True, capture_output=True, **options)


def rgba(path_or_bytes, width=None, height=None):
    """An image (PNG path) or raw RGBA bytes as an H × W × 4 uint8 array, decoded by ffmpeg."""
    if isinstance(path_or_bytes, bytes):
        return numpy.frombuffer(path_or_bytes, dtype=numpy.uint8).reshape(height, width, 4)
    probe = json.loads(run(["ffprobe", "-v", "error", "-show_entries", "stream=width,height", "-of", "json",
                            str(path_or_bytes)], text=True).stdout)["streams"][0]
    raw = run(["ffmpeg", "-v", "error", "-i", str(path_or_bytes), "-f", "rawvideo", "-pix_fmt", "rgba", "-"]).stdout
    return rgba(raw, probe["width"], probe["height"])


def webm_frame(path, frame):
    """Frame `frame` of a WebM, decoded by libvpx (the decoder that reads VP9's alpha), as RGBA."""
    raw = run(["ffmpeg", "-v", "error", "-c:v", "libvpx-vp9", "-i", str(path), "-vf", f"select=eq(n\\,{frame})",
               "-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgba", "-"]).stdout
    return rgba(raw, WIDTH, HEIGHT)


def over(picture, color):
    """An RGBA picture over a solid colour, as RGB."""
    alpha = picture[:, :, 3:4].astype(numpy.float32) / 255.0
    backdrop = numpy.array(color, dtype=numpy.float32)
    return (picture[:, :, :3] * alpha + backdrop * (1.0 - alpha)).round().astype(numpy.uint8)


def differing(first, second):
    """The share of pixels where a channel differs by more than CHANNEL_TOLERANCE."""
    return float((numpy.abs(first.astype(numpy.int32) - second.astype(numpy.int32)) > CHANNEL_TOLERANCE)
                 .any(axis=2).mean())


def write_difference(path, first, second):
    """A picture of where two RGB pictures differ: red over a faded first picture."""
    differs = (numpy.abs(first.astype(numpy.int32) - second.astype(numpy.int32)) > CHANNEL_TOLERANCE).any(axis=2)
    picture = (first * 0.3 + 178).astype(numpy.uint8)
    picture[differs] = (220, 38, 38)
    raw = numpy.ascontiguousarray(picture).tobytes()
    run(["ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s",
         f"{picture.shape[1]}x{picture.shape[0]}", "-i", "-", str(path)], input=raw)


def probe(path):
    """What ffprobe reads of the WebM: codec, size, frames, length and the alpha tag."""
    answer = run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-count_frames", "-show_entries",
                  "stream=codec_name,width,height,nb_read_frames:stream_tags:format=duration", "-of", "json",
                  str(path)], text=True).stdout
    data = json.loads(answer)
    stream = data["streams"][0]
    tags = {key.lower(): value for key, value in stream.get("tags", {}).items()}
    return {
        "codec": stream["codec_name"],
        "width": stream["width"],
        "height": stream["height"],
        "frames": int(stream.get("nb_read_frames", 0)),
        "duration_s": float(data["format"].get("duration", 0.0)),
        "alpha_mode": tags.get("alpha_mode"),
    }


def lottie_schema_problems(file):
    """What the Lottie file lacks of the basic schema (the Lottie Animation Community's required fields)."""
    problems = []
    for key in ("v", "fr", "ip", "op", "w", "h", "layers"):
        if key not in file:
            problems.append(f"no `{key}`")
    lists = [("file", file.get("layers", []))]
    lists += [(asset["id"], asset["layers"]) for asset in file.get("assets", []) if "layers" in asset]
    for owner, layers in lists:
        for layer in layers:
            for key in ("ty", "ind", "ip", "op", "st", "ks"):
                if key not in layer:
                    problems.append(f"{owner} layer {layer.get('nm')} has no `{key}`")
            for key in ("a", "p", "s", "r", "o"):
                if key not in layer.get("ks", {}):
                    problems.append(f"{owner} layer {layer.get('nm')} has no `ks.{key}`")
            # lottie-web builds no layer whose mask lacks one of these (`x`, the expansion, included).
            for mask in layer.get("masksProperties", []):
                for key in ("mode", "pt", "o", "x"):
                    if key not in mask:
                        problems.append(f"{owner} layer {layer.get('nm')} has a mask without `{key}`")
    for asset in file.get("assets", []):
        if "p" in asset and not asset["p"].startswith("data:image/png;base64,"):
            problems.append(f"image {asset['id']} is not embedded")
    return problems


def lottie_web():
    if not LOTTIE_WEB.exists():
        run(["npm", "install", "--no-audit", "--no-fund", "--prefix", str(TARGET / "node"), "lottie-web@5"])
    return LOTTIE_WEB


def chromium():
    for name in ("chromium", "chromium-browser", "google-chrome", "google-chrome-stable"):
        found = shutil.which(name)
        if found:
            return found
    raise SystemExit("no Chromium on PATH")


def puppeteer():
    if not PUPPETEER.exists():
        run(["npm", "install", "--no-audit", "--no-fund", "--prefix", str(TARGET / "node"), "puppeteer-core@23"])
    return PUPPETEER


def browser(page, width, height, screenshot=None, timeout=600):
    """Opens `page` in headless Chromium in real time until it sets `window.RESULT`; returns that result and the
    page's errors (`chromium_page.cjs`)."""
    command = ["node", str(CHROMIUM_PAGE), str(puppeteer().parent), chromium(), page.as_uri(), str(width),
               str(height)]
    if screenshot:
        command.append(str(screenshot))
    answer = json.loads(run(command, text=True, timeout=timeout).stdout)
    return answer["result"], answer["errors"]


def stills_page(data_js):
    """Three lottie-web players, one under the other, stopped at FRAMES, over magenta."""
    players = "".join(f'<div class="player" id="player{index}"></div>' for index in range(len(FRAMES)))
    page = OUT / "lottie-stills.html"
    page.write_text(f"""<!doctype html><html><head><meta charset="utf-8"><style>
html, body {{ margin: 0; background: rgb{MAGENTA}; }}
.player {{ width: {WIDTH}px; height: {HEIGHT}px; overflow: hidden; }}
</style><script src="{lottie_web().as_uri()}"></script><script src="{data_js.name}"></script></head>
<body>{players}<script>
let stopped = 0;
{json.dumps(FRAMES)}.forEach((frame, index) => {{
  const animation = lottie.loadAnimation({{ container: document.getElementById('player' + index), renderer: 'svg',
    loop: false, autoplay: false, animationData: JSON.parse(JSON.stringify(window.ANIMATION)) }});
  animation.addEventListener('DOMLoaded', () => {{
    animation.goToAndStop(frame, true);
    stopped += 1;
    // Two animation frames after the last player stopped, everything is painted.
    if (stopped === {len(FRAMES)}) {{
      requestAnimationFrame(() => requestAnimationFrame(() => {{ window.RESULT = {{ stopped }}; }}));
    }}
  }});
}});
</script></body></html>""")
    return page


def playback_page(data_js, webm, transparent_points, opaque_points):
    """A page that plays the Lottie file alone for PLAY_MS (at its full size), then the WebM for PLAY_MS, then
    shows the WebM's frame VIDEO_FRAME and sets `window.RESULT` to what it saw, with that frame as a PNG data URL."""
    page = OUT / "playback.html"
    page.write_text(f"""<!doctype html><html><head><meta charset="utf-8"><style>
html, body {{ margin: 0; background: rgb{MAGENTA}; }}
#lottie {{ width: {WIDTH}px; height: {HEIGHT}px; }}
</style><script src="{lottie_web().as_uri()}"></script><script src="{data_js.name}"></script></head><body>
<div id="lottie"></div><video id="video" src="{webm.name}" muted loop playsinline preload="auto"></video>
<script>
const played = {{}};
const video = document.getElementById('video');
const animation = lottie.loadAnimation({{ container: document.getElementById('lottie'), renderer: 'svg', loop: true,
  autoplay: false, animationData: window.ANIMATION }});
// Lottie first, alone: how long one frame takes to draw, then {PLAY_MS} ms of play.
animation.addEventListener('DOMLoaded', () => {{
  const start = performance.now();
  for (let frame = 0; frame < animation.totalFrames; frame += 1) {{
    animation.goToAndStop(frame, true);
  }}
  played.lottie_frame_ms = (performance.now() - start) / animation.totalFrames;
  const seen = new Set();
  let drawn = 0;
  animation.addEventListener('enterFrame', () => {{
    seen.add(Math.floor(animation.currentFrame));
    drawn += 1;
  }});
  animation.goToAndPlay(0, true);
  setTimeout(() => {{
    animation.destroy();
    Object.assign(played, {{ lottie_total_frames: animation.totalFrames, lottie_frames_seen: seen.size,
      lottie_frames_drawn: drawn, lottie_loops: animation.playCount }});
    playVideo();
  }}, {PLAY_MS});
}});
function playVideo() {{
  const times = new Set();
  video.addEventListener('timeupdate', () => times.add(video.currentTime.toFixed(2)));
  video.play();
  setTimeout(() => {{
    Object.assign(played, {{ video_ready_state: video.readyState, video_paused: video.paused,
      video_times_seen: times.size, video_current_time: video.currentTime, video_error: video.error && video.error.code,
      video_size: [video.videoWidth, video.videoHeight] }});
    showFrame();
  }}, {PLAY_MS});
}}
function alphaAt(pixels, points) {{
  return points.map(([x, y]) => pixels[(y * {WIDTH} + x) * 4 + 3]);
}}
// Pause on frame {VIDEO_FRAME} (half a frame in, so rounding can't pick its neighbour), wait until the browser
// shows it, and read it back with its alpha through a canvas.
function showFrame() {{
  video.pause();
  video.addEventListener('seeked', () => {{
    const canvas = document.createElement('canvas');
    canvas.width = {WIDTH};
    canvas.height = {HEIGHT};
    canvas.getContext('2d').drawImage(video, 0, 0);
    const pixels = canvas.getContext('2d').getImageData(0, 0, {WIDTH}, {HEIGHT}).data;
    played.seeked_to = video.currentTime;
    played.transparent_alpha = alphaAt(pixels, {json.dumps(transparent_points)});
    played.opaque_alpha = alphaAt(pixels, {json.dumps(opaque_points)});
    played.frame_png = canvas.toDataURL('image/png');
    window.RESULT = played;
  }}, {{ once: true }});
  video.currentTime = {(VIDEO_FRAME + 0.5) / FPS};
}}
</script></body></html>""")
    return page


def sample_points(mask, count=40):
    """Up to `count` (x, y) points spread over the pixels where `mask` is true."""
    ys, xs = numpy.nonzero(mask)
    if len(xs) == 0:
        return []
    picks = numpy.linspace(0, len(xs) - 1, num=min(count, len(xs))).astype(int)
    return [[int(xs[index]), int(ys[index])] for index in picks]


def main():
    if OUT.exists():
        shutil.rmtree(OUT)
    OUT.mkdir(parents=True)
    with Session(PROJECT, fresh=True) as session:
        project = session.call("project_create", {"name": "Northwind"})["boards"][0]
        board = session.call("board_create", {"parent": project, "name": "Screens", "kind": "Design"})["boards"][0]
        # DA1's build answers with the ids of what it made; the turn uses them.
        names = build(session, board)
        session.call("motion_apply", {"board": board, "ops": ENTRANCE})
        session.call("history_checkpoint", {})
        before = len(session.calls)

        # The agent's turn: a see-through screen (no fill behind the content), then both web formats.
        session.call("design_apply", {"board": board, "ops": [
            {"op": "update", "node": names["screen"], "fill": "none"},
            {"op": "update", "node": names["main"], "fill": "none"}]})
        exported = session.call("composition_export", {"board": board, "formats": ["webm", "lottie"],
                                                       "save_to": str(OUT)})
        session.call("history_checkpoint", {})
        turn_calls = len(session.calls) - before
        turn = list(zip(session.calls[before:], session.arguments[before:]))

        # Checks after the turn (not part of it): the reference frames.
        times_ms = [frame * 1000.0 / FPS for frame in FRAMES]
        session.call("composition_frame_render", {"board": board, "time_ms": times_ms,
                                                  "save_to": str(OUT / "reference.png")})
        composition = session.call("composition_list", {"board": board})["compositions"][0]
        server = session.version

    files = {file["format"]: file for file in exported["files"]}
    webm_path = Path(files["webm"]["path"])
    lottie_path = Path(files["lottie"]["path"])
    references = sorted(OUT.glob("reference-*ms.png"), key=lambda path: float(path.stem.split("-")[1][:-2]))
    reference = [rgba(path) for path in references]

    # WebM: the file, and a decoded frame's alpha against the reference's.
    webm = probe(webm_path)
    middle = FRAMES.index(VIDEO_FRAME)
    decoded = webm_frame(webm_path, VIDEO_FRAME)
    run(["ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", f"{WIDTH}x{HEIGHT}", "-i", "-",
         str(OUT / f"webm-frame-{VIDEO_FRAME}.png")], input=numpy.ascontiguousarray(decoded).tobytes())
    reference_alpha = reference[middle][:, :, 3].astype(numpy.int32)
    decoded_alpha = decoded[:, :, 3].astype(numpy.int32)
    webm_transparent = float((decoded_alpha == 0).mean())
    webm_alpha_diff = float((numpy.abs(decoded_alpha - reference_alpha) > CHANNEL_TOLERANCE).mean())
    webm_color_diff = differing(over(decoded, MAGENTA), over(reference[middle], MAGENTA))

    # Lottie: the file, three instants in Chromium, and playback with the WebM.
    lottie_file = json.loads(lottie_path.read_text())
    schema_problems = lottie_schema_problems(lottie_file)
    data_js = OUT / "animation.js"
    data_js.write_text("window.ANIMATION = " + lottie_path.read_text() + ";\n")
    stills_png = OUT / "lottie-chromium.png"
    _, stills_errors = browser(stills_page(data_js), WIDTH, HEIGHT * len(FRAMES), screenshot=stills_png)
    stills = over(rgba(stills_png), MAGENTA)
    lottie_diffs = []
    lottie_transparent_kept = []
    for index, frame in enumerate(FRAMES):
        shot = stills[index * HEIGHT:(index + 1) * HEIGHT]
        expected = over(reference[index], MAGENTA)
        lottie_diffs.append(differing(shot, expected))
        write_difference(OUT / f"lottie-diff-{frame}.png", shot, expected)
        transparent = reference[index][:, :, 3] == 0
        is_magenta = (numpy.abs(shot.astype(numpy.int32) - numpy.array(MAGENTA)) <= CHANNEL_TOLERANCE).all(axis=2)
        lottie_transparent_kept.append(float(is_magenta[transparent].mean()) if transparent.any() else 0.0)

    transparent_points = sample_points(reference_alpha == 0)
    opaque_points = sample_points(reference_alpha == 255)
    played, playback_errors = browser(playback_page(data_js, webm_path, transparent_points, opaque_points),
                                      WIDTH, HEIGHT)
    # The frame Chromium showed after the seek, read back through a canvas (with its alpha), over magenta.
    video_png = OUT / "webm-chromium.png"
    video_png.write_bytes(base64.b64decode(played.pop("frame_png").split(",", 1)[1]))
    video_shot = over(rgba(video_png), MAGENTA)
    video_diff = differing(video_shot[:HEIGHT, :WIDTH], over(reference[middle], MAGENTA))
    write_difference(OUT / f"webm-diff-{VIDEO_FRAME}.png", video_shot[:HEIGHT, :WIDTH], over(reference[middle], MAGENTA))

    duration_s = composition["duration_ms"] / 1000.0
    result = {
        "turn_calls": turn_calls,
        "turn": [{"tool": name, "arguments": arguments} for name, arguments in turn],
        "render_ms": exported["render_ms"],
        "files": exported["files"],
        "webm": webm,
        "webm_frame": VIDEO_FRAME, "webm_decoded": {"transparent_share": webm_transparent, "alpha_diff_share": webm_alpha_diff,
                          "color_diff_share_over_magenta": webm_color_diff},
        "lottie": {"bytes": lottie_path.stat().st_size, "v": lottie_file.get("v"), "fr": lottie_file.get("fr"),
                   "ip": lottie_file.get("ip"), "op": lottie_file.get("op"), "w": lottie_file.get("w"),
                   "h": lottie_file.get("h"), "top_layers": len(lottie_file.get("layers", [])),
                   "assets": len(lottie_file.get("assets", [])), "schema_problems": schema_problems[:10]},
        "lottie_chromium": {"frames": FRAMES, "diff_shares": lottie_diffs,
                            "transparent_kept_shares": lottie_transparent_kept},
        "playback": played,
        "page_errors": stills_errors + playback_errors,
        "webm_chromium_diff_share": video_diff,
        "composition": {key: composition[key] for key in ("frame", "duration_ms", "fps", "repeat", "background")
                        if key in composition},
        "server": server,
    }
    (OUT / "result.json").write_text(json.dumps(result, indent=2))
    print(json.dumps(result, indent=2))

    transparent_alpha = played.get("transparent_alpha") or [255]
    opaque_alpha = played.get("opaque_alpha") or [0]
    checks = {
        f"turn ≤ {MAX_CALLS} calls (DA1 and MOA1 not counted)": turn_calls <= MAX_CALLS,
        "both files say they keep transparency": all(file["has_alpha"] for file in exported["files"]),
        "WebM: VP9 with alpha (alpha_mode 1), the frame's size, the composition's frames and length":
            webm["codec"] == "vp9" and webm["alpha_mode"] == "1" and (webm["width"], webm["height"]) == (WIDTH, HEIGHT)
            and webm["frames"] == composition["frame_count"] and abs(webm["duration_s"] - duration_s) < 0.1,
        f"WebM frame 30 decoded: ≥ {MIN_TRANSPARENT:.0%} transparent, alpha as the reference's "
        f"(≤ {MAX_ALPHA_DIFF:.0%} off)": webm_transparent >= MIN_TRANSPARENT and webm_alpha_diff <= MAX_ALPHA_DIFF,
        "Lottie: the basic schema fields, 30 fps, frames 0–60, 1440 × 1024, no background layer":
            not schema_problems and lottie_file.get("fr") == FPS and lottie_file.get("ip") == 0
            and lottie_file.get("op") == 60 and (lottie_file.get("w"), lottie_file.get("h")) == (WIDTH, HEIGHT)
            and all(layer.get("nm") != "Background" for layer in lottie_file.get("layers", [])),
        f"Lottie in Chromium at frames {FRAMES}: ≤ {MAX_LOTTIE_DIFF:.0%} of pixels off the reference":
            all(share <= MAX_LOTTIE_DIFF for share in lottie_diffs),
        "Lottie in Chromium keeps transparency (≥ 99 % of the reference's clear pixels show the page)":
            all(share >= 0.99 for share in lottie_transparent_kept),
        "Chromium pages ran without errors (lottie-web read the whole file)":
            not stills_errors and not playback_errors,
        f"Lottie plays in Chromium: ≥ {MIN_LOTTIE_FPS} fps over {PLAY_MS / 1000:.0f} s, past the loop's end, "
        f"a frame drawn in ≤ {MAX_LOTTIE_FRAME_MS} ms":
            played.get("lottie_frames_drawn", 0) >= MIN_LOTTIE_FPS * PLAY_MS / 1000
            and played.get("lottie_loops", 0) >= 1 and played.get("lottie_frame_ms", 1e9) <= MAX_LOTTIE_FRAME_MS,
        "WebM plays in a <video> in Chromium (time moves, no error)": played.get("video_error") is None
            and played.get("video_times_seen", 0) >= 3 and played.get("video_size") == [WIDTH, HEIGHT],
        f"WebM in Chromium at frame {VIDEO_FRAME} keeps transparency (clear points read alpha 0, opaque ones 255)":
            max(transparent_alpha) <= CHANNEL_TOLERANCE and min(opaque_alpha) >= 255 - CHANNEL_TOLERANCE,
        f"WebM in Chromium at frame {VIDEO_FRAME}: ≤ {MAX_LOTTIE_DIFF:.0%} of pixels off the reference over the page":
            video_diff <= MAX_LOTTIE_DIFF,
    }
    for name, is_met in checks.items():
        print(("PASS " if is_met else "FAIL ") + name)
    return 0 if all(checks.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
