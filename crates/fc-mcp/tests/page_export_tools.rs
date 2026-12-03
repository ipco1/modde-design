//! MCP tests for pages as documents and boards as documents (DR5.3.7, DR14.1.3, DR14.1.4, DR14.2): Word and PDF
//! files of a page, several pages in one zip, a video put in a page, and a board as Markdown, text, Word or a zip of
//! its files. Each tool is called over JSON-RPC on an offline project and the files it wrote are read back.

mod common;

use common::Session;
use fc_core::ItemKind;
use serde_json::json;
use std::io::Read;
use std::path::Path;

/// A valid 1x1 RGBA PNG.
const PNG_1X1: [u8; 67] = [
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49,
    0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00,
    0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn entry_names(zip_path: &Path) -> Vec<String> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(zip_path).unwrap()).unwrap();
    (0..archive.len()).map(|index| archive.by_index(index).unwrap().name().unwrap().into_owned()).collect()
}

fn entry_text(zip_path: &Path, name: &str) -> String {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(zip_path).unwrap()).unwrap();
    let mut text = String::new();
    archive.by_name(name).unwrap().read_to_string(&mut text).unwrap();
    text
}

#[test]
fn page_export_writes_a_word_file_and_a_pdf_and_needs_a_path_for_both() {
    let mut session = Session::new();
    let board = session.project();
    let content = "## Hall\n- [x] **dark**\n\n| a | b |\n| --- | --- |\n| 1 | 2 |";
    let page = session.create(board, json!({ "Page": { "title": "Act I", "content": content } }));
    let folder = tempfile::tempdir().unwrap();

    let word_path = folder.path().join("act.docx");
    let word = session.ok(
        "page_export",
        json!({ "board": board, "item": page, "format": "word", "path": word_path.to_str().unwrap() }),
    );
    assert_eq!(word["file_name"], "Act I.docx");
    assert_eq!(word["saved_to"], word_path.display().to_string());
    assert!(word.get("text").is_none(), "a Word file has no text answer: {word}");
    let document = entry_text(&word_path, "word/document.xml");
    assert!(document.contains("Hall") && document.contains("dark"), "{document}");

    let pdf_path = folder.path().join("act.pdf");
    session.ok("page_export", json!({ "board": board, "item": page, "format": "pdf", "path": pdf_path.to_str().unwrap() }));
    assert!(std::fs::read(&pdf_path).unwrap().starts_with(b"%PDF-"));

    let error = session.fail("page_export", json!({ "board": board, "item": page, "format": "pdf" }));
    assert!(error.contains("give `path`"), "{error}");
    let relative = session.fail("page_export", json!({ "board": board, "item": page, "path": "act.md" }));
    assert!(relative.contains("absolute"), "{relative}");
}

#[test]
fn page_export_can_also_write_markdown_to_a_file() {
    let mut session = Session::new();
    let board = session.project();
    let page = session.create(board, json!({ "Page": { "title": "Act I", "content": "Dark hall" } }));
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("act.md");
    let answer = session.ok("page_export", json!({ "board": board, "item": page, "path": path.to_str().unwrap() }));
    assert_eq!(answer["text"], "# Act I\n\nDark hall\n");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "# Act I\n\nDark hall\n");
}

#[test]
fn pages_export_puts_the_chosen_pages_or_all_of_them_in_one_zip() {
    let mut session = Session::new();
    let board = session.project();
    let first = session.create(board, json!({ "Page": { "title": "Act I", "content": "one" } }));
    let second = session.create(board, json!({ "Page": { "title": "Act I", "content": "two" } }));
    session.create(board, json!({ "Page": { "title": "Act II", "content": "three" } }));
    session.create(board, json!({ "Note": { "text": "not a page" } }));
    let folder = tempfile::tempdir().unwrap();

    let all = folder.path().join("all.zip");
    let answer = session.ok("pages_export", json!({ "board": board, "path": all.to_str().unwrap() }));
    assert_eq!(answer["pages"], 3);
    assert_eq!(entry_names(&all), ["Act I.md", "Act I (2).md", "Act II.md"]);

    let two = folder.path().join("two.zip");
    session.ok(
        "pages_export",
        json!({ "board": board, "items": [second, first], "format": "word", "path": two.to_str().unwrap() }),
    );
    assert_eq!(entry_names(&two), ["Act I.docx", "Act I (2).docx"]);
    assert_eq!(entry_text(&all, "Act I (2).md"), "# Act I\n\ntwo\n");
}

