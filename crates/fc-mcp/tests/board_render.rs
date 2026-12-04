//! `board_render` and `image_view` over MCP (DR16.4.5, DR16.7): a Draft board with every kind of card is drawn from
//! the saved data and the project's files, and the picture is checked by its pixels and its numbers. Each test
//! builds its own project folder, so none depends on a running app.
//!
//! The server keeps the small pictures it makes, and that memory is shared by the tests of this file, so every test
//! that counts pictures makes images no other test makes (the file name of an asset is its content hash).


use crate::common::Session;
use image::{DynamicImage, GenericImageView, ImageFormat, Rgba, RgbaImage};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};

const CANVAS: [u8; 3] = [0xF5, 0xF5, 0xF5];

/// A tool call's whole reply (content blocks and structured content), which must be a success.
fn call(session: &mut Session, name: &str, args: Value) -> Value {
    let reply = session.rpc("tools/call", json!({ "name": name, "arguments": args }));
    assert_eq!(reply["result"]["isError"], false, "{name}: {reply}");
    reply["result"].clone()
}

/// `board_render` with `args` added to the board.
fn render(session: &mut Session, board: u64, args: Value) -> Value {
    let mut all = json!({ "board": board });
    all.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
    call(session, "board_render", all)
}

/// Decodes base64 text (standard alphabet).
fn unbase64(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let (mut bits, mut accumulated) = (0u32, 0u32);
    for byte in text.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        accumulated = (accumulated << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((accumulated >> bits) as u8);
            accumulated &= (1 << bits) - 1;
        }
    }
    out
}

/// The `index`th image block of a reply, decoded.
fn picture(reply: &Value, index: usize) -> DynamicImage {
    let block = &reply["content"][index];
    assert_eq!(block["type"], "image", "{block}");
    image::load_from_memory(&unbase64(block["data"].as_str().unwrap())).unwrap()
}

/// Whether the pixel is near `color` (each channel within `slack`).
fn is_near(pixel: Rgba<u8>, color: [u8; 3], slack: u8) -> bool {
    (0..3).all(|channel| pixel.0[channel].abs_diff(color[channel]) <= slack)
}

/// A flat picture of one colour with one pixel that tells it from every other test's, so its asset is its own.
fn flat(width: u32, height: u32, color: [u8; 3], seed: u32) -> RgbaImage {
    let mut picture = RgbaImage::from_pixel(width, height, Rgba([color[0], color[1], color[2], 255]));
    picture.put_pixel(0, 0, Rgba([(seed % 251) as u8, (seed / 251 % 251) as u8, 7, 255]));
    picture
}

fn save(folder: &Path, name: &str, image: &RgbaImage) -> PathBuf {
    let path = folder.join(name);
    image.save(&path).unwrap();
    path
}

/// A folder next to the project for files the test makes.
fn scratch(session: &Session) -> PathBuf {
    session.root().parent().unwrap().to_path_buf()
}

