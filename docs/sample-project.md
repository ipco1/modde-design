# The sample project: Hollow Pines, launch kit

The project every new user opens and the Kiroween demo video shows (brief: `docs/agents/sample-project.md`, track
S2). It ships as `crates/fc-app/assets/sample/hollow-pines.fcproject` (13.4 MB, 31 media files and 4 font faces).

It is built from an empty folder by `scripts/sample/build_hollow_pines.py`, through `fc-mcp` only, the way an agent
user would build it (104 tool calls, about 15 s plus a 40 s check render of the animation). Run it again to get the
same project:

```bash
/home/longrun/.t3/projects/kiroween1/scripts/remote-cargo.sh --out target/remote-linux-s2 build -p fc-mcp
cp target/remote-linux-s2/fc-mcp /tmp/fc-mcp-s2
FC_MCP=/tmp/fc-mcp-s2 python3 scripts/sample/build_hollow_pines.py --allow-stale
```

`--allow-stale` is needed when the binary was built from an earlier commit than HEAD (committing the script itself
makes the binary one commit old). The script needs the internet (Openverse and the sites the pictures live on,
Google Fonts) and `ffmpeg`. It stops if a picture comes back with a licence that isn't CC0 or public domain, then
exports the archive, imports it into an empty folder and renders every board again to check that nothing is
missing. Working renders go to `target/sample/`, the ones below to `docs/sample/`.

## The story (invented)

*Hollow Pines* is an invented cozy-spooky game: Ada carries her grandmother's lantern through a foggy pine forest,
three nights, three ways home. A team of three invented people prepares its launch: **Mara Ilves** (art direction),
**Theo Brandt** (producer) and **June Okafor** (sound and trailer). Kiro is the agent that works beside them. There is
no studio name, logo or brand: the "logo" is the Phosphor `tree-evergreen` icon next to the name set in Fraunces.

## What is where

### The project's own canvas (opens first)

![Project home](sample/project-home.png)

The title, one line on what the project is, a **Start here** note that names the three boards and what each shows,
the three board cards (Mood board, Trailer story, Website), and the **hero animation** sent to Draft as a large
playing card under them. Project status: in progress; cover: the lantern picture.

### Draft · Mood board

![Mood board](sample/mood-board.png)

- Title and subtitle in Fraunces.
- Nine walls in six masonry columns: **Moonlight** (4 paintings), **Fog and pines** (3), **Lantern light** (4),
  **Bestiary** (4 natural history plates and drawings), **Loops** (4 GIFs), **Harvest and fungi** (4), **Moths** (3),
  **Camera moves** (3 videos), **Shelter** (2). Each wall starts with a note on what the pictures mean for the game.
- Free wall **Look and feel**: six swatches (Pine night, Moss, Fog, Bone, Lantern, Ember, also in every colour
  picker of the project), the **Hero** Motion preview card right of the palette, the Fraunces and Inter font cards,
  the **Tone** and **Three pillars** notes, and a comment card that quotes a line of the pillars.
- Free wall **Launch plan**: kanban **Launch** (Ideas / In progress / Review / Done, 8 tickets, each assigned to one of
  the three people with a due date between January and March 2027), to-do **Before the trailer** (5 tasks with
  assignees and dates, one done), the **Team** note and Kiro's **Assumptions** sticky (amber).
- A pin comment by Kiro on the lantern picture that mentions @Mara, with reactions from Mara and June.

### Draft · Trailer story

![Trailer story](sample/trailer-story.png)

Ten Storyflow scenes in five columns under three act headings (**Act I · The lantern**, **Act II · The forest**,
**Act III · Home**), each with its picture above it, joined by ten labelled choices with right-angle lines. Three
branches, three endings: *home by midnight* (the moths), *a winter at the cabin* (the foxes), *the forest keeps you*
(the owl refused). Kiro's comment sits on *Lost in the fog*.

### Design · Website

![Landing, 1440](sample/website-landing-1440.png)

