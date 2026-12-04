use super::super::tests::{exported, screen, stamp};
use super::super::*;
use crate::command::{self, Command};
use crate::search::ItemDescribe;
use crate::workspace::Workspace;
use serde_json::json;

/// A page with a header holding a logo and a nav of links, a heading, a paragraph with a link, and a photo.
/// Design text is plain when `design_apply` writes it; the app's format bar writes Markdown into the same field,
/// so the tests do too.
fn exported_with_markdown(node: serde_json::Value, texts: &[(&str, &str)]) -> CodeExport {
    let (mut workspace, board, root) = screen(node);
    let doc = &mut workspace.board_mut(board).unwrap().doc;
    for (name, markdown) in texts {
        let item = doc.items.iter_mut().find(|item| item.name == *name).unwrap();
        let ItemKind::Text { text, .. } = &mut item.kind else { panic!("{name} is not a text") };
        *text = (*markdown).to_owned();
    }
    let palette = Palette::of(&workspace, board);
    export(&workspace.board(board).unwrap().doc, &palette, &[], root).unwrap()
}

fn page() -> serde_json::Value {
    json!({ "type": "frame", "key": "root", "name": "Home", "width": 800, "layout": "vertical", "children": [
        { "type": "frame", "name": "Header", "width": "fill", "layout": "horizontal", "children": [
            { "type": "text", "name": "Logo", "text": "Modde" },
            { "type": "frame", "name": "Nav", "layout": "horizontal", "gap": 16, "children": [
                { "type": "text", "name": "Docs", "text": "[Docs](https://example.com/docs)" },
                { "type": "text", "name": "Pricing", "text": "[Pricing](/pricing)" }
            ]}
        ]},
        { "type": "text", "name": "H1", "text": "Design to code" },
        { "type": "text", "name": "Intro", "text": "Read the [guide](https://example.com/guide) and **try it**." },
        { "type": "image", "name": "Hero photo", "asset": "0123456789abcdef.png", "width": 200, "height": 100 }
    ]})
}

#[test]
fn a_page_with_a_header_nav_links_a_heading_and_an_image_has_the_tags_hrefs_and_alt() {
    let code = exported_with_markdown(
        page(),
        &[
            ("Docs", "[Docs](https://example.com/docs)"),
            ("Pricing", "[Pricing](/pricing)"),
            ("Intro", "Read the [guide](https://example.com/guide) and **try it**."),
        ],
    );
    let html = &code.html;
    assert!(html.contains("<header class=\"header\">"), "{html}");
    assert!(html.contains("<nav class=\"nav\">"), "{html}");
    assert!(html.contains("<a class=\"docs\" href=\"https://example.com/docs\">Docs</a>"), "{html}");
    assert!(html.contains("<a class=\"pricing\" href=\"/pricing\">Pricing</a>"), "{html}");
    assert!(html.contains("<h1 class=\"h1\">Design to code</h1>"), "{html}");
    assert!(
        html.contains("<p class=\"intro\">Read the <a href=\"https://example.com/guide\">guide</a> and <strong>try it</strong>.</p>"),
        "{html}"
    );
    assert!(html.contains("<p class=\"logo\">Modde</p>"), "{html}");
    assert!(
        html.contains("<img class=\"hero-photo\" src=\"assets/0123456789abcdef.png\" alt=\"Hero photo\">"),
        "{html}"
    );
    assert_eq!(code.notes, Vec::<CodeNote>::new());
    assert!(code.css.contains("\na { color: inherit; }\n"), "links take their text's colour: {}", code.css);
    assert!(code.css.contains(".docs {") && code.css.contains("text-decoration: none;"), "{}", code.css);
    assert!(code.tailwind.contains("<header class=\"") && code.tailwind.contains("<a class=\""), "{}", code.tailwind);
}

#[test]
fn landmarks_come_from_the_last_part_of_the_layer_name_and_roles() {
    let node = |name: &str| json!({ "type": "frame", "name": name, "width": 10, "height": 10 });
    let code = exported(json!({ "type": "frame", "key": "root", "name": "Site", "layout": "vertical", "children": [
        node("Page/Footer 2"), node("Main nav"), node("Sidebar"), node("Hero"), node("Main"), node("Article 3"),
        node("Nav/Customers"), node("Card")
    ]}));
    for tag in ["footer", "nav", "aside", "section", "main", "article"] {
        assert!(code.html.contains(&format!("<{tag} class=")), "{tag}: {}", code.html);
    }
    // `Nav/Customers` is one item of a nav (its last part is `Customers`), not a nav itself.
    assert!(code.html.contains("<div class=\"nav-customers\">") && code.html.contains("<div class=\"card\">"));
}