/// Imports files by path and returns the new cards, in order.
fn import(session: &mut Session, board: u64, files: &[PathBuf]) -> Vec<u64> {
    let list: Vec<Value> = files.iter().map(|path| json!({ "path": path })).collect();
    let imported = session.ok("media_import", json!({ "board": board, "files": list }));
    imported["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| id.as_u64().unwrap())
        .collect()
}

/// Creates `kind` with its centre at `centre` and the size given.
fn place(session: &mut Session, board: u64, kind: Value, centre: (f32, f32), size: (f32, f32)) -> u64 {
    let args = json!({
        "board": board, "kind": kind,
        "pos": { "x": centre.0, "y": centre.1 }, "size": { "x": size.0, "y": size.1 },
    });
    session.ok("item_create", args)["items"][0].as_u64().unwrap()
}

/// Moves and resizes an existing card, so its centre and size are known.
fn put(session: &mut Session, board: u64, item: u64, centre: (f32, f32), size: (f32, f32)) {
    let args = json!({
        "board": board, "item": item,
        "pos": { "x": centre.0, "y": centre.1 }, "size": { "x": size.0, "y": size.1 },
    });
    session.ok("item_transform", args);
}

/// A picture a render answered, with where it sits on the board.
struct Frame {
    picture: DynamicImage,
    origin: (f32, f32),
    scale: f32,
}

impl Frame {
    fn of(reply: &Value) -> Frame {
        let answer = &reply["structuredContent"];
        let origin = (
            answer["origin"]["x"].as_f64().unwrap() as f32,
            answer["origin"]["y"].as_f64().unwrap() as f32,
        );
        Frame {
            picture: picture(reply, 0),
            origin,
            scale: answer["scale"].as_f64().unwrap() as f32,
        }
    }

    /// The pixel at a world point.
    fn at(&self, world: (f32, f32)) -> Rgba<u8> {
        let x = ((world.0 - self.origin.0) * self.scale) as u32;
        let y = ((world.1 - self.origin.1) * self.scale) as u32;
        self.picture
            .get_pixel(x.min(self.picture.width() - 1), y.min(self.picture.height() - 1))
    }

    /// How many pixels in the box (its centre and size in world units) are not `color`, within `slack`.
    fn not_color(&self, centre: (f32, f32), size: (f32, f32), color: [u8; 3], slack: u8) -> usize {
        let columns = (size.0 * self.scale) as u32;
        let rows = (size.1 * self.scale) as u32;
        let mut count = 0;
        for row in 0..rows {
            for column in 0..columns {
                let world = (
                    centre.0 - size.0 / 2.0 + column as f32 / self.scale,
                    centre.1 - size.1 / 2.0 + row as f32 / self.scale,
                );
                if !is_near(self.at(world), color, slack) {
                    count += 1;
                }
            }
        }
        count
    }
}

// ------------------------------------------------------------------------------------------ board_render

#[test]
fn an_image_card_is_drawn_as_its_picture_and_the_answer_places_the_picture_on_the_board() {
    let mut session = Session::new();
    let board = session.project();
    let file = save(&scratch(&session), "red.png", &flat(120, 80, [200, 30, 30], 1));
    let image = import(&mut session, board, &[file])[0];
    put(&mut session, board, image, (100.0, 100.0), (240.0, 160.0));
    let reply = render(&mut session, board, json!({ "max_side": 800, "format": "png" }));
    let frame = Frame::of(&reply);
    assert!(
        is_near(frame.at((100.0, 100.0)), [200, 30, 30], 12),
        "the image's own colour: {:?}",
        frame.at((100.0, 100.0))
    );
    assert!(
        is_near(frame.at((-60.0, -60.0)), CANVAS, 3),
        "the canvas grey around it"
    );
    let answer = &reply["structuredContent"];
    assert_eq!(answer["drawn"], json!({ "Image": 1 }));
    assert_eq!(answer["pictures"]["shown"], 1);
    assert_eq!(answer["missing_images"], json!([]));
    let side = frame.picture.width().max(frame.picture.height());
    assert!(
        (400..=800).contains(&side),
        "the longest side is about the one asked for: {side}"
    );
    assert_eq!(reply["content"][0]["mimeType"], "image/png");
}

#[test]
fn a_board_with_pictures_comes_back_as_a_jpeg_unless_png_is_asked_for() {
    let mut session = Session::new();
    let board = session.project();
    let file = save(&scratch(&session), "blue.png", &flat(100, 100, [20, 40, 200], 2));
    import(&mut session, board, &[file]);
    let automatic = render(&mut session, board, json!({ "max_side": 300 }));
    assert_eq!(automatic["content"][0]["mimeType"], "image/jpeg");
    let png = render(&mut session, board, json!({ "max_side": 300, "format": "png" }));
    assert_eq!(png["content"][0]["mimeType"], "image/png");
    let words_only = session.project();
    session.create(words_only, json!({ "Note": { "text": "no pictures here" } }));
    let notes = render(&mut session, words_only, json!({ "max_side": 300 }));
    assert_eq!(
        notes["content"][0]["mimeType"], "image/png",
        "words are sharper as a PNG"
    );
}

#[test]
fn a_note_is_drawn_with_ink_on_a_white_card_sized_to_its_words() {
    let mut session = Session::new();
    let board = session.project();
    let note = place(
        &mut session,
        board,
        json!({ "Note": { "text": "# Fog\nA long, low fog over the moor at dusk, thick enough to lose a gate in." } }),
        (0.0, 0.0),
        (240.0, 30.0),
    );
    let reply = render(&mut session, board, json!({ "max_side": 900, "format": "png" }));
    let frame = Frame::of(&reply);
    let sized = session.item(board, note).transform.size.y;
    assert_eq!(sized, 30.0, "drawing a note changes nothing on the board");
    let answer = &reply["structuredContent"];
    let drawn_height = answer["height"].as_f64().unwrap() / f64::from(frame.scale) - 48.0;
    assert!(
        drawn_height > 60.0,
        "the card is as tall as its words need, not the 30 it was given: {drawn_height}"
    );
    assert!(
        is_near(frame.at((-116.0, 50.0)), [255, 255, 255], 2),
        "the card is white"
    );
    assert!(
        frame.not_color((0.0, 0.0), (200.0, 100.0), [255, 255, 255], 40) > 300,
        "and there is text on it"
    );
}

#[test]
fn a_gif_shows_its_first_frame() {
    let mut session = Session::new();
    let board = session.project();
    let path = scratch(&session).join("blink.gif");
    let file = std::fs::File::create(&path).unwrap();
    let mut encoder = image::codecs::gif::GifEncoder::new(file);
    for color in [[221, 40, 40, 255], [40, 40, 221, 255]] {
        let mut pixels = RgbaImage::from_pixel(64, 48, Rgba(color));
        pixels.put_pixel(0, 0, Rgba([3, 4, 5, 255]));
        let frame = image::Frame::from_parts(pixels, 0, 0, image::Delay::from_numer_denom_ms(100, 1));
        encoder.encode_frame(frame).unwrap();
    }
    drop(encoder);
    let gif = import(&mut session, board, &[path])[0];
    put(&mut session, board, gif, (0.0, 0.0), (200.0, 150.0));
    let reply = render(&mut session, board, json!({ "max_side": 600, "show_ids": false }));
    let frame = Frame::of(&reply);
    assert!(
        is_near(frame.at((0.0, 0.0)), [221, 40, 40], 14),
        "the first frame is red: {:?}",
        frame.at((0.0, 0.0))
    );
    assert_eq!(reply["structuredContent"]["drawn"], json!({ "GIF": 1 }));
}

/// A short test clip, or `None` when ffmpeg isn't installed (then the test returns without checking anything).
fn test_clip(folder: &Path, seed: u32) -> Option<PathBuf> {
    let path = folder.join(format!("clip{seed}.mp4"));
    let source = format!("testsrc=size=320x180:rate=10:duration=3,hue=h={seed}");
    let made = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", &source, "-pix_fmt", "yuv420p"])
        .arg(&path)
        .stdin(std::process::Stdio::null())
        .status()
        .ok()?;
    made.success().then_some(path)
}

#[test]
fn a_video_is_drawn_as_its_poster_frame_with_a_play_disc() {
    let mut session = Session::new();
    let board = session.project();
    let Some(clip) = test_clip(&scratch(&session), 11) else {
        return;
    };
    let video = import(&mut session, board, &[clip])[0];
    put(&mut session, board, video, (0.0, 0.0), (320.0, 180.0));
    let reply = render(&mut session, board, json!({ "max_side": 700, "format": "png" }));
    let frame = Frame::of(&reply);
    let dark = [0x27, 0x27, 0x2A];
    let not_dark = frame.not_color((0.0, 0.0), (300.0, 160.0), dark, 12);
    assert!(
        not_dark > 300 * 160 * 6 / 10,
        "a poster fills the card with the clip's colours, a placeholder would be dark"
    );
    assert_eq!(reply["structuredContent"]["drawn"], json!({ "Video": 1 }));
    assert_eq!(reply["structuredContent"]["pictures"]["made"], 1);
}

#[test]
fn a_region_draws_only_what_meets_it_and_the_answer_says_where_it_is() {
    let mut session = Session::new();
    let board = session.project();
    let scratch = scratch(&session);
    let red = import(
        &mut session,
        board,
        &[save(&scratch, "r.png", &flat(80, 80, [210, 20, 20], 3))],
    )[0];
    let blue = import(
        &mut session,
        board,
        &[save(&scratch, "b.png", &flat(80, 80, [20, 20, 210], 4))],
    )[0];
    put(&mut session, board, red, (100.0, 100.0), (160.0, 160.0));
    put(&mut session, board, blue, (2000.0, 100.0), (160.0, 160.0));
    let region = json!({ "x": 0.0, "y": 0.0, "width": 400.0, "height": 200.0 });
    let reply = render(
        &mut session,
        board,
        json!({ "region": region, "max_side": 800, "format": "png" }),
    );
    let frame = Frame::of(&reply);
    assert_eq!(reply["structuredContent"]["drawn"], json!({ "Image": 1 }));
    assert_eq!(frame.origin, (0.0, 0.0), "no margin round a region");
    assert_eq!(
        (frame.picture.width(), frame.picture.height()),
        (800, 400),
        "the region's shape, at the size asked for"
    );
    assert!(is_near(frame.at((100.0, 100.0)), [210, 20, 20], 12));
    assert!(
        is_near(frame.at((350.0, 150.0)), CANVAS, 3),
        "the rest of the region is canvas"
    );
    let empty = json!({ "x": 5000.0, "y": 5000.0, "width": 300.0, "height": 300.0 });
    let nothing = render(&mut session, board, json!({ "region": empty, "max_side": 200 }));
    assert_eq!(
        nothing["structuredContent"]["drawn"],
        json!({}),
        "a region of empty canvas is a picture of canvas"
    );
}

#[test]
fn named_items_are_drawn_alone_and_their_ids_can_be_written_on_them() {
    let mut session = Session::new();
    let board = session.project();
    let first = place(
        &mut session,
        board,
        json!({ "Note": { "text": "first" } }),
        (0.0, 0.0),
        (200.0, 60.0),
    );
    place(
        &mut session,
        board,
        json!({ "Note": { "text": "second" } }),
        (3000.0, 0.0),
        (200.0, 60.0),
    );
    let alone = render(
        &mut session,
        board,
        json!({ "items": [first], "max_side": 400, "show_ids": true, "format": "png" }),
    );
    assert_eq!(alone["structuredContent"]["drawn"], json!({ "Note": 1 }));
    let frame = Frame::of(&alone);
    assert!(
        frame.picture.height() > 100,
        "the picture fits the named card, not the 3000 units of board between the notes"
    );
    assert!(
        is_near(frame.at((-99.0, -17.0)), [0x27, 0x27, 0x2A], 8),
        "the id tag's dark pill is on the card's top-left corner"
    );
    let plain = render(
        &mut session,
        board,
        json!({ "items": [first], "max_side": 400, "format": "png" }),
    );
    assert!(
        is_near(Frame::of(&plain).at((-99.0, -17.0)), [255, 255, 255], 2),
        "and it is not there unless asked for"
    );
}

#[test]
fn a_design_space_is_drawn_too_and_the_answer_points_at_design_render() {
    let mut session = Session::new();
    let board = session.project();
    let space = session.ok(
        "board_create",
        json!({ "name": "Screens", "parent": board, "kind": "Design" }),
    )["boards"][0]
        .as_u64()
        .unwrap();
    place(
        &mut session,
        space,
        json!({ "Note": { "text": "inside a design space" } }),
        (0.0, 0.0),
        (200.0, 60.0),
    );
    let reply = render(&mut session, space, json!({ "max_side": 300 }));
    assert!(
        reply["structuredContent"]["note"]
            .as_str()
            .unwrap()
            .contains("design_render")
    );
}

#[test]
fn a_board_card_shows_the_name_of_the_board_it_opens() {
    let mut session = Session::new();
    let board = session.project();
    let child = session.ok("board_create", json!({ "name": "Cellar studies", "parent": board }));
    let card = child["items"][0].as_u64().unwrap();
    put(&mut session, board, card, (0.0, 0.0), (200.0, 150.0));
    let reply = render(&mut session, board, json!({ "max_side": 500, "format": "png" }));
    assert_eq!(reply["structuredContent"]["drawn"], json!({ "Board": 1 }));
    let frame = Frame::of(&reply);
    assert!(
        frame.not_color((0.0, 55.0), (180.0, 36.0), CANVAS, 30) > 150,
        "the name and its summary are written under the tile"
    );
}

#[test]
fn a_missing_or_broken_picture_is_a_grey_card_and_a_line_in_the_report_not_a_failed_call() {
    let mut session = Session::new();
    let board = session.project();
    let scratch = scratch(&session);
    let good = import(
        &mut session,
        board,
        &[save(&scratch, "ok.png", &flat(60, 60, [10, 160, 30], 5))],
    )[0];
    let fresh = place(
        &mut session,
        board,
        json!({ "Media": { "asset": "aaaaaaaa.png", "media": "Image" } }),
        (400.0, 0.0),
        (160.0, 120.0),
    );
    put(&mut session, board, good, (0.0, 0.0), (160.0, 120.0));
    // A file in the project's assets that is not a picture, as a truncated download would be.
    let assets = session.root().join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    std::fs::write(assets.join("broken0.png"), b"this is not a picture").unwrap();
    let broken = place(
        &mut session,
        board,
        json!({ "Media": { "asset": "broken0.png", "media": "Image" } }),
        (800.0, 0.0),
        (160.0, 120.0),
    );
    let reply = render(&mut session, board, json!({ "max_side": 600, "format": "png" }));
    let answer = &reply["structuredContent"];
    let missing = answer["missing_images"].as_array().unwrap();
    assert!(
        missing.contains(&json!(fresh)) && missing.contains(&json!(broken)),
        "both cards are listed: {answer}"
    );
    assert_eq!(
        answer["pictures"]["failed"].as_array().unwrap().len(),
        2,
        "with why: {answer}"
    );
    assert_eq!(answer["pictures"]["shown"], 1, "the good one is still drawn");
    let frame = Frame::of(&reply);
    assert!(is_near(frame.at((0.0, 0.0)), [10, 160, 30], 12));
    assert!(
        is_near(frame.at((400.0, 0.0)), [0xE4, 0xE4, 0xE7], 6),
        "the missing one is a grey box"
    );
    assert!(
        is_near(frame.at((800.0, 0.0)), [0xE4, 0xE4, 0xE7], 6),
        "and so is the broken one"
    );
}

#[test]
fn the_second_render_of_a_board_makes_no_new_pictures() {
    let mut session = Session::new();
    let board = session.project();
    let scratch = scratch(&session);
    let files: Vec<PathBuf> = (0..6)
        .map(|index| {
            save(
                &scratch,
                &format!("m{index}.png"),
                &flat(90, 60, [40, 90 + index as u8 * 20, 160], 100 + index),
            )
        })
        .collect();
    import(&mut session, board, &files);
    let first = render(&mut session, board, json!({ "max_side": 900 }));
    assert_eq!(
        (
            first["structuredContent"]["pictures"]["made"].as_u64(),
            first["structuredContent"]["pictures"]["shown"].as_u64()
        ),
        (Some(6), Some(6))
    );
    let again = render(&mut session, board, json!({ "max_side": 900 }));
    assert_eq!(again["structuredContent"]["pictures"]["made"], 0);
    assert_eq!(again["structuredContent"]["pictures"]["from_memory"], 6);
}

#[test]
fn bad_input_is_a_tool_error_not_a_crash() {
    let mut session = Session::new();
    let board = session.project();
    let args = |extra: Value| {
        let mut all = json!({ "board": board });
        all.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        all
    };
    assert!(
        session
            .fail("board_render", args(json!({})))
            .contains("nothing to draw")
    );
    place(
        &mut session,
        board,
        json!({ "Note": { "text": "x" } }),
        (0.0, 0.0),
        (100.0, 50.0),
    );
    assert!(
        session
            .fail("board_render", args(json!({ "max_side": 10 })))
            .contains("max_side")
    );
    assert!(
        session
            .fail("board_render", args(json!({ "max_side": 9000 })))
            .contains("max_side")
    );
    assert!(
        session
            .fail("board_render", args(json!({ "items": [12345] })))
            .contains("12345")
    );
    for region in [
        json!({ "x": 0.0, "y": 0.0, "width": 0.0, "height": 10.0 }),
        json!({ "x": 0.0, "y": 0.0, "width": -5.0, "height": 10.0 }),
        json!({ "x": 0.0, "y": 0.0, "width": 1.0e12, "height": 10.0 }),
        json!({ "x": 1.0e30, "y": 0.0, "width": 10.0, "height": 10.0 }),
    ] {
        assert!(
            session
                .fail("board_render", args(json!({ "region": region })))
                .contains("region"),
            "{region}"
        );
    }
    assert!(
        session
            .fail("board_render", json!({ "board": 987_654 }))
            .contains("987654")
    );
    assert!(
        session
            .fail("board_render", args(json!({ "format": "gif" })))
            .contains("gif"),
        "an unknown format is named"
    );
}

#[test]
fn a_board_with_every_kind_of_card_draws_each_where_it_is() {
    let mut session = Session::new();
    let board = session.project();
    let ids = showcase(&mut session, board);
    let reply = render(&mut session, board, json!({ "max_side": 1800, "format": "png" }));
    let answer = &reply["structuredContent"];
    let drawn = &answer["drawn"];
    for (kind, count) in [
        ("Note", 4),
        ("Text", 1),
        ("Wall", 1),
        ("Image", 4),
        ("GIF", 1),
        ("Web video", 1),
        ("File", 2),
        ("Audio", 1),
        ("To-do", 1),
        ("Table", 1),
        ("Kanban", 1),
        ("Swatch", 2),
        ("Font", 1),
        ("Comment", 1),
        ("Scene", 1),
        ("Board", 1),
        ("Rectangle", 1),
        ("Ellipse", 1),
        ("Drawing", 1),
        ("Free wall", 1),
        ("Image stack", 1),
        ("Page", 2),
        ("Link", 2),
        ("Map", 2),
    ] {
        assert_eq!(drawn[kind], count, "{kind}: {drawn}");
    }
    assert_eq!(answer["missing_images"], json!([]));
    let frame = Frame::of(&reply);
    // The swatch's colour block and the image's picture are where their cards are.
    assert!(
        is_near(frame.at((160.0, 1230.0)), [0x7C, 0x3A, 0xED], 4),
        "swatch: {:?}",
        frame.at((160.0, 1230.0))
    );
    assert!(
        frame.not_color((160.0, 400.0), (240.0, 150.0), CANVAS, 20) > 20_000,
        "the photo fills its card"
    );
    assert!(ids.len() > 25, "the board has a card of every kind");
}

// ---------------------------------------------------------------------------------------------- heavy board

/// A photo-like picture (smooth colour with texture) of `width` × `height` pixels, different for every `seed`.
fn photo(width: u32, height: u32, seed: u32) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| {
        let wave = ((x as f32 * 0.02 + seed as f32).sin() + (y as f32 * 0.03).cos()) * 0.25 + 0.5;
        let grain = ((x * 7 + y * 13 + seed * 31) % 17) as f32 / 17.0 * 0.08;
        let channel = |shift: f32| ((wave + grain + shift).clamp(0.0, 1.0) * 255.0) as u8;
        Rgba([channel(0.0), channel(seed as f32 * 0.013 % 0.5), channel(0.3), 255])
    })
}

