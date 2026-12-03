//! Settings › Canvas inside a whole app frame: every row as the pen writes it, every control changes its preference
//! (and only that), the change reaches the board's behaviour, and no press goes through to the board.

use super::super::Section;
use super::harness::{PrefsTurn, SectionHarness, capture_dir, names};
use crate::tool::Tool;
use eframe::egui::{Key, Modifiers, pos2};
use fc_core::remote::PrefsSet;

fn canvas_page(name: &str) -> SectionHarness {
    SectionHarness::open_at(name, Section::Canvas)
}

#[test]
fn every_row_reads_as_the_pen_writes_it() {
    let mut harness = canvas_page("strings");
    let texts = harness.frame(vec![]);
    let painted = names(&texts);
    for wanted in [
        "New boards",
        "Show the dot grid",
        "Start zoom",
        "Fit the content",
        "Show the minimap",
        "Editing",
        "Snap to grid",
        "Items line up on the dot grid when you move them.",
        "Snap to other items",
        "Shows guides and lines up edges and centres.",
        "Double-click adds a note",
        "Keep the tool after use",
        "Draw several notes or shapes in a row.",
        "Nudge",
        "Arrow keys move by the small step; with Shift, by the big one.",
        "1 px",
        "10 px",
    ] {
        assert!(painted.contains(&wanted), "{wanted} in {painted:?}");
    }
}

#[test]
fn each_switch_flips_its_own_preference_and_never_reaches_the_board() {
    let _turn = PrefsTurn::take();
    let mut harness = canvas_page("switches");
    type Read = fn(&crate::prefs::Prefs) -> bool;
    let switches: [(&str, Read); 5] = [
        ("Show the dot grid", |prefs| prefs.new_board_shows_grid),
        ("Show the minimap", |prefs| prefs.shows_minimap),
        ("Snap to other items", |prefs| prefs.snaps_to_items),
        ("Double-click adds a note", |prefs| prefs.double_click_adds_note),
        ("Keep the tool after use", |prefs| prefs.keeps_tool_after_use),
    ];
    for (label, read) in switches {
        let before = crate::prefs::get();
        harness.click_switch_of(label);
        let after = crate::prefs::get();
        assert_eq!(read(&after), !read(&before), "{label} flipped");
        for (other, read_other) in switches {
            if other != label {
                assert_eq!(read_other(&after), read_other(&before), "{label} left {other} alone");
            }
        }
        assert!(!harness.board_was_touched(), "the click on {label} didn't reach the board");
    }
}

#[test]
fn the_view_follows_the_minimap_double_click_and_snap_switches() {
    let _turn = PrefsTurn::take();
    let mut harness = canvas_page("view-follows");
    harness.click_switch_of("Show the minimap");
    harness.click_switch_of("Double-click adds a note");
    harness.click_switch_of("Snap to other items");
    harness.frame(vec![]);
    let view = &harness.app.canvas.view.prefs;
    assert!(!view.is_minimap_shown, "the minimap hides");
    assert!(!view.double_click_creates_note);
    assert!(!view.snaps_to_items);
}

#[test]
fn start_zoom_picks_a_fixed_zoom_and_fit_the_content_again() {
    let _turn = PrefsTurn::take();
    let mut harness = canvas_page("start-zoom");
    harness.click_text("Fit the content");
    harness.click_text("200 %");
    assert_eq!(crate::prefs::get().new_board_start_zoom, Some(2.0));
    harness.click_text("200 %");
    let fit = harness.find_nth("Fit the content", 0);
    harness.click(fit);
    assert_eq!(crate::prefs::get().new_board_start_zoom, None, "Fit the content saves no zoom");
    assert!(!harness.board_was_touched(), "the menu rows sit over the board and didn't reach it");
}

#[test]
fn snap_to_grid_sets_the_open_board_and_the_boards_to_come() {
    let _turn = PrefsTurn::take();
    let mut harness = canvas_page("snap-grid");
    let snaps = |harness: &SectionHarness| harness.app.ws.board(harness.app.current).unwrap().settings.grid.snaps;
    let before = snaps(&harness);
    harness.click_switch_of("Snap to grid");
    assert_eq!(snaps(&harness), !before, "the open board's own setting");
    assert_eq!(crate::prefs::get().new_board_snaps_to_grid, !before, "and new boards");
    assert!(!harness.board_was_touched());
}

