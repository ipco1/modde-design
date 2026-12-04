//! The Spanish table on real screens (DR18): the app runs headless in Spanish, opens screens, and looks at every
//! text it painted. A text that is an English word the table has a Spanish for (`is_untranslated_key`) skipped
//! `i18n::tr`: those fail the tests. The English words the table has no line for are printed by
//! `report_the_english_left_on_each_screen` (`cargo test -p fc-app report_the_english_left -- --ignored --nocapture`),
//! which is how the table grows.

use super::agent::full_app::{AppHarness, Painted};
use crate::i18n;
use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, vec2};
use fc_core::ids::ColorId;
use fc_core::kinds::{Bookmark, Kanban, Page, Swatch, Table, TodoList};
use fc_core::remote::Language;
use fc_core::{Command, ItemKind, command, v2};
use std::collections::BTreeSet;

/// How far one wheel step scrolls the Settings page (points).
const SCROLL_STEP: f32 = 200.0;

/// A harness whose board has no cover rectangle, so the canvas is empty.
fn empty_board(name: &str) -> AppHarness {
    let mut harness = AppHarness::new(name);
    let cover: Vec<_> = harness.app.doc.items.iter().map(|item| item.id).collect();
    let delete = command::ItemsDelete { board: harness.app.current, items: cover };
    harness.app.dispatch(Command::ItemsDelete(delete)).expect("the cover is deleted");
    harness.settle();
    harness
}

/// Adds an item at the world's origin, which the camera shows in the middle of the canvas.
fn create(harness: &mut AppHarness, kind: ItemKind) -> fc_core::Id {
    let create = command::ItemCreate {
        board: harness.app.current,
        kind,
        pos: Some(v2(0.0, 0.0)),
        size: None,
        name: None,
        wall: None,
        index: None,
    };
    harness.app.dispatch(Command::ItemCreate(create)).expect("the item is created").items[0]
}

/// Where the world's origin is on screen.
fn middle(harness: &AppHarness) -> Pos2 {
    harness.app.canvas.cam.to_screen(harness.app.canvas.rect, v2(0.0, 0.0))
}

fn right_click(harness: &mut AppHarness, pos: Pos2) {
    harness.time_secs += 1.0;
    let button = PointerButton::Secondary;
    harness.frame(vec![Event::PointerMoved(pos)]);
    let press = |pressed| Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE };
    harness.frame(vec![Event::PointerMoved(pos), press(true)]);
    harness.frame(vec![Event::PointerMoved(pos), press(false)]);
}

fn scroll(harness: &mut AppHarness, delta: f32) {
    let over_content = harness.window().center() + vec2(100.0, 0.0);
    let wheel = Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, delta),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    };
    harness.frame(vec![Event::PointerMoved(over_content), wheel]);
    for _ in 0..20 {
        harness.frame(vec![Event::PointerMoved(over_content)]);
    }
}

/// Every text painted while a Settings page scrolls from its top to its end.
fn whole_page(harness: &mut AppHarness) -> Vec<Painted> {
    let mut texts = harness.settle();
    for _ in 0..6 {
        scroll(harness, -SCROLL_STEP);
        texts.extend(harness.settle());
    }
    texts
}

fn words(texts: &[Painted]) -> BTreeSet<String> {
    texts.iter().map(|painted| painted.text.clone()).collect()
}

/// The painted words that are English with a Spanish in the table: labels that skipped the translator.
fn skipped(texts: &[Painted]) -> Vec<String> {
    // ponytail: "Delete" is also a key cap name in the Keyboard list, and key caps keep their English name.
    words(texts).into_iter().filter(|text| text != "Delete" && i18n::is_untranslated_key(text)).collect()
}

/// The painted words that look English and have no line in the table: what is left to translate.
fn left(texts: &[Painted]) -> Vec<String> {
    let looks_english = |text: &String| {
        let has_word = text.split(|c: char| !c.is_ascii_alphabetic()).any(|run| run.len() >= 3);
        has_word && !i18n::is_spanish_word(text) && !i18n::is_untranslated_key(text)
    };
    words(texts).into_iter().filter(looks_english).collect()
}

fn in_spanish<R>(body: impl FnOnce() -> R) -> R {
    i18n::with_language(Language::Spanish, body)
}

