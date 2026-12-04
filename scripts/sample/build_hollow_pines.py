"""Builds the sample project "Hollow Pines: launch kit" from an empty folder, through the MCP server only, the way an
agent user would, and exports it as the archive the app ships (`crates/fc-app/assets/sample/hollow-pines.fcproject`).

    scripts/remote-cargo.sh --out target/remote-linux-s2 build -p fc-mcp      # remote builds only
    cp target/remote-linux-s2/fc-mcp /tmp/fc-mcp-s2
    FC_MCP=/tmp/fc-mcp-s2 python3 scripts/sample/build_hollow_pines.py [--allow-stale] [--no-export]

It needs the internet (Openverse and the sites its pictures live on, Google Fonts) and `ffmpeg`. Everything is made
in `/tmp/hollow-pines/` (emptied first); renders go to `target/sample/` and the chosen few are copied to
`docs/sample/`. What is where, the credits and the video shot list: `docs/sample-project.md`.

ponytail: the game, the people, the dates, every note, scene and web page text are invented sample content. The
pictures are real CC0 / public-domain works found in the image bank; their ids are pinned below so a run gives the
same project, and the build stops if one of them comes back with another licence.
"""

import argparse
import base64
import math
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "scripts" / "scenarios"))
from mcp_session import Session  # noqa: E402

PROJECT_DIR = "/tmp/hollow-pines"
MEDIA_DIR = Path("/tmp/hollow-pines-media")
RENDERS = REPO / "target" / "sample"
DOCS_RENDERS = REPO / "docs" / "sample"
ARCHIVE = REPO / "crates" / "fc-app" / "assets" / "sample" / "hollow-pines.fcproject"
MAX_ARCHIVE_BYTES = 30 * 1024 * 1024
FREE_LICENCES = ("CC0", "Public Domain")


class KiroSession(Session):
    """`mcp_session.Session` that introduces itself as Kiro, so the agent's cards and comments read "via kiro", as
    they would for a real agent user."""

    def __enter__(self):
        if self.fresh:
            shutil.rmtree(self.project, ignore_errors=True)
        os.makedirs(self.project, exist_ok=True)
        self.process = subprocess.Popen([self.server, "--project", self.project, "--offline"],
                                        stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        info = self._rpc("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                                        "clientInfo": {"name": "kiro"}})
        self.version = info["serverInfo"]["version"]
        self._check_fresh()
        self._notify("notifications/initialized")
        return self


# ---------------------------------------------------------------------------------------------------------------
# Pictures: image bank ids (Openverse), pinned. `caption` is ours; the credit (author, site, licence, page) comes
# from the image bank and is kept as the card's origin.
# ---------------------------------------------------------------------------------------------------------------

PICTURES = {
    # The forest at night
    "moon_lake": ("983c176d-e191-4129-9586-f6803f32a6f5", "Forest landscape in moonlight, 1861"),
    "moon_amstel": ("a50407c3-e27d-4c5d-b74d-874ade973d76", "Moonlit landscape"),
    "moon_river": ("20ee2e35-3d71-4c1d-b24c-7b470e301ab6", "Moonlit scene with a winding river"),
    "forest_edge": ("54834577-f262-461b-ac4a-06405e0331f9", "Edge of a forest in moonlight"),
    "misty_hill": ("905d9c20-bdda-4e84-94cb-7a6c1d595393", "Misty forest"),
    "pines_birds": ("163f1e11-f126-48cd-b7ee-a6460008dad4", "Birds over pines in the fog"),
    "winter_wood": ("b82932d7-cd04-4425-8af8-4ab6354a45a8", "Winter landscape, 1888"),
    # Lantern light
    "lantern": ("8a07d68a-7c7c-4e9b-a19e-e6b6691f1a42", "A candle lantern"),
    "full_moon": ("b2e81216-9feb-4f9f-9ceb-eca637a18879", "Full moon"),
    "pumpkin_field": ("0575c629-d028-4ca9-85ba-10f8a6fbf8be", "Pumpkin field at dusk"),
    "camp_mountains": ("ac5a6d2c-dbec-44e9-a87f-5c9df8339c12", "A fire under moonlit cliffs"),
    # Creatures of the wood
    "owl": ("d1549b0d-1b23-4937-acfd-18cbcd801428", "Barred owl, natural history plate"),
    "moth_augusta": ("9af36ba2-bf58-42c2-8f2b-5d516395bfc3", "Moth, Naturalist's Miscellany"),
    "moth_atlas": ("189ab6e1-9b53-46de-81ee-7288c1123c96", "Atlas moth, Naturalist's Miscellany"),
    "moth_engraving": ("cde46b71-0e06-4d82-ab94-6eb40c153178", "Moth, engraving"),
    "foxes": ("a96390e4-017d-4464-adf1-73049811450e", "Red foxes, natural history plate"),
    "bats": ("6b9a3477-9000-4004-83b6-8d91370f26a5", "Bats, natural history plate"),
    "crow": ("9439f0af-b73c-4aef-afb4-9db1a595022c", "A crow, ink and wash"),
    # Harvest and fungi
    "amanita": ("158620f6-cfbe-4133-a077-887310367af2", "Mushroom plate"),
    "fly_agaric": ("0a5c184c-37bd-4738-8b96-94bfbe88fcc1", "Fly agaric plate"),
    "honey_fungus": ("340eeee5-ebf2-49c4-ac75-b65340f180c5", "Clustered mushrooms plate"),
    "pumpkins": ("a1d2f84f-c127-4a83-bf15-4802656ba0f6", "Pumpkin harvest"),
    # Shelter
    "cabin": ("236348f6-9d66-4e0b-ba38-6ed1ca586ca1", "Cabin in the woods"),
    "cabin_snow": ("92d8e601-2052-49b3-ada4-0d6aad022395", "Cabin in the snow"),
}

WALLS = {
    "moonlight": ("Moonlight", ["moon_lake", "forest_edge", "moon_river", "moon_amstel"],
                  "Old paintings, not photos: soft edges, deep greens, one cold moon. The forest is a place you "
                  "want to stay in."),
    "fog": ("Fog and pines", ["misty_hill", "pines_birds", "winter_wood"],
            "Fog hides the paths and shows them again. Layers of pines, each one paler than the one in front."),
    "lantern": ("Lantern light", ["lantern", "full_moon", "pumpkin_field", "camp_mountains"],
                "The lantern is the only warm light the player carries: amber against green-black, never pure "
                "orange."),
    "bestiary": ("Bestiary", ["owl", "foxes", "bats", "crow"],
                 "Natural history plates for the creatures: curious, a little eerie, never gory."),
    "loops": ("Loops", [], "Idle loops for the menus and the store page: small, quiet, seamless."),
    "harvest": ("Harvest and fungi", ["pumpkins", "amanita", "fly_agaric", "honey_fungus"],
                "The village side of the story: gourds, fungi, things that grow in the dark."),
    "moths": ("Moths", ["moth_atlas", "moth_augusta", "moth_engraving"],
              "Moths follow the lantern. Their wing patterns are the game's map markers."),
    "clips": ("Camera moves", [], "The trailer's camera: slow, steady, never handheld. Made from the paintings on "
                                  "this board."),
    "shelter": ("Shelter", ["cabin", "cabin_snow"], "Safe places. Every chapter ends at a cabin with a lit window."),
}
# What the app draws a comment card at, with a message and a reaction or two (`draft_check::COMMENT_CARD_SHOWN_HEIGHT`),
# how far under its note's top it starts when it quotes words (the app measured 36), and the margin a free wall keeps
# around what it holds.
COMMENT_CARD_HEIGHT = 240
COMMENT_CARD_OFFSET = 40
WALL_MARGIN = 24
WALL_ORDER = ["moonlight", "fog", "lantern", "bestiary", "loops", "harvest", "moths", "clips", "shelter"]


def run(command):
    subprocess.run(command, check=True, capture_output=True)


def pixel_size(path):
    """`[width, height]` of a picture, GIF or clip, from ffprobe (what the app measures when it shows the file)."""
    answer = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries",
                             "stream=width,height", "-of", "csv=p=0:s=x", str(path)],
                            check=True, capture_output=True, text=True).stdout.strip().splitlines()[0]
    width, height = answer.split("x")
    return [int(width), int(height)]


# ---------------------------------------------------------------------------------------------------------------
# Clips and GIFs made with ffmpeg from the CC0 pictures (the brief allows it); each keeps its source's credit.
# ---------------------------------------------------------------------------------------------------------------

def make_video_push_in(source, out):
    run(["ffmpeg", "-y", "-loop", "1", "-i", source, "-vf",
         "scale=3840:-2,zoompan=z='1+0.0009*on':x='iw/2-(iw/zoom/2)':y='ih/2-(ih/zoom/2)':d=180:s=960x540:fps=30,"
         "fade=t=in:st=0:d=0.6,fade=t=out:st=5.4:d=0.6,format=yuv420p",
         "-t", "6", "-c:v", "libx264", "-crf", "27", "-preset", "slow", "-movflags", "+faststart", "-an", out])