#[test]
fn heading_names_pick_h1_to_h6() {
    let text = |name: &str| json!({ "type": "text", "name": name, "text": "Words" });
    let code = exported(json!({ "type": "frame", "key": "root", "name": "Page", "layout": "vertical", "children": [
        text("H3"), text("Heading 6"), text("Heading"), text("Title"), text("h7")
    ]}));
    for expected in [
        "<h3 class=\"h3\">",
        "<h6 class=\"heading-6\">",
        "<h2 class=\"heading\">",
        "<p class=\"title\">",
        "<p class=\"h7\">",
    ] {
        assert!(code.html.contains(expected), "{expected}: {}", code.html);
    }
}

#[test]
fn a_button_frame_is_a_button_and_a_linked_one_is_an_anchor_with_a_span_inside() {
    let node = json!({ "type": "frame", "key": "root", "name": "Page", "layout": "vertical", "children": [
        { "type": "frame", "name": "Button/Primary", "layout": "horizontal", "padding": 8, "fill": "#F25B02", "children": [
            { "type": "text", "name": "Label", "text": "Save" }]},
        { "type": "frame", "name": "Button", "layout": "horizontal", "children": [
            { "type": "text", "name": "Signup", "text": "x" }]}
    ]});
    let code = exported_with_markdown(node, &[("Signup", "[Sign up](https://example.com/signup)")]);
    let html = &code.html;
    assert!(html.contains("<button class=\"button-primary\" type=\"button\">"), "{html}");
    assert!(html.contains("<span class=\"label\">Save</span>"), "{html}");
    assert!(html.contains("<a class=\"button\" href=\"https://example.com/signup\">"), "{html}");
    assert!(html.contains("<span class=\"signup\">Sign up</span>"), "the link isn't repeated inside: {html}");
    let primary = &code.css[code.css.find(".button-primary {").unwrap()..];
    assert!(primary.contains("cursor: pointer;") && primary.contains("border: 0;"), "{primary}");
    assert!(!primary[..primary.find("}\n").unwrap()].contains("padding: 0;"), "its own padding stays");
}

#[test]
fn links_with_no_web_address_stay_plain_words_and_say_so() {
    let node = json!({ "type": "frame", "key": "root", "name": "Page", "layout": "vertical", "children": [
        { "type": "text", "name": "Bad", "text": "x" },
        { "type": "text", "name": "Board", "text": "x" },
        { "type": "text", "name": "Mail", "text": "x" }
    ]});
    let code = exported_with_markdown(
        node,
        &[
            ("Bad", "[run](javascript:alert)"),
            ("Board", "[the board](fc://board/12) and more"),
            ("Mail", "[write](mailto:hi@example.com)"),
        ],
    );
    assert!(!code.html.contains("javascript") && !code.html.contains("fc://"), "{}", code.html);
    assert!(code.html.contains("<p class=\"bad\">run</p>"), "{}", code.html);
    assert!(code.html.contains("href=\"mailto:hi@example.com\""), "{}", code.html);
    let messages: Vec<&str> = code.notes.iter().map(|note| note.message.as_str()).collect();
    assert_eq!(messages.len(), 2, "{messages:?}");
}

#[test]
fn alt_comes_from_the_description_then_the_caption_then_a_real_layer_name() {
    let node = json!({ "type": "frame", "key": "root", "name": "Page", "layout": "vertical", "children": [
        { "type": "image", "name": "Image 2", "asset": "aaaa.png", "width": 10, "height": 10 },
        { "type": "image", "name": "Team", "asset": "bbbb.png", "width": 10, "height": 10 },
        { "type": "image", "name": "Image", "asset": "cccc.png", "width": 10, "height": 10 }
    ]});
    let (mut workspace, board, root) = screen(node);
    let find = |workspace: &Workspace, name: &str| {
        workspace.board(board).unwrap().doc.items.iter().find(|item| item.name == name).unwrap().id
    };
    let described = ItemDescribe {
        board,
        item: find(&workspace, "Image"),
        text: "Three people at a desk".into(),
        tags: Vec::new(),
    };
    command::apply(&mut workspace, &Command::ItemDescribe(described), &stamp()).unwrap();
    let palette = Palette::of(&workspace, board);
    let code = export(&workspace.board(board).unwrap().doc, &palette, &[], root).unwrap();
    assert!(code.html.contains("src=\"assets/aaaa.png\" alt=\"\""), "{}", code.html);
    assert!(code.html.contains("src=\"assets/bbbb.png\" alt=\"Team\""), "{}", code.html);
    assert!(code.html.contains("src=\"assets/cccc.png\" alt=\"Three people at a desk\""), "{}", code.html);
}

#[test]
fn a_dark_mode_also_answers_the_visitors_colour_scheme_without_script() {
    let code = exported(json!({ "type": "frame", "key": "root", "name": "Card", "width": 100, "height": 50,
        "fill": "$surface" }));
    let css = &code.css;
    assert!(css.contains(":root, [data-mode=\"light\"] {\n  --gap: 12px;\n  --surface: #FFFFFF;\n}"), "{css}");
    assert!(css.contains("[data-mode=\"dark\"] {\n  --surface: #141414;\n}"), "{css}");
    assert!(css.contains("@media (prefers-color-scheme: dark) {\n  :root {\n    --surface: #141414;\n  }\n}"), "{css}");
    assert!(!code.html.contains("<script"), "no JS: {}", code.html);
}