#[test]
fn every_settings_section_draws_the_words_the_table_has_in_spanish() {
    let _turn = super::tests::shared_preferences_turn();
    for section in [
        super::Section::General,
        super::Section::Appearance,
        super::Section::Canvas,
        super::Section::Media,
        super::Section::Keyboard,
        super::Section::Notifications,
        super::Section::Region,
        super::Section::Agent,
        super::Section::Storage,
        super::Section::About,
    ] {
        let mut harness = AppHarness::open_at("i18n-settings", section);
        let texts = in_spanish(|| whole_page(&mut harness));
        let missed = skipped(&texts);
        assert!(missed.is_empty(), "{section:?} draws English words that have a Spanish: {missed:?}");
    }
}

#[test]
fn the_canvas_menu_and_an_items_menu_draw_the_words_the_table_has_in_spanish() {
    let mut harness = empty_board("i18n-menus");
    let note = create(&mut harness, ItemKind::Note { text: "Fog on the moor".into() });
    harness.app.sel.clear();
    harness.settle();
    let away = middle(&harness) + vec2(300.0, 200.0);
    in_spanish(|| right_click(&mut harness, away));
    let canvas_menu = in_spanish(|| harness.settle());
    assert!(words(&canvas_menu).contains("Pegar"), "the canvas menu is open: {:?}", words(&canvas_menu));
    assert!(skipped(&canvas_menu).is_empty(), "{:?}", skipped(&canvas_menu));
    harness.frame(vec![Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    harness.app.sel.set(note);
    harness.settle();
    let centre = middle(&harness) + vec2(40.0, 30.0);
    in_spanish(|| right_click(&mut harness, centre));
    let item_menu = in_spanish(|| harness.settle());
    assert!(words(&item_menu).contains("Duplicar"), "the item's menu is open: {:?}", words(&item_menu));
    assert!(skipped(&item_menu).is_empty(), "{:?}", skipped(&item_menu));
}

#[test]
fn the_user_text_a_board_shows_is_never_translated() {
    let mut harness = empty_board("i18n-user-text");
    // A note whose text is exactly a word of the table.
    create(&mut harness, ItemKind::Note { text: "Delete".into() });
    let texts = in_spanish(|| harness.settle());
    let painted = words(&texts);
    assert!(painted.contains("Delete"), "the note's own text stays as written: {painted:?}");
}

#[test]
#[ignore = "prints what is left to translate; run it by name with --ignored --nocapture"]
fn report_the_english_left_on_each_screen() {
    let _turn = super::tests::shared_preferences_turn();
    let mut report = Vec::new();
    for section in [
        super::Section::General,
        super::Section::Appearance,
        super::Section::Canvas,
        super::Section::Media,
        super::Section::Keyboard,
        super::Section::Notifications,
        super::Section::Region,
        super::Section::Agent,
        super::Section::Storage,
        super::Section::About,
    ] {
        let mut harness = AppHarness::open_at("i18n-report-settings", section);
        let texts = in_spanish(|| whole_page(&mut harness));
        report.push((format!("Settings {section:?}"), left(&texts)));
    }
    let mut harness = empty_board("i18n-report-board");
    let kinds: Vec<(&str, ItemKind)> = vec![
        ("Note", ItemKind::Note { text: "A note".into() }),
        ("Heading", ItemKind::Text { text: "A heading".into(), font_size: 24.0 }),
        ("Wall", ItemKind::Wall { title: "A wall".into() }),
        ("Page", ItemKind::Page(Page::default())),
        ("To-do", ItemKind::Todo(TodoList::default())),
        ("Table", ItemKind::Table(Table::default())),
        ("Kanban", ItemKind::Kanban(Kanban::default())),
        (
            "Swatch",
            ItemKind::Swatch(Swatch { color: ColorId(1), format: Default::default(), style: Default::default() }),
        ),
        ("Link", ItemKind::Bookmark(Bookmark::of_url("https://example.com"))),
        ("Rectangle", ItemKind::Rect { radius: 4.0 }),
    ];
    for (name, kind) in kinds {
        harness.app.sel.clear();
        let id = create(&mut harness, kind);
        harness.app.sel.set(id);
        let texts = in_spanish(|| harness.settle());
        report.push((format!("Inspector of a {name}"), left(&texts)));
        let centre = middle(&harness);
        right_click(&mut harness, centre);
        let menu = in_spanish(|| harness.settle());
        report.push((format!("Menu of a {name}"), left(&menu)));
        let delete = command::ItemsDelete { board: harness.app.current, items: vec![id] };
        harness.app.dispatch(Command::ItemsDelete(delete)).expect("deleted");
        harness.settle();
    }
    harness.app.dashboard_ui.is_open = true;
    let home = in_spanish(|| harness.settle());
    report.push(("Home".to_owned(), left(&home)));
    for (screen, english) in report {
        println!("== {screen}: {english:?}");
    }
}
