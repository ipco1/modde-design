//! Every per-kind tool, called once over MCP with the result checked in the saved workspace (MCP parity: each
//! Command has an MCP test). The kind's own rules (bounds, ids, clamping) are tested in fc-core's `kinds/`.

mod common;

use common::Session;
use serde_json::{Value, json};

/// The kind data of an item as JSON, without the kind's name (`{"title": ...}` for `{"Todo": {...}}`).
fn kind(session: &Session, board: u64, item: u64) -> Value {
    let kind = serde_json::to_value(session.item(board, item).kind).unwrap();
    kind.as_object().and_then(|object| object.values().next().cloned()).unwrap()
}

/// The first new part id in a tool's outcome (a task, column, row, ticket or comment).
fn part(outcome: &Value) -> Value {
    outcome["parts"][0].clone()
}

#[test]
fn item_create_refuses_an_asset_id_that_is_a_path() {
    let mut session = Session::new();
    let board = session.project();
    let kind = json!({ "Media": { "asset": "../workspace.json", "media": "Image" } });
    let error = session.fail("item_create", json!({ "board": board, "kind": kind }));
    assert!(error.contains("not an asset id"), "{error}");
}

#[test]
fn page_bookmark_map_file_and_audio_updates_reach_their_card() {
    let mut session = Session::new();
    let board = session.project();
    let page = session.create(board, json!({ "Page": { "title": "Plot" } }));
    session.ok("page_update", json!({ "board": board, "item": page, "title": "Act I", "content": "# Hall" }));
    assert_eq!(kind(&session, board, page)["content"], "# Hall");

    let bookmark = session.create(board, json!({ "Bookmark": { "url": "https://example.com" } }));
    let update = json!({ "board": board, "item": bookmark, "title": "Manor", "shows_image": false });
    session.ok("bookmark_update", update);
    assert_eq!(kind(&session, board, bookmark)["title"], "Manor");

    let map = session.create(board, json!({ "Map": { "name": "Manor" } }));
    let location = json!({ "latitude": 51.5, "longitude": -0.1 });
    session.ok("map_update", json!({ "board": board, "item": map, "address": "1 Hill", "location": location }));
    assert_eq!(kind(&session, board, map)["address"], "1 Hill");

    let file = session.create(board, json!({ "File": { "file_name": "a.pdf" } }));
    session.ok("file_update", json!({ "board": board, "item": file, "file_name": "script.pdf", "size_bytes": 42 }));
    assert_eq!(kind(&session, board, file)["file_name"], "script.pdf");

    let audio = session.create(board, json!({ "Audio": { "url": "https://example.com/howl.mp3" } }));
    let region = json!({ "start_ms": 1000, "end_ms": 2000 });
    session.ok("audio_update", json!({ "board": board, "item": audio, "title": "Howl", "loop_region": region }));
    assert_eq!(kind(&session, board, audio)["loop_region"]["end_ms"], 2000);
}

#[test]
fn swatch_font_and_project_colour_updates_point_at_project_entries() {
    let mut session = Session::new();
    let board = session.project();
    let create = json!({ "project": board, "hex": "#7C3AED", "name": "Violet" });
    let violet = session.ok("project_color_create", create)["colors"][0].clone();
    let create = json!({ "project": board, "hex": "#16A34A", "name": "Moss" });
    let moss = session.ok("project_color_create", create)["colors"][0].clone();
    session.ok("project_color_update", json!({ "color": violet, "name": "Ghost violet" }));
    let view = session.ok("board_read", json!({ "board": board }));
    assert_eq!(view["project"]["colors"][0]["name"], "Ghost violet");

    let swatch = session.create(board, json!({ "Swatch": { "color": violet } }));
    session.ok("swatch_update", json!({ "board": board, "item": swatch, "color": moss }));
    assert_eq!(kind(&session, board, swatch)["color"], moss);

    let create = json!({ "project": board, "family": "Inter", "weights": [400] });
    let font = session.ok("project_font_create", create)["fonts"][0].clone();
    let sample = session.create(board, json!({ "Font": { "font": font } }));
    session.ok("font_update", json!({ "board": board, "item": sample, "sample": "Boo!" }));
    assert_eq!(kind(&session, board, sample)["sample"], "Boo!");
}

