//! The Draft agent server (track H): `file_read_text` over PDF, Word, Excel, CSV, HTML and text; `item_create`
//! beside another item; per-call and per-minute limits; idempotency keys; and the agent guidance in the
//! server's instructions and `draft_guide`.

mod common;

use common::Session;
use fc_mcp::Server;
use fc_mcp::limits::Limits;
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

/// Standard base64 of `bytes`, for `{"base64": ...}` files.
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut encoded = String::new();
    for chunk in bytes.chunks(3) {
        let triple = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let number = u32::from(triple[0]) << 16 | u32::from(triple[1]) << 8 | u32::from(triple[2]);
        for position in 0..4 {
            if position <= chunk.len() {
                encoded.push(char::from(ALPHABET[(number >> (18 - 6 * position) & 63) as usize]));
            } else {
                encoded.push('=');
            }
        }
    }
    encoded
}

fn file(name: &str, bytes: &[u8]) -> Value {
    json!({ "base64": base64(bytes), "name": name })
}

/// A zip archive of `(name, content)` parts.
fn zip_of(parts: &[(&str, String)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, content) in parts {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn docx(body: &str) -> Vec<u8> {
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#
    );
    zip_of(&[("word/document.xml", xml)])
}

/// A workbook with one sheet per `(name, rows)`; a row is its cells, a number when it parses as one.
fn xlsx(sheets: &[(&str, Vec<Vec<&str>>)]) -> Vec<u8> {
    let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let relationships = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let package = "http://schemas.openxmlformats.org/package/2006/relationships";
    let mut parts: Vec<(&str, String)> = Vec::new();
    let mut content_types = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>"#,
    );
    let mut sheet_tags = String::new();
    let mut sheet_relations = String::new();
    let mut sheet_parts: Vec<(String, String)> = Vec::new();
    for (index, (name, rows)) in sheets.iter().enumerate() {
        let number = index + 1;
        let mut data = String::new();
        for (row_index, row) in rows.iter().enumerate() {
            data.push_str(&format!(r#"<row r="{}">"#, row_index + 1));
            for (column, cell) in row.iter().enumerate() {
                let reference = format!("{}{}", char::from(b'A' + column as u8), row_index + 1);
                if cell.parse::<f64>().is_ok() {
                    data.push_str(&format!(r#"<c r="{reference}"><v>{cell}</v></c>"#));
                } else {
                    data.push_str(&format!(r#"<c r="{reference}" t="inlineStr"><is><t>{cell}</t></is></c>"#));
                }
            }
            data.push_str("</row>");
        }
        let sheet = format!(r#"<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="{main}"><sheetData>{data}</sheetData></worksheet>"#);
        sheet_parts.push((format!("xl/worksheets/sheet{number}.xml"), sheet));
        content_types.push_str(&format!(
            r#"<Override PartName="/xl/worksheets/sheet{number}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#
        ));
        sheet_tags.push_str(&format!(r#"<sheet name="{name}" sheetId="{number}" r:id="rId{number}"/>"#));
        sheet_relations.push_str(&format!(
            r#"<Relationship Id="rId{number}" Type="{relationships}/worksheet" Target="worksheets/sheet{number}.xml"/>"#
        ));
    }
    content_types.push_str("</Types>");
    parts.push(("[Content_Types].xml", content_types));
    parts.push((
        "_rels/.rels",
        format!(r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="{package}"><Relationship Id="rId1" Type="{relationships}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#),
    ));
    parts.push((
        "xl/workbook.xml",
        format!(r#"<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="{main}" xmlns:r="{relationships}"><sheets>{sheet_tags}</sheets></workbook>"#),
    ));
    parts.push((
        "xl/_rels/workbook.xml.rels",
        format!(r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="{package}">{sheet_relations}</Relationships>"#),
    ));
    let mut all: Vec<(&str, String)> = parts;
    for (name, content) in &sheet_parts {
        all.push((name.as_str(), content.clone()));
    }
    zip_of(&all)
}

fn has_poppler() -> bool {
    Command::new("pdftotext").arg("-v").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok()
}

/// A two-page PDF with a line of text on each page. The cross-reference table is left out: readers rebuild it.
fn pdf() -> Vec<u8> {
    let page = |content: u32| {
        format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]/Contents {content} 0 R/Resources<</Font<</F1 7 0 R>>>>>>")
    };
    let stream = |text: &str| {
        let content = format!("BT /F1 18 Tf 20 100 Td ({text}) Tj ET");
        format!("<</Length {}>>\nstream\n{content}\nendstream", content.len())
    };
    format!(
        "%PDF-1.4\n1 0 obj\n<</Type/Catalog/Pages 2 0 R>>\nendobj\n2 0 obj\n<</Type/Pages/Kids[3 0 R 5 0 R]/Count 2>>\nendobj\n\
         3 0 obj\n{}\nendobj\n4 0 obj\n{}\nendobj\n5 0 obj\n{}\nendobj\n6 0 obj\n{}\nendobj\n\
         7 0 obj\n<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>\nendobj\ntrailer\n<</Root 1 0 R/Size 8>>\nstartxref\n0\n%%EOF\n",
        page(4),
        stream("Haunted manor"),
        page(6),
        stream("Second floor")
    )
    .into_bytes()
}

// ------------------------------------------------------------------------------------------------ file_read_text

#[test]
fn a_text_file_is_read_in_chunks_that_continue_where_the_last_one_ended() {
    let mut session = Session::new();
    let text = "0123456789".repeat(10);
    let source = file("notes.txt", text.as_bytes());
    let first = session.ok("file_read_text", json!({ "file": source, "limit": 40 }));
    assert_eq!(first["format"], "text");
    assert_eq!(first["text"], text[..40]);
    assert_eq!((first["chars"].as_u64(), first["total_chars"].as_u64()), (Some(40), Some(100)));
    assert_eq!((first["has_more"].clone(), first["next_offset"].as_u64()), (json!(true), Some(40)));

    let second = session.ok("file_read_text", json!({ "file": source, "limit": 40, "offset": 40 }));
    assert_eq!(second["text"], text[40..80]);
    let last = session.ok("file_read_text", json!({ "file": source, "limit": 40, "offset": 80 }));
    assert_eq!(last["text"], text[80..]);
    assert_eq!((last["has_more"].clone(), last["next_offset"].clone()), (json!(false), Value::Null));
    let past = session.ok("file_read_text", json!({ "file": source, "offset": 5000 }));
    assert_eq!((past["text"].as_str(), past["has_more"].clone()), (Some(""), json!(false)));
}

#[test]
fn a_chunk_never_splits_a_character_and_a_big_limit_is_lowered_and_reported() {
    let mut session = Session::new();
    let source = file("accents.md", "añb😀c".as_bytes());
    let chunk = session.ok("file_read_text", json!({ "file": source, "offset": 1, "limit": 3 }));
    assert_eq!(chunk["text"], "ñb😀");
    let huge = session.ok("file_read_text", json!({ "file": source, "limit": 100_000_000 }));
    assert_eq!(huge["limit"], 50_000, "the answer says what limit was used");
    assert_eq!(huge["text"], "añb😀c");
}

#[test]
fn a_csv_is_read_as_it_is_and_a_byte_order_mark_and_crlf_are_dropped() {
    let mut session = Session::new();
    let source = file("budget.csv", b"\xef\xbb\xbfitem,cost\r\nfog,120\r\n");
    let read = session.ok("file_read_text", json!({ "file": source }));
    assert_eq!(read["text"], "item,cost\nfog,120\n");
}

#[test]
fn a_word_file_reads_as_markdown_with_its_headings() {
    let mut session = Session::new();
    let paragraph = |style: &str, text: &str| {
        format!(r#"<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#)
    };
    let body = [paragraph("Title", "Pitch"), paragraph("Normal", "Intro"), paragraph("Heading1", "Look")].concat();
    let read = session.ok("file_read_text", json!({ "file": file("pitch.docx", &docx(&body)) }));
    assert_eq!(read["format"], "word");
    assert_eq!(read["text"], "# Pitch\n\nIntro\n\n# Look");
    let broken = session.fail("file_read_text", json!({ "file": file("x.docx", b"not a zip") }));
    assert!(broken.contains("not a Word document"), "{broken}");
}

#[test]
fn a_workbook_reads_every_sheet_or_the_one_asked_for_and_lists_its_sheets() {
    let mut session = Session::new();
    let bytes = xlsx(&[
        ("Budget", vec![vec!["Item", "Cost"], vec!["Fog machine", "120"], vec![], vec!["Candles", "8.5"]]),
        ("Cast", vec![vec!["Name"], vec!["Ada"]]),
    ]);
    let all = session.ok("file_read_text", json!({ "file": file("budget.xlsx", &bytes) }));
    assert_eq!(all["format"], "spreadsheet");
    assert_eq!(all["sheets"], json!(["Budget", "Cast"]));
    let text = all["text"].as_str().unwrap();
    assert!(text.contains("## Budget (4 rows, 2 columns)\nItem\tCost\nFog machine\t120\nCandles\t8.5\n"), "{text}");
    assert!(text.contains("## Cast (2 rows, 1 columns)\nName\nAda"), "{text}");

    let one = session.ok("file_read_text", json!({ "file": file("budget.xlsx", &bytes), "sheet": "cast" }));
    assert!(!one["text"].as_str().unwrap().contains("Budget"));
    let missing = session.fail("file_read_text", json!({ "file": file("budget.xlsx", &bytes), "sheet": "Props" }));
    assert!(missing.contains("no sheet") && missing.contains("Budget"), "{missing}");
    let broken = session.fail("file_read_text", json!({ "file": file("bad.xlsx", b"nope") }));
    assert!(broken.contains("not a spreadsheet"), "{broken}");
}

#[test]
fn a_csv_that_excel_saved_in_windows_1252_or_utf16_is_read_with_its_letters_and_says_how() {
    let mut session = Session::new();
    // "CSV (comma delimited)" in a Western Windows: one byte a letter, 0x80 the euro sign.
    let ansi = session.ok("file_read_text", json!({ "file": file("budget.csv", b"item;cost\r\ncaf\xe9;5\x80\r\n") }));
    assert_eq!(ansi["text"], "item;cost\ncafé;5€\n");
    assert!(ansi["notes"][0].as_str().unwrap().contains("Windows-1252"), "{ansi}");
    // "Unicode Text": UTF-16 with a byte order mark, which has a zero in every other byte.
    let mut utf16 = vec![0xff, 0xfe];
    utf16.extend("name\tcity\r\nRené\tZürich\r\n".encode_utf16().flat_map(u16::to_le_bytes));
    let unicode = session.ok("file_read_text", json!({ "file": file("export.txt", &utf16) }));
    assert_eq!(unicode["text"], "name\tcity\nRené\tZürich\n");
    assert!(unicode["notes"][0].as_str().unwrap().contains("UTF-16"), "{unicode}");
    // UTF-8, with or without its mark, says nothing, and a picture is still not text.
    let plain = session.ok("file_read_text", json!({ "file": file("a.csv", "añb".as_bytes()) }));
    assert!(plain.get("notes").is_none(), "{plain}");
    let binary = session.fail("file_read_text", json!({ "file": file("pic.csv", b"\x00\x01\x02") }));
    assert!(binary.contains("not a text file"), "{binary}");
}

#[test]
fn office_files_that_are_not_read_say_what_to_save_them_as() {
    let mut session = Session::new();
    for name in ["letter.doc", "pitch.PPTX", "notes.rtf", "story.epub"] {
        let refused = session.fail("file_read_text", json!({ "file": file(name, b"PK\x03\x04 anything") }));
        assert!(refused.contains("save it as .docx, a PDF or a plain text file"), "{name}: {refused}");
    }
}

/// A workbook as a spreadsheet program writes it: the words are in `sharedStrings.xml` and the cells point at them.
fn xlsx_with_shared_strings(rows: &[Vec<&str>]) -> Vec<u8> {
    let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let relationships = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let package = "http://schemas.openxmlformats.org/package/2006/relationships";
    let mut words: Vec<&str> = Vec::new();
    let mut data = String::new();
    for (row_index, row) in rows.iter().enumerate() {
        data.push_str(&format!(r#"<row r="{}">"#, row_index + 1));
        for (column, cell) in row.iter().enumerate() {
            let reference = format!("{}{}", char::from(b'A' + column as u8), row_index + 1);
            let word = words.iter().position(|known| known == cell).unwrap_or_else(|| {
                words.push(cell);
                words.len() - 1
            });
            data.push_str(&format!(r#"<c r="{reference}" t="s"><v>{word}</v></c>"#));
        }
        data.push_str("</row>");
    }
    let strings: String = words.iter().map(|word| format!("<si><t>{word}</t></si>")).collect();
    let xml = |root: String| format!(r#"<?xml version="1.0" encoding="UTF-8"?>{root}"#);
    let content_types = "http://schemas.openxmlformats.org/package/2006/content-types";
    let count = words.len();
    zip_of(&[
        (
            "[Content_Types].xml",
            xml(format!(r#"<Types xmlns="{content_types}"><Default Extension="xml" ContentType="application/xml"/></Types>"#)),
        ),
        (
            "_rels/.rels",
            xml(format!(
                r#"<Relationships xmlns="{package}"><Relationship Id="rId1" Type="{relationships}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
            )),
        ),
        (
            "xl/workbook.xml",
            xml(format!(
                r#"<workbook xmlns="{main}" xmlns:r="{relationships}"><sheets><sheet name="Props" sheetId="1" r:id="rId1"/></sheets></workbook>"#
            )),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            xml(format!(
                r#"<Relationships xmlns="{package}"><Relationship Id="rId1" Type="{relationships}/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="{relationships}/sharedStrings" Target="sharedStrings.xml"/></Relationships>"#
            )),
        ),
        (
            "xl/sharedStrings.xml",
            xml(format!(r#"<sst xmlns="{main}" count="{count}" uniqueCount="{count}">{strings}</sst>"#)),
        ),
        ("xl/worksheets/sheet1.xml", xml(format!(r#"<worksheet xmlns="{main}"><sheetData>{data}</sheetData></worksheet>"#))),
    ])
}

#[test]
fn a_workbook_whose_words_are_shared_strings_is_read_like_one_with_inline_words() {
    let mut session = Session::new();
    let rows = [vec!["Prop", "Where"], vec!["Candle", "Attic"], vec!["Candle", "Cellar"], vec!["Añejo", "Bar"]];
    let bytes = xlsx_with_shared_strings(&rows);
    let read = session.ok("file_read_text", json!({ "file": file("props.xlsx", &bytes) }));
    assert_eq!(read["sheets"], json!(["Props"]));
    let text = read["text"].as_str().unwrap();
    assert!(text.contains("Prop\tWhere\nCandle\tAttic\nCandle\tCellar\nAñejo\tBar"), "{text}");
}

#[test]
fn a_web_page_saved_as_html_reads_as_text_without_its_scripts() {
    let mut session = Session::new();
    let html = "<html><head><title>Manor</title><script>var secret = 1;</script></head>\
                <body><h2>Rooms</h2><ul><li>Attic</li><li>Cellar</li></ul></body></html>";
    let read = session.ok("file_read_text", json!({ "file": file("manor.html", html.as_bytes()) }));
    assert_eq!(read["format"], "html");
    assert_eq!(read["text"], "# Manor\n\n## Rooms\n\n- Attic\n- Cellar");
}

#[test]
fn a_file_cards_text_is_read_by_board_and_item() {
    let mut session = Session::new();
    let board = session.project();
    let card = session.ok("file_import", json!({ "board": board, "files": [file("brief.md", b"# Brief\nDark.")] }));
    let card = card["items"][0].as_u64().unwrap();
    let read = session.ok("file_read_text", json!({ "board": board, "item": card }));
    assert_eq!((read["name"].as_str(), read["text"].as_str()), (Some("brief.md"), Some("# Brief\nDark.")));
    let no_board = session.fail("file_read_text", json!({ "item": card }));
    assert!(no_board.contains("needs the `board`"), "{no_board}");
}

#[test]
fn bad_requests_are_tool_errors_that_say_what_to_pass() {
    let mut session = Session::new();
    let board = session.project();
    let text = file("a.txt", b"hi");
    assert!(session.fail("file_read_text", json!({})).contains("pass the file as `file`"));
    let both = session.fail("file_read_text", json!({ "file": text, "board": board, "item": 1 }));
    assert!(both.contains("not both"), "{both}");
    let binary = session.fail("file_read_text", json!({ "file": file("pic.png", b"\x89PNG\0\0\0") }));
    assert!(binary.contains("not a text file"), "{binary}");
    let missing = session.fail("file_read_text", json!({ "file": { "path": "/no/such/file.txt" } }));
    assert!(missing.contains("can't read it"), "{missing}");
    let note = session.create(board, json!({ "Note": { "text": "hi" } }));
    assert!(session.fail("file_read_text", json!({ "board": board, "item": note })).contains("not a file card"));
}

#[test]
fn a_path_outside_the_project_must_not_be_hidden_or_without_an_extension_and_the_projects_own_files_are_read() {
    let mut session = Session::new();
    let outside = tempfile::Builder::new().prefix("fc-outside-").tempdir().unwrap();
    let write = |folder: &std::path::Path, name: &str| {
        let path = folder.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "the secret").unwrap();
        json!({ "path": path.to_string_lossy() })
    };
    let readable = session.ok("file_read_text", json!({ "file": write(outside.path(), "plain.txt") }));
    assert_eq!(readable["text"], "the secret");
    for name in [".env.txt", ".ssh/config.txt", "id_rsa"] {
        let refused = session.fail("file_read_text", json!({ "file": write(outside.path(), name) }));
        assert!(refused.contains("not read"), "{name}: {refused}");
    }
    let root = session.root().to_path_buf();
    for name in ["notes.txt", ".hidden.txt", "assets/abcdef"] {
        let read = session.ok("file_read_text", json!({ "file": write(&root, name) }));
        assert_eq!(read["text"], "the secret", "{name}");
    }
}

#[test]
fn a_web_address_on_this_computer_is_refused_before_any_request() {
    let mut session = Session::new();
    for url in ["http://127.0.0.1:9/x.pdf", "http://localhost/page", "file:///etc/passwd", "http://10.0.0.5/a"] {
        let refused = session.fail("file_read_text", json!({ "file": { "url": url } }));
        assert!(refused.contains(url), "{refused}");
    }
}

#[test]
fn a_path_that_starts_with_a_dash_is_a_file_name_not_an_option() {
    let mut session = Session::new();
    let missing = session.fail("file_read_text", json!({ "file": { "path": "-opw.pdf" } }));
    assert!(!missing.is_empty());
}

#[test]
fn a_pdf_is_read_by_page_with_page_marks_and_a_page_range() {
    if !has_poppler() {
        eprintln!("poppler is not installed: checking the refusal instead of the PDF text");
        let mut session = Session::new();
        let refused = session.fail("file_read_text", json!({ "file": file("deck.pdf", &pdf()) }));
        assert!(refused.contains("poppler"), "without poppler the answer says what to install: {refused}");
        return;
    }
    let mut session = Session::new();
    let whole = session.ok("file_read_text", json!({ "file": file("deck.pdf", &pdf()) }));
    assert_eq!((whole["format"].as_str(), whole["page_count"].as_u64()), (Some("pdf"), Some(2)));
    let text = whole["text"].as_str().unwrap();
    assert!(text.contains("[page 1]\nHaunted manor") && text.contains("[page 2]\nSecond floor"), "{text}");

    let second = session.ok("file_read_text", json!({ "file": file("deck.pdf", &pdf()), "pages": { "first": 2 } }));
    assert_eq!(second["pages"], json!({ "first": 2, "last": 2 }));
    assert!(second["text"].as_str().unwrap().starts_with("[page 2]\nSecond floor"));
    let beyond = session.fail("file_read_text", json!({ "file": file("deck.pdf", &pdf()), "pages": { "first": 3 } }));
    assert!(beyond.contains("it has 2 pages"), "{beyond}");
    let backwards = session.fail("file_read_text", json!({ "file": file("deck.pdf", &pdf()), "pages": { "first": 2, "last": 1 } }));
    assert!(backwards.contains("must not be before"), "{backwards}");
}

// ------------------------------------------------------------------------------------------------ item_create near

#[test]
fn item_create_beside_another_item_goes_to_the_first_free_spot_on_that_side() {
    let mut session = Session::new();
    let board = session.project();
    let anchor = session.ok(
        "item_create",
        json!({ "board": board, "kind": { "Note": { "text": "anchor" } }, "pos": { "x": 0, "y": 0 } }),
    )["items"][0]
        .as_u64()
        .unwrap();
    let below = session.ok("item_create", json!({ "board": board, "kind": { "Note": { "text": "b" } }, "near": anchor, "side": "below" }));
    let below = session.item(board, below["items"][0].as_u64().unwrap()).transform.aabb();
    let anchor_box = session.item(board, anchor).transform.aabb();
    assert!(below.min.y >= anchor_box.max.y, "below the anchor");
    assert!((below.min.x - anchor_box.min.x).abs() < 0.5, "left edges lined up");

    // The same spot is taken now, so the next card goes further along that side, without overlapping.
    let again = session.ok("item_create", json!({ "board": board, "kind": { "Note": { "text": "c" } }, "near": anchor, "side": "below" }));
    let again = session.item(board, again["items"][0].as_u64().unwrap()).transform.aabb();
    assert!(again.min.y >= below.max.y, "after the first one");
    let right = session.ok("item_create", json!({ "board": board, "kind": { "Note": { "text": "d" } }, "near": anchor }));
    let right = session.item(board, right["items"][0].as_u64().unwrap()).transform.aabb();
    assert!(right.min.x >= anchor_box.max.x, "right is the default side");
}

#[test]
fn item_create_near_refuses_what_does_not_make_sense() {
    let mut session = Session::new();
    let board = session.project();
    let anchor = session.create(board, json!({ "Note": { "text": "anchor" } }));
    let note = json!({ "Note": { "text": "x" } });
    let with_pos = session.fail("item_create", json!({ "board": board, "kind": note, "near": anchor, "pos": { "x": 1, "y": 1 } }));
    assert!(with_pos.contains("don't pass `pos` or `wall`"), "{with_pos}");
    let side_only = session.fail("item_create", json!({ "board": board, "kind": note, "side": "left" }));
    assert!(side_only.contains("pass `near` too"), "{side_only}");
    let unknown = session.fail("item_create", json!({ "board": board, "kind": note, "near": 999 }));
    assert!(unknown.contains("item 999 does not exist"), "{unknown}");
    let bad_size = session.fail("item_create", json!({ "board": board, "kind": note, "near": anchor, "size": { "x": 0, "y": 5 } }));
    assert!(bad_size.contains("size must be positive"), "{bad_size}");
    assert_eq!(session.item_count(board), 1, "nothing was added");
}

#[test]
fn item_create_without_near_works_as_before() {
    let mut session = Session::new();
    let board = session.project();
    let id = session.create(board, json!({ "Note": { "text": "plain" } }));
    assert!(session.item(board, id).transform.aabb().min.x.is_finite());
}

// ------------------------------------------------------------------------------------------------ the server

/// A server on a temp project with its own limits.
struct Limited {
    _dir: tempfile::TempDir,
    server: Server,
    next_id: u64,
}

impl Limited {
    fn new(limits: Limits) -> Limited {
        let dir = tempfile::tempdir().unwrap();
        let server = Server::with_limits(dir.path().join("proj"), true, limits);
        let mut limited = Limited { _dir: dir, server, next_id: 0 };
        limited.rpc("initialize", json!({ "protocolVersion": "2025-06-18", "clientInfo": { "name": "kiro" } }));
        limited
    }

    fn rpc(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let message = json!({ "jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params });
        self.server.handle(message).expect("a reply")
    }

    /// The whole `result` of a tool call.
    fn call(&mut self, name: &str, args: Value) -> Value {
        self.rpc("tools/call", json!({ "name": name, "arguments": args }))["result"].clone()
    }

    fn ok(&mut self, name: &str, args: Value) -> Value {
        let result = self.call(name, args);
        assert_eq!(result["isError"], false, "{name}: {result}");
        result["structuredContent"].clone()
    }

    fn error(&mut self, name: &str, args: Value) -> String {
        let result = self.call(name, args);
        assert_eq!(result["isError"], true, "{name}: {result}");
        result["content"][0]["text"].as_str().unwrap().to_owned()
    }
}

fn limits(calls_per_minute: u32, changes_per_minute: u32) -> Limits {
    Limits { calls_per_minute, changes_per_minute }
}

#[test]
fn a_minute_with_too_many_calls_is_refused_with_the_limit_and_how_long_to_wait() {
    let mut server = Limited::new(limits(3, 100));
    for _ in 0..3 {
        server.ok("workspace_tree", json!({}));
    }
    let refused = server.error("workspace_tree", json!({}));
    assert!(refused.contains("3 calls per minute") && refused.contains("Wait"), "{refused}");
}

#[test]
fn once_the_changes_of_a_minute_are_used_up_changes_are_refused_but_reads_still_work() {
    let mut server = Limited::new(limits(100, 2));
    server.ok("project_create", json!({ "name": "One" }));
    server.ok("project_create", json!({ "name": "Two" }));
    let refused = server.error("project_create", json!({ "name": "Three" }));
    assert!(refused.contains("2 changes per minute"), "{refused}");
    let tree = server.ok("workspace_tree", json!({}));
    assert_eq!(tree["result"].as_array().map(Vec::len), Some(2), "the refused call changed nothing: {tree}");
    let undo = server.error("history_undo", json!({}));
    assert!(undo.contains("changes per minute"), "undo is a change too: {undo}");
}

#[test]
fn reads_do_not_use_up_the_change_budget() {
    let mut server = Limited::new(limits(100, 1));
    for _ in 0..5 {
        server.ok("workspace_tree", json!({}));
    }
    server.ok("project_create", json!({ "name": "Still allowed" }));
}

#[test]
fn a_list_longer_than_the_cap_is_refused_before_the_tool_runs() {
    let mut server = Limited::new(Limits::default());
    let project = server.ok("project_create", json!({ "name": "Manor" }))["boards"][0].as_u64().unwrap();
    let ids: Vec<u64> = (1..=10_001).collect();
    let refused = server.error("items_delete", json!({ "board": project, "items": ids }));
    assert!(refused.contains("arguments.items has more than 10000 entries"), "{refused}");
}

#[test]
fn an_import_of_too_many_files_is_refused() {
    let mut server = Limited::new(Limits::default());
    let project = server.ok("project_create", json!({ "name": "Manor" }))["boards"][0].as_u64().unwrap();
    let files: Vec<Value> = (0..201).map(|number| json!({ "path": format!("/no/such/{number}.png") })).collect();
    let refused = server.error("media_import", json!({ "board": project, "files": files }));
    assert!(refused.contains("201 files in one call; at most 200"), "{refused}");
    let refused = server.error("file_import", json!({ "board": project, "files": vec![json!({ "path": "/x" }); 201] }));
    assert!(refused.contains("at most 200"), "{refused}");
}

#[test]
fn a_repeated_call_with_the_same_key_returns_the_first_result_and_applies_nothing() {
    let mut server = Limited::new(Limits::default());
    let project = server.ok("project_create", json!({ "name": "Manor" }))["boards"][0].as_u64().unwrap();
    let call = json!({
        "board": project,
        "items": [{ "kind": { "Note": { "text": "fog" } } }, { "kind": { "Note": { "text": "bones" } } }],
        "idempotency_key": "mood-1",
    });
    let first = server.ok("items_create", call.clone());
    assert!(first.get("idempotent_replay").is_none());
    let second = server.ok("items_create", call.clone());
    assert_eq!(second["idempotent_replay"], true);
    assert_eq!(second["items"], first["items"], "the same ids, not new ones");
    let board = server.ok("board_read", json!({ "board": project }));
    assert_eq!(board["items"].as_array().unwrap().len(), 2, "applied once: {board}");

    let mut without_key = call.clone();
    without_key.as_object_mut().unwrap().remove("idempotency_key");
    server.ok("items_create", without_key.clone());
    server.ok("items_create", without_key);
    let board = server.ok("board_read", json!({ "board": project }));
    assert_eq!(board["items"].as_array().unwrap().len(), 6, "calls without a key apply every time");
}

#[test]
fn a_repeated_call_with_big_arguments_is_still_recognised_by_its_key() {
    let mut server = Limited::new(Limits::default());
    let project = server.ok("project_create", json!({ "name": "Manor" }))["boards"][0].as_u64().unwrap();
    let big = |text: &str| json!({ "board": project, "kind": { "Note": { "text": text } }, "idempotency_key": "big" });
    let text = "x".repeat(2 * 1024 * 1024);
    let first = server.ok("item_create", big(&text));
    let again = server.ok("item_create", big(&text));
    assert_eq!(again["idempotent_replay"], true);
    assert_eq!(again["items"], first["items"]);
    let changed = server.error("item_create", big(&text[1..]));
    assert!(changed.contains("already used for item_create with other arguments"), "{changed}");
}

#[test]
fn a_key_used_for_another_call_is_refused_and_a_read_with_a_key_is_never_replayed() {
    let mut server = Limited::new(Limits::default());
    let project = server.ok("project_create", json!({ "name": "Manor" }))["boards"][0].as_u64().unwrap();
    let note = |text: &str| json!({ "board": project, "kind": { "Note": { "text": text } }, "idempotency_key": "k1" });
    server.ok("item_create", note("first"));
    let refused = server.error("item_create", note("second"));
    assert!(refused.contains("already used for item_create with other arguments"), "{refused}");
    let other_tool = server.error("board_read", json!({ "board": project, "idempotency_key": "k1" }));
    assert!(other_tool.contains("already used for item_create"), "{other_tool}");

    let first_read = server.ok("board_read", json!({ "board": project, "idempotency_key": "read" }));
    server.ok("item_create", json!({ "board": project, "kind": { "Note": { "text": "more" } } }));
    let second_read = server.ok("board_read", json!({ "board": project, "idempotency_key": "read" }));
    assert_ne!(first_read, second_read, "a call that changed nothing is not remembered, so it reads fresh data");
    assert!(second_read.get("idempotent_replay").is_none());
}

#[test]
fn a_bad_key_is_refused_and_a_failed_call_that_changed_nothing_can_be_retried() {
    let mut server = Limited::new(Limits::default());
    let project = server.ok("project_create", json!({ "name": "Manor" }))["boards"][0].as_u64().unwrap();
    let empty = server.error("workspace_tree", json!({ "idempotency_key": "" }));
    assert!(empty.contains("`idempotency_key` must be a text"), "{empty}");
    let number = server.error("workspace_tree", json!({ "idempotency_key": 5 }));
    assert!(number.contains("`idempotency_key`"), "{number}");
    let missing_board = json!({ "board": 999, "kind": { "Note": { "text": "x" } }, "idempotency_key": "retry" });
    server.error("item_create", missing_board.clone());
    let again = server.call("item_create", missing_board);
    assert_eq!(again["isError"], true);
    assert!(again["structuredContent"].get("idempotent_replay").is_none());
    server.ok("item_create", json!({ "board": project, "kind": { "Note": { "text": "fine" } }, "idempotency_key": "retry" }));
}

// ------------------------------------------------------------------------------------------------ guidance

#[test]
fn the_server_instructions_carry_the_draft_rules_and_draft_guide_explains_them() {
    let mut server = Limited::new(Limits::default());
    let init = server.rpc("initialize", json!({ "protocolVersion": "2025-06-18" }));
    let instructions = init["result"]["instructions"].as_str().unwrap();
    for rule in ["draft_guide", "ask the user", "\"Assumptions\"", "Never invent a URL", "credit your sources", "file_read_text", "idempotency_key"] {
        assert!(instructions.contains(rule), "the instructions say {rule:?}");
    }
    let guide = server.ok("draft_guide", json!({}));
    let guide = guide["guide"].as_str().unwrap();
    for rule in ["## 1. Ask before a big board", "Assumptions", "Never invent", "file_read_text", "idempotency_key", "image_bank_add"] {
        assert!(guide.contains(rule), "the guide says {rule:?}");
    }
}

#[test]
fn file_read_text_and_the_guide_are_listed_with_schemas() {
    let mut server = Limited::new(Limits::default());
    let list = server.rpc("tools/list", json!({}));
    let tools = list["result"]["tools"].as_array().unwrap();
    let tool = |name: &str| tools.iter().find(|tool| tool["name"] == name).unwrap_or_else(|| panic!("{name} is listed"));
    let properties = &tool("file_read_text")["inputSchema"]["properties"];
    for field in ["file", "board", "item", "offset", "limit", "pages", "sheet"] {
        assert!(properties.get(field).is_some(), "file_read_text takes {field}");
    }
    let create = &tool("item_create")["inputSchema"]["properties"];
    assert!(create.get("near").is_some() && create.get("side").is_some() && create.get("kind").is_some());
    assert!(tool("draft_guide")["description"].as_str().unwrap().contains("assumptions card"));
}

#[test]
fn every_tool_lists_the_idempotency_key_in_its_input_schema() {
    let mut server = Limited::new(Limits::default());
    let list = server.rpc("tools/list", json!({}));
    let tools = list["result"]["tools"].as_array().unwrap();
    assert!(tools.len() > 100);
    for tool in tools {
        let key = &tool["inputSchema"]["properties"]["idempotency_key"];
        assert!(key["description"].as_str().is_some_and(|text| text.contains("history_undo")), "{}", tool["name"]);
    }
}
