//! Settings › Storage inside a whole app frame: the meter answers from its worker, Clear cache empties the test's
//! cache folder and raises the toast, the retention select and Empty trash change the project through their
//! commands (Empty trash only after the danger question), and no press reaches the board.

use super::super::Section;
use super::super::canvas::harness::{SectionHarness, capture_dir, names};
use fc_core::{Command, ItemKind, command, v2};

fn storage_page(name: &str) -> SectionHarness {
    SectionHarness::open_at(name, Section::Storage)
}

/// Waits for the first measurement: the meter's title replaces the skeleton.
fn measured(harness: &mut SectionHarness) -> Vec<String> {
    let texts = harness.frames_until(|texts| texts.iter().any(|text| text.text.starts_with("This project uses")));
    texts.into_iter().map(|text| text.text).collect()
}

/// Puts one note in the open project's trash.
fn trash_a_note(harness: &mut SectionHarness) {
    let board = harness.app.current;
    let note = command::ItemCreate {
        board,
        kind: ItemKind::Note { text: "Old idea".into() },
        pos: Some(v2(5_000.0, 5_000.0)),
        size: Some(v2(200.0, 120.0)),
        name: None,
        wall: None,
        index: None,
    };
    let created = harness.app.dispatch(Command::ItemCreate(note)).unwrap().items[0];
    let delete = command::ItemsDelete { board, items: vec![created] };
    harness.app.dispatch(Command::ItemsDelete(delete)).unwrap();
    harness.app.sel.clear();
}

#[test]
fn every_row_reads_as_the_pen_writes_it_once_measured() {
    let mut harness = storage_page("strings");
    let texts = measured(&mut harness);
    for wanted in [
        "This project",
        "Cache and thumbnails",
        "Clear cache",
        "Empty the trash after",
        "30 days",
        "Trash",
        "The trash is empty.",
        "Empty trash",
        "Project folder",
        "Open folder",
    ] {
        assert!(texts.iter().any(|text| text == wanted), "{wanted} in {texts:?}");
    }
    for legend in ["Media ", "Cache and thumbnails ", "Fonts ", "Other "] {
        assert!(texts.iter().any(|text| text.starts_with(legend)), "the legend's {legend} in {texts:?}");
    }
    let folder = harness.app.root.display().to_string();
    assert!(texts.contains(&folder), "the project folder's path");
}

#[test]
fn clear_cache_empties_the_cache_folder_and_says_how_much_it_freed_inside_the_window() {
    let cache = super::cache_folder().unwrap();
    std::fs::create_dir_all(cache.join("fonts/google/inter")).unwrap();
    std::fs::write(cache.join("fonts/google/inter/Inter.ttf"), vec![0; 3_000]).unwrap();
    let mut harness = storage_page("clear-cache");
    let texts = measured(&mut harness);
    assert!(texts.iter().any(|text| text == "Rebuilt when needed. Clearing it frees 3.0 KB."), "{texts:?}");
    harness.click_text("Clear cache");
    let texts = harness.frames_until(|texts| texts.iter().any(|text| text.text.starts_with("Cache cleared")));
    assert!(names(&texts).contains(&"Cache cleared · 3.0 KB freed"), "{:?}", names(&texts));
    assert!(names(&texts).iter().filter(|text| **text == "Open folder").count() >= 2, "the toast's Open folder");
    // Pen `LCZli`: the 40 px toast sits 20 px above the window's bottom edge, centred on the window.
    let toast = texts.iter().find(|text| text.text == "Cache cleared · 3.0 KB freed").unwrap();
    let window = harness.window();
    assert!(window.contains_rect(toast.rect), "the toast {:?} is inside the window {window:?}", toast.rect);
    assert!((toast.rect.center().y - (window.bottom() - 40.0)).abs() < 2.0, "{:?} in {window:?}", toast.rect);
    // A click inside the window raises it; the toast stays painted over it.
    harness.click_text("Project folder");
    let texts = harness.frame(vec![]);
    let position = |label: &str| texts.iter().rposition(|text| text.text == label);
    let (header, toast) = (position("Settings").unwrap(), position("Cache cleared · 3.0 KB freed").unwrap());
    assert!(toast > header, "the toast is painted after the window");
    assert!(std::fs::read_dir(&cache).unwrap().next().is_none(), "the cache folder is empty");
    assert!(!harness.board_was_touched());
}

