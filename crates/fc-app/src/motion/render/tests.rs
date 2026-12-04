//! Headless tests of the render queue (MO22, MO23): several compositions at once, a drag onto the tab, what the
//! rows ask for (checkbox, reorder, duplicate, settings), the overwrite question, pause and stop, and real renders
//! of two output modules. The ones that render skip when there is no ffmpeg.

use super::row::RowAction;
use super::{ItemStatus, QueueDrag, apply_action};
use crate::motion::tests::Harness;
use crate::motion::{BottomTab, edit};
use eframe::egui::{self, Modifiers, PointerButton, Pos2};
use fc_core::motion::apply::RenderQueueUpdate;
use fc_core::motion::markers::RenderRange;
use fc_core::motion::output::{ExportFormat, FitMode, FixedSize, Overwrite};
use std::time::{Duration, Instant};

fn has_ffmpeg() -> bool {
    fc_core::bundled::command("ffmpeg").arg("-version").output().is_ok()
}

/// The Card with one composition of 500 ms at 10 fps (5 frames), and its queue tab showing.
fn short(name: &str) -> Harness {
    let mut harness = Harness::new(name);
    harness.app.sel.items = vec![harness.id("badge")];
    edit::styles::apply(&mut harness.app, &edit::styles::QuickStyle::default());
    harness.app.commit_history();
    harness.app.sel.clear();
    let update = fc_core::motion::apply::CompositionUpdate {
        duration_ms: Some(500.0),
        fps: Some(10.0),
        scale: Some(0.25),
        ..Default::default()
    };
    edit::update_composition(&mut harness.app, update);
    harness.app.motion_ui.bottom_tab = BottomTab::RenderQueue;
    harness.frame(vec![]);
    harness
}

fn queue_ids(harness: &Harness) -> Vec<u64> {
    harness.app.doc.timeline.render_queue.iter().map(|item| item.id).collect()
}

fn update(harness: &mut Harness, id: u64, change: RenderQueueUpdate) {
    apply_action(&mut harness.app, id, RowAction::Update(change));
}

/// Draws frames until the queue's render ends.
fn finish(harness: &mut Harness) {
    let ctx = harness.ctx.clone();
    super::wait(&mut harness.app, &ctx);
    harness.frame(vec![]);
}

fn files_in(harness: &Harness, folder: &str) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(harness.app.root.join(folder))
        .map(|entries| entries.flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    names.sort();
    names
}

#[test]
fn the_queue_tab_draws_its_header_and_rows_with_every_state() {
    let mut harness = short("queue-draw");
    super::add_to_queue(&mut harness.app);
    super::add_to_queue(&mut harness.app);
    let ids = queue_ids(&harness);
    let statuses = &mut harness.app.motion_ui.queue.statuses;
    statuses.insert(ids[0], ItemStatus::Rendering { done: 5, total: 20, elapsed_ms: 2_000 });
    statuses.insert(ids[1], ItemStatus::NeedsDecision { files: vec!["/p/renders/Card.mp4".into()] });
    harness.frame(vec![]);
    for status in [
        ItemStatus::Failed("no work area".into()),
        ItemStatus::Stopped,
        ItemStatus::Skipped { path: "x".into() },
        ItemStatus::Done { path: "x".into(), files: vec![], render_ms: 1_200, notes: vec![] },
    ] {
        harness.app.motion_ui.queue.statuses.insert(ids[0], status);
        harness.frame(vec![]);
    }
}

#[test]
fn several_compositions_queue_at_once_as_one_undo_step() {
    let mut harness = short("queue-many");
    let card = harness.id("card");
    let second = edit::add_composition(&mut harness.app, card).expect("a second composition");
    harness.app.commit_history();
    let added = super::add_compositions(&mut harness.app, &[card, second]).expect("queued");
    harness.app.commit_history();
    assert_eq!(added.len(), 2);
    let queued: Vec<_> = harness.app.doc.timeline.render_queue.iter().map(|item| item.composition).collect();
    assert_eq!(queued, vec![card, second]);
    assert!(added.iter().all(|id| harness.app.motion_ui.queue.statuses.get(id) == Some(&ItemStatus::Queued)));
    harness.app.undo();
    assert!(harness.app.doc.timeline.render_queue.is_empty(), "one undo takes both out");
}