#[test]
fn pages_export_refuses_a_missing_page_a_note_and_a_board_without_pages() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "hi" } }));
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("x.zip");
    let none = session.fail("pages_export", json!({ "board": board, "path": path.to_str().unwrap() }));
    assert!(none.contains("has no pages"), "{none}");
    let not_a_page = session.fail("pages_export", json!({ "board": board, "items": [note], "path": path.to_str().unwrap() }));
    assert!(not_a_page.contains("not a page"), "{not_a_page}");
    let missing = session.fail("pages_export", json!({ "board": board, "items": [999], "path": path.to_str().unwrap() }));
    assert!(missing.contains("does not exist"), "{missing}");
    assert!(!path.exists(), "a refused export writes nothing");
}

#[test]
fn page_video_insert_puts_a_video_line_in_the_text_and_refuses_a_card_that_is_not_a_video() {
    let mut session = Session::new();
    let board = session.project();
    let page = session.create(board, json!({ "Page": { "content": "# Act I\nThe hall" } }));
    let video = session.create(board, json!({ "Media": { "asset": "ab12.mp4", "media": "Video" } }));
    let note = session.create(board, json!({ "Note": { "text": "hi" } }));

    session.ok(
        "page_video_insert",
        json!({ "board": board, "item": page, "source": { "type": "item", "board": board, "item": video },
                "caption": "Walk", "line": 1 }),
    );
    session.ok(
        "page_video_insert",
        json!({ "board": board, "item": page, "source": { "type": "asset", "asset": "cd34.webm" } }),
    );
    let ItemKind::Page(saved) = session.item(board, page).kind else { panic!("not a page") };
    assert_eq!(
        saved.content,
        format!("# Act I\n![Walk](fc://item/{board}/{video})\nThe hall\n![](asset:cd34.webm)")
    );

    let error = session.fail(
        "page_video_insert",
        json!({ "board": board, "item": page, "source": { "type": "item", "board": board, "item": note } }),
    );
    assert!(error.contains("not a video card"), "{error}");
    let path_like = session.fail(
        "page_video_insert",
        json!({ "board": board, "item": page, "source": { "type": "asset", "asset": "../secret.mp4" } }),
    );
    assert!(!path_like.is_empty());
    let ItemKind::Page(unchanged) = session.item(board, page).kind else { panic!("not a page") };
    assert_eq!(unchanged.content, saved.content, "a refused video changes nothing");
}

#[test]
fn board_export_writes_the_boards_words_as_markdown_text_and_word_without_the_app() {
    let mut session = Session::new();
    let board = session.project();
    session.ok("item_create", json!({ "board": board, "kind": { "Note": { "text": "**Second** row" } }, "pos": { "x": 0, "y": 400 } }));
    session.ok("item_create", json!({ "board": board, "kind": { "Note": { "text": "First row" } }, "pos": { "x": 0, "y": 0 } }));
    let folder = tempfile::tempdir().unwrap();

    let markdown = folder.path().join("board.md");
    let answer = session.ok(
        "board_export",
        json!({ "board": board, "path": markdown.to_str().unwrap(), "format": "markdown" }),
    );
    assert_eq!(answer["path"], markdown.display().to_string());
    assert_eq!(std::fs::read_to_string(&markdown).unwrap(), "# Manor\n\nFirst row\n\n**Second** row\n");

    let text = folder.path().join("board.txt");
    session.ok("board_export", json!({ "board": board, "path": text.to_str().unwrap(), "format": "plain_text" }));
    assert_eq!(std::fs::read_to_string(&text).unwrap(), "Manor\n\nFirst row\n\nSecond row\n");

    let word = folder.path().join("board.docx");
    session.ok("board_export", json!({ "board": board, "path": word.to_str().unwrap(), "format": "word" }));
    assert!(entry_text(&word, "word/document.xml").contains("First row"));
}

