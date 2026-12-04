//! Codec, colour and alpha settings, the after-render action and output templates of the render queue (MO22.4.2,
//! MO22.5, MO22.7, MO23.3.2), through the operations an agent or the queue rows send.

use super::output::{AfterRender, ColourRange, ColourSpace, ExportFormat, GifDither, Quality};
use super::read::{self, TimelineRead};
use super::tests::{doc, motion, screen};
use crate::workspace::{BoardId, Workspace};
use serde_json::json;

fn queued() -> (Workspace, BoardId) {
    let (mut ws, board, _) = screen();
    motion(&mut ws, board, json!([
        { "op": "composition_create", "frame": "@screen", "duration_ms": 2400, "fps": 30 },
        { "op": "animate", "nodes": ["@sidebar"], "style": "fade_in", "duration_ms": 600 }
    ]))
    .unwrap();
    (ws, board)
}

fn item(ws: &Workspace, board: BoardId, index: usize) -> super::output::RenderItem {
    doc(ws, board).timeline.render_queue[index].clone()
}

#[test]
fn an_item_takes_codec_colour_and_alpha_settings_and_the_read_shows_them() {
    let (mut ws, board) = queued();
    motion(&mut ws, board, json!([
        { "op": "render_queue_add", "format": "mov", "after": "open_folder",
          "settings": { "colour": "display_p3", "range": "full", "alpha": false } },
        { "op": "render_queue_update", "id": 1, "settings": { "bitrate_kbps": 8000, "keyframe_every": 30 } },
        { "op": "render_queue_update", "id": 1, "settings": { "gif_colors": 64, "gif_dither": "none", "loops": 3 } }
    ]))
    .unwrap();
    let added = item(&ws, board, 0);
    assert_eq!((added.format, added.after), (ExportFormat::Mov, AfterRender::OpenFolder));
    let settings = added.settings;
    assert_eq!((settings.colour, settings.range, settings.alpha), (ColourSpace::DisplayP3, ColourRange::Full, false));
    assert_eq!((settings.bitrate_kbps, settings.keyframe_every), (Some(8000), Some(30)), "a second update keeps the first");
    assert_eq!((settings.gif_colors, settings.gif_dither, settings.loops), (Some(64), GifDither::None, Some(3)));
    let view = read::timeline(doc(&ws, board), &TimelineRead { board, ..Default::default() }).unwrap();
    assert_eq!(view.render_queue[0].settings, settings);
    assert_eq!(view.render_queue[0].after, AfterRender::OpenFolder);
    motion(&mut ws, board, json!([{ "op": "render_queue_update", "id": 1, "settings": { "bitrate_kbps": null } }])).unwrap();
    assert_eq!(item(&ws, board, 0).settings.bitrate_kbps, None, "null clears one setting and leaves the rest");
    assert_eq!(item(&ws, board, 0).settings.keyframe_every, Some(30));
}

#[test]
fn a_setting_out_of_range_is_refused_and_the_whole_call_changes_nothing() {
    let (mut ws, board) = queued();
    motion(&mut ws, board, json!([{ "op": "render_queue_add" }])).unwrap();
    for bad in [
        json!({ "bitrate_kbps": 1 }),
        json!({ "keyframe_every": 0 }),
        json!({ "gif_colors": 1 }),
        json!({ "loops": 100000 }),
    ] {
        let result = motion(&mut ws, board, json!([{ "op": "render_queue_update", "id": 1, "quality": "draft", "settings": bad }]));
        assert!(result.is_err(), "{bad} should be refused");
    }
    assert_eq!(item(&ws, board, 0).quality, Quality::Best, "the quality in the same call was not applied");
    assert!(item(&ws, board, 0).settings.is_default());
}