def make_video_pan(source, out):
    run(["ffmpeg", "-y", "-loop", "1", "-i", source, "-vf",
         "scale=3072:-2,zoompan=z=1.25:x='(iw-iw/zoom)*on/180':y='ih/2-(ih/zoom/2)':d=180:s=960x540:fps=30,"
         "fade=t=in:st=0:d=0.6,fade=t=out:st=5.4:d=0.6,format=yuv420p",
         "-t", "6", "-c:v", "libx264", "-crf", "27", "-preset", "slow", "-movflags", "+faststart", "-an", out])


def make_video_drift_up(source, out):
    run(["ffmpeg", "-y", "-loop", "1", "-i", source, "-vf",
         "scale=3072:-2,zoompan=z=1.2:x='iw/2-(iw/zoom/2)':y='(ih-ih/zoom)*(1-on/180)':d=180:s=960x540:fps=30,"
         "fade=t=in:st=0:d=0.6,fade=t=out:st=5.4:d=0.6,format=yuv420p",
         "-t", "6", "-c:v", "libx264", "-crf", "27", "-preset", "slow", "-movflags", "+faststart", "-an", out])


def gif_from(filter_chain, source, out, seconds=2, colors=64):
    """A looping GIF, 10 fps, its own palette, no dither (dithered paintings make every frame differ)."""
    palette = str(MEDIA_DIR / "palette.png")
    chain = f"{filter_chain},fps=10"
    run(["ffmpeg", "-y", "-loop", "1", "-t", str(seconds), "-i", source, "-vf",
         f"{chain},palettegen=max_colors={colors}:stats_mode=full", palette])
    run(["ffmpeg", "-y", "-loop", "1", "-t", str(seconds), "-i", source, "-i", palette, "-lavfi",
         f"{chain}[x];[x][1:v]paletteuse=dither=none", "-loop", "0", out])


def make_gif_flicker(source, out):
    # 3 Hz and 7 Hz over 2 s: whole cycles, so the loop has no seam.
    gif_from("scale=-2:300,crop=300:300:30:0,eq=eval=frame:brightness='0.05*sin(2*PI*t*3)+0.03*sin(2*PI*t*7)'",
             source, out)


def make_gif_breathe(source, out):
    # The owl's head, a slow zoom in and back out (cosine), 2 s, seamless.
    gif_from("crop=iw*0.5:iw*0.5:iw*0.38:ih*0.22,scale=960:-2,"
             "zoompan=z='1.05-0.05*cos(2*PI*on/20)':x='iw/2-(iw/zoom/2)':y='ih/2-(ih/zoom/2)':d=1:s=280x280:fps=10",
             source, out, colors=48)


def make_gif_sway(source, out):
    # The birds over the pines, drifting.
    gif_from("crop=iw*0.62:iw*0.62:iw*0.38:ih*0.3,scale=960:-2,"
             "zoompan=z=1.12:x='iw/2-(iw/zoom/2)+28*sin(2*PI*on/20)':y='ih/2-(ih/zoom/2)':d=1:s=280x280:fps=10",
             source, out, colors=48)


def make_gif_flap(source, out):
    # The moth folds and opens its wings: its width follows |cos|, three beats in 2 s, on the plate's white. ffmpeg's
    # filters can't change a frame's size mid-stream, so each of the 20 frames is drawn on its own.
    frames = MEDIA_DIR / "flap"
    frames.mkdir(exist_ok=True)
    for n in range(20):
        width = int(300 * (0.3 + 0.7 * abs(math.cos(math.pi * n / 10 * 1.5)))) // 2 * 2
        run(["ffmpeg", "-y", "-i", source, "-vf", f"scale={width}:190,pad=300:190:(ow-iw)/2:0:white",
             str(frames / f"{n:02d}.png")])
    palette = str(MEDIA_DIR / "palette.png")
    pattern = str(frames / "%02d.png")
    run(["ffmpeg", "-y", "-framerate", "10", "-i", pattern, "-vf", "palettegen=max_colors=64", palette])
    run(["ffmpeg", "-y", "-framerate", "10", "-i", pattern, "-i", palette, "-lavfi", "paletteuse=dither=none",
         "-loop", "0", out])


VIDEOS = [
    ("moon_push", "moon_lake", make_video_push_in, "Moonlight, a slow push in"),
    ("fog_pan", "misty_hill", make_video_pan, "Fog over the hill, a pan"),
    ("field_dusk", "pumpkin_field", make_video_drift_up, "The field at dusk, a tilt"),
]
GIFS = [
    ("lantern_flicker", "lantern", make_gif_flicker, "Lantern flicker"),
    ("moth_flap", "moth_atlas", make_gif_flap, "Atlas moth, wings"),
    ("owl_breathe", "owl", make_gif_breathe, "The owl watches"),
    ("pines_sway", "pines_birds", make_gif_sway, "Birds over the pines"),
]


# ---------------------------------------------------------------------------------------------------------------
# Invented content (ponytail: sample data)
# ---------------------------------------------------------------------------------------------------------------

PEOPLE = {"mara": "Mara Ilves", "theo": "Theo Brandt", "june": "June Okafor"}
ROLES = {"mara": "art direction", "theo": "producer", "june": "sound and trailer"}

# Picked by eye from the pictures (the moss of the 1861 painting, the lantern's glow, the fog), not extracted:
# `swatch_palette_from_image` gives muddier values with repeated CSS names (see docs/sample-project.md).
PALETTE = [
    ("Pine night", "#0F1A16"),
    ("Moss", "#2E4536"),
    ("Fog", "#C8CEC4"),
    ("Bone", "#EFE6D3"),
    ("Lantern", "#E8A23A"),
    ("Ember", "#C4552B"),
]
DISPLAY_FONT = "Fraunces"
TEXT_FONT = "Inter"

TONE_NOTE = (
    "## Tone\n"
    "Cozy first, spooky second. The forest is foggy and strange, but nothing in it wants to hurt you: "
    "the scares are small, the light is warm, and every path leads back to a lit window."
)
PILLARS_NOTE = (
    "## Three pillars\n"
    "1. **Carry the light.** The lantern shows the way and wakes things up.\n"
    "2. **Read the forest.** Moths, owls and old signs tell you where to go.\n"
    "3. **Come home.** Each night ends at a cabin, with a story told by the fire."
)
TEAM_NOTE = "## Team\n" + "\n".join(f"- **{PEOPLE[key]}**, {ROLES[key]}" for key in PEOPLE)
AGENT_NOTE = (
    "**Assumptions (Kiro)**\n"
    "- The trailer is 90 seconds and shows nights 1 to 3 only.\n"
    "- Launch day is **18 March 2027**; the press kit goes out four weeks before.\n"
    "- The palette was picked from the paintings, so it stays muted. Ember is for warnings only."
)
TODO_TASKS = [
    ("Lock the logo and the title card", "mara", "2027-01-15", True),
    ("Pick the trailer's music cue", "june", "2027-01-22", False),
    ("Write the store page copy", "theo", "2027-01-29", False),
    ("Record owl and fog ambiences", "june", "2027-02-05", False),
    ("Export the hero animation for the site", "mara", "2027-02-10", False),
]
KANBAN_COLUMNS = ["Ideas", "In progress", "Review", "Done"]
KANBAN_TICKETS = [
    (3, "Key art: the lantern in the fog", "mara", "2027-01-08"),
    (3, "Pick the fonts", "mara", "2027-01-10"),
    (2, "Landing page, desktop and phone", "mara", "2027-01-30"),
    (2, "Hero animation, 6 s", "june", "2027-02-03"),
    (1, "Trailer rough cut", "june", "2027-02-12"),
    (1, "Press kit and fact sheet", "theo", "2027-02-18"),
    (0, "Newsletter: a moth a week", "theo", "2027-03-01"),
    (0, "Launch stream with the team", "theo", "2027-03-18"),
]


STORY_LOGLINE = ("Ada's lantern won't stay lit, and the only way home is through Hollow Pines. "
                 "Three nights, three ways through the fog, three endings.")
# Acts: title, first and last column.
ACTS = [("Act I · The lantern", 0, 1), ("Act II · The forest", 2, 3), ("Act III · Home", 4, 4)]
# Scenes: column, row, title, body, picture.
SCENES = {
    "dusk": (0, 1, "Dusk at the edge", "Grandmother's lantern flickers out at the forest's edge. The cabin is on "
                                       "the other side of the pines.", "forest_edge"),
    "wake": (1, 1, "The lantern wakes", "In the fog the flame comes back amber, and a moth lands on the glass.",
             "lantern"),
    "moths": (2, 0, "The moth road", "Moths light a trail between the trunks, one wing at a time.", "moth_atlas"),
    "owl": (2, 2, "The owl's tree", "The owl knows a shortcut. It wants a story in return.", "owl"),
    "ring": (3, 0, "The fungus ring", "A ring of red caps glows under the lantern. Something sleeps inside it.",
             "fly_agaric"),
    "foxes": (3, 1, "The foxes' crossing", "Two foxes carry the fog in their tails and leave the path clear.",
              "foxes"),
    "lost": (3, 2, "Lost in the fog", "The lantern gutters. Every pine looks like the last one.", "misty_hill"),
    "home": (4, 0, "Ending: home by midnight", "The lit window, the kettle, the moths asleep on the sill.", "cabin"),
    "winter": (4, 1, "Ending: a winter at the cabin", "Snow closes the path. The foxes come to visit.",
               "cabin_snow"),
    "keeps": (4, 2, "Ending: the forest keeps you", "The moon rises over the lake, and Ada stays to keep the "
                                                    "lantern lit for the next one lost.", "moon_lake"),
}
CHOICES = [
    ("dusk", "wake", "Strike a match"),
    ("wake", "moths", "Follow the moths"),
    ("wake", "owl", "Follow the owl's call"),
    ("moths", "ring", "Keep to the light"),
    ("moths", "foxes", "Step off the path"),
    ("owl", "foxes", "Tell it a story"),
    ("owl", "lost", "Refuse"),
    ("ring", "home", "Walk around it"),
    ("foxes", "winter", "Follow the tails"),
    ("lost", "keeps", "Wait for the moon"),
]