Three pages, all from one set of variables (collections **palette**, one mode, and **theme**, light and dark, which
alias the palette; `accent-text` is a darker amber in light so amber words keep 4.5:1) and eleven text styles
(Fraunces for display, headings and the logo; Inter for body, labels and the overline).

- **Landing**: a **Components** frame (Button set: primary / secondary × default / hover, with a `label` property;
  Nav link set: default / hover; Feature card with `title` and `body` properties and its picture as an override),
  **Landing · 1440** (the cover; header, hero with the forest-edge painting, three Feature cards, trailer block,
  newsletter, footer) and **Landing · 390** (the same sections stacked). Every section is auto layout; every button,
  link and card is an instance. Both pages are in the dark mode; set a frame's mode to light and everything follows.
- **Press kit**: fact sheet, logo tiles on dark and on light, the mark alone, a 3 × 2 grid of key art, footer. Its
  buttons and links are instances of the Landing page's components (linked across pages).
- **Hero animation**: the Motion frame (below).

![Press kit](sample/website-press-kit.png)

### Motion · Hero (page Hero animation)

![Hero animation, six instants](sample/hero-animation.png)

A 1280 × 720 frame, a 6 s composition at 60 fps that loops: the lantern glow fades and grows in (custom ease
out), a **trim path** draws the pine skyline left to right (0.2–2.6 s, ease in-out), the mark pops in with a
spring, the title rises and fades in, the tagline follows, the ground fades in, and the glow breathes once at the
end. Poster at 4 s. A timed comment at 2.1 s marks the still for the store page. It was rendered once to MP4
(360 frames, 6.0 s, 37 s to render) and sent to Draft twice: next to the palette on the mood board, and large on
the project's canvas.

## Credits

Every picture comes from the app's image bank (Openverse), with its credit kept as the card's origin; the clips and
GIFs were made with ffmpeg from those pictures (slow camera moves, a flicker, a wing beat) and carry their source's
credit. "Author" is what the image bank gives; where it says "not given", the source page names the work but not
always its maker.

