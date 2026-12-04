//! Headless layout tests: a real egui context with the app's fonts, no window.

use super::cache::{LayoutCache, scale_step};
use super::layout::{HitTarget, LayoutParams, Mode, RichLayout, layout};
use super::look::RichLook;
use eframe::egui::{self, Pos2, pos2};
use fc_core::richtext::LinkTarget;
use std::sync::Arc;

/// A context with the app's fonts (they load one frame after `theme::apply`) and no window.
fn context() -> egui::Context {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    // No renderer in tests: clear the texture uploads each frame.
    ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
    ctx
}

/// Runs `body` inside the next frame of `ctx`.
fn next_frame<R>(ctx: &egui::Context, body: impl FnOnce(&egui::Context) -> R) -> R {
    let mut body = Some(body);
    let mut result = None;
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        if let Some(body) = body.take() {
            result = Some(body(ui.ctx()));
        }
    });
    output.textures_delta.clear();
    result.expect("the frame ran")
}

/// Runs `body` inside a frame of a fresh context with the app's fonts.
fn in_frame<R>(body: impl FnOnce(&egui::Context) -> R) -> R {
    next_frame(&context(), body)
}

fn params(width: f32) -> LayoutParams {
    LayoutParams { width, scale: 1.0, look: RichLook::default() }
}

fn display(ctx: &egui::Context, source: &str) -> RichLayout {
    layout(ctx, source, &params(400.0), Mode::Display)
}

/// Like [`params`], for the text of a page, where a video line keeps its box.
fn document_params(width: f32) -> LayoutParams {
    LayoutParams { width, scale: 1.0, look: RichLook { is_document: true, ..RichLook::default() } }
}

fn display_document(ctx: &egui::Context, source: &str) -> RichLayout {
    layout(ctx, source, &document_params(400.0), Mode::Display)
}

/// Width of the widest row, in layout points.
fn text_width(laid_out: &RichLayout) -> f32 {
    laid_out.galley.rows.iter().map(|row| row.rect().right()).fold(0.0, f32::max)
}

#[test]
fn the_galley_holds_the_whole_source_so_the_editor_can_map_its_caret() {
    in_frame(|ctx| {
        let source = "# Title\n- **bold** item\n```\ncode\n```\n|a|b|\n|-|-|\n|1|2|";
        let laid_out = display(ctx, source);
        assert_eq!(laid_out.galley.text(), source);
        let rows = &laid_out.galley.rows;
        let glyphs: usize = rows.iter().map(|row| row.glyphs.len() + usize::from(row.ends_with_newline)).sum();
        assert_eq!(glyphs, source.chars().count());
    });
}

#[test]
fn hidden_markup_takes_no_visible_room() {
    in_frame(|ctx| {
        let marked = text_width(&display(ctx, "**bold** and *it*"));
        let plain = text_width(&display(ctx, "bold and it"));
        // Bold glyphs are a bit wider than regular ones; the hidden markers add well under a point.
        assert!((marked - plain).abs() < plain * 0.1, "{marked} vs {plain}");
    });
}

#[test]
fn the_editor_never_shows_markup_even_around_the_caret() {
    in_frame(|ctx| {
        // The owner: "no se tiene que ver que es **" (2026-12-03). The stars and the heading's `# ` take no room,
        // with the caret inside them or not, exactly as on the card.
        for source in ["**bold** rest", "# Heading"] {
            let inside = layout(ctx, source, &params(400.0), Mode::Edit { caret: 3 });
            let outside = layout(ctx, source, &params(400.0), Mode::Edit { caret: source.len() });
            let card = display(ctx, source);
            assert!((text_width(&inside) - text_width(&outside)).abs() < 0.5, "{source}");
            assert!((text_width(&inside) - text_width(&card)).abs() < 0.5, "{source}");
        }
    });
}

#[test]
fn headings_are_taller_than_body_text_and_small_text_is_shorter() {
    in_frame(|ctx| {
        let body = display(ctx, "text").height();
        assert!(display(ctx, "# text").height() > body);
        assert!(display(ctx, "-# text").height() < body);
    });
}

#[test]
fn a_closed_toggle_folds_its_content_on_cards_but_not_in_the_editor() {
    in_frame(|ctx| {
        let closed = "::: More\nline one\nline two\n:::";
        let open = ":::+ More\nline one\nline two\n:::";
        assert!(display(ctx, closed).height() < display(ctx, open).height());
        let editing = layout(ctx, closed, &params(400.0), Mode::Edit { caret: 0 });
        assert!(editing.height() > display(ctx, closed).height());
    });
}