# ---------------------------------------------------------------------------------------------------------------
# Design: the website's tokens, components and pages
# ---------------------------------------------------------------------------------------------------------------

PRIMITIVES = {
    "pine/950": "#0F1A16", "pine/900": "#16241E", "pine/800": "#1F3129", "pine/700": "#2C4237",
    "moss/600": "#2E4536", "moss/500": "#55665A", "moss/300": "#93A598",
    "fog/300": "#C8CEC4", "fog/100": "#E4E8E1",
    "bone/50": "#F7F2E8", "bone/100": "#EFE6D3",
    "lantern/800": "#8A5A12", "lantern/600": "#C98424", "lantern/500": "#E8A23A", "lantern/400": "#F2BC66",
    "ember/500": "#C4552B", "white": "#FFFFFF",
}
# Role: (light, dark), each a primitive.
SEMANTIC = {
    "page": ("bone/50", "pine/950"), "surface": ("white", "pine/900"), "surface-2": ("bone/100", "pine/800"),
    "text": ("pine/950", "bone/50"), "text-2": ("moss/600", "fog/300"), "text-3": ("moss/500", "moss/300"),
    "border": ("fog/300", "pine/700"), "accent": ("lantern/500", "lantern/500"),
    # Amber words and marks: darker on the light page, so they keep 4.5:1.
    "accent-text": ("lantern/800", "lantern/500"),
    "accent-hover": ("lantern/600", "lantern/400"), "on-accent": ("pine/950", "pine/950"),
}
TEXT_STYLES = [
    {"name": "display", "font_family": DISPLAY_FONT, "font_size": 76, "font_weight": 600, "line_height": 1.02,
     "letter_spacing": -2},
    {"name": "display-sm", "font_family": DISPLAY_FONT, "font_size": 44, "font_weight": 600, "line_height": 1.05,
     "letter_spacing": -1},
    {"name": "heading", "font_family": DISPLAY_FONT, "font_size": 44, "font_weight": 600, "line_height": 1.1,
     "letter_spacing": -1},
    {"name": "heading-sm", "font_family": DISPLAY_FONT, "font_size": 30, "font_weight": 600, "line_height": 1.15,
     "letter_spacing": -0.5},
    {"name": "title", "font_family": DISPLAY_FONT, "font_size": 24, "font_weight": 600, "line_height": 1.2},
    {"name": "logo", "font_family": DISPLAY_FONT, "font_size": 22, "font_weight": 600, "line_height": 1.2},
    {"name": "body-lg", "font_family": TEXT_FONT, "font_size": 19, "font_weight": 400, "line_height": 1.55},
    {"name": "body", "font_family": TEXT_FONT, "font_size": 16, "font_weight": 400, "line_height": 1.55},
    {"name": "small", "font_family": TEXT_FONT, "font_size": 14, "font_weight": 400, "line_height": 1.5},
    {"name": "label", "font_family": TEXT_FONT, "font_size": 15, "font_weight": 600, "line_height": 1.2},
    {"name": "overline", "font_family": TEXT_FONT, "font_size": 13, "font_weight": 600, "line_height": 1.2,
     "letter_spacing": 1.6},
]

NAV = ["Story", "Creatures", "Trailer", "Press kit"]
HERO_OVERLINE = "A COZY-SPOOKY LANTERN ADVENTURE"
HERO_TITLE = "Carry the light through Hollow Pines"
HERO_BODY = ("Three nights, one lantern and a forest full of fog. Follow the moths, trade stories with an owl and "
             "find your way back to a lit window.")
HERO_DATE = "Coming to desktop on 18 March 2027"
FEATURES = [
    ("lantern", "Carry the light", "Your lantern shows the path and wakes what sleeps in the fog. Keep it fed."),
    ("owl", "Read the forest", "Moths, owls and old signs point the way. Learn their marks, draw your map."),
    ("cabin", "Come home", "Every night ends at a cabin by the fire, with a story you earned on the way."),
]
FACTS = [("Title", "Hollow Pines"), ("Genre", "Cozy adventure, a little spooky"), ("Platforms", "Desktop"),
         ("Release", "18 March 2027"), ("Players", "One"), ("Length", "About six hours"),
         ("Team", "Three people"), ("Price", "To be announced")]
PRESS_SHOTS = ["moon_lake", "lantern", "owl", "fly_agaric", "foxes", "cabin_snow"]


def text(words, style, color="$text", **extra):
    return {"type": "text", "text": words, "text_style": style, "color": color, **extra}


def picture(asset, name="Picture", **extra):
    """A frame showing a picture cut to its box (image fill, CSS `cover`)."""
    return {"type": "frame", "name": name, "fill": "none", "padding": 0,
            "fills": [{"kind": {"type": "image", "asset": asset, "fit": "fill"}}], **extra}


def button_variant(kind, state):
    looks = {("primary", "default"): ("$accent", "$on-accent", None),
             ("primary", "hover"): ("$accent-hover", "$on-accent", None),
             ("secondary", "default"): ("none", "$text", "$border"),
             ("secondary", "hover"): ("$surface-2", "$text", "$border")}
    fill, ink, stroke = looks[(kind, state)]
    node = {"type": "component", "variant": {"type": kind, "state": state}, "layout": "horizontal",
            "align": "center", "justify": "center", "padding": [15, 24], "radius": 12, "fill": fill,
            "children": [text("Button", "label", ink, key="label")]}
    if stroke:
        node.update(stroke=stroke, stroke_width=1.5)
    return node


def nav_variant(state):
    color = {"default": "$text-2", "hover": "$text"}[state]
    node = {"type": "component", "variant": {"state": state}, "layout": "horizontal", "align": "center",
            "padding": [6, 0], "fill": "none", "children": [text("Link", "label", color, key="label")]}
    if state == "hover":
        node.update(stroke="$accent", stroke_widths={"bottom": 2})
    return node


def components_frame(assets):
    feature = {"type": "component", "key": "feature", "name": "Feature card", "layout": "vertical", "width": 400,
               "fill": "$surface", "radius": 16, "clip": True,
               "description": "A picture, a title and two lines. Three in a row on the landing page.",
               "property_definitions": [
                   {"name": "title", "kind": "text", "target": "title", "default": "Carry the light"},
                   {"name": "body", "kind": "text", "target": "body", "default": FEATURES[0][2]}],
               "children": [
                   picture(assets["lantern"], key="picture", width="fill", height=240),
                   {"type": "frame", "name": "Words", "layout": "vertical", "gap": 8, "width": "fill",
                    "padding": [20, 24, 28, 24], "fill": "none", "children": [
                        text(FEATURES[0][1], "title", key="title"),
                        text(FEATURES[0][2], "body", "$text-2", key="body", width="fill")]}]}
    return {"type": "frame", "key": "components", "name": "Components", "layout": "vertical", "gap": 40,
            "padding": 48, "width": 1040, "fill": "$page", "mode": "dark", "children": [
                text("Components", "heading-sm"),
                text("Button · primary and secondary, default and hover", "small", "$text-3"),
                {"type": "component_set", "key": "button", "name": "Button", "layout": "horizontal", "gap": 24,
                 "fill": "none",
                 "description": "Primary for the one thing a section asks for, secondary for the rest.",
                 "property_definitions": [{"name": "label", "kind": "text", "target": "label",
                                           "default": "Button"}],
                 "children": [button_variant(kind, state) for kind in ("primary", "secondary")
                              for state in ("default", "hover")]},
                text("Nav link · default and hover", "small", "$text-3"),
                {"type": "component_set", "key": "nav", "name": "Nav link", "layout": "horizontal", "gap": 32,
                 "fill": "none", "property_definitions": [{"name": "label", "kind": "text", "target": "label",
                                                           "default": "Link"}],
                 "children": [nav_variant(state) for state in ("default", "hover")]},
                text("Feature card · title and body are properties, the picture an override", "small", "$text-3"),
                feature]}


def logo(size="logo"):
    return {"type": "frame", "name": "Logo", "layout": "horizontal", "gap": 10, "align": "center", "fill": "none",
            "children": [{"type": "icon", "name": "Mark", "icon": "tree-evergreen", "width": 28, "height": 28,
                          "color": "$accent-text"},
                         text("Hollow Pines", size)]}


def button(label, kind="primary", **extra):
    return {"type": "instance", "component": "@button", "variant": {"type": kind, "state": "default"},
            "properties": {"label": label}, **extra}


def nav_link(label, **extra):
    return {"type": "instance", "component": "@nav", "properties": {"label": label}, **extra}


def feature_card(assets, key, title, body, **extra):
    return {"type": "instance", "component": "@feature", "properties": {"title": title, "body": body},
            "overrides": {"picture": {"fills": [{"kind": {"type": "image", "asset": assets[key], "fit": "fill"}}]}},
            **extra}