| Card | Title at the source | Author | Licence | Source |
|:--|:--|:--|:--|:--|
| Forest landscape in moonlight, 1861 (image) | Forest Landscape Moonlight (1861) Georg | rijksmuseum | CC0 1.0 | rawpixel: <https://www.rawpixel.com/image/13744815/forest-landscape-the-moonlight-1861-georg-eduard-otto-saal> |
| Edge of a forest in moonlight (image) | Edge forest moonlight Ladislav Mednyánszky | not given | CC0 1.0 | rawpixel: <https://www.rawpixel.com/image/12677847/edge-the-forest-the-moonlight-ladislav-mednyanszky> |
| Moonlit scene with a winding river (image) | Moonlit Scene Winding River Samuel | not given | CC0 1.0 | rawpixel: <https://www.rawpixel.com/image/9491431/moonlit-scene-with-winding-river> |
| Moonlit landscape (image) | Moonlit Landscape View New Amstel | thegetty | CC0 1.0 | rawpixel: <https://www.rawpixel.com/image/14259282/image-cloud-plant-person> |
| Misty forest (image) | Misty Forest | Dmitry Grey | CC0 1.0 | Flickr: <https://www.flickr.com/photos/160596378@N08/27631325777> |
| Birds over pines in the fog (image) | Flock birds torii gate pine | rijksmuseum | CC0 1.0 | rawpixel: <https://www.rawpixel.com/image/436644/free-illustration-image-pine-japan-japanese> |
| Winter landscape, 1888 (image) | Winter landscape (1888) Jan Daniel | rijksmuseum | CC0 1.0 | rawpixel: <https://www.rawpixel.com/image/16234601/image-paper-plant-wood> |
| A candle lantern (image) | Burning candle lantern night | not given | CC0 1.0 | rawpixel: <https://www.rawpixel.com/image/6039984/photo-image-light-public-domain-free> |
| Full moon (image) | Full Moon - Creative Commons by gnuckx | gnuckx | CC0 1.0 | Flickr: <https://www.flickr.com/photos/34409164@N06/4836489480> |
| Pumpkin field at dusk (image) | Pumpkin Harvest | Bonnie Moreland | CC0 1.0 | StockSnap: <https://stocksnap.io/photo/pumpkin-harvest-QPDN2DZ4GJ> |
| A fire under moonlit cliffs (image) | Ambush in the forest | not given | CC0 1.0 | rawpixel: <https://www.rawpixel.com/image/12677699/ambush-the-forest> |
| Barred owl, natural history plate (image) | n125_w1150 | BioDivLibrary | Public Domain Mark 1.0 | Biodiversity Heritage Library on Flickr: <https://www.flickr.com/photos/61021753@N02/5978295586> |
| Red foxes, natural history plate (image) | n156_w1150 | BioDivLibrary | Public Domain Mark 1.0 | Biodiversity Heritage Library on Flickr: <https://www.flickr.com/photos/61021753@N02/6358180131> |
| Bats, natural history plate (image) | n141_w1150 | BioDivLibrary | Public Domain Mark 1.0 | Biodiversity Heritage Library on Flickr: <https://www.flickr.com/photos/61021753@N02/6813076590> |
| A crow, ink and wash (image) | [A bird, possibly crow raven | libraryofcongress | CC0 1.0 | rawpixel: <https://www.rawpixel.com/image/7636954/image-art-vintage-leaves> |
| Pumpkin harvest (image) | Pumpkin Harvest | cogdogblog | CC0 1.0 | Flickr: <https://www.flickr.com/photos/37996646802@N01/262448204> |
| Mushroom plate (image) | n20_w1150 | BioDivLibrary | Public Domain Mark 1.0 | Biodiversity Heritage Library on Flickr: <https://www.flickr.com/photos/61021753@N02/6459658015> |
| Fly agaric plate (image) | n21_w1150 | BioDivLibrary | Public Domain Mark 1.0 | Biodiversity Heritage Library on Flickr: <https://www.flickr.com/photos/61021753@N02/6459621865> |
| Clustered mushrooms plate (image) | n51_w1150 | BioDivLibrary | Public Domain Mark 1.0 | Biodiversity Heritage Library on Flickr: <https://www.flickr.com/photos/61021753@N02/8619408566> |
| Atlas moth, Naturalist's Miscellany (image) | Atlas moth illustration Naturalist's Miscellany | bhl | CC0 1.0 | rawpixel: <https://www.rawpixel.com/image/386712/free-illustration-image-butterfly-moth-insects> |
| Moth, Naturalist's Miscellany (image) | Augusta Moth illustration Naturalist's Miscellany | bhl | CC0 1.0 | rawpixel: <https://www.rawpixel.com/image/386541/free-illustration-image-butterfly-moth-george-shaw> |
| Moth, engraving (image) | Moth illustration. Digitally enhanced our | not given | CC0 1.0 | rawpixel: <https://www.rawpixel.com/image/403550/free-illustration-image-butterflies-vintage-butterflies-antique-insects> |
| Cabin in the woods (image) | Cabin Woods | Spencer Selover | CC0 1.0 | StockSnap: <https://stocksnap.io/photo/cabin-woods-TTSKFGC6G1> |
| Cabin in the snow (image) | cabin woods winter snow roof | not given | CC0 1.0 | rawpixel: <https://www.rawpixel.com/image/3296963/free-photo-image-blizzard-building-cabin> |
| Moonlight, a slow push in (video, made from the 1861 painting) | | rijksmuseum | CC0 1.0 | rawpixel: <https://www.rawpixel.com/image/13744815/forest-landscape-the-moonlight-1861-georg-eduard-otto-saal> |
| Fog over the hill, a pan (video, made from *Misty Forest*) | | Dmitry Grey | CC0 1.0 | Flickr: <https://www.flickr.com/photos/160596378@N08/27631325777> |
| The field at dusk, a tilt (video, made from *Pumpkin Harvest*) | | Bonnie Moreland | CC0 1.0 | StockSnap: <https://stocksnap.io/photo/pumpkin-harvest-QPDN2DZ4GJ> |
| Lantern flicker (GIF, made from the candle lantern) | | not given | CC0 1.0 | rawpixel: <https://www.rawpixel.com/image/6039984/photo-image-light-public-domain-free> |
| Atlas moth, wings (GIF, made from the atlas moth) | | bhl | CC0 1.0 | rawpixel: <https://www.rawpixel.com/image/386712/free-illustration-image-butterfly-moth-insects> |
| The owl watches (GIF, made from the barred owl) | | BioDivLibrary | Public Domain Mark 1.0 | Biodiversity Heritage Library on Flickr: <https://www.flickr.com/photos/61021753@N02/5978295586> |
| Birds over the pines (GIF, made from the birds and pines) | | rijksmuseum | CC0 1.0 | rawpixel: <https://www.rawpixel.com/image/436644/free-illustration-image-pine-japan-japanese> |

The Design pages and the trailer story reuse these files (no other picture is in the project).

## Fonts and icons

- **Fraunces** (display, 400 and 600) and **Inter** (text, 400 and 600), both SIL Open Font License, from the
  Google Fonts catalogue. Both are copied into the project (`project_font_embed`), so they travel with the archive.
- Icons: Phosphor regular (`tree-evergreen`, `play`, `list`), the app's own set (MIT).

## What is invented

Everything except the pictures: the game, its title and logline, Ada, the three people and their roles, every note,
scene, choice, ticket, task, date (January to March 2027, launch on 18 March 2027), comment and reaction, the web
page copy, the fact sheet, the palette values (picked by eye from the paintings) and the hero animation. The press
kit's "Download everything (zip)" button and the newsletter form are pictures of a web page, not working features.

## Shot list for the video (under 3 minutes)

Times are a guide; each shot names the board and the action. Record at 1920 × 1080, dark theme, with the app full
screen and Kiro (T3 Code or the Kiro IDE) on the side for the agent shots.

| # | Time | Board | Action | What it says |
|--:|:--|:--|:--|:--|
| 1 | 0:00–0:12 | Project canvas | The app opens on *Hollow Pines: launch kit*; the hero animation plays on its card. | The problem: a creative project lives in five apps (boards, story, design, motion, chat with an agent). |
| 2 | 0:12–0:22 | Project canvas | Slow zoom over the Start here note and the three board cards. | Who it is for: a small team (three people and an agent) taking one idea from references to a website. |
| 3 | 0:22–0:50 | Mood board | Open it; pan across the walls; play *Moonlight, a slow push in*; the GIFs in *Loops* move; open the palette and font cards; hover the Launch kanban (people, dates); open the pin on the lantern. | The mood board is the centre: pictures, clips, GIFs, colours, fonts, tasks and comments on one canvas, every picture credited. |
| 4 | 0:50–1:15 | Mood board (or a new board "Sound") | In Kiro: "Make a Sound board for Hollow Pines with ambience references, a note per sound and a to-do". Cards appear live while Kiro calls `items_create`. | Every action in the app is an MCP tool; the agent builds next to you, live. |
| 5 | 1:15–1:25 | The same board | Ctrl+Z on the agent's turn (or Kiro's `history_undo`): the whole board goes in one step; redo brings it back. | The agent's turn is one undo step; nothing of yours is touched. |
| 6 | 1:25–1:40 | Trailer story | Follow *Follow the owl's call* → *Refuse* → *Ending: the forest keeps you*; show Kiro's comment on *Lost in the fog*. | Story: branching scenes with pictures, acts and labelled choices. |
| 7 | 1:40–2:05 | Website (Design) | Open the Website card: Landing · 1440 and 390 side by side; select a Feature card instance (properties, picture override); switch the Landing frame's mode to light and back. | Design: auto layout, components with variants, one set of variables for light and dark, the mood board's pictures. |
| 8 | 2:05–2:30 | Website › Hero animation (Motion) | Open in Motion; play; scrub to 2.1 s where the timed comment is; open the graph editor on the title's *y*; show the skyline's trim path keys. | Motion: an After Effects timeline on a Design frame, eased keys, trim paths, comments on a moment. |
| 9 | 2:30–2:45 | Website › Landing · 390 | Right-click the frame → Export as SVG; open the file in a browser. | Hand-off: the screen leaves as SVG (and code). See "Problems met" 9 about fonts in the SVG. |
| 10 | 2:45–2:55 | Mood board | Back on the mood board: the Hero card plays next to the palette. End card with the name, *Modde*. | Draft, Design and Motion are one project. |