#[test]
fn a_span_with_its_own_size_and_weight_is_a_styled_span_and_its_bold_is_weight_700() {
    let node = json!({ "type": "frame", "key": "root", "name": "Page", "layout": "vertical", "children": [
        { "type": "text", "name": "Title", "text": "x" },
        { "type": "text", "name": "Note", "text": "x" },
        { "type": "text", "name": "Plain", "text": "x" }
    ]});
    let code = exported_with_markdown(
        node,
        &[
            ("Title", "Hello [big]{size=24 weight=800} world"),
            ("Note", "[loud]{size=18 bold} and **bold**"),
            ("Plain", "Just [heavy]{weight=600}"),
        ],
    );
    let html = &code.html;
    assert!(
        html.contains("<p class=\"title\">Hello <span style=\"font-size:24px;font-weight:800\">big</span> world</p>"),
        "{html}"
    );
    assert!(
        html.contains(
            "<p class=\"note\"><span style=\"font-size:18px;font-weight:700\">loud</span> and <strong>bold</strong></p>"
        ),
        "a bold span with a size is weight 700, a plain bold span stays <strong>: {html}"
    );
    assert!(html.contains("Just <span style=\"font-weight:600\">heavy</span>"), "{html}");
}

#[test]
fn a_span_with_its_own_family_and_letter_spacing_is_a_styled_span_with_both() {
    let node = json!({ "type": "frame", "key": "root", "name": "Page", "layout": "vertical", "children": [
        { "type": "text", "name": "Title", "text": "x" }
    ]});
    let code = exported_with_markdown(node, &[("Title", "A [fancy]{family=\"Open Sans\" spacing=-5} word")]);
    assert!(
        code.html.contains("<span style=\"font-family:'Open Sans';letter-spacing:-0.05em\">fancy</span>"),
        "{}",
        code.html
    );
}

#[test]
fn a_link_around_a_sized_span_keeps_the_href() {
    let node = json!({ "type": "frame", "key": "root", "name": "Page", "layout": "vertical", "children": [
        { "type": "text", "name": "Intro", "text": "x" }
    ]});
    let code = exported_with_markdown(node, &[("Intro", "See [[the guide](https://example.com/guide)]{size=20} now")]);
    assert!(code.html.contains("href=\"https://example.com/guide\""), "{}", code.html);
    assert!(code.html.contains("font-size:20px"), "{}", code.html);
}

/// A project folder with `assets/` holding one SVG file, for the inline export.
fn svg_assets() -> (std::path::PathBuf, &'static str) {
    let dir = std::env::temp_dir().join(format!("fc-code-svg-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let id = "00112233.svg";
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><script>alert(1)</script><rect width="10" height="10" fill="#f00"/></svg>"##;
    std::fs::write(dir.join(id), svg).unwrap();
    (dir, id)
}

#[test]
fn an_svg_card_is_inline_markup_and_a_png_card_stays_an_image() {
    let (dir, svg) = svg_assets();
    let node = json!({ "type": "frame", "key": "root", "name": "Page", "layout": "vertical", "children": [
        { "type": "image", "name": "Logo", "asset": svg, "width": 40, "height": 40 },
        { "type": "image", "name": "Photo", "asset": "0123456789abcdef.png", "width": 40, "height": 40 }
    ]});
    let (workspace, board, root) = screen(node);
    let palette = Palette::of(&workspace, board);
    let read = asset_bytes_reader(dir.clone());
    let code = export_with_assets(&workspace.board(board).unwrap().doc, &palette, &[], root, &|_| None, &read).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    assert!(code.html.contains("<svg class=\"logo\" xmlns="), "{}", code.html);
    assert!(code.html.contains("<rect width=\"10\" height=\"10\""), "{}", code.html);
    assert!(!code.html.contains("<script"), "sanitised again: {}", code.html);
    assert!(!code.html.contains("src=\"assets/00112233.svg\""), "{}", code.html);
    assert!(code.css.contains(".logo {"), "{}", code.css);
    assert!(code.css.contains("display: block;"), "{}", code.css);
    assert!(!code.assets.contains(&svg.to_owned()), "an inline file is not copied: {:?}", code.assets);
    assert!(code.html.contains("<img class=\"photo\" src=\"assets/0123456789abcdef.png\""), "{}", code.html);
    assert!(code.tailwind.contains("<svg class=\""), "{}", code.tailwind);
}

#[test]
fn an_svg_card_without_a_reader_or_with_a_missing_file_stays_an_image() {
    let node = json!({ "type": "frame", "key": "root", "name": "Page", "layout": "vertical", "children": [
        { "type": "image", "name": "Logo", "asset": "00112233.svg", "width": 40, "height": 40 }
    ]});
    let code = exported(node);
    assert!(code.html.contains("<img class=\"logo\" src=\"assets/00112233.svg\""), "{}", code.html);
}