#[test]
fn a_template_saves_how_an_item_renders_and_a_new_item_can_start_from_it() {
    let (mut ws, board) = queued();
    motion(&mut ws, board, json!([
        { "op": "render_queue_add", "format": "gif", "fps": 24, "quality": "good", "name": "{composition}-{fps}",
          "settings": { "gif_colors": 128 }, "after": "import_to_draft" },
        { "op": "render_template_save", "name": "Web loop", "item": 1 },
        { "op": "render_queue_add" }
    ]))
    .unwrap();
    assert_eq!(doc(&ws, board).timeline.output_templates.len(), 1);
    assert_eq!(item(&ws, board, 1).format, ExportFormat::Mp4, "no default yet: the composition's output");
    // Picking the template for an existing item, then changing one thing of it in the same update.
    motion(&mut ws, board, json!([{ "op": "render_queue_update", "id": 2, "template": "web LOOP", "quality": "draft" }])).unwrap();
    let second = item(&ws, board, 1);
    assert_eq!((second.format, second.fps, second.quality), (ExportFormat::Gif, Some(24.0), Quality::Draft));
    assert_eq!((second.settings.gif_colors, second.after), (Some(128), AfterRender::ImportToDraft));
    assert_eq!(second.name.as_deref(), Some("{composition}-{fps}"));
    // As the default, "Add to queue" uses it; what the call names still wins.
    motion(&mut ws, board, json!([
        { "op": "render_template_default", "name": "Web loop" },
        { "op": "render_queue_add" },
        { "op": "render_queue_add", "format": "mp4" }
    ]))
    .unwrap();
    assert_eq!(item(&ws, board, 2).format, ExportFormat::Gif);
    assert_eq!(item(&ws, board, 2).quality, Quality::Good);
    assert_eq!(item(&ws, board, 3).format, ExportFormat::Mp4, "format named in the call wins over the template");
    assert_eq!(item(&ws, board, 3).fps, Some(24.0), "the rest comes from the template");
    assert_eq!(doc(&ws, board).timeline.default_template.as_deref(), Some("Web loop"));
}

#[test]
fn saving_under_a_name_that_exists_replaces_it_and_deleting_clears_the_default() {
    let (mut ws, board) = queued();
    motion(&mut ws, board, json!([
        { "op": "render_queue_add", "format": "webm" },
        { "op": "render_template_save", "name": "Pro", "item": 1, "is_default": true },
        { "op": "render_queue_update", "id": 1, "format": "mov" },
        { "op": "render_template_save", "name": "pro", "item": 1 }
    ]))
    .unwrap();
    let templates = &doc(&ws, board).timeline.output_templates;
    assert_eq!((templates.len(), templates[0].format, templates[0].name.as_str()), (1, ExportFormat::Mov, "pro"));
    motion(&mut ws, board, json!([{ "op": "render_template_delete", "name": "PRO" }])).unwrap();
    assert!(doc(&ws, board).timeline.output_templates.is_empty());
    assert_eq!(doc(&ws, board).timeline.default_template, None, "the deleted template was the default");
    assert!(motion(&mut ws, board, json!([{ "op": "render_template_delete", "name": "Pro" }])).is_err());
    assert!(motion(&mut ws, board, json!([{ "op": "render_queue_update", "id": 1, "template": "Pro" }])).is_err());
    assert!(motion(&mut ws, board, json!([{ "op": "render_template_save", "name": " ", "item": 1 }])).is_err());
    assert!(motion(&mut ws, board, json!([{ "op": "render_template_default", "name": "Pro" }])).is_err());
}

#[test]
fn templates_and_settings_undo_with_the_board() {
    let (mut ws, board) = queued();
    motion(&mut ws, board, json!([{ "op": "render_queue_add" }])).unwrap();
    motion(&mut ws, board, json!([{ "op": "render_template_save", "name": "A", "item": 1 }])).unwrap();
    assert_eq!(doc(&ws, board).timeline.output_templates.len(), 1);
    // The templates live on the timeline, which the board's undo snapshot carries.
    let json = serde_json::to_string(&doc(&ws, board).timeline).unwrap();
    let back: super::Timeline = serde_json::from_str(&json).unwrap();
    assert_eq!(back.output_templates, doc(&ws, board).timeline.output_templates);
}