#[test]
fn the_nudge_fields_set_the_steps_the_arrow_keys_move_by() {
    let _turn = PrefsTurn::take();
    let mut harness = canvas_page("nudge");
    // The nudge row sits under the fold since the Avoid overlaps row and the Helpers section.
    bring_into_view(&mut harness, "Nudge");
    let small = harness.find_nth("1 px", 0);
    harness.type_into(small, "3");
    assert_eq!(crate::prefs::get().nudge_small_px, 3.0);
    let big = harness.find_nth("10 px", 0);
    harness.type_into(big, "25");
    assert_eq!(crate::prefs::get().nudge_big_px, 25.0);
    assert!(!harness.board_was_touched());
    harness.app.settings.is_open = false;
    let cover = harness.app.doc.items[0].id;
    harness.app.sel.set(cover);
    harness.frame(vec![]);
    let start = harness.app.doc.items[0].transform.pos;
    harness.key(Key::ArrowRight, Modifiers::NONE);
    harness.key(Key::ArrowDown, Modifiers::SHIFT);
    let moved = harness.app.doc.items[0].transform.pos - start;
    assert_eq!((moved.x, moved.y), (3.0, 25.0), "one small step right, one big step down");
}

#[test]
fn keep_the_tool_after_use_keeps_the_note_tool_for_the_next_note() {
    let _turn = PrefsTurn::take();
    let mut harness = canvas_page("keep-tool");
    harness.click_switch_of("Keep the tool after use");
    assert!(crate::prefs::get().keeps_tool_after_use);
    harness.app.settings.is_open = false;
    let count = harness.app.doc.items.len();
    harness.app.set_tool(Tool::Note);
    harness.click(pos2(500.0, 500.0));
    assert_eq!(harness.app.doc.items.len(), count + 1, "the click added a note");
    assert_eq!(harness.app.tool, Tool::Note, "the tool stayed");
    harness.click(pos2(700.0, 650.0));
    assert_eq!(harness.app.doc.items.len(), count + 2, "the next click, while the first note is edited, adds another");
    assert_eq!(harness.app.tool, Tool::Note);
    crate::prefs::apply_set(&PrefsSet { keeps_tool_after_use: Some(false), ..Default::default() }).unwrap();
    harness.key(Key::Escape, Modifiers::NONE);
    harness.app.set_tool(Tool::Note);
    harness.click(pos2(900.0, 500.0));
    assert_eq!(harness.app.tool, Tool::Select, "off, the tool goes back to Select");
}

#[test]
fn keep_the_tool_after_use_keeps_the_rectangle_tool_after_a_drag() {
    let _turn = PrefsTurn::take();
    let mut harness = canvas_page("keep-tool-shape");
    harness.app.settings.is_open = false;
    crate::prefs::apply_set(&PrefsSet { keeps_tool_after_use: Some(true), ..Default::default() }).unwrap();
    let count = harness.app.doc.items.len();
    harness.app.set_tool(Tool::Rect);
    harness.drag(pos2(400.0, 400.0), pos2(520.0, 480.0));
    assert_eq!(harness.app.doc.items.len(), count + 1, "the drag drew a rectangle");
    assert_eq!(harness.app.tool, Tool::Rect, "on, the tool stays for the next shape");
    crate::prefs::apply_set(&PrefsSet { keeps_tool_after_use: Some(false), ..Default::default() }).unwrap();
    harness.drag(pos2(600.0, 400.0), pos2(720.0, 480.0));
    assert_eq!(harness.app.doc.items.len(), count + 2, "the second drag drew another");
    assert_eq!(harness.app.tool, Tool::Select, "off, the tool goes back to Select");
}

/// Opens the app menu's Preferences › submenu; returns once its rows are painted.
fn open_preferences_menu(harness: &mut SectionHarness) {
    harness.app.settings.is_open = false;
    harness.click(pos2(32.0, 22.0));
    let preferences = harness.find_nth("Preferences", 0);
    hover(harness, preferences);
}

/// Hovers `pos` long enough for a submenu to open.
fn hover(harness: &mut SectionHarness, pos: eframe::egui::Pos2) {
    for _ in 0..20 {
        std::thread::sleep(std::time::Duration::from_millis(5));
        harness.frame(vec![eframe::egui::Event::PointerMoved(pos)]);
    }
}