#[test]
fn board_export_reads_the_boards_inside_only_when_asked_and_zips_their_files_too() {
    let mut session = Session::new();
    let board = session.project();
    session.create(board, json!({ "Note": { "text": "outside" } }));
    let cellar = session.ok("board_create", json!({ "parent": board, "name": "Cellar" }))["boards"][0].as_u64().unwrap();
    session.create(cellar, json!({ "Note": { "text": "wine" } }));
    let source = tempfile::tempdir().unwrap();
    let png = source.path().join("barrel.png");
    std::fs::write(&png, PNG_1X1).unwrap();
    session.ok("media_import", json!({ "board": cellar, "files": [{ "path": png.to_str().unwrap() }] }));

    let alone = source.path().join("alone.md");
    session.ok("board_export", json!({ "board": board, "path": alone.to_str().unwrap(), "format": "markdown" }));
    assert!(!std::fs::read_to_string(&alone).unwrap().contains("wine"));
    let with = source.path().join("with.md");
    session.ok(
        "board_export",
        json!({ "board": board, "path": with.to_str().unwrap(), "format": "markdown", "include_boards": true }),
    );
    let text = std::fs::read_to_string(&with).unwrap();
    assert!(text.contains("outside") && text.contains("## Cellar") && text.contains("wine"), "{text}");

    let zip = source.path().join("all.zip");
    session.ok("board_export", json!({ "board": board, "path": zip.to_str().unwrap(), "format": "zip", "include_boards": true }));
    assert_eq!(entry_names(&zip), ["barrel.png"]);
    let plain = source.path().join("plain.zip");
    let answer = session.ok("board_export", json!({ "board": board, "path": plain.to_str().unwrap(), "format": "zip" }));
    assert_eq!(answer["files"], 0, "the board alone holds no files");
}

#[test]
fn board_export_limits_a_document_to_the_chosen_items_and_refuses_zones() {
    let mut session = Session::new();
    let board = session.project();
    let kept = session.create(board, json!({ "Note": { "text": "kept" } }));
    session.create(board, json!({ "Note": { "text": "left out" } }));
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("part.md");
    session.ok(
        "board_export",
        json!({ "board": board, "path": path.to_str().unwrap(), "format": "markdown", "items": [kept] }),
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "# Manor\n\nkept\n");
    let zone = session.fail(
        "board_export",
        json!({ "board": board, "path": path.to_str().unwrap(), "format": "markdown", "zone": kept }),
    );
    assert!(zone.contains("no zones"), "{zone}");
    let missing_folder = session.fail(
        "board_export",
        json!({ "board": board, "path": path.join("no").join("x.md").to_str().unwrap(), "format": "markdown" }),
    );
    assert!(missing_folder.contains("does not exist"), "{missing_folder}");
}

#[test]
fn board_export_zips_every_file_of_the_board_under_the_cards_names() {
    let mut session = Session::new();
    let board = session.project();
    let source = tempfile::tempdir().unwrap();
    let png = source.path().join("dot.png");
    std::fs::write(&png, PNG_1X1).unwrap();
    session.ok("media_import", json!({ "board": board, "files": [{ "path": png.to_str().unwrap() }] }));
    session.create(board, json!({ "Note": { "text": "no file here" } }));
    let path = source.path().join("files.zip");
    let answer = session.ok("board_export", json!({ "board": board, "path": path.to_str().unwrap(), "format": "zip" }));
    assert_eq!(answer["files"], 1);
    assert_eq!(entry_names(&path), ["dot.png"]);
    assert!(!source.path().join("files.zip.tmp").exists());
}