def email_field(width):
    return {"type": "frame", "name": "Email field", "layout": "horizontal", "align": "center", "width": width,
            "height": 52, "padding": [0, 16], "radius": 12, "fill": "$page", "stroke": "$border",
            "children": [text("Your email", "body", "$text-3")]}


def landing_desktop(assets):
    pad = 120
    return {"type": "frame", "key": "desktop", "name": "Landing · 1440", "width": 1440, "layout": "vertical",
            "fill": "$page", "mode": "dark", "children": [
                {"type": "frame", "name": "Header", "layout": "horizontal", "width": "fill", "align": "center",
                 "justify": "space_between", "padding": [24, pad], "fill": "none", "children": [
                     logo(),
                     {"type": "frame", "name": "Nav", "layout": "horizontal", "gap": 36, "align": "center",
                      "fill": "none", "children": [nav_link(label) for label in NAV]},
                     button("Wishlist", "secondary")]},
                {"type": "frame", "name": "Hero", "layout": "horizontal", "width": "fill", "gap": 64,
                 "align": "center", "padding": [56, pad, 96, pad], "fill": "none", "children": [
                     {"type": "frame", "name": "Words", "layout": "vertical", "gap": 24, "width": "fill",
                      "fill": "none", "children": [
                          text(HERO_OVERLINE, "overline", "$accent-text"),
                          text(HERO_TITLE, "display", width="fill", name="H1"),
                          text(HERO_BODY, "body-lg", "$text-2", width=520),
                          {"type": "frame", "name": "Actions", "layout": "horizontal", "gap": 16,
                           "fill": "none", "padding": [8, 0, 0, 0], "children": [
                               button("Wishlist the game"), button("Watch the trailer", "secondary")]},
                          text(HERO_DATE, "small", "$text-3")]},
                     picture(assets["forest_edge"], "Hero picture", width=560, height=640, radius=24)]},
                {"type": "frame", "name": "Features", "layout": "vertical", "width": "fill", "gap": 48,
                 "padding": [0, pad, 112, pad], "fill": "none", "children": [
                     {"type": "frame", "name": "Heading", "layout": "vertical", "gap": 16, "fill": "none",
                      "children": [text("THE GAME", "overline", "$accent-text"),
                                   text("Three nights in the forest", "heading", name="H2")]},
                     {"type": "frame", "name": "Cards", "layout": "horizontal", "gap": 32, "width": "fill",
                      "fill": "none", "children": [feature_card(assets, key, title, body, width="fill")
                                                   for key, title, body in FEATURES]}]},
                {"type": "frame", "name": "Trailer", "layout": "vertical", "width": "fill",
                 "padding": [0, pad, 112, pad], "fill": "none", "children": [
                     trailer(assets, "fill", 600)]},
                {"type": "frame", "name": "Newsletter", "layout": "vertical", "width": "fill",
                 "padding": [0, pad, 112, pad], "fill": "none", "children": [
                     {"type": "frame", "name": "Signup", "layout": "horizontal", "width": "fill",
                      "justify": "space_between", "align": "center", "padding": 56, "radius": 24,
                      "fill": "$surface-2", "children": [
                          {"type": "frame", "name": "Words", "layout": "vertical", "gap": 10, "fill": "none",
                           "children": [text("A moth a week", "heading-sm", name="H2"),
                                        text("One drawing from the bestiary every Friday until launch. "
                                             "Only moths, never spam.", "body", "$text-2", width=460)]},
                          {"type": "frame", "name": "Form", "layout": "horizontal", "gap": 12, "align": "center",
                           "fill": "none", "children": [email_field(320), button("Subscribe")]}]}]},
                footer(pad, horizontal=True)]}


def trailer(assets, width, height):
    return {"type": "frame", "name": "Trailer video", "layout": "vertical", "align": "center", "justify": "center",
            "gap": 16, "width": width, "height": height, "radius": 24, "fill": "none",
            "fills": [{"kind": {"type": "image", "asset": assets["moon_lake"], "fit": "fill"}},
                      {"kind": {"type": "linear", "angle_degrees": 90,
                                "stops": [{"at": 0, "color": [15, 26, 22, 40]},
                                          {"at": 1, "color": [15, 26, 22, 200]}]}}],
            "children": [
                {"type": "frame", "name": "Play", "layout": "horizontal", "align": "center", "justify": "center",
                 "width": 88, "height": 88, "radius": 44, "fill": "$accent", "children": [
                     {"type": "icon", "icon": "play", "width": 32, "height": 32, "color": "$on-accent"}]},
                text("Watch the trailer · 1:30", "label", "#F7F2E8")]}


def footer(pad, horizontal):
    links = {"type": "frame", "name": "Links", "layout": "horizontal", "gap": 28, "fill": "none",
             "children": [nav_link(label) for label in ("Press kit", "Contact", "Privacy")]}
    return {"type": "frame", "name": "Footer", "layout": "horizontal" if horizontal else "vertical",
            "width": "fill", "gap": 16, "justify": "space_between", "align": "center" if horizontal else "start",
            "padding": [32, pad], "fill": "none", "stroke": "$border", "stroke_widths": {"top": 1},
            "children": [text("© 2027 Hollow Pines. Made by three people and a lot of fog.", "small", "$text-3",
                              **({} if horizontal else {"width": "fill"})),
                         links]}


def landing_phone(assets):
    pad = 20
    return {"type": "frame", "key": "phone", "name": "Landing · 390", "width": 390, "layout": "vertical",
            "fill": "$page", "mode": "dark", "children": [
                {"type": "frame", "name": "Header", "layout": "horizontal", "width": "fill", "align": "center",
                 "justify": "space_between", "padding": [16, pad], "fill": "none", "children": [
                     logo(), {"type": "icon", "name": "Menu", "icon": "list", "width": 28, "height": 28,
                              "color": "$text"}]},
                {"type": "frame", "name": "Hero", "layout": "vertical", "width": "fill", "gap": 20,
                 "padding": [8, pad, 56, pad], "fill": "none", "children": [
                     picture(assets["forest_edge"], "Hero picture", width="fill", height=300, radius=20),
                     text(HERO_OVERLINE, "overline", "$accent-text", width="fill"),
                     text(HERO_TITLE, "display-sm", width="fill", name="H1"),
                     text(HERO_BODY, "body", "$text-2", width="fill"),
                     button("Wishlist the game", width="fill"),
                     button("Watch the trailer", "secondary", width="fill"),
                     text(HERO_DATE, "small", "$text-3")]},
                {"type": "frame", "name": "Features", "layout": "vertical", "width": "fill", "gap": 24,
                 "padding": [0, pad, 56, pad], "fill": "none", "children": [
                     text("THE GAME", "overline", "$accent-text"),
                     text("Three nights in the forest", "heading-sm", name="H2", width="fill"),
                     *[feature_card(assets, key, title, body, width="fill") for key, title, body in FEATURES]]},
                {"type": "frame", "name": "Trailer", "layout": "vertical", "width": "fill",
                 "padding": [0, pad, 56, pad], "fill": "none", "children": [trailer(assets, "fill", 220)]},
                {"type": "frame", "name": "Newsletter", "layout": "vertical", "width": "fill",
                 "padding": [0, pad, 56, pad], "fill": "none", "children": [
                     {"type": "frame", "name": "Signup", "layout": "vertical", "width": "fill", "gap": 12,
                      "padding": 24, "radius": 20, "fill": "$surface-2", "children": [
                          text("A moth a week", "title", name="H2"),
                          text("One drawing from the bestiary every Friday until launch.", "body", "$text-2",
                               width="fill"),
                          email_field("fill"), button("Subscribe", width="fill")]}]},
                footer(pad, horizontal=False)]}