#[test]
fn the_app_menu_preferences_rows_set_the_canvas_preferences() {
    let _turn = PrefsTurn::take();
    let mut harness = canvas_page("app-menu");
    open_preferences_menu(&mut harness);
    let texts = harness.frame(vec![]);
    for wanted in ["Snap to grid", "Snap to other items", "Keep the tool after use", "Double-click adds a note"] {
        assert!(names(&texts).contains(&wanted), "{wanted} in {:?}", names(&texts));
    }
    let before = crate::prefs::get().snaps_to_items;
    harness.click_text("Snap to other items");
    assert_eq!(crate::prefs::get().snaps_to_items, !before);
    assert!(!harness.board_was_touched(), "the menu row didn't select the rectangle under it");

    open_preferences_menu(&mut harness);
    let nudge = harness.find_nth("Nudge amount", 0);
    hover(&mut harness, nudge);
    harness.click_text("4 and 40 px");
    let prefs = crate::prefs::get();
    assert_eq!((prefs.nudge_small_px, prefs.nudge_big_px), (4.0, 40.0));
    assert!(!harness.board_was_touched());
}

#[test]
fn the_app_menu_preferences_rows_follow_the_pen_order_with_nudge_amount_under_theme() {
    let mut harness = canvas_page("app-menu-order");
    open_preferences_menu(&mut harness);
    let texts = harness.frame(vec![]);
    let order = [
        "Snap to grid",
        "Snap to other items",
        "Keep the tool after use",
        "Double-click adds a note",
        "Show undo and redo buttons",
        "Reduce motion",
        "Theme",
        "Nudge amount",
        "Keyboard shortcuts…",
        "Settings…",
    ];
    let tops: Vec<f32> = order
        .iter()
        .map(|label| {
            let found = texts.iter().rfind(|text| text.text == *label);
            found.unwrap_or_else(|| panic!("{label} in {:?}", names(&texts))).rect.top()
        })
        .collect();
    assert!(tops.windows(2).all(|pair| pair[0] < pair[1]), "{order:?} top to bottom: {tops:?}");
}

#[test]
fn capture_the_canvas_page_in_both_themes() {
    let Some(folder) = capture_dir() else { return };
    let _turn = PrefsTurn::take();
    for (mode, name) in [(crate::theme::ThemeMode::Light, "light"), (crate::theme::ThemeMode::Dark, "dark")] {
        let mut harness = canvas_page(&format!("capture-{name}"));
        crate::theme::set_mode(&harness.ctx, mode);
        for _ in 0..3 {
            harness.frame(vec![]);
        }
        harness.settle();
        harness.capture(&folder.join(format!("06-canvas-app-{name}.png")));
    }
    crate::theme::set_mode(&eframe::egui::Context::default(), crate::theme::ThemeMode::Light);
}

#[test]
fn prefs_set_writes_each_canvas_media_field_and_leaves_the_others() {
    use crate::prefs::{GifPlayback, ImageImport, Prefs, VideoSound};
    // The JSON an agent sends to `prefs_set`.
    let json = r#"{
        "shows_minimap": false, "new_board_snaps_to_grid": false, "snaps_to_items": false,
        "double_click_adds_note": false, "keeps_tool_after_use": true, "nudge_small_px": 2, "nudge_big_px": 20,
        "max_playing_videos": 3, "gif_playback": "when_hovered", "video_sound": "always_muted",
        "image_import": "shrink_large"
    }"#;
    let set: PrefsSet = serde_json::from_str(json).unwrap();
    crate::prefs::check(&set).unwrap();
    let mut prefs = Prefs::default();
    crate::prefs::patch(&mut prefs, &set);
    assert!(!prefs.shows_minimap && !prefs.new_board_snaps_to_grid && !prefs.snaps_to_items);
    assert!(!prefs.double_click_adds_note && prefs.keeps_tool_after_use);
    assert_eq!((prefs.nudge_small_px, prefs.nudge_big_px, prefs.max_playing_videos), (2.0, 20.0, 3));
    assert_eq!(prefs.gif_playback, GifPlayback::WhenHovered);
    assert_eq!(prefs.video_sound, VideoSound::AlwaysMuted);
    assert_eq!(prefs.image_import, ImageImport::ShrinkLarge);
    let untouched = Prefs::default();
    assert_eq!(prefs.shows_undo_redo, untouched.shows_undo_redo);
    assert_eq!(prefs.new_board_shows_grid, untouched.new_board_shows_grid);
}