fn save_jpeg(folder: &Path, name: &str, image: &RgbaImage) -> PathBuf {
    let path = folder.join(name);
    DynamicImage::ImageRgba8(image.clone())
        .to_rgb8()
        .save_with_format(&path, ImageFormat::Jpeg)
        .unwrap();
    path
}

#[test]
#[ignore = "load test (~60 s in a debug build): 120 photos and 300 notes; run it with --ignored"]
fn a_heavy_board_renders_and_its_second_render_comes_from_memory() {
    let mut session = Session::new();
    let board = session.project();
    let scratch = scratch(&session);
    let files: Vec<PathBuf> = (0..120)
        .map(|index| {
            let (width, height) = [(1600, 1200), (1200, 1600), (1400, 1400), (2000, 1000)][index as usize % 4];
            save_jpeg(
                &scratch,
                &format!("photo{index}.jpg"),
                &photo(width, height, 9_000 + index),
            )
        })
        .collect();
    import(&mut session, board, &files);
    let notes: Vec<Value> = (0..300)
        .map(|index| json!({ "kind": { "Note": { "text": format!("Reference {index}\n- fog\n- candles\n- a gate that never closes") } } }))
        .collect();
    session.ok("items_create", json!({ "board": board, "items": notes }));
    let started = std::time::Instant::now();
    let first = render(&mut session, board, json!({ "max_side": 2400 }));
    let first_time = started.elapsed();
    let started = std::time::Instant::now();
    let second = render(&mut session, board, json!({ "max_side": 2400 }));
    let second_time = started.elapsed();
    eprintln!(
        "heavy board: first render {first_time:?}, second {second_time:?}, {}",
        first["structuredContent"]["pictures"]
    );
    let pictures = &first["structuredContent"]["pictures"];
    assert_eq!(pictures["shown"], 120, "{pictures}");
    assert_eq!(pictures["failed"], json!([]));
    assert_eq!(pictures["pending"], 0);
    assert_eq!(first["structuredContent"]["drawn"]["Image"], 120);
    assert_eq!(first["structuredContent"]["drawn"]["Note"], 300);
    assert_eq!(
        second["structuredContent"]["pictures"]["made"], 0,
        "nothing is decoded twice"
    );
    assert_eq!(second["structuredContent"]["pictures"]["from_memory"], 120);
    assert!(first_time.as_secs() < 60, "the first render took {first_time:?}");
    assert!(second_time.as_secs() < 30, "the second render took {second_time:?}");
}