## Problems met

This build was a real scenario run (fc-mcp `0.1.8+021a5e7dff`, an agent client named `kiro`). Most important
first. Nothing was worked around by editing files; where a tool couldn't do something, the build left it out.

1. **`project_import` drops every comment and doesn't bring the people.** The archive holds them (`workspace.json`
   in `hollow-pines.fcproject` has 4 `Comment` items and the people Mara Ilves, Theo Brandt, June Okafor), but after
   `project_import {"path": ".../hollow-pines.fcproject"}` into an empty folder, `comment_list` on the mood board
   answers `{"open_counts": {}, "threads": []}`, `board_read` lists no `Comment` item on any board, and `people` is
   `[{"id": 0, "name": "Me"}]`. Tickets and tasks keep their old person ids: in a workspace that already had
   `people_add {"name": "Zoe Existing"}` (id 2), every ticket of Mara's (`"assignees": [2]`) shows Zoe. The cause is
   in `fc-core/src/project_copy.rs`: `copy_board` removes comment cards (right for "Duplicate project", wrong for an
   archive) and `import_project` never maps `source.people`. Until S1 or the lead fixes it, the sample opens
   without its four comments and with dangling assignees. The archive itself is right, so it needs no rebuild.
2. **An instance without a width collapses to 1 px when its main's child fills it, and `design_check` doesn't see
   it.** `design_apply` inserting `{"type": "instance", "component": "@card", "overrides": {...}}` (main: 200 wide,
   a picture with `width: "fill"`) in a horizontal frame gave `"sizing": {"width": "hug"}, "width": 1.0`, the
   instance's `component.overridden` was `["layout"]`, and `design_check` answered `{"problem_count": 0}`. In a
   vertical frame the same instance came out 123 px wide instead of 300. An instance should start at its main's
   size. The build gives every Feature card instance `width: "fill"`.