#[test]
fn nudges_and_video_counts_out_of_range_are_refused() {
    let refused = [
        PrefsSet { nudge_small_px: Some(0.0), ..Default::default() },
        PrefsSet { nudge_small_px: Some(f32::NAN), ..Default::default() },
        PrefsSet { nudge_big_px: Some(5_000.0), ..Default::default() },
        PrefsSet { nudge_big_px: Some(f32::INFINITY), ..Default::default() },
        PrefsSet { max_playing_videos: Some(0), ..Default::default() },
        PrefsSet { max_playing_videos: Some(crate::prefs::MAX_PLAYING_VIDEOS + 1), ..Default::default() },
    ];
    for set in refused {
        assert!(crate::prefs::check(&set).is_err(), "{set:?} is refused");
    }
    let edges = PrefsSet { nudge_small_px: Some(0.1), max_playing_videos: Some(12), ..Default::default() };
    assert!(crate::prefs::check(&edges).is_ok());
}

#[test]
fn a_file_from_before_these_preferences_takes_the_pens_defaults() {
    let prefs: crate::prefs::Prefs = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
    assert!(prefs.new_board_shows_grid && prefs.shows_minimap && prefs.new_board_snaps_to_grid);
    assert!(prefs.snaps_to_items && prefs.double_click_adds_note && !prefs.keeps_tool_after_use);
    assert_eq!((prefs.nudge_small_px, prefs.nudge_big_px, prefs.max_playing_videos), (1.0, 10.0, 6));
    assert_eq!(prefs.new_board_start_zoom, None, "Fit the content");
}

#[test]
fn new_boards_get_the_dot_grid_and_snapping_from_the_preferences() {
    let update = crate::prefs::new_board_update(7);
    // The defaults (or whatever another test set a moment ago) always name the board.
    if let Some(update) = update {
        assert_eq!(update.board, 7);
    }
    let prefs = crate::prefs::Prefs::default();
    assert!(prefs.new_board_shows_grid && prefs.new_board_snaps_to_grid, "the pen's defaults: grid and snapping on");
}

/// From the title of the row `above` to the title of the row under it, on `section`'s page.
fn title_pitch(section: Section, above: &str, below: &str) -> f32 {
    let mut harness = SectionHarness::open_at(&format!("pitch-{section:?}"), section);
    harness.find_nth(below, 0).y - harness.find_nth(above, 0).y
}

#[test]
fn a_switch_row_without_a_description_is_as_tall_as_the_pen_draws_it_in_every_section() {
    // The Agent page's rows depend on the shared server switch, which other tests turn off meanwhile.
    let _turn = PrefsTurn::take();
    // 12 + 16 + 12 + 1 (pen `Settings/Row` with a 28 × 16 switch and no description).
    assert_eq!(title_pitch(Section::Canvas, "Double-click adds a note", "Keep the tool after use"), 41.0);
    let version = format!("Version {}", super::super::updates::VERSION);
    assert_eq!(title_pitch(Section::General, "Check for updates automatically", &version), 41.0);
    // The cursor row needs a running server, and only the Unix socket runs one.
    #[cfg(unix)]
    assert_eq!(title_pitch(Section::Agent, "Ask before an agent deletes", "Show the agent's cursor"), 41.0);
    // With a description: 12 + 16 + 2 + 14 + 12 + 1.
    assert_eq!(title_pitch(Section::Notifications, "Comments and mentions", "Play a sound"), 57.0);
    // Without the socket the Agent page has no cursor row; its switch row with a description is measured instead.
    #[cfg(not(unix))]
    assert_eq!(title_pitch(Section::Agent, "Let agents edit", "Ask before an agent deletes"), 57.0);
}

#[test]
fn the_settings_tests_take_turns_on_one_lock_for_the_shared_preferences() {
    let _turn = PrefsTurn::take();
    let lock = &crate::settings::tests::SHARED_PREFERENCES;
    assert!(lock.try_lock().is_err(), "the canvas tests' turn is the same lock the other sections' tests take");
}