// --------------------------------------------------------------------------------------------- image_view

/// A JPEG whose EXIF orientation says "turn it 90° clockwise to show it" (6): its pixels are 40 wide and 20 tall,
/// left half red and right half blue, so shown upright it is 20 wide and 40 tall, red over blue.
fn sideways_jpeg(seed: u8) -> Vec<u8> {
    let picture = image::RgbImage::from_fn(40, 20, |x, y| {
        let base = if x < 20 { [230, 20, 20] } else { [20, 20, 230] };
        image::Rgb(if x == 0 && y == 0 { [seed, seed, seed] } else { base })
    });
    let mut jpeg = Vec::new();
    picture
        .write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 95))
        .unwrap();
    // APP1 "Exif" with one IFD entry: Orientation (0x0112), SHORT, 1 value, 6.
    let exif: Vec<u8> = [
        b"Exif\0\0".as_slice(),
        &[0x4D, 0x4D, 0x00, 0x2A, 0x00, 0x00, 0x00, 0x08],
        &[
            0x00, 0x01, 0x01, 0x12, 0x00, 0x03, 0x00, 0x00, 0x00, 0x01, 0x00, 0x06, 0x00, 0x00,
        ],
        &[0x00, 0x00, 0x00, 0x00],
    ]
    .concat();
    let length = (exif.len() + 2) as u16;
    let mut with_exif = jpeg[..2].to_vec();
    with_exif.extend([0xFF, 0xE1]);
    with_exif.extend(length.to_be_bytes());
    with_exif.extend(&exif);
    with_exif.extend(&jpeg[2..]);
    with_exif
}

