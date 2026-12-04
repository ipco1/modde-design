use super::fetch::FETCH_THREADS;
use super::*;
use fc_core::Document;
use fc_core::assets::{ImportedAsset, MediaKind};
use fc_core::command::ProjectCreate;
use fc_core::kinds::bookmark::kind_for_url;
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// A 1x1 RGBA PNG.
const PNG_1X1: [u8; 67] = [
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49,
    0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00,
    0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

/// An offline server on a temp project, with one project board.
fn server() -> (tempfile::TempDir, Server, BoardId) {
    let dir = tempfile::tempdir().unwrap();
    let mut server = Server::new(dir.path().join("proj"), true);
    let initialize =
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "clientInfo": { "name": "kiro" } } });
    server.handle(initialize).expect("a reply");
    let created = server
        .apply(Command::ProjectCreate(ProjectCreate { name: "Manor".into() }))
        .unwrap();
    let board = created.boards[0];
    // The project is the user's setup, not the call's: an undo of the call must leave it.
    server.checkpoint().unwrap();
    (dir, server, board)
}

fn args(board: BoardId, items: Value) -> BatchCreate {
    serde_json::from_value(json!({ "board": board, "items": items })).unwrap()
}

fn board_of(server: &mut Server, board: BoardId) -> Document {
    server.board_doc(board).unwrap().0
}

fn note(text: &str) -> Value {
    json!({ "kind": { "Note": { "text": text } } })
}

/// A web that answers every image with a 2:1 picture credited to Ana, a bank id `bad` with a failure, and an
/// address with a bare card and a note.
fn fake_web(web: &WebKind, _assets_dir: &Path) -> Result<WebItem, String> {
    match web {
        WebKind::FromImageBank { image } if image == "bad" => Err("the image bank couldn't be reached: boom".into()),
        WebKind::FromImageBank { image } => {
            let asset = ImportedAsset {
                id: format!("{image}.png"),
                kind: MediaKind::Image,
                size: Some((400, 200)),
                original_name: format!("{image}.png"),
            };
            let origin = Origin {
                url: format!("https://example.com/{image}"),
                author: "Ana".into(),
                site: "Flickr via Openverse".into(),
                license: "CC BY 2.0".into(),
                ..Origin::default()
            };
            Ok(WebItem::Picture {
                asset,
                origin,
                name: format!("Picture {image}"),
            })
        }
        WebKind::FromUrl { url } => {
            let kind = kind_for_url(url).map_err(|error| error.0)?;
            Ok(WebItem::Card {
                kind,
                note: Some(format!("{url}: the preview could not be fetched (offline)")),
            })
        }
    }
}

fn no_web(_web: &WebKind, _assets_dir: &Path) -> Result<WebItem, String> {
    panic!("nothing should have been fetched");
}

#[test]
fn web_entries_become_credited_pictures_and_cards_in_one_command_and_one_undo_step() {
    let (_dir, mut server, board) = server();
    let items = json!([
        { "key": "wall", "kind": { "Wall": { "title": "Fog" } } },
        { "key": "a", "kind": { "FromImageBank": { "image": "p1" } }, "wall": "wall", "caption": "Dawn" },
        { "kind": { "FromUrl": { "url": "https://example.com/post" } }, "wall": "wall" },
        note("a plain note"),
    ]);
    let answer = run_with(&mut server, args(board, items), &fake_web).unwrap();
    assert_eq!(answer["items"].as_array().map(Vec::len), Some(4), "{answer}");
    assert_eq!(answer["skipped"], Value::Null, "nothing was skipped: {answer}");
    assert_eq!(
        answer["notes"],
        json!(["item 2: https://example.com/post: the preview could not be fetched (offline)"])
    );
    let doc = board_of(&mut server, board);
    let picture = doc.item(answer["names"]["a"].as_u64().unwrap()).unwrap();
    assert_eq!(
        picture.kind,
        ItemKind::Media {
            asset: "p1.png".into(),
            media: MediaKind::Image
        }
    );
    assert_eq!(picture.name, "Picture p1");
    assert_eq!(picture.caption, "Dawn");
    let credit = picture.origin.as_ref().expect("the picture is credited");
    assert_eq!((credit.author.as_str(), credit.license.as_str()), ("Ana", "CC BY 2.0"));
    assert_eq!(
        picture.transform.size.y / picture.transform.size.x,
        0.5,
        "the picture's own proportions, in the wall"
    );
    server.history(false).unwrap();
    assert!(
        board_of(&mut server, board).items.is_empty(),
        "one undo takes the whole call back"
    );
}