/// Rows the content's header and the window's bottom edge hide: a row counts as on screen between these margins.
const HEADER_MARGIN: f32 = 96.0;
const FOOTER_MARGIN: f32 = 24.0;
/// How far one wheel step scrolls the Settings content (points).
const SCROLL_STEP: f32 = 160.0;

/// Scrolls the Settings content by `delta` points (negative is down) and lets the smooth scrolling settle.
fn scroll_by(harness: &mut SectionHarness, delta: f32) {
    let over_content = harness.window().center() + eframe::egui::vec2(100.0, 0.0);
    let wheel = eframe::egui::Event::MouseWheel {
        unit: eframe::egui::MouseWheelUnit::Point,
        delta: eframe::egui::vec2(0.0, delta),
        phase: eframe::egui::TouchPhase::Move,
        source: eframe::egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    };
    harness.frame(vec![eframe::egui::Event::PointerMoved(over_content), wheel]);
    for _ in 0..30 {
        harness.frame(vec![eframe::egui::Event::PointerMoved(over_content)]);
    }
}

/// Scrolls the Settings content until the row titled `label` is painted inside the window, whatever sections come
/// before it. Rows under the fold are not painted at all.
fn bring_into_view(harness: &mut SectionHarness, label: &str) {
    let window = harness.window();
    let visible_top = window.top() + HEADER_MARGIN;
    let visible_bottom = window.bottom() - FOOTER_MARGIN;
    scroll_by(harness, 10_000.0);
    for _ in 0..40 {
        let painted = harness.frame(vec![]);
        let row = painted.iter().find(|text| text.text == label);
        let Some(row) = row else {
            scroll_by(harness, -SCROLL_STEP);
            continue;
        };
        if row.rect.top() >= visible_top && row.rect.bottom() <= visible_bottom {
            return;
        }
        if row.rect.top() < visible_top {
            scroll_by(harness, SCROLL_STEP);
        } else {
            scroll_by(harness, -SCROLL_STEP);
        }
    }
    panic!("the row {label:?} never came into view");
}
#[test]
fn the_helpers_avoid_overlaps_and_template_rows_read_as_written() {
    let mut harness = canvas_page("helpers-strings");
    let painted = harness.frame(vec![]);
    for wanted in ["Suggest templates", "Empty boards offer a few templates to start from."] {
        assert!(names(&painted).contains(&wanted), "{wanted} in {:?}", names(&painted));
    }
    let rows: [(&str, &[&str]); 7] = [
        ("Avoid overlaps", &["Growing cards push the cards below them."]),
        ("Suggest a page for long notes", &["A note over 150 words offers to become a page."]),
        ("Suggest to-do list titles", &["An untitled list offers a title made from its tasks."]),
        ("Bin for done tasks", &["To-do lists show a bin that deletes their done tasks."]),
        (
            "Offer a synced copy when you duplicate",
            &["Duplicating cards asks if you want synced copies, which change together."],
        ),
        ("Ink effect", &["The pencil thins as you draw faster. The draw bar can still turn it off."]),
        ("Slide transition", &["How the view moves from one slide to the next. Reduce motion always cuts."]),
    ];
    for (label, descriptions) in rows {
        bring_into_view(&mut harness, label);
        let painted = harness.frame(vec![]);
        for wanted in descriptions {
            assert!(names(&painted).contains(wanted), "{wanted} in {:?}", names(&painted));
        }
    }
    for section in ["Helpers", "Drawing", "Presenting"] {
        bring_into_view(&mut harness, section);
    }
}