#[test]
fn indented_and_centred_lines_start_further_right() {
    in_frame(|ctx| {
        let first_x = |source: &str| display(ctx, source).galley.rows[0].pos.x;
        assert!(first_x("  text") > first_x("text"));
        assert!(first_x("- text") > first_x("text"));
        assert!(first_x("text {.center}") > first_x("  text"));
    });
}

#[test]
fn wrapped_list_items_keep_a_hanging_indent() {
    in_frame(|ctx| {
        let long = format!("- {}", "word ".repeat(40));
        let laid_out = layout(ctx, &long, &params(200.0), Mode::Display);
        assert!(laid_out.galley.rows.len() > 1);
        let xs: Vec<f32> = laid_out.galley.rows.iter().map(|row| row.pos.x).collect();
        assert!(xs.iter().all(|&x| (x - xs[0]).abs() < 0.5), "{xs:?}");
        assert!(xs[0] > 0.0);
    });
}

#[test]
fn checkboxes_toggles_and_links_are_click_targets() {
    in_frame(|ctx| {
        let laid_out = display(ctx, "- [ ] task\n::: More\n:::\n[site](https://example.com)");
        let origin = Pos2::ZERO;
        let first_row = laid_out.galley.rows[0].rect();
        let check = pos2(first_row.left() - 10.0, first_row.center().y);
        assert_eq!(laid_out.hit(origin, check), Some(&HitTarget::Check { line: 0 }));
        let toggle_row = laid_out.galley.rows[1].rect();
        let on_arrow = pos2(toggle_row.left() - 10.0, toggle_row.center().y);
        assert_eq!(laid_out.hit(origin, on_arrow), Some(&HitTarget::Fold { line: 1 }));
        let link_row = laid_out.galley.rows.last().expect("rows").rect();
        let on_link = pos2(link_row.left() + 8.0, link_row.center().y);
        let site = HitTarget::Link(LinkTarget::Url { url: "https://example.com".into() });
        assert_eq!(laid_out.hit(origin, on_link), Some(&site));
        assert_eq!(laid_out.hit(origin, pos2(390.0, link_row.center().y)), None);
    });
}

#[test]
fn a_code_block_on_a_card_is_its_code_plus_box_padding() {
    in_frame(|ctx| {
        let code = display(ctx, "```\nline\n```").height();
        let text = display(ctx, "line").height();
        assert!(code > text && code < text + 24.0, "{code} vs {text}");
    });
}

#[test]
fn the_cache_reuses_layouts_within_a_zoom_step_and_relays_out_across_steps() {
    in_frame(|ctx| {
        let mut cache = LayoutCache::default();
        let at = |scale: f32| LayoutParams { scale, ..params(200.0) };
        let first = cache.get(ctx, "note", &at(1.0));
        assert!(Arc::ptr_eq(&first, &cache.get(ctx, "note", &at(1.01))));
        assert_eq!(scale_step(1.0), scale_step(1.01));
        assert!(!Arc::ptr_eq(&first, &cache.get(ctx, "note", &at(1.2))));
        assert!(!Arc::ptr_eq(&first, &cache.get(ctx, "other", &at(1.0))));
        assert_eq!(cache.len(), 3);
    });
}

#[test]
fn a_frame_lays_out_texts_until_its_time_is_spent_and_the_rest_wait_for_the_next_frame() {
    let ctx = context();
    let mut cache = LayoutCache::default();
    cache.set_layout_budget(std::time::Duration::ZERO);
    let sources = ["aaaa", "bbbb", "cccc"];
    let ask = |ctx: &egui::Context, cache: &mut LayoutCache| {
        sources.map(|source| cache.get_within_budget(ctx, source, &params(200.0)))
    };
    let laid_out = |asked: [Option<Arc<RichLayout>>; 3]| asked.iter().filter(|found| found.is_some()).count();
    assert_eq!(laid_out(next_frame(&ctx, |ctx| ask(ctx, &mut cache))), 1, "a frame always makes one layout");
    assert_eq!(laid_out(next_frame(&ctx, |ctx| ask(ctx, &mut cache))), 2, "the first stays cached, one more is made");
    assert_eq!(laid_out(next_frame(&ctx, |ctx| ask(ctx, &mut cache))), 3);
    assert_eq!(cache.len(), 3);
}