#[test]
fn todo_tools_rename_move_delete_and_clear_tasks() {
    let mut session = Session::new();
    let board = session.project();
    let todo = session.create(board, json!({ "Todo": {} }));
    session.ok("todo_update", json!({ "board": board, "item": todo, "title": "Props" }));
    let candles = part(&session.ok("todo_task_add", json!({ "board": board, "item": todo, "text": "Candles" })));
    let fog = part(&session.ok("todo_task_add", json!({ "board": board, "item": todo, "text": "Fog" })));
    let bats = part(&session.ok("todo_task_add", json!({ "board": board, "item": todo, "text": "Bats" })));
    session.ok("todo_task_move", json!({ "board": board, "item": todo, "task": bats, "index": 0 }));
    let tasks: Vec<Value> = kind(&session, board, todo)["tasks"].as_array().unwrap().clone();
    assert_eq!(tasks[0]["text"], "Bats");

    session.ok("todo_task_delete", json!({ "board": board, "item": todo, "tasks": [candles] }));
    session.ok("todo_task_update", json!({ "board": board, "item": todo, "task": fog, "is_done": true }));
    session.ok("todo_clear_done", json!({ "board": board, "item": todo }));
    let list = kind(&session, board, todo);
    assert_eq!(list["title"], "Props");
    assert_eq!(list["tasks"].as_array().unwrap().len(), 1, "{list}");
    assert_eq!(list["tasks"][0]["text"], "Bats");
}