#[test]
fn a_failed_fetch_is_skipped_at_its_own_place_in_the_list_and_the_rest_is_made() {
    let (_dir, mut server, board) = server();
    let items = json!([
        { "key": "lost", "kind": { "FromImageBank": { "image": "bad" } } },
        { "key": "a", "kind": { "Note": { "text": "a" } } },
        { "kind": { "Note": { "text": "stray" } }, "wall": "nowhere" },
    ]);
    let mut call = args(board, items);
    call.links = serde_json::from_value(json!([{ "from": "a", "to": "lost" }])).unwrap();
    let answer = run_with(&mut server, call, &fake_web).unwrap();
    assert_eq!(answer["items"].as_array().map(Vec::len), Some(1), "{answer}");
    let skipped = answer["skipped"].as_array().unwrap();
    let place = |at: usize| {
        (
            skipped[at]["part"].as_str().unwrap(),
            skipped[at]["index"].as_u64().unwrap(),
        )
    };
    assert_eq!(
        (place(0), place(1), place(2)),
        (("item", 0), ("item", 2), ("link", 0)),
        "{answer}"
    );
    assert_eq!(skipped[0]["key"], "lost");
    assert!(skipped[0]["reason"].as_str().unwrap().contains("boom"));
    assert!(
        skipped[1]["reason"].as_str().unwrap().contains("nowhere"),
        "counted as the call lists it, not as the core got it"
    );
    assert!(
        skipped[2]["reason"].as_str().unwrap().contains("\"lost\""),
        "a link to what failed is skipped too"
    );
}

#[test]
fn a_call_where_every_entry_fails_says_so_with_the_calls_own_numbers() {
    let (_dir, mut server, board) = server();
    let only_fetches = args(board, json!([{ "kind": { "FromImageBank": { "image": "bad" } } }]));
    let error = run_with(&mut server, only_fetches, &fake_web).unwrap_err();
    assert!(
        error.starts_with("nothing was created: item 0: ") && error.contains("boom"),
        "{error}"
    );

    let items = json!([{ "kind": { "FromImageBank": { "image": "bad" } } }, { "kind": { "Note": { "text": "x" } }, "wall": "nowhere" }]);
    let error = run_with(&mut server, args(board, items), &fake_web).unwrap_err();
    assert!(
        error.contains("item 1: no item with key \"nowhere\""),
        "the core's item 0 is the call's item 1: {error}"
    );
    assert!(error.contains("item 0: the image bank couldn't be reached"), "{error}");
    assert!(board_of(&mut server, board).items.is_empty());
}

#[test]
fn a_refusal_of_the_whole_call_is_renumbered_and_anything_else_is_left_alone() {
    let own = [Skipped {
        part: SkippedPart::Item,
        index: 0,
        key: None,
        reason: "boom".into(),
    }];
    let message = "nothing was created: item 0: a; item 1: b: c; link 0: d";
    assert_eq!(
        refused_call(message, &[2, 5], &own),
        "nothing was created: item 2: a; item 5: b: c; link 0: d; item 0: boom"
    );
    assert_eq!(
        refused_call("board 3 does not exist", &[2], &own),
        "board 3 does not exist"
    );
    assert_eq!(
        refused_call("nothing was created: item 9: x", &[0], &[]),
        "nothing was created: item 9: x",
        "out of range"
    );
}

#[test]
fn more_than_forty_web_entries_are_refused_before_anything_is_fetched() {
    let (_dir, mut server, board) = server();
    let items: Vec<Value> = (0..=MAX_WEB_ENTRIES)
        .map(|number| json!({ "kind": { "FromImageBank": { "image": format!("p{number}") } } }))
        .collect();
    let error = run_with(&mut server, args(board, json!(items)), &no_web).unwrap_err();
    assert!(error.contains("at most 40 pictures and links"), "{error}");
    assert!(board_of(&mut server, board).items.is_empty());
}