#[test]
fn an_image_taken_sideways_is_viewed_upright() {
    let mut session = Session::new();
    let board = session.project();
    let path = scratch(&session).join("phone.jpg");
    std::fs::write(&path, sideways_jpeg(77)).unwrap();
    let card = import(&mut session, board, &[path])[0];
    let reply = call(&mut session, "image_view", json!({ "board": board, "item": card }));
    let seen = picture(&reply, 0);
    assert_eq!(
        (seen.width(), seen.height()),
        (20, 40),
        "turned upright: 20 wide and 40 tall"
    );
    assert!(
        is_near(seen.get_pixel(10, 5), [230, 20, 20], 30),
        "red on top: {:?}",
        seen.get_pixel(10, 5)
    );
    assert!(is_near(seen.get_pixel(10, 35), [20, 20, 230], 30), "blue below");
    assert_eq!(reply["structuredContent"]["files"][0]["shown_size"], json!([20, 40]));
}

#[test]
fn a_crop_zooms_into_part_of_a_picture() {
    let mut session = Session::new();
    let board = session.project();
    let mut halves = RgbaImage::from_fn(200, 100, |x, _| {
        if x < 100 {
            Rgba([230, 20, 20, 255])
        } else {
            Rgba([20, 20, 230, 255])
        }
    });
    halves.put_pixel(0, 0, Rgba([1, 2, 3, 255]));
    let file = save(&scratch(&session), "halves.png", &halves);
    let card = import(&mut session, board, &[file])[0];
    let whole = call(&mut session, "image_view", json!({ "board": board, "item": card }));
    assert_eq!(whole["structuredContent"]["files"][0]["shown_size"], json!([200, 100]));
    let crop = json!({ "x": 0.5, "y": 0.0, "width": 0.5, "height": 1.0 });
    let zoomed = call(
        &mut session,
        "image_view",
        json!({ "board": board, "item": card, "crop": crop }),
    );
    let seen = picture(&zoomed, 0);
    assert_eq!((seen.width(), seen.height()), (100, 100));
    assert!(
        is_near(seen.get_pixel(50, 50), [20, 20, 230], 10) && is_near(seen.get_pixel(2, 50), [20, 20, 230], 10),
        "only the blue half"
    );
    for bad in [
        json!({ "x": 0.8, "y": 0.0, "width": 0.5, "height": 1.0 }),
        json!({ "x": 0.0, "y": 0.0, "width": 0.0, "height": 1.0 }),
        json!({ "x": -0.5, "y": 0.0, "width": 0.5, "height": 1.0 }),
    ] {
        let error = session.fail("image_view", json!({ "board": board, "item": card, "crop": bad }));
        assert!(error.contains("crop"), "{error}");
    }
}