3. **An `image` node stretches its picture to the box.** A 1024 × 648 painting in a 200 × 200 `image` node is
   squashed; the node has no fit. The build uses frames with an image fill (`"fills": [{"kind": {"type":
   "image", "asset": …, "fit": "fill"}}]`), which crop like CSS `cover`.
4. **`image_bank_search` has no licence filter.** The brief asked for `license=cc0,pdm`; the tool has only
   `commercial_use` and `orientation`. Pages 1–3 of "foggy pine forest", "lantern" and "jack o lantern" (180 results)
   held 2 CC0 and 1 public-domain pictures; the rest were CC BY, BY-NC and BY-NC-ND. The build searched about 40 queries
   that favour museums and plates ("forest moonlight painting", "moth illustration", "owl illustration"), kept CC0
   and Public Domain Mark results by reading each result's `license`, and pins the 24 ids it chose.
5. **A comment card anchored to an item lands over the next card and can't be moved.** `comment_start` with a
   `quote` on the Tone note put the card at (2644, 524), on top of the Three pillars note; `item_transform` with a
   new `pos` answered without error and the card stayed there. The build quotes the Three pillars note instead,
   whose right side is free.
6. **Comments can't be signed by a person of the people list.** `comment_start` and `comment_add` take no author:
   a message is the local user's ("Me") or the agent's. In a shipped sample "Me" becomes whoever opens it, so the
   people only appear as reactions (`comment_react` with `person`), and every thread is Kiro's.