def press_kit(assets):
    pad = 120
    rows = [{"type": "frame", "name": label, "layout": "horizontal", "width": "fill", "padding": [14, 0],
             "fill": "none", "stroke": "$border", "stroke_widths": {"bottom": 1}, "children": [
                 text(label, "small", "$text-3", width=140), text(value, "body", width="fill")]}
            for label, value in FACTS]
    logo_tile = lambda name, mode, fill: {  # noqa: E731
        "type": "frame", "name": name, "layout": "vertical", "align": "center", "justify": "center",
        "width": "fill", "height": 200, "radius": 16, "fill": fill, "mode": mode, "stroke": "$border",
        "children": [logo("heading-sm")]}
    return {"type": "frame", "key": "press", "name": "Press kit · 1440", "width": 1440, "layout": "vertical",
            "gap": 72, "padding": [72, pad, 40, pad], "fill": "$page", "mode": "dark", "children": [
                {"type": "frame", "name": "Header", "layout": "horizontal", "width": "fill",
                 "justify": "space_between", "align": "center", "fill": "none", "children": [
                     logo(), button("Download everything (zip)", "secondary")]},
                {"type": "frame", "name": "Intro", "layout": "vertical", "gap": 16, "fill": "none", "children": [
                    text("PRESS KIT", "overline", "$accent-text"),
                    text("Hollow Pines, in short", "heading", name="H1"),
                    text("A cozy-spooky adventure about a lantern, a foggy pine forest and the way home. Made "
                         "by three people. Everything on this page is free to use in coverage.", "body-lg",
                         "$text-2", width=720)]},
                {"type": "frame", "name": "Facts and logos", "layout": "horizontal", "gap": 64, "width": "fill",
                 "fill": "none", "children": [
                     {"type": "frame", "name": "Fact sheet", "layout": "vertical", "width": 520, "fill": "none",
                      "children": [text("Fact sheet", "title", name="H2"),
                                   {"type": "frame", "name": "Rows", "layout": "vertical", "width": "fill",
                                    "padding": [12, 0, 0, 0], "fill": "none", "children": rows}]},
                     {"type": "frame", "name": "Logos", "layout": "vertical", "gap": 16, "width": "fill",
                      "fill": "none", "children": [
                          text("Logos", "title", name="H2"),
                          {"type": "frame", "name": "Tiles", "layout": "horizontal", "gap": 16, "width": "fill",
                           "fill": "none", "children": [logo_tile("Logo on dark", "dark", "$page"),
                                                        logo_tile("Logo on light", "light", "$page")]},
                          {"type": "frame", "name": "Mark", "layout": "horizontal", "gap": 16, "width": "fill",
                           "fill": "none", "children": [
                               {"type": "frame", "name": "Logo mark", "layout": "vertical", "align": "center",
                                "justify": "center", "width": 200, "height": 200, "radius": 16,
                                "fill": "$accent", "children": [
                                    {"type": "icon", "icon": "tree-evergreen", "width": 96, "height": 96,
                                     "color": "$on-accent"}]},
                               text("Use the mark alone where the name doesn't fit: app icons, avatars, favicons. "
                                    "Keep a clear space of half its size around it.", "body", "$text-2",
                                    width="fill")]}]}]},
                {"type": "frame", "name": "Screenshots", "layout": "vertical", "gap": 24, "width": "fill",
                 "fill": "none", "children": [
                     text("Key art and mood", "title", name="H2"),
                     {"type": "frame", "name": "Grid", "columns": 3, "gap": 16, "width": "fill", "fill": "none",
                      "children": [picture(assets[key], width="fill", height=300, radius=12)
                                   for key in PRESS_SHOTS]}]},
                footer(0, horizontal=True)]}


# ---------------------------------------------------------------------------------------------------------------
# Motion: the hero animation, a 6 s logo reveal
# ---------------------------------------------------------------------------------------------------------------

HERO_W, HERO_H = 1280, 720
SKYLINE_BASE = 580
# The skyline's pine tips, left to right: centre x and height. Tall at the edges, low in the middle, so the forest
# frames the title (picked by hand for the rhythm).
PINES = [(40, 150), (104, 210), (168, 160), (236, 240), (306, 170), (372, 200), (440, 130), (510, 150),
         (580, 96), (640, 120), (700, 90), (770, 140), (840, 124), (908, 196), (976, 150), (1044, 236),
         (1112, 170), (1176, 214), (1240, 150)]


def skyline_points(left, top):
    """A pen path along the ground and over each pine, in world units, across the whole frame. Each pine has two
    tiers: up from its base, a step out at half height, then up to the tip, and the same down the other side."""
    base = top + SKYLINE_BASE
    points = [(0, base)]
    for x, height in PINES:
        half = min(0.3 * height, 30)
        tier = base - 0.5 * height
        points += [(x - half, base), (x - 0.35 * half, tier), (x - 0.7 * half, tier), (x, base - height),
                   (x + 0.7 * half, tier), (x + 0.35 * half, tier), (x + half, base)]
    points.append((HERO_W, base))
    return [{"p": {"x": left + x, "y": y}, "handle": {"x": 0, "y": 0}} for x, y in points]


def hero_frame():
    return {"type": "frame", "key": "hero", "name": "Hero", "width": HERO_W, "height": HERO_H, "fill": "$page",
            "mode": "dark", "layout": "none", "children": [
                {"type": "ellipse", "key": "glow", "name": "Glow", "x": HERO_W / 2 - 420, "y": 260 - 420,
                 "width": 840, "height": 840, "fill": "none",
                 "fills": [{"kind": {"type": "radial", "stops": [
                     {"at": 0, "color": [232, 162, 58, 120]}, {"at": 0.45, "color": [232, 162, 58, 40]},
                     {"at": 1, "color": [232, 162, 58, 0]}]}}]},
                {"type": "rect", "key": "ground", "name": "Ground", "x": 0, "y": SKYLINE_BASE,
                 "width": HERO_W, "height": HERO_H - SKYLINE_BASE, "fill": "$surface"},
                {"type": "frame", "key": "lockup", "name": "Lockup", "layout": "vertical", "align": "center",
                 "gap": 14, "fill": "none", "x": HERO_W / 2 - 400, "y": 96, "width": 800, "children": [
                     {"type": "icon", "key": "mark", "name": "Mark", "icon": "tree-evergreen", "width": 88,
                      "height": 88, "color": "$accent"},
                     {"type": "text", "key": "title", "name": "Title", "text": "Hollow Pines",
                      "font_family": DISPLAY_FONT, "font_size": 116, "font_weight": 600, "letter_spacing": -3,
                      "line_height": 1.0, "color": "$text", "text_align": "center"},
                     {"type": "text", "key": "tagline", "name": "Tagline", "text": "A lantern, a forest, the way home.",
                      "font_family": TEXT_FONT, "font_size": 26, "font_weight": 400, "color": "$text-2",
                      "text_align": "center"}]}]}


HERO_MS = 6000
HERO_STILLS_MS = [0, 700, 1400, 2100, 2800, 4000]
REVEAL = [
    {"op": "keys_set", "nodes": ["@glow"], "property": "opacity", "keys": [
        {"time_ms": 0, "value": 0, "easing": "ease_out"}, {"time_ms": 1400, "value": 1},
        {"time_ms": 3600, "value": 0.8, "easing": "ease_in_out"}, {"time_ms": 4800, "value": 1}]},
    {"op": "keys_set", "nodes": ["@glow"], "property": "scale", "keys": [
        {"time_ms": 0, "value": 0.55, "easing": [0.16, 1, 0.3, 1]}, {"time_ms": 1600, "value": 1}]},
    {"op": "keys_set", "nodes": ["@skyline"], "property": "trim_end", "keys": [
        {"time_ms": 200, "value": 0, "easing": "ease_in_out"}, {"time_ms": 2600, "value": 100}]},
    {"op": "keys_set", "nodes": ["@ground"], "property": "opacity", "keys": [
        {"time_ms": 1800, "value": 0, "easing": "ease_out"}, {"time_ms": 2800, "value": 1}]},
    {"op": "keys_set", "nodes": ["@mark"], "property": "scale", "keys": [
        {"time_ms": 900, "value": 0, "easing": "spring"}, {"time_ms": 1700, "value": 1}]},
    {"op": "keys_set", "nodes": ["@mark"], "property": "opacity", "keys": [
        {"time_ms": 900, "value": 0, "easing": "ease_out"}, {"time_ms": 1200, "value": 1}]},
    {"op": "keys_set", "nodes": ["@title"], "property": "y", "keys": [
        {"time_ms": 1400, "value": 28, "easing": [0.16, 1, 0.3, 1]}, {"time_ms": 2300, "value": 0}]},
    {"op": "keys_set", "nodes": ["@title"], "property": "opacity", "keys": [
        {"time_ms": 1400, "value": 0, "easing": "ease_out"}, {"time_ms": 2100, "value": 1}]},
    {"op": "keys_set", "nodes": ["@tagline"], "property": "y", "keys": [
        {"time_ms": 2100, "value": 14, "easing": "ease_out"}, {"time_ms": 2800, "value": 0}]},
    {"op": "keys_set", "nodes": ["@tagline"], "property": "opacity", "keys": [
        {"time_ms": 2100, "value": 0, "easing": "ease_out"}, {"time_ms": 2800, "value": 1}]},
]


HOME_INTRO = ("A small team gets its game ready for launch. Open a board to see Draft, Design and Motion "
              "working on the same project.")
HOME_GUIDE = (
    "## Start here\n"
    "1. **Mood board** (Draft): the pictures, clips, palette and fonts, and the launch plan.\n"
    "2. **Trailer story** (Draft): the trailer as branching scenes.\n"
    "3. **Website** (Design): the landing page at 1440 and 390, the press kit, and the hero animation in Motion.\n"
    "\nEverything here is invented, except the pictures: public-domain paintings and plates, credited on each card."
)


# ---------------------------------------------------------------------------------------------------------------
# The build
# ---------------------------------------------------------------------------------------------------------------

def box(left, top, width, height):
    """A card's centre and size from its top-left corner (the board takes centres)."""
    return {"pos": {"x": left + width / 2, "y": top + height / 2}, "size": {"x": width, "y": height}}


def bounds(items):
    """The box around `items` (board_read entries): min x, min y, max x, max y."""
    boxes = [(item["transform"]["pos"]["x"] - item["transform"]["size"]["x"] / 2,
              item["transform"]["pos"]["y"] - item["transform"]["size"]["y"] / 2,
              item["transform"]["pos"]["x"] + item["transform"]["size"]["x"] / 2,
              item["transform"]["pos"]["y"] + item["transform"]["size"]["y"] / 2) for item in items]
    return (min(b[0] for b in boxes), min(b[1] for b in boxes), max(b[2] for b in boxes), max(b[3] for b in boxes))


