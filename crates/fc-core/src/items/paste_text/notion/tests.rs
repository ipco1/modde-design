use super::*;
use crate::author::Author;
use crate::command::apply;
use crate::workspace::Workspace;
use crate::Stamp;
use std::io::Write as _;

const ID_A: &str = "0123456789abcdef0123456789abcdef";
const ID_B: &str = "fedcba9876543210fedcba9876543210";
const ID_C: &str = "aaaaaaaabbbbbbbbccccccccdddddddd";

/// The first bytes of a 4×2 PNG: enough for the file to read as a picture and give its size.
const PNG_4X2: &[u8] = &[
    0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, b'I', b'H', b'D', b'R', 0, 0, 0, 4, 0, 0, 0, 2, 8, 6,
    0, 0, 0, 0, 0, 0, 0,
];

/// A zip with `files` (name, bytes) in `folder`; returns its path.
fn export_zip(folder: &Path, files: &[(String, Vec<u8>)]) -> PathBuf {
    let path = folder.join("Export.zip");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    for (name, bytes) in files {
        zip.start_file(name.as_str(), zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
    path
}

fn text(name: &str, body: &str) -> (String, Vec<u8>) {
    (name.to_owned(), body.as_bytes().to_vec())
}

/// A small Notion export: a page with a picture and a sub-page, a lone page linked from the first, and a database.
fn sample_files() -> Vec<(String, Vec<u8>)> {
    let top = format!(
        "# Moodboard\n\nSee [Other page](Other%20page%20{ID_B}.md) and [the web](https://example.com/a_(b)).\n\n\
         ![shot](Moodboard%20{ID_A}/shot.png)\n\n```\n[x](Other%20page%20{ID_B}.md)\n```\n"
    );
    vec![
        text(&format!("Moodboard {ID_A}.md"), &top),
        (format!("Moodboard {ID_A}/shot.png"), PNG_4X2.to_vec()),
        text(&format!("Moodboard {ID_A}/Sub page {ID_C}.md"), "# Sub page\n\nDeep"),
        text(&format!("Other page {ID_B}.md"), "# Other page\n\nAlone"),
        text(&format!("Tasks {ID_A}.csv"), "Name,Done\nWrite,Yes\nShoot,No\n"),
        text(&format!("Tasks {ID_A}_all.csv"), "Name,Done,Extra\nWrite,Yes,1\n"),
        text(&format!("Tasks/Write {ID_C}.md"), "# Write\n\nStatus: Done"),
        text("__MACOSX/._junk", "x"),
    ]
}

fn read_sample(folder: &Path) -> NotionImport {
    let path = export_zip(folder, &sample_files());
    read(&path, &folder.join("assets")).unwrap()
}

#[test]
fn names_lose_notions_id_and_nothing_else() {
    assert_eq!(without_id(&format!("Moodboard {ID_A}")), "Moodboard");
    assert_eq!(without_id("Tasks"), "Tasks");
    assert_eq!(without_id("Short abc"), "Short abc");
    assert_eq!(without_id(ID_A), ID_A, "an id alone is a name");
}

#[test]
fn the_tree_follows_pages_folders_and_databases() {
    let folder = tempfile::tempdir().unwrap();
    let import = read_sample(folder.path());
    let titles: Vec<&str> = import.root.children.iter().map(|node| node.title.as_str()).collect();
    assert_eq!(titles, ["Moodboard", "Other page", "Tasks"]);
    let moodboard = &import.root.children[0];
    assert_eq!(moodboard.page.as_ref().unwrap().title, "Moodboard");
    assert_eq!(moodboard.files.len(), 1, "the picture sits with its page");
    assert_eq!(moodboard.children[0].page.as_ref().unwrap().title, "Sub page");
    let tasks = &import.root.children[2];
    assert!(tasks.page.is_none(), "a database folder has no page of its own");
    assert_eq!(tasks.tables.len(), 1, "the _all.csv twin is dropped");
    assert_eq!(tasks.tables[0].title, "Tasks");
    assert_eq!(tasks.children[0].page.as_ref().unwrap().title, "Write");
    assert!(import.skipped.is_empty(), "{:?}", import.skipped);
}

#[test]
fn page_links_keep_their_text_pictures_move_to_cards_and_web_links_and_code_stay() {
    let folder = tempfile::tempdir().unwrap();
    let import = read_sample(folder.path());
    let content = &import.root.children[0].page.as_ref().unwrap().content;
    assert!(content.contains("See Other page and [the web](https://example.com/a_(b))."), "{content}");
    assert!(!content.contains("shot.png"), "the picture became a card: {content}");
    assert!(content.contains("[x](Other%20page"), "code blocks are left alone: {content}");
}

#[test]
fn pictures_are_copied_into_the_project_and_known_by_their_size() {
    let folder = tempfile::tempdir().unwrap();
    let import = read_sample(folder.path());
    let Imported::Media(asset) = &import.root.children[0].files[0] else { panic!("not media") };
    assert_eq!((asset.kind, asset.size, asset.original_name.as_str()), (MediaKind::Image, Some((4, 2)), "shot.png"));
    assert!(assets::asset_path(&folder.path().join("assets"), &asset.id).is_file());
}

#[test]
fn placing_makes_boards_for_pages_with_children_and_cards_for_the_rest() {
    let folder = tempfile::tempdir().unwrap();
    let import = read_sample(folder.path());
    let mut ws = Workspace::default();
    let project = ws.add_project("P");
    let stamp = Stamp::new(Author::User, 1_000);
    let mut apply_command = |command: Command| apply(&mut ws, &command, &stamp).map_err(|error| error.to_string());
    let placed = place(&import, project, V2::ZERO, &mut apply_command);
    assert!(placed.failed.is_empty(), "{:?}", placed.failed);
    // Moodboard and Tasks are boards; Other page is one page card.
    assert_eq!(placed.boards.len(), 2);
    assert_eq!(placed.items.len(), 3);
    assert_eq!((placed.pages, placed.tables, placed.files), (4, 1, 1));
    let top = &ws.board(project).unwrap().doc;
    let board_cards = top.items.iter().filter(|item| matches!(item.kind, ItemKind::BoardRef { .. })).count();
    let page_cards = top.items.iter().filter(|item| matches!(item.kind, ItemKind::Page(_))).count();
    assert_eq!((board_cards, page_cards), (2, 1));
    let moodboard = ws.board(placed.boards[0]).unwrap();
    assert_eq!(moodboard.name, "Moodboard");
    assert!(moodboard.doc.items.iter().any(|item| matches!(item.kind, ItemKind::Media { .. })));
    assert_eq!(moodboard.doc.items.iter().filter(|item| matches!(item.kind, ItemKind::Page(_))).count(), 2);
    let tasks = ws.board(placed.boards[1]).unwrap();
    let table = tasks.doc.items.iter().find_map(|item| match &item.kind {
        ItemKind::Table(table) => Some(table),
        _ => None,
    });
    let table = table.expect("the database is a table");
    assert_eq!((table.columns.len(), table.rows.len()), (2, 2));
    assert_eq!(table.columns[0].name, "Name");
}

#[test]
fn cards_do_not_overlap_each_other() {
    let folder = tempfile::tempdir().unwrap();
    let import = read_sample(folder.path());
    let mut ws = Workspace::default();
    let project = ws.add_project("P");
    let stamp = Stamp::new(Author::User, 1_000);
    let mut apply_command = |command: Command| apply(&mut ws, &command, &stamp).map_err(|error| error.to_string());
    place(&import, project, V2::ZERO, &mut apply_command);
    let boxes: Vec<_> = ws.board(project).unwrap().doc.items.iter().map(|item| item.transform.aabb()).collect();
    for (first, a) in boxes.iter().enumerate() {
        for b in &boxes[first + 1..] {
            let overlaps = a.min.x < b.max.x && b.min.x < a.max.x && a.min.y < b.max.y && b.min.y < a.max.y;
            assert!(!overlaps, "{a:?} overlaps {b:?}");
        }
    }
}

#[test]
fn a_zip_of_zips_html_or_something_else_is_refused_with_what_to_do() {
    let folder = tempfile::tempdir().unwrap();
    let nested = export_zip(folder.path(), &[text("Export-Part-1.zip", "PK")]);
    let error = read(&nested, &folder.path().join("assets")).unwrap_err();
    assert!(error.contains("other zips"), "{error}");
    let html = export_zip(folder.path(), &[text(&format!("Page {ID_A}.html"), "<p>x</p>")]);
    assert!(read(&html, &folder.path().join("assets")).unwrap_err().contains("HTML export"));
    let other = export_zip(folder.path(), &[text("photo.png", "x")]);
    assert!(read(&other, &folder.path().join("assets")).unwrap_err().contains("no Markdown or CSV"));
    let not_zip = folder.path().join("a.zip");
    std::fs::write(&not_zip, "hello").unwrap();
    assert!(read(&not_zip, &folder.path().join("assets")).unwrap_err().contains("not a zip"));
}

#[test]
fn html_files_next_to_markdown_are_reported_and_a_path_out_of_the_export_is_ignored() {
    let folder = tempfile::tempdir().unwrap();
    let files = vec![
        text("A.md", "# A\n\nbody"),
        text("A.html", "<p>x</p>"),
        text("../escape.md", "# Escape"),
        text("/abs.md", "# Abs"),
    ];
    let import = read(&export_zip(folder.path(), &files), &folder.path().join("assets")).unwrap();
    let titles: Vec<&str> = import.root.children.iter().map(|node| node.title.as_str()).collect();
    // A leading slash is dropped (the file stays inside the export); `..` is refused.
    assert_eq!(titles, ["A", "abs"]);
    assert!(import.skipped.iter().any(|reason| reason.contains("1 HTML")), "{:?}", import.skipped);
}

#[test]
fn an_empty_page_is_kept_with_its_title_and_a_binary_page_is_reported() {
    let folder = tempfile::tempdir().unwrap();
    let files = vec![text("Empty.md", "# Empty\n"), ("Bad.md".to_owned(), vec![b'a', 0, b'b'])];
    let import = read(&export_zip(folder.path(), &files), &folder.path().join("assets")).unwrap();
    let empty = import.root.children.iter().find(|node| node.title == "Empty").unwrap();
    assert_eq!(empty.page.as_ref().unwrap().title, "Empty");
    assert!(import.skipped.iter().any(|reason| reason.starts_with("Bad.md")), "{:?}", import.skipped);
    assert!(import.root.children.iter().all(|node| node.title != "Bad"), "a page that failed leaves no empty node");
}

#[test]
fn links_are_rewritten_by_where_they_point() {
    let files: HashSet<Vec<String>> = [vec!["F".to_owned(), "a b.png".to_owned()], vec!["Top.md".to_owned()]].into();
    let folder = vec!["F".to_owned()];
    let cleaned = clean_links("![x](a%20b.png) [t](../Top.md) [w](http://x.y/a.png) ![m](missing.png) [k](#h)", &folder, &files);
    assert_eq!(cleaned, " t [w](http://x.y/a.png) ![m](missing.png) [k](#h)");
    assert_eq!(percent_decode("a%20b%2"), "a b%2");
    assert_eq!(resolve(&folder, "../../x"), None, "a link out of the export points nowhere");
}