#[test]
fn a_cached_layout_costs_a_frame_no_layout_time() {
    let ctx = context();
    let mut cache = LayoutCache::default();
    next_frame(&ctx, |ctx| cache.get(ctx, "note", &params(200.0)));
    cache.set_layout_budget(std::time::Duration::ZERO);
    let (again, other) = next_frame(&ctx, |ctx| {
        let again = cache.get_within_budget(ctx, "note", &params(200.0));
        // Nothing was spent by the cached one, so the first new text of the frame is still laid out.
        (again, cache.get_within_budget(ctx, "other", &params(200.0)))
    });
    assert!(again.is_some() && other.is_some());
}

#[test]
fn a_text_whose_layout_waits_is_drawn_from_another_scale_scaled_to_the_wanted_size() {
    let ctx = context();
    let mut cache = LayoutCache::default();
    let at = |scale: f32| LayoutParams { scale, ..params(200.0) };
    let before = next_frame(&ctx, |ctx| cache.get(ctx, "note", &at(1.0)));
    cache.set_layout_budget(std::time::Duration::ZERO);
    // The zoom moved two steps. Another card took the frame's layout time first.
    let (stand_in, nothing) = next_frame(&ctx, |ctx| {
        cache.get(ctx, "other", &at(1.1));
        (cache.display(ctx, "note", &at(1.1)), cache.display(ctx, "never seen", &at(1.1)))
    });
    assert_eq!(scale_step(1.1) - scale_step(1.0), 2);
    let stand_in = stand_in.expect("the reference stands in");
    assert!(Arc::ptr_eq(&before, &stand_in.layout));
    assert!((stand_in.factor - 1.1).abs() < 1e-4, "drawn at the wanted size: {}", stand_in.factor);
    assert!(!stand_in.is_settled, "a stand-in is drawn scaled");
    assert!(nothing.is_none(), "a text that was never laid out has no stand-in");
    let wanted = next_frame(&ctx, |ctx| cache.display(ctx, "note", &at(1.1))).expect("laid out now");
    assert!(!Arc::ptr_eq(&before, &wanted.layout), "the next frame lays out the wanted scale");
}

#[test]
fn a_layout_at_any_zoom_makes_the_reference_the_card_is_measured_by() {
    let ctx = context();
    let mut cache = LayoutCache::default();
    let at = |scale: f32| LayoutParams { scale, ..params(200.0) };
    next_frame(&ctx, |ctx| cache.get(ctx, "note", &at(1.2)));
    cache.set_layout_budget(std::time::Duration::ZERO);
    let measured = next_frame(&ctx, |ctx| {
        cache.get(ctx, "other", &at(1.0));
        cache.get_within_budget(ctx, "note", &at(1.0))
    });
    let measured = measured.expect("the reference was made with the zoomed layout");
    assert_eq!(measured.scale, 1.0);
}

#[test]
fn the_cache_drops_the_least_recent_layouts_past_its_budget() {
    let ctx = context();
    let mut cache = LayoutCache::with_budget(10, 100);
    for source in ["aaaa", "bbbb", "cccc"] {
        next_frame(&ctx, |ctx| cache.get(ctx, source, &params(200.0)));
    }
    assert_eq!(cache.len(), 2, "12 bytes over a 10 byte budget: the oldest goes");
    assert_eq!(cache.cached_bytes(), 8);
    let mut by_count = LayoutCache::with_budget(1_000, 2);
    for source in ["a", "b", "c"] {
        next_frame(&ctx, |ctx| by_count.get(ctx, source, &params(200.0)));
    }
    assert_eq!(by_count.len(), 2);
}

#[test]
fn the_cache_keeps_every_layout_drawn_this_frame_even_past_its_budget() {
    let ctx = context();
    let mut cache = LayoutCache::with_budget(10, 2);
    let sources = ["aaaa", "bbbb", "cccc", "dddd"];
    let first = next_frame(&ctx, |ctx| sources.map(|source| cache.get(ctx, source, &params(200.0))));
    assert_eq!(cache.len(), 4, "more text on screen than the budget: no card evicts another");
    let again = next_frame(&ctx, |ctx| sources.map(|source| cache.get(ctx, source, &params(200.0))));
    assert!(first.iter().zip(&again).all(|(a, b)| Arc::ptr_eq(a, b)), "the next frame reuses every layout");
    next_frame(&ctx, |ctx| cache.get(ctx, "eeee", &params(200.0)));
    assert_eq!(cache.len(), 2, "a later frame trims back to the budget");
}