class Build:
    def __init__(self, session):
        self.s = session
        self.ids = {}
        self.people = {}
        self.colors = {}
        self.fonts = {}

    def call(self, tool, arguments):
        return self.s.call(tool, arguments)

    # -- project-wide: people, colours, fonts ------------------------------------------------------------------

    def project_setup(self, project):
        for key, name in PEOPLE.items():
            self.people[key] = self.call("people_add", {"name": name})["people"][0]
        for family, weights in ((DISPLAY_FONT, [400, 600]), (TEXT_FONT, [400, 600])):
            answer = self.call("project_font_embed", {"board": project, "family": family,
                                                      "styles": [{"weight": weight} for weight in weights]})
            self.fonts[family] = answer["fonts"][0]

    # -- Draft: the mood board -----------------------------------------------------------------------------------

    def mood_board(self, project):
        board = self.call("board_create", {"parent": project, "name": "Mood board"})["boards"][0]
        self.ids["mood"] = board
        self.call("board_update", {"board": board, "icon": {"type": "library", "name": "tree-evergreen"}})

        # The pictures, a wall per theme, in masonry columns. The walls are listed in the order that keeps the six
        # columns about as tall as each other (masonry drops each wall into the shortest column).
        items = []
        for wall in WALL_ORDER:
            title, keys, note = WALLS[wall]
            items.append({"key": f"wall/{wall}", "kind": {"Wall": {"title": title}}})
            items.append({"kind": {"Note": {"text": note}}, "wall": f"wall/{wall}"})
            for key in keys:
                image, caption = PICTURES[key]
                items.append({"key": key, "kind": {"FromImageBank": {"image": image}}, "wall": f"wall/{wall}",
                              "caption": caption})
        made = self.call("items_create", {"board": board, "items": items,
                                          "layout": {"shape": "masonry", "columns": 6, "gap": 32}})
        if made.get("skipped"):
            raise SystemExit(f"pictures skipped: {made['skipped']}")
        names = made["names"]
        self.ids.update({f"mood/{key}": value for key, value in names.items()})
        view = self.call("board_read", {"board": board})
        for item in view["items"]:
            if "Media" in item["kind"]:
                licence = item.get("origin", {}).get("license", "")
                if not licence.startswith(FREE_LICENCES):
                    raise SystemExit(f"{item['name']} came back as {licence!r}")
        self.assets = {key: next(i["kind"]["Media"]["asset"] for i in view["items"] if i["id"] == names[key])
                       for key in PICTURES}
        self.origins = {key: next(i.get("origin") for i in view["items"] if i["id"] == names[key])
                        for key in PICTURES}
        # The app sizes a picture card to its file's shape plus the caption row the first time it shows it, so the
        # walls would grow under the build's feet and over the walls below. Give every card that size now, the way
        # `image_crop` does when it is told the file's size (the tool reads it from the file's header).
        for key in PICTURES:
            self.call("image_crop", {"board": board, "item": names[key]})

        # Clips and GIFs made from the pictures, into the "In motion" wall, each credited to its source.
        self.motion_wall(board, names["wall/clips"], VIDEOS)
        self.motion_wall(board, names["wall/loops"], GIFS)
        # The two walls grew after the masonry ran: lay the walls out again so none sits on another.
        self.call("arrange_layout", {"board": board, "items": [names[f"wall/{wall}"] for wall in WALL_ORDER],
                                     "shape": "masonry", "columns": 6, "gap": 32, "order": "list"})

        # The header above the walls, and the right side: look and feel, then the plan.
        view = self.call("board_read", {"board": board})
        top_level = [item for item in view["items"] if item["parent"] is None]
        left, top, right, bottom = bounds(top_level)
        self.header(board, left, top)
        self.look_and_feel(board, right + 96, top)
        return board

    def motion_wall(self, board, wall, entries):
        made = []
        for name, source, maker, caption in entries:
            path = self.call("image_info", {"board": self.ids["mood"], "item": self.ids[f"mood/{source}"]})
            source_path = path["files"][0]["path"]
            out = MEDIA_DIR / (name + (".mp4" if maker in (make_video_push_in, make_video_pan,
                                                           make_video_drift_up) else ".gif"))
            maker(source_path, str(out))
            made.append((out, source, caption))
        answer = self.call("media_import", {"board": board, "wall": wall,
                                            "files": [{"path": str(out)} for out, _, _ in made]})
        if answer.get("skipped"):
            raise SystemExit(f"clips skipped: {answer['skipped']}")
        for item, (out, source, caption) in zip(answer["items"], made):
            origin = dict(self.origins[source])
            self.call("item_update", {"board": board, "item": item, "origin": origin, "caption": caption,
                                      "name": caption})
            self.call("image_crop", {"board": board, "item": item, "source_size": pixel_size(out)})

    def header(self, board, left, top):
        title_top = top - 200
        made = self.call("items_create", {"board": board, "items": [
            {"key": "title", "kind": {"Text": {"text": "Hollow Pines", "font_size": 88}},
             **box(left, title_top, 760, 112)},
            {"key": "subtitle", "kind": {"Text": {"text": "A cozy-spooky lantern adventure in a foggy pine forest. "
                                                          "What it looks, moves and feels like.", "font_size": 24}},
             **box(left + 4, title_top + 120, 1200, 36)},
        ]})
        self.call("item_style", {"board": board, "item": made["names"]["title"], "font_family": DISPLAY_FONT,
                                 "font_weight": 600})
        self.ids["mood/title"] = made["names"]["title"]

    def look_and_feel(self, board, left, top):
        swatch_w, swatch_h, gap = 160, 200, 16
        swatches = self.call("swatch_create", {"board": board, "colors": [{"hex": value, "name": name}
                                                                          for name, value in PALETTE],
                                               "at": {"x": left + swatch_w / 2, "y": top + swatch_h / 2},
                                               "is_in_palette": True})
        self.colors = dict(zip([name for name, _ in PALETTE], swatches["colors"]))
        palette_w = len(PALETTE) * swatch_w + (len(PALETTE) - 1) * gap
        y = top + swatch_h + 32
        font_w = (palette_w - 32) / 2
        people = self.people
        items = [
            {"key": "font_display", "kind": {"Font": {"font": self.fonts[DISPLAY_FONT],
                                                      "sample": "The lantern remembers the way home."}},
             **box(left, y, font_w, 200)},
            {"key": "font_text", "kind": {"Font": {"font": self.fonts[TEXT_FONT],
                                                   "sample": "Follow the moths. Mind the fog."}},
             **box(left + font_w + 32, y, font_w, 200)},
            {"key": "tone", "kind": {"Note": {"text": TONE_NOTE}}, **box(left, y + 232, font_w, 180)},
            {"key": "pillars", "kind": {"Note": {"text": PILLARS_NOTE}},
             **box(left + font_w + 32, y + 232, font_w, 180)},
        ]
        # The Pillars note's comment card stands to its right and is about 240 high, taller than the note: the plan
        # starts below the free wall that holds both (`finish_mood_board`).
        plan_top = y + 232 + 180 + 96 + 120
        items += [
            {"key": "kanban", "kind": {"Kanban": {"title": "Launch", "columns": [{"name": n} for n in KANBAN_COLUMNS],
                                                  "tickets": [{"column": column, "title": title,
                                                               "assignees": [people[who]], "due_date": due}
                                                              for column, title, who, due in KANBAN_TICKETS]}},
             **box(left, plan_top, palette_w, 300)},
            {"key": "todo", "kind": {"Todo": {"title": "Before the trailer", "tasks": [
                {"text": text, "assignees": [people[who]], "due_date": due, "is_done": done}
                for text, who, due, done in TODO_TASKS]}},
             **box(left, plan_top + 332, font_w, 236)},
            {"key": "team", "kind": {"Note": {"text": TEAM_NOTE}},
             **box(left + font_w + 32, plan_top + 332, font_w, 120)},
            {"key": "agent", "kind": {"Note": {"text": AGENT_NOTE}},
             **box(left + font_w + 32, plan_top + 332 + 152, font_w, 150)},
        ]
        made = self.call("items_create", {"board": board, "items": items})
        if made.get("skipped"):
            raise SystemExit(f"skipped: {made['skipped']}")
        self.ids.update({f"mood/{key}": value for key, value in made["names"].items()})
        self.call("item_style", {"board": board, "item": made["names"]["agent"], "fill": [250, 228, 184, 255]})
        self.ids["mood/swatches"] = swatches["items"]
        self.look_box = (left, top, palette_w)


    # -- Draft: the trailer story (Storyflow) ---------------------------------------------------------------------

    def trailer_story(self, project):
        board = self.call("board_create", {"parent": project, "name": "Trailer story"})["boards"][0]
        self.ids["story"] = board
        self.call("board_update", {"board": board, "icon": {"type": "library", "name": "film-strip"}})
        column_w, scene_w, picture_h, scene_h, row_h = 400, 280, 180, 112, 364
        top = 260
        items = [
            {"key": "title", "kind": {"Text": {"text": "Trailer story", "font_size": 64}},
             **box(0, 0, 640, 84)},
            {"key": "logline", "kind": {"Text": {"text": STORY_LOGLINE, "font_size": 22}},
             **box(4, 100, 1500, 64)},
        ]
        for act, (title, first, last) in enumerate(ACTS):
            width = (last - first) * column_w + scene_w
            items.append({"key": f"act{act}", "kind": {"Text": {"text": title, "font_size": 30}},
                          **box(first * column_w, top - 72, width, 44)})
        for key, (column, row, title, body, picture) in SCENES.items():
            left = column * column_w
            y = top + row * row_h
            items.append({"key": f"{key}-picture", "kind": {"Media": {"asset": self.assets[picture],
                                                                      "media": "Image"}},
                          "origin": self.origins[picture], **box(left, y, scene_w, picture_h)})
            items.append({"key": key, "kind": {"Scene": {"title": title, "body": body}},
                          **box(left, y + picture_h + 8, scene_w, scene_h)})
        links = [{"from": a, "to": b, "label": label} for a, b, label in CHOICES]
        made = self.call("items_create", {"board": board, "items": items, "links": links})
        if made.get("skipped"):
            raise SystemExit(f"story skipped: {made['skipped']}")
        names = made["names"]
        self.ids.update({f"story/{key}": value for key, value in names.items()})
        # Each picture shows the middle of its file in the card's 14:9 box (280 × 180). Without the crop the app
        # stretches the card to the file's own shape the first time it shows it, and a tall plate covers its row.
        for key in SCENES:
            self.call("image_crop", {"board": board, "item": names[f"{key}-picture"],
                                     "ratio": {"width": 14, "height": 9}})
        # Choices leave a scene on its right and enter the next on its left, in right angles, so no line crosses a
        # picture.
        # "Step off the path" leaves from below, so its line doesn't cut through "Keep to the light".
        for link, (start, end, _) in zip(made["links"], CHOICES):
            leaves = "bottom" if (start, end) == ("moths", "foxes") else "right"
            self.call("link_style", {"board": board, "link": link, "routing": "orthogonal", "from_anchor": leaves,
                                     "to_anchor": "left"})
        self.call("item_style", {"board": board, "item": names["title"], "font_family": DISPLAY_FONT,
                                 "font_weight": 600})
        for act in range(len(ACTS)):
            self.call("item_style", {"board": board, "item": names[f"act{act}"], "font_family": DISPLAY_FONT,
                                     "font_weight": 600})
        return board

    # -- Design: the website -------------------------------------------------------------------------------------

    def website(self, project):
        space = self.call("board_create", {"parent": project, "name": "Website", "kind": "Design"})["boards"][0]
        self.ids["web"] = space
        variables = [{"name": name, "collection": "palette", "value": value} for name, value in PRIMITIVES.items()]
        variables += [{"name": name, "collection": "theme", "values": {"light": f"${light}", "dark": f"${dark}"}}
                      for name, (light, dark) in SEMANTIC.items()]
        self.call("variables_set", {"board": space,
                                    "collections": [{"name": "palette", "modes": ["value"]},
                                                    {"name": "theme", "modes": ["light", "dark"]}],
                                    "variables": variables, "text_styles": TEXT_STYLES})
        made = self.call("design_apply", {"board": space, "ops": [
            {"op": "insert", "node": components_frame(self.assets)},
            {"op": "insert", "node": landing_desktop(self.assets)},
            {"op": "insert", "node": landing_phone(self.assets)}]})
        self.ids.update({f"web/{key}": value for key, value in made["names"].items()})
        self.call("design_page_rename", {"board": space, "name": "Landing"})
        self.call("frame_update", {"board": space, "item": made["names"]["desktop"], "is_cover": True})
        press = self.call("design_page_create", {"board": space, "name": "Press kit"})
        self.ids["web/press-page"] = press_page = press["boards"][0]
        kit = self.call("design_apply", {"board": press_page, "ops": [
            {"op": "component_link", "page": space, "node": made["names"]["button"], "key": "button"},
            {"op": "component_link", "page": space, "node": made["names"]["nav"], "key": "nav"},
            {"op": "insert", "node": press_kit(self.assets)}]})
        self.ids["web/press"] = kit["names"]["press"]
        for problem in made.get("problems", [])[:20] + kit.get("problems", [])[:20]:
            print("  design problem:", problem)
        return space

    def render_design(self, board, item, name, scale=1):
        path = RENDERS / f"{name}.png"
        RENDERS.mkdir(parents=True, exist_ok=True)
        answer = self.call("design_render", {"board": board, "items": [item], "scale": scale, "save_to": str(path)})
        print("render", path, answer.get("problem_count"), [p for p in answer.get("problems", [])][:8])
        return answer

    # -- Motion: the hero animation, sent to Draft -----------------------------------------------------------------

    def hero_animation(self):
        page = self.call("design_page_create", {"board": self.ids["web"], "name": "Hero animation"})["boards"][0]
        self.ids["hero-page"] = page
        made = self.call("design_apply", {"board": page, "ops": [{"op": "insert", "node": hero_frame()}]})
        names = made["names"]
        frame = self.call("design_read", {"board": page, "ids": [names["hero"]], "depth": 0})["nodes"][0]
        path = self.call("path_create", {"board": page, "name": "Skyline", "closed": False,
                                         "points": skyline_points(frame["x"], frame["y"])})
        skyline = path["items"][0]
        self.call("item_style", {"board": page, "item": skyline, "fill": [0, 0, 0, 0],
                                 "stroke": [232, 162, 58, 255], "stroke_width": 3})
        # Into the frame, just over the ground, under the lockup.
        self.call("design_move", {"board": page, "items": [skyline], "slot": {"in_front_of": names["ground"]}})
        ids = {**names, "skyline": skyline}

        def resolve(op):
            op = dict(op)
            op["nodes"] = [ids[node[1:]] if node.startswith("@") else node for node in op["nodes"]]
            return op

        ops = [{"op": "composition_create", "frame": names["hero"], "name": "Hero", "duration_ms": HERO_MS,
                "fps": 60, "repeat": "loop"}] + [resolve(op) for op in REVEAL]
        self.call("motion_apply", {"board": page, "ops": ops})
        self.call("composition_update", {"board": page, "composition": "Hero", "poster_ms": 4000})
        self.ids["hero"] = names["hero"]
        return page

    # -- Finishing the mood board: the Motion card, the free walls, the comments ------------------------------------

    def finish_mood_board(self):
        board = self.ids["mood"]
        left, top, palette_w = self.look_box
        sent = self.call("frame_send_to_draft", {"board": self.ids["hero-page"], "frame": self.ids["hero"],
                                                 "to": board})
        card = sent["item"]
        self.ids["mood/hero"] = card
        # Right of the palette, the composition's 16:9 at 480 wide.
        self.call("item_transform", {"board": board, "item": card,
                                     **box(left + palette_w + 32, top, 480, 270)})
        self.call("item_update", {"board": board, "item": card, "caption": "Hero animation, 6 s (Motion)"})
        names = {key: self.ids[f"mood/{key}"] for key in ("font_display", "font_text", "tone", "pillars", "kanban",
                                                          "todo", "team", "agent")}
        look = [*self.ids["mood/swatches"], card, names["font_display"], names["font_text"], names["tone"],
                names["pillars"]]
        plan = [names[key] for key in ("kanban", "todo", "team", "agent")]
        self.ids["mood/look"] = self.call("free_wall_create", {"board": board, "items": look,
                                                               "title": "Look and feel"})["items"][0]
        self.ids["mood/plan"] = self.call("free_wall_create", {"board": board, "items": plan,
                                                               "title": "Launch plan"})["items"][0]
        # The comment card on the Pillars note stands to its right, top-aligned with the note, and the app draws it
        # about 240 high (more than the note, which fits its text): the "Look and feel" wall holds it, so it doesn't
        # stick out over the plan below.
        view = self.call("board_read", {"board": board})
        pillars = next(item for item in view["items"] if item["id"] == names["pillars"])
        wall = next(item for item in view["items"] if item["id"] == self.ids["mood/look"])
        wall_left, wall_top, wall_right, wall_bottom = bounds([wall])
        card_bottom = bounds([pillars])[1] + COMMENT_CARD_OFFSET + COMMENT_CARD_HEIGHT + WALL_MARGIN
        if card_bottom > wall_bottom:
            self.call("item_transform", {"board": board, "item": self.ids["mood/look"],
                                         **box(wall_left, wall_top, wall_right - wall_left, card_bottom - wall_top)})

    def comments(self):
        mood, story, people = self.ids["mood"], self.ids["story"], self.people
        lantern = self.call("comment_start", {
            # On the picture's top-right corner, so the pin's badge doesn't cover the lantern itself.
            "board": mood, "item": self.ids["mood/lantern"], "presentation": "pin", "spot": {"x": 0.94, "y": 0.08},
            "text": "This is the reference for the player's lantern: the star cut-outs throw shapes on the fog. "
                    "@Mara should the model keep them?"})
        self.react(mood, lantern, people["mara"], "👍")
        self.react(mood, lantern, people["june"], "🕯️")
        pillars = self.call("comment_start", {
            "board": mood, "item": self.ids["mood/pillars"],
            "quote": {"text": "Moths, owls and old signs tell you where to go."},
            "text": "In the trailer story the owl wants a story “in return”, which reads as a threat next to the "
                    "tone note. Make the owl curious instead?"})
        self.react(mood, pillars, people["theo"], "👀")
        # A pin, not a card: a card would stand to the right of the scene, on the next column's ending.
        lost = self.call("comment_start", {
            "board": story, "item": self.ids["story/lost"], "presentation": "pin", "spot": {"x": 0.96, "y": 0.1},
            "text": "The only sad branch. Keep it, but end the shot on the lantern relit so it still feels warm."})
        self.react(story, lost, people["june"], "👍")
        self.call("comment_start", {
            "board": self.ids["hero-page"], "item": self.ids["hero"], "time": {"at_ms": 2100},
            "text": "The title lands at 2.1 s, as the last pine is drawn. This is the still for the store page."})

    def react(self, board, started, person, emoji):
        thread, message = started["items"][0], started["parts"][0]
        self.call("comment_react", {"board": board, "item": thread, "comment": message, "emoji": emoji,
                                    "person": person})

    # -- The project's own canvas: what opens first ----------------------------------------------------------------

    def project_home(self, project):
        view = self.call("board_read", {"board": project})
        cards = {item["name"]: item["id"] for item in view["items"]}
        self.call("project_update", {"project": project, "status": "in_progress", "cover": self.assets["lantern"],
                                     "description": "Sample project: an invented game's launch, from the mood "
                                                    "board to the website and its hero animation."})
        made = self.call("items_create", {"board": project, "items": [
            {"key": "title", "kind": {"Text": {"text": "Hollow Pines: launch kit", "font_size": 72}},
             **box(0, 0, 1100, 96)},
            {"key": "intro", "kind": {"Text": {"text": HOME_INTRO, "font_size": 22}}, **box(4, 112, 1200, 64)},
            {"key": "guide", "kind": {"Note": {"text": HOME_GUIDE}}, **box(0, 232, 400, 300)},
        ]})
        self.call("item_style", {"board": project, "item": made["names"]["title"], "font_family": DISPLAY_FONT,
                                 "font_weight": 600})
        left = 448
        for index, name in enumerate(("Mood board", "Trailer story", "Website")):
            self.call("item_transform", {"board": project, "item": cards[name],
                                         **box(left + index * 312, 232, 280, 300)})
        self.ids["home/cards"] = cards
        # The hero animation, large, under the cards: the first thing that moves when the project opens.
        sent = self.call("frame_send_to_draft", {"board": self.ids["hero-page"], "frame": self.ids["hero"],
                                                 "to": project})
        self.call("item_transform", {"board": project, "item": sent["item"], **box(0, 580, 1352, 760)})
        self.call("item_update", {"board": project, "item": sent["item"],
                                  "caption": "The hero animation (Website › Hero animation, in Motion)"})

    def credits(self):
        """The credit of every picture, clip and GIF on the mood board, as a Markdown table (docs/sample-project.md)."""
        view = self.call("board_read", {"board": self.ids["mood"]})
        rows = ["| Card | Title at the source | Author | Licence | Source |", "|:--|:--|:--|:--|:--|"]
        for item in view["items"]:
            if "Media" not in item["kind"]:
                continue
            origin = item.get("origin") or {}
            kind = item["kind"]["Media"].get("media", "Image")
            rows.append(f"| {item.get('caption') or ''} ({kind.lower()}) | {item['name']} | "
                        f"{origin.get('author') or 'not given'} | {origin.get('license', '')} | "
                        f"{origin.get('site', '')}: <{origin.get('url', '')}> |")
        (RENDERS / "credits.md").write_text("\n".join(rows) + "\n")
        print(f"credits: {len(rows) - 2} rows in {RENDERS / 'credits.md'}")

    def docs_renders(self):
        """The few pictures docs/sample-project.md shows, smaller than the working renders."""
        DOCS_RENDERS.mkdir(parents=True, exist_ok=True)
        for board, name in ((self.ids["project"], "project-home"), (self.ids["mood"], "mood-board"),
                            (self.ids["story"], "trailer-story")):
            before = len(self.s.images)
            self.call("board_render", {"board": board, "max_side": 1600, "format": "png"})
            (DOCS_RENDERS / f"{name}.png").write_bytes(base64.b64decode(self.s.images[before][1]))
        # The hero animation's instants in one picture (ImageMagick's `montage`, when it is installed).
        stills = [str(RENDERS / f"hero-{ms}ms.png") for ms in HERO_STILLS_MS]
        if shutil.which("montage"):
            run(["montage", *stills, "-tile", "3x", "-geometry", "640x360+6+6", "-background", "#2A2A2A",
                 str(DOCS_RENDERS / "hero-animation.png")])
        for board, item, name in ((self.ids["web"], self.ids["web/desktop"], "website-landing-1440"),
                                  (self.ids["web/press-page"], self.ids["web/press"], "website-press-kit")):
            self.call("design_render", {"board": board, "items": [item], "scale": 0.5,
                                        "save_to": str(DOCS_RENDERS / f"{name}.png")})

    def render_board(self, board, name, **extra):
        before = len(self.s.images)
        answer = self.call("board_render", {"board": board, "max_side": 1920, **extra})
        _, data, mime = self.s.images[before]
        RENDERS.mkdir(parents=True, exist_ok=True)
        path = RENDERS / (name + (".png" if "png" in mime else ".jpg"))
        path.write_bytes(base64.b64decode(data))
        print("render", path, {k: v for k, v in answer.items() if k not in ("pictures",)})
        return answer


