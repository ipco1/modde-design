//! Draft's preferences and rich text: a note's own text size (DR5.1), the wire names of the language and region
//! preferences (DR18), and the picture block of the `/image` slash command (DR6.6).

use fc_core::MediaKind;
use fc_core::author::{Author, Stamp};
use fc_core::command::{self, Command, ItemCreate, ItemUpdate};
use fc_core::remote::{Language, NumberFormat, PrefsSet};
use fc_core::richtext::VideoSource;
use fc_core::{BoardId, Id, ItemKind, MAX_NOTE_FONT_SIZE, MIN_NOTE_FONT_SIZE, NOTE_FONT_SIZE, Workspace, assets};

fn user() -> Stamp {
    Stamp::new(Author::User, 1_700_000_000_000)
}

fn run(workspace: &mut Workspace, command: Command) -> command::Outcome {
    command::apply(workspace, &command, &user()).unwrap_or_else(|error| panic!("{command:?}: {error}"))
}

fn board_with(kind: ItemKind) -> (Workspace, BoardId, Id) {
    let mut workspace = Workspace::default();
    let board = workspace.add_project("Manor");
    let create = ItemCreate { board, kind, pos: None, size: None, name: None, wall: None, index: None };
    let item = run(&mut workspace, Command::ItemCreate(create)).items[0];
    (workspace, board, item)
}

fn note() -> ItemKind {
    ItemKind::Note { text: "Fog on the moor".into() }
}

fn set_font_size(board: BoardId, item: Id, font_size: f32) -> Command {
    Command::ItemUpdate(ItemUpdate { board, item, font_size: Some(font_size), ..Default::default() })
}

fn size_of(workspace: &Workspace, board: BoardId, item: Id) -> Option<f32> {
    workspace.board(board).unwrap().doc.item(item).unwrap().font_size
}

#[test]
fn a_note_takes_its_own_text_size_and_the_standard_size_clears_it() {
    let (mut workspace, board, item) = board_with(note());
    assert_eq!(size_of(&workspace, board, item), None, "a new note uses the standard size");
    run(&mut workspace, set_font_size(board, item, 24.0));
    assert_eq!(size_of(&workspace, board, item), Some(24.0));
    run(&mut workspace, set_font_size(board, item, NOTE_FONT_SIZE));
    assert_eq!(size_of(&workspace, board, item), None, "the standard size is no size of its own");
}

#[test]
fn a_note_text_size_outside_the_range_or_not_a_number_is_refused_and_changes_nothing() {
    let (mut workspace, board, item) = board_with(note());
    run(&mut workspace, set_font_size(board, item, 20.0));
    let refused = [MIN_NOTE_FONT_SIZE - 0.5, MAX_NOTE_FONT_SIZE + 0.5, 0.0, -14.0, f32::NAN, f32::INFINITY];
    for size in refused {
        let outcome = command::apply(&mut workspace, &set_font_size(board, item, size), &user());
        let error = outcome.expect_err(&format!("{size} is refused")).to_string();
        assert!(error.contains("text size"), "{error}");
        assert_eq!(size_of(&workspace, board, item), Some(20.0), "a refusal leaves the size as it was");
    }
    for size in [MIN_NOTE_FONT_SIZE, MAX_NOTE_FONT_SIZE] {
        run(&mut workspace, set_font_size(board, item, size));
        assert_eq!(size_of(&workspace, board, item), Some(size), "the ends of the range are allowed");
    }
}

#[test]
fn a_text_label_still_clamps_its_font_size_and_a_kind_without_one_refuses_it() {
    let label = ItemKind::Text { text: "Cellar".into(), font_size: 20.0 };
    let (mut workspace, board, item) = board_with(label);
    run(&mut workspace, set_font_size(board, item, 5_000.0));
    let stored = workspace.board(board).unwrap().doc.item(item).unwrap();
    assert!(matches!(stored.kind, ItemKind::Text { font_size, .. } if font_size == 1_000.0), "{:?}", stored.kind);
    assert_eq!(stored.font_size, None, "a label's size lives in its kind, not on the item");

    let (mut workspace, board, rect) = board_with(ItemKind::Rect { radius: 0.0 });
    let error = command::apply(&mut workspace, &set_font_size(board, rect, 20.0), &user()).unwrap_err();
    assert!(error.to_string().contains("font_size"), "{error}");
}

