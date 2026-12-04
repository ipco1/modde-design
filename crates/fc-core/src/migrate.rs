//! Reads files written by older versions. Changes that serde defaults can't express are rewritten
//! here, on the JSON, before it becomes typed data.
//!
//! Version 1 → 2:
//! - A media caption moves from `kind.Media.caption` to the item's `caption` (every item has one).
//! - A link end `"from": 5` becomes `"from": {"item": 5}` (ends can be free points).
//!
//! Version 2 → 3:
//! - Note text and text labels become rich text (Markdown, see `richtext`). They were plain text, so they go
//!   through `richtext::escape_plain` once: `5*3*2` stays those characters instead of turning italic. Pages, tasks,
//!   tickets and comments were Markdown already in version 2 and stay as they are.
//!
//! Version 3 → 4:
//! - An image's credit moves from `image.origin` (a tagged `{"source": "url" | "image_bank" | "video_frame"}`) to
//!   the item's `origin`, the one credit every kind has, unless the item has one already. The same happens to the
//!   images inside an image stack. A `video_frame` credit is dropped: the frame keeps its link to the video, and no
//!   version wrote one except through a tool call.
//!
//! Version 4 → 5:
//! - Containment in frames becomes explicit: each item's frame, worked out once with the old geometric rule
//!   (`kinds::frame::geometric_parents`), is written into `Item::frame`. This step runs on typed data, after the
//!   JSON pass.
//!
//! Version 5 → 6:
//! - Nothing to rewrite: Motion's fields (`timeline.compositions`, `timeline.render_queue`, the `FramePreview`
//!   card) are new and default to empty. The bump is what protects them: builds from version 6 on refuse a file
//!   whose version is newer than theirs ([`check_not_newer`]), so an older app can't open a project and silently
//!   drop the fields it doesn't know when it saves.
//!
//! Version 6 → 7:
//! - Line labels become rich text (Markdown) like notes did in version 3. They were plain text, so they go through
//!   `richtext::escape_plain` once: a label such as `- step`, `1. there` or `a*b*c` keeps reading as those
//!   characters instead of turning into a list, a numbered list or italics.
//!
//! Version 7 → 8:
//! - Overrides of component instances move onto their parts. An instance's `own` and `overrides` (a patch map by
//!   layer name path) become the groups its parts and the instance itself override (`components::legacy`), on typed
//!   data. A path that finds no part is dropped and reported in `Workspace::open_notes`.
//!
//! Every file, whatever its version, is checked for loops of components (a main that holds an instance of itself,
//! directly or through others) and one instance of each loop is detached (`open_notes` says which).
//!
//! Files that already have the current version skip the JSON pass. Each step runs on files older than it.

use crate::model::Document;
use crate::richtext;
use crate::workspace::Workspace;
use serde::Deserialize;
use serde_json::Value;

/// The first version that needs no migration.
const CURRENT: u32 = crate::model::FILE_VERSION;

/// Only the version, read before deciding how to parse the rest.
#[derive(Deserialize)]
struct Header {
    /// Files from before the version field are the oldest format.
    #[serde(default = "oldest")]
    version: u32,
}

fn oldest() -> u32 {
    1
}

/// Refuses a file written by a newer build: opening it would lose, on the next save, every field this build
/// doesn't know (serde skips unknown fields).
fn check_not_newer(version: u32) -> Result<(), serde_json::Error> {
    if version <= CURRENT {
        return Ok(());
    }
    Err(<serde_json::Error as serde::de::Error>::custom(format!(
        "this project was saved by a newer version of Modde (file version {version}; this build reads up to {CURRENT}). \
         Update the app to open it; nothing was changed"
    )))
}

pub(crate) fn workspace_from_json(text: &str) -> Result<Workspace, serde_json::Error> {
    let header: Header = serde_json::from_str(text)?;
    check_not_newer(header.version)?;
    let mut ws: Workspace = if header.version >= CURRENT {
        serde_json::from_str(text)?
    } else {
        let mut value: Value = serde_json::from_str(text)?;
        if let Some(boards) = value.get_mut("boards").and_then(Value::as_object_mut) {
            for board in boards.values_mut() {
                if let Some(doc) = board.get_mut("doc") {
                    migrate_document(doc, header.version);
                }
            }
        }
        serde_json::from_value(value)?
    };
    let mut notes = Vec::new();
    for (id, board) in ws.boards.iter_mut() {
        notes.extend(migrate_typed_document(&mut board.doc, header.version).into_iter().map(|note| format!("Board {id}: {note}")));
    }
    ws.open_notes = notes;
    Ok(ws)
}