#[test]
fn a_large_picture_is_scaled_down_to_max_side_and_a_small_one_is_not_scaled_up() {
    let mut session = Session::new();
    let board = session.project();
    let scratch = scratch(&session);
    let cards = import(
        &mut session,
        board,
        &[
            save_jpeg(&scratch, "wide.jpg", &photo(1600, 800, 31_001)),
            save(&scratch, "tiny.png", &flat(30, 20, [9, 9, 9], 6)),
        ],
    );
    let wide = call(
        &mut session,
        "image_view",
        json!({ "board": board, "item": cards[0], "max_side": 400 }),
    );
    assert_eq!(wide["structuredContent"]["files"][0]["shown_size"], json!([400, 200]));
    assert_eq!(wide["structuredContent"]["files"][0]["source_size"], json!([1600, 800]));
    assert_eq!(wide["content"][0]["mimeType"], "image/jpeg");
    let tiny = call(
        &mut session,
        "image_view",
        json!({ "board": board, "item": cards[1], "max_side": 400 }),
    );
    assert_eq!(tiny["structuredContent"]["files"][0]["shown_size"], json!([30, 20]));
}

#[test]
fn a_video_is_viewed_as_a_frame_and_a_stack_as_each_of_its_images() {
    let mut session = Session::new();
    let board = session.project();
    let scratch = scratch(&session);
    if let Some(clip) = test_clip(&scratch, 23) {
        let video = import(&mut session, board, &[clip])[0];
        let poster = call(
            &mut session,
            "image_view",
            json!({ "board": board, "item": video, "max_side": 160 }),
        );
        let seen = picture(&poster, 0);
        assert_eq!(
            (seen.width(), seen.height()),
            (160, 90),
            "the clip's own shape, scaled to 160 wide"
        );
        let later = call(
            &mut session,
            "image_view",
            json!({ "board": board, "item": video, "at_ms": 2500 }),
        );
        assert_eq!(later["content"][0]["type"], "image");
        assert!(
            session
                .fail("image_view", json!({ "board": board, "item": video, "at_ms": 900_000 }))
                .contains("no frame")
        );
    }
    let images = import(
        &mut session,
        board,
        &[
            save(&scratch, "s1.png", &flat(50, 50, [250, 0, 0], 7)),
            save(&scratch, "s2.png", &flat(50, 50, [0, 250, 0], 8)),
        ],
    );
    let stack = session.ok("image_stack_create", json!({ "board": board, "items": images }))["items"][0]
        .as_u64()
        .unwrap();
    let viewed = call(&mut session, "image_view", json!({ "board": board, "item": stack }));
    assert_eq!(
        viewed["content"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|block| block["type"] == "image")
            .count(),
        2
    );
    let note = session.create(board, json!({ "Note": { "text": "not an image" } }));
    assert!(
        session
            .fail("image_view", json!({ "board": board, "item": note }))
            .contains("not an image or a video")
    );
}

// ------------------------------------------------------------------------------------------------- showcase

/// A two-frame GIF: red, then blue.
fn two_frame_gif(path: &Path) {
    let file = std::fs::File::create(path).unwrap();
    let mut encoder = image::codecs::gif::GifEncoder::new(file);
    for color in [[220, 40, 40, 255], [40, 40, 220, 255]] {
        let mut pixels = RgbaImage::from_pixel(64, 48, Rgba(color));
        pixels.put_pixel(0, 0, Rgba([9, 8, 7, 255]));
        let frame = image::Frame::from_parts(pixels, 0, 0, image::Delay::from_numer_denom_ms(100, 1));
        encoder.encode_frame(frame).unwrap();
    }
}