#[test]
fn the_cache_drops_its_layouts_when_egui_rebuilds_the_font_atlas() {
    use egui::epaint::text::{FontData, FontInsert, FontPriority, InsertFontFamily};
    let ctx = context();
    let mut cache = LayoutCache::default();
    let before = next_frame(&ctx, |ctx| cache.get(ctx, "note", &params(200.0)));
    // A font card loading a face adds a font, which gives egui a new atlas.
    let family = InsertFontFamily { family: egui::FontFamily::Name("Sample".into()), priority: FontPriority::Lowest };
    let data = FontData::from_static(crate::theme::INTER_REGULAR);
    ctx.add_font(FontInsert::new("sample-face", data, vec![family]));
    next_frame(&ctx, |_| ());
    let after = next_frame(&ctx, |ctx| cache.get(ctx, "note", &params(200.0)));
    assert!(!Arc::ptr_eq(&before, &after), "a layout from the old atlas would draw scrambled glyphs");
}

#[test]
fn every_block_style_lays_out_without_panicking() {
    in_frame(|ctx| {
        let source = "# H1\n## H2\n### H3\n-# small\n> quote\n! info\n!warning w\n!success s\n!error e\n- a\n  * b\n\
                      1. one\n2. two\n- [ ] todo\n- [x] done\n---\n```rust\nfn x() {}\n```\n:::+ T\ninside\n:::\n\
                      | a | b |\n| :-: | --: |\n| 1 | 2 |\n\
                      **b** *i* ++u++ ~~s~~ `c` [l](u) [r]{color=red highlight=mint} @me #tag";
        for mode in [Mode::Display, Mode::Edit { caret: 0 }, Mode::Edit { caret: source.len() }] {
            let laid_out = layout(ctx, source, &params(320.0), mode);
            assert!(laid_out.height() > 100.0);
        }
        let empty = display(ctx, "");
        assert!(empty.height() > 0.0, "an empty note still has one line");
    });
}

#[test]
fn the_joined_galley_has_sections_so_egui_paints_it() {
    in_frame(|ctx| {
        let laid_out = display(ctx, "one\ntwo");
        assert!(!laid_out.galley.is_empty(), "egui skips galleys whose job has no sections");
        assert_eq!(laid_out.galley.job.text, "one\ntwo");
    });
}

/// Drives a [`RichEditor`](super::editor::RichEditor) frame by frame with synthetic input.
struct EditorHarness {
    ctx: egui::Context,
    source: String,
    time: f64,
}

impl EditorHarness {
    fn new(source: &str) -> Self {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut harness = EditorHarness { ctx, source: source.to_owned(), time: 0.0 };
        harness.frame(vec![]);
        harness.ctx.memory_mut(|memory| memory.request_focus(Self::id()));
        harness.frame(vec![]);
        harness.set_caret(harness.source.len());
        harness.frame(vec![]);
        harness
    }

    fn id() -> egui::Id {
        egui::Id::unique("rich_text_editor_test")
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        self.time += 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let source = &mut self.source;
        let mut output = self.ctx.run_ui(input, |ui| {
            super::editor::RichEditor::new(Self::id(), source, params(400.0)).show(ui);
        });
        output.textures_delta.clear();
    }

    fn set_caret(&mut self, byte: usize) {
        self.select(byte, byte);
    }

    fn select(&mut self, anchor: usize, head: usize) {
        let chars = |byte: usize| self.source[..byte].chars().count();
        let mut state = egui::text_edit::TextEditState::load(&self.ctx, Self::id()).unwrap_or_default();
        let range = egui::text::CCursorRange {
            primary: egui::text::CCursor::new(chars(head)),
            secondary: egui::text::CCursor::new(chars(anchor)),
            h_pos: None,
        };
        state.cursor.set_char_range(Some(range));
        state.store(&self.ctx, Self::id());
    }

    fn key(&mut self, key: egui::Key, modifiers: egui::Modifiers) {
        let press = egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        let release = egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers };
        self.frame(vec![press, release]);
        self.frame(vec![]);
    }

    fn type_text(&mut self, text: &str) {
        self.frame(vec![egui::Event::Text(text.to_owned())]);
        self.frame(vec![]);
    }
}