pub(crate) fn document_from_json(text: &str) -> Result<Document, serde_json::Error> {
    let header: Header = serde_json::from_str(text)?;
    check_not_newer(header.version)?;
    let mut doc: Document = if header.version >= CURRENT {
        serde_json::from_str(text)?
    } else {
        let mut value: Value = serde_json::from_str(text)?;
        migrate_document(&mut value, header.version);
        serde_json::from_value(value)?
    };
    migrate_typed_document(&mut doc, header.version);
    Ok(doc)
}

/// The steps that work on typed data, after the JSON pass. Returns what the user should be told.
fn migrate_typed_document(doc: &mut Document, version: u32) -> Vec<String> {
    let mut notes = Vec::new();
    if version < 5 {
        crate::kinds::frame::write_geometric_parents(doc);
    }
    if version < 8 {
        let converted = crate::components::legacy::convert(doc);
        if converted.dropped > 0 {
            notes.push(format!(
                "{} component override(s) pointed at a layer that no longer exists and were dropped.",
                converted.dropped
            ));
        }
    }
    notes.extend(crate::design_tree::apply::repair_cycles(doc));
    notes
}

/// Runs every step a board's document from `version` needs. The workspace's version decides for the documents in
/// it: older builds always wrote both with the same version.
fn migrate_document(doc: &mut Value, version: u32) {
    if version < 2 {
        document_v1_to_v2(doc);
    }
    if version < 3 {
        document_v2_to_v3(doc);
    }
    if version < 4 {
        document_v3_to_v4(doc);
    }
    if version < 7 {
        document_v6_to_v7(doc);
    }
}

fn document_v6_to_v7(doc: &mut Value) {
    let Some(links) = doc.get_mut("links").and_then(Value::as_array_mut) else { return };
    for link in links {
        if let Some(Value::String(plain)) = link.get_mut("label") {
            *plain = richtext::escape_plain(plain);
        }
    }
}

fn document_v3_to_v4(doc: &mut Value) {
    let Some(items) = doc.get_mut("items").and_then(Value::as_array_mut) else { return };
    for item in items {
        move_image_credit(item);
        let stack = item.get_mut("kind").and_then(|kind| kind.get_mut("ImageStack"));
        if let Some(images) = stack.and_then(|stack| stack.get_mut("images")).and_then(Value::as_array_mut) {
            images.iter_mut().for_each(move_image_credit);
        }
    }
}

/// Moves `image.origin` of an item (or a stacked image) to its `origin`, and drops `image` when nothing is left.
fn move_image_credit(holder: &mut Value) {
    let Some(fields) = holder.as_object_mut() else { return };
    let Some(image) = fields.get_mut("image").and_then(Value::as_object_mut) else { return };
    let Some(old) = image.remove("origin") else { return };
    if image.is_empty() {
        fields.remove("image");
    }
    let has_origin = fields.get("origin").is_some_and(|origin| !origin.is_null());
    if let Some(origin) = origin_of_image_credit(&old)
        && !has_origin
    {
        fields.insert("origin".into(), origin);
    }
}

/// The item `origin` for a version 3 image credit, `None` for a video frame or an unknown source.
fn origin_of_image_credit(old: &Value) -> Option<Value> {
    let text = |key: &str| old.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    match old.get("source").and_then(Value::as_str)? {
        "url" => {
            let url = text("url");
            let site = crate::kinds::bookmark::domain_of(&url);
            Some(serde_json::json!({ "url": url, "site": site }))
        }
        "image_bank" => {
            let mut origin = serde_json::json!({
                "url": text("page_url"),
                "site": text("provider"),
                "author": text("author"),
            });
            if let Some(author_url) = old.get("author_url").filter(|value| value.is_string()) {
                origin["author_url"] = author_url.clone();
            }
            Some(origin)
        }
        _ => None,
    }
}