#[test]
fn table_tools_edit_columns_rows_and_cells() {
    let mut session = Session::new();
    let board = session.project();
    let table = session.create(board, json!({ "Table": {} }));
    let at = |extra: Value| {
        let mut args = json!({ "board": board, "item": table });
        args.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        args
    };
    session.ok("table_update", at(json!({ "title": "Shots" })));
    let shot = part(&session.ok("table_column_add", at(json!({ "name": "Shot" }))));
    let notes = part(&session.ok("table_column_add", at(json!({ "name": "Notes" }))));
    let spare = part(&session.ok("table_column_add", at(json!({ "name": "Spare" }))));
    session.ok("table_column_update", at(json!({ "column": notes, "name": "Mood", "width": 200 })));
    session.ok("table_column_move", at(json!({ "column": notes, "index": 0 })));
    session.ok("table_column_delete", at(json!({ "column": spare })));
    let wide = part(&session.ok("table_row_add", at(json!({}))));
    let close = part(&session.ok("table_row_add", at(json!({}))));
    let extra = part(&session.ok("table_row_add", at(json!({}))));
    session.ok("table_row_move", at(json!({ "row": close, "index": 0 })));
    session.ok("table_row_delete", at(json!({ "rows": [extra] })));
    session.ok("table_cell_set", at(json!({ "row": wide, "column": shot, "value": "Wide" })));

    let data = kind(&session, board, table);
    assert_eq!(data["title"], "Shots");
    let columns: Vec<&str> = data["columns"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert_eq!(columns, ["Mood", "Shot"]);
    let rows = data["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["id"], close);
    assert_eq!(rows[1]["cells"][shot.to_string()], "Wide", "{data}");
}

#[test]
fn kanban_tools_edit_columns_and_tickets() {
    let mut session = Session::new();
    let board = session.project();
    let kanban = session.create(board, json!({ "Kanban": {} }));
    let at = |extra: Value| {
        let mut args = json!({ "board": board, "item": kanban });
        args.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        args
    };
    session.ok("kanban_update", at(json!({ "title": "Shoot" })));
    let todo = part(&session.ok("kanban_column_add", at(json!({ "name": "To do" }))));
    let done = part(&session.ok("kanban_column_add", at(json!({ "name": "Done" }))));
    let spare = part(&session.ok("kanban_column_add", at(json!({ "name": "Spare" }))));
    let red = json!({ "type": "palette", "name": "red" });
    session.ok("kanban_column_update", at(json!({ "column": done, "name": "Wrapped", "color": red })));
    session.ok("kanban_column_move", at(json!({ "column": done, "index": 0 })));
    let cast = part(&session.ok("kanban_ticket_add", at(json!({ "column": spare, "title": "Cast" }))));
    let drop = part(&session.ok("kanban_ticket_add", at(json!({ "column": todo, "title": "Drop me" }))));
    session.ok("kanban_column_delete", at(json!({ "column": spare, "tickets_to": todo })));
    session.ok("kanban_ticket_update", at(json!({ "ticket": cast, "title": "Cast the ghost", "assignees": [0] })));
    session.ok("kanban_ticket_move", at(json!({ "ticket": cast, "column": done })));
    session.ok("kanban_ticket_delete", at(json!({ "tickets": [drop] })));

    let data = kind(&session, board, kanban);
    assert_eq!(data["title"], "Shoot");
    let columns = data["columns"].as_array().unwrap();
    assert_eq!(columns.len(), 2, "{data}");
    assert_eq!((&columns[0]["name"], &columns[0]["color"]), (&json!("Wrapped"), &red));
    let tickets = data["tickets"].as_array().unwrap();
    assert_eq!(tickets.len(), 1, "{data}");
    assert_eq!((&tickets[0]["title"], &tickets[0]["column"]), (&json!("Cast the ghost"), &done));
}

#[test]
fn kanban_tickets_are_pulled_out_as_cards_edited_and_put_back() {
    let mut session = Session::new();
    let board = session.project();
    let kanban = session.create(board, json!({ "Kanban": {
        "columns": [{ "name": "To do" }, { "name": "Done" }],
        "tickets": [{ "column": 0, "title": "Cast" }],
    } }));
    let data = kind(&session, board, kanban);
    let (cast, done) = (data["tickets"][0]["id"].clone(), data["columns"][1]["id"].clone());
    let detach = json!({ "board": board, "item": kanban, "ticket": cast, "pos": { "x": 800, "y": 40 } });
    let card = session.ok("kanban_ticket_detach", detach)["items"][0].as_u64().unwrap();
    assert_eq!(kind(&session, board, card)["title"], "Cast");
    assert_eq!(kind(&session, board, kanban)["tickets"], json!([]));

    session.ok("kanban_ticket_update", json!({ "board": board, "item": card, "title": "Cast the ghost" }));
    let attach = json!({ "board": board, "item": kanban, "card": card, "column": done });
    session.ok("kanban_ticket_attach", attach);
    let tickets = kind(&session, board, kanban)["tickets"].clone();
    assert_eq!((&tickets[0]["title"], &tickets[0]["column"]), (&json!("Cast the ghost"), &done), "{tickets}");
    assert_eq!(session.item_count(board), 1, "the card is gone");

    let standalone = session.create(board, json!({ "Ticket": { "title": "Fog" } }));
    assert_eq!(kind(&session, board, standalone)["title"], "Fog");
}

#[test]
fn a_ticket_cards_description_is_read_and_ticked_with_the_rich_text_tools() {
    let mut session = Session::new();
    let board = session.project();
    let card = session.create(board, json!({ "Ticket": { "title": "Fog", "description": "Props\n- [ ] dry ice" } }));
    let read = session.ok("rich_text_read", json!({ "board": board, "item": card }));
    assert_eq!(read["lines"][1]["kind"], "check", "{read}");
    session.ok("rich_text_check_toggle", json!({ "board": board, "item": card, "line": 1 }));
    assert_eq!(kind(&session, board, card)["description"], "Props\n- [x] dry ice");
}

#[test]
fn drawing_tools_add_and_erase_strokes_and_attach() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "hall" } }));
    let drawing = session.create(board, json!({ "Drawing": {} }));
    let stroke = |x: f32| {
        let points = json!([{ "x": x, "y": 0 }, { "x": x + 10.0, "y": 5 }]);
        json!({ "points": points, "color": [0, 0, 0, 255], "width": 2 })
    };
    for x in [0.0, 50.0] {
        session.ok("drawing_stroke_add", json!({ "board": board, "item": drawing, "stroke": stroke(x) }));
    }
    let second = kind(&session, board, drawing)["strokes"][1].clone();
    session.ok("drawing_strokes_erase", json!({ "board": board, "item": drawing, "strokes": [0] }));
    session.ok("drawing_update", json!({ "board": board, "item": drawing, "attached_to": note }));
    let data = kind(&session, board, drawing);
    assert_eq!(data["strokes"].as_array().unwrap().len(), 1);
    assert_eq!(data["strokes"][0]["points"].as_array().unwrap().len(), second["points"].as_array().unwrap().len());
    // The box refits to the stroke that is left: (50, 0)–(60, 5), 2 wide.
    assert_eq!(session.item(board, drawing).transform.pos, fc_core::v2(55.0, 2.5));
    assert_eq!(data["attached_to"], note);
}

