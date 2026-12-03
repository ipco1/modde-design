//! Tests of the board picture: what each kind of card draws, what a plan keeps and asks for, and that outside text
//! and numbers can't break the markup.

use super::*;
use crate::author::Stamp;
use crate::ids::{ColorId, FontId};
use crate::link::Link;
use crate::project_info::{ProjectColor, ProjectFont};
use serde_json::json;

fn size(x: f32, y: f32) -> V2 {
    v2(x, y)
}

/// A card kind from the JSON an agent sends, prepared as `item_create` prepares it (part ids, a link's domain).
fn made(kind: serde_json::Value) -> ItemKind {
    let mut kind: ItemKind = serde_json::from_value(kind).unwrap();
    crate::kinds::prepare_new(&mut kind, &Stamp::default()).unwrap();
    kind
}

/// The board with `kinds` placed in a row, 400 units apart, each 240 × 160.
fn board_of(kinds: Vec<ItemKind>) -> (Document, Vec<Id>) {
    let mut doc = Document::default();
    let ids = kinds
        .into_iter()
        .enumerate()
        .map(|(index, kind)| doc.add_item(kind, v2(index as f32 * 400.0, 0.0), size(240.0, 160.0)))
        .collect();
    (doc, ids)
}

fn picture_of(doc: Document, facts: Facts) -> BoardPicture {
    let plan = BoardPlan::new(doc, facts, Options::default()).unwrap();
    plan.draw(&Pictures::default(), 1.0)
}

fn svg_of(kind: serde_json::Value) -> String {
    let (doc, _) = board_of(vec![made(kind)]);
    picture_of(doc, Facts::default()).svg
}

fn facts_with_a_violet_and_a_font() -> Facts {
    Facts {
        colors: vec![ProjectColor {
            id: ColorId(7),
            name: "Ghost violet".into(),
            value: crate::color::Color16::from_hex("#7C3AED").unwrap(),
            is_in_palette: true,
        }],
        fonts: vec![ProjectFont {
            id: FontId(3),
            family: "Lora".into(),
            source: crate::project_info::FontSource::System,
            weights: vec![400, 700],
            faces: Vec::new(),
        }],
        ..Facts::default()
    }
}

// ---------------------------------------------------------------------------------- cards and their words