#[test]
fn the_retention_select_sets_the_projects_trash_retention() {
    let mut harness = storage_page("retention");
    harness.click_text("30 days");
    harness.click_text("1 week");
    let project = harness.app.ws.project_of(harness.app.current);
    assert_eq!(harness.app.ws.project_info(project).trash_retention_days, Some(7));
    assert!(!harness.board_was_touched());
}

#[test]
fn empty_trash_asks_first_and_cancel_keeps_the_trash() {
    let mut harness = storage_page("empty-trash");
    trash_a_note(&mut harness);
    let texts = harness.frame(vec![]);
    assert!(names(&texts).contains(&"1 item"), "{:?}", names(&texts));
    harness.click_text("Empty trash");
    let texts = harness.frame(vec![]);
    assert!(names(&texts).contains(&"Empty the trash?"));
    assert!(names(&texts).contains(&"1 item is deleted for good. This can't be undone."));
    // Pen `Settings/Confirm`: a 13 px title over a 12 px body.
    let size_of = |label: &str| texts.iter().find(|text| text.text == label).map(|text| text.font_size);
    assert_eq!(size_of("Empty the trash?"), Some(13.0));
    assert_eq!(size_of("1 item is deleted for good. This can't be undone."), Some(12.0));
    harness.click_text("Cancel");
    assert_eq!(harness.app.ws.trash.len(), 1, "Cancel keeps the trash");
    assert!(harness.app.settings.is_open, "and Settings stays open");
    harness.click_text("Empty trash");
    // The second "Empty trash" is the dialog's red button, drawn over the window.
    let confirm = harness.find_nth("Empty trash", 1);
    harness.click(confirm);
    assert!(harness.app.ws.trash.is_empty(), "the trash is empty");
    assert!(harness.app.settings.is_open);
    assert!(!harness.board_was_touched());
    let texts = harness.frame(vec![]);
    assert!(names(&texts).contains(&"The trash is empty."));
}

#[test]
fn capture_the_storage_page_its_confirm_and_its_toast_in_both_themes() {
    let Some(folder) = capture_dir() else { return };
    let cache = super::cache_folder().unwrap();
    for (mode, name) in [(crate::theme::ThemeMode::Light, "light"), (crate::theme::ThemeMode::Dark, "dark")] {
        std::fs::create_dir_all(cache.join("fonts")).unwrap();
        std::fs::write(cache.join("fonts/a.ttf"), vec![0; 620_000]).unwrap();
        let mut harness = storage_page(&format!("capture-{name}"));
        let assets = fc_core::project::assets_dir(&harness.app.root);
        std::fs::create_dir_all(&assets).unwrap();
        std::fs::write(assets.join("photo.jpg"), vec![0; 1_600_000]).unwrap();
        std::fs::write(assets.join("font.ttf"), vec![0; 140_000]).unwrap();
        crate::theme::set_mode(&harness.ctx, mode);
        for _ in 0..12 {
            trash_a_note(&mut harness);
        }
        // Measure again now that the files are there.
        measured(&mut harness);
        let memory_id = eframe::egui::Id::unique("fc-settings-storage");
        harness.ctx.data_mut(|data| data.remove::<super::SharedState>(memory_id));
        measured(&mut harness);
        harness.settle();
        harness.capture(&folder.join(format!("12-storage-app-{name}.png")));
        harness.click_text("Empty trash");
        harness.settle();
        harness.capture(&folder.join(format!("12-storage-empty-trash-confirm-app-{name}.png")));
        harness.click_text("Cancel");
        harness.click_text("Clear cache");
        harness.frames_until(|texts| texts.iter().any(|text| text.text.starts_with("Cache cleared")));
        harness.settle();
        harness.capture(&folder.join(format!("12-storage-cache-cleared-app-{name}.png")));
    }
    crate::theme::set_mode(&eframe::egui::Context::default(), crate::theme::ThemeMode::Light);
}