#[test]
fn the_editor_continues_a_list_on_enter_and_ends_it_on_an_empty_item() {
    let mut editor = EditorHarness::new("- a");
    editor.key(egui::Key::Enter, egui::Modifiers::NONE);
    assert_eq!(editor.source, "- a\n- ");
    editor.type_text("b");
    assert_eq!(editor.source, "- a\n- b");
    editor.key(egui::Key::Enter, egui::Modifiers::NONE);
    editor.key(egui::Key::Enter, egui::Modifiers::NONE);
    assert_eq!(editor.source, "- a\n- b\n");
}

#[test]
fn the_editor_applies_formatting_shortcuts_to_the_selection() {
    let mut editor = EditorHarness::new("make this bold");
    editor.select(10, 14);
    editor.frame(vec![]);
    editor.key(egui::Key::B, egui::Modifiers::COMMAND);
    assert_eq!(editor.source, "make this **bold**");
    editor.key(egui::Key::Num1, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT);
    assert_eq!(editor.source, "# make this **bold**");
}

#[test]
fn the_editor_indents_with_tab_and_turns_brackets_into_a_checkbox() {
    let mut editor = EditorHarness::new("");
    editor.type_text("[");
    editor.type_text("]");
    editor.type_text(" ");
    assert_eq!(editor.source, "- [ ] ");
    editor.type_text("task");
    editor.key(egui::Key::Tab, egui::Modifiers::NONE);
    assert_eq!(editor.source, "  - [ ] task");
}

#[test]
fn pasted_markdown_goes_in_with_unix_line_ends() {
    let mut editor = EditorHarness::new("");
    editor.frame(vec![egui::Event::Paste("# Title\r\n- item".to_owned())]);
    editor.frame(vec![]);
    assert_eq!(editor.source, "# Title\n- item");
}

#[test]
fn a_video_line_keeps_a_16_by_9_box_above_its_caption_and_names_its_video() {
    in_frame(|ctx| {
        let source = "Intro\n![The walk](fc://item/3/45)\nAfter";
        let laid_out = display_document(ctx, source);
        let [region] = laid_out.videos() else { panic!("one video, got {:?}", laid_out.videos()) };
        assert_eq!(region.line, 1);
        assert_eq!(region.source, fc_core::richtext::VideoSource::Item { board: 3, item: 45 });
        let box_ = region.rect;
        assert!((box_.width() / box_.height() - 16.0 / 9.0).abs() < 0.01, "{box_:?}");
        assert!(box_.right() <= 400.0 + 0.5, "inside the text width: {box_:?}");
        let rows = &laid_out.galley.rows;
        let intro = rows[0].rect();
        let caption = rows[1].rect();
        assert!(box_.top() >= intro.bottom() - 0.5, "the box is below the line before it");
        assert!(box_.bottom() <= caption.top() + 0.5, "the box is above its caption");
        assert_eq!(laid_out.galley.text(), source, "the source stays whole for the editor's caret");
    });
}

#[test]
fn a_video_poster_is_at_most_as_tall_as_its_cap_and_follows_a_narrow_column() {
    in_frame(|ctx| {
        let source = "![](asset:ab12.mp4)";
        let wide = layout(ctx, source, &document_params(2_000.0), Mode::Display);
        assert!((wide.videos()[0].rect.height() - 240.0).abs() < 0.01, "capped at 240");
        let narrow = layout(ctx, source, &document_params(160.0), Mode::Display);
        assert!((narrow.videos()[0].rect.width() - 160.0).abs() < 0.5, "fills a narrow column");
    });
}

#[test]
fn a_video_inside_a_closed_toggle_has_no_box_and_other_lines_have_none() {
    in_frame(|ctx| {
        let folded = display_document(ctx, "::: More\n![](asset:ab12.mp4)\n:::");
        assert!(folded.videos().is_empty());
        assert!(display_document(ctx, "![not a video](https://example.com/a.mp4)").videos().is_empty());
        let open = display_document(ctx, ":::+ More\n![](asset:ab12.mp4)\n:::");
        assert_eq!(open.videos().len(), 1);
    });
}