#[test]
fn comment_tools_edit_delete_and_resolve() {
    let mut session = Session::new();
    let board = session.project();
    let thread = session.create(board, json!({ "Comment": {} }));
    let first = part(&session.ok("comment_add", json!({ "board": board, "item": thread, "text": "Darker" })));
    let second = part(&session.ok("comment_add", json!({ "board": board, "item": thread, "text": "Oops" })));
    session.ok("comment_edit", json!({ "board": board, "item": thread, "comment": first, "text": "Much darker" }));
    session.ok("comment_delete", json!({ "board": board, "item": thread, "comment": second }));
    session.ok("comment_resolve", json!({ "board": board, "item": thread, "is_resolved": true }));
    let data = kind(&session, board, thread);
    assert_eq!(data["messages"].as_array().unwrap().len(), 1);
    assert_eq!(data["messages"][0]["text"], "Much darker");
    assert!(data["messages"][0]["edited_at_ms"].is_u64());
    assert_eq!(data["is_resolved"], true);
}

#[test]
fn image_stack_tools_stack_images_and_split_them_back() {
    let mut session = Session::new();
    let board = session.project();
    let images: Vec<u64> = ["a.png", "b.png", "c.png"]
        .into_iter()
        .map(|asset| session.create(board, json!({ "Media": { "asset": asset, "media": "Image" } })))
        .collect();
    let stack = session.ok("image_stack_create", json!({ "board": board, "items": images }))["items"][0].clone();
    assert_eq!(session.item_count(board), 1);
    assert_eq!(kind(&session, board, stack.as_u64().unwrap())["images"].as_array().unwrap().len(), 3);
    session.ok("image_stack_split", json!({ "board": board, "item": stack }));
    assert_eq!(session.item_count(board), 3);
    let error = session.fail("image_stack_create", json!({ "board": board, "items": [images[0]] }));
    assert!(error.contains("at least two"), "{error}");
}

/// A PNG header saying `width` × `height` (enough for the import and for reading the size).
fn png_header(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR".to_vec();
    bytes.extend_from_slice(&width.to_be_bytes());
    bytes.extend_from_slice(&height.to_be_bytes());
    bytes.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
    bytes
}

/// Imports a `width` × `height` PNG onto `board` as a media card; returns its id.
fn import_png(session: &mut Session, board: u64, name: &str, width: u32, height: u32) -> u64 {
    let path = session.root().join(name);
    std::fs::create_dir_all(session.root()).unwrap();
    std::fs::write(&path, png_header(width, height)).unwrap();
    let files = json!([{ "path": path.display().to_string() }]);
    session.ok("media_import", json!({ "board": board, "files": files }))["items"][0].as_u64().unwrap()
}

