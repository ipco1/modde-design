//! Settings › Media inside a whole app frame: the rows as the pen writes them, the slider, its field and the selects
//! change their preferences, the tools rows answer from their worker, and no press reaches the board.

use super::super::Section;
use super::super::canvas::harness::{PrefsTurn, SectionHarness, capture_dir, names};
use eframe::egui::pos2;

fn media_page(name: &str) -> SectionHarness {
    SectionHarness::open_at(name, Section::Media)
}

/// Waits for the tools worker: both rows show Found or Not found.
fn tools_answered(harness: &mut SectionHarness) -> Vec<String> {
    let texts = harness.frames_until(|texts| {
        let pills = texts.iter().filter(|text| text.text == "Found" || text.text == "Not found").count();
        pills == 2
    });
    texts.into_iter().map(|text| text.text).collect()
}

#[test]
fn every_row_reads_as_the_pen_writes_it_and_the_tools_answer() {
    let mut harness = media_page("strings");
    let texts = tools_answered(&mut harness);
    for wanted in [
        "Playback",
        "Videos playing at once",
        "More videos at once use more memory. The rest show a still.",
        "6",
        "Play GIFs",
        "Always",
        "Video sound",
        "Videos start muted; click one to hear it.",
        "Muted until clicked",
        "Tools on this computer",
        "ffmpeg",
        "pdftoppm",
        "Import",
        "Images on import",
        "Keep the original",
    ] {
        assert!(texts.iter().any(|text| text == wanted), "{wanted} in {texts:?}");
    }
    let has_tool_button = |label: &str| texts.iter().any(|text| text == label);
    assert!(has_tool_button("Locate…") || has_tool_button("How to install"));
}

#[test]
fn the_slider_and_its_field_set_how_many_videos_play() {
    let _turn = PrefsTurn::take();
    let mut harness = media_page("slider");
    let field = harness.find_nth("6", 0);
    // The rail sits 8 px left of the 64 px field and is 136 px wide.
    let rail_right = field.x - 32.0 - 8.0;
    let rail_left = rail_right - 136.0;
    harness.click(pos2(rail_right - 1.0, field.y));
    assert_eq!(crate::prefs::get().max_playing_videos, crate::prefs::MAX_PLAYING_VIDEOS, "the rail's end");
    harness.drag(pos2(rail_right - 1.0, field.y), pos2(rail_left, field.y));
    assert_eq!(crate::prefs::get().max_playing_videos, crate::prefs::MIN_PLAYING_VIDEOS, "dragged to the start");
    let field = harness.find_nth("1", 0);
    harness.type_into(field, "9");
    assert_eq!(crate::prefs::get().max_playing_videos, 9, "typed in the field");
    harness.frame(vec![]);
    assert!(!harness.board_was_touched());
}

/// Opens the select showing `current` and picks `choice`.
fn pick(harness: &mut SectionHarness, current: &str, choice: &str) {
    harness.click_text(current);
    // The open menu repeats the current label; the choice is painted once, in the menu.
    harness.click_text(choice);
}

#[test]
fn the_selects_set_gifs_video_sound_and_images_on_import() {
    let _turn = PrefsTurn::take();
    let mut harness = media_page("selects");
    pick(&mut harness, "Always", "Never");
    assert_eq!(crate::prefs::get().gif_playback, crate::prefs::GifPlayback::Never);
    pick(&mut harness, "Never", "On hover");
    assert_eq!(crate::prefs::get().gif_playback, crate::prefs::GifPlayback::WhenHovered);
    pick(&mut harness, "Muted until clicked", "Always muted");
    assert_eq!(crate::prefs::get().video_sound, crate::prefs::VideoSound::AlwaysMuted);
    pick(&mut harness, "Keep the original", "Shrink large images");
    assert_eq!(crate::prefs::get().image_import, crate::prefs::ImageImport::ShrinkLarge);
    assert!(!harness.board_was_touched(), "no menu row reached the board under it");
}

#[test]
fn the_canvas_hands_the_playback_preferences_to_the_media_cache() {
    let _turn = PrefsTurn::take();
    let mut harness = media_page("hand-over");
    let set = fc_core::remote::PrefsSet { max_playing_videos: Some(2), ..Default::default() };
    crate::prefs::apply_set(&set).unwrap();
    harness.frame(vec![]);
    let texts = harness.frame(vec![]);
    assert!(names(&texts).contains(&"2"), "the field follows a change made elsewhere (MCP prefs_set)");
}

#[test]
fn capture_the_media_page_in_both_themes() {
    let Some(folder) = capture_dir() else { return };
    let _turn = PrefsTurn::take();
    for (mode, name) in [(crate::theme::ThemeMode::Light, "light"), (crate::theme::ThemeMode::Dark, "dark")] {
        let mut harness = media_page(&format!("capture-{name}"));
        crate::theme::set_mode(&harness.ctx, mode);
        tools_answered(&mut harness);
        harness.frame(vec![]);
        harness.settle();
        harness.capture(&folder.join(format!("07-media-app-{name}.png")));
    }
    crate::theme::set_mode(&eframe::egui::Context::default(), crate::theme::ThemeMode::Light);
}