#[test]
fn a_note_with_a_video_address_line_keeps_the_height_it_always_had() {
    in_frame(|ctx| {
        let video_line = display(ctx, "Intro\n![x](asset:ab12.mp4)\n![y](fc://item/3/45)\nAfter");
        let plain = display(ctx, "Intro\nsome words\nmore words\nAfter");
        assert!(video_line.videos().is_empty(), "no poster box outside a document");
        assert!((video_line.galley.size().y - plain.galley.size().y).abs() < 0.5);
        let page = display_document(ctx, "Intro\n![x](asset:ab12.mp4)\n![y](fc://item/3/45)\nAfter");
        assert!(page.galley.size().y > plain.galley.size().y + 100.0, "a page does reserve the boxes");
    });
}

#[test]
fn the_editor_shows_a_videos_address_only_while_the_caret_is_on_its_line() {
    in_frame(|ctx| {
        let source = "![walk](asset:ab12.mp4)\nnext";
        let on_line = layout(ctx, source, &document_params(400.0), Mode::Edit { caret: 3 });
        let elsewhere = layout(ctx, source, &document_params(400.0), Mode::Edit { caret: source.len() });
        let first_row_width = |laid_out: &RichLayout| laid_out.galley.rows[0].rect().width();
        assert!(first_row_width(&on_line) > first_row_width(&elsewhere) + 20.0);
        assert_eq!(on_line.videos().len(), 1, "the box stays while its line is edited");
    });
}

#[test]
fn links_are_listed_while_editing_so_broken_ones_can_be_struck() {
    in_frame(|ctx| {
        let source = "See [the gate](fc://item/3/45) now";
        let editing = layout(ctx, source, &params(400.0), Mode::Edit { caret: source.len() });
        assert_eq!(editing.hit_regions().count(), 0, "no click targets in the editor");
        let links: Vec<_> = editing.link_regions().collect();
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].1, &LinkTarget::Item { board: 3, item: 45 });
        let shown = display(ctx, source);
        assert_eq!(shown.link_regions().count(), 1, "the card lists the same link");
    });
}
#[test]
fn a_span_with_its_own_size_makes_its_row_taller_and_wider_and_the_markup_stays_hidden() {
    in_frame(|ctx| {
        let plain = display(ctx, "Spring sale starts today");
        let sized = display(ctx, "Spring [sale]{size=48} starts today");
        let (tall, short) = (sized.galley.size().y, plain.galley.size().y);
        assert!(tall > short * 2.0, "{tall} vs {short}");
        assert!(text_width(&sized) > text_width(&plain));
        let hidden = display(ctx, "Spring [sale]{size=14} starts today");
        let drift = (text_width(&hidden) - text_width(&plain)).abs();
        assert!(drift < text_width(&plain) * 0.1, "a span at the label's size adds no width: {drift}");
        assert_eq!(sized.galley.text(), "Spring [sale]{size=48} starts today");
    });
}

#[test]
fn a_span_size_is_in_world_units_and_follows_the_zoom() {
    in_frame(|ctx| {
        let source = "a [big]{size=40} b";
        let at_one = layout(ctx, source, &LayoutParams { scale: 1.0, ..params(400.0) }, Mode::Display);
        let at_two = layout(ctx, source, &LayoutParams { scale: 2.0, ..params(400.0) }, Mode::Display);
        let ratio = at_two.galley.size().y / at_one.galley.size().y;
        assert!((ratio - 2.0).abs() < 0.1, "{ratio}");
        // The label's own size does not change what a span's size means.
        let larger_label = RichLook { font_size: 28.0, ..RichLook::default() };
        let params = LayoutParams { width: 400.0, scale: 1.0, look: larger_label };
        let in_big_label = layout(ctx, "[big]{size=40}", &params, Mode::Display);
        let in_small_label = display(ctx, "[big]{size=40}");
        assert!((in_big_label.galley.size().y - in_small_label.galley.size().y).abs() < 1.0);
    });
}

#[test]
fn a_span_weight_changes_the_face_and_so_the_width() {
    in_frame(|ctx| {
        let regular = text_width(&display(ctx, "Revenue"));
        let heavy = text_width(&display(ctx, "[Revenue]{weight=800}"));
        let bold = text_width(&display(ctx, "**Revenue**"));
        assert!(heavy > regular, "{heavy} vs {regular}");
        assert!((heavy - bold).abs() < 0.5, "800 and bold draw in the same bundled face: {heavy} vs {bold}");
        let light = text_width(&display(ctx, "[Revenue]{weight=300}"));
        assert!((light - regular).abs() < 0.5, "300 draws in Regular, the lightest bundled");
    });
}