#[test]
fn image_tools_crop_adjust_credit_and_replace_a_card() {
    let mut session = Session::new();
    let board = session.project();
    let image = import_png(&mut session, board, "wide.png", 400, 200);

    // A square ratio without a crop: the server reads the file's size and the card turns square.
    session.ok("image_crop", json!({ "board": board, "item": image, "ratio": { "width": 1, "height": 1 } }));
    let item = session.item(board, image);
    let edits = item.image.clone().unwrap();
    assert_eq!(edits.crop.unwrap().width, 0.5);
    assert_eq!(item.transform.size.x, item.transform.size.y);

    session.ok("image_adjust", json!({ "board": board, "item": image, "saturation": -100 }));
    assert_eq!(session.item(board, image).image.unwrap().adjust.saturation, -100);
    // The credit is the item's origin, set like any item field.
    let origin = json!({ "site": "Pexels", "author": "Ana" });
    session.ok("item_update", json!({ "board": board, "item": image, "origin": origin }));
    let info = session.ok("image_info", json!({ "board": board, "item": image }));
    assert_eq!(info["files"][0]["attribution"], "Ana · Pexels");
    assert_eq!(info["files"][0]["source_size"], json!([400, 200]));
    assert!(info["files"][0]["path"].as_str().unwrap().ends_with(".png"));

    let tall = session.root().join("tall.png");
    std::fs::write(&tall, png_header(100, 200)).unwrap();
    let file = json!({ "path": tall.display().to_string() });
    session.ok("image_replace", json!({ "board": board, "item": image, "file": file }));
    let item = session.item(board, image);
    assert_eq!(item.transform.size.y, item.transform.size.x * 2.0, "the card takes the new file's shape");
    assert_eq!(item.image.unwrap().crop, None, "replacing clears the crop");
    assert_eq!(item.origin, None, "and the old file's credit");
    let error = session.fail("image_replace", json!({ "board": board, "item": image, "asset": "../../x.png" }));
    assert!(error.contains("not an asset id"), "{error}");
}

/// Writes a `size` × `size` PNG of `picture(x, y)` into the project folder and imports it as a media card.
fn import_picture(
    session: &mut Session,
    board: u64,
    name: &str,
    size: u32,
    picture: impl Fn(u32, u32) -> [u8; 4],
) -> u64 {
    let path = session.root().join(name);
    std::fs::create_dir_all(session.root()).unwrap();
    image::RgbaImage::from_fn(size, size, |x, y| image::Rgba(picture(x, y))).save(&path).unwrap();
    let files = json!([{ "path": path.display().to_string() }]);
    session.ok("media_import", json!({ "board": board, "files": files }))["items"][0].as_u64().unwrap()
}

fn asset_of(session: &Session, board: u64, item: u64) -> String {
    match session.item(board, item).kind {
        fc_core::ItemKind::Media { asset, .. } => asset,
        other => panic!("{other:?}"),
    }
}

#[test]
fn image_remove_background_cuts_a_plain_background_and_keeps_the_cards_crop_credit_and_size() {
    let mut session = Session::new();
    let board = session.project();
    let disc = |x: u32, y: u32| {
        let is_inside = (x as f32 - 31.5).hypot(y as f32 - 31.5) <= 14.0;
        if is_inside { [200, 30, 30, 255] } else { [255; 4] }
    };
    let image = import_picture(&mut session, board, "product.png", 64, disc);
    let left_half = json!({ "x": 0.0, "y": 0.0, "width": 0.5, "height": 1.0 });
    session.ok("image_crop", json!({ "board": board, "item": image, "crop": left_half }));
    let origin = json!({ "site": "Studio", "author": "Ana" });
    session.ok("item_update", json!({ "board": board, "item": image, "origin": origin }));
    let original = asset_of(&session, board, image);
    let before = session.item(board, image);

    let result = session.ok("image_remove_background", json!({ "board": board, "item": image }));
    let cut_out = asset_of(&session, board, image);
    assert_ne!(cut_out, original, "the card shows the new file");
    assert_eq!(result["asset"], json!(cut_out));
    assert!(result["removed_percent"].as_f64().unwrap() > 70.0, "{result}");
    assert_eq!(result["background"], json!([255, 255, 255]));
    let assets = session.root().join("assets");
    assert!(assets.join(&original).exists(), "the original file stays in the project");
    let stored = image::open(assets.join(&cut_out)).unwrap().to_rgba8();
    assert_eq!((stored.get_pixel(0, 0).0[3], stored.get_pixel(32, 32).0[3]), (0, 255));

    let after = session.item(board, image);
    assert_eq!(after.image, before.image, "the crop stays");
    assert_eq!(after.origin, before.origin, "so does the credit");
    assert_eq!(after.transform, before.transform, "and the size and place");
}