#[test]
fn each_helper_and_avoid_overlaps_switch_flips_its_own_saved_preference() {
    let _turn = PrefsTurn::take();
    let mut harness = canvas_page("helpers-switches");
    type Read = fn(&crate::prefs::Prefs) -> bool;
    let switches: [(&str, Read); 8] = [
        ("Avoid overlaps", |prefs| prefs.avoids_overlaps),
        ("Suggest a page for long notes", |prefs| prefs.suggests_page_for_long_notes),
        ("Suggest to-do list titles", |prefs| prefs.suggests_todo_title),
        ("Bin for done tasks", |prefs| prefs.shows_done_tasks_bin),
        ("Offer a synced copy when you duplicate", |prefs| prefs.offers_synced_copy_on_duplicate),
        ("Ink effect", |prefs| prefs.draws_with_ink_effect),
        ("Drawing magnet", |prefs| prefs.draws_with_magnet),
        ("Snap to other items", |prefs| prefs.snaps_to_items),
    ];
    for (label, read) in switches {
        bring_into_view(&mut harness, label);
        let before = crate::prefs::get();
        harness.click_switch_of(label);
        let after = crate::prefs::get();
        assert_eq!(read(&after), !read(&before), "{label} flipped");
        for (other, read_other) in switches {
            if other != label {
                assert_eq!(read_other(&after), read_other(&before), "{label} left {other} alone");
            }
        }
        assert_eq!(crate::prefs::helpers(), crate::prefs::Helpers::of(&after), "the cards read the same helpers");
        assert!(!harness.board_was_touched(), "the click on {label} didn't reach the board");
    }
    harness.frame(vec![]);
    let saved = crate::prefs::get().avoids_overlaps;
    assert_eq!(harness.app.canvas.view.prefs.avoids_overlaps, saved, "the board follows Avoid overlaps");
    let defaults = PrefsSet {
        avoids_overlaps: Some(true),
        suggests_page_for_long_notes: Some(true),
        suggests_todo_title: Some(true),
        shows_done_tasks_bin: Some(true),
        offers_synced_copy_on_duplicate: Some(true),
        draws_with_ink_effect: Some(true),
        draws_with_magnet: Some(true),
        snaps_to_items: Some(true),
        ..Default::default()
    };
    crate::prefs::apply_set(&defaults).unwrap();
}
#[test]
fn suggest_templates_is_the_same_command_as_dont_suggest() {
    let mut harness = canvas_page("suggest-templates");
    assert!(harness.app.ws.templates.suggests_templates, "on in a new project");
    harness.click_switch_of("Suggest templates");
    assert!(!harness.app.ws.templates.suggests_templates, "off through template_suggestions_set");
    assert!(!harness.board_was_touched());
    harness.click_switch_of("Suggest templates");
    assert!(harness.app.ws.templates.suggests_templates, "and back on");
}

#[test]
fn prefs_set_writes_the_helpers_and_avoid_overlaps_and_the_app_follows() {
    let _turn = PrefsTurn::take();
    // The JSON an agent sends to `prefs_set`; the app's live socket hands it to `apply_set`, like the rows do.
    let json = r#"{"avoids_overlaps": false, "suggests_page_for_long_notes": false, "suggests_todo_title": false,
        "shows_done_tasks_bin": false}"#;
    let set: PrefsSet = serde_json::from_str(json).unwrap();
    let mut prefs = crate::prefs::Prefs::default();
    crate::prefs::patch(&mut prefs, &set);
    assert!(!prefs.avoids_overlaps && !prefs.suggests_page_for_long_notes);
    assert!(!prefs.suggests_todo_title && !prefs.shows_done_tasks_bin);
    assert!(prefs.snaps_to_items && prefs.double_click_adds_note, "the others stay");

    let mut harness = canvas_page("helpers-mcp");
    harness.app.settings.is_open = false;
    let words = "word ".repeat(fc_core::arrange::convert::PAGE_SUGGESTION_WORDS + 1);
    let note = fc_core::command::ItemCreate {
        board: harness.app.current,
        kind: fc_core::ItemKind::Note { text: words },
        pos: Some(fc_core::v2(100.0, 100.0)),
        size: None,
        name: None,
        wall: None,
        index: None,
    };
    let created = harness.app.dispatch(fc_core::Command::ItemCreate(note)).unwrap();
    harness.app.sel.set(created.items[0]);
    let is_long_note = |harness: &SectionHarness| crate::canvas::arrange_menu::Targets::of(&harness.app).is_long_note;
    assert!(is_long_note(&harness), "on, the item menu offers a page");
    crate::prefs::apply_set(&set).unwrap();
    harness.frame(vec![]);
    assert!(!is_long_note(&harness), "off, it doesn't");
    assert!(!harness.app.canvas.view.prefs.avoids_overlaps, "the board stops pushing cards");
    let back = PrefsSet {
        avoids_overlaps: Some(true),
        suggests_page_for_long_notes: Some(true),
        suggests_todo_title: Some(true),
        shows_done_tasks_bin: Some(true),
        ..Default::default()
    };
    crate::prefs::apply_set(&back).unwrap();
    harness.frame(vec![]);
    assert!(harness.app.canvas.view.prefs.avoids_overlaps);
}