fn document_v2_to_v3(doc: &mut Value) {
    let Some(items) = doc.get_mut("items").and_then(Value::as_array_mut) else { return };
    for item in items {
        let Some(kind) = item.get_mut("kind") else { continue };
        for rich_kind in ["Note", "Text"] {
            if let Some(text) = kind.get_mut(rich_kind).and_then(|fields| fields.get_mut("text"))
                && let Value::String(plain) = text
            {
                *plain = richtext::escape_plain(plain);
            }
        }
    }
}

fn document_v1_to_v2(doc: &mut Value) {
    if let Some(items) = doc.get_mut("items").and_then(Value::as_array_mut) {
        items.iter_mut().for_each(move_media_caption);
    }
    if let Some(links) = doc.get_mut("links").and_then(Value::as_array_mut) {
        for link in links {
            for end in ["from", "to"] {
                if let Some(item) = link.get(end).filter(|value| value.is_u64()).cloned() {
                    link[end] = serde_json::json!({ "item": item });
                }
            }
        }
    }
}

fn move_media_caption(item: &mut Value) {
    let caption = item
        .get_mut("kind")
        .and_then(|kind| kind.get_mut("Media"))
        .and_then(Value::as_object_mut)
        .and_then(|media| media.remove("caption"));
    if let Some(Value::String(caption)) = caption
        && !caption.is_empty()
        && let Some(fields) = item.as_object_mut()
    {
        fields.insert("caption".into(), Value::String(caption));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::Endpoint;
    use crate::model::ItemKind;

    /// A `workspace.json` as version 1 wrote it: media caption inside the kind, link ends as ids.
    const VERSION_1: &str = r#"{
      "version": 1,
      "boards": { "1": { "id": 1, "name": "Manor", "kind": "Board", "parent": null, "doc": {
        "version": 1,
        "items": [
          { "id": 1, "name": "fog.png", "parent": null,
            "kind": { "Media": { "asset": "ab.png", "media": "Image", "caption": "Fog at dawn" } },
            "transform": { "pos": { "x": 0, "y": 0 }, "size": { "x": 280, "y": 210 }, "rotation": 0, "scale": 1, "opacity": 1 },
            "style": { "fill": [255,255,255,255], "stroke": [0,0,0,0], "stroke_width": 0, "text_color": [24,24,27,255] } },
          { "id": 2, "name": "Note 1",
            "kind": { "Note": { "text": "boo" } },
            "transform": { "pos": { "x": 400, "y": 0 }, "size": { "x": 220, "y": 120 }, "rotation": 0, "scale": 1, "opacity": 1 },
            "style": { "fill": [255,255,255,255], "stroke": [0,0,0,0], "stroke_width": 0, "text_color": [24,24,27,255] } }
        ],
        "links": [ { "id": 3, "from": 1, "to": 2, "label": "then" } ],
        "timeline": { "duration": 5.0, "fps": 30.0, "looping": true, "tracks": [] },
        "next_id": 4 } } },
      "projects": [1],
      "next_id": 2
    }"#;

    #[test]
    fn a_file_from_a_newer_build_is_refused_instead_of_opened_lossily() {
        let newer = VERSION_1.replacen("\"version\": 1,", &format!("\"version\": {},", CURRENT + 1), 1);
        let error = Workspace::from_json(&newer).unwrap_err().to_string();
        assert!(error.contains("newer version of Modde"), "{error}");
        let document = format!("{{\"version\": {}, \"items\": [], \"links\": [], \"next_id\": 1}}", CURRENT + 1);
        assert!(Document::from_json(&document).is_err(), "a single-board file too");
    }

    #[test]
    fn a_file_of_the_current_version_still_opens() {
        let current = Workspace::from_json(&Workspace::default().to_json());
        assert!(current.is_ok());
    }

    #[test]
    fn a_version_1_workspace_loads_with_captions_and_link_ends_moved() {
        let ws = Workspace::from_json(VERSION_1).unwrap();
        assert_eq!(ws.version, CURRENT);
        let doc = &ws.board(1).unwrap().doc;
        let media = doc.item(1).unwrap();
        assert_eq!(media.caption, "Fog at dawn");
        assert!(matches!(&media.kind, ItemKind::Media { asset, .. } if asset == "ab.png"));
        assert_eq!(doc.item(2).unwrap().caption, "");
        assert_eq!((doc.links[0].from, doc.links[0].to), (Endpoint::item(1), Endpoint::item(2)));
        assert_eq!(doc.links[0].label, "then");
        assert!(ws.board(1).unwrap().project.is_some(), "projects get their project fields");
        assert_eq!(ws.people.len(), 1, "the local user is there");
    }

    /// A `workspace.json` as version 2 wrote it: plain note and label text that reads as markup, and a page whose
    /// content was Markdown already.
    const VERSION_2: &str = r##"{
      "version": 2,
      "boards": { "1": { "id": 1, "name": "Manor", "kind": "Board", "parent": null, "doc": {
        "version": 2,
        "items": [
          { "id": 1, "name": "Note 1", "kind": { "Note": { "text": "5*3*2 and a==b" } },
            "transform": { "pos": { "x": 0, "y": 0 }, "size": { "x": 220, "y": 120 }, "rotation": 0, "scale": 1, "opacity": 1 },
            "style": { "fill": [255,255,255,255], "stroke": [0,0,0,0], "stroke_width": 0, "text_color": [24,24,27,255] } },
          { "id": 2, "name": "Text 1", "kind": { "Text": { "text": "# not a heading", "font_size": 20 } },
            "transform": { "pos": { "x": 400, "y": 0 }, "size": { "x": 60, "y": 30 }, "rotation": 0, "scale": 1, "opacity": 1 },
            "style": { "fill": [0,0,0,0], "stroke": [0,0,0,0], "stroke_width": 0, "text_color": [24,24,27,255] } },
          { "id": 3, "name": "Page 1", "kind": { "Page": { "title": "Plot", "content": "# Hall" } },
            "transform": { "pos": { "x": 800, "y": 0 }, "size": { "x": 240, "y": 160 }, "rotation": 0, "scale": 1, "opacity": 1 },
            "style": { "fill": [255,255,255,255], "stroke": [0,0,0,0], "stroke_width": 0, "text_color": [24,24,27,255] } }
        ],
        "links": [],
        "timeline": { "duration": 5.0, "fps": 30.0, "looping": true, "tracks": [] },
        "next_id": 4 } } },
      "projects": [1],
      "next_id": 2
    }"##;

    fn text_of(ws: &Workspace, item: u64) -> String {
        match &ws.board(1).unwrap().doc.item(item).unwrap().kind {
            ItemKind::Note { text } | ItemKind::Text { text, .. } => text.clone(),
            ItemKind::Page(page) => page.content.clone(),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn version_2_note_and_label_text_is_escaped_so_it_reads_as_the_same_plain_text() {
        let ws = Workspace::from_json(VERSION_2).unwrap();
        assert_eq!(ws.version, CURRENT);
        for (item, plain) in [(1, "5*3*2 and a==b"), (2, "# not a heading")] {
            let source = text_of(&ws, item);
            assert_eq!(source, richtext::escape_plain(plain));
            assert_ne!(source, plain, "the markup characters got escaped");
            assert_eq!(richtext::plain_text(&source), plain, "and read back as the text the user wrote");
        }
        assert_eq!(text_of(&ws, 3), "# Hall", "page content was Markdown already");
    }

    #[test]
    fn a_current_file_is_not_escaped_again() {
        let ws = Workspace::from_json(VERSION_2).unwrap();
        let again = Workspace::from_json(&ws.to_json()).unwrap();
        assert_eq!(again, ws);
    }

    /// A `workspace.json` as version 3 wrote it: Markdown notes, an image bank credit and a crop in `image`, and a
    /// stacked image credited to a web address.
    const VERSION_3: &str = r##"{
      "version": 3,
      "boards": { "1": { "id": 1, "name": "Manor", "kind": "Board", "parent": null, "doc": {
        "version": 3,
        "items": [
          { "id": 1, "name": "Note 1", "kind": { "Note": { "text": "**bold**" } },
            "transform": { "pos": { "x": 0, "y": 0 }, "size": { "x": 220, "y": 120 }, "rotation": 0, "scale": 1, "opacity": 1 },
            "style": { "fill": [255,255,255,255], "stroke": [0,0,0,0], "stroke_width": 0, "text_color": [24,24,27,255] } },
          { "id": 2, "name": "fog.png", "kind": { "Media": { "asset": "ab.png", "media": "Image" } },
            "image": { "crop": { "x": 0, "y": 0, "width": 0.5, "height": 0.5 },
                       "origin": { "source": "image_bank", "provider": "Pexels", "author": "Ana",
                                   "page_url": "https://www.pexels.com/photo/1" } },
            "transform": { "pos": { "x": 400, "y": 0 }, "size": { "x": 280, "y": 210 }, "rotation": 0, "scale": 1, "opacity": 1 },
            "style": { "fill": [255,255,255,255], "stroke": [0,0,0,0], "stroke_width": 0, "text_color": [24,24,27,255] } },
          { "id": 3, "name": "Stack", "kind": { "ImageStack": { "images": [
              { "asset": "cd.png", "media": "Image", "size": { "x": 100, "y": 80 },
                "image": { "origin": { "source": "url", "url": "https://www.example.com/cd.png" } } },
              { "asset": "ef.png", "media": "Image", "size": { "x": 100, "y": 80 },
                "image": { "origin": { "source": "video_frame", "video": "v.mp4", "time_ms": 1000 } } } ] } },
            "transform": { "pos": { "x": 800, "y": 0 }, "size": { "x": 100, "y": 80 }, "rotation": 0, "scale": 1, "opacity": 1 },
            "style": { "fill": [255,255,255,255], "stroke": [0,0,0,0], "stroke_width": 0, "text_color": [24,24,27,255] } }
        ],
        "links": [],
        "timeline": { "duration": 5.0, "fps": 30.0, "looping": true, "tracks": [] },
        "next_id": 4 } } },
      "projects": [1],
      "next_id": 2
    }"##;

    #[test]
    fn a_version_3_image_credit_becomes_the_items_origin() {
        let ws = Workspace::from_json(VERSION_3).unwrap();
        assert_eq!(ws.version, CURRENT);
        assert_eq!(text_of(&ws, 1), "**bold**", "version 3 Markdown is not escaped again");
        let doc = &ws.board(1).unwrap().doc;
        let image = doc.item(2).unwrap();
        let origin = image.origin.as_ref().unwrap();
        assert_eq!(origin.attribution(), "Ana · Pexels");
        assert_eq!(origin.link(), Some("https://www.pexels.com/photo/1"));
        assert!(image.image.as_ref().unwrap().crop.is_some(), "the crop stays");
        let ItemKind::ImageStack(stack) = &doc.item(3).unwrap().kind else { panic!("not a stack") };
        assert_eq!(stack.images[0].origin.as_ref().map(|origin| origin.site.as_str()), Some("example.com"));
        assert_eq!(stack.images[0].image, None, "an emptied `image` is dropped");
        assert_eq!(stack.images[1].origin, None, "a video frame credit is dropped");
        assert_eq!(Workspace::from_json(&ws.to_json()).unwrap(), ws);
    }

    #[test]
    fn plain_text_without_markup_characters_is_unchanged() {
        let migrated = Workspace::from_json(&VERSION_2.replace("5*3*2 and a==b", "Fog at dawn")).unwrap();
        assert_eq!(text_of(&migrated, 1), "Fog at dawn");
    }

    #[test]
    fn a_migrated_workspace_saves_and_loads_unchanged() {
        let ws = Workspace::from_json(VERSION_1).unwrap();
        let again = Workspace::from_json(&ws.to_json()).unwrap();
        assert_eq!(again, ws);
    }

    #[test]
    fn a_version_1_document_loads_too() {
        let value: Value = serde_json::from_str(VERSION_1).unwrap();
        let doc = Document::from_json(&value["boards"]["1"]["doc"].to_string()).unwrap();
        assert_eq!(doc.item(1).unwrap().caption, "Fog at dawn");
        assert_eq!(doc.version, CURRENT);
    }

    /// The sample project (`app/`) as last saved in version 1, kept as a fixture because `app/` itself is resaved by
    /// the app: walls, notes, scenes, paths, shapes and 51 media cards. Every item and link survives the migration.
    #[test]
    fn the_version_1_sample_project_loads_with_every_item_and_link() {
        let text = include_str!("../tests/fixtures/sample-v1-workspace.json");
        let old: Value = serde_json::from_str(text).unwrap();
        assert_eq!(old["version"], 1, "the sample must stay a version 1 file for this test to mean something");
        let ws = Workspace::from_json(text).unwrap();
        for (key, old_board) in old["boards"].as_object().unwrap() {
            let board = ws.board(key.parse().unwrap()).unwrap();
            let old_items = old_board["doc"]["items"].as_array().unwrap();
            assert_eq!(board.doc.items.len(), old_items.len(), "board {key}");
            assert_eq!(board.doc.links.len(), old_board["doc"]["links"].as_array().unwrap().len(), "board {key}");
            for old_item in old_items {
                let item = board.doc.item(old_item["id"].as_u64().unwrap()).unwrap();
                let old_caption = old_item["kind"]["Media"]["caption"].as_str().unwrap_or_default();
                assert_eq!(item.caption, old_caption, "item {} of board {key}", item.id);
            }
        }
        assert_eq!(Workspace::from_json(&ws.to_json()).unwrap(), ws);
    }

    #[test]
    fn a_version_6_line_label_is_escaped_so_it_reads_as_the_same_plain_text() {
        let labels = ["- step", "1. there", "#tag", "a*b*c", "then"];
        let mut ws = Workspace::default();
        let board = ws.add_project("Story");
        let doc = &mut ws.board_mut(board).unwrap().doc;
        let from = doc.add_item(ItemKind::Ellipse, crate::math::v2(0.0, 0.0), crate::math::v2(10.0, 10.0));
        for (index, label) in labels.into_iter().enumerate() {
            let x = 90.0 + 90.0 * index as f32;
            let to = doc.add_item(ItemKind::Ellipse, crate::math::v2(x, 0.0), crate::math::v2(10.0, 10.0));
            let link = doc.add_link(from, to).unwrap();
            doc.links.iter_mut().find(|found| found.id == link).unwrap().label = label.to_owned();
        }
        let mut value: Value = serde_json::from_str(&ws.to_json()).unwrap();
        value["version"] = 6.into();
        let ws = Workspace::from_json(&value.to_string()).unwrap();
        let migrated = &ws.board(board).unwrap().doc.links;
        for (link, plain) in migrated.iter().zip(labels) {
            assert_eq!(link.label, richtext::escape_plain(plain));
            assert_eq!(richtext::plain_text(&link.label), plain, "{plain:?} reads back as the label the user wrote");
        }
        assert_eq!(migrated[4].label, "then", "a label without markup is unchanged");
        assert_eq!(Workspace::from_json(&ws.to_json()).unwrap(), ws, "a current file is not escaped again");
    }

    #[test]
    fn a_version_4_design_board_gets_its_geometric_frames_written_once() {
        let mut ws = Workspace::default();
        let board = ws.add_project("Design");
        let doc = &mut ws.board_mut(board).unwrap().doc;
        let frame = doc.add_item(ItemKind::Frame(crate::kinds::Frame::default()), crate::math::v2(0.0, 0.0), crate::math::v2(400.0, 300.0));
        let inside = doc.add_item(ItemKind::Ellipse, crate::math::v2(50.0, 50.0), crate::math::v2(10.0, 10.0));
        let outside = doc.add_item(ItemKind::Ellipse, crate::math::v2(900.0, 0.0), crate::math::v2(10.0, 10.0));
        let mut value: Value = serde_json::from_str(&ws.to_json()).unwrap();
        value["version"] = 4.into();
        let ws = Workspace::from_json(&value.to_string()).unwrap();
        let doc = &ws.board(board).unwrap().doc;
        assert_eq!(doc.item(inside).unwrap().frame, Some(frame));
        assert_eq!(doc.item(outside).unwrap().frame, None);
        // Read again as a current file: the stored parent stays, wherever the item is.
        let mut value: Value = serde_json::from_str(&ws.to_json()).unwrap();
        value["boards"][board.to_string()]["doc"]["items"][1]["transform"]["pos"]["x"] = 5_000.into();
        let ws = Workspace::from_json(&value.to_string()).unwrap();
        assert_eq!(ws.board(board).unwrap().doc.item(inside).unwrap().frame, Some(frame));
    }
}