#[test]
fn a_note_text_size_survives_a_save_and_a_note_without_one_writes_no_key() {
    let (mut workspace, board, item) = board_with(note());
    let plain = serde_json::to_value(workspace.board(board).unwrap().doc.item(item).unwrap()).unwrap();
    assert!(plain.get("font_size").is_none(), "an older build reads the same file: {plain}");

    run(&mut workspace, set_font_size(board, item, 32.0));
    let json = serde_json::to_string(&workspace).unwrap();
    let loaded: Workspace = serde_json::from_str(&json).unwrap();
    assert_eq!(size_of(&loaded, board, item), Some(32.0));

    let mut without = serde_json::to_value(workspace.board(board).unwrap().doc.item(item).unwrap()).unwrap();
    without.as_object_mut().unwrap().remove("font_size");
    let old: fc_core::Item = serde_json::from_value(without).unwrap();
    assert_eq!(old.font_size, None, "a note saved before the field existed has the standard size");
}

#[test]
fn a_duplicate_of_a_note_keeps_its_text_size() {
    let (mut workspace, board, item) = board_with(note());
    run(&mut workspace, set_font_size(board, item, 18.0));
    let duplicate = command::ItemsDuplicate { board, items: vec![item], offset: None };
    let copy = run(&mut workspace, Command::ItemsDuplicate(duplicate)).items[0];
    assert_eq!(size_of(&workspace, board, copy), Some(18.0));
}

#[test]
fn the_language_and_region_preferences_read_their_snake_case_names() {
    let json = r#"{"language":"spanish","number_format":"space_comma_decimal","currency":"COP"}"#;
    let set: PrefsSet = serde_json::from_str(json).unwrap();
    assert_eq!(set.language, Some(Language::Spanish));
    assert_eq!(set.number_format, Some(NumberFormat::SpaceCommaDecimal));
    assert_eq!(set.currency, Some(Some("COP".to_owned())));

    let cleared: PrefsSet = serde_json::from_str(r#"{"currency":null}"#).unwrap();
    assert_eq!(cleared.currency, Some(None), "null gives the region's currency back");
    let untouched: PrefsSet = serde_json::from_str("{}").unwrap();
    assert_eq!((untouched.language, untouched.number_format, untouched.currency), (None, None, None));

    for wrong in [r#"{"language":"klingon"}"#, r#"{"number_format":"1,234.56"}"#, r#"{"currency":12}"#] {
        assert!(serde_json::from_str::<PrefsSet>(wrong).is_err(), "{wrong}");
    }
}

#[test]
fn the_prefs_set_schema_offers_the_language_and_region_fields() {
    let schema = serde_json::to_value(schemars::schema_for!(PrefsSet)).unwrap();
    for field in ["language", "number_format", "currency", "date_format", "week_start", "uses_24_hour_clock"] {
        assert!(schema["properties"].get(field).is_some(), "{field} is in prefs_set's schema");
    }
    let description = schema["properties"]["language"]["description"].as_str().unwrap_or_default();
    assert!(description.contains("spanish"), "the agent learns the names: {description}");
}

#[test]
fn every_language_names_itself_in_its_own_words() {
    let names: Vec<_> = Language::ALL.iter().map(|language| language.native_name()).collect();
    assert_eq!(names, ["English", "Español"]);
}

#[test]
fn a_picture_file_is_told_from_a_video_by_its_extension_and_a_card_is_left_to_the_editor() {
    assert_eq!(assets::media_kind_of("ab12cd.png"), Some(MediaKind::Image));
    assert_eq!(assets::media_kind_of("ab12cd.JPG"), Some(MediaKind::Image), "case is ignored");
    assert_eq!(assets::media_kind_of("ab12cd.gif"), Some(MediaKind::Gif));
    assert_eq!(assets::media_kind_of("ab12cd.mp4"), Some(MediaKind::Video));
    assert_eq!(assets::media_kind_of("ab12cd"), None);
    assert_eq!(assets::media_kind_of("ab12cd.docx"), None);

    let picture = VideoSource::from_url("asset:ab12cd.png").unwrap();
    let gif = VideoSource::from_url("asset:ab12cd.gif").unwrap();
    let video = VideoSource::from_url("asset:ab12cd.mp4").unwrap();
    let card = VideoSource::from_url("fc://item/1/5").unwrap();
    assert!(picture.is_picture_file() && gif.is_picture_file());
    assert!(!video.is_picture_file() && !card.is_picture_file());
}

#[test]
fn a_picture_block_is_a_line_of_its_own_in_a_document_and_a_paragraph_in_a_note() {
    use fc_core::richtext::lines::{LineKind, lines, lines_of_short_text};
    let source = "Intro\n![Sunset on the moor](asset:ab12cd.png)\nOutro";
    let in_document: Vec<_> = lines(source).iter().map(|line| line.kind).collect();
    assert!(in_document.contains(&LineKind::Video), "{in_document:?}");
    let in_note: Vec<_> = lines_of_short_text(source).iter().map(|line| line.kind).collect();
    assert!(!in_note.contains(&LineKind::Video), "a note holds no blocks of media: {in_note:?}");
}