7. **`board_render` can't show what the app shows on these boards.** No dark theme option (Draft boards were only
   looked at in light); a Motion preview card is an empty box titled "Design frame"; board cards are a generic
   stack, not their icon; pins aren't drawn; kanban tickets show no assignee or date, to-do tasks no assignee. The
   app was not opened (it would take over the owner's screen), so those parts and the dark theme of the Draft
   boards are **not verified**.
8. **A text item's default size ignores its words.** `items_create` with `{"Text": {"text": "Hollow Pines",
   "font_size": 80}}` and no `size` came back 60 × 30, so the next auto-placed item (a scene) was put over the
   title. The build gives every text a size.
9. **`export_svg` doesn't carry the project's fonts.** Landing · 390 exported to SVG (2.6 MB, nothing skipped) and
   drawn with `rsvg-convert` shows the Fraunces headings in a fallback sans, although Fraunces is in the project.
   For the video, install Fraunces first or show the SVG in the app.
10. **Masonry runs once.** `items_create` with `layout: masonry` laid the walls out while *Loops* and *Camera moves*
    were empty; `media_import` into them grew them over the walls below (the Loops wall covered Moths). The build
    calls `arrange_layout` again after the import.
11. **The image bank downloads originals at full size.** No size choice: the StockSnap pumpkin field is 829 KB, and
    the first CC0 "lantern night" result is a 22 647 × 1900 scroll from Wikimedia Commons. The build avoids
    Wikimedia originals; the project's 24 pictures weigh 7 MB.
12. **`swatch_palette_from_image` gives repeated CSS names and muddy values.** On the lantern photo:
    `Dark Slate Grey`, `Black`, `Dark Slate Grey`, `Saddle Brown`, `Peru`, `Wheat`. The build's palette is six named
    colours picked from the pictures by eye (`swatch_create`), which is also what the website's variables use.
13. **`design_check` flags a free composition.** The Hero frame (`layout: "none"`, a glow behind everything) has 4
    problems: Glow "partly clipped by frame", Ground and Skyline "overlaps sibling Glow", Lockup "overlaps sibling
    Skyline". Each is on purpose; a frame without auto layout could skip the overlap check.
14. **`board_read`'s `kinds` filter uses other names than its own answer.** `kinds: ["Media"]` returned no item,
    though each item's `kind` reads `{"Media": …}`; the filter wants `"Image"`.
15. **The image bank has no video or GIF.** The three clips and four GIFs were made with ffmpeg from the CC0
    pictures (allowed by the brief) and imported with `media_import`; their credit is set with `item_update
    origin`. A GIF imported this way is named after its file (`moth_flap.gif`) until renamed.

16. **The app resizes picture cards the first time it shows them, and the build didn't expect it.** A picture card
    gets its file's shape plus the 32-unit caption row (`canvas/cards/media.rs`, `aspect_fit`). `items_create` with a
    `caption` and `media_import` don't add the row, and a story picture drawn 280 × 180 was stretched to its file's
    shape. In the app every wall grew by 32 per captioned picture and ran under the wall below; tall plates covered
    their row. The build now calls `image_crop` on every picture (`source_size` from the file, `ratio` 14:9 on the
    story's pictures) and the app makes room when a wall grows on its own. Tests: `sample.rs` (stored sizes against
    the app's rule), `canvas/sample_layout_tests.rs` (the app lays out every Draft board headless).
17. **A comment card can't be moved off its item.** A card stands to the right of its item and is drawn about 228
    high, so on the trailer story it covered the next column. The build uses a pin there, and the Pillars card sits
    inside the taller "Look and feel" wall.

Not met: none of the brief's content was left out, but problem 1 means the comments and assignees don't reach the
user yet.