/// A board with one of nearly every kind of card, each at a known place. Returns the ids by name.
fn showcase(session: &mut Session, board: u64) -> BTreeMap<&'static str, u64> {
    let folder = scratch(session);
    let mut ids = BTreeMap::new();
    let violet = session.ok(
        "project_color_create",
        json!({ "project": board, "hex": "#7C3AED", "name": "Ghost violet" }),
    )["colors"][0]
        .clone();
    let moss = session.ok(
        "project_color_create",
        json!({ "project": board, "hex": "#16A34A", "name": "Moss" }),
    )["colors"][0]
        .clone();
    let font = session.ok(
        "project_font_create",
        json!({ "project": board, "family": "Inter", "weights": [400, 700] }),
    )["fonts"][0]
        .clone();
    let note_text = "# Hollow House\nA **fog-heavy** moor at dusk.\n- candles in every window\n- a gate that never closes\n- [x] scout the moor\n- [ ] book the owls";
    ids.insert(
        "note",
        place(
            session,
            board,
            json!({ "Note": { "text": note_text } }),
            (160.0, 120.0),
            (260.0, 200.0),
        ),
    );
    ids.insert(
        "short_note",
        place(
            session,
            board,
            json!({ "Note": { "text": "Cold light, warm windows." } }),
            (480.0, 80.0),
            (220.0, 60.0),
        ),
    );
    ids.insert(
        "label",
        place(
            session,
            board,
            json!({ "Text": { "text": "MOOD: HOLLOW HOUSE", "font_size": 28.0 } }),
            (800.0, 60.0),
            (420.0, 40.0),
        ),
    );
    let wall = place(
        session,
        board,
        json!({ "Wall": { "title": "Locations" } }),
        (1160.0, 180.0),
        (288.0, 300.0),
    );
    ids.insert("wall", wall);
    for text in ["The manor hall", "The cellar stair"] {
        session.ok(
            "item_create",
            json!({ "board": board, "kind": { "Note": { "text": text } }, "wall": wall }),
        );
    }
    let gif = folder.join("blink.gif");
    two_frame_gif(&gif);
    let imported = import(
        session,
        board,
        &[
            save_jpeg(&folder, "photo.jpg", &photo(300, 200, 40_001)),
            save_jpeg(&folder, "portrait.jpg", &photo(150, 220, 40_002)),
            gif,
        ],
    );
    put(session, board, imported[0], (160.0, 400.0), (260.0, 173.0));
    put(session, board, imported[1], (440.0, 400.0), (140.0, 205.0));
    put(session, board, imported[2], (640.0, 400.0), (160.0, 120.0));
    ids.insert("image", imported[0]);
    ids.insert("portrait", imported[1]);
    ids.insert("gif", imported[2]);
    let link = json!({ "Bookmark": { "url": "https://example.com/fog-photography", "title": "Fog photography for beginners", "description": "How to expose for mist, why it turns blue and what to do about it.", "domain": "example.com", "shows_image": false } });
    ids.insert("link", place(session, board, link, (160.0, 700.0), (280.0, 150.0)));
    let youtube =
        json!({ "Bookmark": { "url": "https://www.youtube.com/watch?v=aqz-KE-bpKQ", "title": "Big Buck Bunny" } });
    ids.insert(
        "web_video",
        place(session, board, youtube, (480.0, 700.0), (280.0, 200.0)),
    );
    let map = json!({ "Map": { "name": "Hollow House", "address": "1 Hill Road, Whitby", "location": { "latitude": 54.4858, "longitude": -0.6206 } } });
    ids.insert("map", place(session, board, map, (800.0, 700.0), (260.0, 180.0)));
    let pdf = json!({ "File": { "asset": "aaaa.pdf", "file_name": "Shooting script.pdf", "size_bytes": 2_400_000 } });
    ids.insert("file", place(session, board, pdf, (1120.0, 640.0), (240.0, 72.0)));
    let howl = json!({ "Audio": { "url": "https://example.com/howl.mp3", "title": "Howl at the gate" } });
    ids.insert("audio", place(session, board, howl, (1120.0, 740.0), (260.0, 96.0)));
    let todo = json!({ "Todo": { "title": "Props", "tasks": [
        { "text": "Candles, forty", "is_done": true }, { "text": "Rust the gate", "due_date": "2026-12-03" },
        { "text": "Borrow a crow", "indent": 1 }, { "text": "Fog machine" }, { "text": "Black umbrellas" } ] } });
    ids.insert("todo", place(session, board, todo, (160.0, 1000.0), (260.0, 220.0)));
    let table = json!({ "Table": { "title": "Shots", "columns": [{ "name": "Shot" }, { "name": "Lens" }, { "name": "Light" }],
        "rows": [{ "cells": { "0": "Gate, wide", "1": "24 mm", "2": "dusk" } }, { "cells": { "0": "Window", "1": "85 mm", "2": "candle" } }] } });
    ids.insert("table", place(session, board, table, (540.0, 1000.0), (440.0, 180.0)));
    let kanban = json!({ "Kanban": { "title": "Shoot plan", "columns": [{ "name": "To do" }, { "name": "Doing" }, { "name": "Done" }],
        "tickets": [{ "column": 0, "title": "Cast the caretaker" }, { "column": 0, "title": "Scout the cellar" }, { "column": 1, "title": "Build the gate" }] } });
    ids.insert(
        "kanban",
        place(session, board, kanban, (1060.0, 1000.0), (480.0, 240.0)),
    );
    ids.insert(
        "swatch",
        place(
            session,
            board,
            json!({ "Swatch": { "color": violet } }),
            (160.0, 1260.0),
            (140.0, 180.0),
        ),
    );
    ids.insert(
        "chip",
        place(
            session,
            board,
            json!({ "Swatch": { "color": moss, "style": "chip" } }),
            (360.0, 1200.0),
            (170.0, 48.0),
        ),
    );
    ids.insert(
        "font",
        place(
            session,
            board,
            json!({ "Font": { "font": font, "sample": "Boo at the gate" } }),
            (620.0, 1260.0),
            (300.0, 180.0),
        ),
    );
    let comment = json!({ "Comment": { "messages": [{ "text": "Too bright for dusk?" }, { "text": "Pull the candles back." }] } });
    ids.insert(
        "comment",
        place(session, board, comment, (940.0, 1260.0), (260.0, 150.0)),
    );
    let page = json!({ "Page": { "title": "Act I", "content": "The caretaker opens the gate at dusk.\nNobody has seen the cellar since." } });
    ids.insert("page", place(session, board, page, (1240.0, 1260.0), (240.0, 150.0)));
    let scene = json!({ "Scene": { "title": "Arrival", "body": "Headlights in the fog." } });
    ids.insert("scene", place(session, board, scene, (160.0, 1500.0), (240.0, 120.0)));
    let child = session.ok("board_create", json!({ "name": "Cellar studies", "parent": board }));
    let card = child["items"][0].as_u64().unwrap();
    put(session, board, card, (480.0, 1500.0), (200.0, 150.0));
    ids.insert("board", card);
    ids.insert(
        "rect",
        place(
            session,
            board,
            json!({ "Rect": { "radius": 12.0 } }),
            (720.0, 1500.0),
            (120.0, 90.0),
        ),
    );
    ids.insert(
        "ellipse",
        place(
            session,
            board,
            json!({ "Ellipse": null }),
            (880.0, 1500.0),
            (100.0, 100.0),
        ),
    );
    let drawing = json!({ "Drawing": { "strokes": [{ "points": [{ "x": -40, "y": 20 }, { "x": -10, "y": -20 }, { "x": 20, "y": 20 }, { "x": 40, "y": -20 }], "color": [30, 30, 30, 255], "width": 4 }] } });
    ids.insert(
        "drawing",
        place(session, board, drawing, (1040.0, 1500.0), (100.0, 60.0)),
    );
    ids.insert(
        "free_wall",
        place(
            session,
            board,
            json!({ "FreeWall": { "title": "Night shots" } }),
            (1280.0, 1500.0),
            (240.0, 140.0),
        ),
    );
    session.ok(
        "link_create",
        json!({ "board": board, "from": ids["note"], "to": ids["short_note"], "label": "mood" }),
    );
    let covers = import(
        session,
        board,
        &[
            save_jpeg(&folder, "cover.jpg", &photo(320, 200, 40_003)),
            save_jpeg(&folder, "cover2.jpg", &photo(320, 200, 40_004)),
            save_jpeg(&folder, "stack1.jpg", &photo(300, 200, 40_005)),
            save_jpeg(&folder, "stack2.jpg", &photo(300, 200, 40_006)),
        ],
    );
    let cover_asset = asset_of(session, board, covers[0]);
    let map_asset = asset_of(session, board, covers[1]);
    put(session, board, covers[0], (1500.0, 1700.0), (100.0, 60.0));
    put(session, board, covers[1], (1620.0, 1700.0), (100.0, 60.0));
    let stack = session.ok(
        "image_stack_create",
        json!({ "board": board, "items": [covers[2], covers[3]] }),
    );
    let stack_card = stack["items"][0].as_u64().unwrap();
    put(session, board, stack_card, (160.0, 1800.0), (240.0, 170.0));
    ids.insert("stack", stack_card);
    let page =
        json!({ "Page": { "title": "Act II", "content": "Fog rolls in. The gate stays open.", "cover": cover_asset } });
    ids.insert(
        "page_cover",
        place(session, board, page, (480.0, 1800.0), (240.0, 200.0)),
    );
    let link = json!({ "Bookmark": { "url": "https://example.com/hollow", "title": "A hollow house in Whitby", "description": "A photo essay.", "domain": "example.com", "image": cover_asset } });
    ids.insert(
        "link_image",
        place(session, board, link, (800.0, 1800.0), (280.0, 230.0)),
    );
    let map = json!({ "Map": { "name": "Whitby Abbey", "address": "East Cliff", "view": map_asset } });
    ids.insert("map_view", place(session, board, map, (1120.0, 1800.0), (260.0, 190.0)));
    let tall_pdf = json!({ "File": { "asset": "bbbb.pdf", "file_name": "Treatment.pdf", "size_bytes": 5_100_000 } });
    ids.insert(
        "pdf_tall",
        place(session, board, tall_pdf, (1440.0, 1900.0), (200.0, 300.0)),
    );
    ids
}