def check_archive():
    """The archive is under the cap and imports again into an empty folder, with every board and file."""
    size = ARCHIVE.stat().st_size
    print(f"archive {ARCHIVE} {size / 1024 / 1024:.1f} MB")
    if size >= MAX_ARCHIVE_BYTES:
        raise SystemExit(f"the archive is {size} bytes, over the {MAX_ARCHIVE_BYTES} cap")
    with KiroSession(PROJECT_DIR + "-import", fresh=True, allow_stale=True) as session:
        imported = session.call("project_import", {"path": str(ARCHIVE)})
        tree = session.call("workspace_tree", {})["result"][0]
        boards = []
        stack = [tree]
        while stack:
            node = stack.pop()
            boards.append(node)
            stack.extend(node.get("children", []))
        missing = []
        for node in boards:
            if node["kind"] == "Design":
                check = session.call("design_check", {"board": node["id"]})
                print(f"  {node['name']}: design_check {check['problem_count']} problems")
            else:
                answer = session.call("board_render", {"board": node["id"], "max_side": 256})
                missing += answer.get("missing_images", [])
        # The landing page in the light mode too, on the imported copy (the shipped file stays dark).
        landing = next(node for node in boards if node["name"] == "Website")
        for frame in session.call("design_read", {"board": landing["id"], "depth": 0})["nodes"]:
            if frame["name"].startswith("Landing"):
                session.call("variables_mode_set", {"board": landing["id"], "item": frame["id"], "mode": "light"})
                width = frame["name"].split("· ")[-1]
                session.call("design_render", {"board": landing["id"], "items": [frame["id"]],
                                               "save_to": str(RENDERS / f"web-{width}-light.png")})
        files = len(os.listdir(PROJECT_DIR + "-import/assets"))
        print(f"imported {len(imported['boards'])} boards ({', '.join(n['name'] for n in boards)}), {files} files, "
              f"missing pictures: {missing}")
        if missing:
            raise SystemExit("the imported project misses pictures")
    shutil.rmtree(PROJECT_DIR + "-import", ignore_errors=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--allow-stale", action="store_true")
    parser.add_argument("--no-export", action="store_true")
    arguments = parser.parse_args()
    started = time.time()
    shutil.rmtree(MEDIA_DIR, ignore_errors=True)
    MEDIA_DIR.mkdir(parents=True)
    with KiroSession(PROJECT_DIR, fresh=True, allow_stale=arguments.allow_stale) as session:
        build = Build(session)
        project = session.call("project_create", {"name": "Hollow Pines: launch kit"})["boards"][0]
        build.ids["project"] = project
        build.project_setup(project)
        mood = build.mood_board(project)
        story = build.trailer_story(project)
        web = build.website(project)
        for key in ("components", "desktop", "phone"):
            build.render_design(web, build.ids[f"web/{key}"], f"web-{key}")
        build.render_design(build.ids["web/press-page"], build.ids["web/press"], "web-press")
        hero_page = build.hero_animation()
        build.finish_mood_board()
        build.comments()
        build.project_home(project)
        session.call("composition_frame_render", {"board": hero_page, "composition": "Hero",
                                                  "time_ms": HERO_STILLS_MS,
                                                  "save_to": str(RENDERS / "hero.png")})
        # Rendered once to check it plays (the file stays out of the project).
        exported = session.call("composition_export", {"board": hero_page, "composition": "Hero",
                                                       "formats": ["mp4"], "save_to": str(MEDIA_DIR)})
        print("hero export:", [(file["path"], file.get("notes")) for file in exported["files"]],
              exported.get("render_ms"), "ms")
        build.render_board(mood, "mood-board")
        build.render_board(story, "trailer-story")
        build.render_board(project, "project-home")
        build.credits()
        build.docs_renders()
        session.call("history_checkpoint", {})
        print(f"{len(session.calls)} calls")
        if not arguments.no_export:
            ARCHIVE.parent.mkdir(parents=True, exist_ok=True)
            session.call("project_export", {"project": project, "path": str(ARCHIVE)})
    if not arguments.no_export:
        check_archive()
    print(f"built in {time.time() - started:.0f} s")


if __name__ == "__main__":
    main()