#[test]
fn a_web_entry_cannot_bring_a_credit_of_its_own_and_a_missing_board_fetches_nothing() {
    let (_dir, mut server, board) = server();
    let items = json!([{ "kind": { "FromUrl": { "url": "https://example.com/a.png" } }, "origin": { "author": "Me", "site": "Mine" } }, note("kept")]);
    let answer = run_with(&mut server, args(board, items), &no_web).unwrap();
    assert_eq!(answer["items"].as_array().map(Vec::len), Some(1));
    assert!(
        answer["skipped"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("leave out `origin`"),
        "{answer}"
    );

    let missing = args(
        999,
        json!([{ "kind": { "FromUrl": { "url": "https://example.com/a.png" } } }]),
    );
    let error = run_with(&mut server, missing, &no_web).unwrap_err();
    assert!(error.contains("999"), "{error}");
}

#[test]
fn a_picture_already_in_the_project_is_checked_and_sized_from_its_file() {
    let (_dir, mut server, board) = server();
    let assets_dir = project::assets_dir(server.root());
    let dot = assets::import_bytes(&assets_dir, &PNG_1X1, "png", "dot.png").unwrap();
    let items = json!([
        { "key": "dot", "kind": { "Media": { "asset": dot.id, "media": "Image" } } },
        { "kind": { "Media": { "asset": "0000.png", "media": "Image" } } },
        { "kind": { "Media": { "asset": "../workspace.json", "media": "Image" } } },
        { "kind": { "Media": { "asset": dot.id, "media": "Image" } }, "size": { "x": 50, "y": 20 } },
    ]);
    let answer = run_with(&mut server, args(board, items), &no_web).unwrap();
    let doc = board_of(&mut server, board);
    let dot_card = doc.item(answer["names"]["dot"].as_u64().unwrap()).unwrap();
    assert_eq!(dot_card.transform.size, v2(280.0, 280.0), "square, as its file is");
    let sized = doc.item(answer["items"][1].as_u64().unwrap()).unwrap();
    assert_eq!(sized.transform.size, v2(50.0, 20.0), "a size asked for wins");
    let reasons: Vec<&str> = answer["skipped"]
        .as_array()
        .unwrap()
        .iter()
        .map(|part| part["reason"].as_str().unwrap())
        .collect();
    assert!(
        reasons[0].contains("not in this project") && reasons[1].contains("not an asset id"),
        "{reasons:?}"
    );
}

#[test]
fn plain_items_links_and_a_layout_need_no_web() {
    let (_dir, mut server, board) = server();
    let items = json!([{ "key": "a", "kind": { "Note": { "text": "a" } } }, { "key": "b", "kind": { "Note": { "text": "b" } } }]);
    let mut call = args(board, items);
    call.links = serde_json::from_value(json!([{ "from": "a", "to": "b", "label": "then" }])).unwrap();
    call.layout = serde_json::from_value(json!({ "shape": "flow" })).ok();
    let answer = run_with(&mut server, call, &no_web).unwrap();
    assert_eq!(created_ids(&answer).len(), 2);
    assert_eq!(answer["links"].as_array().map(Vec::len), Some(1));
    let doc = board_of(&mut server, board);
    assert!(
        doc.item(created_ids(&answer)[0]).unwrap().transform.pos.y
            < doc.item(created_ids(&answer)[1]).unwrap().transform.pos.y
    );
}

fn created_ids(answer: &Value) -> Vec<u64> {
    answer["items"]
        .as_array()
        .map(|items| items.iter().filter_map(Value::as_u64).collect())
        .unwrap_or_default()
}

#[test]
fn links_alone_can_join_items_that_are_already_on_the_board() {
    let (_dir, mut server, board) = server();
    let first = run_with(&mut server, args(board, json!([note("a"), note("b")])), &no_web).unwrap();
    let (a, b) = (created_ids(&first)[0], created_ids(&first)[1]);
    let mut links_only = args(board, json!([]));
    links_only.links = serde_json::from_value(json!([{ "from": a, "to": b }])).unwrap();
    let answer = run_with(&mut server, links_only, &no_web).unwrap();
    assert_eq!(answer["links"].as_array().map(Vec::len), Some(1));
    let nothing = run_with(&mut server, args(board, json!([])), &no_web).unwrap_err();
    assert!(nothing.contains("nothing to create"), "{nothing}");
}

// ------------------------------------------------------------------ fetching

#[test]
fn fetches_run_several_at_a_time_and_come_back_in_the_order_of_the_jobs() {
    let jobs: Vec<WebKind> = (0..12)
        .map(|number| WebKind::FromImageBank {
            image: format!("p{number}"),
        })
        .collect();
    let job_refs: Vec<&WebKind> = jobs.iter().collect();
    let running = AtomicUsize::new(0);
    let most_at_once = AtomicUsize::new(0);
    let slow = |web: &WebKind, assets_dir: &Path| {
        let now = running.fetch_add(1, Ordering::SeqCst) + 1;
        most_at_once.fetch_max(now, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(40));
        running.fetch_sub(1, Ordering::SeqCst);
        fake_web(web, assets_dir)
    };
    let results = fetch_all(&job_refs, Path::new("."), &slow, Duration::from_secs(30));
    assert_eq!(results.len(), 12);
    for (number, result) in results.iter().enumerate() {
        let Ok(WebItem::Picture { asset, .. }) = result else {
            panic!("job {number} did not give a picture")
        };
        assert_eq!(asset.id, format!("p{number}.png"), "in the order of the jobs");
    }
    let most = most_at_once.load(Ordering::SeqCst);
    assert!((2..=FETCH_THREADS).contains(&most), "{most} fetches ran at once");
}

#[test]
fn jobs_not_started_before_the_budget_ran_out_are_not_run_and_say_so() {
    let jobs = vec![
        WebKind::FromUrl {
            url: "https://example.com/a".into()
        };
        3
    ];
    let job_refs: Vec<&WebKind> = jobs.iter().collect();
    let results = fetch_all(&job_refs, Path::new("."), &no_web, Duration::ZERO);
    assert_eq!(results.len(), 3);
    for result in results {
        assert!(matches!(result, Err(reason) if reason.contains("time for fetching ran out")));
    }
    assert!(fetch_all(&[], Path::new("."), &no_web, Duration::ZERO).is_empty());
}

// ------------------------------------------------------------------ the arguments

#[test]
fn the_two_web_kinds_are_told_from_an_item_kind_by_name_and_a_wrong_kind_says_what_is_wrong() {
    let kind = |value: Value| serde_json::from_value::<BatchKind>(value);
    assert!(matches!(
        kind(json!({ "FromUrl": { "url": "https://a.com" } })),
        Ok(BatchKind::Web(WebKind::FromUrl { .. }))
    ));
    assert!(matches!(
        kind(json!({ "FromImageBank": { "image": "ab-12" } })),
        Ok(BatchKind::Web(WebKind::FromImageBank { .. }))
    ));
    assert!(matches!(
        kind(json!({ "Note": { "text": "x" } })),
        Ok(BatchKind::Item(ItemKind::Note { .. }))
    ));
    assert!(matches!(kind(json!("Ellipse")), Ok(BatchKind::Item(ItemKind::Ellipse))));
    for name in WebKind::NAMES {
        let mut object = serde_json::Map::new();
        object.insert(name.to_owned(), json!({}));
        let error = kind(Value::Object(object)).unwrap_err().to_string();
        assert!(error.contains("missing field"), "{name}: {error}");
    }
    let wrong_note = kind(json!({ "Note": { "txt": "x" } })).unwrap_err().to_string();
    assert!(wrong_note.contains("missing field `text`"), "{wrong_note}");
    let unknown = kind(json!({ "Sticker": {} })).unwrap_err().to_string();
    assert!(unknown.contains("unknown variant `Sticker`"), "{unknown}");
    assert!(kind(json!(42)).is_err() && kind(json!(null)).is_err() && kind(json!([])).is_err());
}

#[test]
fn an_entry_of_the_tool_takes_every_field_an_entry_of_the_command_takes() {
    let properties = |schema: schemars::Schema| -> Vec<String> {
        let value = serde_json::to_value(schema).unwrap();
        let mut names: Vec<String> = value["properties"].as_object().unwrap().keys().cloned().collect();
        names.sort();
        names
    };
    let tool = properties(schemars::schema_for!(BatchItem));
    let command = properties(schemars::schema_for!(NewItem));
    assert_eq!(
        tool, command,
        "a field added to the command's entry must be added to the tool's too"
    );
    let tool_call = properties(schemars::schema_for!(BatchCreate));
    assert_eq!(
        tool_call,
        properties(schemars::schema_for!(ItemsCreate)),
        "and so must one of the call's"
    );
}