#[test]
fn a_note_is_drawn_with_its_words_and_the_structure_of_its_text() {
    let svg = svg_of(
        json!({ "Note": { "text": "# Hollow House\nA fog on the moor\n- candles\n- [x] scout\n- [ ] owls\n1. gate\n> a quote\n---" } }),
    );
    for words in [
        "Hollow House",
        "A fog on the moor",
        "candles",
        "scout",
        "owls",
        "gate",
        "a quote",
    ] {
        assert!(svg.contains(words), "{words} is missing: {svg}");
    }
    assert!(svg.contains(r#"font-size="22""#), "the heading is bigger than the body");
    assert!(svg.contains("<ellipse"), "a bullet is a dot");
    assert!(svg.contains(">1.</text>"), "a numbered line carries its number");
    assert!(svg.contains("<line"), "a divider is a rule");
}

#[test]
fn a_note_takes_the_height_its_words_need_and_a_wall_stacks_again() {
    let mut doc = Document::default();
    let wall = doc.add_item(
        ItemKind::Wall { title: "Ideas".into() },
        v2(0.0, 0.0),
        size(288.0, 300.0),
    );
    let long = "one two three four five six seven eight nine ten ".repeat(8);
    let first = doc.add_item(ItemKind::Note { text: long }, v2(0.0, 0.0), size(264.0, 40.0));
    let second = doc.add_item(
        ItemKind::Note { text: "short".into() },
        v2(0.0, 100.0),
        size(264.0, 300.0),
    );
    for note in [first, second] {
        doc.item_mut(note).unwrap().parent = Some(wall);
    }
    crate::wall::layout(&mut doc);
    let stored_first = doc.item(first).unwrap().transform.size.y;
    let plan = BoardPlan::new(doc, Facts::default(), Options::default()).unwrap();
    let after_first = plan.doc.item(first).unwrap().transform;
    let after_second = plan.doc.item(second).unwrap().transform;
    assert!(
        after_first.size.y > stored_first,
        "a note with eight lines grows: {}",
        after_first.size.y
    );
    assert_eq!(
        after_second.size.y, 48.0,
        "a one-line note is the minimum height, not the 300 it was given"
    );
    assert!(
        after_second.aabb().min.y >= after_first.aabb().max.y,
        "the second card is under the first, not over it"
    );
}

#[test]
fn rich_text_rows_follow_the_apps_type_scale() {
    let style = rich::RichStyle::body(look::INK);
    let rows = rich::layout("# Big\nbody\n- item\n- [x] done\n1. one\n2. two", 200.0, &style);
    let by_text = |words: &str| rows.iter().find(|row| row.text == words).unwrap();
    assert_eq!((by_text("Big").size, by_text("Big").height), (22.0, 28.0));
    assert_eq!((by_text("body").size, by_text("body").height), (14.0, 20.0));
    assert_eq!(by_text("item").mark, rich::Mark::Bullet);
    assert_eq!(by_text("done").mark, rich::Mark::Check { is_checked: true });
    assert_eq!(by_text("two").mark, rich::Mark::Number(2), "a list counts on");
    assert!(
        by_text("item").left > by_text("body").left,
        "a list item's words sit right of its marker"
    );
    assert!(
        rows.windows(2).all(|pair| pair[1].top >= pair[0].bottom() - 0.01),
        "rows never overlap"
    );
}

#[test]
fn every_kind_of_card_has_a_look_with_its_own_words() {
    let facts = facts_with_a_violet_and_a_font();
    let (doc, _) = board_of(vec![
        made(json!({ "Scene": { "title": "Arrival", "body": "Headlights in the fog." } })),
        made(json!({ "Page": { "title": "Act I", "content": "The caretaker opens the gate." } })),
        made(
            json!({ "Bookmark": { "url": "https://example.com/fog", "title": "Fog photography", "description": "How to expose for mist.", "shows_image": false } }),
        ),
        made(json!({ "Map": { "name": "Hollow House", "address": "1 Hill Road" } })),
        made(json!({ "File": { "asset": "aaaa.pdf", "file_name": "Shooting script.pdf", "size_bytes": 2_400_000 } })),
        made(json!({ "Audio": { "url": "https://example.com/howl.mp3", "title": "Howl" } })),
        made(json!({ "Swatch": { "color": 7 } })),
        made(json!({ "Font": { "font": 3, "sample": "Boo at the gate" } })),
        made(
            json!({ "Todo": { "title": "Props", "tasks": [{ "text": "Candles", "is_done": true }, { "text": "Rust the gate", "due_date": "2026-12-03" }] } }),
        ),
        made(
            json!({ "Table": { "title": "Shots", "columns": [{ "name": "Shot" }, { "name": "Lens" }], "rows": [{ "cells": { "0": "Gate", "1": "24 mm" } }] } }),
        ),
        made(
            json!({ "Kanban": { "title": "Plan", "columns": [{ "name": "To do" }, { "name": "Done" }], "tickets": [{ "column": 0, "title": "Cast the caretaker" }] } }),
        ),
        made(json!({ "Comment": { "messages": [{ "text": "Too bright for dusk?" }] } })),
        made(
            json!({ "GuideStep": { "guide": 1, "guide_name": "Three acts", "number": 2, "front": { "title": "The turn", "subtitle": "What changes" } } }),
        ),
        made(json!({ "FreeWall": { "title": "Night shots" } })),
        made(json!({ "Zone": { "title": "Slide one" } })),
        made(json!({ "Text": { "text": "A label", "font_size": 20.0 } })),
    ]);
    let svg = picture_of(doc, facts).svg;
    let expected = [
        "Arrival",
        "Headlights",
        "Act I",
        "caretaker opens",
        "Fog photography",
        "How to expose",
        "example.com",
        "Hollow House",
        "1 Hill Road",
        "Shooting script.pdf",
        "PDF",
        "2.3 MB",
        "Howl",
        "Ghost violet",
        "#7C3AED",
        "Boo at the gate",
        "Lora",
        "Props",
        "1/2",
        "Candles",
        "Rust the gate",
        "Dec 3",
        "Shots",
        "Lens",
        "24 mm",
        "Plan",
        "To do",
        "caretaker",
        "Too bright",
        "You",
        "Three acts",
        "The turn",
        "Night shots",
        "Slide one",
        "A label",
    ];
    for words in expected {
        assert!(svg.contains(words), "`{words}` is missing from the picture");
    }
    assert!(
        svg.contains(r#"text-decoration="line-through""#),
        "a done task is struck through"
    );
    assert!(svg.contains(r#"font-family="Lora""#), "a font card is set in its font");
    assert!(svg.contains(r##"fill="#7C3AED""##), "a swatch is its colour");
}

#[test]
fn a_board_card_shows_its_boards_name_and_summary_and_a_missing_board_says_so() {
    let mut facts = Facts::default();
    facts.boards.insert(
        5,
        BoardFact {
            name: "Cellar studies".into(),
            kind: BoardKind::Board,
            summary: "3 cards".into(),
        },
    );
    facts.boards.insert(
        6,
        BoardFact {
            name: "Screens".into(),
            kind: BoardKind::Design,
            summary: "9 cards".into(),
        },
    );
    let (doc, _) = board_of(vec![
        ItemKind::BoardRef { board: 5 },
        ItemKind::BoardShortcut { board: 6 },
        ItemKind::BoardRef { board: 99 },
    ]);
    let svg = picture_of(doc, facts).svg;
    for words in [
        "Cellar studies",
        "3 cards",
        "Screens",
        "Open in Design",
        "Board not found",
    ] {
        assert!(svg.contains(words), "{words}");
    }
}

#[test]
fn a_wall_shows_its_title_and_how_many_cards_it_stacks() {
    let mut doc = Document::default();
    let wall = doc.add_item(
        ItemKind::Wall {
            title: "Locations".into(),
        },
        v2(0.0, 0.0),
        size(288.0, 200.0),
    );
    for text in ["hall", "cellar", "attic"] {
        let note = doc.add_item(ItemKind::Note { text: text.into() }, v2(0.0, 0.0), size(264.0, 48.0));
        doc.item_mut(note).unwrap().parent = Some(wall);
    }
    let empty = doc.add_item(
        ItemKind::Wall { title: String::new() },
        v2(500.0, 0.0),
        size(288.0, 200.0),
    );
    let svg = picture_of(doc, Facts::default()).svg;
    assert!(svg.contains("Locations") && svg.contains(">3</text>"), "{svg}");
    assert!(svg.contains("Drag cards here"), "an empty wall keeps its drop slot");
    assert!(svg.contains("Untitled"), "{empty}");
}

#[test]
fn label_chips_are_drawn_on_the_cards_that_carry_them() {
    let mut doc = Document::default();
    let note = doc.add_item(
        ItemKind::Note { text: "Props".into() },
        v2(0.0, 0.0),
        size(240.0, 100.0),
    );
    doc.item_mut(note).unwrap().labels = vec![crate::ids::LabelId(1)];
    let facts = Facts {
        labels: vec![crate::project_info::Label {
            id: crate::ids::LabelId(1),
            name: "Urgent".into(),
            color: crate::color::ColorRef::Custom {
                rgba: Rgba::rgb(220, 38, 38),
            },
        }],
        ..Facts::default()
    };
    let plan = BoardPlan::new(doc, facts, Options::default()).unwrap();
    assert_eq!(
        plan.doc.item(note).unwrap().transform.size.y,
        72.0,
        "a line of words, a footer of chips and the padding"
    );
    assert!(plan.draw(&Pictures::default(), 1.0).svg.contains("Urgent"));
}

// ------------------------------------------------------------------------------------ what a plan draws

#[test]
fn a_region_crops_the_picture_to_the_area_and_leaves_out_what_does_not_meet_it() {
    let (doc, ids) = board_of(vec![
        ItemKind::Note { text: "near".into() },
        ItemKind::Note {
            text: "far away".into(),
        },
    ]);
    let region = Aabb {
        min: v2(-150.0, -100.0),
        max: v2(150.0, 100.0),
    };
    let options = Options {
        region: Some(region),
        ..Options::default()
    };
    let plan = BoardPlan::new(doc, Facts::default(), options).unwrap();
    let picture = plan.draw(&Pictures::default(), 1.0);
    assert_eq!(
        (picture.origin, picture.size),
        (v2(-150.0, -100.0), v2(300.0, 200.0)),
        "exactly the area, no margin"
    );
    assert!(picture.svg.contains("near") && !picture.svg.contains("far away"));
    assert_eq!(picture.drawn.get("Note"), Some(&1));
    let _ = ids;
}

#[test]
fn a_region_with_nothing_in_it_is_a_picture_of_the_background() {
    let (doc, _) = board_of(vec![ItemKind::Note {
        text: "somewhere else".into(),
    }]);
    let region = Aabb {
        min: v2(5000.0, 5000.0),
        max: v2(5100.0, 5100.0),
    };
    let plan = BoardPlan::new(
        doc,
        Facts::default(),
        Options {
            region: Some(region),
            ..Options::default()
        },
    )
    .unwrap();
    let picture = plan.draw(&Pictures::default(), 1.0);
    assert!(picture.drawn.is_empty() && !picture.svg.contains("somewhere else"));
}

#[test]
fn named_items_bring_their_walls_cards_and_an_unknown_item_or_an_empty_board_is_refused() {
    let mut doc = Document::default();
    let wall = doc.add_item(ItemKind::Wall { title: "Mood".into() }, V2::ZERO, size(200.0, 300.0));
    let inside = doc.add_item(ItemKind::Note { text: "inside".into() }, V2::ZERO, size(180.0, 60.0));
    doc.add_item(
        ItemKind::Note {
            text: "far away".into(),
        },
        v2(5000.0, 0.0),
        size(100.0, 60.0),
    );
    doc.item_mut(inside).unwrap().parent = Some(wall);
    let named = Options {
        items: Some(vec![wall]),
        ..Options::default()
    };
    let picture = BoardPlan::new(doc.clone(), Facts::default(), named)
        .unwrap()
        .draw(&Pictures::default(), 1.0);
    assert!(picture.svg.contains("inside") && !picture.svg.contains("far away"));
    assert!(picture.size.x < 1000.0, "the picture fits the named items only");
    let unknown = Options {
        items: Some(vec![999]),
        ..Options::default()
    };
    assert_eq!(
        BoardPlan::new(doc, Facts::default(), unknown).err(),
        Some(PlanError::UnknownItem(999))
    );
    assert_eq!(
        BoardPlan::new(Document::default(), Facts::default(), Options::default()).err(),
        Some(PlanError::Empty)
    );
}

#[test]
fn hidden_items_and_items_with_a_place_that_is_not_a_sane_number_are_not_drawn() {
    let mut doc = Document::default();
    let hidden = doc.add_item(ItemKind::Note { text: "hidden".into() }, V2::ZERO, size(100.0, 50.0));
    doc.item_mut(hidden).unwrap().is_hidden = true;
    let nowhere = doc.add_item(
        ItemKind::Note { text: "nowhere".into() },
        v2(f32::NAN, 0.0),
        size(100.0, 50.0),
    );
    let far = doc.add_item(
        ItemKind::Note { text: "far".into() },
        v2(1.0e12, 0.0),
        size(100.0, 50.0),
    );
    let endless = doc.add_item(
        ItemKind::Note { text: "endless".into() },
        V2::ZERO,
        size(f32::INFINITY, 50.0),
    );
    doc.add_item(
        ItemKind::Note { text: "shown".into() },
        v2(10.0, 10.0),
        size(100.0, 50.0),
    );
    let picture = picture_of(doc, Facts::default());
    assert!(picture.svg.contains("shown"));
    for words in ["hidden", "nowhere", "far", "endless"] {
        assert!(!picture.svg.contains(&format!(">{words}<")), "{words} was drawn");
    }
    assert!(
        picture.size.x < 500.0,
        "the picture is not stretched to a far item: {:?}",
        picture.size
    );
    let _ = (nowhere, far, endless);
}

#[test]
fn rotation_scale_and_opacity_go_on_the_cards_group() {
    let mut doc = Document::default();
    let note = doc.add_item(
        ItemKind::Note { text: "tilted".into() },
        v2(100.0, 100.0),
        size(200.0, 60.0),
    );
    let transform = &mut doc.item_mut(note).unwrap().transform;
    transform.rotation = std::f32::consts::FRAC_PI_2;
    transform.opacity = 0.5;
    let svg = picture_of(doc, Facts::default()).svg;
    assert!(svg.contains("rotate(90)") && svg.contains(r#"opacity="0.5""#), "{svg}");
}

#[test]
fn links_run_between_the_cards_edges_with_their_head_and_their_label() {
    let (mut doc, ids) = board_of(vec![
        ItemKind::Note { text: "a".into() },
        ItemKind::Note { text: "b".into() },
    ]);
    let mut link = Link::between(1, ids[0], ids[1]);
    link.label = "why".into();
    doc.links.push(link);
    let svg = picture_of(doc, Facts::default()).svg;
    assert!(svg.contains("why"), "the label");
    assert!(svg.contains("<polyline"), "the line and its arrowhead are polylines");
    // The line leaves the first card at its right edge (x = 120), not at its centre (x = 0).
    assert!(svg.contains("120,"), "the line starts on the card's edge: {svg}");
}

#[test]
fn a_link_to_a_card_that_is_not_in_the_picture_is_left_out() {
    let (mut doc, ids) = board_of(vec![
        ItemKind::Note { text: "a".into() },
        ItemKind::Note { text: "b".into() },
    ]);
    doc.links.push(Link::between(1, ids[0], ids[1]));
    let named = Options {
        items: Some(vec![ids[0]]),
        ..Options::default()
    };
    let svg = BoardPlan::new(doc, Facts::default(), named)
        .unwrap()
        .draw(&Pictures::default(), 1.0)
        .svg;
    assert!(!svg.contains("<polyline"));
}

#[test]
fn ids_are_written_on_the_cards_only_when_asked() {
    let (doc, ids) = board_of(vec![ItemKind::Note { text: "a".into() }]);
    let plain = picture_of(doc.clone(), Facts::default()).svg;
    let tagged = BoardPlan::new(
        doc,
        Facts::default(),
        Options {
            shows_ids: true,
            ..Options::default()
        },
    )
    .unwrap()
    .draw(&Pictures::default(), 1.0)
    .svg;
    let tag = format!(">{}</text>", ids[0]);
    assert!(!plain.contains(&tag) && tagged.contains(&tag), "{tagged}");
}

#[test]
fn text_too_small_to_read_at_the_scale_is_left_out_and_the_cards_stay() {
    let (doc, _) = board_of(vec![
        ItemKind::Note {
            text: "tiny words".into(),
        },
        made(json!({ "Todo": { "title": "Props", "tasks": [{ "text": "Candles" }] } })),
    ]);
    let plan = BoardPlan::new(doc, Facts::default(), Options::default()).unwrap();
    let close = plan.draw(&Pictures::default(), 1.0).svg;
    let far = plan.draw(&Pictures::default(), 0.1).svg;
    assert!(close.contains("tiny words") && close.contains("Candles"));
    assert!(
        !far.contains("tiny words") && !far.contains("Candles"),
        "14 px text at a tenth is 1.4 px"
    );
    assert!(far.matches("<rect").count() > 2, "the cards are still drawn");
}

// ----------------------------------------------------------------------------------------- pictures

fn image_card(doc: &mut Document, asset: &str, at: V2, size: V2) -> Id {
    doc.add_item(
        ItemKind::Media {
            asset: asset.into(),
            media: crate::assets::MediaKind::Image,
        },
        at,
        size,
    )
}

#[test]
fn the_plan_asks_for_each_file_once_at_the_biggest_size_and_a_video_asks_for_its_poster() {
    let mut doc = Document::default();
    image_card(&mut doc, "a.png", v2(0.0, 0.0), size(100.0, 100.0));
    image_card(&mut doc, "a.png", v2(300.0, 0.0), size(300.0, 150.0));
    doc.add_item(
        ItemKind::Media {
            asset: "clip.mp4".into(),
            media: crate::assets::MediaKind::Video,
        },
        v2(0.0, 400.0),
        size(200.0, 112.0),
    );
    let requests = BoardPlan::new(doc, Facts::default(), Options::default())
        .unwrap()
        .requests();
    assert_eq!(requests.len(), 2);
    let still = requests
        .iter()
        .find(|request| request.key.kind == PictureKind::Still)
        .unwrap();
    assert_eq!((still.key.asset.as_str(), still.size), ("a.png", size(300.0, 150.0)));
    let poster = requests
        .iter()
        .find(|request| request.key.kind == PictureKind::VideoPoster)
        .unwrap();
    assert_eq!(poster.key.asset, "clip.mp4");
}

#[test]
fn a_cropped_image_asks_for_the_bigger_picture_its_card_shows_a_part_of() {
    let mut doc = Document::default();
    let card = image_card(&mut doc, "a.png", V2::ZERO, size(200.0, 100.0));
    doc.item_mut(card).unwrap().image = Some(crate::kinds::ImageEdits {
        crop: Some(crate::kinds::Crop {
            x: 0.25,
            y: 0.25,
            width: 0.5,
            height: 0.5,
        }),
        ..Default::default()
    });
    let requests = BoardPlan::new(doc, Facts::default(), Options::default())
        .unwrap()
        .requests();
    assert_eq!(
        requests[0].size,
        size(400.0, 200.0),
        "half the picture fills the card, so the whole is twice its size"
    );
}

#[test]
fn a_picture_that_was_handed_in_is_drawn_and_one_that_was_not_is_a_grey_box_and_reported() {
    let mut doc = Document::default();
    let has = image_card(&mut doc, "has.png", v2(0.0, 0.0), size(200.0, 150.0));
    let lacks = image_card(&mut doc, "lacks.png", v2(400.0, 0.0), size(200.0, 150.0));
    let plan = BoardPlan::new(doc, Facts::default(), Options::default()).unwrap();
    let mut pictures = Pictures::default();
    pictures.insert(
        PictureKey {
            asset: "has.png".into(),
            kind: PictureKind::Still,
        },
        "data:image/png;base64,AAAA".into(),
    );
    let picture = plan.draw(&pictures, 1.0);
    assert_eq!(picture.missing, vec![lacks]);
    assert_eq!(
        picture.svg.matches("<image").count(),
        1,
        "only the picture that came is an image"
    );
    assert!(picture.svg.contains("Image not available"));
    let _ = has;
}

#[test]
fn a_video_without_its_poster_is_still_a_dark_card_with_a_play_disc() {
    let mut doc = Document::default();
    doc.add_item(
        ItemKind::Media {
            asset: "clip.mp4".into(),
            media: crate::assets::MediaKind::Video,
        },
        V2::ZERO,
        size(240.0, 135.0),
    );
    let svg = picture_of(doc, Facts::default()).svg;
    assert!(svg.contains(r##"fill="#27272A""##), "the dark card");
    assert!(svg.contains("<polygon"), "the play triangle");
}

// ------------------------------------------------------------------------------------ hostile data

#[test]
fn outside_text_cannot_break_the_markup() {
    let nasty = "<script>alert(1)</script> & \"quotes\" 'single' \u{0} \u{7} \u{FFFE} \u{FFFF} emoji 🎃 é";
    let (doc, _) = board_of(vec![
        ItemKind::Note { text: nasty.into() },
        ItemKind::Wall { title: nasty.into() },
        made(json!({ "Todo": { "title": nasty, "tasks": [{ "text": nasty }] } })),
        made(json!({ "Bookmark": { "url": "https://example.com", "title": nasty, "description": nasty } })),
    ]);
    let svg = picture_of(doc, Facts::default()).svg;
    assert!(
        roxmltree::Document::parse(&svg).is_ok(),
        "the picture is well-formed XML"
    );
    assert!(!svg.contains("<script"), "markup in a note is text");
    assert!(svg.contains("&lt;script&gt;"));
}

#[test]
fn a_text_of_a_million_characters_is_cut_not_laid_out_whole() {
    let started = std::time::Instant::now();
    let huge = "word ".repeat(200_000);
    let mut doc = Document::default();
    doc.add_item(ItemKind::Note { text: huge.clone() }, V2::ZERO, size(240.0, 100.0));
    doc.add_item(
        ItemKind::Page(crate::kinds::Page {
            title: huge.clone(),
            content: huge,
            ..Default::default()
        }),
        v2(400.0, 0.0),
        size(240.0, 160.0),
    );
    let picture = picture_of(doc, Facts::default());
    assert!(started.elapsed().as_secs() < 10, "{:?}", started.elapsed());
    assert!(
        picture.size.y < 20_000.0,
        "a note grows to its words, but not to a million characters of them"
    );
    assert!(roxmltree::Document::parse(&picture.svg).is_ok());
}

#[test]
fn a_text_with_no_spaces_and_text_cut_inside_a_character_do_not_panic() {
    let long_word = "é".repeat(5_000);
    let (doc, _) = board_of(vec![
        ItemKind::Note {
            text: long_word.clone(),
        },
        made(
            json!({ "Bookmark": { "url": "https://example.com", "title": long_word, "description": "🎃".repeat(3_000) } }),
        ),
    ]);
    assert!(roxmltree::Document::parse(&picture_of(doc, Facts::default()).svg).is_ok());
}

#[test]
fn the_picture_writes_numbers_the_one_safe_way() {
    assert_eq!(svg::number(1.004), "1");
    assert_eq!(svg::number(-0.001), "0", "no negative zero");
    assert_eq!(svg::number(f32::NAN), "0");
    assert_eq!(svg::number(f32::INFINITY), "0");
    assert_eq!(svg::number(12.5), "12.5");
    assert_eq!(svg::escape("a<b&c\"d'e\u{1}"), "a&lt;b&amp;c&quot;d&apos;e");
}

#[test]
fn a_board_with_a_thousand_cards_is_drawn_in_one_pass() {
    let mut doc = Document::default();
    for index in 0..1_000 {
        let kind = if index % 3 == 0 {
            ItemKind::Note {
                text: format!("Note {index}\n- one\n- two"),
            }
        } else {
            ItemKind::Rect { radius: 4.0 }
        };
        doc.add_item(
            kind,
            v2((index % 40) as f32 * 300.0, (index / 40) as f32 * 220.0),
            size(260.0, 120.0),
        );
    }
    let started = std::time::Instant::now();
    let plan = BoardPlan::new(doc, Facts::default(), Options::default()).unwrap();
    let picture = plan.draw(&Pictures::default(), 0.1);
    assert_eq!(picture.drawn.values().sum::<usize>(), 1_000);
    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
}