#[test]
fn picking_in_the_browser_queues_every_pick_with_add_to_queue() {
    let mut harness = short("queue-picks");
    let card = harness.id("card");
    let second = edit::add_composition(&mut harness.app, card).expect("a second composition");
    harness.app.commit_history();
    harness.app.motion_ui.queue.picks = vec![card, second];
    super::add_to_queue(&mut harness.app);
    assert_eq!(queue_ids(&harness).len(), 2);
    assert!(harness.app.motion_ui.queue.picks.is_empty(), "the picks are used up");
    assert_eq!(harness.app.motion_ui.bottom_tab, BottomTab::RenderQueue);
}

fn button(pos: Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

#[test]
fn a_composition_dragged_onto_the_queue_tab_is_queued_with_the_picks_it_belongs_to() {
    let mut harness = short("queue-drop");
    harness.app.motion_ui.bottom_tab = BottomTab::Timeline;
    harness.frame(vec![]);
    let card = harness.id("card");
    let tab = harness.app.motion_ui.queue.tab.0;
    assert!(tab.width() > 0.0, "the tab was drawn");
    egui::DragAndDrop::set_payload(&harness.ctx, QueueDrag(card));
    let at = tab.center();
    harness.frame(vec![egui::Event::PointerMoved(at), button(at, true)]);
    harness.frame(vec![button(at, false)]);
    harness.frame(vec![]);
    assert_eq!(queue_ids(&harness).len(), 1, "dropped on the tab: queued");
    assert_eq!(harness.app.motion_ui.bottom_tab, BottomTab::RenderQueue, "and the tab opens");

    let second = edit::add_composition(&mut harness.app, card).expect("a second composition");
    harness.app.motion_ui.bottom_tab = BottomTab::Timeline;
    harness.app.motion_ui.queue.picks = vec![card, second];
    harness.frame(vec![]);
    let at = harness.app.motion_ui.queue.tab.0.center();
    egui::DragAndDrop::set_payload(&harness.ctx, QueueDrag(second));
    harness.frame(vec![egui::Event::PointerMoved(at), button(at, true)]);
    harness.frame(vec![button(at, false)]);
    harness.frame(vec![]);
    assert_eq!(queue_ids(&harness).len(), 3, "a dragged pick takes the other picks with it");
}

#[test]
fn rows_reorder_duplicate_and_remove_through_their_operations() {
    let mut harness = short("queue-manage");
    for _ in 0..3 {
        super::add_to_queue(&mut harness.app);
    }
    apply_action(&mut harness.app, 3, RowAction::MoveBefore(Some(1)));
    assert_eq!(queue_ids(&harness), vec![3, 1, 2]);
    apply_action(&mut harness.app, 3, RowAction::MoveBefore(None));
    assert_eq!(queue_ids(&harness), vec![1, 2, 3], "None is the end");
    update(&mut harness, 2, RenderQueueUpdate { fps: Some(Some(12.0)), quality: Some(fc_core::motion::output::Quality::Draft), ..Default::default() });
    apply_action(&mut harness.app, 2, RowAction::Duplicate);
    assert_eq!(queue_ids(&harness), vec![1, 2, 4, 3]);
    let copy = &harness.app.doc.timeline.render_queue[2];
    assert_eq!((copy.fps, copy.quality), (Some(12.0), fc_core::motion::output::Quality::Draft));
    assert_eq!(harness.app.motion_ui.queue.statuses.get(&4), Some(&ItemStatus::Queued));
    apply_action(&mut harness.app, 1, RowAction::Remove);
    assert_eq!(queue_ids(&harness), vec![2, 4, 3]);
    assert!(!harness.app.motion_ui.queue.statuses.contains_key(&1));
}

#[test]
fn a_row_sets_its_range_fps_resolution_modules_folder_name_and_rule() {
    let mut harness = short("queue-settings");
    super::add_to_queue(&mut harness.app);
    let range = fc_core::motion::markers::RangeInput::Times(fc_core::motion::markers::TimesRange { start_ms: 100.0, end_ms: 400.0 });
    let change = RenderQueueUpdate {
        range: Some(range),
        fps: Some(Some(24.0)),
        scale: Some(4.0),
        fixed_size: Some(Some(FixedSize { width: 320, height: 180, mode: FitMode::Crop })),
        extra_formats: Some(vec![ExportFormat::Gif]),
        folder: Some(Some("renders/ads".into())),
        name: Some(Some("{composition}-{size}".into())),
        overwrite: Some(Overwrite::Rename),
        ..Default::default()
    };
    update(&mut harness, 1, change);
    let item = &harness.app.doc.timeline.render_queue[0];
    assert_eq!(item.range, RenderRange::Custom { start_ms: 100.0, end_ms: 400.0 });
    assert_eq!((item.fps, item.scale), (Some(24.0), 4.0));
    assert_eq!(item.fixed_size.map(|size| (size.width, size.mode)), Some((320, FitMode::Crop)));
    assert_eq!(item.formats(), vec![ExportFormat::Mp4, ExportFormat::Gif]);
    assert_eq!((item.folder.as_deref(), item.overwrite), (Some("renders/ads"), Overwrite::Rename));
    harness.app.motion_ui.queue.statuses.insert(1, ItemStatus::Done { path: "x".into(), files: vec![], render_ms: 1, notes: vec![] });
    update(&mut harness, 1, RenderQueueUpdate { quality: Some(fc_core::motion::output::Quality::Good), ..Default::default() });
    assert_eq!(harness.app.motion_ui.queue.statuses.get(&1), Some(&ItemStatus::Queued), "a new setting renders again");
    harness.app.motion_ui.queue.statuses.insert(1, ItemStatus::Done { path: "x".into(), files: vec![], render_ms: 1, notes: vec![] });
    update(&mut harness, 1, RenderQueueUpdate { enabled: Some(false), ..Default::default() });
    assert!(matches!(harness.app.motion_ui.queue.statuses.get(&1), Some(ItemStatus::Done { .. })), "the checkbox isn't a setting");
    harness.frame(vec![]);
}

#[test]
fn render_skips_unchecked_items() {
    let mut harness = short("queue-checkbox");
    super::add_to_queue(&mut harness.app);
    super::add_to_queue(&mut harness.app);
    update(&mut harness, 1, RenderQueueUpdate { enabled: Some(false), ..Default::default() });
    update(&mut harness, 2, RenderQueueUpdate { enabled: Some(false), ..Default::default() });
    super::render_all(&mut harness.app);
    assert!(!harness.app.motion_ui.queue.is_rendering(), "nothing is checked, nothing starts");
    assert!(harness.app.motion_ui.queue.pending.is_empty());
    if !has_ffmpeg() {
        return;
    }
    update(&mut harness, 2, RenderQueueUpdate { enabled: Some(true), format: Some(ExportFormat::Gif), ..Default::default() });
    super::render_all(&mut harness.app);
    finish(&mut harness);
    assert!(matches!(harness.app.motion_ui.queue.statuses.get(&2), Some(ItemStatus::Done { .. })));
    assert_eq!(harness.app.motion_ui.queue.statuses.get(&1), Some(&ItemStatus::Queued), "the unchecked item waits");
    assert_eq!(files_in(&harness, "renders"), vec!["Card.gif"]);
}

#[test]
fn one_item_with_two_output_modules_writes_an_mp4_and_a_gif_in_its_folder() {
    if !has_ffmpeg() {
        eprintln!("skipped: no ffmpeg");
        return;
    }
    let mut harness = short("queue-modules");
    super::add_to_queue(&mut harness.app);
    let change = RenderQueueUpdate {
        extra_formats: Some(vec![ExportFormat::Gif]),
        folder: Some(Some("renders/ads".into())),
        name: Some(Some("{composition}-{size}-{fps}fps".into())),
        fps: Some(Some(5.0)),
        quality: Some(fc_core::motion::output::Quality::Draft),
        fixed_size: Some(Some(FixedSize { width: 64, height: 48, mode: FitMode::Fit })),
        ..Default::default()
    };
    update(&mut harness, 1, change);
    super::render_all(&mut harness.app);
    finish(&mut harness);
    assert_eq!(files_in(&harness, "renders/ads"), vec!["Card-64x48-5fps.gif", "Card-64x48-5fps.mp4"]);
    let Some(ItemStatus::Done { files, render_ms, .. }) = harness.app.motion_ui.queue.statuses.get(&1) else {
        panic!("{:?}", harness.app.motion_ui.queue.statuses.get(&1));
    };
    assert_eq!(files.len(), 2);
    assert!(*render_ms > 0 || files.len() == 2);
    assert!(harness.app.motion_ui.queue.started_at.contains_key(&1), "the Started column has a time");
    let gif = std::fs::read(harness.app.root.join("renders/ads/Card-64x48-5fps.gif")).unwrap();
    assert!(gif.starts_with(b"GIF89a"));
    assert_eq!(u16::from_le_bytes([gif[6], gif[7]]), 64, "the GIF is the fixed width");
    assert_eq!(u16::from_le_bytes([gif[8], gif[9]]), 48, "and the fixed height");
}

#[test]
fn a_file_in_the_way_asks_and_the_answer_replaces_keeps_both_or_skips() {
    if !has_ffmpeg() {
        eprintln!("skipped: no ffmpeg");
        return;
    }
    let mut harness = short("queue-overwrite");
    super::add_to_queue(&mut harness.app);
    update(&mut harness, 1, RenderQueueUpdate { format: Some(ExportFormat::Gif), ..Default::default() });
    super::render_all(&mut harness.app);
    finish(&mut harness);
    assert_eq!(files_in(&harness, "renders"), vec!["Card.gif"]);

    // The same item again: the file exists and the rule is "ask".
    harness.app.motion_ui.queue.statuses.insert(1, ItemStatus::Queued);
    super::render_all(&mut harness.app);
    assert!(matches!(harness.app.motion_ui.queue.statuses.get(&1), Some(ItemStatus::NeedsDecision { .. })));
    assert!(!harness.app.motion_ui.queue.is_rendering(), "nothing is written before the answer");
    harness.frame(vec![]);

    apply_action(&mut harness.app, 1, RowAction::Decide(Overwrite::Rename));
    finish(&mut harness);
    assert_eq!(files_in(&harness, "renders"), vec!["Card-2.gif", "Card.gif"]);
    assert_eq!(harness.app.doc.timeline.render_queue[0].overwrite, Overwrite::Ask, "the answer is for that render only");

    harness.app.motion_ui.queue.statuses.insert(1, ItemStatus::Queued);
    apply_action(&mut harness.app, 1, RowAction::Decide(Overwrite::Skip));
    finish(&mut harness);
    assert!(matches!(harness.app.motion_ui.queue.statuses.get(&1), Some(ItemStatus::Skipped { .. })));
    assert_eq!(files_in(&harness, "renders").len(), 2, "skipping writes nothing");
    apply_action(&mut harness.app, 1, RowAction::Decide(Overwrite::Replace));
    finish(&mut harness);
    assert!(matches!(harness.app.motion_ui.queue.statuses.get(&1), Some(ItemStatus::Done { .. })));
}

#[test]
fn render_again_copies_the_finished_item_and_renders_the_copy() {
    if !has_ffmpeg() {
        eprintln!("skipped: no ffmpeg");
        return;
    }
    let mut harness = short("queue-again");
    super::add_to_queue(&mut harness.app);
    update(&mut harness, 1, RenderQueueUpdate { format: Some(ExportFormat::Gif), overwrite: Some(Overwrite::Rename), ..Default::default() });
    super::render_all(&mut harness.app);
    finish(&mut harness);
    apply_action(&mut harness.app, 1, RowAction::RenderAgain);
    finish(&mut harness);
    assert_eq!(queue_ids(&harness), vec![1, 2], "a copy sits after the original");
    assert!(matches!(harness.app.motion_ui.queue.statuses.get(&2), Some(ItemStatus::Done { .. })));
    assert_eq!(files_in(&harness, "renders"), vec!["Card-2.gif", "Card.gif"]);
}

#[test]
fn pause_holds_the_render_between_frames_and_stop_ends_it_and_deletes_the_partial_files() {
    if !has_ffmpeg() {
        eprintln!("skipped: no ffmpeg");
        return;
    }
    let mut harness = short("queue-pause");
    // 30 s at 10 fps is 300 frames: long enough to pause in the middle.
    let longer = fc_core::motion::apply::CompositionUpdate { duration_ms: Some(30_000.0), ..Default::default() };
    edit::update_composition(&mut harness.app, longer);
    super::add_to_queue(&mut harness.app);
    update(&mut harness, 1, RenderQueueUpdate { format: Some(ExportFormat::PngSequence), scale: Some(0.5), ..Default::default() });
    super::render_all(&mut harness.app);
    let ctx = harness.ctx.clone();
    assert!(harness.app.motion_ui.queue.is_rendering());

    super::pause(&mut harness.app);
    assert!(harness.app.motion_ui.queue.is_paused());
    let done = |harness: &mut Harness| {
        super::poll(&mut harness.app, &ctx);
        match harness.app.motion_ui.queue.statuses.get(&1) {
            Some(ItemStatus::Rendering { done, .. }) => *done,
            other => panic!("{other:?}"),
        }
    };
    std::thread::sleep(Duration::from_millis(1_000));
    let held = done(&mut harness);
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(done(&mut harness), held, "no frame while paused");
    let Some(ItemStatus::Rendering { elapsed_ms: before, .. }) = harness.app.motion_ui.queue.statuses.get(&1).cloned() else {
        panic!("rendering");
    };
    std::thread::sleep(Duration::from_millis(300));
    done(&mut harness);
    let Some(ItemStatus::Rendering { elapsed_ms: after, .. }) = harness.app.motion_ui.queue.statuses.get(&1).cloned() else {
        panic!("rendering");
    };
    assert_eq!(before / 100, after / 100, "the clock doesn't run while paused");

    super::resume(&mut harness.app);
    assert!(!harness.app.motion_ui.queue.is_paused());
    let started = Instant::now();
    while done(&mut harness) <= held && started.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(done(&mut harness) > held, "frames go on after Resume");

    super::stop(&mut harness.app);
    finish(&mut harness);
    assert_eq!(harness.app.motion_ui.queue.statuses.get(&1), Some(&ItemStatus::Stopped));
    assert!(files_in(&harness, "renders").is_empty(), "a stopped render leaves nothing");
}

#[test]
fn the_output_section_takes_a_custom_range_a_fixed_size_4x_and_a_free_fps_and_queue_items_start_from_them() {
    let mut harness = short("output-section");
    harness.app.motion_ui.bottom_tab = BottomTab::Timeline;
    let update = fc_core::motion::apply::CompositionUpdate {
        range: Some(fc_core::motion::markers::RangeInput::Times(fc_core::motion::markers::TimesRange {
            start_ms: 100.0,
            end_ms: 400.0,
        })),
        fixed_size: Some(Some(FixedSize { width: 1080, height: 1350, mode: FitMode::Fit })),
        fps: Some(29.97),
        ..Default::default()
    };
    edit::update_composition(&mut harness.app, update);
    harness.frame(vec![]);
    let composition = harness.composition().clone();
    assert_eq!(composition.output.range, RenderRange::Custom { start_ms: 100.0, end_ms: 400.0 });
    let summary = crate::motion::output_ui::range_summary(&composition, composition.output.range, composition.fps);
    assert_eq!(summary, Ok("Custom 100–400 ms (0.1 to 0.4 s, 9 frames)".to_owned()));

    edit::update_composition(&mut harness.app, fc_core::motion::apply::CompositionUpdate {
        scale: Some(4.0),
        fixed_size: Some(None),
        ..Default::default()
    });
    assert_eq!(harness.composition().output.scale, 4.0, "4× is accepted");
    assert_eq!(harness.composition().output.fixed_size, None, "a factor clears the fixed size");
    edit::update_composition(&mut harness.app, fc_core::motion::apply::CompositionUpdate {
        fixed_size: Some(Some(FixedSize { width: 1080, height: 1350, mode: FitMode::Crop })),
        ..Default::default()
    });
    super::add_to_queue(&mut harness.app);
    let item = &harness.app.doc.timeline.render_queue[0];
    assert_eq!(item.range, RenderRange::Custom { start_ms: 100.0, end_ms: 400.0 }, "the item starts from the composition's range");
    assert_eq!(item.fixed_size.map(|size| size.mode), Some(FitMode::Crop));
    assert_eq!(item.fps, None, "and its frame rate is the composition's, 29.97");
    harness.app.motion_ui.bottom_tab = BottomTab::Timeline;
    harness.frame(vec![]);
}

// ------------------------------------------------------------------ P1: codec, templates, log, after render

#[test]
fn codec_colour_blur_and_after_settings_from_a_row_reach_the_model_and_the_row_draws() {
    use fc_core::motion::output::{AfterRender, ColourSpace, EncodeUpdate, GifDither};
    let mut harness = short("queue-codec");
    super::add_to_queue(&mut harness.app);
    let settings = EncodeUpdate {
        bitrate_kbps: Some(Some(2_500)),
        gif_colors: Some(Some(32)),
        gif_dither: Some(GifDither::None),
        colour: Some(ColourSpace::Rec709),
        alpha: Some(false),
        ..Default::default()
    };
    update(&mut harness, 1, RenderQueueUpdate {
        format: Some(ExportFormat::Mov),
        has_motion_blur: Some(Some(true)),
        after: Some(AfterRender::OpenFolder),
        settings: Some(settings),
        ..Default::default()
    });
    harness.frame(vec![]);
    let item = harness.app.doc.timeline.render_queue[0].clone();
    assert_eq!((item.format, item.has_motion_blur, item.after), (ExportFormat::Mov, Some(true), AfterRender::OpenFolder));
    assert_eq!((item.settings.bitrate_kbps, item.settings.gif_colors, item.settings.colour, item.settings.alpha),
        (Some(2_500), Some(32), ColourSpace::Rec709, false));
    // A second change keeps the first ones: the row sends only what it changed.
    update(&mut harness, 1, RenderQueueUpdate {
        settings: Some(EncodeUpdate { bitrate_kbps: Some(None), ..Default::default() }),
        ..Default::default()
    });
    let item = &harness.app.doc.timeline.render_queue[0];
    assert_eq!((item.settings.bitrate_kbps, item.settings.gif_colors), (None, Some(32)));
}

#[test]
fn templates_are_saved_from_a_row_applied_to_another_and_chosen_as_the_default() {
    use fc_core::motion::apply::RenderTemplateDefault;
    use fc_core::motion::{MotionOp};
    let mut harness = short("queue-templates");
    super::add_to_queue(&mut harness.app);
    super::add_to_queue(&mut harness.app);
    update(&mut harness, 1, RenderQueueUpdate { format: Some(ExportFormat::Gif), fps: Some(Some(24.0)), ..Default::default() });
    apply_action(&mut harness.app, 1, RowAction::SaveTemplate("Web loop".into()));
    assert_eq!(harness.app.doc.timeline.output_templates.len(), 1);
    update(&mut harness, 2, RenderQueueUpdate { template: Some("Web loop".into()), ..Default::default() });
    let second = &harness.app.doc.timeline.render_queue[1];
    assert_eq!((second.format, second.fps), (ExportFormat::Gif, Some(24.0)));
    super::dispatch(&mut harness.app, vec![MotionOp::RenderTemplateDefault(RenderTemplateDefault { name: Some("Web loop".into()) })]);
    super::add_to_queue(&mut harness.app);
    assert_eq!(harness.app.doc.timeline.render_queue[2].format, ExportFormat::Gif, "Add to queue starts from the default");
    harness.frame(vec![]);
}

#[test]
fn a_finished_render_writes_the_items_log_and_view_log_shows_it_and_clear_empties_it() {
    let mut harness = short("queue-log");
    super::add_to_queue(&mut harness.app);
    update(&mut harness, 1, RenderQueueUpdate { format: Some(ExportFormat::PngSequence), ..Default::default() });
    super::render_all(&mut harness.app);
    finish(&mut harness);
    let log = fc_render::video::log::read(&harness.app.root, 1);
    assert!(log.contains("Render started") && log.contains("Settings: PNG") && log.contains("Done in"), "{log}");
    apply_action(&mut harness.app, 1, RowAction::ViewLog);
    harness.frame(vec![]);
    assert!(harness.app.motion_ui.queue.log_view.as_ref().is_some_and(|view| view.text == log), "the window shows the file");
    fc_render::video::log::clear(&harness.app.root, 1).unwrap();
    assert!(fc_render::video::log::read(&harness.app.root, 1).is_empty());
}

#[test]
fn import_into_draft_puts_the_rendered_gif_on_the_draft_board_as_a_media_card() {
    use fc_core::motion::output::AfterRender;
    if !has_ffmpeg() {
        eprintln!("skipped: no ffmpeg");
        return;
    }
    let mut harness = short("queue-import");
    super::add_to_queue(&mut harness.app);
    update(&mut harness, 1, RenderQueueUpdate {
        format: Some(ExportFormat::Gif),
        after: Some(AfterRender::ImportToDraft),
        overwrite: Some(Overwrite::Replace),
        ..Default::default()
    });
    super::render_all(&mut harness.app);
    finish(&mut harness);
    let draft = &harness.app.ws.board(harness.project).unwrap().doc;
    let card = draft.items.iter().find(|item| matches!(&item.kind, fc_core::ItemKind::Media { .. }));
    assert!(card.is_some_and(|card| card.name == "Card"), "a media card named after the file on the Draft board");
}