#[test]
fn a_picture_format_still_needs_the_running_app() {
    let mut session = Session::new();
    let board = session.project();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("board.png");
    let error = session.fail("board_export", json!({ "board": board, "path": path.to_str().unwrap(), "format": "png" }));
    assert_eq!(error, fc_mcp::NOT_RUNNING);
}

#[test]
fn an_export_never_writes_inside_the_project_folder_and_never_over_a_file_unless_asked() {
    let mut session = Session::new();
    let board = session.project();
    let page = session.create(board, json!({ "Page": { "title": "Act I", "content": "Dark hall" } }));
    let workspace_file = session.root().join("workspace.json");
    let saved = std::fs::read(&workspace_file).unwrap();

    for (tool, args) in [
        ("page_export", json!({ "board": board, "item": page, "path": workspace_file.to_str().unwrap(), "overwrite": true })),
        ("pages_export", json!({ "board": board, "path": workspace_file.to_str().unwrap(), "overwrite": true })),
        ("board_export", json!({ "board": board, "path": workspace_file.to_str().unwrap(), "format": "markdown", "overwrite": true })),
        ("board_export", json!({ "board": board, "path": workspace_file.to_str().unwrap(), "format": "png", "overwrite": true })),
    ] {
        let error = session.fail(tool, args);
        assert!(error.contains("inside the project folder"), "{tool}: {error}");
    }
    std::fs::create_dir_all(session.root().join("assets")).unwrap();
    let sneaky = session.root().join("assets").join("..").join("workspace.json");
    let error = session.fail("page_export", json!({ "board": board, "item": page, "path": sneaky.to_str().unwrap() }));
    assert!(error.contains("inside the project folder"), "a `..` path gets in the same way: {error}");
    assert_eq!(std::fs::read(&workspace_file).unwrap(), saved, "the project file is untouched");

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("act.md");
    std::fs::write(&path, "mine").unwrap();
    let error = session.fail("page_export", json!({ "board": board, "item": page, "path": path.to_str().unwrap() }));
    assert!(error.contains("overwrite"), "{error}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "mine");
    session.ok("page_export", json!({ "board": board, "item": page, "path": path.to_str().unwrap(), "overwrite": true }));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "# Act I\n\nDark hall\n");

    let zip = folder.path().join("pages.zip");
    std::fs::write(&zip, "mine").unwrap();
    let error = session.fail("pages_export", json!({ "board": board, "path": zip.to_str().unwrap() }));
    assert!(error.contains("overwrite"), "{error}");
    let error = session.fail("board_export", json!({ "board": board, "path": zip.to_str().unwrap(), "format": "zip" }));
    assert!(error.contains("overwrite"), "{error}");
    assert_eq!(std::fs::read_to_string(&zip).unwrap(), "mine");
    session.ok("board_export", json!({ "board": board, "path": zip.to_str().unwrap(), "format": "zip", "overwrite": true }));
}
#[test]
fn a_pdf_export_says_which_characters_its_fonts_lack() {
    let mut session = Session::new();
    let board = session.project();
    let page = session.create(board, json!({ "Page": { "title": "Act I", "content": "Dark hall \u{65E5}\u{672C}" } }));
    let folder = tempfile::tempdir().unwrap();
    let pdf = folder.path().join("act.pdf");
    let answer = session.ok("page_export", json!({ "board": board, "item": page, "format": "pdf", "path": pdf.to_str().unwrap() }));
    assert_eq!(answer["missing_glyphs"], 2);
    assert!(answer["note"].as_str().unwrap().contains("\u{65E5}\u{672C}"), "{answer}");

    let word = folder.path().join("act.docx");
    let answer = session.ok("page_export", json!({ "board": board, "item": page, "format": "word", "path": word.to_str().unwrap() }));
    assert!(answer.get("missing_glyphs").is_none(), "Word keeps every character: {answer}");

    let zip = folder.path().join("pages.zip");
    let answer = session.ok("pages_export", json!({ "board": board, "format": "pdf", "path": zip.to_str().unwrap() }));
    assert_eq!(answer["missing_glyphs"], 2);
}