#[test]
fn image_remove_background_refuses_a_busy_background_a_gif_and_a_bad_card_and_stores_nothing() {
    let mut session = Session::new();
    let board = session.project();
    let noise = |x: u32, y: u32| [(x * 8) as u8, (y * 8) as u8, (x * y) as u8, 255];
    let busy = import_picture(&mut session, board, "busy.png", 32, noise);
    let busy_asset = asset_of(&session, board, busy);
    let error = session.fail("image_remove_background", json!({ "board": board, "item": busy }));
    assert!(error.contains("not one plain colour"), "{error}");
    assert_eq!(asset_of(&session, board, busy), busy_asset, "the card keeps its picture");
    let stored = std::fs::read_dir(session.root().join("assets")).unwrap().count();
    assert_eq!(stored, 1, "a refused cut leaves no file behind");

    let gif = session.create(board, json!({ "Media": { "asset": "0123456789abcdef.gif", "media": "Gif" } }));
    let error = session.fail("image_remove_background", json!({ "board": board, "item": gif }));
    assert!(error.contains("only an image card can be cut out"), "{error}");
    let note = session.create(board, json!({ "Note": { "text": "Fog" } }));
    assert!(session.fail("image_remove_background", json!({ "board": board, "item": note })).contains("not an image"));
    assert!(session.fail("image_remove_background", json!({ "board": board, "item": 999 })).contains("does not exist"));
}

#[test]
fn image_remove_background_tolerance_decides_what_counts_as_background() {
    let mut session = Session::new();
    let board = session.project();
    // A pale grey subject on white: kept at a low tolerance, taken for background (and refused) at a high one.
    let pale = |x: u32, y: u32| {
        let is_inside = (x as f32 - 31.5).hypot(y as f32 - 31.5) <= 14.0;
        if is_inside { [225, 225, 225, 255] } else { [255; 4] }
    };
    let image = import_picture(&mut session, board, "pale.png", 64, pale);
    let error = session.fail("image_remove_background", json!({ "board": board, "item": image, "tolerance": 40 }));
    assert!(error.contains("nothing would be left"), "{error}");
    session.ok("image_remove_background", json!({ "board": board, "item": image, "tolerance": 8 }));
    let cut_out = asset_of(&session, board, image);
    let stored = image::open(session.root().join("assets").join(cut_out)).unwrap().to_rgba8();
    assert_eq!(stored.get_pixel(32, 32).0, [225, 225, 225, 255], "the pale subject stays");
}

#[test]
fn project_images_lists_each_file_once_and_stack_tools_reorder_and_pull() {
    let mut session = Session::new();
    let board = session.project();
    let a = import_png(&mut session, board, "a.png", 10, 10);
    let b = import_png(&mut session, board, "b.png", 20, 10);
    let asset_of = |session: &Session, item| match session.item(board, item).kind {
        fc_core::ItemKind::Media { asset, .. } => asset,
        other => panic!("{other:?}"),
    };
    let first_asset = asset_of(&session, a);
    session.create(board, json!({ "Media": { "asset": first_asset, "media": "Image" } }));
    let gallery = session.ok("project_images", json!({ "board": board }));
    let gallery = gallery["result"].as_array().unwrap().clone();
    assert_eq!(gallery.len(), 2);
    assert_eq!(gallery[0]["uses"], 2);

    let stack = session.ok("image_stack_create", json!({ "board": board, "items": [a, b] }))["items"][0].clone();
    session.ok("image_stack_reorder", json!({ "board": board, "item": stack, "from": 1, "to": 0 }));
    let images = kind(&session, board, stack.as_u64().unwrap())["images"].clone();
    assert_ne!(images[0]["asset"], json!(first_asset), "b is on top now");
    let pulled = session.ok("image_stack_pull", json!({ "board": board, "item": stack, "index": 1 }))["items"][0].clone();
    assert_eq!(asset_of(&session, pulled.as_u64().unwrap()), first_asset);
    let error = session.fail("image_stack_pull", json!({ "board": board, "item": stack, "index": 0 }));
    assert!(error.contains("at least one"), "{error}");
}