/// The asset id of an image card.
fn asset_of(session: &Session, board: u64, item: u64) -> String {
    match session.item(board, item).kind {
        fc_core::ItemKind::Media { asset, .. } => asset,
        other => panic!("not a media card: {other:?}"),
    }
}

#[test]
#[ignore = "times the target load of one board: 110 images, 25 videos, 40 GIFs and 300 notes"]
fn time_the_target_load() {
    let mut session = Session::new();
    let board = session.project();
    let scratch = scratch(&session);
    let images: Vec<PathBuf> = (0..110u32)
        .map(|index| {
            save_jpeg(
                &scratch,
                &format!("load{index}.jpg"),
                &photo(1800, 1200, 50_000 + index),
            )
        })
        .collect();
    import(&mut session, board, &images);
    let mut gifs = Vec::new();
    for index in 0..40u32 {
        let path = scratch.join(format!("load{index}.gif"));
        let mut encoder = image::codecs::gif::GifEncoder::new(std::fs::File::create(&path).unwrap());
        for frame in 0..6 {
            let pixels = photo(320, 240, 60_000 + index * 10 + frame);
            encoder
                .encode_frame(image::Frame::from_parts(
                    pixels,
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(100, 1),
                ))
                .unwrap();
        }
        drop(encoder);
        gifs.push(path);
    }
    import(&mut session, board, &gifs);
    let clips: Vec<PathBuf> = (0..25u32)
        .filter_map(|index| test_clip(&scratch, 100 + index))
        .collect();
    import(&mut session, board, &clips);
    let notes: Vec<Value> = (0..300)
        .map(|index| json!({ "kind": { "Note": { "text": format!("Reference {index}\n- fog\n- candles\n- a gate that never closes") } } }))
        .collect();
    session.ok("items_create", json!({ "board": board, "items": notes }));
    for max_side in [1600, 4000] {
        let started = std::time::Instant::now();
        let first = render(&mut session, board, json!({ "max_side": max_side }));
        let first_time = started.elapsed();
        let started = std::time::Instant::now();
        let second = render(&mut session, board, json!({ "max_side": max_side }));
        eprintln!(
            "target load at {max_side} px: first {first_time:?}, second {:?}; {} drawn; {}",
            started.elapsed(),
            first["structuredContent"]["drawn"],
            second["structuredContent"]["pictures"]
        );
        eprintln!("  first call: {}", first["structuredContent"]["pictures"]);
    }
}

#[test]
#[ignore = "prints the showcase picture for a person to look at"]
fn dump_the_showcase_picture() {
    let mut session = Session::new();
    let board = session.project();
    showcase(&mut session, board);
    let reply = render(&mut session, board, json!({ "max_side": 1800, "show_ids": true }));
    let listing = session.rpc("tools/list", json!({}));
    for tool in listing["result"]["tools"].as_array().unwrap() {
        if ["board_render", "image_view"].contains(&tool["name"].as_str().unwrap()) {
            println!("TOOL {} :: {}", tool["name"], tool["description"]);
        }
    }
    println!("ANSWER {}", reply["structuredContent"]);
    println!(
        "PICTURE_BEGIN {} PICTURE_END",
        reply["content"][0]["data"].as_str().unwrap()
    );
    let _ = Cursor::new(Vec::<u8>::new());
}
